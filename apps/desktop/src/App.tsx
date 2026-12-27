import { type ReactNode, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { AboutDialog } from "./features/about/AboutDialog";
import { DownloadsView } from "./features/downloads/DownloadsView";
import { DragCard } from "./features/explorer/DragCard";
import { Explorer } from "./features/explorer/Explorer";
import { findSpot, focusField, focusFileList } from "./features/explorer/focus";
import { useDrops } from "./features/explorer/useDrops";
import { showAs } from "./features/explorer/ViewModes";
import { Home } from "./features/home/Home";
import { ActivityDialog } from "./features/operations/ActivityDialog";
import { OperationBar } from "./features/operations/OperationBar";
import { OperationDialogs } from "./features/operations/OperationDialogs";
import { openSearch } from "./features/search/focus";
import { LocationsDialog } from "./features/search/LocationsDialog";
import { SearchView } from "./features/search/SearchView";
import { SettingsDialog } from "./features/settings/SettingsDialog";
import { DuplicatesView } from "./features/storage/DuplicatesView";
import { StorageView } from "./features/storage/StorageView";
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
  PaneContext,
  ThumbnailsContext,
  UsageContext,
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
import { usePreferences, VIEW_MODES } from "./state/preferences";
import { createIndexStore } from "./state/searchIndex";
import type { ExplorerStore } from "./state/explorer";
import { activeTab, createTabsStore } from "./state/tabs";
import { ThumbnailStore } from "./state/thumbnails";
import { UsageStore } from "./state/usage";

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

function useShortcuts(
  host: WindowApi,
  editAddress: () => void,
  closeTab: (id: number) => void,
  showAbout: () => void,
  showSettings: () => void,
) {
  const tabs = useTabsStore();
  const operations = useOperationsStore();
  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      // An open dialog must be answered first.
      if (document.querySelector("dialog[open]")) return;
      const { activeId, tabs: all, open, cycle, activate, toggleSplit, focusPane } =
        tabs.getState();
      const { explorer: store, panes } = activeTab(tabs.getState());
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
        F1: showAbout,
        "Ctrl+,": showSettings,
        F5: () => void explorer.refresh(),
        "Ctrl+r": () => void explorer.refresh(),
        "Ctrl+l": editAddress,
        "Ctrl+f": () => {
          focusField("filter");
        },
        "Ctrl+k": search,
        "Ctrl+Shift+f": search,
        "Ctrl+b": usePreferences.getState().toggleSidebar,
        "Ctrl+\\": toggleSplit,
        F6: () => {
          const other = panes.find((pane) => pane !== store);
          if (other) focusPane(other);
        },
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
      // With Shift, `key` is the other character on the key.
      const mode = VIEW_MODES[Number(/^Digit([1-9])$/.exec(event.code)?.[1]) - 1];
      if (mode && event.ctrlKey && event.shiftKey && !event.altKey) {
        actions[keys] = () => {
          showAs(explorer, mode);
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
      if (target === document.body || target === findSpot("files")) {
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
  }, [tabs, operations, host, editAddress, closeTab, showAbout, showSettings]);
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

/** Shows folders that were opened somewhere else in Windows. */
function useOpenings(api: NexusApi) {
  const tabs = useTabsStore();
  useEffect(() => {
    api
      .watchOpenings(({ folder }) => {
        tabs.getState().openInFront(folder);
      })
      .catch((error: unknown) => {
        activeTab(tabs.getState()).explorer.getState().notify({ message: toNexusError(error).message });
      });
  }, [api, tabs]);
}

interface PaneProps {
  split: boolean;
  /** Tabs keep their own lists. */
  tabId: number;
  places: PlacesState;
  retryPlaces: () => void;
  editing: boolean;
  setEditing: (editing: boolean) => void;
  canToggleSidebar: boolean;
  showLocations: () => void;
}

/** One history with its toolbar, content and status. */
function Pane({ split, tabId, places, retryPlaces, showLocations, ...toolbar }: PaneProps) {
  const folder = useExplorer((s) => s.folder);
  const route = useExplorer((s) => s.history.entries[s.history.index]);
  const following = useDownloads((s) => s.status?.enabled ?? false);
  let content;
  if (route?.kind === "search") {
    content = (
      <SearchView
        key={`search ${tabId}`}
        route={route}
        places={places}
        showLocations={showLocations}
      />
    );
  } else if (route?.kind === "downloads") {
    content = <DownloadsView key={`downloads ${tabId}`} source={route.source} />;
  } else if (route?.kind === "storage") {
    content = <StorageView path={route.path} showLocations={showLocations} />;
  } else if (route?.kind === "duplicates") {
    content = <DuplicatesView key={`duplicates ${tabId}`} />;
  } else if (folder) {
    content = <Explorer key={`folder ${tabId}`} folder={folder} />;
  } else {
    content = <Home places={places} retry={retryPlaces} />;
  }
  return (
    <>
      <Toolbar key={tabId} split={split} {...toolbar} />
      {content}
      <NoticeBar />
      {folder && (route?.kind !== "downloads" || following) && (
        <StatusBar showLocations={showLocations} />
      )}
    </>
  );
}

function Shell({ api, host }: { api: NexusApi; host: WindowApi }) {
  const tabs = useTabsStore();
  const { id: tabId, explorer, panes } = useTabs(activeTab);
  const focusPane = useTabs((s) => s.focusPane);
  const [editing, setEditing] = useState<ExplorerStore | null>(null);
  const editAddress = useCallback(() => {
    setEditing(activeTab(tabs.getState()).explorer);
  }, [tabs]);
  const closeTab = useCallback(
    (id: number) => {
      if (!tabs.getState().close(id)) void host.close();
    },
    [tabs, host],
  );
  const [places, retryPlaces] = usePlaces(api);
  const narrow = useMediaQuery("(max-width: 720px)");
  const collapsed = usePreferences((s) => s.sidebarCollapsed) || narrow;
  const sidebarWidth = usePreferences((s) => s.sidebarWidth);
  const [showingActivity, setShowingActivity] = useState(false);
  const showActivity = useCallback(() => {
    setShowingActivity(true);
  }, []);
  const [showingAbout, setShowingAbout] = useState(false);
  const showAbout = useCallback(() => {
    setShowingAbout(true);
  }, []);
  const [showingSettings, setShowingSettings] = useState(false);
  const showSettings = useCallback(() => {
    setShowingSettings(true);
  }, []);
  const [showingLocations, setShowingLocations] = useState(false);
  const showLocations = useCallback(() => {
    setShowingLocations(true);
  }, []);
  useTheme();
  useEngineState();
  useFileOperations();
  const dragCard = useRef<HTMLDivElement>(null);
  const dragPoint = useRef({ x: 0, y: 0 });
  useDrops(dragCard, dragPoint);
  useShortcuts(host, editAddress, closeTab, showAbout, showSettings);
  useOpenings(api);
  // Switching sides with the keyboard takes the focus along.
  const lastTab = useRef(tabId);
  useEffect(() => {
    if (lastTab.current === tabId) {
      const pane = document.querySelector("[data-pane=active]");
      if (pane && !pane.contains(document.activeElement)) focusFileList();
    }
    lastTab.current = tabId;
  }, [tabId, explorer]);
  const split = panes.length > 1;
  return (
    <div className="flex h-full flex-col bg-frame">
      <TitleBar host={host} closeTab={closeTab} inset={collapsed ? 48 : sidebarWidth} />
      <div className="flex min-h-0 flex-1">
        <Sidebar
          places={places}
          collapsed={collapsed}
          showActivity={showActivity}
          showSettings={showSettings}
          showAbout={showAbout}
        />
        <div
          id="tab-content"
          role="tabpanel"
          aria-label="Folder contents"
          className="flex min-w-0 flex-1 flex-col overflow-hidden rounded-tl-panel border-t border-l border-border bg-surface"
        >
          <div className="flex min-h-0 flex-1">
            {panes.map((pane, index) => (
              <section
                key={index}
                aria-label={split ? (index === 0 ? "Left side" : "Right side") : undefined}
                data-pane={pane === explorer ? "active" : "other"}
                onFocusCapture={() => {
                  focusPane(pane);
                }}
                onMouseDownCapture={() => {
                  focusPane(pane);
                }}
                className={`@container flex min-w-0 flex-1 flex-col ${
                  index > 0 ? "border-l border-border-strong" : ""
                } ${split && pane === explorer ? "shadow-[inset_0_2px_0_var(--accent-solid)]" : ""}`}
              >
                <PaneContext value={index}>
                  <ExplorerContext value={pane}>
                    <Pane
                      split={split}
                      tabId={tabId}
                      places={places}
                      retryPlaces={retryPlaces}
                      editing={editing === pane}
                      setEditing={(next) => {
                        setEditing(next ? pane : null);
                      }}
                      canToggleSidebar={!narrow && index === 0}
                      showLocations={showLocations}
                    />
                  </ExplorerContext>
                </PaneContext>
              </section>
            ))}
          </div>
          <OperationBar showDetails={showActivity} />
        </div>
      </div>
      <OperationDialogs />
      <DragCard card={dragCard} at={dragPoint} />
      {showingLocations && (
        <LocationsDialog
          places={places}
          close={() => {
            setShowingLocations(false);
          }}
        />
      )}
      {showingSettings && (
        <SettingsDialog
          close={() => {
            setShowingSettings(false);
          }}
        />
      )}
      {showingAbout && (
        <AboutDialog
          close={() => {
            setShowingAbout(false);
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
  const { explorer } = useTabs(activeTab);
  return <ExplorerContext value={explorer}>{children}</ExplorerContext>;
}

export function App({ api, host }: { api: NexusApi; host: WindowApi }) {
  const [tabs] = useState(() => createTabsStore(api));
  const [operations] = useState(() => createOperationsStore(api, tabs));
  const [index] = useState(() => createIndexStore(api));
  const [downloads] = useState(() => createDownloadsStore(api));
  const [thumbnails] = useState(() => new ThumbnailStore());
  const [usage] = useState(() => new UsageStore(api, host));
  return (
    <ApiContext value={api}>
      <ThumbnailsContext value={thumbnails}>
        <UsageContext value={usage}>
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
        </UsageContext>
      </ThumbnailsContext>
    </ApiContext>
  );
}
