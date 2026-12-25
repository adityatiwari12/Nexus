//! Desktop shell: a thin, typed bridge between the UI and the engine.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;

use std::sync::Arc;

use commands::Files;
use nexus_filesystem::Browser;
use nexus_operations::{Operations, WindowsRecycleBin};
use tauri::{Manager, WindowEvent};

fn main() {
    tauri::Builder::default()
        .manage(Arc::new(Browser::default()))
        .setup(|app| {
            let folder = app.path().app_local_data_dir()?;
            // Browsing still works without the journal; changing files does
            // not, and says why.
            let files: Files = Operations::open(&folder, Box::new(WindowsRecycleBin)).map(Arc::new);
            app.manage(files);
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event
                && let Some(files) = window.try_state::<Files>()
                && let Ok(operations) = &*files
                && operations.is_busy()
            {
                api.prevent_close();
                operations.announce_close_request();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_directory,
            commands::list_page,
            commands::cancel_request,
            commands::open_entry,
            commands::places,
            commands::show_window_menu,
            commands::entry_ids,
            commands::locate_entries,
            commands::clipboard_state,
            commands::write_clipboard,
            commands::clear_clipboard,
            commands::paste,
            commands::delete_entries,
            commands::rename_entry,
            commands::create_folder,
            commands::watch_operations,
            commands::resolve_conflict,
            commands::cancel_operation,
            commands::undo_operation,
            commands::operation_history,
            commands::clear_operation_history,
            commands::close_window,
        ])
        .run(tauri::generate_context!())
        .expect("Nexus could not start its window");
}
