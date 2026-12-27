import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import { App } from "../../App";
import type { DownloadRule, DownloadsStatus } from "../../ipc/types";
import { describeRule } from "../../state/downloads";
import { FakeApi, makeEntry } from "../../test/fakeApi";

const folder = "C:\\Users\\t\\Downloads";
const host = {
  minimize: () => Promise.resolve(),
  toggleMaximize: () => Promise.resolve(),
  close: () => Promise.resolve(),
  isMaximized: () => Promise.resolve(false),
  watchMinimized: () => Promise.resolve(),
  showMenu: () => Promise.resolve(),
};
const rule: DownloadRule = {
  id: 7,
  enabled: true,
  source: "ChatGPT",
  confirmedOnly: false,
  types: ["pdf"],
  extensions: [],
  mode: "move",
  folder: "ChatGPT\\PDFs",
};

let api: FakeApi;
let following: DownloadsStatus;

beforeEach(() => {
  api = new FakeApi();
  following = {
    ...api.downloadsStatus,
    enabled: true,
    total: 3,
    sources: [
      { label: "ChatGPT", files: 2 },
      { label: null, files: 1 },
    ],
  };
  api.downloads = [
    makeEntry(0, {
      name: "paper.pdf",
      folder,
      source: { label: "ChatGPT", confidence: "confirmed" },
    }),
    makeEntry(1, {
      name: "notes.txt",
      folder,
      source: { label: "ChatGPT", confidence: "inferred" },
    }),
    makeEntry(2, { name: "mystery.bin", folder }),
  ];
});

async function openSources(status: DownloadsStatus = following) {
  api.downloadsStatus = status;
  const user = userEvent.setup();
  render(<App api={api} host={host} />);
  await user.click(await screen.findByRole("button", { name: /^Sources/ }));
  return user;
}

const rowOf = (name: string) =>
  screen.getByText(name).closest<HTMLElement>("[role=row]") as HTMLElement;

describe("downloads", () => {
  it("follows nothing until the user agrees to a folder", async () => {
    const user = await openSources(api.downloadsStatus);
    const input = screen.getByLabelText("Folder to follow");
    expect(input).toHaveProperty("value", folder);
    await user.clear(input);
    await user.type(input, "D:\\Inbox");
    expect(api.changes).toEqual([]);
    await user.click(screen.getByRole("button", { name: "Follow downloads" }));
    expect(api.changes).toEqual([{ downloads: { kind: "enable", folder: "D:\\Inbox" } }]);
  });

  it("shows how sure each source is, newest files first", async () => {
    await openSources();
    await screen.findByRole("grid", { name: "Downloads" });
    expect(api.downloadRequests.at(-1)).toMatchObject({
      source: null,
      view: { sort: "modified", direction: "descending" },
    });
    expect(within(rowOf("paper.pdf")).getByLabelText("Reported by your browser")).toBeTruthy();
    expect(within(rowOf("notes.txt")).getByText("Likely ChatGPT")).toBeTruthy();
    expect(within(rowOf("mystery.bin")).getByText("Unknown")).toBeTruthy();
  });

  it("narrows the list to one source or to unknown files", async () => {
    const user = await openSources();
    const filter = await screen.findByRole("group", { name: "Source" });
    await user.click(within(filter).getByRole("button", { name: /Unknown/ }));
    await waitFor(() => {
      expect(screen.queryByText("paper.pdf")).toBeNull();
    });
    expect(screen.getByText("mystery.bin")).toBeTruthy();
    expect(api.downloadRequests.at(-1)?.source).toBe("");
  });

  it("keeps long lists of sources in a menu", async () => {
    const many = Array.from({ length: 20 }, (_, i) => ({ label: `site${i}.org`, files: 1 }));
    const user = await openSources({ ...following, sources: many });
    expect(screen.queryByText("site19.org")).toBeNull();
    await user.click(screen.getByRole("button", { name: "12 more" }));
    await user.click(await screen.findByRole("menuitem", { name: /site19\.org/ }));
    expect(api.downloadRequests.at(-1)?.source).toBe("site19.org");
    expect(await screen.findByRole("button", { name: /site19\.org/, pressed: true })).toBeTruthy();
  });

  it("reads the list again when downloads change", async () => {
    await openSources();
    await screen.findByText("paper.pdf");
    api.downloads = [makeEntry(0, { name: "new.pdf", folder })];
    act(() => {
      api.emitDownloads({ ...following, generation: 2 });
    });
    expect(await screen.findByText("new.pdf")).toBeTruthy();
  });

  it("moves or leaves suggested files only when asked", async () => {
    const user = await openSources({
      ...following,
      waiting: 2,
      proposals: [
        {
          id: 4,
          name: "paper.pdf",
          source: { label: "ChatGPT", confidence: "inferred" },
          folder: "ChatGPT\\PDFs",
          note: "No browser reported that this download is complete.",
        },
        { id: 5, name: "mystery.bin", source: null, folder: "Other", note: null },
      ],
    });
    expect(screen.getByRole("button", { name: "Sources, 2 to review" })).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Review" }));
    const dialog = screen.getByRole("dialog", { name: "Review downloads" });
    expect(within(dialog).getByText(/No browser reported/)).toBeTruthy();
    await user.click(
      within(dialog).getByRole("button", { name: "Move paper.pdf to ChatGPT\\PDFs" }),
    );
    await user.click(
      within(dialog).getByRole("button", { name: "Leave mystery.bin where it is" }),
    );
    await user.click(within(dialog).getByRole("button", { name: "Move all 2" }));
    expect(api.changes).toEqual([
      { downloads: { kind: "accept", ids: [4] } },
      { downloads: { kind: "dismiss", ids: [5] } },
      { downloads: { kind: "accept", ids: [4, 5] } },
    ]);
  });

  it("tries a rule before it is saved", async () => {
    api.trial = {
      matches: 1,
      examples: [
        {
          id: 1,
          name: "paper.pdf",
          source: null,
          folder: "ChatGPT\\PDFs",
          note: null,
        },
      ],
    };
    const user = await openSources();
    await user.click(screen.getByRole("button", { name: "Rules" }));
    await user.click(screen.getByRole("button", { name: "New rule" }));
    await user.type(screen.getByLabelText("Source", { selector: "input" }), "ChatGPT");
    await user.click(screen.getByLabelText("PDFs"));
    await user.type(screen.getByLabelText("Extensions"), "ics, .eml");
    const target = screen.getByLabelText("Folder");
    await user.clear(target);
    await user.type(target, "ChatGPT\\PDFs");
    expect(await screen.findByText(/1 file there now would match/)).toBeTruthy();
    const saved = {
      ...rule,
      id: 0,
      mode: "review",
      extensions: ["ics", ".eml"],
    };
    expect(api.trials.at(-1)).toEqual(saved);
    expect(api.changes).toEqual([]);
    await user.click(screen.getByRole("button", { name: "Save rule" }));
    expect(api.changes).toEqual([{ downloads: { kind: "saveRule", rule: saved } }]);
    expect(screen.getByRole("dialog", { name: "Download rules" })).toBeTruthy();
  });

  it("changes, orders and removes rules", async () => {
    const other = { ...rule, id: 8, source: null, types: [], mode: "leave" as const };
    const user = await openSources({ ...following, rules: [rule, other] });
    await user.click(screen.getByRole("button", { name: "Rules" }));
    const [first, second] = screen.getAllByRole("listitem") as [HTMLElement, HTMLElement];
    await user.click(within(first).getByRole("checkbox"));
    await user.click(within(first).getByRole("button", { name: /Apply to existing files/ }));
    expect(within(first).getByRole("button", { name: "Try earlier" })).toHaveProperty(
      "disabled",
      true,
    );
    await user.click(within(second).getByRole("button", { name: "Try earlier" }));
    await user.click(within(second).getByRole("button", { name: "Delete rule" }));
    expect(api.changes).toEqual([
      { downloads: { kind: "saveRule", rule: { ...rule, enabled: false } } },
      { downloads: { kind: "propose", ruleId: 7 } },
      { downloads: { kind: "raiseRule", id: 8 } },
      { downloads: { kind: "deleteRule", id: 8 } },
    ]);
  });

  it("lets the user correct a source", async () => {
    const user = await openSources();
    await user.pointer({ target: await screen.findByText("mystery.bin"), keys: "[MouseRight]" });
    await user.click(await screen.findByRole("menuitem", { name: "Set source…" }));
    await user.type(await screen.findByLabelText("Source", { selector: "input" }), "WhatsApp");
    await user.click(screen.getByRole("button", { name: "Set source" }));
    expect(api.changes).toEqual([
      { assign: { selection: { listingId: 1, entryIds: [2] }, source: "WhatsApp" } },
    ]);
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).toBeNull();
    });
  });

  it("explains how to add the extension once browsers are connected", async () => {
    const user = await openSources();
    await user.click(screen.getByRole("button", { name: "Download settings" }));
    await user.click(screen.getByRole("button", { name: "Connect browsers" }));
    act(() => {
      api.emitDownloads({
        ...following,
        browsers: [{ name: "Chrome", connected: true }],
        extensionFolder: "C:\\data\\extension",
      });
    });
    expect(screen.getByText("C:\\data\\extension")).toBeTruthy();
    expect(screen.getByText("No report has arrived yet.")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Stop following" }));
    expect(api.changes).toEqual([
      { downloads: { kind: "connect" } },
      { downloads: { kind: "disable" } },
    ]);
  });
});

describe("describeRule", () => {
  it("says what happens", () => {
    expect(describeRule(rule)).toBe("PDFs from ChatGPT: move to ChatGPT\\PDFs");
    expect(
      describeRule({ ...rule, source: null, types: [], extensions: ["torrent"], mode: "leave" }),
    ).toBe(".torrent: stay where they are");
  });
});
