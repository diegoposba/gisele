//! Vue cartographique : le moteur dessine dans la fenêtre, sous la page web transparente.
//!
//! Un fil d'exécution dédié possède la caméra et tout ce qui touche à la carte graphique.
//! Le reste de l'application lui envoie des messages et ne bloque jamais.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use gisele_core::camera::{Camera, Viewport, ZoomAnimation, unique_ids};
use gisele_core::tile::TileId;
use gisele_io::{HttpFetcher, TileCache, TileEvent, TileLoader, TileSource};
use gisele_render::{Renderer, Scene};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, WebviewWindow};

/// Identifie Gisèle auprès des serveurs, comme l'exige OpenStreetMap.
const USER_AGENT: &str = concat!(
    "Gisele/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/diegoposba/gisele)"
);
const CACHE_LIMIT: u64 = 500 * 1024 * 1024;
/// Tant qu'il manque des tuiles, on les redemande à cet intervalle.
const RETRY_INTERVAL: Duration = Duration::from_secs(5);
/// Intervalle minimal entre deux envois de mesures à l'interface.
const STATS_INTERVAL: Duration = Duration::from_millis(100);

pub enum Message {
    Resize {
        width: u32,
        height: u32,
        scale: f64,
    },
    Gesture(Gesture),
    /// Position du curseur sur la carte, en pixels logiques. `None` : il n'y est plus.
    Cursor(Option<[f64; 2]>),
    /// Retour à la vue de départ.
    ResetView,
    ShowBasemap(bool),
    Tile(TileEvent),
}

/// Gestes de la souris cumulés depuis la dernière image, en pixels logiques.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Gesture {
    pub dx: f64,
    pub dy: f64,
    pub zoom: f64,
    pub x: f64,
    pub y: f64,
}

/// Coordonnées sous le curseur, en degrés (WGS 84).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct LonLat {
    pub lon: f64,
    pub lat: f64,
}

/// Mesures envoyées à l'interface.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderStats {
    pub adapter: String,
    pub backend: String,
    pub width: u32,
    pub height: u32,
    pub frame_ms: f64,
    pub frames: u64,
    pub zoom: f64,
    pub pending_tiles: usize,
    pub network_error: bool,
    pub basemap: bool,
}

/// Ce que l'application garde pour parler au fil de rendu.
pub struct MapView {
    sender: Sender<Message>,
    pub stats: Arc<Mutex<RenderStats>>,
}

impl MapView {
    pub fn send(&self, message: Message) {
        // Si le fil de rendu s'est arrêté, l'erreur a déjà été signalée : on ignore.
        let _ = self.sender.send(message);
    }
}

pub fn start(app: AppHandle, window: WebviewWindow, cache_folder: PathBuf) -> MapView {
    let (sender, receiver) = mpsc::channel();
    let stats = Arc::new(Mutex::new(RenderStats::default()));
    let (shared, tile_sender) = (stats.clone(), sender.clone());
    thread::Builder::new()
        .name("rendu".into())
        .spawn(move || {
            let result = start_loader(cache_folder, tile_sender)
                .and_then(|loader| run(&app, window, &receiver, &loader, &shared));
            if let Err(code) = result {
                eprintln!("Rendu arrêté : {code}");
                let _ = app.emit("render-error", code);
            }
        })
        .expect("impossible de lancer le fil de rendu");
    MapView { sender, stats }
}

fn start_loader(folder: PathBuf, sender: Sender<Message>) -> Result<TileLoader, &'static str> {
    let cache = TileCache::new(folder);
    let to_prune = cache.clone();
    thread::spawn(move || to_prune.prune(CACHE_LIMIT));
    let fetcher = HttpFetcher::new(USER_AGENT).map_err(|_| "http_client")?;
    Ok(TileLoader::new(
        TileSource::openstreetmap(),
        cache,
        Box::new(fetcher),
        move |event| {
            let _ = sender.send(Message::Tile(event));
        },
    ))
}

/// État de la carte, modifié par les messages.
struct MapState {
    camera: Camera,
    zoom: ZoomAnimation,
    view: Viewport,
    /// Taille de la fenêtre en pixels physiques.
    pixels: (u32, u32),
    cursor: Option<[f64; 2]>,
    basemap: bool,
    network_error: bool,
    /// Quelque chose a changé à l'écran : il faut redessiner.
    dirty: bool,
}

impl MapState {
    fn resize(&mut self, width: u32, height: u32, scale: f64) {
        self.pixels = (width, height);
        if width > 0 && height > 0 {
            self.view = Viewport {
                width: f64::from(width) / scale,
                height: f64::from(height) / scale,
                scale,
            };
            self.camera.constrain(self.view);
        }
    }

    fn cursor_position(&self) -> Option<LonLat> {
        let (lon, lat) = self.camera.lon_lat_at(self.view, self.cursor?)?;
        Some(LonLat { lon, lat })
    }

    fn apply(&mut self, message: Message, mut add_tile: impl FnMut(TileEvent)) {
        // Le curseur seul ne change pas la carte.
        self.dirty |= !matches!(message, Message::Cursor(_));
        match message {
            Message::Cursor(position) => self.cursor = position,
            Message::ResetView => {
                self.zoom = ZoomAnimation::default();
                self.camera = Camera::default();
                self.camera.constrain(self.view);
            }
            Message::ShowBasemap(show) => self.basemap = show,
            Message::Resize {
                width,
                height,
                scale,
            } => self.resize(width, height, scale),
            Message::Gesture(g) => {
                if g.dx != 0.0 || g.dy != 0.0 {
                    self.camera.pan(self.view, g.dx, g.dy);
                }
                if g.zoom != 0.0 {
                    self.zoom.add(&self.camera, g.zoom, [g.x, g.y]);
                }
            }
            Message::Tile(event) => {
                match &event {
                    TileEvent::Failed { .. } => self.network_error = true,
                    TileEvent::Loaded { from_network, .. } if *from_network => {
                        self.network_error = false;
                    }
                    TileEvent::Loaded { .. } => {}
                }
                add_tile(event);
            }
        }
    }
}

fn run(
    app: &AppHandle,
    window: WebviewWindow,
    receiver: &Receiver<Message>,
    loader: &TileLoader,
    stats: &Mutex<RenderStats>,
) -> Result<(), &'static str> {
    let size = window.inner_size().map_err(|_| "window_size")?;
    let scale = window.scale_factor().unwrap_or(1.0);
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let surface = instance
        .create_surface(window)
        .map_err(|_| "surface_creation")?;
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        compatible_surface: Some(&surface),
        ..Default::default()
    }))
    .map_err(|_| "no_adapter")?;
    let (device, queue) =
        pollster::block_on(adapter.request_device(&Default::default())).map_err(|_| "no_device")?;

    let mut config = surface
        .get_default_config(&adapter, size.width.max(1), size.height.max(1))
        .ok_or("surface_unsupported")?;
    // On dessine en sRGB pour que les couleurs correspondent à celles des maquettes.
    let view_format = config.format.add_srgb_suffix();
    config.view_formats = vec![view_format];
    config.present_mode = wgpu::PresentMode::AutoVsync;
    surface.configure(&device, &config);

    let mut renderer = Renderer::new(&device, view_format);
    let info = adapter.get_info();
    {
        let mut s = stats.lock().unwrap();
        s.adapter = info.name;
        s.backend = format!("{:?}", info.backend);
    }

    let mut map = MapState {
        camera: Camera::default(),
        zoom: ZoomAnimation::default(),
        view: Viewport {
            width: 1.0,
            height: 1.0,
            scale,
        },
        pixels: (0, 0),
        cursor: None,
        basemap: true,
        network_error: false,
        dirty: true,
    };
    map.resize(size.width.max(1), size.height.max(1), scale);

    // On ne dessine que si quelque chose change : message reçu ou zoom en cours.
    let mut missing: Vec<TileId> = Vec::new();
    let mut last_step = Instant::now();
    let mut last_stats: Option<Instant> = None;
    let mut last_cursor: Option<LonLat> = None;
    loop {
        let mut messages = Vec::new();
        if !map.dirty && !map.zoom.is_active() {
            let received = if missing.is_empty() {
                receiver.recv().map_err(RecvTimeoutError::from)
            } else {
                receiver.recv_timeout(RETRY_INTERVAL)
            };
            match received {
                Ok(message) => messages.push(message),
                Err(RecvTimeoutError::Timeout) => map.dirty = true, // on redemande les tuiles
                Err(RecvTimeoutError::Disconnected) => return Ok(()), // l'application se ferme
            }
            // Un zoom qui démarre maintenant ne doit pas compter le temps d'attente.
            last_step = Instant::now();
        }
        // Les messages arrivent en rafale : on les applique tous avant de dessiner une seule image.
        messages.extend(receiver.try_iter());
        for message in messages {
            map.apply(message, |event| {
                if let TileEvent::Loaded { id, image, .. } = event {
                    renderer.add_tile(&device, &queue, id, &image);
                }
            });
        }
        let now = Instant::now();
        if map.zoom.is_active() {
            let dt = (now - last_step).as_secs_f64().clamp(0.004, 0.05);
            map.zoom.step(&mut map.camera, map.view, dt);
            map.dirty = true;
        }
        last_step = now;

        let cursor = map.cursor_position();
        if cursor != last_cursor {
            last_cursor = cursor;
            let _ = app.emit("cursor", cursor);
        }
        if !map.dirty && !map.zoom.is_active() {
            continue;
        }
        map.dirty = false;

        // Fond masqué : rien à dessiner, et les demandes en attente sont abandonnées.
        let tiles = if map.basemap {
            map.camera.visible_tiles(map.view)
        } else {
            Vec::new()
        };
        let visible = unique_ids(&tiles);
        missing = visible
            .iter()
            .copied()
            .filter(|id| !renderer.has_tile(*id))
            .collect();
        loader.request(&missing, &visible);

        let (width, height) = map.pixels;
        if width == 0 || height == 0 {
            wait_if_animating(&map); // fenêtre réduite : rien à dessiner
            continue;
        }
        if (config.width, config.height) != (width, height) {
            (config.width, config.height) = (width, height);
            surface.configure(&device, &config);
        }
        let Some(frame) = next_frame(&surface, &device, &config) else {
            wait_if_animating(&map); // fenêtre masquée : on attend le prochain message
            continue;
        };
        let started = Instant::now();
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(view_format),
            ..Default::default()
        });
        let scene = Scene {
            size: [map.view.width, map.view.height],
            tiles: &tiles,
        };
        renderer.render(&device, &queue, &view, &scene);
        queue.present(frame);

        let snapshot = {
            let mut s = stats.lock().unwrap();
            (s.width, s.height) = (width, height);
            s.frame_ms = started.elapsed().as_secs_f64() * 1000.0;
            s.frames += 1;
            s.zoom = map.camera.zoom;
            s.pending_tiles = missing.len();
            s.network_error = map.network_error && !missing.is_empty();
            s.basemap = map.basemap;
            s.clone()
        };
        // La dernière image d'un mouvement est toujours signalée ; les autres, dix fois par seconde.
        if !map.zoom.is_active() || last_stats.is_none_or(|t| t.elapsed() >= STATS_INTERVAL) {
            last_stats = Some(Instant::now());
            let _ = app.emit("render-stats", snapshot);
        }
    }
}

/// Sans image à présenter, rien ne rythme la boucle : on évite de tourner à vide.
fn wait_if_animating(map: &MapState) {
    if map.zoom.is_active() {
        thread::sleep(Duration::from_millis(16));
    }
}

/// Prochaine image de la fenêtre. Si la surface ne correspond plus, on la reconfigure une fois.
fn next_frame(
    surface: &wgpu::Surface,
    device: &wgpu::Device,
    config: &wgpu::SurfaceConfiguration,
) -> Option<wgpu::SurfaceTexture> {
    for _ in 0..2 {
        match surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) => return Some(frame),
            wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                drop(frame);
                surface.configure(device, config);
            }
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                surface.configure(device, config);
            }
            _ => return None,
        }
    }
    None
}
