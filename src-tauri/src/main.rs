// Pas de console derrière la fenêtre dans la version livrée sous Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use gisele_core::AppInfo;

#[tauri::command]
fn app_info() -> AppInfo {
    AppInfo::current()
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![app_info])
        .run(tauri::generate_context!())
        .expect("échec du démarrage de Gisèle");
}
