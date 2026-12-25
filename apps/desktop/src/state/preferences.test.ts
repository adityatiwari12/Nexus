import { describe, expect, it } from "vitest";
import { COLUMN_WIDTHS, readPreferences } from "./preferences";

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
        searches: [],
      });
    },
  );

  it("keeps saved searches and drops anything else in their place", () => {
    const search = { text: "pdf", scope: "C:\\A" };
    const saved = readPreferences({
      searches: [search, null, { text: 3 }, { text: " " }],
    });
    expect(saved.searches).toEqual([search]);
  });

  it("rejects sizes that would make the interface unusable", () => {
    const saved = readPreferences({ sidebarWidth: 5000, columns: { name: 1, type: 120 } });
    expect(saved.sidebarWidth).toBe(200);
    expect(saved.columns).toEqual({ ...COLUMN_WIDTHS, type: 120 });
  });
});
