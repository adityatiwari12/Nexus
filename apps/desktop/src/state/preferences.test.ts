import { describe, expect, it } from "vitest";
import {
  COLUMN_WIDTHS,
  FIRST_COLLECTIONS,
  MAX_PINS,
  MAX_VIEW_MODES,
  readPreferences,
  usePreferences,
  viewModeOf,
} from "./preferences";

describe("readPreferences", () => {
  it.each([null, "x", 4, {}, { theme: "neon", density: 3, sidebarWidth: "9", columns: [] }])(
    "falls back to defaults for %j",
    (stored) => {
      expect(readPreferences(stored)).toEqual({
        theme: "system",
        density: "standard",
        sidebarCollapsed: false,
        sidebarWidth: 200,
        columns: COLUMN_WIDTHS,
        searches: FIRST_COLLECTIONS,
        pins: [],
        viewModes: [],
      });
    },
  );

  it("keeps saved searches and drops anything else in their place", () => {
    const search = { name: "Papers", text: "pdf", scope: "C:\\A" };
    const older = { text: "budget", scope: null };
    const saved = readPreferences({
      searches: [search, older, null, { text: 3 }, { text: " " }],
    });
    expect(saved.searches).toEqual([search, { ...older, name: "" }]);
    expect(readPreferences({ searches: [] }).searches).toEqual([]);
  });

  it("keeps pinned folders once each and drops anything else in their place", () => {
    const pins = ["D:\\Work", "d:\\work", "", 3, null, "C:\\"];
    expect(readPreferences({ pins }).pins).toEqual(["D:\\Work", "C:\\"]);
  });

  it("rejects sizes that would make the interface unusable", () => {
    const saved = readPreferences({ sidebarWidth: 5000, columns: { name: 1, type: 120 } });
    expect(saved.sidebarWidth).toBe(200);
    expect(saved.columns).toEqual({ ...COLUMN_WIDTHS, type: 120 });
  });

  it("keeps known views and drops anything else in their place", () => {
    const viewModes = [["d:\\a", "large"], ["d:\\b", "huge"], ["", "small"], "x", ["search", "small"]];
    const saved = readPreferences({ viewModes });
    expect(saved.viewModes).toEqual([
      ["d:\\a", "large"],
      ["search", "small"],
    ]);
    expect(viewModeOf(saved, "d:\\a")).toBe("large");
    expect(viewModeOf(saved, "__proto__")).toBe("details");
  });
});

describe("pins", () => {
  it("adds, orders and removes folders whatever the case of their path", () => {
    usePreferences.setState({ pins: [] });
    const { togglePin, movePin } = usePreferences.getState();
    const pins = () => usePreferences.getState().pins;
    togglePin("D:\\A");
    togglePin("D:\\B");
    movePin("d:\\b", -1);
    expect(pins()).toEqual(["D:\\B", "D:\\A"]);
    movePin("D:\\B", -1);
    movePin("D:\\unknown", 1);
    expect(pins()).toEqual(["D:\\B", "D:\\A"]);
    togglePin("d:\\a");
    expect(pins()).toEqual(["D:\\B"]);
    for (let i = 0; i < MAX_PINS; i++) togglePin(`D:\\${i}`);
    expect(pins()).toHaveLength(MAX_PINS);
    usePreferences.setState({ pins: [] });
  });
});

describe("setViewMode", () => {
  it("remembers a view for each folder, and forgets the oldest", () => {
    const { setViewMode } = usePreferences.getState();
    for (let i = 0; i <= MAX_VIEW_MODES; i++) setViewMode(`d:\\${i}`, "medium");
    const mode = (key: string) => viewModeOf(usePreferences.getState(), key);
    expect(mode("d:\\0")).toBe("details");
    expect(mode("d:\\1")).toBe("medium");
    setViewMode("d:\\1", "details");
    expect(usePreferences.getState().viewModes).toHaveLength(MAX_VIEW_MODES - 1);
    usePreferences.setState({ viewModes: [] });
  });
});
