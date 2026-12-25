import { createStore, type StoreApi } from "zustand/vanilla";
import { toNexusError, type NexusApi } from "../ipc/client";
import type {
  ContentChange,
  ContentStatus,
  DuplicatesChange,
  DuplicatesStatus,
  IndexChange,
  IndexRoot,
  IndexStatus,
  NexusError,
} from "../ipc/types";

export interface IndexState {
  /** Null until the engine has answered. */
  status: IndexStatus | null;
  watch: () => Promise<void>;
  /** Returns why the change was refused, or null. */
  change: (change: IndexChange) => Promise<NexusError | null>;
  /** The search for text in documents. Null until the engine has answered. */
  content: ContentStatus | null;
  changeContent: (change: ContentChange) => Promise<NexusError | null>;
  /** The search for equal files. Null until the engine has answered. */
  duplicates: DuplicatesStatus | null;
  changeDuplicates: (change: DuplicatesChange) => Promise<NexusError | null>;
}

export type IndexStore = StoreApi<IndexState>;

const refusal = (request: Promise<void>): Promise<NexusError | null> =>
  request.then(
    () => null,
    (error: unknown) => toNexusError(error),
  );

export function createIndexStore(api: NexusApi): IndexStore {
  return createStore<IndexState>((set) => ({
    status: null,
    // Without a status the interface says that search is not available yet.
    watch: async () => {
      await Promise.allSettled([
        api.watchIndex((status) => {
          set({ status });
        }),
        api.watchContent((content) => {
          set({ content });
        }),
        api.watchDuplicates((duplicates) => {
          set({ duplicates });
        }),
      ]);
    },
    change: (change) => refusal(api.changeIndex(change)),
    content: null,
    changeContent: (change) => refusal(api.changeContent(change)),
    duplicates: null,
    changeDuplicates: (change) => refusal(api.changeDuplicates(change)),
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

/** One line about anything that makes the names incomplete, or null. */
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

const documents = (n: number) => `${n.toLocaleString("en-US")} ${n === 1 ? "document" : "documents"}`;

/** How far the reading of documents is. */
export function describeContent(content: ContentStatus | null): string {
  if (!content?.enabled) return "";
  const left = documents(content.pending);
  switch (content.state) {
    case "unavailable":
      return "The kept text can’t be used. Read the documents again.";
    case "full":
      return `Limit reached. ${documents(content.documents)} read, ${left} left out`;
    case "battery":
      return content.pending > 0
        ? `${left} left. Reading continues when the computer is plugged in`
        : `${documents(content.documents)} read`;
    case "reading":
      return content.pending > 0 ? `Reading the text of ${left}…` : "Looking for documents…";
    case "ready":
      return `${documents(content.documents)} read`;
  }
}

/** Which documents can only be found by name, or null. */
export function describeUnread(content: ContentStatus | null): string | null {
  if (!content) return null;
  const { encrypted, damaged, tooLarge, noText } = content.unread;
  const reasons = (
    [
      [noText, "without text, such as scans"],
      [encrypted, "with a password"],
      [tooLarge, "too large"],
      [damaged, "not readable"],
    ] as const
  ).filter(([count]) => count > 0);
  if (reasons.length === 0) return null;
  const list = reasons.map(([count, reason]) => `${count.toLocaleString("en-US")} ${reason}`);
  return `Found by name only: ${list.join(", ")}`;
}

/** One line about anything that makes results incomplete, or null. */
export function describeSearch({ status, content }: IndexState): string | null {
  const index = describeIndex(status);
  if (index) return index;
  return content?.enabled && content.state !== "ready" ? describeContent(content) : null;
}
