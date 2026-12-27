// Pas de console derrière la fenêtre dans la version livrée sous Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod groups;
mod layers;
mod map_view;
mod measure;
mod selection;
mod table;

use gisele_core::AppInfo;
use gisele_core::crs::Crs;
use gisele_core::projection::Projection;
use gisele_core::style::LayerStyle;
use gisele_io::Field;
use layers::{CrsHints, CrsInfo, LayerList, Layers};
use map_view::{Basemap, Gesture, MapView, Message, RenderStats};
use measure::{Memory, Recorder, Summary};
use selection::{Hit, Picked};
use serde::Serialize;
use table::{Rows, Seen, Survey};
use tauri::{AppHandle, DragDropEvent, Emitter, Manager, Theme, WebviewWindow, WindowEvent};

const OSM_COPYRIGHT: &str = "https://www.openstreetmap.org/copyright";

#[tauri::command]
fn app_info() -> AppInfo {
    AppInfo::current()
}

/// Mesures du rendu, pour l'interface qui arrive après la première image.
#[tauri::command]
fn render_stats(view: tauri::State<'_, MapView>) -> RenderStats {
    view.stats.lock().unwrap().clone()
}

/// Déplacement et zoom à la souris.
#[tauri::command]
fn map_gesture(gesture: Gesture, view: tauri::State<'_, MapView>) {
    view.send(Message::Gesture(gesture));
}

/// Position du curseur en pixels logiques, ou rien s'il a quitté la carte.
#[tauri::command]
fn map_cursor(position: Option<[f64; 2]>, view: tauri::State<'_, MapView>) {
    view.send(Message::Cursor(position));
}

#[tauri::command]
fn reset_view(view: tauri::State<'_, MapView>) {
    view.send(Message::ResetView);
}

#[tauri::command]
fn show_basemap(basemap: Basemap, view: tauri::State<'_, MapView>) {
    view.send(Message::ShowBasemap(basemap));
}

/// Accorde la carte au thème affiché par la page.
#[tauri::command]
fn set_map_dark(dark: bool, view: tauri::State<'_, MapView>) {
    view.send(Message::SetDark(dark));
}

/// Rotation et inclinaison à la souris. `anchor` : point de l'écran autour duquel tourner.
#[tauri::command]
fn map_turn(dx: f64, dy: f64, anchor: [f64; 2], at: Option<f64>, view: tauri::State<'_, MapView>) {
    view.send(Message::Turn { dx, dy, anchor, at });
}

#[tauri::command]
fn show_3d(show: bool, anchor: [f64; 2], view: tauri::State<'_, MapView>) {
    view.send(Message::Show3d { show, anchor });
}

#[tauri::command]
fn north_up(anchor: [f64; 2], view: tauri::State<'_, MapView>) {
    view.send(Message::NorthUp { anchor });
}

#[tauri::command]
fn show_demo(anchor: [f64; 2], view: tauri::State<'_, MapView>) {
    view.send(Message::ShowDemo { anchor });
}

/// Liste des couches, pour l'interface qui arrive après leur ouverture.
#[tauri::command]
fn layer_list(layers: tauri::State<'_, Layers>) -> LayerList {
    layers.list()
}

/// Hors du fil principal : la fenêtre de choix bloque jusqu'à la réponse.
#[tauri::command(async)]
fn choose_layers(title: String, filter: String, window: WebviewWindow) {
    layers::choose(&window, title, filter);
}

/// Cadre la carte sur des couches. `area` : zone libre de l'écran (gauche, haut, droite, bas).
#[tauri::command]
fn show_layers(ids: Vec<u32>, area: [f64; 4], view: tauri::State<'_, MapView>) {
    view.send(Message::ShowLayers { ids, area });
}

// Les commandes qui suivent, jusqu'à `set_layer_visible`, valent aussi pour un groupe de couches.

#[tauri::command]
fn rename_layer(id: u32, name: String, app: AppHandle, layers: tauri::State<'_, Layers>) {
    layers.rename(&app, id, &name);
}

#[tauri::command]
fn remove_layer(id: u32, app: AppHandle, layers: tauri::State<'_, Layers>) {
    layers.remove(&app, id);
}

#[tauri::command]
fn set_layer_visible(id: u32, visible: bool, app: AppHandle, layers: tauri::State<'_, Layers>) {
    layers.set_visible(&app, id, visible);
}

#[tauri::command]
fn duplicate_layer(
    id: u32,
    name: String,
    app: AppHandle,
    layers: tauri::State<'_, Layers>,
) -> Option<u32> {
    layers.duplicate(&app, id, name)
}

#[tauri::command]
fn set_layer_opacity(id: u32, opacity: u8, app: AppHandle, layers: tauri::State<'_, Layers>) {
    layers.set_opacity(&app, id, opacity);
}

#[tauri::command]
fn set_layer_style(id: u32, style: LayerStyle, app: AppHandle, layers: tauri::State<'_, Layers>) {
    layers.set_style(&app, id, style);
}

/// Change une couche de place, et de groupe. `to` : rang dans l'ordre de dessin, 0 tout en bas.
#[tauri::command]
fn move_layer(
    id: u32,
    group: Option<u32>,
    to: usize,
    app: AppHandle,
    layers: tauri::State<'_, Layers>,
) {
    layers.move_layer(&app, id, group, to);
}

/// Déplace un groupe entier. `to` : rang de sa couche du bas, les autres couches seules comptées.
#[tauri::command]
fn move_group(id: u32, to: usize, app: AppHandle, layers: tauri::State<'_, Layers>) {
    layers.move_group(&app, id, to);
}

#[tauri::command]
fn join_group(id: u32, group: u32, app: AppHandle, layers: tauri::State<'_, Layers>) {
    layers.join(&app, id, group);
}

/// Crée un groupe autour d'une couche, et renvoie son identifiant.
#[tauri::command]
fn new_group(
    id: u32,
    name: String,
    app: AppHandle,
    layers: tauri::State<'_, Layers>,
) -> Option<u32> {
    layers.wrap(&app, id, name)
}

#[tauri::command]
fn ungroup(id: u32, app: AppHandle, layers: tauri::State<'_, Layers>) {
    layers.ungroup(&app, id);
}

#[tauri::command]
fn open_group(id: u32, open: bool, app: AppHandle, layers: tauri::State<'_, Layers>) {
    layers.set_open(&app, id, open);
}

/// Entités sous un point de l'écran.
#[tauri::command(async)]
fn pick_features(
    position: [f64; 2],
    layers: tauri::State<'_, Layers>,
    view: tauri::State<'_, MapView>,
) -> Option<Picked> {
    let (camera, viewport) = view.camera()?;
    Some(layers.list().pick(&camera, viewport, position))
}

/// Montre une entité sur la carte et donne ses attributs, ou un code d'erreur.
#[tauri::command(async)]
fn select_feature(
    layer: u32,
    feature: usize,
    place: [f64; 2],
    layers: tauri::State<'_, Layers>,
    view: tauri::State<'_, MapView>,
) -> Result<Vec<Field>, &'static str> {
    layers.select(&view, Hit { layer, feature }, place)
}

/// Montre une entité choisie dans la table. Voir [`Layers::select_row`].
#[tauri::command(async)]
fn select_row(
    layer: u32,
    feature: usize,
    area: [f64; 4],
    zoom: bool,
    layers: tauri::State<'_, Layers>,
    view: tauri::State<'_, MapView>,
) -> Result<(), &'static str> {
    layers.select_row(&view, Hit { layer, feature }, area, zoom)
}

/// Relève les entités d'une couche visibles dans des zones de l'écran (gauche, haut, droite, bas).
#[tauri::command(async)]
fn survey_features(
    layer: u32,
    zones: Vec<[f64; 4]>,
    layers: tauri::State<'_, Layers>,
    view: tauri::State<'_, MapView>,
    seen: tauri::State<'_, Seen>,
) -> Option<Survey> {
    let (camera, viewport) = view.camera()?;
    Some(seen.keep(layers.list().seen(layer, &camera, viewport, &zones)))
}

/// Rangées de la table d'une couche, ou un code d'erreur. `turn` : relevé des entités visibles ;
/// sans lui, toute la couche.
#[tauri::command(async)]
fn table_rows(
    layer: u32,
    turn: Option<u32>,
    start: usize,
    count: usize,
    layers: tauri::State<'_, Layers>,
    seen: tauri::State<'_, Seen>,
) -> Result<Rows, &'static str> {
    let layer = layers.layer(layer).ok_or("content")?;
    seen.rows(&layer, turn, start, count)
}

/// Place d'une entité dans un relevé, si elle y est.
#[tauri::command]
fn table_position(turn: u32, feature: usize, seen: tauri::State<'_, Seen>) -> Option<usize> {
    seen.position(turn, feature)
}

#[tauri::command]
fn unselect_feature(view: tauri::State<'_, MapView>) {
    view.send(Message::Unselect);
}

/// Projection de la carte, par son code EPSG. Les autres codes que ceux proposés sont ignorés.
#[tauri::command]
fn set_map_crs(code: u16, app: AppHandle) {
    if let Some(projection) = Projection::from_code(code) {
        layers::set_projection(app, projection);
    }
}

/// Corrige le système de coordonnées d'une couche.
#[tauri::command]
fn set_layer_crs(id: u32, code: u16, app: AppHandle) {
    if let Some(crs) = Crs::from_code(code) {
        layers::set_crs(app, id, crs);
    }
}

/// Système choisi pour un fichier en attente. Sans code, le fichier est abandonné.
#[tauri::command]
fn place_file(id: u32, code: Option<u16>, app: AppHandle) {
    layers::place_file(app, id, code.and_then(Crs::from_code));
}

/// Couches choisies dans un fichier qui en contient plusieurs, par leur rang dans la liste reçue.
#[tauri::command]
fn open_tables(id: u32, ranks: Vec<usize>, app: AppHandle) {
    layers::open_tables(app, id, &ranks);
}

/// Hors du fil principal : une grande couche demande de parcourir toutes ses positions.
#[tauri::command(async)]
fn crs_hints(id: u32, layers: tauri::State<'_, Layers>) -> CrsHints {
    layers.crs_hints(id)
}

#[tauri::command(async)]
fn search_crs(text: String) -> Vec<CrsInfo> {
    Crs::search(&text).into_iter().map(CrsInfo::from).collect()
}

/// Fichiers glissés sur la fenêtre. Rust les reçoit du système, la page n'a pas accès au disque.
fn drag_drop(app: &AppHandle, event: &DragDropEvent) {
    let hovering = match event {
        DragDropEvent::Enter { paths, .. } => !paths.is_empty(),
        DragDropEvent::Drop { paths, .. } => {
            layers::open(app.clone(), paths.clone());
            false
        }
        DragDropEvent::Leave => false,
        _ => return,
    };
    let _ = app.emit("files-hovering", hovering);
}

/// Résultat d'une mesure, avec ce qu'il faut pour comparer deux machines.
#[derive(Serialize)]
struct Report {
    summary: Summary,
    memory: Memory,
    platform: String,
    version: &'static str,
    debug: bool,
}

/// Heure de Rust, pour que l'interface date ses gestes sur la même horloge.
#[tauri::command]
fn clock() -> f64 {
    measure::now_ms()
}

#[tauri::command]
fn measure_start(view: tauri::State<'_, MapView>) {
    *view.recorder.lock().unwrap() = Some(Recorder::default());
}

/// Hors du fil principal : lire la mémoire parcourt tous les programmes ouverts.
#[tauri::command(async)]
fn measure_stop(view: tauri::State<'_, MapView>) -> Report {
    let recorder = view.recorder.lock().unwrap().take();
    Report {
        summary: recorder.unwrap_or_default().summary(),
        memory: measure::memory(),
        platform: measure::platform(),
        version: env!("CARGO_PKG_VERSION"),
        debug: cfg!(debug_assertions),
    }
}

/// Accorde la barre de titre au thème choisi. `None` : celui du système.
#[tauri::command]
fn set_theme(theme: Option<Theme>, window: WebviewWindow) -> Result<(), &'static str> {
    window.set_theme(theme).map_err(|_| "set_theme")
}

/// Ouvre la page de licence d'OpenStreetMap dans le navigateur. L'adresse est fixée ici :
/// la page web ne peut pas en faire ouvrir une autre.
#[tauri::command]
fn open_osm_copyright() -> Result<(), &'static str> {
    tauri_plugin_opener::open_url(OSM_COPYRIGHT, None::<&str>).map_err(|_| "open_link")
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let window = app
                .get_webview_window("main")
                .expect("fenêtre principale absente");
            let cache = app.path().app_cache_dir()?.join("tuiles").join("osm");
            let view = map_view::start(app.handle().clone(), window, cache);
            app.manage(view);
            app.manage(Layers::default());
            app.manage(Seen::default());
            Ok(())
        })
        .on_window_event(|window, event| {
            let (size, scale) = match event {
                WindowEvent::Resized(size) => (*size, window.scale_factor().unwrap_or(1.0)),
                WindowEvent::ScaleFactorChanged {
                    new_inner_size,
                    scale_factor,
                    ..
                } => (*new_inner_size, *scale_factor),
                WindowEvent::DragDrop(event) => {
                    return drag_drop(window.app_handle(), event);
                }
                _ => return,
            };
            if let Some(view) = window.try_state::<MapView>() {
                view.send(Message::Resize {
                    width: size.width,
                    height: size.height,
                    scale,
                });
            }
        })
        .invoke_handler(tauri::generate_handler![
            app_info,
            render_stats,
            map_gesture,
            map_cursor,
            reset_view,
            show_basemap,
            set_map_dark,
            map_turn,
            show_3d,
            north_up,
            show_demo,
            layer_list,
            choose_layers,
            show_layers,
            rename_layer,
            duplicate_layer,
            remove_layer,
            set_layer_visible,
            set_layer_opacity,
            set_layer_style,
            move_layer,
            move_group,
            join_group,
            new_group,
            ungroup,
            open_group,
            pick_features,
            select_feature,
            select_row,
            survey_features,
            table_rows,
            table_position,
            unselect_feature,
            set_map_crs,
            set_layer_crs,
            place_file,
            open_tables,
            crs_hints,
            search_crs,
            clock,
            measure_start,
            measure_stop,
            set_theme,
            open_osm_copyright
        ])
        .run(tauri::generate_context!())
        .expect("échec du démarrage de Gisèle");
}
