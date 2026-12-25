import { createStore, type StoreApi } from "zustand/vanilla";
import { toNexusError, type NexusApi } from "../ipc/client";
import type {
  DirectoryPage,
  Entry,
  EntryRef,
  Location,
  LocationInfo,
  NexusError,
  SortDirection,
  SortKey,
  ViewOptions,
} from "../ipc/types";

export const PAGE_SIZE = 200;
/** Pages kept per folder; the ones furthest from view are released first. */
export const MAX_PAGES = 40;
const MAX_HISTORY = 200;

export type Route =
  | { kind: "home" }
  /** `entry` is set only until the engine has resolved it to a path. */
  | { kind: "folder"; path: string; entry: EntryRef | null };

export interface ReadyFolder {
  status: "ready";
  info: LocationInfo;
  listingId: number;
  total: number;
  hiddenCount: number;
  unreadableCount: number;
  pages: ReadonlyMap<number, Entry[]>;
}

export type FolderState =
  | { status: "loading"; path: string }
  | { status: "error"; path: string; error: NexusError }
  | ReadyFolder;

export interface Notice {
  message: string;
  confirm?: { label: string; run: () => void };
}

export interface Viewport {
  listingId: number | null;
  scrollTop: number;
  active: number;
}

export interface ExplorerState {
  history: { entries: Route[]; index: number };
  folder: FolderState | null;
  view: ViewOptions;
  selectedId: number | null;
  notice: Notice | null;
  /** Where the list was left. Written while scrolling, so it is not reactive. */
  readonly viewport: Viewport;
  goHome: () => void;
  navigate: (path: string) => Promise<void>;
  visit: (route: Route) => Promise<void>;
  activate: (entry: Entry) => Promise<void>;
  back: () => Promise<void>;
  forward: () => Promise<void>;
  up: () => Promise<void>;
  refresh: () => Promise<void>;
  sortBy: (sort: SortKey) => Promise<void>;
  setSort: (sort: SortKey, direction: SortDirection) => Promise<void>;
  toggleHidden: () => Promise<void>;
  setFilter: (filter: string) => Promise<void>;
  ensureRange: (start: number, end: number) => Promise<void>;
  select: (id: number | null) => void;
  dismissNotice: () => void;
  /** Stops outstanding work when the tab closes. */
  dispose: () => void;
}

export type ExplorerStore = StoreApi<ExplorerState>;

export function entryAt(folder: ReadyFolder, index: number): Entry | undefined {
  return folder.pages.get(Math.floor(index / PAGE_SIZE))?.[index % PAGE_SIZE];
}

export function parentPath(folder: FolderState | null): string | null {
  if (folder?.status === "ready") return folder.info.segments.at(-2)?.path ?? null;
  if (folder?.status !== "error") return null;
  // The engine never resolved this location, so only plain drive paths qualify.
  const match = /^([A-Za-z]:)\\(?:(.+)\\)?[^\\]+\\?$/.exec(folder.path);
  return match ? `${match[1] ?? ""}\\${match[2] ?? ""}` : null;
}

export function lastName(path: string): string {
  return path.split("\\").filter(Boolean).at(-1) ?? path;
}

/** For display and for copying; opening uses the entry's identity instead. */
export function pathOf(folder: ReadyFolder, entry: Entry): string {
  return `${folder.info.path.replace(/\\$/, "")}\\${entry.name}`;
}

export function routeTo(folder: ReadyFolder, entry: Entry): Route {
  return {
    kind: "folder",
    path: pathOf(folder, entry),
    entry: { listingId: folder.listingId, entryId: entry.id },
  };
}

function readyFolder(page: DirectoryPage): ReadyFolder {
  return {
    status: "ready",
    info: page.location,
    listingId: page.listingId,
    total: page.total,
    hiddenCount: page.hiddenCount,
    unreadableCount: page.unreadableCount,
    pages: new Map([[Math.floor(page.offset / PAGE_SIZE), page.entries]]),
  };
}

function withPage(pages: ReadonlyMap<number, Entry[]>, page: number, entries: Entry[]) {
  const next = new Map(pages).set(page, entries);
  while (next.size > MAX_PAGES) {
    const furthest = [...next.keys()].reduce((a, b) =>
      Math.abs(b - page) > Math.abs(a - page) ? b : a,
    );
    next.delete(furthest);
  }
  return next;
}

export function createExplorerStore(api: NexusApi): ExplorerStore {
  return createStore<ExplorerState>((set, get) => {
    let activeRequest: string | null = null;
    /** Changes whenever loaded pages stop describing the current view. */
    let viewVersion = 0;
    const inFlight = new Set<number>();

    function resetPages(): number {
      inFlight.clear();
      return ++viewVersion;
    }

    function cancelActive() {
      if (activeRequest === null) return;
      // Best effort: a late answer is ignored whether or not this succeeds.
      api.cancelRequest(activeRequest).catch(() => undefined);
      activeRequest = null;
    }

    async function load(): Promise<void> {
      const { history, view } = get();
      const route = history.entries[history.index];
      cancelActive();
      const version = resetPages();
      if (!route || route.kind === "home") {
        set({ folder: null, selectedId: null, notice: null });
        return;
      }
      const requestId = crypto.randomUUID();
      activeRequest = requestId;
      set({ folder: { status: "loading", path: route.path }, selectedId: null, notice: null });
      const location: Location = route.entry
        ? { kind: "entry", entry: route.entry }
        : { kind: "path", path: route.path };
      try {
        const page = await api.listDirectory({ requestId, location, view, pageSize: PAGE_SIZE });
        if (activeRequest !== requestId) return;
        activeRequest = null;
        const entries = get().history.entries.with(history.index, {
          kind: "folder",
          path: page.location.path,
          entry: null,
        });
        set({ history: { entries, index: history.index }, folder: readyFolder(page) });
        // Sorting may have changed while the request was running.
        if (get().view !== view && version === viewVersion) await applyView(get().view);
      } catch (error) {
        if (activeRequest !== requestId) return;
        activeRequest = null;
        set({ folder: { status: "error", path: route.path, error: toNexusError(error) } });
      }
    }

    function leaveFolder(history: ExplorerState["history"]) {
      set((state) => ({ history, view: { ...state.view, filter: "" } }));
    }

    function visit(route: Route): Promise<void> {
      const { entries, index } = get().history;
      const kept = [...entries.slice(0, index + 1), route].slice(-MAX_HISTORY);
      leaveFolder({ entries: kept, index: kept.length - 1 });
      return load();
    }

    function move(step: number): Promise<void> {
      const { entries, index } = get().history;
      if (!entries[index + step]) return Promise.resolve();
      leaveFolder({ entries, index: index + step });
      return load();
    }

    async function applyView(view: ViewOptions): Promise<void> {
      set({ view });
      const folder = get().folder;
      if (folder?.status !== "ready") return;
      const version = resetPages();
      try {
        const page = await api.listPage({
          listingId: folder.listingId,
          view,
          offset: 0,
          pageSize: PAGE_SIZE,
        });
        if (version === viewVersion) set({ folder: readyFolder(page) });
      } catch (error) {
        if (version === viewVersion) await recover(error);
      }
    }

    /** An expired listing is read again; anything else is shown to the user. */
    async function recover(error: unknown): Promise<void> {
      const failure = toNexusError(error);
      if (failure.code === "STALE_ENTRY") await load();
      else set({ notice: { message: failure.message } });
    }

    async function open(entry: EntryRef, name: string, allowHydration: boolean): Promise<void> {
      set({ notice: null });
      try {
        await api.openEntry({ entry, allowHydration });
      } catch (error) {
        const failure = toNexusError(error);
        set({
          notice:
            failure.code === "HYDRATION_REQUIRED"
              ? {
                  message: `“${name}” is stored online. Opening it downloads the file.`,
                  confirm: {
                    label: "Download and open",
                    run: () => void open(entry, name, true),
                  },
                }
              : { message: failure.message },
        });
      }
    }

    return {
      history: { entries: [{ kind: "home" }], index: 0 },
      folder: null,
      view: { sort: "name", direction: "ascending", showHidden: false, filter: "" },
      selectedId: null,
      notice: null,
      viewport: { listingId: null, scrollTop: 0, active: 0 },

      visit,
      goHome: () => {
        const { entries, index } = get().history;
        if (entries[index]?.kind !== "home") void visit({ kind: "home" });
      },
      navigate: (path) => visit({ kind: "folder", path, entry: null }),
      activate: async (entry) => {
        const folder = get().folder;
        if (folder?.status !== "ready") return;
        const reference = { listingId: folder.listingId, entryId: entry.id };
        if (entry.kind === "directory") {
          await visit(routeTo(folder, entry));
        } else {
          await open(reference, entry.name, false);
        }
      },
      back: () => move(-1),
      forward: () => move(1),
      up: async () => {
        const parent = parentPath(get().folder);
        if (parent !== null) await visit({ kind: "folder", path: parent, entry: null });
      },
      refresh: load,
      sortBy: (sort) => {
        const { view } = get();
        const direction =
          view.sort === sort && view.direction === "ascending" ? "descending" : "ascending";
        return applyView({ ...view, sort, direction });
      },
      setSort: (sort, direction) => applyView({ ...get().view, sort, direction }),
      toggleHidden: () => {
        const { view } = get();
        set({ selectedId: null });
        return applyView({ ...view, showHidden: !view.showHidden });
      },
      setFilter: (filter) => {
        set({ selectedId: null });
        return applyView({ ...get().view, filter });
      },
      ensureRange: async (start, end) => {
        const { folder, view } = get();
        if (folder?.status !== "ready" || folder.total === 0) return;
        const version = viewVersion;
        const first = Math.floor(Math.max(0, start) / PAGE_SIZE);
        const last = Math.floor(Math.min(folder.total - 1, end) / PAGE_SIZE);
        const requests: Promise<void>[] = [];
        for (let page = first; page <= last; page++) {
          if (folder.pages.has(page) || inFlight.has(page)) continue;
          inFlight.add(page);
          requests.push(
            api
              .listPage({
                listingId: folder.listingId,
                view,
                offset: page * PAGE_SIZE,
                pageSize: PAGE_SIZE,
              })
              .then((result) => {
                const current = get().folder;
                if (version !== viewVersion || current?.status !== "ready") return;
                inFlight.delete(page);
                set({
                  folder: { ...current, pages: withPage(current.pages, page, result.entries) },
                });
              })
              .catch(async (error: unknown) => {
                if (version !== viewVersion) return;
                inFlight.delete(page);
                await recover(error);
              }),
          );
        }
        await Promise.all(requests);
      },
      select: (selectedId) => {
        set({ selectedId });
      },
      dismissNotice: () => {
        set({ notice: null });
      },
      dispose: cancelActive,
    };
  });
}
