import { beforeEach, describe, expect, it } from "vitest";
import { FakeApi, makeEntry } from "../test/fakeApi";
import { createTabsStore, type TabsStore } from "./tabs";

let api: FakeApi;
let tabs: TabsStore;
const ids = () => tabs.getState().tabs.map((tab) => tab.id);
const active = () => {
  const { tabs: all, activeId } = tabs.getState();
  const tab = all.find((candidate) => candidate.id === activeId);
  if (!tab) throw new Error("no active tab");
  return tab;
};

beforeEach(() => {
  api = new FakeApi();
  api.folders.set("C:\\A", [makeEntry(0, { name: "B", kind: "directory" })]);
  api.folders.set("C:\\A\\B", []);
  tabs = createTabsStore(api);
});

describe("tabs", () => {
  it("starts with one Home tab and opens new ones next to the active tab", () => {
    const [home] = ids();
    tabs.getState().open();
    const second = active().id;
    tabs.getState().activate(home ?? -1);
    tabs.getState().open();
    expect(ids()).toEqual([home, active().id, second]);
  });

  it("keeps a separate history per tab", async () => {
    await active().explorer.getState().navigate("C:\\A");
    const first = active();
    tabs.getState().open();
    expect(active().explorer.getState().folder).toBeNull();
    expect(first.explorer.getState().folder).toMatchObject({ status: "ready" });
  });

  it("opens a listed folder in a background tab by its identity", async () => {
    await active().explorer.getState().navigate("C:\\A");
    const before = tabs.getState().activeId;
    tabs.getState().openInBackground({
      kind: "folder",
      path: "C:\\A\\B",
      entry: { listingId: 1, entryId: 0 },
    });
    expect(tabs.getState().activeId).toBe(before);
    expect(ids()).toHaveLength(2);
    expect(api.listRequests.at(-1)?.location.kind).toBe("entry");
  });

  it("activates the neighbour when the active tab closes", () => {
    tabs.getState().open();
    tabs.getState().open();
    const [first, second, third] = ids();
    expect(tabs.getState().close(third ?? -1)).toBe(true);
    expect(tabs.getState().activeId).toBe(second);
    tabs.getState().activate(first ?? -1);
    tabs.getState().close(second ?? -1);
    expect(tabs.getState().activeId).toBe(first);
  });

  it("refuses to close the last tab so the window can decide", () => {
    expect(tabs.getState().close(tabs.getState().activeId)).toBe(false);
    expect(ids()).toHaveLength(1);
  });

  it("cancels the running request of a closed tab", () => {
    tabs.getState().open();
    api.gate = new Promise(() => undefined);
    void active().explorer.getState().navigate("C:\\A");
    tabs.getState().close(tabs.getState().activeId);
    expect(api.cancelled).toHaveLength(1);
  });

  it("cycles through tabs in both directions", () => {
    tabs.getState().open();
    const [first, second] = ids();
    tabs.getState().cycle(1);
    expect(tabs.getState().activeId).toBe(first);
    tabs.getState().cycle(-1);
    expect(tabs.getState().activeId).toBe(second);
  });
});
