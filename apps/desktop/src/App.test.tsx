import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { App } from "./App";
import { usePreferences } from "./state/preferences";
import { FakeApi, makeEntry, makeOperation } from "./test/fakeApi";

let api: FakeApi;
const host = {
  minimize: () => Promise.resolve(),
  toggleMaximize: () => Promise.resolve(),
  close: vi.fn(() => Promise.resolve()),
  isMaximized: () => Promise.resolve(false),
  watchMinimized: () => Promise.resolve(),
  showMenu: () => Promise.resolve(),
};
const downloads = "C:\\Users\\t\\Downloads";

beforeEach(() => {
  usePreferences.setState({ viewModes: [], pins: [] });
  api = new FakeApi();
  api.folders.set(downloads, [
    makeEntry(0, { name: "Work", kind: "directory", extension: "", size: null }),
    makeEntry(1, { name: "<img src=x onerror=alert(1)>.txt" }),
    ...Array.from({ length: 998 }, (_, i) => makeEntry(i + 2)),
  ]);
  api.folders.set(`${downloads}\\Work`, []);
});

async function openDownloads() {
  const user = userEvent.setup();
  render(<App api={api} host={host} />);
  const nav = screen.getByRole("navigation", { name: "Places" });
  await user.click(await within(nav).findByRole("button", { name: "Downloads" }));
  await screen.findByRole("grid");
  return user;
}

describe("App", () => {
  it("shows two folders side by side and sends files across", async () => {
    const user = await openDownloads();
    await user.keyboard("{Control>}\\{/Control}");
    const right = await screen.findByRole("region", { name: "Right side" });
    await user.dblClick(await within(right).findByText("Work"));
    expect(await within(right).findByText("This folder is empty")).toBeTruthy();
    const left = screen.getByRole("region", { name: "Left side" });
    await waitFor(() => {
      expect(api.watched.get(1)?.listingId).toBe(3);
    });

    await user.pointer({
      target: await within(left).findByText("file-4.txt"),
      keys: "[MouseRight]",
    });
    await user.click(await screen.findByRole("menuitem", { name: "Move to the other side" }));
    const { listingId } = api.watched.get(0) ?? {};
    expect(api.changes).toEqual([
      {
        transfer: {
          selection: { listingId, entryIds: [4] },
          listingId: 3,
          move: true,
          allowHydration: false,
        },
      },
    ]);

    // Shortcuts act on the side that has the focus, and F6 changes it.
    expect(left.dataset.pane).toBe("active");
    await user.keyboard("{F6}");
    expect(right.dataset.pane).toBe("active");
    await user.keyboard("{Alt>}{ArrowLeft}{/Alt}");
    expect(await within(right).findByText("Work")).toBeTruthy();
    await user.click(within(left).getByRole("button", { name: "Close this side" }));
    expect(screen.queryByRole("region", { name: /side/ })).toBeNull();
    expect(screen.getByText("Work")).toBeTruthy();
  });

  it("drags the whole selection, and a plain click still selects one item", async () => {
    const user = await openDownloads();
    const four = await screen.findByText("file-4.txt");
    const five = screen.getByText("file-5.txt");
    await user.click(four);
    await user.keyboard("{Control>}");
    await user.click(five);
    await user.keyboard("{/Control}");
    const press = (x: number) => ({ clientX: x, clientY: 10, button: 0, buttons: 1 });
    fireEvent.mouseDown(four, press(10));
    fireEvent.mouseMove(four, press(12));
    expect(api.dragged).toEqual([]);
    fireEvent.mouseMove(four, press(20));
    fireEvent.mouseMove(four, press(30));
    const { listingId } = api.watched.get(0) ?? {};
    expect(api.dragged).toEqual([{ listingId, entryIds: [4, 5] }]);

    await user.click(four);
    expect(screen.getAllByRole("row", { selected: true })).toHaveLength(1);
  });

  it("puts dropped files into the folder under the pointer", async () => {
    await openDownloads();
    let under: Element = await screen.findByText("Work");
    document.elementFromPoint = () => under;
    api.emitDrag({ kind: "over", x: 5, y: 5, count: 1, effect: "none" });
    const row = under.closest("[role=row]");
    expect(row?.hasAttribute("data-dropping")).toBe(true);
    under = screen.getByText("file-4.txt");
    api.emitDrag({ kind: "over", x: 5, y: 50, count: 1, effect: "move" });
    expect(row?.hasAttribute("data-dropping")).toBe(false);
    expect(api.dragTargets).toEqual([`${downloads}\\Work`, downloads]);
    under = screen.getByText("Work");
    api.emitDrag({ kind: "dropped", x: 5, y: 5, drag: 7 });
    expect(document.querySelector("[data-dropping]")).toBeNull();
    await waitFor(() => {
      expect(api.changes).toEqual([
        { drop: { drag: 7, folder: `${downloads}\\Work`, allowHydration: false } },
      ]);
    });

    under = screen.getByRole("button", { name: "Home" });
    api.emitDrag({ kind: "dropped", x: 5, y: 5, drag: 8 });
    expect(api.changes).toHaveLength(1);
  });

  it("shows what is dragged and what a drop would do", async () => {
    const user = await openDownloads();
    let release: () => void = () => undefined;
    api.dragGate = new Promise((resolve) => {
      release = resolve;
    });
    const four = await screen.findByText("file-4.txt");
    await user.click(four);
    fireEvent.mouseDown(four, { clientX: 10, clientY: 10, button: 0, buttons: 1 });
    fireEvent.mouseMove(four, { clientX: 30, clientY: 10, buttons: 1 });
    let under: Element = screen.getByRole("button", { name: "Home" });
    document.elementFromPoint = () => under;
    const over = (count: number, effect: "none" | "copy" | "move") => {
      act(() => {
        api.emitDrag({ kind: "over", x: 5, y: 5, count, effect });
      });
    };
    over(1, "none");
    const card = () => document.querySelector("[data-spot=drag]");
    expect(card()?.textContent).toBe("file-4.txtDrop on a folder");
    under = screen.getByText("Work");
    over(1, "none");
    await waitFor(() => {
      expect(card()?.textContent).toBe("file-4.txtMove to WorkHold Ctrl to copy");
    });
    over(1, "copy");
    expect(card()?.textContent).toBe("file-4.txtCopy to Work");
    act(() => {
      api.emitDrag({ kind: "leave" });
    });
    expect(card()).toBeNull();
    await act(async () => {
      release();
      await api.dragGate;
    });
    // From another program, only the number is known.
    over(3, "none");
    expect(card()?.textContent).toMatch(/^33 items/);
  });

  it("opens a tab that files are held over", async () => {
    const user = await openDownloads();
    await user.keyboard("{Control>}t{/Control}");
    const [first, second] = screen.getAllByRole("tab");
    expect(second?.getAttribute("aria-selected")).toBe("true");
    document.elementFromPoint = () => first ?? null;
    act(() => {
      api.emitDrag({ kind: "over", x: 5, y: 5, count: 1, effect: "none" });
    });
    await waitFor(() => {
      expect(screen.getAllByRole("tab")[0]?.getAttribute("aria-selected")).toBe("true");
    });
  });

  it("shows on Home how busy the computer is, and Nexus in it", async () => {
    render(<App api={api} host={host} />);
    const system = await screen.findByRole("region", { name: "System" });
    const processor = within(system).getByRole("group", { name: "Processor" });
    await waitFor(() => {
      expect(processor.textContent).toBe("ProcessorNexus: 0.4%12%");
    });
    expect(within(system).getByRole("group", { name: "Memory" }).textContent).toBe(
      "MemoryNexus: 130 MB38%6 GB of 16 GB",
    );
  });

  it("does not let one folder fill the recent files", async () => {
    const burst = Array.from({ length: 20 }, (_, i) =>
      makeEntry(i, { name: `photo ${String(i)}.jpg`, folder: "D:\\Trip" }),
    );
    const others = ["plan.docx", "budget.xlsx"].map((name, i) =>
      makeEntry(50 + i, { name, folder: `D:\\Work ${String(i)}` }),
    );
    api.found = { entries: [...burst, ...others] };
    render(<App api={api} host={host} />);
    const recent = await screen.findByRole("region", { name: "Recently changed" });
    const names = within(recent).getAllByRole("listitem").map((item) => item.textContent);
    expect(names).toHaveLength(8);
    expect(names.slice(-2)).toEqual([
      expect.stringContaining("plan.docx"),
      expect.stringContaining("budget.xlsx"),
    ]);
    expect(api.searches[0]?.text).toBe("my files from last 30 days");
  });

  it("shows what changed last on Home, and opens it", async () => {
    api.found = { entries: [makeEntry(3, { name: "plan.docx", folder: "D:\\Work" })] };
    const user = userEvent.setup();
    render(<App api={api} host={host} />);
    const recent = await screen.findByRole("region", { name: "Recently changed" });
    // A screen reader tells regions apart by name, and finds only tabs in a list of tabs.
    const regions = screen.getAllByRole("region").map((region) => region.ariaLabel);
    expect(new Set(regions).size).toBe(regions.length);
    expect(within(screen.getByRole("tablist")).queryAllByRole("button")).toEqual([]);
    await user.click(within(recent).getByRole("button", { name: /plan\.docx/ }));
    expect(api.opened).toHaveLength(1);
    await user.click(within(recent).getByRole("button", { name: "Show all" }));
    expect(await screen.findByRole("grid", { name: "Search results" })).toBeTruthy();
  });

  it("shows shortcuts, and a report without names or paths", async () => {
    const user = await openDownloads();
    await user.keyboard("{F1}");
    const dialog = await screen.findByRole("dialog", { name: "Nexus 0.1.0" });
    expect(within(dialog).getByText(/takes up 3 KB/)).toBeTruthy();
    expect(within(dialog).getByText("Go to the other side")).toBeTruthy();
    await user.click(within(dialog).getByRole("button", { name: "Copy details for a report" }));
    await within(dialog).findByText(/Copied/);
    const report = await navigator.clipboard.readText();
    expect(report).toContain("Windows build 26300.1");
    expect(report).toContain("ready, 1000 items");
    expect(report).not.toMatch(/Users|Downloads|[A-Z]:\\/);
  });

  it("shows real places on Home", async () => {
    render(<App api={api} host={host} />);
    expect(screen.getByRole("heading", { name: "Home" })).toBeTruthy();
    expect(await screen.findByRole("meter", { name: /System/ })).toHaveProperty(
      "ariaValueNow",
      "75",
    );
  });

  it("renders only visible rows and shows names as text", async () => {
    await openDownloads();
    expect(screen.getByRole("grid").getAttribute("aria-rowcount")).toBe("1001");
    expect(await screen.findByText("<img src=x onerror=alert(1)>.txt")).toBeTruthy();
    expect(screen.getAllByRole("row").length).toBeLessThan(60);
    expect(document.querySelector("img")).toBeNull();
  });

  it("shows pictures in place of icons, for what is on the screen", async () => {
    let made = 0;
    URL.createObjectURL = () => `blob:${String(++made)}`;
    api.folders.set(downloads, [
      makeEntry(0, { name: "text.txt" }),
      makeEntry(1, { name: "a.jpg", extension: "jpg" }),
      makeEntry(2, { name: "b.jpg", extension: "jpg", cloudOnly: true }),
      makeEntry(3, { name: "c.mp4", extension: "mp4" }),
      ...Array.from({ length: 900 }, (_, i) =>
        makeEntry(i + 4, { name: `${String(i)}.png`, extension: "png" }),
      ),
    ]);
    const user = await openDownloads();
    await user.keyboard("{Control>}{Shift>}[Digit4]{/Shift}{/Control}");
    await waitFor(() => {
      expect(api.thumbnailRequests).toHaveLength(1);
    });
    const [request] = api.thumbnailRequests;
    expect(request?.entryIds.slice(0, 3)).toEqual([1, 3, 4]);
    expect(request?.entryIds.length).toBeLessThan(80);
    expect(request?.pixels).toBe(112);

    act(() => {
      api.answerThumbnail(1, { kind: "image", image: new Uint8Array(3) });
      api.answerThumbnail(3, { kind: "none" });
    });
    const picture = (name: string) =>
      screen.getByText(name).closest("[role=gridcell]")?.querySelector("img")?.getAttribute("src");
    expect(picture("a.jpg")).toBe("blob:1");
    expect(picture("c.mp4")).toBeUndefined();

    // A video tells its length once that is known.
    const cell = () => screen.getByText("c.mp4").closest("[role=gridcell]");
    act(() => {
      api.answerThumbnail(3, { kind: "image", image: new Uint8Array(3) });
    });
    expect(cell()?.textContent).toBe("c.mp4");
    act(() => {
      api.answerThumbnail(3, { kind: "duration", ms: 75_000 });
    });
    expect(cell()?.textContent).toBe("Length 1:15c.mp4");

    // Leaving the folder ends the work for it.
    await user.click(screen.getByRole("button", { name: "Home" }));
    await waitFor(() => {
      expect(api.thumbnailRequests.at(-1)?.entryIds).toEqual([]);
    });
    expect(api.thumbnailRequests.at(-1)?.sequence).toBeGreaterThan(request?.sequence ?? 0);
  });

  it("shows a folder as icons, and remembers it for that folder only", async () => {
    const user = await openDownloads();
    await user.click(screen.getByRole("button", { name: "Show as: Details" }));
    await user.click(await screen.findByRole("menuitemradio", { name: /^Large icons/ }));
    const grid = screen.getByRole("grid");
    // 900 pixels hold five tiles.
    expect(grid.getAttribute("aria-colcount")).toBe("5");
    expect(grid.getAttribute("aria-rowcount")).toBe("200");
    expect(screen.queryByRole("columnheader")).toBeNull();
    expect(screen.getAllByRole("gridcell").length).toBeLessThan(60);

    await user.click(await screen.findByText("file-3.txt"));
    await user.keyboard("{ArrowDown}{Shift>}{ArrowRight}{/Shift}");
    const selected = () =>
      screen.getAllByRole("gridcell", { selected: true }).map(({ title }) => title.split("\n")[0]);
    expect(selected()).toEqual(["file-8.txt", "file-9.txt"]);
    fireEvent.mouseDown(screen.getAllByRole("row")[0] ?? grid);
    expect(screen.queryAllByRole("gridcell", { selected: true })).toEqual([]);

    await user.click(screen.getByText("file-3.txt"));
    await user.keyboard("{F2}");
    expect(await screen.findByRole("textbox", { name: "New name for file-3.txt" })).toBeTruthy();
    await user.keyboard("{Escape}");

    await user.dblClick(screen.getByText("Work"));
    await screen.findByText("This folder is empty");
    await user.keyboard("{Alt>}{ArrowLeft}{/Alt}");
    expect((await screen.findByRole("grid")).getAttribute("aria-colcount")).toBe("5");
    await user.keyboard("{Control>}{Shift>}[Digit1]{/Shift}{/Control}");
    expect(await screen.findByRole("columnheader", { name: /Name/ })).toBeTruthy();
    expect(usePreferences.getState().viewModes).toEqual([]);
  });

  it("navigates with the keyboard", async () => {
    const user = await openDownloads();
    screen.getByRole("grid").focus();
    await user.keyboard("{ArrowDown}{Enter}");
    expect(await screen.findByText("This folder is empty")).toBeTruthy();
    await user.keyboard("{Alt>}{ArrowLeft}{/Alt}");
    expect(await screen.findByRole("grid")).toBeTruthy();
  });

  it("edits the address with Ctrl+L and explains a permission error", async () => {
    api.folders.set("C:\\Locked", { code: "ACCESS_DENIED", message: "You do not have permission." });
    const user = await openDownloads();
    await user.keyboard("{Control>}l{/Control}");
    const input = screen.getByRole("textbox", { name: "Folder path" });
    await waitFor(() => {
      expect(document.activeElement).toBe(input);
    });
    await user.clear(input);
    await user.type(input, "C:\\Locked{Enter}");
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("You do not have permission.");
    expect(within(alert).getByRole("button", { name: "Try again" })).toBeTruthy();
  });

  it("follows changes other programs make in the folder", async () => {
    const user = await openDownloads();
    await user.click(await screen.findByText("file-3.txt"));
    const before = api.watched.get(0);
    expect(before?.listingId).toBe(1);
    act(() => before?.notify());
    await waitFor(() => {
      expect(api.listRequests).toHaveLength(2);
    });
    // Nothing looks different, so the list stays as it is.
    expect(api.watched.get(0)).toBe(before);
    api.folders.set(downloads, [
      makeEntry(0, { name: "new.txt" }),
      makeEntry(1, { name: "file-3.txt" }),
    ]);
    act(() => before?.notify());
    expect(await screen.findByText("new.txt", {}, { timeout: 2000 })).toBeTruthy();
    const kept = screen.getByText("file-3.txt").closest("[role=row]");
    expect(kept?.getAttribute("aria-selected")).toBe("true");
  });

  it("opens windows of Windows about the selection", async () => {
    const user = await openDownloads();
    await user.click(await screen.findByText("file-3.txt"));
    await user.keyboard("{Alt>}{Enter}{/Alt}");
    await user.pointer({ target: screen.getByText("file-3.txt"), keys: "[MouseRight]" });
    await user.click(await screen.findByRole("menuitem", { name: "Open with…" }));
    const selection = { listingId: 1, entryIds: [3] };
    expect(api.shellRequests).toEqual([
      { selection, action: "properties" },
      { selection, action: "openWith" },
    ]);
  });

  it("switches and remembers the theme", async () => {
    const user = userEvent.setup();
    const first = render(<App api={api} host={host} />);
    await user.click(screen.getByRole("button", { name: "Settings" }));
    await user.click(await screen.findByRole("radio", { name: "Dark" }));
    expect(document.documentElement.dataset.theme).toBe("dark");
    first.unmount();
    document.documentElement.dataset.theme = "";
    render(<App api={api} host={host} />);
    expect(document.documentElement.dataset.theme).toBe("dark");
  });

  it("lets Windows open folders with Nexus, and says why it can't", async () => {
    const user = userEvent.setup();
    render(<App api={api} host={host} />);
    await user.keyboard("{Control>},{/Control}");
    const toggle = await screen.findByRole("switch", { name: "Use Nexus to open folders" });
    await waitFor(() => {
      expect(toggle.hasAttribute("disabled")).toBe(false);
    });
    expect(toggle.getAttribute("aria-checked")).toBe("false");
    await user.click(toggle);
    await waitFor(() => {
      expect(toggle.getAttribute("aria-checked")).toBe("true");
    });
    api.changeError = { code: "ACCESS_DENIED", message: "Windows said no." };
    await user.click(toggle);
    expect((await screen.findByRole("alert")).textContent).toBe("Windows said no.");
    expect(toggle.getAttribute("aria-checked")).toBe("true");
    expect(api.changes).toEqual([{ openFolders: true }, { openFolders: false }]);
  });

  it("shows folders from other programs, in a new tab unless none is in use", async () => {
    render(<App api={api} host={host} />);
    act(() => {
      api.emitOpening({ folder: null });
    });
    expect(screen.getAllByRole("tab")).toHaveLength(1);
    act(() => {
      api.emitOpening({ folder: downloads });
    });
    expect(await screen.findByText("file-4.txt")).toBeTruthy();
    expect(screen.getAllByRole("tab")).toHaveLength(1);
    act(() => {
      api.emitOpening({ folder: `${downloads}\\Work` });
    });
    expect(await screen.findByRole("tab", { name: "Work", selected: true })).toBeTruthy();
    act(() => {
      api.emitOpening({ folder: null });
    });
    expect(screen.getByRole("tab", { name: "Home", selected: true })).toBeTruthy();
    expect(screen.getAllByRole("tab")).toHaveLength(3);
  });

  it("filters with Ctrl+F and offers a way back when nothing matches", async () => {
    const user = await openDownloads();
    await user.keyboard("{Control>}f{/Control}");
    await user.keyboard("work");
    expect(await screen.findByText("1 match")).toBeTruthy();
    await user.keyboard("zzz");
    expect(await screen.findByText("No names match your filter")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Show all items" }));
    expect(await screen.findByText("1,000 items")).toBeTruthy();
  });

  it("keeps each tab's folder and closes the window with the last tab", async () => {
    const user = await openDownloads();
    await user.keyboard("{Control>}t{/Control}");
    expect(screen.getByRole("heading", { name: "Home" })).toBeTruthy();
    expect(screen.getAllByRole("tab")).toHaveLength(2);
    await user.keyboard("{Control>}w{/Control}");
    expect(await screen.findByRole("grid")).toBeTruthy();
    expect(host.close).not.toHaveBeenCalled();
    await user.keyboard("{Control>}w{/Control}");
    expect(host.close).toHaveBeenCalledOnce();
  });

  it("offers only actions that apply to the clicked item", async () => {
    const user = await openDownloads();
    await user.pointer({ keys: "[MouseRight]", target: await screen.findByText("Work") });
    await user.click(await screen.findByRole("menuitem", { name: /Open in new tab/ }));
    expect(await screen.findAllByRole("tab")).toHaveLength(2);
    await user.pointer({ keys: "[MouseRight]", target: screen.getByText("file-2.txt") });
    expect(await screen.findByRole("menuitem", { name: "Copy path" })).toBeTruthy();
    expect(screen.queryByRole("menuitem", { name: /Open in new tab/ })).toBeNull();
  });

  it("pins folders to the sidebar, opens, orders and unpins them", async () => {
    const user = await openDownloads();
    const nav = screen.getByRole("navigation", { name: "Places" });
    const choose = async (target: Element, command: string) => {
      await user.pointer({ target, keys: "[MouseRight]" });
      await user.click(await screen.findByRole("menuitem", { name: command }));
    };
    expect(within(nav).queryByRole("group", { name: "Pinned" })).toBeNull();
    await choose(await screen.findByText("Work"), "Pin to sidebar");
    const group = within(nav).getByRole("group", { name: "Pinned" });
    const pin = within(group).getByRole("button", { name: "Work" });
    expect(pin.title).toBe(`${downloads}\\Work`);
    expect(pin.dataset.drop).toBe(`${downloads}\\Work`);

    await user.click(pin);
    const empty = await screen.findByText("This folder is empty");
    expect(pin.getAttribute("aria-current")).toBe("page");
    await user.pointer({ target: empty, keys: "[MouseRight]" });
    expect(await screen.findByRole("menuitem", { name: "Unpin from sidebar" })).toBeTruthy();
    await user.keyboard("{Escape}");

    act(() => {
      usePreferences.getState().togglePin(downloads);
    });
    const names = () => within(group).getAllByRole("button").map((item) => item.textContent);
    expect(names()).toEqual(["Work", "Downloads"]);
    await choose(pin, "Move down");
    expect(names()).toEqual(["Downloads", "Work"]);
    await choose(pin, "Open in new tab");
    expect(screen.getAllByRole("tab")).toHaveLength(2);
    await choose(pin, "Unpin from sidebar");
    expect(names()).toEqual(["Downloads"]);
  });

  it("resizes a column from the keyboard within limits", async () => {
    const user = await openDownloads();
    const handle = screen.getByRole("separator", { name: "Size column width" });
    handle.focus();
    await user.keyboard("{ArrowRight}");
    expect(handle.getAttribute("aria-valuenow")).toBe("98");
    await user.keyboard("{ArrowLeft>5/}");
    expect(handle.getAttribute("aria-valuenow")).toBe("72");
  });

  it("selects several items with Ctrl, Shift and Ctrl+A", async () => {
    const user = await openDownloads();
    const rows = () => screen.getAllByRole("row", { selected: true }).length;
    await user.click(await screen.findByText("file-2.txt"));
    await user.keyboard("{Control>}");
    await user.click(screen.getByText("file-4.txt"));
    await user.keyboard("{/Control}");
    expect(rows()).toBe(2);
    expect(screen.getByText("2 selected (2 KB)")).toBeTruthy();
    await user.keyboard("{Shift>}");
    await user.click(screen.getByText("file-7.txt"));
    await user.keyboard("{/Shift}");
    expect(rows()).toBe(4);
    await user.keyboard("{Shift>}{ArrowUp}{/Shift}");
    expect(rows()).toBe(3);
    await user.keyboard("{Control>}a{/Control}");
    expect(await screen.findByText("1,000 selected")).toBeTruthy();
    await user.keyboard("{Escape}");
    expect(screen.queryByText(/selected/)).toBeNull();
  });

  it("renames in place and keeps the field open when the name is refused", async () => {
    const user = await openDownloads();
    await user.click(await screen.findByText("file-2.txt"));
    await user.keyboard("{F2}");
    const input = screen.getByRole<HTMLInputElement>("textbox", { name: "New name for file-2.txt" });
    expect(input.value.slice(0, input.selectionEnd ?? 0)).toBe("file-2");
    api.changeError = { code: "CONFLICT", message: "An item with this name already exists." };
    // Delete edits the text; it must not delete the file.
    await user.keyboard("{Delete}report{Enter}");
    expect((await screen.findByRole("alert")).textContent).toContain("already exists");
    expect(document.activeElement).toBe(input);
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("textbox", { name: /New name/ })).toBeNull();
    expect(api.changes).toEqual([
      { rename: { entry: { listingId: 1, entryId: 2 }, name: "report.txt" } },
    ]);
  });

  it("confirms a permanent deletion with the safe answer focused", async () => {
    const user = await openDownloads();
    await user.click(await screen.findByText("file-2.txt"));
    await user.keyboard("{Shift>}{Delete}{/Shift}");
    const dialog = await screen.findByRole("dialog", { name: /Permanently delete “file-2.txt”/ });
    expect(document.activeElement?.textContent).toBe("Keep");
    // Shortcuts behind the dialog are off.
    await user.keyboard("{Delete}{Enter}");
    expect(dialog.isConnected).toBe(false);
    expect(api.changes).toEqual([]);
  });

  it("asks about a conflict and passes the answer on", async () => {
    const user = await openDownloads();
    const details = { kind: "file" as const, size: 10, modifiedMs: 1_700_000_000_000 };
    act(() => {
      api.emit({
        type: "changed",
        operation: makeOperation({
          id: 9,
          state: "awaitingDecision",
          finishedMs: null,
          totalItems: 4,
          doneItems: 0,
          conflict: { id: 2, name: "a.pdf", incoming: details, existing: details },
        }),
        folders: [],
        created: [],
      });
    });
    await screen.findByRole("dialog", { name: "Work already has “a.pdf”" });
    await user.click(screen.getByRole("checkbox"));
    await user.click(screen.getByRole("button", { name: "Replace" }));
    expect(api.changes).toEqual([
      { resolve: { operationId: 9, conflictId: 2, action: "replace", applyToAll: true } },
    ]);
  });

  it("reports results with undo, and lists them in Activity", async () => {
    const user = await openDownloads();
    api.history = [
      makeOperation({ id: 5, kind: "recycle", totalItems: 3, doneItems: 3 }),
      makeOperation({ id: 4, state: "interrupted", canUndo: false }),
    ];
    act(() => {
      api.emit({ type: "changed", operation: makeOperation(), folders: [], created: [] });
    });
    const result = await screen.findByText("Copied “file-1.txt” to Work");
    expect(result).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Undo" }));
    expect(api.changes).toEqual([{ undo: 1 }]);
    await user.click(screen.getByRole("button", { name: "Activity" }));
    expect(await screen.findByText("Moved 3 items to the Recycle Bin")).toBeTruthy();
    expect(screen.getByText(/Nexus closed while copying/)).toBeTruthy();
    expect(screen.getAllByRole("button", { name: "Undo" })).toHaveLength(1);
  });

  it("offers folder commands in an empty folder", async () => {
    const user = await openDownloads();
    await user.dblClick(await screen.findByText("Work"));
    const message = await screen.findByText("This folder is empty");
    await user.pointer({ keys: "[MouseRight]", target: message });
    await user.click(await screen.findByRole("menuitem", { name: /New folder/ }));
    expect(api.changes).toEqual([{ createFolder: 2 }]);
    await user.pointer({ keys: "[MouseRight]", target: message });
    const paste = await screen.findByRole("menuitem", { name: /Paste/ });
    expect(paste.getAttribute("aria-disabled")).toBe("true");
  });

  it("shows files in Quick Look and follows the arrow keys", async () => {
    api.previews.set(1, { kind: "text", text: "<b>first</b>", truncated: false, plain: false });
    api.previews.set(2, { kind: "none", reason: "This file is empty." });
    const user = await openDownloads();
    await user.click(await screen.findByText("<img src=x onerror=alert(1)>.txt"));
    await user.keyboard(" ");
    const dialog = await screen.findByRole("dialog", { name: "<img src=x onerror=alert(1)>.txt" });
    expect(await within(dialog).findByText("<b>first</b>")).toBeTruthy();
    await user.keyboard("{ArrowDown}");
    expect(await screen.findByRole("dialog", { name: "file-2.txt" })).toBe(dialog);
    expect(await within(dialog).findByText("This file is empty.")).toBeTruthy();
    // A folder has nothing to read, and a refusal is explained.
    await user.keyboard("{ArrowUp}{ArrowUp}");
    expect(await within(dialog).findByText(/Open the folder/)).toBeTruthy();
    await user.keyboard("{ArrowDown}{ArrowDown}{ArrowDown}");
    expect(await within(dialog).findByText("Windows denied access.")).toBeTruthy();
    expect(api.previewed).toEqual([1, 2, 3]);
    await user.keyboard(" ");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.getByRole("row", { selected: true }).textContent).toContain("file-3.txt");
    expect(document.activeElement).toBe(screen.getByRole("grid"));
    expect(api.opened).toEqual([]);
  });

  it("shows the pages of a document in Quick Look, and lets go of it afterwards", async () => {
    vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: () => "blob:x", revokeObjectURL: vi.fn() }));
    const page = { width: 816, height: 1056 };
    api.previews.set(2, {
      kind: "document",
      layout: { kind: "pages", pages: [page, page] },
      truncated: false,
    });
    const user = await openDownloads();
    await user.click(await screen.findByText("file-2.txt"));
    await user.click(screen.getByRole("button", { name: "Quick look" }));
    const dialog = await screen.findByRole("dialog", { name: "file-2.txt" });
    expect(await within(dialog).findByRole("img", { name: "Page 1 of 2" })).toBeTruthy();
    expect(await within(dialog).findByRole("img", { name: "Page 2 of 2" })).toBeTruthy();
    expect(api.pieces.toSorted()).toEqual([0, 1]);
    const scrolled = vi.spyOn(Element.prototype, "scrollTo");
    await user.keyboard("{PageDown}");
    expect(scrolled).toHaveBeenCalled();
    expect(api.previewsClosed).toBe(0);
    await user.keyboard("{Escape} ");
    fireEvent(dialog, new Event("cancel", { cancelable: true }));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(api.previewsClosed).toBe(1);
  });

  it("opens the file that Quick Look shows with Enter", async () => {
    const user = await openDownloads();
    await user.click(await screen.findByText("file-2.txt"));
    await user.keyboard(" {Enter}");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(api.opened).toEqual([{ entryId: 2, allowHydration: false }]);
  });

  it("never reads a file that is stored online for a preview", async () => {
    api.folders.set(downloads, [makeEntry(1, { cloudOnly: true })]);
    const user = await openDownloads();
    await user.click(await screen.findByText("file-1.txt"));
    await user.keyboard(" ");
    expect(await screen.findByText(/stored online only/)).toBeTruthy();
    expect(api.previewed).toEqual([]);
  });

  it("adds single items with Ctrl+Space", async () => {
    const user = await openDownloads();
    await user.click(await screen.findByText("file-2.txt"));
    await user.keyboard("{Control>}{ArrowDown}{ArrowDown} {/Control}");
    expect(screen.getAllByRole("row", { selected: true })).toHaveLength(2);
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});
