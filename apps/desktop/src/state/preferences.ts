import { create } from "zustand";
import { persist } from "zustand/middleware";

export type ThemePreference = "system" | "light" | "dark";
export type Density = "compact" | "standard" | "comfortable";
export type Column = "name" | "folder" | "source" | "modified" | "type" | "size";

export const VIEW_MODES = ["details", "small", "medium", "large", "extraLarge"] as const;
export type ViewMode = (typeof VIEW_MODES)[number];
/** Lists whose items come from many folders are remembered by their kind. */
export type ViewKey = string;

/** A search that is kept in the sidebar. Its files stay where they are. */
export interface Collection extends SavedSearch {
  /** Empty: the search is its own name. */
  name: string;
}

export interface SavedSearch {
  text: string;
  scope: string | null;
}

const MAX_SAVED_SEARCHES = 50;
export const MAX_PINS = 50;
/** Folders whose view is remembered. The ones set longest ago are forgotten first. */
export const MAX_VIEW_MODES = 500;
/** Longer than any path Windows accepts. */
const MAX_PATH = 32_767;
export const MAX_SAVED_LENGTH = 512;
export const MAX_COLLECTION_NAME = 60;

/** What a new user finds in the sidebar. All of it can be changed. */
export const FIRST_COLLECTIONS: readonly Collection[] = [
  { name: "This week", text: "files from last 7 days", scope: null },
  { name: "Screenshots", text: "screenshots", scope: null },
  { name: "Large files", text: "files larger than 100 MB", scope: null },
];

export const ROW_HEIGHT: Record<Density, number> = { compact: 26, standard: 30, comfortable: 38 };

export const SIDEBAR = { min: 160, max: 296, initial: 200 };
export const COLUMN = { min: 72, max: 900 };
export const COLUMN_WIDTHS: Record<Column, number> = {
  name: 400,
  folder: 260,
  source: 180,
  modified: 168,
  type: 168,
  size: 88,
};

interface Saved {
  theme: ThemePreference;
  density: Density;
  sidebarCollapsed: boolean;
  sidebarWidth: number;
  columns: Record<Column, number>;
  searches: Collection[];
  /** Paths of the folders kept in the sidebar. */
  pins: string[];
  /** Views other than details, newest last. */
  viewModes: [ViewKey, ViewMode][];
}

interface Preferences extends Saved {
  setTheme: (theme: ThemePreference) => void;
  setDensity: (density: Density) => void;
  toggleSidebar: () => void;
  setSidebarWidth: (width: number) => void;
  setColumnWidth: (column: Column, width: number) => void;
  setViewMode: (key: ViewKey, mode: ViewMode) => void;
  /** Saves a search, or forgets it if it is saved. */
  toggleSearch: (search: SavedSearch) => void;
  /** Without `next`, forgets the collection. */
  changeCollection: (collection: SavedSearch, next: Collection | null) => void;
  moveCollection: (collection: SavedSearch, step: 1 | -1) => void;
  /** Keeps a folder in the sidebar, or takes it out again. */
  togglePin: (path: string) => void;
  movePin: (path: string, step: 1 | -1) => void;
}

const DEFAULTS: Saved = {
  theme: "system",
  density: "standard",
  sidebarCollapsed: false,
  sidebarWidth: SIDEBAR.initial,
  columns: COLUMN_WIDTHS,
  searches: [...FIRST_COLLECTIONS],
  pins: [],
  viewModes: [],
};

function within(value: unknown, { min, max }: { min: number; max: number }, fallback: number) {
  return typeof value === "number" && value >= min && value <= max ? value : fallback;
}

export function sameSearch(a: SavedSearch, b: SavedSearch): boolean {
  return a.text === b.text && a.scope === b.scope;
}

/** Windows ignores case in paths. */
export function samePath(a: string, b: string): boolean {
  return a.toLowerCase() === b.toLowerCase();
}

/** The list with one item a place further up or down, if there is such a place. */
function shifted<T>(list: T[], from: number, step: 1 | -1): T[] {
  const item = list[from];
  const to = from + step;
  if (item === undefined || to < 0 || to >= list.length) return list;
  return list.toSpliced(from, 1).toSpliced(to, 0, item);
}

function readPins(value: unknown): string[] {
  if (!Array.isArray(value)) return [];
  const pins: string[] = [];
  for (const path of value.slice(0, MAX_PINS) as unknown[]) {
    if (typeof path !== "string" || !path.trim() || path.length > MAX_PATH) continue;
    if (!pins.some((pin) => samePath(pin, path))) pins.push(path);
  }
  return pins;
}

function readSearches(value: unknown): Collection[] {
  if (!Array.isArray(value)) return DEFAULTS.searches;
  return value.slice(0, MAX_SAVED_SEARCHES).flatMap((item: unknown) => {
    if (typeof item !== "object" || item === null) return [];
    const { name, text, scope } = item as Partial<Record<keyof Collection, unknown>>;
    if (typeof text !== "string" || !text.trim() || text.length > MAX_SAVED_LENGTH) return [];
    return [
      {
        name: typeof name === "string" ? name.slice(0, MAX_COLLECTION_NAME) : "",
        text,
        scope: typeof scope === "string" ? scope : null,
      },
    ];
  });
}

export function viewModeOf({ viewModes }: Pick<Saved, "viewModes">, key: ViewKey): ViewMode {
  return viewModes.find(([saved]) => saved === key)?.[1] ?? "details";
}

function readViewModes(value: unknown): Saved["viewModes"] {
  if (!Array.isArray(value)) return [];
  const known = new Map<ViewKey, ViewMode>();
  for (const item of value.slice(-MAX_VIEW_MODES) as unknown[]) {
    if (!Array.isArray(item)) continue;
    const [key, saved] = item as unknown[];
    const mode = VIEW_MODES.find((candidate) => candidate === saved);
    if (typeof key !== "string" || !key || key.length > MAX_PATH) continue;
    if (mode && mode !== "details") known.set(key, mode);
  }
  return [...known];
}

/** Stored values are untrusted: anything unexpected becomes the default. */
export function readPreferences(stored: unknown): Saved {
  const saved = (typeof stored === "object" ? (stored ?? {}) : {}) as Partial<
    Record<keyof Saved, unknown>
  >;
  const columns = (
    typeof saved.columns === "object" ? (saved.columns ?? {}) : {}
  ) as Partial<Record<Column, unknown>>;
  const width = (column: Column) => within(columns[column], COLUMN, COLUMN_WIDTHS[column]);
  return {
    theme: saved.theme === "light" || saved.theme === "dark" ? saved.theme : DEFAULTS.theme,
    density:
      saved.density === "compact" || saved.density === "comfortable"
        ? saved.density
        : DEFAULTS.density,
    sidebarCollapsed: saved.sidebarCollapsed === true,
    sidebarWidth: within(saved.sidebarWidth, SIDEBAR, SIDEBAR.initial),
    columns: {
      name: width("name"),
      folder: width("folder"),
      source: width("source"),
      modified: width("modified"),
      type: width("type"),
      size: width("size"),
    },
    searches: readSearches(saved.searches),
    pins: readPins(saved.pins),
    viewModes: readViewModes(saved.viewModes),
  };
}

export const usePreferences = create<Preferences>()(
  persist(
    (set) => ({
      ...DEFAULTS,
      setTheme: (theme) => {
        set({ theme });
      },
      setDensity: (density) => {
        set({ density });
      },
      toggleSidebar: () => {
        set((state) => ({ sidebarCollapsed: !state.sidebarCollapsed }));
      },
      setSidebarWidth: (sidebarWidth) => {
        set({ sidebarWidth });
      },
      setColumnWidth: (column, width) => {
        set((state) => ({ columns: { ...state.columns, [column]: width } }));
      },
      setViewMode: (key, mode) => {
        set(({ viewModes }) => {
          const others = viewModes.filter(([saved]) => saved !== key);
          if (mode === "details") return { viewModes: others };
          return { viewModes: [...others, [key, mode] satisfies [ViewKey, ViewMode]].slice(-MAX_VIEW_MODES) };
        });
      },
      toggleSearch: (search) => {
        set(({ searches }) => {
          const others = searches.filter((saved) => !sameSearch(saved, search));
          if (others.length < searches.length) return { searches: others };
          return { searches: [...searches, { ...search, name: "" }].slice(-MAX_SAVED_SEARCHES) };
        });
      },
      changeCollection: (collection, next) => {
        set(({ searches }) => ({
          searches: searches.flatMap((saved) => {
            if (sameSearch(saved, collection)) return next ? [next] : [];
            // Two of the same search could not be told apart.
            return next && sameSearch(saved, next) ? [] : [saved];
          }),
        }));
      },
      moveCollection: (collection, step) => {
        set(({ searches }) => {
          const from = searches.findIndex((saved) => sameSearch(saved, collection));
          return { searches: shifted(searches, from, step) };
        });
      },
      togglePin: (path) => {
        set(({ pins }) => {
          const others = pins.filter((pin) => !samePath(pin, path));
          if (others.length < pins.length) return { pins: others };
          return { pins: [...pins, path].slice(-MAX_PINS) };
        });
      },
      movePin: (path, step) => {
        set(({ pins }) => {
          const from = pins.findIndex((pin) => samePath(pin, path));
          return { pins: shifted(pins, from, step) };
        });
      },
    }),
    {
      name: "nexus.preferences",
      version: 1,
      merge: (stored, current) => ({ ...current, ...readPreferences(stored) }),
    },
  ),
);
