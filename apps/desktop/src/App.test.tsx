import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import { App } from "./App";
import { FakeApi, makeEntry } from "./test/fakeApi";

let api: FakeApi;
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
  render(<App api={api} />);
  const nav = screen.getByRole("navigation", { name: "Places" });
  await user.click(await within(nav).findByRole("button", { name: "Downloads" }));
  await screen.findByRole("grid");
  return user;
}

describe("App", () => {
  it("shows real places on Home", async () => {
    render(<App api={api} />);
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
    const first = render(<App api={api} />);
    await user.click(screen.getByRole("radio", { name: "Dark" }));
    expect(document.documentElement.dataset.theme).toBe("dark");
    first.unmount();
    document.documentElement.dataset.theme = "";
    render(<App api={api} />);
    expect(document.documentElement.dataset.theme).toBe("dark");
  });

  it("says why search is unavailable", () => {
    render(<App api={api} />);
    const search = screen.getByRole("searchbox");
    expect(search).toHaveProperty("disabled", true);
    expect(search.getAttribute("placeholder")).toMatch(/not available yet/i);
  });
});
