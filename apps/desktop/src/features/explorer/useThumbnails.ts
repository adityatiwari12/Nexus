import { useContext, useEffect, useRef } from "react";
import type { Entry } from "../../ipc/types";
import { categoryOf } from "../../lib/format";
import { PaneContext, ThumbnailsContext, useApi } from "../../state/context";
import { entryAt, pathOf, type ReadyFolder } from "../../state/explorer";

/** While the view keeps changing, it has to rest for this long before anything is asked for. */
const SETTLED_MS = 60;

/** Across all panes, so that the engine can tell which request is newest. */
let sequence = 0;

/**
 * Identifies the picture of a file: a changed file has another one. Null for
 * files that are not shown as a picture.
 */
export function thumbnailKey(
  folder: ReadyFolder,
  entry: Entry | undefined,
  pixels: number,
): string | null {
  if (!entry || pixels === 0 || entry.link || entry.cloudOnly) return null;
  const category = categoryOf(entry);
  if (category !== "image" && category !== "video") return null;
  return [pathOf(folder, entry), entry.size, entry.modifiedMs, pixels].join("|");
}

/**
 * Asks for the pictures of the items on the screen, then for one screen after
 * and before them. Each request replaces the one before.
 */
export function useThumbnails(folder: ReadyFolder, first: number, last: number, pixels: number) {
  const api = useApi();
  const store = useContext(ThumbnailsContext);
  const pane = useContext(PaneContext);
  /** Whether the engine may still be busy for this pane. */
  const busy = useRef(false);
  /** When the view last changed. */
  const changed = useRef(-Infinity);

  useEffect(() => {
    if (pixels === 0) return;
    const now = performance.now();
    const moving = now - changed.current < SETTLED_MS;
    changed.current = now;
    const timer = setTimeout(() => {
      const { listingId } = folder;
      const screen = last - first + 1;
      const keys = new Map<number, string>();
      const want = (from: number, to: number) => {
        for (let index = Math.max(0, from); index <= Math.min(to, folder.total - 1); index++) {
          const entry = entryAt(folder, index);
          const key = thumbnailKey(folder, entry, pixels);
          if (!entry || key === null) continue;
          if (!store.has(key, categoryOf(entry) === "video")) keys.set(entry.id, key);
        }
      };
      want(first, last);
      want(last + 1, last + screen);
      want(first - screen, first - 1);
      if (keys.size === 0 && !busy.current) return;
      busy.current = keys.size > 0;
      const request = { pane, sequence: ++sequence, listingId, entryIds: [...keys.keys()], pixels };
      api
        .thumbnails(request, (id, answer) => {
          const key = keys.get(id);
          if (key !== undefined) store.put(key, answer);
        })
        // The files keep their icons.
        .catch(() => undefined);
    }, moving ? SETTLED_MS : 0);
    return () => {
      clearTimeout(timer);
    };
  }, [api, store, pane, folder, first, last, pixels]);

  const { listingId } = folder;
  useEffect(
    () => () => {
      if (!busy.current) return;
      busy.current = false;
      const request = { pane, sequence: ++sequence, listingId, entryIds: [], pixels };
      api.thumbnails(request, () => undefined).catch(() => undefined);
    },
    [api, pane, listingId, pixels],
  );
}
