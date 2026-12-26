import type { ViewMode } from "../../state/preferences";

export type TileMode = Exclude<ViewMode, "details">;

export interface TileSize {
  /** The least width. Tiles share what is left of a line. */
  width: number;
  height: number;
  image: number;
}

export const TILES: Record<TileMode, TileSize> = {
  small: { width: 220, height: 26, image: 16 },
  medium: { width: 112, height: 118, image: 64 },
  large: { width: 152, height: 166, image: 112 },
  extraLarge: { width: 248, height: 262, image: 208 },
};

/** Space around the tiles. */
export const TILE_INSET = 8;

export function tilesPerLine(width: number, tile: TileSize): number {
  return Math.max(1, Math.floor((width - 2 * TILE_INSET) / tile.width));
}

/** Where an arrow key leads. Null for keys that move the same way in a table. */
export function arrowTarget(
  key: string,
  from: number,
  total: number,
  perLine: number,
): number | null {
  if (key === "ArrowLeft") return from - 1;
  if (key === "ArrowRight") return from + 1;
  if (key === "ArrowUp") return from < perLine ? from : from - perLine;
  if (key !== "ArrowDown") return null;
  const onLastLine = Math.floor(from / perLine) === Math.floor((total - 1) / perLine);
  // A shorter last line ends before the tile below.
  return onLastLine ? from : Math.min(total - 1, from + perLine);
}
