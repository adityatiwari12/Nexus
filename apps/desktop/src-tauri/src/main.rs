//! Desktop shell: a thin, typed bridge between the UI and the engine.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod diagnostics;
mod drops;
mod folder_handler;
mod live;
mod openings;
mod preview;

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use commands::{Files, Usage};
use drops::Drops;
use folder_handler::FolderHandler;
use live::LiveFolders;
use nexus_content::Content;
use nexus_downloads::{Downloads, Link, host};
use nexus_duplicates::Duplicates;
use nexus_filesystem::Browser;
use nexus_index::{Index, Options, Place};
use nexus_operations::{Operations, WindowsRecycleBin};
use nexus_thumbnails::Thumbnails;
use openings::Openings;
use preview::{Helpers, Previews};
use tauri::{Manager, WindowEvent};

/// Starts this program as the process that reads documents.
const EXTRACT_TEXT: &str = "--extract-text";

/// Starts this program as the process that makes thumbnails.
const MAKE_THUMBNAILS: &str = "--make-thumbnails";

/// Starts this program as the process that draws documents.
const VIEW_DOCUMENT: &str = "--view-document";

fn thumbnail_options(data: &Path, program: PathBuf) -> nexus_thumbnails::Options {
    nexus_thumbnails::Options {
        store: data.join("thumbnails.db"),
        limit: 256 * 1024 * 1024,
        program,
        argument: MAKE_THUMBNAILS,
        timeout: Duration::from_secs(5),
        rest_after: Duration::from_secs(30),
    }
}

fn search_options(data: PathBuf) -> Options {
    let places = nexus_platform_win::known_folders().into_iter();
    Options {
        data,
        // Its files belong to Windows, and there are hundreds of thousands.
        skipped: std::env::var_os("SystemRoot")
            .into_iter()
            .map(PathBuf::from)
            .collect(),
        programs: ["ProgramFiles", "ProgramFiles(x86)", "ProgramData"]
            .into_iter()
            .filter_map(std::env::var_os)
            .map(PathBuf::from)
            // Services without a user of their own keep their files here.
            .chain(std::env::var_os("PUBLIC").map(|public| PathBuf::from(public).join("Roaming")))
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
    if std::env::args().nth(1).as_deref() == Some(VIEW_DOCUMENT) {
        let _ = nexus_extract::serve_views();
        return;
    }
    if std::env::args().nth(1).as_deref() == Some(MAKE_THUMBNAILS) {
        let _ = nexus_thumbnails::serve();
        return;
    }
    let context = tauri::generate_context!();
    let identifier = context.config().identifier.clone();
    if std::env::args().nth(1).as_deref() == Some(folder_handler::RELEASE) {
        if let Ok(program) = std::env::current_exe() {
            // The uninstaller goes on either way.
            let _ = FolderHandler::new(&identifier, &program).set(false);
            nexus_platform_win::announce_associations();
        }
        return;
    }
    if let Some(origin) = std::env::args()
        .nth(1)
        .filter(|text| host::is_browser(text))
    {
        // A browser reports a download. It notices a refusal by itself.
        if let Some(data) = std::env::var_os("LOCALAPPDATA") {
            let data = PathBuf::from(data).join(identifier);
            let _ = host::serve(&data, &origin, std::io::stdin(), std::io::stdout());
        }
        return;
    }
    let openings = Arc::new(Openings::default());
    if let Some(opening) = openings::requested(std::env::args().skip(1)) {
        openings.add(opening);
    }
    let asked = Arc::clone(&openings);
    tauri::Builder::default()
        // First, so that a second start touches nothing.
        .plugin(tauri_plugin_single_instance::init(
            move |app, arguments, _| {
                if let Some(opening) = openings::requested(arguments.into_iter().skip(1)) {
                    asked.add(opening);
                }
                if let Some(window) = app.get_webview_window("main") {
                    // The folder is shown even if the window stays behind.
                    let _ = window.unminimize();
                    let _ = window.set_focus();
                }
            },
        ))
        .manage(openings)
        .manage(Arc::new(Browser::default()))
        .manage(Arc::new(LiveFolders::default()))
        .manage(Arc::new(Duplicates::default()))
        .setup(move |app| {
            let drops = Arc::new(Drops::default());
            if let Some(window) = app.get_webview_window("main") {
                let handler: Arc<dyn nexus_platform_win::DropHandler> = drops.clone();
                let handle = window.hwnd()?.0 as isize;
                if let Err(problem) = nexus_platform_win::accept_drops(handle, &handler) {
                    drops.fail(problem);
                }
            }
            app.manage(drops);
            let folder = app.path().app_local_data_dir()?;
            // Browsing still works without the journal; changing files does
            // not, and says why.
            let files: Files = Operations::open(&folder, Box::new(WindowsRecycleBin)).map(Arc::new);
            let link = Link {
                folder: folder.join("browser"),
                program: std::env::current_exe()?,
                host: app.config().identifier.clone(),
            };
            let downloads = Downloads::open(&folder, files.clone().ok(), link)?;
            app.manage(Arc::new(downloads));
            app.manage(files);
            let index = Arc::new(Index::open(search_options(folder.clone()))?);
            let program = std::env::current_exe()?;
            let handler = FolderHandler::new(&app.config().identifier, &program);
            app.manage(Arc::new(handler));
            let thumbnails = Thumbnails::new(thumbnail_options(&folder, program.clone()));
            app.manage(Arc::new(thumbnails));
            app.manage(Usage::default());
            let helpers = Helpers {
                text: EXTRACT_TEXT,
                view: VIEW_DOCUMENT,
                picture: MAKE_THUMBNAILS,
            };
            app.manage(Arc::new(Previews::new(&program, helpers)));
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
            commands::thumbnails,
            commands::preview,
            commands::preview_image,
            commands::preview_piece,
            commands::close_preview,
            commands::watch_downloads,
            commands::change_downloads,
            commands::list_downloads,
            commands::assign_source,
            commands::preview_rule,
            commands::watch_folder,
            commands::transfer_entries,
            commands::drag_entries,
            commands::watch_drags,
            commands::drag_target,
            commands::drop_files,
            commands::storage,
            commands::watch_duplicates,
            commands::change_duplicates,
            commands::list_duplicates,
            commands::extra_copies,
            commands::whole_groups,
            commands::diagnostics,
            commands::system_usage,
            commands::shell_action,
            commands::watch_openings,
            commands::opens_folders,
            commands::open_folders,
        ])
        .run(context)
        .expect("Nexus could not start its window");
}
