// Pas de console derrière la fenêtre dans la version livrée sous Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod map_view;

use gisele_core::AppInfo;
use gisele_render::DEMO_COLORS;
use map_view::{MapView, Message, RenderStats};
use tauri::{Manager, WindowEvent};

#[tauri::command]
fn app_info() -> AppInfo {
    AppInfo::current()
}

/// Mesures du rendu, pour l'interface qui arrive après la première image.
#[tauri::command]
fn render_stats(view: tauri::State<'_, MapView>) -> RenderStats {
    view.stats.lock().unwrap().clone()
}

/// Change la couleur du triangle de démonstration. Renvoie un code d'erreur traduit par l'interface.
#[tauri::command]
fn set_triangle_color(index: usize, view: tauri::State<'_, MapView>) -> Result<(), &'static str> {
    if index >= DEMO_COLORS.len() {
        return Err("invalid_color");
    }
    view.send(Message::SetColor(index));
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let window = app
                .get_webview_window("main")
                .expect("fenêtre principale absente");
            let view = map_view::start(app.handle().clone(), window);
            app.manage(view);
            Ok(())
        })
        .on_window_event(|window, event| {
            let size = match event {
                WindowEvent::Resized(size) => *size,
                WindowEvent::ScaleFactorChanged { new_inner_size, .. } => *new_inner_size,
                _ => return,
            };
            if let Some(view) = window.try_state::<MapView>() {
                view.send(Message::Resize {
                    width: size.width,
                    height: size.height,
                });
            }
        })
        .invoke_handler(tauri::generate_handler![
            app_info,
            render_stats,
            set_triangle_color
        ])
        .run(tauri::generate_context!())
        .expect("échec du démarrage de Gisèle");
}
