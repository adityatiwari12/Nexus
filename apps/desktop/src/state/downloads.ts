import { createStore, type StoreApi } from "zustand/vanilla";
import { type NexusApi, toNexusError } from "../ipc/client";
import type {
  DownloadRule,
  DownloadsChange,
  DownloadsStatus,
  FileSource,
  FileType,
  NexusError,
} from "../ipc/types";

export interface DownloadsState {
  /** Null until the engine has answered. */
  status: DownloadsStatus | null;
  watch: () => Promise<void>;
  /** Returns why the change was refused, or null. */
  change: (change: DownloadsChange) => Promise<NexusError | null>;
}

export type DownloadsStore = StoreApi<DownloadsState>;

export function createDownloadsStore(api: NexusApi): DownloadsStore {
  return createStore<DownloadsState>((set) => ({
    status: null,
    // Without a status the interface says that this is not available yet.
    watch: () =>
      api
        .watchDownloads((status) => {
          set({ status });
        })
        .catch(() => undefined),
    change: (change) =>
      api.changeDownloads(change).then(
        () => null,
        (error: unknown) => toNexusError(error),
      ),
  }));
}

/** Never says more than is known. */
export function describeSource(source: FileSource | null): { text: string; reason: string } {
  if (!source) {
    return { text: "Unknown", reason: "Nothing on this computer says where this file came from." };
  }
  switch (source.confidence) {
    case "confirmed":
      return { text: source.label, reason: "Your browser reported this download." };
    case "assigned":
      return { text: source.label, reason: "You set this source." };
    case "inferred":
      return {
        text: `Likely ${source.label}`,
        reason: "Judged by the mark Windows keeps with the file, or by its name.",
      };
  }
}

export function sourceName(label: string | null): string {
  return label || "Unknown";
}

export const FILE_TYPES: Record<FileType, string> = {
  pdf: "PDFs",
  document: "Documents",
  spreadsheet: "Spreadsheets",
  presentation: "Presentations",
  image: "Images",
  video: "Videos",
  audio: "Audio",
  archive: "Archives",
  application: "Applications",
};

/** One sentence that says what a rule does. */
export function describeRule(rule: DownloadRule): string {
  const kinds = [
    ...rule.types.map((type) => FILE_TYPES[type]),
    ...rule.extensions.map((extension) => `.${extension}`),
  ];
  const what = kinds.length > 0 ? kinds.join(", ") : "All files";
  const from = rule.source ? ` from ${rule.source}` : "";
  const sure = rule.confirmedOnly ? ", if a browser confirmed the source" : "";
  const then = {
    leave: "stay where they are",
    review: `suggest ${rule.folder}`,
    move: `move to ${rule.folder}`,
  }[rule.mode];
  return `${what}${from}${sure}: ${then}`;
}
