import { useCallback, useEffect, useLayoutEffect, useState } from "react";
import { Explorer } from "./features/explorer/Explorer";
import { Home } from "./features/home/Home";
import { NoticeBar } from "./features/shell/NoticeBar";
import { Sidebar } from "./features/shell/Sidebar";
import { StatusBar } from "./features/shell/StatusBar";
import { Toolbar } from "./features/shell/Toolbar";
import { toNexusError, type NexusApi } from "./ipc/client";
import { ExplorerContext, type PlacesState, useExplorer, useExplorerStore } from "./state/context";
import { createExplorerStore } from "./state/explorer";
import { usePreferences } from "./state/preferences";

function useMediaQuery(query: string): boolean {
  const [matches, setMatches] = useState(() => matchMedia(query).matches);
  useEffect(() => {
    const media = matchMedia(query);
    const update = () => {
      setMatches(media.matches);
    };
    media.addEventListener("change", update);
    return () => {
      media.removeEventListener("change", update);
    };
  }, [query]);
  return matches;
}

function useTheme() {
  const preference = usePreferences((s) => s.theme);
  const systemDark = useMediaQuery("(prefers-color-scheme: dark)");
  const theme = preference === "system" ? (systemDark ? "dark" : "light") : preference;
  useLayoutEffect(() => {
    document.documentElement.dataset.theme = theme;
  }, [theme]);
}

function useShortcuts(editAddress: () => void) {
  const store = useExplorerStore();
  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      const state = store.getState();
      const keys = `${event.ctrlKey ? "Ctrl+" : ""}${event.altKey ? "Alt+" : ""}${event.shiftKey ? "Shift+" : ""}${event.key.length === 1 ? event.key.toLowerCase() : event.key}`;
      const actions: Partial<Record<string, () => void>> = {
        "Alt+ArrowLeft": () => void state.back(),
        "Alt+ArrowRight": () => void state.forward(),
        "Alt+ArrowUp": () => void state.up(),
        // Also stops WebView2 from reloading the whole interface.
        F5: () => void state.refresh(),
        "Ctrl+r": () => void state.refresh(),
        "Ctrl+l": editAddress,
      };
      const action = actions[keys];
      if (!action) return;
      event.preventDefault();
      action();
    }
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [store, editAddress]);
}

function usePlaces(api: NexusApi): [PlacesState, () => void] {
  const [state, setState] = useState<PlacesState>({ status: "loading" });
  const load = useCallback(() => {
    api.places().then(
      (places) => {
        setState({ status: "ready", places });
      },
      (error: unknown) => {
        setState({ status: "error", error: toNexusError(error) });
      },
    );
  }, [api]);
  useEffect(() => {
    load();
    // Drives may have been connected while another window was active.
    window.addEventListener("focus", load);
    return () => {
      window.removeEventListener("focus", load);
    };
  }, [load]);
  return [state, load];
}

function Shell({ api }: { api: NexusApi }) {
  const [editing, setEditing] = useState(false);
  const editAddress = useCallback(() => {
    setEditing(true);
  }, []);
  const [places, retryPlaces] = usePlaces(api);
  const folder = useExplorer((s) => s.folder);
  const narrow = useMediaQuery("(max-width: 760px)");
  useTheme();
  useShortcuts(editAddress);
  return (
    <div className="flex h-full">
      <Sidebar places={places} narrow={narrow} />
      <div className="flex min-w-0 flex-1 flex-col">
        <Toolbar editing={editing} setEditing={setEditing} />
        {folder ? <Explorer folder={folder} /> : <Home places={places} retry={retryPlaces} />}
        <NoticeBar />
        <StatusBar />
      </div>
    </div>
  );
}

export function App({ api }: { api: NexusApi }) {
  const [store] = useState(() => createExplorerStore(api));
  return (
    <ExplorerContext value={store}>
      <Shell api={api} />
    </ExplorerContext>
  );
}
