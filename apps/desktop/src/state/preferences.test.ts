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
      });
    },
  );

  it("rejects sizes that would make the interface unusable", () => {
    const saved = readPreferences({ sidebarWidth: 5000, columns: { name: 1, type: 120 } });
    expect(saved.sidebarWidth).toBe(200);
    expect(saved.columns).toEqual({ ...COLUMN_WIDTHS, type: 120 });
  });
});
