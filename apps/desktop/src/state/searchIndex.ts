import { createStore, type StoreApi } from "zustand/vanilla";
import { toNexusError, type NexusApi } from "../ipc/client";
import type { IndexChange, IndexRoot, IndexStatus, NexusError } from "../ipc/types";

export interface IndexState {
  /** Null until the engine has answered. */
  status: IndexStatus | null;
  watch: () => Promise<void>;
  /** Returns why the change was refused, or null. */
  change: (change: IndexChange) => Promise<NexusError | null>;
}

export type IndexStore = StoreApi<IndexState>;

export function createIndexStore(api: NexusApi): IndexStore {
  return createStore<IndexState>((set) => ({
    status: null,
    // Without a status the interface says that search is not available yet.
    watch: () =>
      api
        .watchIndex((status) => {
          set({ status });
        })
        .catch(() => undefined),
    change: (change) =>
      api.changeIndex(change).then(
        () => null,
        (error: unknown) => toNexusError(error),
      ),
  }));
}

function isInside(path: string, folder: string): boolean {
  const base = folder.toLowerCase().replace(/\\$/, "");
  const text = path.toLowerCase().replace(/\\$/, "");
  return text === base || text.startsWith(`${base}\\`);
}

export type Coverage = "location" | "inside" | "excluded" | "none";

/** How a folder relates to what is searchable. */
export function coverageOf(status: IndexStatus | null, path: string): Coverage {
  if (!status) return "none";
  if (status.excluded.some((folder) => isInside(path, folder))) return "excluded";
  const root = status.roots.find((candidate) => isInside(path, candidate.path));
  if (!root) return "none";
  return isInside(root.path, path) ? "location" : "inside";
}

const STATES: Record<IndexRoot["state"], string> = {
  scanning: "Reading for the first time",
  checking: "Checking for changes",
  ready: "Up to date",
  partial: "Up to date, except for folders Windows did not let Nexus read",
  offline: "Not connected",
  paused: "Paused",
};

export function describeState({ state, watched, unreadable }: IndexRoot): string {
  if (state === "partial") {
    const folders = unreadable === 1 ? "1 folder" : `${unreadable.toLocaleString("en-US")} folders`;
    return `Up to date, except for ${folders} Windows did not let Nexus read`;
  }
  if (state === "ready" && !watched) return "Checked every half hour";
  return STATES[state];
}

/** One line about anything that makes results incomplete, or null. */
export function describeIndex(status: IndexStatus | null): string | null {
  if (!status?.loaded) return "Loading the index…";
  const named = (state: IndexRoot["state"]) =>
    status.roots.filter((root) => root.state === state).map((root) => root.name);
  const scanning = named("scanning");
  if (scanning.length > 0) return `Still reading ${scanning.join(", ")}…`;
  const offline = named("offline");
  if (offline.length > 0) return `Not connected: ${offline.join(", ")}`;
  if (status.paused) return "Paused. Results may be out of date";
  if (named("checking").length > 0) return "Checking for changes…";
  return null;
}
