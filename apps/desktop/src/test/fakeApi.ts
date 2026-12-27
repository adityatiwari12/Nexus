import type { NexusApi } from "../ipc/client";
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
  Entry,
  EntryIdsRequest,
  EntryPosition,
  ExcerptsRequest,
  IndexChange,
  IndexStatus,
  ListRequest,
  LocateRequest,
  NexusError,
  Opening,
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
} from "../ipc/types";
import type { ThumbnailAnswer } from "../ipc/thumbnails";

export function makeEntry(id: number, overrides: Partial<Entry> = {}): Entry {
  return {
    id,
    name: `file-${id}.txt`,
    folder: null,
    kind: "file",
    extension: "txt",
    size: 1024,
    modifiedMs: 1_700_000_000_000,
    hidden: false,
    link: false,
    cloudOnly: false,
    inText: false,
    source: null,
    group: null,
    ...overrides,
  };
}

export function makeOperation(overrides: Partial<Operation> = {}): Operation {
  return {
    id: 1,
    kind: "copy",
    state: "succeeded",
    name: "file-1.txt",
    destination: "Work",
    totalItems: 1,
    doneItems: 1,
    skipped: 0,
    totalBytes: 0,
    doneBytes: 0,
    conflict: null,
    failed: 0,
    failures: [],
    canUndo: true,
    startedMs: 1_700_000_000_000,
    finishedMs: 1_700_000_001_000,
    ...overrides,
  };
}

/** In-memory engine for automated tests only. */
export class FakeApi implements NexusApi {
  folders = new Map<string, Entry[] | NexusError>();
  listRequests: ListRequest[] = [];
  pageRequests: PageRequest[] = [];
  cancelled: string[] = [];
  opened: { entryId: number; allowHydration: boolean }[] = [];
  openError: NexusError | null = null;
  /** When set, list calls wait until the test releases them. */
  gate: Promise<void> | null = null;
  placesResult: Places = {
    knownFolders: [{ kind: "downloads", path: "C:\\Users\\t\\Downloads" }],
    volumes: [
      {
        path: "C:\\",
        label: "System",
        kind: "fixed",
        fileSystem: "NTFS",
        totalBytes: 1000,
        freeBytes: 250,
        ready: true,
      },
    ],
  };
  private listings = new Map<number, { path: string; entries: Entry[] }>();
  private nextId = 1;

  async listDirectory(request: ListRequest): Promise<DirectoryPage> {
    this.listRequests.push(request);
    const gate = this.gate;
    if (gate) await gate;
    let path: string;
    if (request.location.kind === "path") {
      path = request.location.path;
    } else {
      const { listingId, entryId } = request.location.entry;
      const parent = this.listings.get(listingId);
      const entry = parent?.entries.find((candidate) => candidate.id === entryId);
      path = `${parent?.path.replace(/\\$/, "") ?? ""}\\${entry?.name ?? ""}`;
    }
    const folder = this.folders.get(path);
    if (!folder) return Promise.reject(asError({ code: "NOT_FOUND", message: "Missing folder" }));
    if (!Array.isArray(folder)) return Promise.reject(asError(folder));
    const id = this.nextId++;
    this.listings.set(id, { path, entries: folder });
    return this.slice(id, 0, request.pageSize, request.view.filter);
  }

  listPage(request: PageRequest): Promise<DirectoryPage> {
    this.pageRequests.push(request);
    return Promise.resolve(this.slice(request.listingId, request.offset, request.pageSize, request.view.filter));
  }

  cancelRequest(requestId: string): Promise<void> {
    this.cancelled.push(requestId);
    return Promise.resolve();
  }

  openEntry(request: {
    entry: { entryId: number };
    allowHydration: boolean;
  }): Promise<void> {
    this.opened.push({ entryId: request.entry.entryId, allowHydration: request.allowHydration });
    if (this.openError && !request.allowHydration) return Promise.reject(asError(this.openError));
    return Promise.resolve();
  }

  places(): Promise<Places> {
    return Promise.resolve(this.placesResult);
  }

  /** Calls that would change files, in order. */
  changes: unknown[] = [];
  changeError: NexusError | null = null;
  clipboard: ClipboardState | null = null;
  history: Operation[] = [];
  emit: (event: OperationEvent) => void = () => undefined;
  private nextOperation = 1;

  private change<T>(call: unknown, result: T): Promise<T> {
    this.changes.push(call);
    return this.changeError ? Promise.reject(asError(this.changeError)) : Promise.resolve(result);
  }

  entryIds({ listingId, view, start, end }: EntryIdsRequest): Promise<number[]> {
    const { entries } = this.slice(listingId, start, end - start, view.filter);
    return Promise.resolve(entries.map((entry) => entry.id));
  }

  locateEntries({ listingId, view, names }: LocateRequest): Promise<EntryPosition[]> {
    const { entries } = this.slice(listingId, 0, Infinity, view.filter);
    return Promise.resolve(
      entries.flatMap((entry, index) => (names.includes(entry.name) ? [{ id: entry.id, index }] : [])),
    );
  }

  clipboardState = () => Promise.resolve(this.clipboard);

  writeClipboard({ selection, cut }: ClipboardRequest): Promise<ClipboardState> {
    const sequence = (this.clipboard?.sequence ?? 0) + 1;
    this.clipboard = { count: selection.entryIds.length, cut, sequence };
    return Promise.resolve(this.clipboard);
  }

  clearClipboard(sequence: number): Promise<void> {
    if (this.clipboard?.sequence === sequence) this.clipboard = null;
    return Promise.resolve();
  }

  paste = (request: PasteRequest) => this.change({ paste: request }, this.nextOperation++);
  transferEntries = (request: TransferRequest) =>
    this.change({ transfer: request }, this.nextOperation++);
  deleteEntries = (request: DeleteRequest) =>
    this.change({ delete: request }, this.nextOperation++);
  undoOperation = (id: number) => this.change({ undo: id }, this.nextOperation++);
  renameEntry = (request: RenameRequest) =>
    this.change({ rename: request }, makeOperation({ kind: "rename" }));
  createFolder = (listingId: number) =>
    this.change({ createFolder: listingId }, makeOperation({ kind: "createFolder" }));
  resolveConflict = (request: ResolveRequest) => this.change({ resolve: request }, undefined);
  cancelOperation = (id: number) => this.change({ cancel: id }, undefined);
  closeWindow = () => this.change({ close: true }, undefined);

  watchOperations(onEvent: (event: OperationEvent) => void): Promise<void> {
    this.emit = onEvent;
    return Promise.resolve();
  }

  operationHistory = () => Promise.resolve(this.history);
  clearOperationHistory(): Promise<void> {
    this.history = [];
    return Promise.resolve();
  }

  searches: SearchRequest[] = [];
  /** Apart from folders: Home searches as well. */
  private nextSearchId = 1000;
  /** What the next searches answer, besides the page. */
  found: { entries: Entry[] } & Partial<Omit<SearchPage, "page">> = {
    entries: [],
  };
  searchGate: Promise<void> | null = null;
  indexStatus: IndexStatus = {
    loaded: true,
    paused: false,
    roots: [
      {
        path: "C:\\Users\\t\\Downloads",
        name: "Downloads",
        state: "ready",
        items: 1000,
        unreadable: 0,
        watched: true,
      },
    ],
    excluded: [],
    generation: 1,
  };
  emitIndex: (status: IndexStatus) => void = () => undefined;

  async search(request: SearchRequest): Promise<SearchPage> {
    this.searches.push(request);
    const { entries, ...details } = this.found;
    const gate = this.searchGate;
    if (gate) await gate;
    const listingId = this.nextSearchId++;
    this.listings.set(listingId, { path: "", entries });
    return {
      page: this.slice(listingId, 0, request.pageSize, ""),
      chips: [],
      terms: [],
      matches: entries.length,
      toolFiles: 0,
      similar: false,
      scopeCovered: true,
      ...details,
    };
  }

  watchIndex(onStatus: (status: IndexStatus) => void): Promise<void> {
    this.emitIndex = onStatus;
    onStatus(this.indexStatus);
    return Promise.resolve();
  }

  changeIndex = (change: IndexChange) => this.change({ index: change }, undefined);

  contentStatus: ContentStatus = {
    enabled: false,
    state: "ready",
    documents: 0,
    pending: 0,
    unread: { encrypted: 0, damaged: 0, tooLarge: 0, noText: 0 },
    generation: 1,
  };
  emitContent: (status: ContentStatus) => void = () => undefined;
  excerptRequests: ExcerptsRequest[] = [];
  /** Passages by entry. */
  passages = new Map<number, string>();
  previews = new Map<number, Preview>();
  previewed: number[] = [];

  watchContent(onStatus: (status: ContentStatus) => void): Promise<void> {
    this.emitContent = onStatus;
    onStatus(this.contentStatus);
    return Promise.resolve();
  }

  changeContent = (change: ContentChange) => this.change({ content: change }, undefined);

  excerpts(request: ExcerptsRequest): Promise<(string | null)[]> {
    this.excerptRequests.push(request);
    return Promise.resolve(request.entryIds.map((id) => this.passages.get(id) ?? null));
  }

  preview({ entry: { entryId } }: PreviewRequest): Promise<Preview> {
    this.previewed.push(entryId);
    const preview = this.previews.get(entryId);
    return preview
      ? Promise.resolve(preview)
      : Promise.reject(asError({ code: "ACCESS_DENIED", message: "Windows denied access." }));
  }

  thumbnailRequests: ThumbnailsRequest[] = [];
  answerThumbnail: (id: number, answer: ThumbnailAnswer) => void = () => undefined;

  thumbnails(
    request: ThumbnailsRequest,
    onAnswer: (id: number, answer: ThumbnailAnswer) => void,
  ): Promise<void> {
    this.thumbnailRequests.push(request);
    this.answerThumbnail = onAnswer;
    return Promise.resolve();
  }

  previewImage = () => Promise.resolve(new ArrayBuffer(4));

  pieces: number[] = [];
  previewsClosed = 0;

  previewPiece({ index }: PreviewPieceRequest): Promise<ArrayBuffer> {
    this.pieces.push(index);
    return Promise.resolve(new ArrayBuffer(4));
  }

  closePreview(): Promise<void> {
    this.previewsClosed += 1;
    return Promise.resolve();
  }

  downloadsStatus: DownloadsStatus = {
    enabled: false,
    folder: "C:\\Users\\t\\Downloads",
    problem: null,
    total: 0,
    sources: [],
    proposals: [],
    waiting: 0,
    rules: [],
    browsers: [
      { name: "Chrome", connected: false },
      { name: "Edge", connected: false },
    ],
    extensionFolder: null,
    lastReportMs: null,
    generation: 1,
  };
  emitDownloads: (status: DownloadsStatus) => void = () => undefined;
  downloads: Entry[] = [];
  downloadRequests: DownloadsRequest[] = [];
  trials: DownloadRule[] = [];
  trial: RulePreview = { matches: 0, examples: [] };

  watchDownloads(onStatus: (status: DownloadsStatus) => void): Promise<void> {
    this.emitDownloads = onStatus;
    onStatus(this.downloadsStatus);
    return Promise.resolve();
  }

  changeDownloads = (change: DownloadsChange) => this.change({ downloads: change }, undefined);

  listDownloads(request: DownloadsRequest): Promise<DirectoryPage> {
    this.downloadRequests.push(request);
    const listingId = this.nextId++;
    const entries = this.downloads.filter(
      ({ source }) => request.source === null || (source?.label ?? "") === request.source,
    );
    this.listings.set(listingId, { path: "", entries });
    return Promise.resolve(this.slice(listingId, 0, request.pageSize, request.view.filter));
  }

  assignSource = (request: AssignRequest) => this.change({ assign: request }, undefined);

  previewRule(rule: DownloadRule): Promise<RulePreview> {
    this.trials.push(rule);
    return Promise.resolve(this.trial);
  }

  storageReports = new Map<string | null, StorageReport>();

  storage(folder: string | null): Promise<StorageReport> {
    const report = this.storageReports.get(folder);
    return report
      ? Promise.resolve(report)
      : Promise.reject(asError({ code: "UNSUPPORTED", message: "This folder is not searchable." }));
  }

  duplicatesStatus: DuplicatesStatus = {
    running: false,
    stopped: false,
    finishedMs: null,
    folder: null,
    leastBytes: 100_000,
    checkedBytes: 0,
    totalBytes: 0,
    groups: 0,
    extraBytes: 0,
    skipped: 0,
    generation: 0,
  };
  emitDuplicates: (status: DuplicatesStatus) => void = () => undefined;
  duplicates: Entry[] = [];

  watchDuplicates(onStatus: (status: DuplicatesStatus) => void): Promise<void> {
    this.emitDuplicates = onStatus;
    onStatus(this.duplicatesStatus);
    return Promise.resolve();
  }

  changeDuplicates = (change: DuplicatesChange) => this.change({ duplicates: change }, undefined);

  listDuplicates(request: DuplicatesRequest): Promise<DirectoryPage> {
    const listingId = this.nextId++;
    this.listings.set(listingId, { path: "", entries: this.duplicates });
    return Promise.resolve(this.slice(listingId, 0, request.pageSize, request.view.filter));
  }

  extraCopies({ listingId }: CopiesRequest): Promise<number[]> {
    const seen = new Set<number | null>();
    const entries = this.listings.get(listingId)?.entries ?? [];
    return Promise.resolve(
      entries.filter(({ group }) => seen.size === seen.add(group).size).map(({ id }) => id),
    );
  }

  wholeGroups({ listingId, entryIds }: Selection): Promise<number> {
    const entries = this.listings.get(listingId)?.entries ?? [];
    const left = entries.filter(({ id }) => !entryIds.includes(id)).map(({ group }) => group);
    const all = new Set(entries.map(({ group }) => group));
    return Promise.resolve([...all].filter((group) => !left.includes(group)).length);
  }

  diagnostics(): Promise<Diagnostics> {
    return Promise.resolve({
      version: "0.1.0",
      windows: "26300.1",
      webView: "150.0",
      dataFolder: "C:\\Users\\t\\AppData\\Local\\nexus",
      data: [
        { name: "index.db", bytes: 2048 },
        { name: "content", bytes: 1024 },
      ],
    });
  }

  usage: SystemUsage = {
    processor: 12.4,
    memoryUsed: 6 * 1024 ** 3,
    memoryTotal: 16 * 1024 ** 3,
    nexusProcessor: 0.42,
    nexusMemory: 130 * 1024 ** 2,
  };
  systemUsage = () => Promise.resolve(this.usage);

  /** The listing each pane shows, and how to report a change in it. */
  watched = new Map<number, { listingId: number | null; notify: () => void }>();
  shellRequests: ShellRequest[] = [];
  dragged: Selection[] = [];
  dragTargets: (string | null)[] = [];
  emitDrag: (event: DragEvent) => void = () => undefined;

  /** When set, drags last until the test releases them. */
  dragGate: Promise<void> | null = null;

  dragEntries(selection: Selection): Promise<void> {
    this.dragged.push(selection);
    return this.dragGate ?? Promise.resolve();
  }

  watchDrags(onEvent: (event: DragEvent) => void): Promise<void> {
    this.emitDrag = onEvent;
    return Promise.resolve();
  }

  emitOpening: (opening: Opening) => void = () => undefined;

  watchOpenings(onOpening: (opening: Opening) => void): Promise<void> {
    this.emitOpening = onOpening;
    return Promise.resolve();
  }

  handlesFolders = false;
  opensFolders = () => Promise.resolve(this.handlesFolders);

  async openFolders(on: boolean): Promise<boolean> {
    await this.change({ openFolders: on }, undefined);
    this.handlesFolders = on;
    return on;
  }

  dragEffect: DragEffect = "move";

  dragTarget(folder: string | null): Promise<DragEffect> {
    this.dragTargets.push(folder);
    return Promise.resolve(folder === null ? "none" : this.dragEffect);
  }

  dropFiles = (request: DropRequest) => this.change({ drop: request }, this.nextOperation++);

  watchFolder({ pane, listingId }: WatchRequest, notify: () => void): Promise<void> {
    this.watched.set(pane, { listingId, notify });
    return Promise.resolve();
  }

  shellAction(request: ShellRequest): Promise<void> {
    this.shellRequests.push(request);
    return Promise.resolve();
  }

  private slice(id: number, offset: number, size: number, filter: string): DirectoryPage {
    const listing = this.listings.get(id);
    if (!listing) throw new Error("unknown listing in test");
    const entries = listing.entries.filter((e) => e.name.toLowerCase().includes(filter));
    const parts = listing.path.split("\\").filter(Boolean);
    return {
      listingId: id,
      location: {
        path: listing.path,
        name: parts.at(-1) ?? "",
        segments: parts.map((label, i) => ({
          label,
          path: i === 0 ? `${label}\\` : parts.slice(0, i + 1).join("\\"),
        })),
      },
      offset,
      total: entries.length,
      hiddenCount: 0,
      unreadableCount: 0,
      entries: entries.slice(offset, offset + size),
    };
  }
}

/** Tauri rejects with the plain serialized error, not an `Error`. */
function asError(error: NexusError): Error {
  return error as unknown as Error;
}
