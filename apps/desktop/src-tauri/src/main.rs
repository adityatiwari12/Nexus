//! Desktop shell: a thin, typed bridge between the UI and the engine.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod preview;

use std::{path::PathBuf, sync::Arc};

use commands::Files;
use nexus_content::Content;
use nexus_filesystem::Browser;
use nexus_index::{Index, Options, Place};
use nexus_operations::{Operations, WindowsRecycleBin};
use preview::Previews;
use tauri::{Manager, WindowEvent};

/// Starts this program as the process that reads documents.
const EXTRACT_TEXT: &str = "--extract-text";

fn search_options(data: PathBuf) -> Options {
    let places = nexus_platform_win::known_folders().into_iter();
    Options {
        data,
        // Its files belong to Windows, and there are hundreds of thousands.
        skipped: std::env::var_os("SystemRoot")
            .into_iter()
            .map(PathBuf::from)
            .collect(),
        places: places
            .map(|folder| Place {
                name: folder.kind.name().to_owned(),
                path: folder.path,
            })
            .collect(),
    }
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some(EXTRACT_TEXT) {
        // Its parent notices when it ends early.
        let _ = nexus_extract::serve();
        return;
    }
    tauri::Builder::default()
        .manage(Arc::new(Browser::default()))
        .setup(|app| {
            let folder = app.path().app_local_data_dir()?;
            // Browsing still works without the journal; changing files does
            // not, and says why.
            let files: Files = Operations::open(&folder, Box::new(WindowsRecycleBin)).map(Arc::new);
            app.manage(files);
            let index = Arc::new(Index::open(search_options(folder.clone()))?);
            let program = std::env::current_exe()?;
            app.manage(Arc::new(Previews::new(program.clone(), EXTRACT_TEXT)));
            let content = Content::open(&folder, Arc::clone(&index), program, EXTRACT_TEXT)?;
            app.manage(Arc::new(content));
            app.manage(index);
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
            commands::search,
            commands::watch_index,
            commands::change_index,
            commands::watch_content,
            commands::change_content,
            commands::excerpts,
            commands::preview,
            commands::preview_image,
        ])
        .run(tauri::generate_context!())
        .expect("Nexus could not start its window");
}
