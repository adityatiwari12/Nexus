import { type ReactNode, useCallback, useEffect, useLayoutEffect, useState } from "react";
import { DownloadsView } from "./features/downloads/DownloadsView";
import { Explorer } from "./features/explorer/Explorer";
import { FILE_LIST_ID, focusFolderFilter } from "./features/explorer/focus";
import { Home } from "./features/home/Home";
import { ActivityDialog } from "./features/operations/ActivityDialog";
import { OperationBar } from "./features/operations/OperationBar";
import { OperationDialogs } from "./features/operations/OperationDialogs";
import { openSearch } from "./features/search/focus";
import { LocationsDialog } from "./features/search/LocationsDialog";
import { SearchView } from "./features/search/SearchView";
import { NoticeBar } from "./features/shell/NoticeBar";
import { Sidebar } from "./features/shell/Sidebar";
import { StatusBar } from "./features/shell/StatusBar";
import { TitleBar } from "./features/shell/TitleBar";
import { Toolbar } from "./features/shell/Toolbar";
import { toNexusError, type NexusApi } from "./ipc/client";
import type { WindowApi } from "./ipc/window";
import {
  ApiContext,
  DownloadsContext,
  ExplorerContext,
  IndexContext,
  OperationsContext,
  type PlacesState,
  TabsContext,
  useDownloads,
  useDownloadsStore,
  useExplorer,
  useIndexStore,
  useOperationsStore,
  useTabs,
  useTabsStore,
} from "./state/context";
import { createDownloadsStore } from "./state/downloads";
import { createOperationsStore } from "./state/operations";
import { usePreferences } from "./state/preferences";
import { createIndexStore } from "./state/searchIndex";
import { createTabsStore } from "./state/tabs";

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

function useShortcuts(host: WindowApi, editAddress: () => void, closeTab: (id: number) => void) {
  const tabs = useTabsStore();
  const operations = useOperationsStore();
  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      // An open dialog must be answered first.
      if (document.querySelector("dialog[open]")) return;
      const { activeId, tabs: all, open, cycle, activate } = tabs.getState();
      const store = all.find((tab) => tab.id === activeId)?.explorer;
      if (!store) return;
      const explorer = store.getState();
      const search = () => {
        openSearch(store);
      };
      const key = event.key.length === 1 ? event.key.toLowerCase() : event.key;
      const keys = `${event.ctrlKey ? "Ctrl+" : ""}${event.altKey ? "Alt+" : ""}${event.shiftKey ? "Shift+" : ""}${key}`;
      const actions: Partial<Record<string, () => void>> = {
        "Alt+ArrowLeft": () => void explorer.back(),
        "Alt+ArrowRight": () => void explorer.forward(),
        "Alt+ArrowUp": () => void explorer.up(),
        "Alt+ ": () => void host.showMenu(false),
        // Also stops WebView2 from reloading the whole interface.
        F5: () => void explorer.refresh(),
        "Ctrl+r": () => void explorer.refresh(),
        "Ctrl+l": editAddress,
        "Ctrl+f": focusFolderFilter,
        "Ctrl+k": search,
        "Ctrl+Shift+f": search,
        "Ctrl+b": usePreferences.getState().toggleSidebar,
        "Ctrl+t": open,
        "Ctrl+w": () => {
          closeTab(activeId);
        },
        "Ctrl+Tab": () => {
          cycle(1);
        },
        "Ctrl+Shift+Tab": () => {
          cycle(-1);
        },
      };
      if (event.ctrlKey && !event.altKey && !event.shiftKey && /^[1-9]$/.test(key)) {
        const tab = key === "9" ? all.at(-1) : all[Number(key) - 1];
        actions[keys] = () => {
          if (tab) activate(tab.id);
        };
      }
      const target = event.target instanceof Element ? event.target : null;
      const typing = target?.closest("input, [role=menu]") !== null;
      const files = operations.getState();
      if (!typing) {
        Object.assign(actions, {
          "Ctrl+v": () => void files.paste(),
          "Ctrl+z": () => void files.undo(),
          "Ctrl+Shift+n": () => void files.createFolder(),
        });
      }
      // Only where the selection is what the user is looking at.
      if (target === document.body || target?.id === FILE_LIST_ID) {
        Object.assign(actions, {
          "Ctrl+c": () => void files.copy(false),
          "Ctrl+x": () => void files.copy(true),
          Delete: () => void files.remove(false),
          "Shift+Delete": () => void files.remove(true),
          F2: () => {
            const [only, ...others] = explorer.selection;
            if (only !== undefined && others.length === 0) explorer.startRename(only);
          },
        });
      }
      const action = actions[keys];
      if (!action) return;
      event.preventDefault();
      action();
    }
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [tabs, operations, host, editAddress, closeTab]);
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

/** Follows operations, and the clipboard whenever the window is used again. */
function useFileOperations() {
  const operations = useOperationsStore();
  useEffect(() => {
    const { watch, checkClipboard } = operations.getState();
    const check = () => void checkClipboard();
    void watch();
    check();
    window.addEventListener("focus", check);
    return () => {
      window.removeEventListener("focus", check);
    };
  }, [operations]);
}

/** Keeps the state of the search index and of downloads up to date. */
function useEngineState() {
  const index = useIndexStore();
  const downloads = useDownloadsStore();
  useEffect(() => {
    void index.getState().watch();
    void downloads.getState().watch();
  }, [index, downloads]);
}

function Shell({ api, host }: { api: NexusApi; host: WindowApi }) {
  const tabs = useTabsStore();
  const activeId = useTabs((s) => s.activeId);
  const [editingTab, setEditingTab] = useState<number | null>(null);
  const editAddress = useCallback(() => {
    setEditingTab(tabs.getState().activeId);
  }, [tabs]);
  const closeTab = useCallback(
    (id: number) => {
      if (!tabs.getState().close(id)) void host.close();
    },
    [tabs, host],
  );
  const [places, retryPlaces] = usePlaces(api);
  const folder = useExplorer((s) => s.folder);
  const route = useExplorer((s) => s.history.entries[s.history.index]);
  const following = useDownloads((s) => s.status?.enabled ?? false);
  const narrow = useMediaQuery("(max-width: 720px)");
  const collapsed = usePreferences((s) => s.sidebarCollapsed) || narrow;
  const sidebarWidth = usePreferences((s) => s.sidebarWidth);
  const [showingActivity, setShowingActivity] = useState(false);
  const showActivity = useCallback(() => {
    setShowingActivity(true);
  }, []);
  const [showingLocations, setShowingLocations] = useState(false);
  const showLocations = useCallback(() => {
    setShowingLocations(true);
  }, []);
  useTheme();
  useEngineState();
  useFileOperations();
  useShortcuts(host, editAddress, closeTab);
  return (
    <div className="flex h-full flex-col bg-frame">
      <TitleBar host={host} closeTab={closeTab} inset={collapsed ? 48 : sidebarWidth} />
      <div className="flex min-h-0 flex-1">
        <Sidebar places={places} collapsed={collapsed} showActivity={showActivity} />
        <div
          id="tab-content"
          role="tabpanel"
          aria-label="Folder contents"
          className="flex min-w-0 flex-1 flex-col overflow-hidden rounded-tl-panel border-t border-l border-border bg-surface"
        >
          <Toolbar
            key={activeId}
            editing={editingTab === activeId}
            setEditing={(editing) => {
              setEditingTab(editing ? activeId : null);
            }}
            canToggleSidebar={!narrow}
          />
          {route?.kind === "search" ? (
            <SearchView
              key={`search ${activeId}`}
              route={route}
              places={places}
              showLocations={showLocations}
            />
          ) : route?.kind === "downloads" ? (
            <DownloadsView key={`downloads ${activeId}`} source={route.source} />
          ) : folder ? (
            <Explorer key={`folder ${activeId}`} folder={folder} />
          ) : (
            <Home places={places} retry={retryPlaces} />
          )}
          <NoticeBar />
          <OperationBar showDetails={showActivity} />
          {route?.kind !== "home" && (route?.kind !== "downloads" || following) && (
            <StatusBar showLocations={showLocations} />
          )}
        </div>
      </div>
      <OperationDialogs />
      {showingLocations && (
        <LocationsDialog
          places={places}
          close={() => {
            setShowingLocations(false);
          }}
        />
      )}
      {showingActivity && (
        <ActivityDialog
          api={api}
          close={() => {
            setShowingActivity(false);
          }}
        />
      )}
    </div>
  );
}

function ActiveTab({ children }: { children: ReactNode }) {
  const explorer = useTabs((s) => s.tabs.find((tab) => tab.id === s.activeId)?.explorer);
  return <ExplorerContext value={explorer ?? null}>{children}</ExplorerContext>;
}

export function App({ api, host }: { api: NexusApi; host: WindowApi }) {
  const [tabs] = useState(() => createTabsStore(api));
  const [operations] = useState(() => createOperationsStore(api, tabs));
  const [index] = useState(() => createIndexStore(api));
  const [downloads] = useState(() => createDownloadsStore(api));
  return (
    <ApiContext value={api}>
      <TabsContext value={tabs}>
        <OperationsContext value={operations}>
          <IndexContext value={index}>
            <DownloadsContext value={downloads}>
              <ActiveTab>
                <Shell api={api} host={host} />
              </ActiveTab>
            </DownloadsContext>
          </IndexContext>
        </OperationsContext>
      </TabsContext>
    </ApiContext>
  );
}
