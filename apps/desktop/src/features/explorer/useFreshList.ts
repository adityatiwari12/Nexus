import { useCallback, useContext, useEffect, useRef } from "react";
import type { StoreApi } from "zustand/vanilla";
import { PaneContext, useApi, useExplorer, useExplorerStore } from "../../state/context";

/** Lists are read again at most this often while files change. */
const REFRESH_INTERVAL = 1000;

type Subscribe = (onChange: () => void) => () => void;

/** Reads the list again after changes, without disturbing the user. */
function useRefreshOn(subscribe: Subscribe) {
  const explorer = useExplorerStore();
  useEffect(() => {
    let timer: number | undefined;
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
    const unsubscribe = subscribe(() => {
      // One change shows at once; many in a row show together.
      const wait = refreshed + REFRESH_INTERVAL - performance.now();
      timer ??= window.setTimeout(refresh, Math.max(0, wait));
    });
    return () => {
      unsubscribe();
      window.clearTimeout(timer);
    };
  }, [explorer, subscribe]);
  // A tab may have been out of view while files changed.
  const returned = useRef(false);
  useEffect(() => {
    if (returned.current) return;
    returned.current = true;
    const { folder, refresh } = explorer.getState();
    if (folder?.status === "ready") void refresh();
  }, [explorer]);
}

/**
 * Reads the list again when `versionOf` changes. `versionOf` must not change
 * between renders.
 */
export function useFreshList<T>(
  source: StoreApi<T>,
  versionOf: (state: T) => string,
  active: boolean,
) {
  const subscribe = useCallback(
    (onChange: () => void) => {
      if (!active) return () => undefined;
      let seen = versionOf(source.getState());
      return source.subscribe((state) => {
        if (versionOf(state) === seen) return;
        seen = versionOf(state);
        onChange();
      });
    },
    [source, versionOf, active],
  );
  useRefreshOn(subscribe);
}

/** The engine may handle requests out of order; the latest one counts. */
let requests = 0;

/** Follows changes that any program makes in the folder on screen. */
export function useLiveFolder() {
  const api = useApi();
  const pane = useContext(PaneContext);
  const listingId = useExplorer((s) =>
    s.folder?.status === "ready" && s.folder.layout === "folder" ? s.folder.listingId : null,
  );
  const notify = useRef<() => void>(() => undefined);
  const subscribe = useCallback((onChange: () => void) => {
    notify.current = onChange;
    return () => {
      notify.current = () => undefined;
    };
  }, []);
  useRefreshOn(subscribe);
  useEffect(() => {
    // Without it the folder is as fresh as the last refresh.
    api
      .watchFolder({ pane, listingId, sequence: ++requests }, () => {
        notify.current();
      })
      .catch(() => undefined);
  }, [api, pane, listingId]);
  useEffect(
    () => () => {
      api
        .watchFolder({ pane, listingId: null, sequence: ++requests }, () => undefined)
        .catch(() => undefined);
    },
    [api, pane],
  );
}
