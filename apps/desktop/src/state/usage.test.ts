import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { SystemUsage } from "../ipc/types";
import { HISTORY, UsageStore } from "./usage";

const usage = (processor: number | null): SystemUsage => ({
  processor,
  memoryUsed: 6,
  memoryTotal: 10,
  nexusProcessor: processor === null ? null : 1,
  nexusMemory: 1,
});

let minimize: (minimized: boolean) => void;
const host = {
  watchMinimized(onChange: typeof minimize) {
    minimize = onChange;
    return Promise.resolve();
  },
};

let visibility: DocumentVisibilityState;
function show(state: DocumentVisibilityState) {
  visibility = state;
  document.dispatchEvent(new Event("visibilitychange"));
}

beforeEach(() => {
  vi.useFakeTimers();
  visibility = "visible";
  vi.spyOn(document, "visibilityState", "get").mockImplementation(() => visibility);
});
afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe("UsageStore", () => {
  it("measures once a second for all who watch, and keeps a minute", async () => {
    const systemUsage = vi.fn(() => Promise.resolve(usage(20)));
    systemUsage.mockResolvedValueOnce(usage(null));
    const store = new UsageStore({ systemUsage }, host);
    await vi.advanceTimersByTimeAsync(5000);
    expect(systemUsage).not.toHaveBeenCalled();

    const stops = [store.subscribe(vi.fn()), store.subscribe(vi.fn())];
    await vi.advanceTimersByTimeAsync(0);
    expect(store.read()).toMatchObject({ latest: { processor: null }, processor: [], memory: [60] });
    await vi.advanceTimersByTimeAsync(250);
    expect(store.read().processor).toEqual([20]);
    await vi.advanceTimersByTimeAsync(3000);
    expect(systemUsage).toHaveBeenCalledTimes(5);
    await vi.advanceTimersByTimeAsync(100_000);
    expect(store.read().processor).toHaveLength(HISTORY);
    expect(store.read().memory).toHaveLength(HISTORY);

    for (const stop of stops) stop();
    systemUsage.mockClear();
    await vi.advanceTimersByTimeAsync(5000);
    expect(systemUsage).not.toHaveBeenCalled();
  });

  it("stops while the window is hidden, and starts a new graph after", async () => {
    let answer: (value: SystemUsage) => void = () => undefined;
    const systemUsage = vi.fn(() => Promise.resolve(usage(20)));
    const store = new UsageStore({ systemUsage }, host);
    store.subscribe(vi.fn());
    await vi.advanceTimersByTimeAsync(3000);
    expect(store.read().processor).toHaveLength(4);
    systemUsage.mockImplementationOnce(() => new Promise((resolve) => (answer = resolve)));
    await vi.advanceTimersByTimeAsync(1000);
    show("hidden");
    systemUsage.mockClear();
    await vi.advanceTimersByTimeAsync(60_000);
    expect(systemUsage).not.toHaveBeenCalled();

    show("visible");
    answer(usage(99));
    await vi.advanceTimersByTimeAsync(0);
    expect(store.read().processor).toEqual([20]);
  });

  it("stops while the window is minimized", async () => {
    const systemUsage = vi.fn(() => Promise.resolve(usage(20)));
    const store = new UsageStore({ systemUsage }, host);
    store.subscribe(vi.fn());
    await vi.advanceTimersByTimeAsync(2000);
    minimize(true);
    systemUsage.mockClear();
    await vi.advanceTimersByTimeAsync(5000);
    expect(systemUsage).not.toHaveBeenCalled();
    minimize(false);
    await vi.advanceTimersByTimeAsync(0);
    expect(store.read().processor).toEqual([20]);
  });

  it("says when Windows does not answer, and tries again later", async () => {
    const systemUsage = vi.fn(() => Promise.resolve(usage(20)));
    systemUsage.mockRejectedValueOnce(new Error("no"));
    const store = new UsageStore({ systemUsage }, host);
    store.subscribe(vi.fn());
    await vi.advanceTimersByTimeAsync(0);
    expect(store.read()).toMatchObject({ failed: true, latest: null });
    await vi.advanceTimersByTimeAsync(5000);
    expect(store.read()).toMatchObject({ failed: false, processor: [20] });
  });
});
