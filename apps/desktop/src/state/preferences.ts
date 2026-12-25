import { create } from "zustand";
import { persist } from "zustand/middleware";

export type ThemePreference = "system" | "light" | "dark";
export type Density = "compact" | "standard" | "comfortable";
export type Column = "name" | "folder" | "source" | "modified" | "type" | "size";

export interface SavedSearch {
  text: string;
  scope: string | null;
}

const MAX_SAVED_SEARCHES = 50;
const MAX_SAVED_LENGTH = 512;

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
  searches: SavedSearch[];
}

interface Preferences extends Saved {
  setTheme: (theme: ThemePreference) => void;
  setDensity: (density: Density) => void;
  toggleSidebar: () => void;
  setSidebarWidth: (width: number) => void;
  setColumnWidth: (column: Column, width: number) => void;
  /** Saves a search, or forgets it if it is saved. */
  toggleSearch: (search: SavedSearch) => void;
}

const DEFAULTS: Saved = {
  theme: "system",
  density: "standard",
  sidebarCollapsed: false,
  sidebarWidth: SIDEBAR.initial,
  columns: COLUMN_WIDTHS,
  searches: [],
};

function within(value: unknown, { min, max }: { min: number; max: number }, fallback: number) {
  return typeof value === "number" && value >= min && value <= max ? value : fallback;
}

export function sameSearch(a: SavedSearch, b: SavedSearch): boolean {
  return a.text === b.text && a.scope === b.scope;
}

function readSearches(value: unknown): SavedSearch[] {
  if (!Array.isArray(value)) return [];
  return value.slice(0, MAX_SAVED_SEARCHES).flatMap((item: unknown) => {
    if (typeof item !== "object" || item === null) return [];
    const { text, scope } = item as Partial<Record<keyof SavedSearch, unknown>>;
    if (typeof text !== "string" || !text.trim() || text.length > MAX_SAVED_LENGTH) return [];
    return [{ text, scope: typeof scope === "string" ? scope : null }];
  });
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
      toggleSearch: (search) => {
        set(({ searches }) => {
          const others = searches.filter((saved) => !sameSearch(saved, search));
          if (others.length < searches.length) return { searches: others };
          return { searches: [...searches, search].slice(-MAX_SAVED_SEARCHES) };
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
