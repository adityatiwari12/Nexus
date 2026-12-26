import { describe, expect, it } from "vitest";
import { arrowTarget, TILES, tilesPerLine } from "./tiles";

describe("tiles", () => {
  it("fits whole tiles, and at least one", () => {
    expect(tilesPerLine(16 + 3 * TILES.large.width, TILES.large)).toBe(3);
    expect(tilesPerLine(15 + 3 * TILES.large.width, TILES.large)).toBe(2);
    expect(tilesPerLine(40, TILES.extraLarge)).toBe(1);
  });

  it.each([
    ["ArrowRight", 2, 3],
    ["ArrowLeft", 4, 3],
    ["ArrowDown", 1, 5],
    ["ArrowDown", 6, 9],
    ["ArrowDown", 8, 8],
    ["ArrowUp", 5, 1],
    ["ArrowUp", 2, 2],
    ["Enter", 2, null],
  ])("moves with %s from %i to %s among 10 tiles in lines of 4", (key, from, to) => {
    expect(arrowTarget(key, from, 10, 4)).toBe(to);
  });
});
