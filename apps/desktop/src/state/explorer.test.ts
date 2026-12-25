import { beforeEach, describe, expect, it, vi } from "vitest";
import { FakeApi, makeEntry } from "../test/fakeApi";
import { createExplorerStore, entryAt, MAX_PAGES, PAGE_SIZE, type ExplorerStore } from "./explorer";

let api: FakeApi;
let store: ExplorerStore;
const state = () => store.getState();
const route = () => state().history.entries[state().history.index];

beforeEach(() => {
  api = new FakeApi();
  api.folders.set("C:\\A", [makeEntry(0, { name: "B", kind: "directory", extension: "" })]);
  api.folders.set("C:\\A\\B", [makeEntry(0)]);
  api.folders.set("C:\\", []);
  store = createExplorerStore(api);
});

describe("navigation", () => {
  it("starts at Home and loads a folder", async () => {
    expect(route()).toEqual({ kind: "home" });
    await state().navigate("C:\\A");
    expect(state().folder).toMatchObject({ status: "ready", total: 1 });
  });

  it("moves back and forward, and drops the forward branch on a new visit", async () => {
    await state().navigate("C:\\A");
    await state().navigate("C:\\A\\B");
    await state().back();
    expect(route()).toMatchObject({ path: "C:\\A" });
    await state().forward();
    expect(route()).toMatchObject({ path: "C:\\A\\B" });
    await state().back();
    await state().navigate("C:\\");
    expect(state().history.entries).toHaveLength(3);
    await state().forward();
    expect(route()).toMatchObject({ path: "C:\\" });
  });

  it("goes up one level and stops at the root", async () => {
    await state().navigate("C:\\A\\B");
    await state().up();
    expect(route()).toMatchObject({ path: "C:\\A" });
    await state().up();
    expect(route()).toMatchObject({ path: "C:\\" });
    await state().up();
    expect(route()).toMatchObject({ path: "C:\\" });
  });

  it("enters folders by entry identity, then remembers the resolved path", async () => {
    await state().navigate("C:\\A");
    await state().activate(makeEntry(0, { name: "B", kind: "directory" }));
    expect(api.listRequests.at(-1)?.location.kind).toBe("entry");
    expect(route()).toEqual({ kind: "folder", path: "C:\\A\\B", entry: null });
  });

  it("keeps the failed location so it can be retried", async () => {
    await state().navigate("C:\\later");
    expect(state().folder).toMatchObject({ status: "error", error: { code: "NOT_FOUND" } });
    api.folders.set("C:\\later", []);
    await state().refresh();
    expect(state().folder).toMatchObject({ status: "ready", total: 0 });
  });

  it.each([
    ["C:\\A\\gone", "C:\\A"],
    ["C:\\gone", "C:\\"],
  ])("goes up from the missing folder %s", async (path, parent) => {
    await state().navigate(path);
    await state().up();
    expect(route()).toMatchObject({ path: parent });
  });

  it("cancels a slow request and ignores its late answer", async () => {
    let release: () => void = () => undefined;
    api.gate = new Promise((resolve) => (release = resolve));
    const slow = state().navigate("C:\\A");
    api.gate = null;
    await state().navigate("C:\\A\\B");
    release();
    await slow;
    expect(api.cancelled).toEqual([api.listRequests[0]?.requestId]);
    expect(state().folder).toMatchObject({ info: { path: "C:\\A\\B" } });
  });
});

describe("large folders", () => {
  beforeEach(async () => {
    api.folders.set(
      "C:\\big",
      Array.from({ length: 50_000 }, (_, i) => makeEntry(i)),
    );
    await state().navigate("C:\\big");
  });

  it("requests only the pages that are visible, once", async () => {
    await Promise.all([state().ensureRange(410, 450), state().ensureRange(410, 450)]);
    expect(api.pageRequests.map((r) => r.offset)).toEqual([400]);
    const folder = state().folder;
    expect(folder?.status === "ready" && entryAt(folder, 410)?.id).toBe(410);
    expect(folder?.status === "ready" && entryAt(folder, 5_000)).toBeUndefined();
  });

  it("keeps a bounded number of pages in memory", async () => {
    for (let page = 1; page < MAX_PAGES + 20; page++) {
      await state().ensureRange(page * PAGE_SIZE, page * PAGE_SIZE + 10);
    }
    const folder = state().folder;
    if (folder?.status !== "ready") throw new Error("not ready");
    expect(folder.pages.size).toBeLessThanOrEqual(MAX_PAGES);
    expect(entryAt(folder, (MAX_PAGES + 19) * PAGE_SIZE)).toBeDefined();
  });
});

describe("view and opening", () => {
  it("re-sorts the current listing and toggles direction", async () => {
    await state().navigate("C:\\A");
    await state().sortBy("size");
    expect(api.pageRequests.at(-1)?.view).toMatchObject({ sort: "size", direction: "ascending" });
    await state().sortBy("size");
    expect(api.pageRequests.at(-1)?.view).toMatchObject({ direction: "descending" });
    expect(api.listRequests).toHaveLength(1);
  });

  it("asks before downloading a cloud-only file", async () => {
    await state().navigate("C:\\A\\B");
    api.openError = { code: "HYDRATION_REQUIRED", message: "Cloud only" };
    await state().activate(makeEntry(0));
    expect(state().notice?.confirm).toBeDefined();
    expect(api.opened).toEqual([{ entryId: 0, allowHydration: false }]);
    state().notice?.confirm?.run();
    await vi.waitFor(() => {
      expect(api.opened.at(-1)).toEqual({ entryId: 0, allowHydration: true });
    });
  });

  it("reports a failed open instead of pretending it worked", async () => {
    await state().navigate("C:\\A\\B");
    api.openError = { code: "UNSUPPORTED", message: "No app" };
    await state().activate(makeEntry(0));
    expect(state().notice).toMatchObject({ message: "No app" });
  });
});

describe("filter", () => {
  it("narrows the current folder without reading it again", async () => {
    api.folders.set("C:\\F", [makeEntry(0, { name: "Report.pdf" }), makeEntry(1)]);
    await state().navigate("C:\\F");
    await state().setFilter("report");
    expect(state().folder).toMatchObject({ status: "ready", total: 1 });
    expect(api.listRequests).toHaveLength(1);
  });

  it("survives a refresh but not a visit to another folder", async () => {
    await state().navigate("C:\\A");
    await state().setFilter("b");
    await state().refresh();
    expect(state().view.filter).toBe("b");
    await state().navigate("C:\\A\\B");
    expect(state().view.filter).toBe("");
  });
});

describe("selection", () => {
  const selected = () => [...state().selection];

  beforeEach(async () => {
    api.folders.set(
      "C:\\S",
      Array.from({ length: 1000 }, (_, i) => makeEntry(i)),
    );
    await state().navigate("C:\\S");
  });

  it("selects ranges in either direction, including rows that are not loaded", async () => {
    await state().selectRange(5, 3);
    expect(selected()).toEqual([3, 4, 5]);
    await state().selectRange(0, 999);
    expect(selected()).toHaveLength(1000);
    expect(state().folder).toMatchObject({ pages: { size: 1 } });
  });

  it("adds and removes single items, and keeps them when sorting", async () => {
    state().select([1]);
    state().toggle(2);
    state().toggle(1);
    await state().selectRange(7, 8, true);
    await state().sortBy("size");
    expect(selected()).toEqual([2, 7, 8]);
  });

  it("ignores a range that arrives after a newer selection", async () => {
    const all = state().selectRange(0, 999);
    state().select([4]);
    await all;
    expect(selected()).toEqual([4]);
  });
});

describe("reload", () => {
  it("shows the folder until the new one is ready, keeping place and selection", async () => {
    api.folders.set(
      "C:\\S",
      Array.from({ length: 1000 }, (_, i) => makeEntry(i)),
    );
    await state().navigate("C:\\S");
    await state().ensureRange(600, 620);
    state().select([605]);
    Object.assign(state().viewport, { firstRow: 600, active: 605 });
    api.folders.set(
      "C:\\S",
      Array.from({ length: 999 }, (_, i) => makeEntry(i, { name: `file-${i + 1}.txt` })),
    );
    const seen: (string | undefined)[] = [];
    const stop = store.subscribe((s) => seen.push(s.folder?.status));
    await state().reload();
    stop();
    expect(seen).not.toContain("loading");
    const folder = state().folder;
    if (folder?.status !== "ready") throw new Error("not ready");
    expect(entryAt(folder, 604)?.name).toBe("file-605.txt");
    expect([...state().selection]).toEqual([604]);
  });

  it("selects and reveals new items, ready for renaming", async () => {
    await state().navigate("C:\\A");
    api.folders.set("C:\\A", [makeEntry(0), makeEntry(1, { name: "New folder" })]);
    await state().reload(["New folder"], true);
    expect([...state().selection]).toEqual([1]);
    expect(state()).toMatchObject({ renamingId: 1, viewport: { active: 1, reveal: true } });
  });

  it("explains when the folder is gone", async () => {
    await state().navigate("C:\\A");
    api.folders.delete("C:\\A");
    await state().reload();
    expect(state().folder).toMatchObject({ status: "error", error: { code: "NOT_FOUND" } });
  });
});
