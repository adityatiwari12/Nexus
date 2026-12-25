import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Operation } from "../ipc/types";
import { FakeApi, makeEntry, makeOperation } from "../test/fakeApi";
import { createOperationsStore, type OperationsStore } from "./operations";
import { createTabsStore, type TabsStore } from "./tabs";

let api: FakeApi;
let tabs: TabsStore;
let store: OperationsStore;
const state = () => store.getState();
const explorer = () => {
  const { tabs: all, activeId } = tabs.getState();
  const tab = all.find(({ id }) => id === activeId);
  if (!tab) throw new Error("no tab");
  return tab.explorer.getState();
};
const finish = (operation: Partial<Operation>, folders: string[] = [], created: string[] = []) => {
  api.emit({ type: "changed", operation: makeOperation(operation), folders, created });
};

beforeEach(async () => {
  api = new FakeApi();
  api.folders.set("C:\\A", [makeEntry(0), makeEntry(1)]);
  tabs = createTabsStore(api);
  store = createOperationsStore(api, tabs);
  await state().watch();
  await explorer().navigate("C:\\A");
});

describe("requests", () => {
  it("does nothing without a selection", async () => {
    await state().copy(false);
    await state().remove(false);
    await state().remove(true);
    expect(api.changes).toEqual([]);
    expect(api.clipboard).toBeNull();
    expect(state().deletion).toBeNull();
  });

  it("asks before deleting permanently, and only then deletes", async () => {
    explorer().select([1]);
    await state().remove(true);
    expect(state().deletion).toMatchObject({ ids: [1], name: "file-1.txt" });
    expect(api.changes).toEqual([]);
    await state().answerDeletion(false);
    expect(api.changes).toEqual([]);
    await state().remove(true);
    await state().answerDeletion(true);
    expect(api.changes).toEqual([
      { delete: { selection: { listingId: 1, entryIds: [1] }, permanent: true } },
    ]);
  });

  it("shows why a change was refused", async () => {
    explorer().select([0]);
    api.changeError = { code: "IO_ERROR", message: "No history" };
    await state().remove(false);
    expect(explorer().notice?.message).toBe("No history");
  });
});

describe("pasting", () => {
  it("forgets cut files only after they were moved", async () => {
    explorer().select([0]);
    await state().copy(true);
    expect(state().cut?.ids.has(0)).toBe(true);
    await state().paste();
    finish({ id: 1, kind: "move", state: "partial", failed: 1 });
    await Promise.resolve();
    expect(api.clipboard).not.toBeNull();
    await state().paste();
    finish({ id: 2, kind: "move" });
    await vi.waitFor(() => {
      expect(state().clipboard).toBeNull();
    });
    expect(state().cut).toBeNull();
  });

  it("downloads online files only after the user agrees", async () => {
    api.clipboard = { count: 1, cut: false, sequence: 7 };
    await state().paste();
    finish({
      id: 1,
      state: "failed",
      doneItems: 0,
      failed: 1,
      failures: [{ name: "x", error: { code: "HYDRATION_REQUIRED", message: "" } }],
    });
    await vi.waitFor(() => {
      expect(explorer().notice?.confirm).toBeDefined();
    });
    explorer().notice?.confirm?.run();
    expect(api.changes.at(-1)).toEqual({
      paste: { listingId: 1, allowHydration: true, sequence: 7 },
    });
  });
});

describe("results", () => {
  it("reloads every tab that shows a changed folder", async () => {
    tabs.getState().open();
    await explorer().navigate("C:\\A");
    const before = api.listRequests.length;
    finish({}, ["c:\\a"], ["file-1.txt"]);
    await vi.waitFor(() => {
      expect(api.listRequests).toHaveLength(before + 2);
      expect([...explorer().selection]).toEqual([1]);
    });
  });

  it("starts naming a new folder", async () => {
    api.folders.set("C:\\A", [makeEntry(5, { name: "New folder", kind: "directory" })]);
    finish({ kind: "createFolder" }, ["C:\\A"], ["New folder"]);
    await vi.waitFor(() => {
      expect(explorer().renamingId).toBe(5);
    });
    expect(state().outcome).toBeNull();
  });

  it("undoes the latest change first, and offers it again if that failed", async () => {
    finish({ id: 10 });
    finish({ id: 11, kind: "rename" });
    finish({ id: 12, kind: "delete", canUndo: false });
    await state().undo();
    expect(api.changes.at(-1)).toEqual({ undo: 11 });
    finish({ id: 1, kind: "undo", canUndo: false, state: "failed", failed: 1 });
    await state().undo();
    expect(api.changes.at(-1)).toEqual({ undo: 11 });
    await state().undo();
    expect(api.changes.at(-1)).toEqual({ undo: 10 });
    await state().undo();
    expect(api.changes).toHaveLength(3);
  });

  it("tracks what is running until it finishes", () => {
    finish({ id: 3, state: "running", finishedMs: null });
    finish({ id: 2, state: "queued", finishedMs: null });
    expect(state().running.map(({ id }) => id)).toEqual([2, 3]);
    finish({ id: 3 });
    expect(state().running.map(({ id }) => id)).toEqual([2]);
    expect(state().outcome?.id).toBe(3);
  });
});
