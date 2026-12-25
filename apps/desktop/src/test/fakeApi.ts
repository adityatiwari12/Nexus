import type { NexusApi } from "../ipc/client";
import type {
  DirectoryPage,
  Entry,
  ListRequest,
  NexusError,
  PageRequest,
  Places,
} from "../ipc/types";

export function makeEntry(id: number, overrides: Partial<Entry> = {}): Entry {
  return {
    id,
    name: `file-${id}.txt`,
    kind: "file",
    extension: "txt",
    size: 1024,
    modifiedMs: 1_700_000_000_000,
    hidden: false,
    link: false,
    cloudOnly: false,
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
