//! Every request the UI can make. Disk access runs on the blocking pool, so
//! neither the window nor other requests wait for it.

use std::{
    io,
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use nexus_content::Content;
use nexus_downloads::Downloads;
use nexus_duplicates::{Duplicates, LEAST_BYTES};
use nexus_filesystem::{Browser, LocalFile};
use nexus_index::{Change, Index, Known};
use nexus_operations::{Operations, TransferMode};
use nexus_platform_win::{FileClipboard, UsageMeter};
use nexus_shared_types::{
    AssignRequest, ClipboardRequest, ClipboardState, ContentChange, ContentStatus, CopiesRequest,
    DeleteRequest, Diagnostics, DirectoryPage, DownloadRule, DownloadsChange, DownloadsRequest,
    DownloadsStatus, DragEffect, DragEvent, DropRequest, DuplicatesChange, DuplicatesRequest,
    DuplicatesStatus, EntryIdsRequest, EntryPosition, EntryRef, ErrorCode, ExcerptsRequest,
    IndexChange, IndexStatus, ListRequest, LocateRequest, Location, NexusError, OpenRequest,
    Opening, Operation, OperationEvent, PageRequest, PasteRequest, Places, Preview,
    PreviewPieceRequest, PreviewRequest, RenameRequest, ResolveRequest, RulePreview, SearchPage,
    SearchRequest, Selection, ShellAction, ShellRequest, StorageReport, SystemUsage,
    ThumbnailsRequest, TransferRequest, WatchRequest,
};
use nexus_thumbnails::{Answer, File as Pictured, Thumbnails, Want};
use tauri::{
    AppHandle, Manager, State, WebviewWindow, async_runtime,
    ipc::{Channel, InvokeResponseBody, Response},
};

use crate::{
    drops::Drops, folder_handler::FolderHandler, live::LiveFolders, openings::Openings,
    preview::Previews,
};

type Engine<'a> = State<'a, Arc<Browser>>;
/// File operations, or the reason they are unavailable.
pub type Files = Result<Arc<Operations>, NexusError>;

/// Longer than any file needs to reach a safe point after a cancellation.
const STOP_TIMEOUT: Duration = Duration::from_secs(30);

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
    let handle = handle_of(&window)?;
    // Menus belong to the thread that owns the window.
    window
        .run_on_main_thread(move || {
            // The menu is optional: every command in it has another control.
            let _ = nexus_platform_win::show_window_menu(handle, at_pointer);
        })
        .map_err(|_| window_gone())
}

fn window_gone() -> NexusError {
    NexusError::new(ErrorCode::IoError, "The window is not available.")
}

fn handle_of(window: &WebviewWindow) -> Result<isize, NexusError> {
    Ok(window.hwnd().map_err(|_| window_gone())?.0 as isize)
}

fn clipboard_error(_: io::Error) -> NexusError {
    NexusError::new(
        ErrorCode::InUse,
        "Another program is using the clipboard. Try again.",
    )
}

fn summary(files: &FileClipboard) -> ClipboardState {
    ClipboardState {
        count: u32::try_from(files.paths.len()).unwrap_or(u32::MAX),
        cut: files.cut,
        sequence: files.sequence,
    }
}

#[tauri::command]
pub async fn entry_ids(
    engine: Engine<'_>,
    request: EntryIdsRequest,
) -> Result<Vec<u32>, NexusError> {
    let engine = Arc::clone(&engine);
    blocking(move || engine.entry_ids(&request)).await
}

#[tauri::command]
pub async fn locate_entries(
    engine: Engine<'_>,
    request: LocateRequest,
) -> Result<Vec<EntryPosition>, NexusError> {
    let engine = Arc::clone(&engine);
    blocking(move || engine.locate(&request)).await
}

/// Describes the files on the clipboard without revealing their paths.
#[tauri::command]
pub async fn clipboard_state(window: WebviewWindow) -> Result<Option<ClipboardState>, NexusError> {
    let handle = handle_of(&window)?;
    blocking(move || {
        let files = nexus_platform_win::clipboard_files(handle).map_err(clipboard_error)?;
        Ok(files.as_ref().map(summary))
    })
    .await
}

#[tauri::command]
pub async fn write_clipboard(
    window: WebviewWindow,
    engine: Engine<'_>,
    request: ClipboardRequest,
) -> Result<ClipboardState, NexusError> {
    let handle = handle_of(&window)?;
    let engine = Arc::clone(&engine);
    blocking(move || {
        let paths: Vec<_> = engine
            .targets(&request.selection)?
            .into_iter()
            .map(|target| target.path)
            .collect();
        if paths.is_empty() {
            return Err(NexusError::new(
                ErrorCode::Unsupported,
                "Nothing is selected.",
            ));
        }
        let sequence =
            nexus_platform_win::copy_files(handle, &paths, request.cut).map_err(clipboard_error)?;
        Ok(summary(&FileClipboard {
            paths,
            cut: request.cut,
            sequence,
        }))
    })
    .await
}

/// Forgets cut files after they were moved, unless the clipboard changed.
#[tauri::command]
pub async fn clear_clipboard(window: WebviewWindow, sequence: u32) -> Result<(), NexusError> {
    let handle = handle_of(&window)?;
    blocking(move || nexus_platform_win::clear_files(handle, sequence).map_err(clipboard_error))
        .await
}

#[tauri::command]
pub async fn paste(
    window: WebviewWindow,
    engine: Engine<'_>,
    files: State<'_, Files>,
    request: PasteRequest,
) -> Result<i64, NexusError> {
    let handle = handle_of(&window)?;
    let engine = Arc::clone(&engine);
    let operations = files.inner().clone()?;
    blocking(move || {
        let folder = engine.folder(request.listing_id)?;
        let found = nexus_platform_win::clipboard_files(handle)
            .map_err(clipboard_error)?
            .ok_or_else(|| {
                NexusError::new(ErrorCode::Unsupported, "There are no files to paste.")
            })?;
        if request
            .sequence
            .is_some_and(|sequence| sequence != found.sequence)
        {
            return Err(NexusError::new(
                ErrorCode::StaleEntry,
                "The clipboard changed. Copy the files again.",
            ));
        }
        let mode = if found.cut {
            TransferMode::Move
        } else {
            TransferMode::Copy
        };
        operations.transfer(mode, found.paths, folder, request.allow_hydration)
    })
    .await
}

#[tauri::command]
pub async fn transfer_entries(
    engine: Engine<'_>,
    files: State<'_, Files>,
    request: TransferRequest,
) -> Result<i64, NexusError> {
    let engine = Arc::clone(&engine);
    let operations = files.inner().clone()?;
    blocking(move || {
        let folder = engine.folder(request.listing_id)?;
        let targets = engine.targets(&request.selection)?;
        let paths = targets.into_iter().map(|target| target.path).collect();
        let mode = if request.is_move {
            TransferMode::Move
        } else {
            TransferMode::Copy
        };
        operations.transfer(mode, paths, folder, request.allow_hydration)
    })
    .await
}

#[tauri::command]
pub async fn delete_entries(
    engine: Engine<'_>,
    files: State<'_, Files>,
    request: DeleteRequest,
) -> Result<i64, NexusError> {
    let engine = Arc::clone(&engine);
    let operations = files.inner().clone()?;
    blocking(move || operations.delete(engine.targets(&request.selection)?, request.permanent))
        .await
}

#[tauri::command]
pub async fn rename_entry(
    engine: Engine<'_>,
    files: State<'_, Files>,
    request: RenameRequest,
) -> Result<Operation, NexusError> {
    let engine = Arc::clone(&engine);
    let operations = files.inner().clone()?;
    blocking(move || {
        let EntryRef {
            listing_id,
            entry_id,
        } = request.entry;
        let selection = Selection {
            listing_id,
            entry_ids: vec![entry_id],
        };
        operations.rename(engine.targets(&selection)?.remove(0), request.name)
    })
    .await
}

#[tauri::command]
pub async fn create_folder(
    engine: Engine<'_>,
    files: State<'_, Files>,
    listing_id: u64,
) -> Result<Operation, NexusError> {
    let engine = Arc::clone(&engine);
    let operations = files.inner().clone()?;
    blocking(move || operations.create_folder(engine.folder(listing_id)?)).await
}

/// Sends every change of every operation until another caller takes over.
#[tauri::command]
pub async fn watch_operations(
    files: State<'_, Files>,
    events: Channel<OperationEvent>,
) -> Result<(), NexusError> {
    files.inner().clone()?.listen(Box::new(move |event| {
        // Fails only when the window is gone; the operation goes on.
        let _ = events.send(event);
    }));
    Ok(())
}

#[tauri::command]
pub async fn resolve_conflict(
    files: State<'_, Files>,
    request: ResolveRequest,
) -> Result<(), NexusError> {
    files.inner().clone()?.resolve(&request)
}

#[tauri::command]
pub async fn cancel_operation(files: State<'_, Files>, id: i64) -> Result<(), NexusError> {
    files.inner().clone()?.cancel(id);
    Ok(())
}

#[tauri::command]
pub async fn undo_operation(files: State<'_, Files>, id: i64) -> Result<i64, NexusError> {
    let operations = files.inner().clone()?;
    blocking(move || operations.undo(id)).await
}

#[tauri::command]
pub async fn operation_history(files: State<'_, Files>) -> Result<Vec<Operation>, NexusError> {
    let operations = files.inner().clone()?;
    blocking(move || operations.history()).await
}

#[tauri::command]
pub async fn clear_operation_history(files: State<'_, Files>) -> Result<(), NexusError> {
    let operations = files.inner().clone()?;
    blocking(move || operations.clear_history()).await
}

/// Stops running operations at a safe point, then closes the window.
#[tauri::command]
pub async fn close_window(
    window: WebviewWindow,
    files: State<'_, Files>,
) -> Result<(), NexusError> {
    if let Ok(operations) = files.inner().clone() {
        blocking(move || {
            if operations.stop(STOP_TIMEOUT) {
                return Ok(());
            }
            Err(NexusError::new(
                ErrorCode::InUse,
                "Windows is still finishing a file. Try again in a moment.",
            ))
        })
        .await?;
    }
    window.destroy().map_err(|_| window_gone())
}

#[tauri::command]
pub async fn search(
    engine: Engine<'_>,
    index: State<'_, Arc<Index>>,
    content: State<'_, Arc<Content>>,
    downloads: State<'_, Arc<Downloads>>,
    request: SearchRequest,
) -> Result<SearchPage, NexusError> {
    let (engine, index) = (Arc::clone(&engine), Arc::clone(&index));
    let (content, downloads) = (Arc::clone(&content), Arc::clone(&downloads));
    blocking(move || {
        let scope = request
            .scope
            .map(|path| engine.resolve(&Location::Path { path }))
            .transpose()?;
        let mut details = None;
        let page = engine.list_found(
            &request.request_id,
            &request.view,
            request.page_size,
            |cancel| {
                let mut outcome =
                    index.search_with(&request.text, scope.as_deref(), cancel, |query| Known {
                        texts: content.search(query),
                        sources: query
                            .sources
                            .iter()
                            .map(|source| downloads.files_from(&source.label))
                            .collect(),
                    })?;
                let found = std::mem::take(&mut outcome.found);
                details = Some(outcome);
                Ok(found)
            },
        )?;
        let outcome = details.ok_or_else(|| {
            NexusError::new(ErrorCode::IoError, "Nexus could not complete the search.")
        })?;
        Ok(SearchPage {
            page,
            chips: outcome.chips,
            terms: outcome.terms,
            matches: u32::try_from(outcome.total).unwrap_or(u32::MAX),
            tool_files: u32::try_from(outcome.tool_files).unwrap_or(u32::MAX),
            similar: outcome.similar,
            scope_covered: outcome.scope_covered,
        })
    })
    .await
}

/// Sends the state of the index now and whenever it changes, until another
/// caller takes over.
#[tauri::command]
pub async fn watch_index(
    index: State<'_, Arc<Index>>,
    events: Channel<IndexStatus>,
) -> Result<(), NexusError> {
    index.listen(Box::new(move |status| {
        // Fails only when the window is gone.
        let _ = events.send(status);
    }));
    Ok(())
}

#[tauri::command]
pub async fn change_index(
    engine: Engine<'_>,
    index: State<'_, Arc<Index>>,
    change: IndexChange,
) -> Result<(), NexusError> {
    let (engine, index) = (Arc::clone(&engine), Arc::clone(&index));
    blocking(move || {
        index.change(match change {
            IndexChange::Include { location } => Change::Include(engine.resolve(&location)?),
            IndexChange::Exclude { location } => Change::Exclude(engine.resolve(&location)?),
            // Only compared with locations that are already known.
            IndexChange::Remove { path } => Change::Remove(PathBuf::from(path)),
            IndexChange::Pause => Change::Pause,
            IndexChange::Resume => Change::Resume,
            IndexChange::Rescan => Change::Rescan,
        })
    })
    .await
}

/// Excerpts are asked for only for rows on the screen.
const MAX_EXCERPTS: usize = 200;

/// Like [`watch_index`], for the text of documents.
#[tauri::command]
pub async fn watch_content(
    content: State<'_, Arc<Content>>,
    events: Channel<ContentStatus>,
) -> Result<(), NexusError> {
    content.listen(Box::new(move |status| {
        // Fails only when the window is gone.
        let _ = events.send(status);
    }));
    Ok(())
}

#[tauri::command]
pub async fn change_content(
    content: State<'_, Arc<Content>>,
    change: ContentChange,
) -> Result<(), NexusError> {
    match change {
        ContentChange::Enable => content.enable(true),
        ContentChange::Disable => content.enable(false),
        ContentChange::Rebuild => content.rebuild(),
    }
    Ok(())
}

/// The part of each document where the terms are, in the order asked for.
#[tauri::command]
pub async fn excerpts(
    engine: Engine<'_>,
    content: State<'_, Arc<Content>>,
    request: ExcerptsRequest,
) -> Result<Vec<Option<String>>, NexusError> {
    let (engine, content) = (Arc::clone(&engine), Arc::clone(&content));
    blocking(move || {
        let ids = request.entry_ids.iter().take(MAX_EXCERPTS);
        ids.map(|&entry_id| {
            let entry = EntryRef {
                listing_id: request.listing_id,
                entry_id,
            };
            let path = engine.resolve(&Location::Entry { entry })?;
            Ok(content.excerpt(&path, &request.terms))
        })
        .collect()
    })
    .await
}

/// More than fits on a screen, with some around it.
const MAX_THUMBNAILS: usize = 2_000;

/// A number for the entry, one for what follows, and that. The interface
/// reads it in `src/ipc/thumbnails.ts`.
fn thumbnail_message(id: u32, answer: Answer) -> Vec<u8> {
    let (kind, content) = match answer {
        Answer::None => (0u32, Vec::new()),
        Answer::Image(bytes) => (1, bytes),
        Answer::Duration(ms) => (2, ms.map_or(-1.0, |ms| ms as f64).to_le_bytes().to_vec()),
    };
    let mut message = Vec::with_capacity(8 + content.len());
    message.extend(id.to_le_bytes());
    message.extend(kind.to_le_bytes());
    message.extend(content);
    message
}

/// Sends pictures of the listed files as they are found or made, until the
/// pane asks for others.
#[tauri::command]
pub async fn thumbnails(
    engine: Engine<'_>,
    thumbnails: State<'_, Arc<Thumbnails>>,
    request: ThumbnailsRequest,
    events: Channel<InvokeResponseBody>,
) -> Result<(), NexusError> {
    let (engine, thumbnails) = (Arc::clone(&engine), Arc::clone(&thumbnails));
    blocking(move || {
        let mut ids = request.entry_ids;
        ids.truncate(MAX_THUMBNAILS);
        let files = if ids.is_empty() {
            Vec::new()
        } else {
            engine.local_files(request.listing_id, &ids)?
        };
        let pictured = |file: LocalFile| {
            let LocalFile {
                id,
                path,
                size,
                modified_ms,
            } = file;
            let file = Pictured {
                path,
                size,
                modified_ms,
            };
            (id, file)
        };
        thumbnails.want(Want {
            pane: request.pane,
            sequence: request.sequence,
            files: files.into_iter().map(pictured).collect(),
            pixels: request.pixels,
            answer: Box::new(move |id, answer| {
                // Fails only when the window is gone.
                let _ = events.send(InvokeResponseBody::Raw(thumbnail_message(id, answer)));
            }),
        });
        Ok(())
    })
    .await
}

/// Remembers the last reading. Nothing is measured unless it is asked for.
#[derive(Clone, Default)]
pub struct Usage(Arc<Mutex<UsageMeter>>);

/// How busy the computer is since the call before.
#[tauri::command]
pub async fn system_usage(meter: State<'_, Usage>) -> Result<SystemUsage, NexusError> {
    let meter = meter.inner().clone();
    blocking(move || {
        // A panic while measuring leaves at most an old reading.
        let mut meter = meter.0.lock().unwrap_or_else(PoisonError::into_inner);
        let usage = meter
            .read()
            .map_err(|_| NexusError::new(ErrorCode::IoError, "Windows did not answer."))?;
        Ok(SystemUsage {
            processor: usage.processor,
            memory_used: usage.memory_used,
            memory_total: usage.memory_total,
            nexus_processor: usage.own_processor,
            nexus_memory: usage.own_memory,
        })
    })
    .await
}

fn preview_path(engine: &Browser, entry: EntryRef) -> Result<PathBuf, NexusError> {
    let request = OpenRequest {
        entry,
        allow_hydration: false,
    };
    Ok(engine.open_target(&request)?.path)
}

#[tauri::command]
pub async fn preview(
    engine: Engine<'_>,
    previews: State<'_, Arc<Previews>>,
    request: PreviewRequest,
) -> Result<Preview, NexusError> {
    let (engine, previews) = (Arc::clone(&engine), Arc::clone(&previews));
    blocking(move || previews.show(&preview_path(&engine, request.entry)?)).await
}

#[tauri::command]
pub async fn preview_image(
    engine: Engine<'_>,
    previews: State<'_, Arc<Previews>>,
    request: PreviewRequest,
) -> Result<Response, NexusError> {
    let (engine, previews) = (Arc::clone(&engine), Arc::clone(&previews));
    blocking(move || {
        let bytes = previews.image(&preview_path(&engine, request.entry)?)?;
        Ok(Response::new(bytes))
    })
    .await
}

/// A picture in the document that [`preview`] described.
#[tauri::command]
pub async fn preview_piece(
    engine: Engine<'_>,
    previews: State<'_, Arc<Previews>>,
    request: PreviewPieceRequest,
) -> Result<Response, NexusError> {
    let (engine, previews) = (Arc::clone(&engine), Arc::clone(&previews));
    blocking(move || {
        let path = preview_path(&engine, request.entry)?;
        let bytes = previews.piece(&path, request.index, request.width)?;
        Ok(Response::new(bytes))
    })
    .await
}

/// Ends the process that keeps a document open.
#[tauri::command]
pub async fn close_preview(previews: State<'_, Arc<Previews>>) -> Result<(), NexusError> {
    let previews = Arc::clone(&previews);
    blocking(move || {
        previews.close();
        Ok(())
    })
    .await
}

/// Like [`watch_index`], for the followed downloads.
#[tauri::command]
pub async fn watch_downloads(
    downloads: State<'_, Arc<Downloads>>,
    events: Channel<DownloadsStatus>,
) -> Result<(), NexusError> {
    downloads.listen(Box::new(move |status| {
        // Fails only when the window is gone.
        let _ = events.send(status);
    }));
    Ok(())
}

#[tauri::command]
pub async fn change_downloads(
    downloads: State<'_, Arc<Downloads>>,
    change: DownloadsChange,
) -> Result<(), NexusError> {
    let downloads = Arc::clone(&downloads);
    blocking(move || downloads.change(change)).await
}

#[tauri::command]
pub async fn list_downloads(
    engine: Engine<'_>,
    downloads: State<'_, Arc<Downloads>>,
    request: DownloadsRequest,
) -> Result<DirectoryPage, NexusError> {
    let (engine, downloads) = (Arc::clone(&engine), Arc::clone(&downloads));
    blocking(move || {
        engine.list_found(
            &request.request_id,
            &request.view,
            request.page_size,
            |_| Ok(downloads.files(request.source.as_deref())),
        )
    })
    .await
}

#[tauri::command]
pub async fn assign_source(
    engine: Engine<'_>,
    downloads: State<'_, Arc<Downloads>>,
    request: AssignRequest,
) -> Result<(), NexusError> {
    let (engine, downloads) = (Arc::clone(&engine), Arc::clone(&downloads));
    blocking(move || {
        let targets = engine.targets(&request.selection)?;
        let paths = targets.into_iter().map(|target| target.path).collect();
        downloads.assign(paths, request.source)
    })
    .await
}

#[tauri::command]
pub async fn preview_rule(
    downloads: State<'_, Arc<Downloads>>,
    rule: DownloadRule,
) -> Result<RulePreview, NexusError> {
    downloads.preview(rule)
}

/// Reports changes in the folder a pane shows, until the pane asks again.
#[tauri::command]
pub async fn watch_folder(
    engine: Engine<'_>,
    live: State<'_, Arc<LiveFolders>>,
    request: WatchRequest,
    events: Channel<()>,
) -> Result<(), NexusError> {
    let (engine, live) = (Arc::clone(&engine), Arc::clone(&live));
    blocking(move || {
        let folder = request.listing_id.map(|id| engine.folder(id)).transpose()?;
        let notify = move || {
            // Fails only when the window is gone.
            let _ = events.send(());
        };
        live.follow(request.pane & 1, request.sequence, folder, Box::new(notify));
        Ok(())
    })
    .await
}

/// Opens a window of Windows about listed items.
#[tauri::command]
pub async fn shell_action(
    window: WebviewWindow,
    engine: Engine<'_>,
    request: ShellRequest,
) -> Result<(), NexusError> {
    let paths: Vec<PathBuf> = engine
        .targets(&request.selection)?
        .into_iter()
        .map(|target| target.path)
        .collect();
    let Some(first) = paths.first().cloned() else {
        return Err(NexusError::new(
            ErrorCode::Unsupported,
            "Nothing is selected.",
        ));
    };
    match request.action {
        ShellAction::OpenWith => {
            let handle = handle_of(&window)?;
            blocking(move || nexus_platform_win::show_open_with(handle, &first)).await
        }
        ShellAction::ShowInExplorer => {
            blocking(move || nexus_platform_win::reveal_in_explorer(paths)).await
        }
        ShellAction::Properties => {
            // Its window stays open and belongs to the thread that made it.
            let (sender, answer) = std::sync::mpsc::channel();
            window
                .run_on_main_thread(move || {
                    let _ = sender.send(nexus_platform_win::show_properties(&paths));
                })
                .map_err(|_| window_gone())?;
            blocking(move || answer.recv().map_err(|_| window_gone())?).await
        }
    }
}

/// Hands listed entries to Windows to be dragged, until the user lets go.
#[tauri::command]
pub async fn drag_entries(
    window: WebviewWindow,
    engine: Engine<'_>,
    selection: Selection,
) -> Result<(), NexusError> {
    let handle = handle_of(&window)?;
    let targets = engine.targets(&selection)?;
    let paths: Vec<PathBuf> = targets.into_iter().map(|target| target.path).collect();
    let (sender, answer) = std::sync::mpsc::channel();
    window
        .run_on_main_thread(move || {
            let _ = sender.send(nexus_platform_win::drag_files(handle, &paths));
        })
        .map_err(|_| window_gone())?;
    blocking(move || answer.recv().map_err(|_| window_gone())?).await
}

/// Reports files that are dragged over the window, without their names.
#[tauri::command]
pub async fn watch_drags(
    drops: State<'_, Arc<Drops>>,
    events: Channel<DragEvent>,
) -> Result<(), NexusError> {
    drops.listen(Box::new(move |event| {
        // Fails only when the window is gone.
        let _ = events.send(event);
    }))
}

/// The folder under the pointer. Windows and the interface show what a drop
/// would do there.
#[tauri::command]
pub async fn drag_target(
    drops: State<'_, Arc<Drops>>,
    folder: Option<String>,
) -> Result<DragEffect, NexusError> {
    let folder = folder.map(|text| nexus_filesystem::parse_user_path(&text));
    Ok(drops.point_at(folder.transpose()?))
}

#[tauri::command]
pub async fn drop_files(
    drops: State<'_, Arc<Drops>>,
    files: State<'_, Files>,
    request: DropRequest,
) -> Result<i64, NexusError> {
    let drops = Arc::clone(&drops);
    let operations = files.inner().clone()?;
    blocking(move || {
        let folder = nexus_filesystem::parse_user_path(&request.folder)?;
        let (paths, mode) = drops.take(request.drag, &folder)?;
        operations.transfer(mode, paths, folder, request.allow_hydration)
    })
    .await
}

/// What takes up space in a folder, or in all searchable places.
#[tauri::command]
pub async fn storage(
    index: State<'_, Arc<Index>>,
    folder: Option<String>,
) -> Result<StorageReport, NexusError> {
    let index = Arc::clone(&index);
    blocking(move || {
        let folder = folder.as_deref().map(nexus_filesystem::parse_user_path);
        index
            .storage(folder.transpose()?.as_deref())
            .ok_or_else(not_searchable)
    })
    .await
}

fn not_searchable() -> NexusError {
    NexusError::new(
        ErrorCode::Unsupported,
        "This folder is not searchable, so Nexus does not know what is in it.",
    )
}

/// Sends the state of the comparison now and whenever it changes, until
/// another caller takes over.
#[tauri::command]
pub async fn watch_duplicates(
    duplicates: State<'_, Arc<Duplicates>>,
    events: Channel<DuplicatesStatus>,
) -> Result<(), NexusError> {
    duplicates.listen(Box::new(move |status| {
        // Fails only when the window is gone.
        let _ = events.send(status);
    }));
    Ok(())
}

#[tauri::command]
pub async fn change_duplicates(
    index: State<'_, Arc<Index>>,
    duplicates: State<'_, Arc<Duplicates>>,
    change: DuplicatesChange,
) -> Result<(), NexusError> {
    let (index, duplicates) = (Arc::clone(&index), Arc::clone(&duplicates));
    blocking(move || match change {
        DuplicatesChange::Stop => {
            duplicates.stop();
            Ok(())
        }
        DuplicatesChange::Start { folder } => {
            let path = folder.as_deref().map(nexus_filesystem::parse_user_path);
            let candidates = index
                .same_size(path.transpose()?.as_deref(), LEAST_BYTES)
                .ok_or_else(not_searchable)?;
            duplicates
                .start(folder, candidates)
                .map_err(|e| NexusError::from_io(&e))
        }
    })
    .await
}

#[tauri::command]
pub async fn list_duplicates(
    engine: Engine<'_>,
    duplicates: State<'_, Arc<Duplicates>>,
    request: DuplicatesRequest,
) -> Result<DirectoryPage, NexusError> {
    let (engine, duplicates) = (Arc::clone(&engine), Arc::clone(&duplicates));
    blocking(move || {
        engine.list_found(
            &request.request_id,
            &request.view,
            request.page_size,
            |cancel| duplicates.files(cancel),
        )
    })
    .await
}

/// Every listed copy except the oldest of each file.
#[tauri::command]
pub async fn extra_copies(
    engine: Engine<'_>,
    request: CopiesRequest,
) -> Result<Vec<u32>, NexusError> {
    engine.extra_copies(request.listing_id, &request.view)
}

/// How many files a selection has every copy of.
#[tauri::command]
pub async fn whole_groups(engine: Engine<'_>, selection: Selection) -> Result<u32, NexusError> {
    engine.whole_groups(&selection)
}

#[tauri::command]
pub async fn diagnostics(app: AppHandle) -> Result<Diagnostics, NexusError> {
    let version = app.package_info().version.to_string();
    let folder = app.path().app_local_data_dir().map_err(|_| {
        NexusError::new(
            ErrorCode::IoError,
            "Windows did not say where Nexus keeps its data.",
        )
    })?;
    blocking(move || Ok(crate::diagnostics::collect(version, &folder))).await
}

/// Reports folders that Windows or another program wants to see in Nexus,
/// also those that were asked for before this call.
#[tauri::command]
pub async fn watch_openings(
    openings: State<'_, Arc<Openings>>,
    events: Channel<Opening>,
) -> Result<(), NexusError> {
    openings.listen(Box::new(move |opening| {
        // Fails only when the window is gone.
        let _ = events.send(opening);
    }));
    Ok(())
}

/// Whether Windows opens folders with Nexus.
#[tauri::command]
pub async fn opens_folders(handler: State<'_, Arc<FolderHandler>>) -> Result<bool, NexusError> {
    let handler = Arc::clone(&handler);
    blocking(move || Ok(handler.is_on())).await
}

/// Lets Windows open folders with Nexus, or with what it used before.
#[tauri::command]
pub async fn open_folders(
    handler: State<'_, Arc<FolderHandler>>,
    on: bool,
) -> Result<bool, NexusError> {
    let handler = Arc::clone(&handler);
    blocking(move || {
        let result = handler.set(on);
        nexus_platform_win::announce_associations();
        result.map_err(|_| {
            NexusError::new(
                ErrorCode::AccessDenied,
                "Windows did not let Nexus change this setting.",
            )
        })?;
        Ok(handler.is_on())
    })
    .await
}
