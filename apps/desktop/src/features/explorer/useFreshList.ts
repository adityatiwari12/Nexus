import { useEffect, useRef } from "react";
import type { StoreApi } from "zustand/vanilla";
import { useExplorerStore } from "../../state/context";

/** Lists are read again at most this often while files change. */
const REFRESH_INTERVAL = 1000;

/**
 * Reads the list again when `versionOf` changes, without disturbing what the
 * user is doing. `versionOf` must not change between renders.
 */
export function useFreshList<T>(
  source: StoreApi<T>,
  versionOf: (state: T) => string,
  active: boolean,
) {
  const explorer = useExplorerStore();
  useEffect(() => {
    if (!active) return;
    let timer: number | undefined;
    let seen = versionOf(source.getState());
    let refreshed = -Infinity;
    const refresh = () => {
      timer = undefined;
      const { renamingId, refresh: again, folder } = explorer.getState();
      const busy =
        folder?.status === "loading" ||
        renamingId !== null ||
        document.querySelector("[role=menu], dialog[open]");
      if (busy) {
        timer = window.setTimeout(refresh, REFRESH_INTERVAL);
        return;
      }
      refreshed = performance.now();
      void again();
    };
    const unsubscribe = source.subscribe((state) => {
      if (versionOf(state) === seen) return;
      seen = versionOf(state);
      // One change shows at once; many in a row show together.
      const wait = refreshed + REFRESH_INTERVAL - performance.now();
      timer ??= window.setTimeout(refresh, Math.max(0, wait));
    });
    return () => {
      unsubscribe();
      window.clearTimeout(timer);
    };
  }, [explorer, source, versionOf, active]);
  // A tab may have been out of view while files changed.
  const returned = useRef(false);
  useEffect(() => {
    if (returned.current) return;
    returned.current = true;
    const { folder, refresh } = explorer.getState();
    if (folder?.status === "ready") void refresh();
  }, [explorer]);
}
