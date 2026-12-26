import type { ThumbnailAnswer } from "../ipc/thumbnails";

/** Encoded images kept at most. */
const MAX_BYTES = 64 * 1024 * 1024;
/** Roughly what remembering a file costs besides its image. */
const COST = 1000;

interface Known {
  /** Null when there is no thumbnail. */
  url: string | null;
  /** The length of a video in milliseconds. Undefined until the engine tells. */
  duration?: number | null;
  cost: number;
}

/** The thumbnails seen last, for all tabs. The one used longest ago goes first. */
export class ThumbnailStore {
  private known = new Map<string, Known>();
  private cost = 0;
  private listeners = new Map<string, Set<() => void>>();

  constructor(private readonly limit = MAX_BYTES) {}

  /** Undefined when nothing is known yet. */
  url(key: string): string | null | undefined {
    return this.known.get(key)?.url;
  }

  duration(key: string): number | null | undefined {
    return this.known.get(key)?.duration;
  }

  /** Whether the engine need not be asked. Counts as a use. */
  has(key: string, video: boolean): boolean {
    const known = this.known.get(key);
    // Without a picture there is no place for the length.
    if (!known || (video && known.url !== null && known.duration === undefined)) return false;
    this.known.delete(key);
    this.known.set(key, known);
    return true;
  }

  put(key: string, answer: ThumbnailAnswer) {
    const before = this.known.get(key);
    if (answer.kind === "duration") {
      if (!before) return;
      before.duration = answer.ms;
      this.notify(key);
      return;
    }
    this.forget(key);
    const image = answer.kind === "image" ? answer.image : null;
    const known: Known = {
      duration: before?.duration,
      url: image && URL.createObjectURL(new Blob([image])),
      cost: COST + (image?.byteLength ?? 0),
    };
    this.known.set(key, known);
    this.cost += known.cost;
    for (const oldest of this.known.keys()) {
      if (this.cost <= this.limit || oldest === key) break;
      this.forget(oldest);
    }
    this.notify(key);
  }

  private notify(key: string) {
    this.listeners.get(key)?.forEach((notify) => {
      notify();
    });
  }

  subscribe(key: string, notify: () => void): () => void {
    const listeners = this.listeners.get(key) ?? new Set();
    this.listeners.set(key, listeners.add(notify));
    return () => {
      listeners.delete(notify);
      if (listeners.size === 0 && this.listeners.get(key) === listeners) {
        this.listeners.delete(key);
      }
    };
  }

  /** Images already on the screen stay there. */
  private forget(key: string) {
    const known = this.known.get(key);
    if (!known) return;
    if (known.url) URL.revokeObjectURL(known.url);
    this.known.delete(key);
    this.cost -= known.cost;
  }
}
