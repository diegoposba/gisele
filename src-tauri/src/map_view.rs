//! Vue cartographique : le moteur dessine dans la fenêtre, sous la page web transparente.
//!
//! Un fil d'exécution dédié possède la caméra et tout ce qui touche à la carte graphique.
//! Le reste de l'application lui envoie des messages et ne bloque jamais.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::h3::Cells;
use crate::layers::follow_zoom;
use crate::measure::{Recorder, now_ms};
use crate::selection::{highlight, highlight_sized};
use crate::size::Own;
use gisele_core::block::{Block, DEMO_CENTER, demo_blocks};
use gisele_core::camera::{Camera, MAX_PITCH, TurnAnimation, View, Viewport, ZoomAnimation};
use gisele_core::circles::Circles;
use gisele_core::layer::WorldBounds;
use gisele_core::projection::Projection;
use gisele_core::style::LayerStyle;
use gisele_io::{HttpFetcher, TileCache, TileEvent};
use gisele_render::{
    BACKGROUND, Chosen, DARK_BACKGROUND, DrawnImages, DrawnLayer, LayerLabels, LayerMesh, Namer,
    Naming, Renderer, Request, Scene, TileFilter,
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, WebviewWindow};

use crate::imagery::{Feeds, Troubles};
use crate::labels::Caption;
use crate::legend::Paint;
use crate::services::{Named, Online};

/// Identifie Gisèle auprès des serveurs, comme l'exige OpenStreetMap.
pub const USER_AGENT: &str = concat!(
    "Gisele/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/diegoposba/gisele)"
);
const CACHE_LIMIT: u64 = 500 * 1024 * 1024;
/// Rotation et inclinaison à la souris, en radians par pixel.
const TURN_SPEED: f64 = 0.007;
const TILT_SPEED: f64 = 0.005;
/// Vue des volumes de démonstration : niveau de zoom et direction du regard, en radians.
const DEMO_ZOOM: f64 = 16.5;
const DEMO_BEARING: f64 = -0.4;
/// Tant qu'il manque des tuiles, on les redemande à cet intervalle.
const RETRY_INTERVAL: Duration = Duration::from_secs(5);
/// Temps passé à envoyer des couches à la carte graphique, sur chaque image.
const UPLOAD_BUDGET: Duration = Duration::from_millis(6);
/// Temps entre deux choix d'étiquettes, au moins : entre-temps, elles suivent la carte.
const NAMING_INTERVAL: Duration = Duration::from_millis(100);
/// Couche qui ne contient que l'entité choisie. Aucune vraie couche n'atteint cet identifiant.
const HIGHLIGHT: u32 = u32::MAX;
/// Intervalle minimal entre deux envois de mesures à l'interface.
const STATS_INTERVAL: Duration = Duration::from_millis(100);

pub enum Message {
    Resize {
        width: u32,
        height: u32,
        scale: f64,
    },
    Gesture(Gesture),
    /// Point de l'écran dont l'interface montre les coordonnées, en pixels logiques.
    Cursor([f64; 2]),
    /// Retour à la vue de départ.
    ResetView,
    /// Autre projet : la carte repart de ses réglages, une fois ses anciennes couches retirées.
    Open {
        projection: Projection,
        backdrop: Backdrop,
        view: Option<View>,
    },
    ShowBasemap(Backdrop),
    /// Thème de l'interface : la carte le suit.
    SetDark(bool),
    /// Rotation et inclinaison à la souris, en pixels, autour d'un point de l'écran.
    Turn {
        dx: f64,
        dy: f64,
        anchor: [f64; 2],
        /// Voir [`Gesture::at`].
        at: Option<f64>,
    },
    /// Bascule entre la 2D et la 3D, autour d'un point de l'écran.
    Show3d {
        show: bool,
        anchor: [f64; 2],
    },
    /// Remet le nord en haut, autour d'un point de l'écran, sans changer l'inclinaison.
    NorthUp {
        anchor: [f64; 2],
    },
    /// Fait glisser la carte pour qu'une coordonnée (`axis` : 0 ou 1) prenne cette valeur sous un
    /// point de l'écran. L'autre ne change pas.
    GoTo {
        axis: usize,
        value: f64,
        anchor: [f64; 2],
    },
    /// Amène les volumes de démonstration sous un point de l'écran.
    ShowDemo {
        anchor: [f64; 2],
    },
    /// Réponse d'un service, d'après son numéro : voir `imagery`.
    Tile(u32, TileEvent),
    /// Nouvelle couche, dessinée par-dessus les autres.
    AddLayer {
        id: u32,
        style: LayerStyle,
        mesh: LayerMesh,
    },
    /// Une couche déjà là a d'autres géométries : son fichier a été relu, ou elles sont placées
    /// autrement.
    ReplaceLayer {
        id: u32,
        mesh: LayerMesh,
    },
    /// Change la projection de la carte, avec toutes les couches déjà replacées.
    /// Une même géométrie peut servir à plusieurs couches.
    SetProjection {
        projection: Projection,
        meshes: Vec<(Vec<u32>, LayerMesh)>,
    },
    /// Copie une couche, juste au-dessus d'elle. Une copie déjà là prend seulement ses géométries.
    DuplicateLayer {
        id: u32,
        copy: u32,
    },
    RemoveLayer(u32),
    /// Étiquettes choisies pour une vue de la carte.
    Names(Naming),
    /// Ordre, visibilité et aspect de toutes les couches, de bas en haut.
    ArrangeLayers(Vec<Placed>),
    /// Cadre la carte sur des couches, dans une zone de l'écran : gauche, haut, droite, bas.
    ShowLayers {
        ids: Vec<u32>,
        area: [f64; 4],
    },
    /// Demande la vue actuelle, gestes compris.
    Where(Sender<(Camera, Viewport)>),
    /// Montre une entité d'une couche. `place` : lieu du clic, que sa fiche suit. Une entité
    /// choisie dans la table n'en a pas.
    Select {
        layer: u32,
        /// C'est un des hexagones de cette couche.
        hexagon: bool,
        place: Option<[f64; 2]>,
        mesh: LayerMesh,
        /// Sa propre taille, si les entités de sa couche ont chacune la leur.
        own: Option<Own>,
        focus: Option<Focus>,
    },
    Unselect,
}

/// Façon d'amener une emprise dans une zone de l'écran : gauche, haut, droite, bas.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Focus {
    pub area: [f64; 4],
    /// Change le zoom pour la montrer au mieux. Sinon, la carte glisse seulement.
    pub zoom: bool,
}

/// Façon de montrer une couche.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub id: u32,
    pub style: LayerStyle,
    pub paint: Paint,
    pub labels: Caption,
    pub visible: bool,
    /// En pour cent.
    pub opacity: u8,
    /// Service dont elle montre les images, au lieu d'entités.
    pub images: Option<Arc<Online>>,
}

impl Placed {
    pub fn is_seen(&self) -> bool {
        self.visible && self.opacity > 0
    }
}

/// Ce qui doit partir vers la carte graphique.
enum Upload {
    Tile(u32, TileEvent),
    Layer(u32, LayerMesh),
    Names(Naming),
    DuplicateLayer { id: u32, copy: u32 },
    RemoveLayer(u32),
}

/// Fonds de carte proposés. Même liste que `ui/src/basemaps.ts`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Basemap {
    /// OpenStreetMap avec ses couleurs d'origine.
    #[default]
    OsmOriginal,
    /// OpenStreetMap assombri par le moteur.
    OsmDark,
    /// Photos aériennes du monde entier.
    World,
    None,
    /// Service choisi par l'utilisateur.
    Service(Box<Named>),
}

/// Fond de carte à montrer.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Backdrop {
    /// `None` : celui du thème.
    pub basemap: Option<Basemap>,
    /// De quoi interroger le service choisi. `None` : sa clé manque, ou ce n'en est pas un.
    pub online: Option<Arc<Online>>,
}

impl Basemap {
    /// Fond montré tant que l'utilisateur n'a rien choisi.
    fn for_theme(dark: bool) -> Self {
        if dark {
            Self::OsmDark
        } else {
            Self::OsmOriginal
        }
    }
}

/// Gestes cumulés depuis la dernière image, en pixels logiques.
/// `x`, `y` : position actuelle de la souris, après le déplacement.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Gesture {
    pub dx: f64,
    pub dy: f64,
    pub zoom: f64,
    pub x: f64,
    pub y: f64,
    /// Heure du geste, en millisecondes, pendant une mesure seulement.
    pub at: Option<f64>,
}

/// Orientation de la carte, en degrés.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Orientation {
    /// Direction du haut de l'écran depuis le nord, dans le sens des aiguilles.
    pub bearing: f64,
    /// Inclinaison, 0 vue du dessus.
    pub pitch: f64,
}

/// Où se trouve à l'écran le lieu cliqué d'une entité choisie.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Anchor {
    /// En pixels logiques. `None` : derrière l'observateur, en 3D.
    pub position: Option<[f64; 2]>,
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
    /// Mètres au sol par pixel logique, au centre de la vue.
    pub meters_per_pixel: f64,
    /// La même chose en un lieu fixe : voir [`Camera::scale`].
    pub scale: f64,
    pub pending_tiles: usize,
    pub network_error: bool,
    pub basemap: Basemap,
    /// Code EPSG de la projection de la carte.
    pub crs: u16,
    #[serde(flatten)]
    pub orientation: Orientation,
    /// Vrai en 3D ou en chemin vers la 3D.
    pub is_3d: bool,
}

/// Ce que l'application garde pour parler au fil de rendu.
pub struct MapView {
    sender: Sender<Message>,
    pub stats: Arc<Mutex<RenderStats>>,
    /// Mesure de fluidité en cours.
    pub recorder: Arc<Mutex<Option<Recorder>>>,
}

impl MapView {
    pub fn send(&self, message: Message) {
        // Si le fil de rendu s'est arrêté, l'erreur a déjà été signalée : on ignore.
        let _ = self.sender.send(message);
    }

    /// Vue actuelle. `None` : la carte ne répond plus.
    pub fn camera(&self) -> Option<(Camera, Viewport)> {
        let (sender, receiver) = mpsc::channel();
        self.send(Message::Where(sender));
        receiver.recv_timeout(Duration::from_secs(1)).ok()
    }
}

/// `folder` : où garder les images, avec un dossier par service.
pub fn start(
    app: AppHandle,
    window: WebviewWindow,
    folder: PathBuf,
    fetcher: Option<HttpFetcher>,
) -> MapView {
    let (sender, receiver) = mpsc::channel();
    let stats = Arc::new(Mutex::new(RenderStats::default()));
    let recorder = Arc::new(Mutex::new(None));
    let (shared, tile_sender) = (stats.clone(), sender.clone());
    let frames = recorder.clone();
    let (views, requests) = mpsc::channel();
    let names = sender.clone();
    thread::spawn(move || choose_names(&requests, &names));
    let (scales, zooms) = mpsc::channel();
    // À part : la carte n'attend jamais la liste des couches.
    let follower = app.clone();
    thread::spawn(move || follow_zoom(&follower, &zooms));
    thread::Builder::new()
        .name("rendu".into())
        .spawn(move || {
            let result = start_feeds(folder, fetcher, tile_sender).and_then(|feeds| {
                let away = Away { scales, views };
                run(&app, window, &receiver, feeds, &shared, &frames, &away)
            });
            if let Err(code) = result {
                eprintln!("Rendu arrêté : {code}");
                let _ = app.emit("render-error", code);
            }
        })
        .expect("impossible de lancer le fil de rendu");
    MapView {
        sender,
        stats,
        recorder,
    }
}

/// Ce que le fil de rendu demande à d'autres, sans les attendre.
struct Away {
    /// Échelles de la carte, au fil de ses mouvements.
    scales: Sender<f64>,
    /// Vues dont il faut choisir les étiquettes.
    views: Sender<Request>,
}

/// Choisit les étiquettes des vues demandées. Pendant un mouvement, seule la dernière compte.
fn choose_names(requests: &Receiver<Request>, names: &Sender<Message>) {
    // Chercher les polices du système prend un moment : seulement si on en a besoin.
    let mut namer: Option<Namer> = None;
    while let Ok(request) = requests.recv() {
        let request = requests.try_iter().last().unwrap_or(request);
        let started = Instant::now();
        let naming = namer.get_or_insert_default().name(request);
        if names.send(Message::Names(naming)).is_err() {
            return;
        }
        thread::sleep(NAMING_INTERVAL.saturating_sub(started.elapsed()));
    }
}

fn start_feeds(
    folder: PathBuf,
    fetcher: Option<HttpFetcher>,
    sender: Sender<Message>,
) -> Result<Feeds, &'static str> {
    let to_prune = folder.clone();
    thread::spawn(move || TileCache::prune_all(&to_prune, CACHE_LIMIT));
    let fetcher = fetcher.ok_or("http_client")?;
    Ok(Feeds::new(folder, fetcher, sender))
}

/// Couche vecteur, telle que la carte la connaît.
#[derive(Clone)]
struct MapLayer {
    drawn: DrawnLayer,
    /// Hexagones qui la remplacent, ou qui sont dessinés dessous. Pour la carte graphique, c'est une
    /// couche de plus : voir [`beneath`].
    cells: Option<Cells>,
    labels: Option<LayerLabels>,
    /// `None` : la couche est entièrement hors de la carte.
    bounds: Option<WorldBounds>,
    visible: bool,
    /// Elle montre les images d'un service : rien d'autre n'y sert, à part son opacité.
    images: Option<Arc<Online>>,
}

impl MapLayer {
    fn of_images(id: u32) -> Self {
        Self {
            drawn: DrawnLayer {
                id,
                style: LayerStyle::new([0; 3]),
                classes: None,
                sizes: None,
                heat: None,
                opacity: 100,
            },
            cells: None,
            labels: None,
            bounds: None,
            visible: true,
            images: None,
        }
    }

    fn is_seen(&self) -> bool {
        self.visible && self.drawn.opacity > 0
    }
}

/// Identifiant de la couche des hexagones d'une couche.
fn beneath(id: u32) -> u32 {
    id | 1 << 31
}

/// Entité choisie.
struct Selection {
    layer: u32,
    /// C'est un hexagone de cette couche.
    hexagon: bool,
    /// Lieu du clic. `None` : l'entité vient de la table, sans fiche sur la carte.
    place: Option<[f64; 2]>,
    /// Centre de la vue, d'est en ouest, à la dernière image.
    center: f64,
    /// `None` : elle a la taille que donne le style de sa couche.
    own: Option<Own>,
}

/// État de la carte, modifié par les messages.
struct MapState {
    camera: Camera,
    zoom: ZoomAnimation,
    turn: Option<TurnAnimation>,
    blocks: Vec<Block>,
    /// Couches vecteur, de bas en haut.
    layers: Vec<MapLayer>,
    selection: Option<Selection>,
    view: Viewport,
    /// Taille de la fenêtre en pixels physiques.
    pixels: (u32, u32),
    cursor: Option<[f64; 2]>,
    backdrop: Backdrop,
    dark: bool,
    /// Heures des gestes pas encore visibles à l'écran.
    gestures: Vec<f64>,
    /// Quelque chose a changé à l'écran : il faut redessiner.
    dirty: bool,
}

impl MapState {
    fn new(scale: f64) -> Self {
        Self {
            camera: Camera::default(),
            zoom: ZoomAnimation::default(),
            turn: None,
            blocks: demo_blocks(),
            layers: Vec::new(),
            selection: None,
            view: Viewport {
                width: 1.0,
                height: 1.0,
                scale,
            },
            pixels: (0, 0),
            cursor: None,
            backdrop: Backdrop::default(),
            dark: false,
            gestures: Vec::new(),
            dirty: true,
        }
    }

    /// Couches à dessiner, de bas en haut.
    fn drawn_layers(&self) -> Vec<DrawnLayer> {
        let layers = self.layers.iter().filter(|layer| layer.images.is_none());
        // Des cercles rangés pour une autre projection attendent les bons.
        let placed = |layer: &&MapLayer| {
            let sizes = layer.drawn.sizes.as_ref();
            sizes.is_none_or(|sizes| sizes.circles.projection == self.camera.projection)
        };
        let mut drawn = Vec::new();
        for layer in layers.filter(|layer| layer.is_seen()).filter(placed) {
            if let Some(cells) = &layer.cells {
                // Eux aussi.
                if cells.projection == self.camera.projection {
                    drawn.push(DrawnLayer {
                        id: beneath(layer.drawn.id),
                        style: cells.style,
                        classes: Some(cells.classes.clone()),
                        ..layer.drawn.clone()
                    });
                }
                if !cells.shown {
                    continue;
                }
            }
            drawn.push(layer.drawn.clone());
        }
        drawn
    }

    /// Service du fond de carte, dans la projection de la carte s'il le peut.
    fn base(&self) -> Option<Arc<Online>> {
        let online = match self.basemap() {
            Basemap::OsmOriginal | Basemap::OsmDark => Some(Online::openstreetmap()),
            Basemap::World => Some(Online::world()),
            Basemap::None => None,
            Basemap::Service(_) => self.backdrop.online.clone(),
        };
        online.map(|online| online.on(self.camera.projection))
    }

    /// Service d'une couche d'images, lui aussi dans la projection de la carte.
    fn online(&self, layer: &MapLayer) -> Option<Arc<Online>> {
        Some(layer.images.as_ref()?.on(self.camera.projection))
    }

    /// Couches d'images à dessiner, de bas en haut : leur service, leur opacité, et le nombre de
    /// couches de [`Self::drawn_layers`] qui sont dessous.
    fn drawn_images(&self, drawn: &[DrawnLayer]) -> Vec<(Arc<Online>, u8, usize)> {
        let mut above = 0;
        let mut images = Vec::new();
        for layer in &self.layers {
            let id = layer.drawn.id;
            match self.online(layer) {
                Some(own) if layer.is_seen() => {
                    images.push((own, layer.drawn.opacity, above));
                }
                Some(_) => {}
                None => {
                    let own = |drawn: &&DrawnLayer| drawn.id == id || drawn.id == beneath(id);
                    above += drawn.iter().filter(own).count();
                }
            }
        }
        images
    }

    /// Tous les services de la carte, même cachés.
    fn services(&self) -> Vec<Arc<Online>> {
        let layers = self.layers.iter().filter_map(|layer| self.online(layer));
        self.base().into_iter().chain(layers).collect()
    }

    /// Ce qui ne va pas avec eux.
    fn troubles(&self, feeds: &Feeds) -> Troubles {
        let code = |online: &Arc<Online>| Some(feeds.trouble(online)?.code());
        let layers = self.layers.iter().filter(|layer| layer.is_seen());
        let layers = layers.filter_map(|layer| Some((layer.drawn.id, code(&self.online(layer)?)?)));
        Troubles {
            base: match (self.basemap(), self.base()) {
                // Le fond choisi attend sa clé.
                (Basemap::Service(_), None) => Some("service_key"),
                (_, base) => base.as_ref().and_then(code),
            },
            layers: layers.collect(),
        }
    }

    /// Étiquettes à choisir pour la vue actuelle.
    fn wanted_names(&self) -> Request {
        let shown = self.layers.iter().filter(|layer| layer.is_seen());
        // Des lieux placés pour une autre projection attendent les bons.
        let placed = |labels: &&LayerLabels| {
            labels.anchors.projection == self.camera.projection
                && labels.style.shows_at(self.camera.zoom)
        };
        let labels = shown.filter_map(|layer| layer.labels.as_ref());
        Request {
            camera: self.camera,
            view: self.view,
            layers: labels.filter(placed).cloned().collect(),
        }
    }

    /// Entité choisie, à dessiner à la place de l'originale.
    fn chosen(&self) -> Option<Chosen> {
        let selection = self.selection.as_ref()?;
        let mut layers = self.layers.iter();
        let layer = layers.find(|layer| layer.drawn.id == selection.layer)?;
        let cells = layer.cells.as_ref();
        let style = match cells.filter(|_| selection.hexagon) {
            Some(cells) => &cells.style,
            None => &layer.drawn.style,
        };
        let (style, opacity) = match layer.drawn.sizes.as_ref().zip(selection.own) {
            Some((sizes, own)) => highlight_sized(style, sizes, own),
            None => (highlight(style), 100),
        };
        // Une entité que ses hexagones remplacent se montre parmi eux.
        let replaced = cells.is_some_and(|cells| selection.hexagon || !cells.shown);
        Some(Chosen {
            layer: match replaced {
                true => beneath(selection.layer),
                false => selection.layer,
            },
            id: HIGHLIGHT,
            style,
            opacity,
        })
    }

    /// Cercles de la couche dont une entité est choisie, reconnus à leur adresse.
    fn chosen_circles(&self) -> Option<*const Circles> {
        let sizes = self.chosen_layer()?.drawn.sizes.as_ref()?;
        Some(Arc::as_ptr(&sizes.circles))
    }

    /// Hexagones de la couche, si l'un d'eux est choisi.
    fn chosen_cells(&self) -> Option<Cells> {
        let hexagon = self.selection.as_ref()?.hexagon;
        self.chosen_layer()?.cells.clone().filter(|_| hexagon)
    }

    fn chosen_layer(&self) -> Option<&MapLayer> {
        let selection = self.selection.as_ref()?;
        let mut layers = self.layers.iter();
        layers.find(|layer| layer.drawn.id == selection.layer)
    }

    /// Donne des hexagones à une couche, ou les lui retire.
    fn set_cells(&mut self, rank: usize, cells: Option<Cells>, upload: &mut impl FnMut(Upload)) {
        let layer = &self.layers[rank];
        let id = beneath(layer.drawn.id);
        let mesh = |cells: &Option<Cells>| cells.as_ref().map(|cells| Arc::as_ptr(&cells.mesh));
        let (before, now) = (mesh(&layer.cells), mesh(&cells));
        if before != now {
            // Même si leurs couleurs restent les mêmes.
            self.dirty = true;
            // Une copie a déjà les mêmes : la carte graphique les garde une seule fois.
            let mut others = self.layers.iter();
            let twin = others.find(|other| mesh(&other.cells) == now);
            match (&cells, twin) {
                (None, _) => upload(Upload::RemoveLayer(id)),
                (Some(_), Some(twin)) => upload(Upload::DuplicateLayer {
                    id: beneath(twin.drawn.id),
                    copy: id,
                }),
                (Some(cells), None) => upload(Upload::Layer(id, cells.mesh.as_ref().clone())),
            }
        }
        self.layers[rank].cells = cells;
    }

    /// Oublie l'entité choisie.
    fn unselect(&mut self, upload: &mut impl FnMut(Upload)) {
        if self.selection.take().is_some() {
            upload(Upload::RemoveLayer(HIGHLIGHT));
        }
    }

    /// Oublie l'entité choisie si elle vient de cette couche.
    fn unselect_in(&mut self, layer: u32, upload: &mut impl FnMut(Upload)) {
        if self.selection.as_ref().is_some_and(|s| s.layer == layer) {
            self.unselect(upload);
        }
    }

    /// Où accrocher la fiche de l'entité choisie.
    fn anchor(&mut self) -> Option<Anchor> {
        let center = self.camera.center[0];
        let selection = self.selection.as_mut()?;
        // Passer le bord du monde fait sauter le centre d'une copie à l'autre : l'entité suit.
        if let Some(place) = &mut selection.place {
            place[0] += (center - selection.center).round();
        }
        selection.center = center;
        let place = selection.place;
        let position = place.and_then(|place| self.camera.world_to_screen(self.view, place));
        Some(Anchor { position })
    }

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

    fn basemap(&self) -> Basemap {
        let chosen = self.backdrop.basemap.clone();
        chosen.unwrap_or(Basemap::for_theme(self.dark))
    }

    /// Couleur de la carte vide et teintes du fond, selon le fond choisi et le thème.
    fn colors(&self) -> ([u8; 3], TileFilter) {
        match (self.basemap(), self.dark) {
            (Basemap::OsmOriginal, _) => (BACKGROUND, TileFilter::None),
            (Basemap::OsmDark, _) => (DARK_BACKGROUND, TileFilter::Dark),
            (_, false) => (BACKGROUND, TileFilter::None),
            (_, true) => (DARK_BACKGROUND, TileFilter::None),
        }
    }

    fn is_animating(&self) -> bool {
        self.zoom.is_active() || self.turn.is_some()
    }

    fn orientation(&self) -> Orientation {
        Orientation {
            bearing: self.camera.bearing.to_degrees(),
            pitch: self.camera.pitch.to_degrees(),
        }
    }

    fn is_3d(&self) -> bool {
        match &self.turn {
            Some(turn) => turn.leads_to_3d(),
            None => self.camera.pitch != 0.0 || self.camera.bearing != 0.0,
        }
    }

    /// Avance les animations de `dt` secondes.
    fn animate(&mut self, dt: f64) {
        self.dirty = true;
        if self.zoom.is_active() {
            self.zoom.step(&mut self.camera, self.view, dt);
        }
        if let Some(turn) = &mut self.turn
            && turn.step(&mut self.camera, self.view, dt)
        {
            self.turn = None;
        }
    }

    /// Coordonnées sous le curseur, dans le système de la carte.
    fn cursor_position(&self) -> Option<[f64; 2]> {
        let world = self.camera.screen_to_world(self.view, self.cursor?);
        let projection = self.camera.projection;
        projection.lon_lat(world)?;
        Some(projection.coordinates(world))
    }

    /// Amène une emprise dans une zone de l'écran.
    fn focus(&mut self, bounds: WorldBounds, Focus { area, zoom }: Focus) {
        self.zoom = ZoomAnimation::default();
        // Une bascule 2D/3D en cours fausserait le cadrage : on la termine.
        if let Some(mut turn) = self.turn.take() {
            turn.step(&mut self.camera, self.view, f64::INFINITY);
        }
        if zoom {
            self.camera.fit(self.view, bounds, area);
        } else {
            let [left, top, right, bottom] = area;
            let center = [0, 1].map(|k| (bounds.min[k] + bounds.max[k]) / 2.0);
            let middle = [(left + right) / 2.0, (top + bottom) / 2.0];
            self.camera.place(self.view, center, middle);
            self.camera.constrain(self.view);
        }
    }

    /// Envoie de nouvelles géométries pour une couche existante.
    fn replace(&mut self, id: u32, mesh: LayerMesh, upload: &mut impl FnMut(Upload)) {
        for layer in self.layers.iter_mut().filter(|l| l.drawn.id == id) {
            layer.bounds = mesh.bounds;
        }
        upload(Upload::Layer(id, mesh));
    }

    fn apply(&mut self, message: Message, mut upload: impl FnMut(Upload)) {
        // Le curseur seul ne change pas la carte, et la liste des couches pas toujours.
        self.dirty |= !matches!(
            message,
            Message::Cursor(_) | Message::ArrangeLayers(_) | Message::Where(_)
        );
        match message {
            Message::Cursor(position) => self.cursor = Some(position),
            Message::ResetView => {
                self.zoom = ZoomAnimation::default();
                self.turn = None;
                self.camera = Camera::new(self.camera.projection);
                self.camera.constrain(self.view);
            }
            Message::Open {
                projection,
                backdrop,
                view,
            } => {
                self.zoom = ZoomAnimation::default();
                self.turn = None;
                self.backdrop = backdrop;
                self.camera = view.map_or(Camera::new(projection), |view| {
                    Camera::from_view(projection, view)
                });
                self.camera.constrain(self.view);
            }
            Message::ShowBasemap(backdrop) => self.backdrop = backdrop,
            Message::SetDark(dark) => self.dark = dark,
            Message::Turn { dx, dy, anchor, at } => {
                self.gestures.extend(at);
                // La main de l'utilisateur l'emporte sur l'animation en cours.
                self.turn = None;
                let bearing = self.camera.bearing + dx * TURN_SPEED;
                let pitch = self.camera.pitch - dy * TILT_SPEED;
                self.camera.orient(self.view, bearing, pitch, anchor);
            }
            Message::Show3d { show, anchor } => {
                let (bearing, pitch) = if show {
                    (self.camera.bearing, MAX_PITCH)
                } else {
                    (0.0, 0.0)
                };
                self.turn = Some(TurnAnimation::new(&self.camera, bearing, pitch, anchor));
            }
            Message::NorthUp { anchor } => {
                // Une bascule 2D/3D en cours garde son but.
                let tilting = self.turn.as_ref().map(TurnAnimation::pitch);
                let pitch = tilting.unwrap_or(self.camera.pitch);
                self.turn = Some(TurnAnimation::new(&self.camera, 0.0, pitch, anchor));
            }
            Message::GoTo {
                axis,
                value,
                anchor: [x, y],
            } => {
                let projection = self.camera.projection;
                let world = self.camera.screen_to_world(self.view, [x, y]);
                let mut place = projection.coordinates(world);
                if let Some(coordinate) = place.get_mut(axis) {
                    *coordinate = value;
                }
                let bounds = WorldBounds::point(projection.locate(place));
                let area = [x, y, x, y];
                self.focus(bounds, Focus { area, zoom: false });
            }
            Message::ShowDemo { anchor } => {
                self.zoom = ZoomAnimation::default();
                self.turn = None;
                self.camera.zoom = DEMO_ZOOM;
                self.camera.bearing = DEMO_BEARING;
                self.camera.pitch = MAX_PITCH;
                let (lon, lat) = DEMO_CENTER;
                let place = self.camera.projection.to_world(lon, lat);
                self.camera.place(self.view, place, anchor);
                self.camera.constrain(self.view);
            }
            Message::Resize {
                width,
                height,
                scale,
            } => self.resize(width, height, scale),
            Message::Gesture(g) => {
                self.gestures.extend(g.at);
                if g.dx != 0.0 || g.dy != 0.0 {
                    let from = [g.x - g.dx, g.y - g.dy];
                    self.camera.pan(self.view, from, [g.x, g.y]);
                }
                if g.zoom != 0.0 {
                    self.zoom.add(&self.camera, g.zoom, [g.x, g.y]);
                }
            }
            Message::Tile(source, event) => upload(Upload::Tile(source, event)),
            Message::AddLayer { id, style, mesh } => {
                self.layers.push(MapLayer {
                    drawn: DrawnLayer {
                        id,
                        style,
                        classes: None,
                        sizes: None,
                        heat: None,
                        opacity: 100,
                    },
                    cells: None,
                    labels: None,
                    bounds: mesh.bounds,
                    visible: true,
                    images: None,
                });
                upload(Upload::Layer(id, mesh));
            }
            Message::ReplaceLayer { id, mesh } => {
                self.unselect_in(id, &mut upload);
                self.replace(id, mesh, &mut upload);
            }
            Message::SetProjection { projection, meshes } => {
                self.unselect(&mut upload);
                self.zoom = ZoomAnimation::default();
                self.camera.switch(self.view, projection);
                for (ids, mesh) in meshes {
                    let (Some((first, copies)), bounds) = (ids.split_first(), mesh.bounds) else {
                        continue;
                    };
                    self.replace(*first, mesh, &mut upload);
                    for copy in copies {
                        for layer in self.layers.iter_mut().filter(|l| l.drawn.id == *copy) {
                            layer.bounds = bounds;
                        }
                        let (id, copy) = (*first, *copy);
                        upload(Upload::DuplicateLayer { id, copy });
                    }
                }
            }
            Message::DuplicateLayer { id, copy } => {
                if let Some(rank) = self.layers.iter().position(|l| l.drawn.id == id) {
                    let mut layer = self.layers[rank].clone();
                    layer.drawn.id = copy;
                    // Les siens arrivent avec son aspect.
                    layer.cells = None;
                    match self.layers.iter_mut().find(|l| l.drawn.id == copy) {
                        Some(there) => there.bounds = layer.bounds,
                        None => self.layers.insert(rank + 1, layer),
                    }
                    self.unselect_in(copy, &mut upload);
                    upload(Upload::DuplicateLayer { id, copy });
                }
            }
            Message::RemoveLayer(id) => {
                if let Some(rank) = self.layers.iter().position(|l| l.drawn.id == id) {
                    self.set_cells(rank, None, &mut upload);
                    self.layers.remove(rank);
                }
                upload(Upload::RemoveLayer(id));
            }
            Message::Names(naming) => upload(Upload::Names(naming)),
            Message::ArrangeLayers(placed) => {
                let state = |map: &Self| {
                    let drawn = map.drawn_layers();
                    (map.drawn_images(&drawn), drawn)
                };
                let before = state(self);
                // Une couche d'images n'a rien à envoyer à la carte graphique : elle va et vient avec
                // cette liste.
                let of_images = |id| {
                    let mut placed = placed.iter();
                    placed.any(|place| place.id == id && place.images.is_some())
                };
                (self.layers).retain(|layer| layer.images.is_none() || of_images(layer.drawn.id));
                for place in placed.iter().filter(|place| place.images.is_some()) {
                    if !self.layers.iter().any(|layer| layer.drawn.id == place.id) {
                        self.layers.push(MapLayer::of_images(place.id));
                    }
                }
                let (circles, cells) = (self.chosen_circles(), self.chosen_cells());
                let rank = |id| placed.iter().position(|place| place.id == id);
                self.layers.sort_by_key(|layer| rank(layer.drawn.id));
                for own in 0..self.layers.len() {
                    let layer = &mut self.layers[own];
                    let Some(rank) = rank(layer.drawn.id) else {
                        continue;
                    };
                    let place = placed[rank].clone();
                    layer.visible = place.visible;
                    layer.drawn.opacity = place.opacity;
                    layer.images = place.images;
                    match place.labels {
                        Caption::None => layer.labels = None,
                        Caption::Shown(labels) => layer.labels = Some(labels),
                        Caption::Awaited => {}
                    }
                    let (mut classes, mut sizes, mut heat, mut cells) = (None, None, None, None);
                    match place.paint {
                        Paint::Plain => {}
                        Paint::Classes(all) => classes = Some(all),
                        Paint::Sized(all, own) => (classes, sizes) = (Some(all), Some(own)),
                        Paint::Heat(own) => heat = Some(own),
                        Paint::Hexagons(own) => cells = Some(own),
                        Paint::Awaited => continue,
                    }
                    layer.drawn.style = place.style;
                    (layer.drawn.classes, layer.drawn.sizes) = (classes, sizes);
                    layer.drawn.heat = heat;
                    self.set_cells(own, cells, &mut upload);
                }
                // Une entité choisie est dessinée d'après les cercles d'avant, et la fiche d'un
                // hexagone dit ce qu'il contenait.
                let same = match (&cells, self.chosen_cells()) {
                    (Some(before), Some(now)) => before.same(&now),
                    (None, None) => true,
                    _ => false,
                };
                if self.chosen_circles() != circles || !same {
                    self.unselect(&mut upload);
                }
                self.dirty |= state(self) != before;
            }
            Message::ShowLayers { ids, area } => {
                let shown = self.layers.iter();
                let bounds = shown
                    .filter(|layer| ids.contains(&layer.drawn.id))
                    .filter_map(|layer| {
                        let images = || layer.images.as_ref()?.bounds(self.camera.projection);
                        layer.bounds.or_else(images)
                    })
                    .reduce(WorldBounds::union);
                if let Some(bounds) = bounds {
                    self.focus(bounds, Focus { area, zoom: true });
                }
            }
            Message::Where(sender) => {
                let _ = sender.send((self.camera, self.view));
            }
            Message::Select {
                layer,
                hexagon,
                place,
                mesh,
                own,
                focus,
            } => {
                if let Some((bounds, focus)) = mesh.bounds.zip(focus) {
                    self.focus(bounds, focus);
                }
                self.selection = Some(Selection {
                    layer,
                    hexagon,
                    place,
                    center: self.camera.center[0],
                    own,
                });
                upload(Upload::Layer(HIGHLIGHT, mesh));
            }
            Message::Unselect => self.unselect(&mut upload),
        }
        // Une couche retirée emporte son entité choisie. Une couche cachée aussi, pour fermer la
        // fiche, sauf si l'entité vient de la table, qui reste ouverte.
        if let Some(Selection { layer, place, .. }) = &self.selection {
            let mut layers = self.layers.iter();
            if !layers.any(|l| l.drawn.id == *layer && (l.is_seen() || place.is_none())) {
                self.unselect(&mut upload);
            }
        }
    }
}

fn run(
    app: &AppHandle,
    window: WebviewWindow,
    receiver: &Receiver<Message>,
    mut feeds: Feeds,
    stats: &Mutex<RenderStats>,
    recorder: &Mutex<Option<Recorder>>,
    away: &Away,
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
    let descriptor = wgpu::DeviceDescriptor {
        // La mémoire graphique se réserve par petits blocs, de 8 à 64 Mo. Ceux de 128 Mo et plus,
        // pris par défaut, figeaient la carte 0,4 s en pleine ouverture d'une couche.
        memory_hints: wgpu::MemoryHints::MemoryUsage,
        ..Default::default()
    };
    let (device, queue) =
        pollster::block_on(adapter.request_device(&descriptor)).map_err(|_| "no_device")?;

    let mut config = surface
        .get_default_config(&adapter, size.width.max(1), size.height.max(1))
        .ok_or("surface_unsupported")?;
    // On dessine en sRGB pour que les couleurs correspondent à celles des maquettes.
    let view_format = config.format.add_srgb_suffix();
    config.view_formats = vec![view_format];
    config.present_mode = wgpu::PresentMode::AutoVsync;
    surface.configure(&device, &config);

    let mut renderer = Renderer::new(&device, &queue, view_format);
    let info = adapter.get_info();
    {
        let mut s = stats.lock().unwrap();
        s.adapter = info.name;
        s.backend = format!("{:?}", info.backend);
    }

    let mut map = MapState::new(scale);
    map.resize(size.width.max(1), size.height.max(1), scale);

    // On ne dessine que si quelque chose change : message reçu ou zoom en cours.
    let mut last_troubles = Troubles::default();
    let mut last_step = Instant::now();
    let mut last_stats: Option<Instant> = None;
    let mut last_cursor: Option<[f64; 2]> = None;
    let mut last_scale = 0.0;
    let mut last_names = map.wanted_names();
    let mut last_orientation = map.orientation();
    let mut last_anchor: Option<Anchor> = None;
    let mut last_view = (map.camera, map.view);
    loop {
        let mut messages = Vec::new();
        if !map.dirty && !map.is_animating() {
            let received = if feeds.missing() == 0 {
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
            map.apply(message, |upload| match upload {
                Upload::Tile(source, event) => {
                    if let Some((id, image)) = feeds.receive(source, event) {
                        renderer.add_tile(&device, &queue, source, id, &image);
                    }
                }
                Upload::Layer(id, mesh) => renderer.add_layer(&device, id, mesh),
                Upload::Names(naming) => renderer.show_names(&device, &queue, naming, true),
                Upload::DuplicateLayer { id, copy } => renderer.duplicate_layer(&device, id, copy),
                Upload::RemoveLayer(id) => renderer.remove_layer(id),
            });
        }
        let now = Instant::now();
        if map.is_animating() {
            map.animate((now - last_step).as_secs_f64().clamp(0.004, 0.05));
        }
        last_step = now;

        let scale = map.camera.scale();
        if scale != last_scale {
            last_scale = scale;
            let _ = away.scales.send(scale);
        }
        let wanted = map.wanted_names();
        // Sans étiquettes, il n'y a rien à demander, sauf d'effacer les dernières.
        if wanted != last_names && !(wanted.layers.is_empty() && last_names.layers.is_empty()) {
            last_names = wanted.clone();
            let _ = away.views.send(wanted);
        }
        let cursor = map.cursor_position();
        if cursor != last_cursor {
            last_cursor = cursor;
            let _ = app.emit("cursor", cursor);
        }
        // À chaque image, et non avec les mesures : la boussole suit la carte sans retard.
        let orientation = map.orientation();
        if orientation != last_orientation {
            last_orientation = orientation;
            let _ = app.emit("orientation", orientation);
        }
        let anchor = map.anchor();
        if anchor != last_anchor {
            last_anchor = anchor;
            let _ = app.emit("anchor", anchor);
        }
        if !map.dirty {
            continue;
        }
        map.dirty = false;

        for source in feeds.follow(&map.services()) {
            renderer.forget_tiles(source);
        }
        let base = map.base();
        let drawn = map.drawn_layers();
        let images = map.drawn_images(&drawn);
        let seen = images.iter().map(|(online, ..)| online.clone());
        let seen: Vec<_> = base.iter().cloned().chain(seen).collect();
        let eye = (&map.camera, map.view);
        feeds.look(&seen, eye, |source, id| renderer.has_tile(source, id));
        let troubles = map.troubles(&feeds);
        if troubles != last_troubles {
            last_troubles = troubles.clone();
            let _ = app.emit("services-trouble", troubles);
        }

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
        // Une grosse couche part en plusieurs images : la carte reste fluide pendant ce temps.
        let sending = renderer.upload_layers(&device, &queue, UPLOAD_BUDGET);
        // Des étiquettes peuvent être en train de paraître ou de disparaître.
        map.dirty = sending || renderer.is_fading();
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(view_format),
            ..Default::default()
        });
        let (background, filter) = map.colors();
        let images = images.iter().map(|(online, opacity, above)| DrawnImages {
            tiles: feeds.tiles(Some(online)),
            above: *above,
            opacity: *opacity,
        });
        let scene = Scene {
            background,
            filter,
            matrix: map.camera.matrix(map.view),
            base: feeds.tiles(base.as_deref()),
            images: &images.collect::<Vec<_>>(),
            ground: &map.camera.ground_view(map.view),
            layers: &drawn,
            chosen: map.chosen(),
            blocks: &map.camera.local_blocks(&map.blocks),
        };
        renderer.render(&device, &queue, &view, &scene);
        queue.present(frame);
        let work = started.elapsed().as_secs_f64() * 1000.0;
        if let Some(recorder) = recorder.lock().unwrap().as_mut() {
            let shown = now_ms();
            let ages = map.gestures.iter().map(|at| shown - at);
            recorder.frame(Instant::now(), work, ages);
        }
        map.gestures.clear();

        let snapshot = {
            let mut s = stats.lock().unwrap();
            (s.width, s.height) = (width, height);
            s.frame_ms = work;
            s.frames += 1;
            s.zoom = map.camera.zoom;
            s.meters_per_pixel = map.camera.meters_per_pixel();
            s.scale = map.camera.scale();
            s.pending_tiles = feeds.missing();
            s.network_error = last_troubles.is_offline();
            s.basemap = map.basemap();
            s.crs = map.camera.projection.code();
            s.orientation = orientation;
            s.is_3d = map.is_3d();
            s.clone()
        };
        // La dernière image d'un mouvement est toujours signalée ; les autres, dix fois par seconde.
        if !(map.dirty || map.is_animating())
            || last_stats.is_none_or(|t| t.elapsed() >= STATS_INTERVAL)
        {
            last_stats = Some(Instant::now());
            let _ = app.emit("render-stats", snapshot);
            // La table suit ce qui se voit à l'écran.
            if last_view != (map.camera, map.view) {
                last_view = (map.camera, map.view);
                let _ = app.emit("view-moved", ());
            }
        }
    }
}

/// Sans image à présenter, rien ne rythme la boucle : on évite de tourner à vide.
fn wait_if_animating(map: &MapState) {
    if map.is_animating() {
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

#[cfg(test)]
mod tests {
    use super::*;
    use gisele_core::crs::{Crs, Placer};
    use gisele_core::labels::{Anchors, Choice};
    use gisele_core::layer::VectorData;
    use gisele_render::{Classes, Shapes, Span, Symbols, Wording};

    fn mesh(data: &VectorData, projection: Projection) -> LayerMesh {
        LayerMesh::new(data, None, &Placer::new(Crs::WGS_84, projection)).unwrap()
    }

    #[test]
    fn layers_can_be_copied_hidden_and_removed() {
        let mut map = MapState::new(1.0);
        let mut uploads = Vec::new();
        let data = VectorData {
            points: vec![[4.8, 43.9]],
            ..VectorData::default()
        };
        let mut messages: Vec<Message> = (0..2)
            .map(|id| Message::AddLayer {
                id,
                style: LayerStyle::new([id as u8; 3]),
                mesh: mesh(&data, Projection::WebMercator),
            })
            .collect();
        messages.push(Message::DuplicateLayer { id: 0, copy: 2 });
        for message in messages {
            map.apply(message, |upload| uploads.push(upload));
        }
        let drawn = |map: &MapState| -> Vec<(u32, u8)> {
            let layers = map.drawn_layers();
            layers.iter().map(|l| (l.id, l.style.color[0])).collect()
        };
        assert_eq!(
            drawn(&map),
            [(0, 0), (2, 0), (1, 1)],
            "copie sur l'original"
        );

        // Le fichier est relu : la couche et sa copie, déjà là, changent de géométries.
        let far = VectorData {
            points: vec![[-61.5, 16.2]],
            ..VectorData::default()
        };
        let mesh = mesh(&far, Projection::WebMercator);
        let bounds = mesh.bounds;
        let mut count = 0;
        for message in [
            Message::ReplaceLayer { id: 0, mesh },
            Message::DuplicateLayer { id: 0, copy: 2 },
        ] {
            map.apply(message, |_| count += 1);
        }
        assert_eq!(count, 2);
        assert_eq!(drawn(&map), [(0, 0), (2, 0), (1, 1)]);
        let moved = |id| map.layers.iter().find(|l| l.drawn.id == id).unwrap().bounds == bounds;
        assert_eq!([0, 2, 1].map(moved), [true, true, false]);

        // Vrai si la carte doit être redessinée.
        let arrange = |map: &mut MapState, places: [(u32, bool, u8); 3]| {
            map.dirty = false;
            let placed = places.map(|(id, visible, opacity)| Placed {
                id,
                style: LayerStyle::new([id as u8 % 2; 3]),
                paint: Paint::Plain,
                labels: Caption::None,
                visible,
                opacity,
                images: None,
            });
            map.apply(Message::ArrangeLayers(placed.into()), |_| {
                panic!("ranger les couches n'envoie rien à la carte graphique")
            });
            map.dirty
        };
        let all = [(0, true, 100), (2, true, 100), (1, true, 100)];
        assert!(!arrange(&mut map, all), "rien n'a changé");
        assert!(arrange(
            &mut map,
            [(0, false, 100), (2, true, 100), (1, true, 100)]
        ));
        assert_eq!(drawn(&map), [(2, 0), (1, 1)], "cachée");
        assert!(arrange(
            &mut map,
            [(0, true, 0), (2, true, 40), (1, true, 100)]
        ));
        assert_eq!(drawn(&map), [(2, 0), (1, 1)], "invisible à 0 %");
        assert_eq!(map.drawn_layers()[0].opacity, 40);
        assert!(arrange(
            &mut map,
            [(2, true, 100), (1, true, 100), (0, true, 100)]
        ));
        assert_eq!(drawn(&map), [(2, 0), (1, 1), (0, 0)], "tout en haut");

        // Changer l'aspect d'une couche redessine, sans renvoyer ses géométries.
        let mut style = map.drawn_layers()[0].style;
        style.outline_width = 4.0;
        let placed = map.layers.iter().map(|layer| Placed {
            id: layer.drawn.id,
            style: if layer.drawn.id == 2 {
                style
            } else {
                layer.drawn.style
            },
            paint: Paint::Plain,
            labels: Caption::None,
            visible: true,
            opacity: 100,
            images: None,
        });
        let placed = placed.collect();
        map.dirty = false;
        map.apply(Message::ArrangeLayers(placed), |_| panic!());
        assert!(map.dirty);
        assert_eq!(map.drawn_layers()[0].style, style);

        map.apply(Message::RemoveLayer(0), |upload| uploads.push(upload));
        assert_eq!(drawn(&map), [(2, 0), (1, 1)]);
        assert!(matches!(uploads.last(), Some(Upload::RemoveLayer(0))));

        // Une couche retirée entre-temps : rien à copier, et rien n'est envoyé.
        map.apply(Message::DuplicateLayer { id: 0, copy: 3 }, |_| panic!());
        assert_eq!(drawn(&map).len(), 2);
    }

    #[test]
    fn north_comes_back_up_without_changing_the_tilt() {
        let mut map = MapState::new(1.0);
        map.resize(1280, 800, 1.0);
        let anchor = [640.0, 400.0];
        let finish = |map: &mut MapState| {
            while map.is_animating() {
                map.animate(0.016);
            }
            (map.camera.bearing, map.camera.pitch)
        };
        let turned = |map: &mut MapState, pitch: f64| {
            map.camera.orient(map.view, 2.0, pitch, anchor);
        };
        for pitch in [0.0, 0.5] {
            turned(&mut map, pitch);
            map.apply(Message::NorthUp { anchor }, |_| {});
            assert_eq!(map.is_3d(), pitch > 0.0);
            assert_eq!(finish(&mut map), (0.0, pitch));
        }
        // Pendant la bascule en 3D, l'inclinaison va jusqu'au bout.
        turned(&mut map, 0.0);
        map.apply(Message::Show3d { show: true, anchor }, |_| {});
        map.animate(0.1);
        map.apply(Message::NorthUp { anchor }, |_| {});
        assert_eq!(finish(&mut map), (0.0, MAX_PITCH));
    }

    #[test]
    fn names_are_chosen_for_what_the_map_shows() {
        let mut map = MapState::new(1.0);
        map.resize(1280, 800, 1.0);
        let mut data = VectorData {
            points: vec![[2.0, 47.0]],
            ..VectorData::default()
        };
        data.close_feature();
        let style = LayerStyle::new([0; 3]);
        let add = |map: &mut MapState, id| {
            let new = mesh(&data, Projection::WebMercator);
            map.apply(
                Message::AddLayer {
                    id,
                    style,
                    mesh: new,
                },
                |_| {},
            );
        };
        add(&mut map, 4);
        add(&mut map, 7);
        let labels = |projection| {
            let placer = Placer::new(Crs::WGS_84, projection);
            let seats = gisele_core::center::seats(&data, Crs::WGS_84);
            let settings = r#"{"font":"?","weight":400,"size":12,"color":[0,0,0],"halo":[0,0,0],"haloWidth":1}"#;
            Caption::Shown(LayerLabels {
                layer: 7,
                style: serde_json::from_str(settings).unwrap(),
                anchors: Arc::new(Anchors::new(&data, &seats, &Choice::ALL, &placer)),
                wording: Wording(Arc::new(|_| "Bourges".into())),
                symbols: Symbols {
                    points: Span::All(6.0),
                    lines: Span::All(2.0),
                },
                shapes: Shapes {
                    data: Arc::new(data.clone()),
                    crs: Crs::WGS_84,
                },
            })
        };
        let arrange = |map: &mut MapState, visible: bool, labels: Caption| {
            let captions = [(4, Caption::None), (7, labels)];
            let placed = captions.map(|(id, labels)| Placed {
                id,
                style,
                paint: Paint::Plain,
                labels,
                visible,
                opacity: 100,
                images: None,
            });
            map.apply(Message::ArrangeLayers(placed.into()), |_| {});
            map.wanted_names().layers.len()
        };
        let mercator = labels(Projection::WebMercator);
        assert_eq!(arrange(&mut map, true, mercator.clone()), 1);
        // En attendant les nouvelles, les anciennes restent. Couche cachée : plus aucune.
        assert_eq!(arrange(&mut map, true, Caption::Awaited), 1);
        assert_eq!(arrange(&mut map, false, Caption::Awaited), 0);
        assert_eq!(arrange(&mut map, true, Caption::None), 0);
        // Des lieux placés dans une autre projection n'iraient pas sur cette carte.
        assert_eq!(arrange(&mut map, true, labels(Projection::Lambert93)), 0);

        // En dehors des zooms choisis, aucune étiquette.
        let Caption::Shown(mut far) = mercator.clone() else {
            unreachable!()
        };
        far.style.zooms = [map.camera.zoom as f32 + 1.0, 20.0];
        assert_eq!(arrange(&mut map, true, Caption::Shown(far)), 0);

        // Le fil à part répond à la dernière vue demandée.
        arrange(&mut map, true, mercator);
        let ((views, requests), (sender, names)) = (mpsc::channel(), mpsc::channel());
        let mut elsewhere = map.wanted_names();
        elsewhere.layers.clear();
        for request in [elsewhere, map.wanted_names()] {
            views.send(request).unwrap();
        }
        drop(views);
        choose_names(&requests, &sender);
        drop(sender);
        let found: Vec<usize> = names
            .iter()
            .map(|message| match message {
                Message::Names(naming) => naming.names.len(),
                _ => panic!("des étiquettes"),
            })
            .collect();
        assert_eq!(found, [1]);
    }

    #[test]
    fn hexagons_are_drawn_as_a_layer_beneath_their_own() {
        let mut map = MapState::new(1.0);
        map.resize(1280, 800, 1.0);
        let shape = VectorData {
            points: vec![[2.0, 47.0]],
            ..VectorData::default()
        };
        let mercator = Projection::WebMercator;
        let style = LayerStyle::new([0; 3]);
        let new = mesh(&shape, mercator);
        let message = Message::AddLayer {
            id: 4,
            style,
            mesh: new,
        };
        map.apply(message, |_| {});
        map.apply(Message::DuplicateLayer { id: 4, copy: 7 }, |_| {});
        let cells = Cells {
            mesh: Arc::new(mesh(&shape, mercator)),
            values: Arc::new(vec![1.0]),
            classes: Classes {
                of: Arc::new(vec![0]),
                tints: Arc::new(Vec::new()),
            },
            style: LayerStyle::new([9; 3]),
            shown: false,
            projection: mercator,
        };
        let show = |map: &mut MapState, paints: [Paint; 2]| {
            let placed = [4, 7].into_iter().zip(paints).map(|(id, paint)| Placed {
                id,
                style,
                paint,
                labels: Caption::None,
                visible: true,
                opacity: 100,
                images: None,
            });
            let mut sent = Vec::new();
            map.apply(Message::ArrangeLayers(placed.collect()), |upload| {
                sent.push(match upload {
                    Upload::Layer(id, _) => ("new", id),
                    Upload::DuplicateLayer { copy, .. } => ("copy", copy),
                    Upload::RemoveLayer(id) => ("gone", id),
                    Upload::Tile(..) | Upload::Names(_) => panic!("rien d'autre"),
                });
            });
            let drawn = map.drawn_layers();
            (sent, drawn.iter().map(|layer| layer.id).collect::<Vec<_>>())
        };
        let both = [cells.clone(), cells.clone()].map(Paint::Hexagons);
        let (sent, drawn) = show(&mut map, both.clone());
        assert_eq!(sent, [("new", beneath(4)), ("copy", beneath(7))]);
        assert_eq!(
            drawn,
            [beneath(4), beneath(7)],
            "à la place de leurs points"
        );
        assert_eq!(map.drawn_layers()[0].style, cells.style);

        // Une entité choisie dans la table se montre parmi eux.
        let select = |map: &mut MapState, hexagon| {
            let message = Message::Select {
                layer: 4,
                hexagon,
                place: None,
                mesh: mesh(&shape, mercator),
                own: None,
                focus: None,
            };
            map.apply(message, |_| {});
            map.chosen().unwrap()
        };
        assert_eq!(select(&mut map, false).layer, beneath(4));
        let shown = Cells {
            shown: true,
            style: LayerStyle::new([7; 3]),
            ..cells.clone()
        };
        let (sent, drawn) = show(&mut map, [Paint::Hexagons(shown), Paint::Awaited]);
        assert_eq!(sent, [], "les mêmes hexagones, dans un autre aspect");
        assert_eq!(drawn, [beneath(4), 4, beneath(7)]);
        assert_eq!(map.chosen().unwrap().layer, 4);
        assert_eq!(select(&mut map, true).layer, beneath(4));

        // D'autres nombres : la fiche de l'hexagone choisi se ferme.
        let counted = Cells {
            values: Arc::new(vec![2.0]),
            ..cells.clone()
        };
        let (sent, _) = show(&mut map, [Paint::Hexagons(counted), both[1].clone()]);
        assert_eq!(sent, [("gone", HIGHLIGHT)]);
        assert!(map.chosen().is_none());

        // Une classe cachée retire des hexagones sans changer aucune couleur.
        map.dirty = false;
        let fewer = Cells {
            mesh: Arc::new(mesh(&shape, mercator)),
            ..cells.clone()
        };
        let (sent, _) = show(&mut map, [both[0].clone(), Paint::Hexagons(fewer)]);
        assert_eq!(sent, [("new", beneath(7))]);
        assert!(map.dirty);

        // Placés pour une autre projection, ils attendent.
        let lambert = Cells {
            projection: Projection::Lambert93,
            ..cells.clone()
        };
        let (_, drawn) = show(&mut map, [Paint::Hexagons(lambert), both[1].clone()]);
        assert_eq!(drawn, [beneath(7)]);

        let (sent, drawn) = show(&mut map, [Paint::Plain, both[1].clone()]);
        assert_eq!(
            (sent, drawn),
            (vec![("gone", beneath(4))], vec![4, beneath(7)])
        );
        let mut gone = Vec::new();
        map.apply(Message::RemoveLayer(7), |upload| {
            if let Upload::RemoveLayer(id) = upload {
                gone.push(id);
            }
        });
        assert_eq!(gone, [beneath(7), 7]);
    }

    #[test]
    fn a_new_projection_moves_every_layer_at_once() {
        let mut map = MapState::new(1.0);
        map.resize(1280, 800, 1.0);
        let apt = VectorData {
            points: vec![[5.4, 43.9]],
            ..VectorData::default()
        };
        let antarctica = VectorData {
            points: vec![[55.5, -75.0]],
            ..VectorData::default()
        };
        for (id, data) in [(0, &apt), (1, &antarctica)] {
            let style = LayerStyle::new([0; 3]);
            let mesh = mesh(data, Projection::WebMercator);
            map.apply(Message::AddLayer { id, style, mesh }, |_| {});
        }
        map.apply(Message::DuplicateLayer { id: 0, copy: 2 }, |_| {});

        let lambert = Projection::Lambert93;
        let meshes = vec![
            (vec![0, 2], mesh(&apt, lambert)),
            (vec![1], mesh(&antarctica, lambert)),
        ];
        let mut uploads = Vec::new();
        let message = Message::SetProjection {
            projection: lambert,
            meshes,
        };
        map.apply(message, |upload| uploads.push(upload));
        let expected = lambert.to_world(5.4, 43.9);
        let bounds: Vec<_> = map.layers.iter().map(|l| l.bounds.map(|b| b.min)).collect();
        assert_eq!(bounds, [Some(expected), Some(expected), None]);
        assert!(matches!(
            uploads[..],
            [
                Upload::Layer(0, _),
                Upload::DuplicateLayer { id: 0, copy: 2 },
                Upload::Layer(1, _)
            ]
        ));

        // Cadrer sur tout : la couche hors de la carte ne compte pas.
        let area = [0.0, 0.0, 1280.0, 800.0];
        let ids = vec![0, 1, 2];
        map.apply(Message::ShowLayers { ids, area }, |_| {});
        map.cursor = Some([640.0, 400.0]);
        let [x, y] = map.cursor_position().unwrap();
        assert!((x - 892_802.9).abs() < 1.0 && (y - 6_314_151.9).abs() < 1.0);
    }

    #[test]
    fn a_typed_coordinate_moves_the_map() {
        for (projection, axis, value) in [
            (Projection::Lambert93, 0, 892_802.0),
            (Projection::WebMercator, 1, 5_452_000.0),
            (Projection::Wgs84, 0, 5.4),
        ] {
            let mut map = MapState::new(1.0);
            map.resize(1280, 800, 1.0);
            let view = View {
                center: [2.35, 48.85],
                zoom: 11.0,
                bearing: 30.0,
                pitch: 40.0,
            };
            map.camera = Camera::from_view(projection, view);
            let anchor = [800.0, 500.0];
            map.cursor = Some(anchor);
            let before = map.cursor_position().unwrap();
            let message = Message::GoTo {
                axis,
                value,
                anchor,
            };
            map.apply(message, |_| {});
            let after = map.cursor_position().unwrap();
            assert!((after[axis] - value).abs() < 1e-6, "{projection:?}");
            let other = 1 - axis;
            assert!((after[other] - before[other]).abs() < 1e-6);
            assert!((map.camera.zoom - 11.0).abs() < 1e-9);
        }
    }

    #[test]
    fn another_project_brings_its_own_view() {
        let mut map = MapState::new(1.0);
        map.resize(1280, 800, 1.0);
        map.apply(Message::SetDark(true), |_| {});
        let anchor = [640.0, 400.0];
        map.apply(Message::Show3d { show: true, anchor }, |_| {});
        let view = View {
            center: [5.4, 43.9],
            zoom: 12.0,
            bearing: 30.0,
            pitch: 0.0,
        };
        let open = |basemap, view| Message::Open {
            projection: Projection::Lambert93,
            backdrop: Backdrop {
                basemap,
                online: None,
            },
            view,
        };
        map.apply(open(Some(Basemap::None), Some(view)), |_| {});
        assert!(!map.is_animating(), "la bascule en 3D est oubliée");
        assert_eq!(map.basemap(), Basemap::None);
        map.cursor = Some(anchor);
        let [x, y] = map.cursor_position().unwrap();
        assert!((x - 892_802.9).abs() < 1.0 && (y - 6_314_151.9).abs() < 1.0);
        assert!((map.orientation().bearing - 30.0).abs() < 1e-9);

        map.apply(open(None, None), |_| {});
        assert_eq!(map.camera, Camera::new(Projection::Lambert93));
        assert_eq!(map.basemap(), Basemap::OsmDark, "celui du thème");

        // Choisi, un fond garde ses teintes dans les deux thèmes.
        for (basemap, filter) in [
            (Basemap::OsmOriginal, TileFilter::None),
            (Basemap::OsmDark, TileFilter::Dark),
        ] {
            map.apply(open(Some(basemap), None), |_| {});
            let before = map.colors();
            map.apply(Message::SetDark(!map.dark), |_| {});
            assert_eq!(map.colors(), before);
            assert_eq!(before.1, filter);
        }
    }

    #[test]
    fn the_chosen_feature_follows_its_layer_and_the_view() {
        let mut map = MapState::new(1.0);
        map.resize(1280, 800, 1.0);
        let fiji = VectorData {
            points: vec![[179.0, -17.0]],
            ..VectorData::default()
        };
        let mesh = || mesh(&fiji, Projection::WebMercator);
        let mut style = LayerStyle::new([10; 3]);
        let placed = |visible, style| Placed {
            id: 4,
            style,
            paint: Paint::Plain,
            labels: Caption::None,
            visible,
            opacity: 100,
            images: None,
        };
        map.apply(
            Message::AddLayer {
                id: 4,
                style,
                mesh: mesh(),
            },
            |_| {},
        );
        let place = Projection::WebMercator.to_world(179.0, -17.0);
        let select = |map: &mut MapState, layer| {
            let select = Message::Select {
                layer,
                hexagon: false,
                place: Some(place),
                mesh: mesh(),
                own: None,
                focus: None,
            };
            map.apply(select, |_| {});
        };
        assert_eq!(map.anchor(), None);
        select(&mut map, 7);
        assert_eq!(map.anchor(), None, "couche retirée entre-temps");
        select(&mut map, 4);
        assert_eq!(map.chosen().map(|chosen| chosen.layer), Some(4));

        // Elle suit l'aspect de sa couche.
        style.point_size = 20.0;
        map.apply(Message::ArrangeLayers(vec![placed(true, style)]), |_| {});
        assert_eq!(map.chosen().unwrap().style.point_size, 20.0);

        // La fiche reste sur l'entité, même quand la vue passe le 180e méridien.
        map.camera.zoom = 4.0;
        map.camera.center = place;
        let at = |map: &mut MapState| map.anchor().unwrap().position.unwrap();
        assert_eq!(at(&mut map), [640.0, 400.0]);
        for step in 1..5 {
            let gesture = Gesture {
                dx: -100.0,
                dy: 0.0,
                zoom: 0.0,
                x: 500.0,
                y: 400.0,
                at: None,
            };
            map.apply(Message::Gesture(gesture), |_| {});
            let [x, y] = at(&mut map);
            assert!(
                (x - (640.0 - 100.0 * f64::from(step))).abs() < 1e-6 && (y - 400.0).abs() < 1e-6
            );
        }
        assert!(map.camera.center[0] < 0.5, "de l'autre côté");

        // Cachée ou replacée, la couche emporte la sélection et ce qui la montre.
        let mut removed = Vec::new();
        let mut note = |upload| {
            if let Upload::RemoveLayer(id) = upload {
                removed.push(id);
            }
        };
        map.apply(
            Message::ArrangeLayers(vec![placed(false, style)]),
            &mut note,
        );
        assert!(map.anchor().is_none() && map.chosen().is_none());
        map.apply(Message::ArrangeLayers(vec![placed(true, style)]), &mut note);
        assert_eq!(removed, [HIGHLIGHT]);
        for message in [
            Message::Unselect,
            Message::RemoveLayer(4),
            Message::ReplaceLayer {
                id: 4,
                mesh: mesh(),
            },
            Message::SetProjection {
                projection: Projection::Lambert93,
                meshes: Vec::new(),
            },
        ] {
            let mut map = MapState::new(1.0);
            let layer = Message::AddLayer {
                id: 4,
                style,
                mesh: mesh(),
            };
            map.apply(layer, |_| {});
            select(&mut map, 4);
            assert!(map.anchor().is_some());
            map.apply(message, |_| {});
            assert_eq!(map.anchor(), None);
        }
    }

    /// Une entité choisie dans la table vient à l'écran, et la couche cachée ne l'oublie pas.
    #[test]
    fn a_feature_chosen_in_the_table_comes_into_view() {
        let mut map = MapState::new(1.0);
        map.resize(1280, 800, 1.0);
        map.camera.zoom = 9.0;
        let data = VectorData {
            lines: vec![vec![[5.0, 44.0], [5.2, 44.2]]],
            ..VectorData::default()
        };
        let mesh = || mesh(&data, Projection::WebMercator);
        let style = LayerStyle::new([10; 3]);
        let layer = Message::AddLayer {
            id: 4,
            style,
            mesh: mesh(),
        };
        map.apply(layer, |_| {});
        let area = [400.0, 100.0, 1200.0, 500.0];
        let mut select = |zoom: Option<bool>| {
            let select = Message::Select {
                layer: 4,
                hexagon: false,
                place: None,
                mesh: mesh(),
                own: None,
                focus: zoom.map(|zoom| Focus { area, zoom }),
            };
            map.apply(select, |_| {});
            let ends = [[5.0, 44.0], [5.2, 44.2]].map(|[lon, lat]| {
                let place = Projection::WebMercator.to_world(lon, lat);
                map.camera.world_to_screen(map.view, place).unwrap()
            });
            let middle = [0, 1].map(|k| (ends[0][k] + ends[1][k]) / 2.0);
            (map.camera.zoom, middle, ends[1][0] - ends[0][0])
        };
        let far = select(None).1;
        assert!(far[0] > 1280.0 || far[1] < 0.0, "hors de vue au départ");
        let (zoom, [x, y], _) = select(Some(false));
        assert_eq!(zoom, 9.0, "la carte glisse sans changer de zoom");
        assert!((x - 800.0).abs() < 1.0 && (y - 300.0).abs() < 1.0);
        let (zoom, [x, y], width) = select(Some(true));
        assert!(zoom > 9.0 && width > 200.0);
        assert!((x - 800.0).abs() < 1.0 && (y - 300.0).abs() < 1.0);

        assert_eq!(map.anchor(), Some(Anchor { position: None }), "sans fiche");
        let hidden = Placed {
            id: 4,
            style,
            paint: Paint::Plain,
            labels: Caption::None,
            visible: false,
            opacity: 100,
            images: None,
        };
        map.apply(Message::ArrangeLayers(vec![hidden]), |_| {});
        assert!(map.anchor().is_some() && map.drawn_layers().is_empty());
    }

    #[test]
    fn images_take_their_place_among_the_layers() {
        let mut map = MapState::new(1.0);
        let style = LayerStyle::new([0; 3]);
        for id in [1, 2] {
            let data = VectorData {
                points: vec![[2.0, 46.0]],
                ..VectorData::default()
            };
            let mesh = mesh(&data, Projection::WebMercator);
            map.apply(Message::AddLayer { id, style, mesh }, |_| {});
        }
        let photos = Online::world();
        let placed = |id: u32, images: Option<&Arc<Online>>, visible| Placed {
            id,
            style,
            paint: Paint::Plain,
            labels: Caption::None,
            visible,
            opacity: 60,
            images: images.cloned(),
        };
        let arrange = |map: &mut MapState, list: &[Placed]| {
            map.dirty = false;
            map.apply(Message::ArrangeLayers(list.to_vec()), |_| {
                panic!("rien à envoyer")
            });
            map.dirty
        };
        // Entre deux couches, sans qu'on l'ait ajoutée autrement.
        let all = [
            placed(1, None, true),
            placed(9, Some(&photos), true),
            placed(2, None, true),
        ];
        assert!(arrange(&mut map, &all));
        let drawn = map.drawn_layers();
        let ids: Vec<u32> = drawn.iter().map(|layer| layer.id).collect();
        assert_eq!(ids, [1, 2]);
        let images = map.drawn_images(&drawn);
        assert_eq!(images, [(photos.clone(), 60, 1)]);
        assert!(!arrange(&mut map, &all), "rien n'a changé");
        // Le fond et la couche : deux services.
        assert_eq!(map.services().len(), 2);

        // Cachée, son service est gardé ; sans sa clé, ou retirée, elle quitte la carte.
        let hidden = [all[0].clone(), placed(9, Some(&photos), false)];
        assert!(arrange(&mut map, &hidden));
        assert!(map.drawn_images(&map.drawn_layers()).is_empty());
        assert_eq!(map.services().len(), 2);
        let locked = [all[0].clone(), placed(9, None, true)];
        arrange(&mut map, &locked);
        assert_eq!((map.layers.len(), map.services().len()), (2, 1));
    }

    #[test]
    fn a_service_can_be_the_basemap() {
        let mut map = MapState::new(1.0);
        let source = |map: &MapState| map.base().map(|online| online.source.folder.clone());
        assert_eq!(source(&map).as_deref(), Some("osm"));
        let own = crate::services::world();
        let choose = |map: &mut MapState, basemap, online| {
            let backdrop = Backdrop {
                basemap: Some(basemap),
                online,
            };
            map.apply(Message::ShowBasemap(backdrop), |_| {});
        };
        choose(&mut map, Basemap::World, None);
        assert_eq!(source(&map).as_deref(), Some("monde"));
        assert_eq!(map.colors().1, TileFilter::None);
        // Sans sa clé, il n'y a rien à montrer.
        choose(&mut map, Basemap::Service(own.clone().into()), None);
        assert_eq!(source(&map), None);
        choose(
            &mut map,
            Basemap::Service(own.into()),
            Some(Online::world()),
        );
        assert_eq!(source(&map).as_deref(), Some("monde"));
        choose(&mut map, Basemap::None, None);
        assert!(map.services().is_empty());
    }
}
