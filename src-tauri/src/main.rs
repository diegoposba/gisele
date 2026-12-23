// Pas de console derrière la fenêtre dans la version livrée sous Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod map_view;

use gisele_core::AppInfo;
use map_view::{Gesture, MapView, Message, RenderStats};
use tauri::{Manager, WindowEvent};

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
fn show_basemap(show: bool, view: tauri::State<'_, MapView>) {
    view.send(Message::ShowBasemap(show));
}

/// Rotation et inclinaison à la souris. `anchor` : point de l'écran autour duquel tourner.
#[tauri::command]
fn map_turn(dx: f64, dy: f64, anchor: [f64; 2], view: tauri::State<'_, MapView>) {
    view.send(Message::Turn { dx, dy, anchor });
}

#[tauri::command]
fn show_3d(show: bool, anchor: [f64; 2], view: tauri::State<'_, MapView>) {
    view.send(Message::Show3d { show, anchor });
}

#[tauri::command]
fn show_demo(anchor: [f64; 2], view: tauri::State<'_, MapView>) {
    view.send(Message::ShowDemo { anchor });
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
            map_turn,
            show_3d,
            show_demo,
            open_osm_copyright
        ])
        .run(tauri::generate_context!())
        .expect("échec du démarrage de Gisèle");
}
