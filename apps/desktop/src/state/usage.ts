import type { NexusApi } from "../ipc/client";
import type { SystemUsage } from "../ipc/types";
import type { WindowApi } from "../ipc/window";

/** Values in a graph: about one minute. */
export const HISTORY = 60;
const INTERVAL_MS = 1000;
/** A share of the processor takes two readings; the second may follow soon. */
const FIRST_INTERVAL_MS = 250;
const RETRY_MS = 5000;

export interface Usage {
  latest: SystemUsage | null;
  /** Shares from 0 to 100, oldest first. */
  processor: readonly number[];
  memory: readonly number[];
  failed: boolean;
}

const NOTHING: Usage = { latest: null, processor: [], memory: [], failed: false };

const add = (history: readonly number[], value: number) => [...history, value].slice(-HISTORY);

export function memoryShare({ memoryUsed, memoryTotal }: SystemUsage): number {
  return memoryTotal > 0 ? (memoryUsed / memoryTotal) * 100 : 0;
}

/**
 * Asks how busy the computer is, but only while something shows it and the
 * window can be seen. Nothing is measured otherwise.
 */
export class UsageStore {
  private usage = NOTHING;
  private listeners = new Set<() => void>();
  private timer: ReturnType<typeof setTimeout> | undefined;
  /** Counts starts and stops, so that late answers are told apart. */
  private run = 0;
  private running = false;

  private minimized = false;
  private watching = false;

  constructor(
    private readonly api: Pick<NexusApi, "systemUsage">,
    private readonly host: Pick<WindowApi, "watchMinimized">,
  ) {}

  read = (): Usage => this.usage;

  subscribe = (notify: () => void): (() => void) => {
    this.listeners.add(notify);
    if (!this.watching) {
      this.watching = true;
      this.host
        .watchMinimized((minimized) => {
          this.minimized = minimized;
          this.update();
        })
        // Then it is measured while minimized as well.
        .catch(() => undefined);
    }
    if (this.listeners.size === 1) {
      document.addEventListener("visibilitychange", this.update);
      this.update();
    }
    return () => {
      this.listeners.delete(notify);
      if (this.listeners.size > 0) return;
      document.removeEventListener("visibilitychange", this.update);
      this.update();
    };
  };

  private update = () => {
    const seen = !this.minimized && document.visibilityState === "visible";
    const wanted = this.listeners.size > 0 && seen;
    if (wanted === this.running) return;
    this.running = wanted;
    this.run++;
    clearTimeout(this.timer);
    if (!wanted) return;
    // A graph across the pause would show what was not measured.
    this.set(NOTHING);
    void this.measure(this.run);
  };

  private async measure(run: number) {
    let next = INTERVAL_MS;
    try {
      const latest = await this.api.systemUsage();
      if (run !== this.run) return;
      if (latest.processor === null) next = FIRST_INTERVAL_MS;
      const { processor, memory } = this.usage;
      this.set({
        latest,
        processor: latest.processor === null ? processor : add(processor, latest.processor),
        memory: add(memory, memoryShare(latest)),
        failed: false,
      });
    } catch {
      if (run !== this.run) return;
      this.set({ ...NOTHING, failed: true });
      next = RETRY_MS;
    }
    this.timer = setTimeout(() => void this.measure(run), next);
  }

  private set(usage: Usage) {
    this.usage = usage;
    this.listeners.forEach((notify) => {
      notify();
    });
  }
}
