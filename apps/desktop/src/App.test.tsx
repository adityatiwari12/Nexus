import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { App } from "./App";
import { FakeApi, makeEntry } from "./test/fakeApi";

let api: FakeApi;
const host = {
  minimize: () => Promise.resolve(),
  toggleMaximize: () => Promise.resolve(),
  close: vi.fn(() => Promise.resolve()),
  isMaximized: () => Promise.resolve(false),
  showMenu: () => Promise.resolve(),
};
const downloads = "C:\\Users\\t\\Downloads";

beforeEach(() => {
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

  it("switches and remembers the theme", async () => {
    const user = userEvent.setup();
    const first = render(<App api={api} host={host} />);
    await user.click(screen.getByRole("button", { name: "Theme" }));
    await user.click(await screen.findByRole("menuitemradio", { name: "Dark" }));
    expect(document.documentElement.dataset.theme).toBe("dark");
    first.unmount();
    document.documentElement.dataset.theme = "";
    render(<App api={api} host={host} />);
    expect(document.documentElement.dataset.theme).toBe("dark");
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
});
