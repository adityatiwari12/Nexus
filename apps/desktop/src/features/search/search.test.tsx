import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import { App } from "../../App";
import type { Chip } from "../../ipc/types";
import { usePreferences } from "../../state/preferences";
import { FakeApi, makeEntry } from "../../test/fakeApi";

const downloads = "C:\\Users\\t\\Downloads";
const host = {
  minimize: () => Promise.resolve(),
  toggleMaximize: () => Promise.resolve(),
  close: () => Promise.resolve(),
  isMaximized: () => Promise.resolve(false),
  watchMinimized: () => Promise.resolve(),
  showMenu: () => Promise.resolve(),
};
const typeChip: Chip = {
  kind: "type",
  label: "PDF",
  start: 7,
  end: 10,
  note: null,
  choices: [{ label: "Names containing “pdf”", text: '"pdf"' }],
};

let api: FakeApi;

beforeEach(() => {
  usePreferences.setState({ searches: [] });
  api = new FakeApi();
  api.folders.set(downloads, [
    makeEntry(1, { name: "other.txt" }),
    makeEntry(2, { name: "Report.pdf" }),
  ]);
  api.found = {
    entries: [
      makeEntry(0, { name: "Report.pdf", folder: downloads }),
      makeEntry(1, { name: "my report.pdf", folder: "D:\\Work" }),
    ],
    chips: [typeChip],
    terms: ["report"],
  };
});

async function openSearch(text = "") {
  const user = userEvent.setup();
  render(<App api={api} host={host} />);
  await user.keyboard("{Control>}k{/Control}");
  const input = await screen.findByRole("searchbox", { name: "Search" });
  await waitFor(() => {
    expect(document.activeElement).toBe(input);
  });
  if (text) {
    await user.type(input, text);
    await screen.findByRole("grid", { name: "Search results" });
  }
  return { user, input };
}

const lastSearch = () => api.searches.at(-1);

describe("search", () => {
  it("shows results from many folders while typing, best match first", async () => {
    const { user } = await openSearch("report pdf");
    expect(lastSearch()).toMatchObject({
      text: "report pdf",
      scope: null,
      view: { sort: "relevance" },
    });
    const rows = screen.getAllByRole("row").slice(1);
    expect(rows.map((row) => row.textContent)).toEqual([
      expect.stringContaining("Report.pdf"),
      expect.stringContaining("my report.pdf"),
    ]);
    expect(within(rows[1] as HTMLElement).getByTitle("D:\\Work")).toBeTruthy();
    expect(within(rows[1] as HTMLElement).getByText("report").tagName).toBe("MARK");
    expect(screen.getByText("2 matches")).toBeTruthy();
    // The keyboard goes on to the results and opens one.
    await user.keyboard("{ArrowDown}{ArrowDown}{Enter}");
    await waitFor(() => {
      expect(api.opened).toEqual([{ entryId: 0, allowHydration: false }]);
    });
  });

  it("is a single step in the history however much was typed", async () => {
    const { user } = await openSearch("report");
    await user.keyboard("{Alt>}{ArrowLeft}{/Alt}");
    expect(screen.getByRole("heading", { name: "Home" })).toBeTruthy();
  });

  it("ignores answers to older text", async () => {
    let release: () => void = () => undefined;
    api.searchGate = new Promise((resolve) => {
      release = resolve;
    });
    const user = userEvent.setup();
    render(<App api={api} host={host} />);
    await user.keyboard("{Control>}k{/Control}");
    const input = await screen.findByRole("searchbox", { name: "Search" });
    await user.type(input, "a");
    api.searchGate = null;
    api.found = {
      entries: [makeEntry(0, { name: "newest.txt", folder: "D:\\" })],
    };
    await user.type(input, "b");
    expect(await screen.findByText("newest.txt")).toBeTruthy();
    expect(api.cancelled).toContain(api.searches[0]?.requestId);
    await act(async () => {
      release();
      await Promise.resolve();
    });
    expect(screen.queryByText("Report.pdf")).toBeNull();
  });

  it("removes the words of a chip", async () => {
    const { user, input } = await openSearch("report pdf");
    await user.click(screen.getByRole("button", { name: "Remove PDF" }));
    expect(input).toHaveProperty("value", "report");
    expect(lastSearch()?.text).toBe("report");
  });

  it("changes the words of a chip", async () => {
    const { user, input } = await openSearch("report pdf");
    await user.click(screen.getByRole("button", { name: "PDF" }));
    await user.click(await screen.findByRole("menuitem", { name: "Names containing “pdf”" }));
    expect(input).toHaveProperty("value", 'report "pdf"');
  });

  it("says how many tool files are hidden and shows them", async () => {
    api.found.toolFiles = 1200;
    const { user, input } = await openSearch("last 7 days");
    expect(screen.getByText("1,200 tool files hidden")).toBeTruthy();
    // The count changes without disturbing the list.
    api.found.toolFiles = 1;
    act(() => {
      api.emitIndex({ ...api.indexStatus, generation: 2 });
    });
    expect(await screen.findByText("1 tool file hidden", undefined, { timeout: 3000 })).toBeTruthy();
    api.found.toolFiles = 0;
    await user.click(screen.getByRole("button", { name: "Show" }));
    expect(input).toHaveProperty("value", "last 7 days including tool files");
    expect(lastSearch()?.text).toBe("last 7 days including tool files");
    await waitFor(() => {
      expect(screen.queryByText(/hidden/)).toBeNull();
    });
  });

  it("offers tool files when nothing else matches", async () => {
    api.found = { entries: [], toolFiles: 3 };
    const { user, input } = await openSearch();
    await user.type(input, "today");
    expect(await screen.findByRole("heading", { name: "Nothing found" })).toBeTruthy();
    expect(screen.getByText("3 tool files hidden")).toBeTruthy();
  });

  it("asks what to search before anything is searchable", async () => {
    api.indexStatus = { ...api.indexStatus, roots: [] };
    const { user } = await openSearch();
    expect(screen.getByRole("heading", { name: "Choose what to search" })).toBeTruthy();
    expect(screen.getByRole("checkbox", { name: "Downloads" })).toHaveProperty("checked", true);
    expect(screen.getByRole("checkbox", { name: "System (C:)" })).toHaveProperty("checked", false);
    expect(api.changes).toEqual([]);
    await user.click(screen.getByRole("button", { name: "Make searchable" }));
    expect(api.changes).toEqual([
      {
        index: { kind: "include", location: { kind: "path", path: downloads } },
      },
    ]);
  });

  it("explains empty results and misspellings", async () => {
    api.found = { entries: [] };
    const { user, input } = await openSearch();
    await user.type(input, "zzz");
    expect(await screen.findByRole("heading", { name: "Nothing found" })).toBeTruthy();
    act(() => {
      api.emitIndex({
        ...api.indexStatus,
        roots: api.indexStatus.roots.map((root) => ({
          ...root,
          state: "scanning",
        })),
      });
    });
    expect(screen.getAllByText("Still reading Downloads…")).toHaveLength(2);
    api.found = { entries: [makeEntry(0, { folder: "D:\\" })], similar: true };
    await user.type(input, "z");
    expect(await screen.findByText(/spelled similarly/)).toBeTruthy();
  });

  it("offers to include a folder that is not searchable", async () => {
    api.found = { entries: [], scopeCovered: false };
    const user = userEvent.setup();
    render(<App api={api} host={host} />);
    await user.click((await screen.findAllByRole("button", { name: /System/ }))[0] as HTMLElement);
    api.folders.set("D:\\Old", [makeEntry(1)]);
    await user.keyboard("{Control>}l{/Control}");
    const address = screen.getByRole("textbox", { name: "Folder path" });
    await user.clear(address);
    await user.type(address, "D:\\Old{Enter}");
    await user.type(await screen.findByRole("searchbox", { name: "Filter this folder" }), "none");
    await user.click(await screen.findByRole("button", { name: "Search subfolders" }));
    expect(lastSearch()).toMatchObject({ text: "none", scope: "D:\\Old" });
    await user.click(await screen.findByRole("button", { name: "Make it searchable" }));
    expect(api.changes).toContainEqual({
      index: { kind: "include", location: { kind: "path", path: "D:\\Old" } },
    });
  });

  it("shows a result in its folder", async () => {
    const { user } = await openSearch("report");
    const row = screen.getAllByRole("row")[1] as HTMLElement;
    await user.pointer({
      keys: "[MouseRight]",
      target: within(row).getAllByRole("gridcell")[0] as HTMLElement,
    });
    await user.click(await screen.findByRole("menuitem", { name: "Show in folder" }));
    await screen.findByRole("grid", { name: "Files in Downloads" });
    await waitFor(() => {
      expect(screen.getByRole("row", { selected: true }).textContent).toContain("Report.pdf");
    });
    // The folder keeps its own order.
    expect(api.listRequests.at(-1)?.view.sort).toBe("name");
  });

  it("updates results and keeps the selection when files change", async () => {
    const { user } = await openSearch("report");
    await user.click(screen.getByText("my", { exact: false, selector: "span span, span" }));
    const [first, second] = api.found.entries;
    if (!first || !second) throw new Error("missing entries");
    api.found = {
      entries: [makeEntry(0, { name: "new report.pdf", folder: "D:\\" }), { ...second, id: 1 }],
    };
    act(() => {
      api.emitIndex({ ...api.indexStatus, generation: 2 });
    });
    expect(await screen.findByText("new report.pdf", undefined, { timeout: 3000 })).toBeTruthy();
    expect(screen.getByRole("row", { selected: true }).textContent).toContain("my report.pdf");
  });

  it("picks up a change that arrives while a search is running", async () => {
    const { user, input } = await openSearch("report");
    let release: () => void = () => undefined;
    api.searchGate = new Promise((resolve) => {
      release = resolve;
    });
    await user.type(input, "s");
    api.searchGate = null;
    api.found = { entries: [makeEntry(0, { name: "late reports.pdf", folder: "D:\\" })] };
    act(() => {
      api.emitIndex({ ...api.indexStatus, generation: 2 });
    });
    await act(async () => {
      release();
      await Promise.resolve();
    });
    expect(await screen.findByText("late reports.pdf", undefined, { timeout: 3000 })).toBeTruthy();
  });

  it("keeps a search in the sidebar until it is removed", async () => {
    const { user } = await openSearch("report");
    await user.click(screen.getByRole("button", { name: "Save search" }));
    await user.keyboard("{Alt>}{ArrowLeft}{/Alt}");
    const places = screen.getByRole("navigation", { name: "Places" });
    await user.click(within(places).getByRole("button", { name: "report" }));
    await screen.findByRole("grid", { name: "Search results" });
    await user.click(screen.getByRole("button", { name: "Saved" }));
    expect(within(places).queryByRole("button", { name: "report" })).toBeNull();
  });

  it("lets the user name, change, order and remove collections", async () => {
    usePreferences.setState({
      searches: [
        { name: "Papers", text: "pdf", scope: null },
        { name: "", text: "budget", scope: downloads },
      ],
    });
    const { user } = await openSearch();
    const group = screen.getByRole("group", { name: "Collections" });
    const names = () => within(group).getAllByRole("button").map((item) => item.textContent);
    const choose = async (item: string, command: string) => {
      const target = within(group).getByRole("button", { name: item });
      await user.pointer({ target, keys: "[MouseRight]" });
      await user.click(await screen.findByRole("menuitem", { name: command }));
    };
    expect(names()).toEqual(["Papers", "budget in Downloads"]);
    await choose("Papers", "Move down");
    expect(names()).toEqual(["budget in Downloads", "Papers"]);

    await choose("budget in Downloads", "Edit…");
    const dialog = await screen.findByRole("dialog", { name: "Edit collection" });
    await user.type(within(dialog).getByRole("textbox", { name: "Name" }), "Money");
    const text = within(dialog).getByRole("textbox", { name: /what this search finds/ });
    await user.type(text, " 2026");
    await user.click(within(dialog).getByRole("button", { name: "Save" }));
    expect(names()).toEqual(["Money", "Papers"]);
    expect(lastSearch()).toMatchObject({ text: "budget 2026", scope: downloads });

    await choose("Money", "Remove from sidebar");
    expect(names()).toEqual(["Papers"]);
  });

  it("never pastes into results", async () => {
    api.clipboard = { count: 1, cut: false, sequence: 1 };
    const { user } = await openSearch("report");
    screen.getByRole("grid").focus();
    await user.keyboard("{Control>}v{/Control}{Control>}{Shift>}n{/Shift}{/Control}");
    expect(api.changes).toEqual([]);
  });

  it("lists searchable places and their state", async () => {
    const { user } = await openSearch("report");
    await user.click(screen.getByRole("button", { name: "Searchable places" }));
    const dialog = screen.getByRole("dialog", { name: "Searchable places" });
    expect(within(dialog).getByText("1,000 items. Up to date")).toBeTruthy();
    await user.click(within(dialog).getByRole("button", { name: `Remove ${downloads}` }));
    expect(api.changes).toEqual([{ index: { kind: "remove", path: downloads } }]);
  });

  it("shows the passage of results that were found by their text", async () => {
    api.found.entries.push(makeEntry(2, { name: "notes.docx", folder: "D:\\", inText: true }));
    api.passages.set(2, "the yearly report is due");
    await openSearch("report");
    const passage = await screen.findByTitle("the yearly report is due");
    expect(within(passage).getByText("report").tagName).toBe("MARK");
    for (const request of api.excerptRequests) expect(request.entryIds).toEqual([2]);
  });

  it("searches again when more documents were read", async () => {
    await openSearch("report");
    const before = api.searches.length;
    act(() => {
      api.emitContent({ ...api.contentStatus, enabled: true, generation: 2 });
    });
    await waitFor(() => {
      expect(api.searches.length).toBeGreaterThan(before);
    });
  });

  it("reads documents only after the user turned that on", async () => {
    api.found = { entries: [] };
    const { user, input } = await openSearch();
    await user.type(input, "zzz");
    await user.click(await screen.findByRole("button", { name: "Search text in documents" }));
    const dialog = screen.getByRole("dialog", { name: "Searchable places" });
    const option = within(dialog).getByRole("checkbox", { name: /text of documents/ });
    expect(option).toHaveProperty("checked", false);
    await user.click(option);
    expect(api.changes).toEqual([{ content: "enable" }]);
    act(() => {
      api.emitContent({
        ...api.contentStatus,
        enabled: true,
        documents: 12,
        unread: { encrypted: 1, damaged: 0, tooLarge: 0, noText: 3 },
      });
    });
    expect(within(dialog).getByText("12 documents read")).toBeTruthy();
    expect(
      within(dialog).getByText(
        "Found by name only: 3 without text, such as scans, 1 with a password",
      ),
    ).toBeTruthy();
    await user.click(option);
    expect(api.changes.at(-1)).toEqual({ content: "disable" });
  });
});
