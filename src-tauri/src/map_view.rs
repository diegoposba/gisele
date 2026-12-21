//! Vue cartographique : le moteur dessine dans la fenêtre, sous la page web transparente.
//!
//! Un fil d'exécution dédié possède tout ce qui touche à la carte graphique.
//! Le reste de l'application lui envoie des messages et ne bloque jamais.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

use gisele_render::{DEMO_COLORS, Renderer, Scene, srgb_to_linear};
use serde::Serialize;
use tauri::{AppHandle, Emitter, WebviewWindow};

pub enum Message {
    Resize { width: u32, height: u32 },
    SetColor(usize),
}

/// Mesures envoyées à l'interface après chaque image.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderStats {
    pub adapter: String,
    pub backend: String,
    pub width: u32,
    pub height: u32,
    pub frame_ms: f64,
    pub frames: u64,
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

pub fn start(app: AppHandle, window: WebviewWindow) -> MapView {
    let (sender, receiver) = mpsc::channel();
    let stats = Arc::new(Mutex::new(RenderStats::default()));
    let shared = stats.clone();
    thread::Builder::new()
        .name("rendu".into())
        .spawn(move || {
            if let Err(code) = run(&app, window, receiver, &shared) {
                eprintln!("Rendu arrêté : {code}");
                let _ = app.emit("render-error", code);
            }
        })
        .expect("impossible de lancer le fil de rendu");
    MapView { sender, stats }
}

fn run(
    app: &AppHandle,
    window: WebviewWindow,
    receiver: Receiver<Message>,
    stats: &Mutex<RenderStats>,
) -> Result<(), &'static str> {
    let size = window.inner_size().map_err(|_| "window_size")?;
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

    let renderer = Renderer::new(&device, view_format);
    let mut scene = Scene::default();
    let info = adapter.get_info();
    {
        let mut s = stats.lock().unwrap();
        s.adapter = info.name;
        s.backend = format!("{:?}", info.backend);
    }

    // On dessine une première image, puis uniquement quand quelque chose change.
    let mut dirty = true;
    loop {
        if !dirty {
            match receiver.recv() {
                Ok(message) => apply(message, &mut scene, &mut config, &mut dirty),
                Err(_) => return Ok(()), // l'application se ferme
            }
        }
        // Pendant un redimensionnement, les messages arrivent en rafale : on ne garde que le dernier état.
        while let Ok(message) = receiver.try_recv() {
            apply(message, &mut scene, &mut config, &mut dirty);
        }
        if config.width == 0 || config.height == 0 {
            dirty = false; // fenêtre réduite : rien à dessiner
            continue;
        }

        let started = Instant::now();
        let frame = match surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) => frame,
            wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                drop(frame);
                surface.configure(&device, &config);
                continue;
            }
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                surface.configure(&device, &config);
                continue;
            }
            _ => {
                dirty = false; // fenêtre masquée ou délai dépassé : on attend le prochain message
                continue;
            }
        };
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(view_format),
            ..Default::default()
        });
        renderer.render(
            &device,
            &queue,
            &view,
            (config.width, config.height),
            &scene,
        );
        queue.present(frame);
        dirty = false;

        let snapshot = {
            let mut s = stats.lock().unwrap();
            s.width = config.width;
            s.height = config.height;
            s.frame_ms = started.elapsed().as_secs_f64() * 1000.0;
            s.frames += 1;
            s.clone()
        };
        let _ = app.emit("render-stats", snapshot);
    }
}

fn apply(
    message: Message,
    scene: &mut Scene,
    config: &mut wgpu::SurfaceConfiguration,
    dirty: &mut bool,
) {
    match message {
        Message::Resize { width, height } => {
            config.width = width;
            config.height = height;
        }
        Message::SetColor(index) => scene.triangle = srgb_to_linear(DEMO_COLORS[index]),
    }
    *dirty = true;
}
