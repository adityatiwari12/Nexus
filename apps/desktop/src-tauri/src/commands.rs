//! Every request the UI can make. Disk access runs on the blocking pool, so
//! neither the window nor other requests wait for it.

use std::sync::Arc;

use nexus_filesystem::Browser;
use nexus_shared_types::{
    DirectoryPage, ErrorCode, ListRequest, NexusError, OpenRequest, PageRequest, Places,
};
use tauri::{State, WebviewWindow, async_runtime};

type Engine<'a> = State<'a, Arc<Browser>>;

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, NexusError> + Send + 'static,
) -> Result<T, NexusError> {
    async_runtime::spawn_blocking(work)
        .await
        .map_err(|_| NexusError::new(ErrorCode::IoError, "Nexus could not complete the request."))?
}

#[tauri::command]
pub async fn list_directory(
    engine: Engine<'_>,
    request: ListRequest,
) -> Result<DirectoryPage, NexusError> {
    let engine = Arc::clone(&engine);
    blocking(move || engine.list(&request)).await
}

#[tauri::command]
pub async fn list_page(
    engine: Engine<'_>,
    request: PageRequest,
) -> Result<DirectoryPage, NexusError> {
    let engine = Arc::clone(&engine);
    blocking(move || engine.page(&request)).await
}

#[tauri::command]
pub async fn cancel_request(engine: Engine<'_>, request_id: String) -> Result<(), NexusError> {
    engine.cancel(&request_id);
    Ok(())
}

#[tauri::command]
pub async fn open_entry(engine: Engine<'_>, request: OpenRequest) -> Result<(), NexusError> {
    let engine = Arc::clone(&engine);
    blocking(move || {
        let target = engine.open_target(&request)?;
        nexus_platform_win::open_with_default_app(&target.path)
    })
    .await
}

#[tauri::command]
pub async fn places() -> Result<Places, NexusError> {
    blocking(|| {
        Ok(Places {
            known_folders: nexus_platform_win::known_folders(),
            volumes: nexus_platform_win::volumes(),
        })
    })
    .await
}

/// Opens the Windows window menu for the calling window only.
#[tauri::command]
pub async fn show_window_menu(window: WebviewWindow, at_pointer: bool) -> Result<(), NexusError> {
    let failed = |_| NexusError::new(ErrorCode::IoError, "The window is not available.");
    let handle = window.hwnd().map_err(failed)?.0 as isize;
    // Menus belong to the thread that owns the window.
    window
        .run_on_main_thread(move || {
            // The menu is optional: every command in it has another control.
            let _ = nexus_platform_win::show_window_menu(handle, at_pointer);
        })
        .map_err(failed)
}
