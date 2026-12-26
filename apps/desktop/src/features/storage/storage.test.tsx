import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import { App } from "../../App";
import { FakeApi, makeEntry } from "../../test/fakeApi";

let api: FakeApi;
const host = {
  minimize: () => Promise.resolve(),
  toggleMaximize: () => Promise.resolve(),
  close: () => Promise.resolve(),
  isMaximized: () => Promise.resolve(false),
  watchMinimized: () => Promise.resolve(),
  showMenu: () => Promise.resolve(),
};

const item = (name: string, bytes: number, directory = true) => ({
  name,
  path: `D:\\Work\\${name}`,
  directory,
  bytes,
  files: 3,
});

beforeEach(() => {
  api = new FakeApi();
  api.storageReports.set(null, {
    path: null,
    parent: null,
    bytes: 4096,
    files: 9,
    items: [{ ...item("Work", 4096), path: "D:\\Work" }],
    leftOut: 0,
  });
  api.storageReports.set("D:\\Work", {
    path: "D:\\Work",
    parent: null,
    bytes: 4096,
    files: 9,
    items: [item("Films", 3072), item("notes.txt", 1024, false)],
    leftOut: 2,
  });
  api.folders.set("D:\\Work", [makeEntry(0, { name: "a.txt" }), makeEntry(1, { name: "notes.txt" })]);
});

async function openStorage() {
  const user = userEvent.setup();
  render(<App api={api} host={host} />);
  await user.click(await screen.findByRole("button", { name: "Storage" }));
  return user;
}

describe("storage", () => {
  it("goes from the places to the file that takes up space", async () => {
    const user = await openStorage();
    await user.click(await screen.findByRole("button", { name: /Work/ }));
    const list = await screen.findByRole("list", { name: "What takes up space" });
    const rows = within(list).getAllByRole("button").map((row) => row.textContent);
    expect(rows).toEqual(["Films3 KB3 files", "notes.txt1 KB"]);
    expect(screen.getByText(/2 smaller items are not shown/)).toBeTruthy();
    await user.click(within(list).getByRole("button", { name: /notes/ }));
    const row = await screen.findByRole("row", { selected: true });
    expect(row.textContent).toContain("notes.txt");
    await user.keyboard("{Alt>}{ArrowLeft}{/Alt}");
    await user.click(await screen.findByRole("button", { name: "Sizes one level up" }));
    expect(await screen.findByText("All searchable places")).toBeTruthy();
  });

  it("explains a folder without sizes", async () => {
    api.indexStatus = { ...api.indexStatus, roots: [] };
    await openStorage();
    expect(await screen.findByText("Choose what to look at")).toBeTruthy();
  });
});

describe("duplicates", () => {
  const copy = (id: number, name: string, group: number) =>
    makeEntry(id, { name, group, folder: "D:\\Work" });
  const done = () => ({
    ...api.duplicatesStatus,
    finishedMs: 5,
    groups: 2,
    extraBytes: 2048,
    generation: 9,
  });

  it("compares only when asked, and never picks every copy", async () => {
    const user = await openStorage();
    await user.click(await screen.findByRole("button", { name: "Find duplicates" }));
    expect(api.changes).toEqual([]);
    await user.click(await screen.findByRole("button", { name: "Compare files" }));
    expect(api.changes).toEqual([{ duplicates: { kind: "start", folder: null } }]);
    act(() => {
      api.emitDuplicates({ ...api.duplicatesStatus, running: true, totalBytes: 100 });
    });
    await user.click(await screen.findByRole("button", { name: "Stop" }));

    api.duplicates = [copy(0, "a", 0), copy(1, "a2", 0), copy(2, "b", 1), copy(3, "b2", 1)];
    act(() => {
      api.emitDuplicates(done());
    });
    await screen.findByText("2 files have copies, which take up 2 KB");
    const list = await screen.findByRole("grid", { name: "Files with copies" });
    await user.click(screen.getByRole("button", { name: "Select extra copies" }));
    const chosen = () =>
      screen.queryAllByRole("row", { selected: true }).map((row) => row.children[0]?.textContent);
    await waitFor(() => {
      expect(chosen()).toEqual(["a2", "b2"]);
    });

    api.changes = [];
    await user.click(screen.getByRole("button", { name: "Move to Recycle Bin" }));
    expect(api.changes).toHaveLength(1);
    api.changes = [];
    list.focus();
    await user.keyboard("{Control>}a{/Control}{Delete}");
    expect(await screen.findByText(/every copy of 2 files/)).toBeTruthy();
    expect(api.changes).toEqual([]);
    await user.click(screen.getByRole("button", { name: "Remove all copies" }));
    expect(api.changes).toMatchObject([{ delete: { permanent: false } }]);
  });
});
