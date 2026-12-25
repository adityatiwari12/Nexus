//! Desktop shell: a thin, typed bridge between the UI and the engine.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;

use std::sync::Arc;

use nexus_filesystem::Browser;

fn main() {
    tauri::Builder::default()
        .manage(Arc::new(Browser::default()))
        .invoke_handler(tauri::generate_handler![
            commands::list_directory,
            commands::list_page,
            commands::cancel_request,
            commands::open_entry,
            commands::places,
            commands::show_window_menu,
        ])
        .run(tauri::generate_context!())
        .expect("Nexus could not start its window");
}
