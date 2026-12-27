import { Channel, invoke } from "@tauri-apps/api/core";
import type {
  AssignRequest,
  ClipboardRequest,
  ClipboardState,
  ContentChange,
  ContentStatus,
  DeleteRequest,
  Diagnostics,
  DirectoryPage,
  DownloadRule,
  DownloadsChange,
  DownloadsRequest,
  DownloadsStatus,
  CopiesRequest,
  DragEffect,
  DragEvent,
  DropRequest,
  DuplicatesChange,
  DuplicatesRequest,
  DuplicatesStatus,
  EntryIdsRequest,
  EntryPosition,
  ExcerptsRequest,
  IndexChange,
  IndexStatus,
  ListRequest,
  LocateRequest,
  NexusError,
  Opening,
  OpenRequest,
  Operation,
  OperationEvent,
  PageRequest,
  PasteRequest,
  Places,
  Preview,
  PreviewPieceRequest,
  PreviewRequest,
  RenameRequest,
  ResolveRequest,
  RulePreview,
  SearchPage,
  SearchRequest,
  Selection,
  ShellRequest,
  StorageReport,
  SystemUsage,
  ThumbnailsRequest,
  TransferRequest,
  WatchRequest,
} from "./types";
import { readThumbnail, type ThumbnailAnswer } from "./thumbnails";

/** Everything the interface may ask of the engine. */
export interface NexusApi {
  listDirectory(request: ListRequest): Promise<DirectoryPage>;
  listPage(request: PageRequest): Promise<DirectoryPage>;
  cancelRequest(requestId: string): Promise<void>;
  openEntry(request: OpenRequest): Promise<void>;
  places(): Promise<Places>;
  entryIds(request: EntryIdsRequest): Promise<number[]>;
  locateEntries(request: LocateRequest): Promise<EntryPosition[]>;
  clipboardState(): Promise<ClipboardState | null>;
  writeClipboard(request: ClipboardRequest): Promise<ClipboardState>;
  clearClipboard(sequence: number): Promise<void>;
  /** Copies, moves, deletions and undo return at once; events tell the rest. */
  paste(request: PasteRequest): Promise<number>;
  deleteEntries(request: DeleteRequest): Promise<number>;
  undoOperation(id: number): Promise<number>;
  renameEntry(request: RenameRequest): Promise<Operation>;
  createFolder(listingId: number): Promise<Operation>;
  watchOperations(onEvent: (event: OperationEvent) => void): Promise<void>;
  resolveConflict(request: ResolveRequest): Promise<void>;
  cancelOperation(id: number): Promise<void>;
  operationHistory(): Promise<Operation[]>;
  clearOperationHistory(): Promise<void>;
  /** Stops running operations safely, then closes the window. */
  closeWindow(): Promise<void>;
  search(request: SearchRequest): Promise<SearchPage>;
  /** Reports the state of the search index now and after every change. */
  watchIndex(onStatus: (status: IndexStatus) => void): Promise<void>;
  changeIndex(change: IndexChange): Promise<void>;
  /** Like `watchIndex`, for the text of documents. */
  watchContent(onStatus: (status: ContentStatus) => void): Promise<void>;
  changeContent(change: ContentChange): Promise<void>;
  /** The passage that matches in each document, in the order asked for. */
  excerpts(request: ExcerptsRequest): Promise<(string | null)[]>;
  /** Finds or makes pictures of files, until the pane asks for others. */
  thumbnails(
    request: ThumbnailsRequest,
    onAnswer: (id: number, answer: ThumbnailAnswer) => void,
  ): Promise<void>;
  preview(request: PreviewRequest): Promise<Preview>;
  previewImage(request: PreviewRequest): Promise<ArrayBuffer>;
  /** A picture in the document that `preview` described last. */
  previewPiece(request: PreviewPieceRequest): Promise<ArrayBuffer>;
  /** Gives back what an open document takes. */
  closePreview(): Promise<void>;
  /** Like `watchIndex`, for the followed downloads. */
  watchDownloads(onStatus: (status: DownloadsStatus) => void): Promise<void>;
  changeDownloads(change: DownloadsChange): Promise<void>;
  listDownloads(request: DownloadsRequest): Promise<DirectoryPage>;
  assignSource(request: AssignRequest): Promise<void>;
  /** What a rule would do now. Moves nothing. */
  previewRule(rule: DownloadRule): Promise<RulePreview>;
  /** Reports changes in the folder a pane shows, until the pane asks again. */
  watchFolder(request: WatchRequest, onChange: () => void): Promise<void>;
  /** Copies or moves listed entries to another listed folder. */
  transferEntries(request: TransferRequest): Promise<number>;
  /** Lets the user drag listed entries, until they let go of the button. */
  dragEntries(selection: Selection): Promise<void>;
  /** Reports files from any program that are dragged over the window. */
  watchDrags(onEvent: (event: DragEvent) => void): Promise<void>;
  /** Tells Windows which folder is under the pointer, and what a drop does there. */
  dragTarget(folder: string | null): Promise<DragEffect>;
  dropFiles(request: DropRequest): Promise<number>;
  /** What takes up space in a folder, or in all searchable places. */
  storage(folder: string | null): Promise<StorageReport>;
  /** Like `watchIndex`, for the search for equal files. */
  watchDuplicates(onStatus: (status: DuplicatesStatus) => void): Promise<void>;
  changeDuplicates(change: DuplicatesChange): Promise<void>;
  listDuplicates(request: DuplicatesRequest): Promise<DirectoryPage>;
  /** Every listed copy except the oldest of each file. */
  extraCopies(request: CopiesRequest): Promise<number[]>;
  /** How many files a selection has every copy of. */
  wholeGroups(selection: Selection): Promise<number>;
  /** Facts about Nexus itself, for a report about a problem. */
  diagnostics(): Promise<Diagnostics>;
  /** How busy the computer is since the call before. */
  systemUsage(): Promise<SystemUsage>;
  /** Opens a window of Windows about the selection. */
  shellAction(request: ShellRequest): Promise<void>;
  /** Reports folders that Windows or another program wants to see in Nexus. */
  watchOpenings(onOpening: (opening: Opening) => void): Promise<void>;
  /** Whether Windows opens folders with Nexus. */
  opensFolders(): Promise<boolean>;
  openFolders(on: boolean): Promise<boolean>;
}

export const tauriApi: NexusApi = {
  listDirectory: (request) => invoke("list_directory", { request }),
  listPage: (request) => invoke("list_page", { request }),
  cancelRequest: (requestId) => invoke("cancel_request", { requestId }),
  openEntry: (request) => invoke("open_entry", { request }),
  places: () => invoke("places"),
  entryIds: (request) => invoke("entry_ids", { request }),
  locateEntries: (request) => invoke("locate_entries", { request }),
  clipboardState: () => invoke("clipboard_state"),
  writeClipboard: (request) => invoke("write_clipboard", { request }),
  clearClipboard: (sequence) => invoke("clear_clipboard", { sequence }),
  paste: (request) => invoke("paste", { request }),
  deleteEntries: (request) => invoke("delete_entries", { request }),
  undoOperation: (id) => invoke("undo_operation", { id }),
  renameEntry: (request) => invoke("rename_entry", { request }),
  createFolder: (listingId) => invoke("create_folder", { listingId }),
  watchOperations: (onEvent) => invoke("watch_operations", { events: new Channel(onEvent) }),
  resolveConflict: (request) => invoke("resolve_conflict", { request }),
  cancelOperation: (id) => invoke("cancel_operation", { id }),
  operationHistory: () => invoke("operation_history"),
  clearOperationHistory: () => invoke("clear_operation_history"),
  closeWindow: () => invoke("close_window"),
  search: (request) => invoke("search", { request }),
  watchIndex: (onStatus) => invoke("watch_index", { events: new Channel(onStatus) }),
  changeIndex: (change) => invoke("change_index", { change }),
  watchContent: (onStatus) => invoke("watch_content", { events: new Channel(onStatus) }),
  changeContent: (change) => invoke("change_content", { change }),
  excerpts: (request) => invoke("excerpts", { request }),
  thumbnails: (request, onAnswer) =>
    invoke("thumbnails", {
      request,
      events: new Channel<ArrayBuffer>((message) => {
        const { id, answer } = readThumbnail(message);
        onAnswer(id, answer);
      }),
    }),
  preview: (request) => invoke("preview", { request }),
  previewImage: (request) => invoke("preview_image", { request }),
  previewPiece: (request) => invoke("preview_piece", { request }),
  closePreview: () => invoke("close_preview"),
  watchDownloads: (onStatus) => invoke("watch_downloads", { events: new Channel(onStatus) }),
  changeDownloads: (change) => invoke("change_downloads", { change }),
  listDownloads: (request) => invoke("list_downloads", { request }),
  assignSource: (request) => invoke("assign_source", { request }),
  previewRule: (rule) => invoke("preview_rule", { rule }),
  watchFolder: (request, onChange) =>
    invoke("watch_folder", { request, events: new Channel(onChange) }),
  transferEntries: (request) => invoke("transfer_entries", { request }),
  dragEntries: (selection) => invoke("drag_entries", { selection }),
  watchDrags: (onEvent) => invoke("watch_drags", { events: new Channel(onEvent) }),
  dragTarget: (folder) => invoke("drag_target", { folder }),
  dropFiles: (request) => invoke("drop_files", { request }),
  storage: (folder) => invoke("storage", { folder }),
  watchDuplicates: (onStatus) => invoke("watch_duplicates", { events: new Channel(onStatus) }),
  changeDuplicates: (change) => invoke("change_duplicates", { change }),
  listDuplicates: (request) => invoke("list_duplicates", { request }),
  extraCopies: (request) => invoke("extra_copies", { request }),
  wholeGroups: (selection) => invoke("whole_groups", { selection }),
  diagnostics: () => invoke("diagnostics"),
  systemUsage: () => invoke("system_usage"),
  shellAction: (request) => invoke("shell_action", { request }),
  watchOpenings: (onOpening) => invoke("watch_openings", { events: new Channel(onOpening) }),
  opensFolders: () => invoke("opens_folders"),
  openFolders: (on) => invoke("open_folders", { on }),
};

export function toNexusError(error: unknown): NexusError {
  if (typeof error === "object" && error !== null && "code" in error && "message" in error) {
    return error as NexusError;
  }
  return { code: "IO_ERROR", message: "Nexus could not complete the request." };
}
