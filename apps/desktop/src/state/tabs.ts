import { createStore, type StoreApi } from "zustand/vanilla";
import type { NexusApi } from "../ipc/client";
import { createExplorerStore, type ExplorerStore, type ReadyFolder, type Route } from "./explorer";

export interface Tab {
  id: number;
  /** What the user works in: one of the panes. */
  explorer: ExplorerStore;
  /** One, or two side by side. */
  panes: readonly ExplorerStore[];
}

export interface TabsState {
  tabs: readonly Tab[];
  activeId: number;
  /** Opens Home in a new tab and switches to it. */
  open: () => void;
  openInBackground: (route: Route) => void;
  /** Shows a folder, or Home, in a tab of its own. Takes over an unused one. */
  openInFront: (path: string | null) => void;
  /** Returns false for the last tab, which stays open. */
  close: (id: number) => boolean;
  activate: (id: number) => void;
  cycle: (step: 1 | -1) => void;
  /** Shows the active tab's folder twice, or closes the other side again. */
  toggleSplit: () => void;
  /** Closes one of two sides. */
  closePane: (pane: ExplorerStore) => void;
  /** Makes a pane of the active tab the one the user works in. */
  focusPane: (pane: ExplorerStore) => void;
}

export type TabsStore = StoreApi<TabsState>;

export function activeTab({ tabs, activeId }: TabsState): Tab {
  const tab = tabs.find(({ id }) => id === activeId) ?? tabs[0];
  if (!tab) throw new Error("there is always a tab");
  return tab;
}

/** Closes one side, unless it is the only one. */
function without(tab: Tab, pane: ExplorerStore): Tab {
  const [explorer, ...others] = tab.panes.filter((other) => other !== pane);
  if (!explorer || others.length > 0) return tab;
  pane.getState().dispose();
  return { ...tab, explorer, panes: [explorer] };
}

/** The folder on the side the user does not work in, if it shows one. */
export function otherFolder({ explorer, panes }: Tab): ReadyFolder | null {
  const folder = panes.find((pane) => pane !== explorer)?.getState().folder;
  return folder?.status === "ready" && folder.layout === "folder" ? folder : null;
}

export function createTabsStore(api: NexusApi): TabsStore {
  let nextId = 1;
  const create = (): Tab => {
    const explorer = createExplorerStore(api);
    return { id: nextId++, explorer, panes: [explorer] };
  };
  const first = create();

  return createStore<TabsState>((set, get) => {
    function insert(tab: Tab) {
      const { tabs, activeId } = get();
      const index = tabs.findIndex((candidate) => candidate.id === activeId);
      set({ tabs: tabs.toSpliced(index + 1, 0, tab) });
    }

    function replace(change: (tab: Tab) => Tab) {
      const { tabs, activeId } = get();
      set({ tabs: tabs.map((tab) => (tab.id === activeId ? change(tab) : tab)) });
    }

    return {
      tabs: [first],
      activeId: first.id,
      open: () => {
        const tab = create();
        insert(tab);
        set({ activeId: tab.id });
      },
      openInBackground: (route) => {
        const tab = create();
        insert(tab);
        void tab.explorer.getState().visit(route);
      },
      openInFront: (path) => {
        const { history } = activeTab(get()).explorer.getState();
        const unused = history.entries.length === 1 && history.entries[0]?.kind === "home";
        if (!unused) get().open();
        if (path !== null) void activeTab(get()).explorer.getState().navigate(path);
      },
      close: (id) => {
        const { tabs, activeId } = get();
        const index = tabs.findIndex((tab) => tab.id === id);
        const closing = tabs[index];
        if (!closing) return true;
        if (tabs.length === 1) return false;
        for (const pane of closing.panes) pane.getState().dispose();
        const remaining = tabs.toSpliced(index, 1);
        const neighbour = remaining[Math.min(index, remaining.length - 1)];
        set({ tabs: remaining, activeId: id === activeId ? (neighbour ?? closing).id : activeId });
        return true;
      },
      activate: (id) => {
        if (get().tabs.some((tab) => tab.id === id)) set({ activeId: id });
      },
      cycle: (step) => {
        const { tabs, activeId } = get();
        const index = tabs.findIndex((tab) => tab.id === activeId);
        const next = tabs[(index + step + tabs.length) % tabs.length];
        if (next) set({ activeId: next.id });
      },
      toggleSplit: () => {
        replace((tab) => {
          const { explorer, panes } = tab;
          const spare = panes.find((pane) => pane !== explorer);
          if (spare) return without(tab, spare);
          const other = createExplorerStore(api);
          const { history } = explorer.getState();
          const route = history.entries[history.index];
          if (route && route.kind !== "home") void other.getState().visit(route);
          return { ...tab, explorer: other, panes: [explorer, other] };
        });
      },
      closePane: (pane) => {
        replace((tab) => without(tab, pane));
      },
      focusPane: (pane) => {
        const { tabs, activeId } = get();
        const tab = tabs.find(({ id }) => id === activeId);
        if (!tab || tab.explorer === pane || !tab.panes.includes(pane)) return;
        replace((before) => ({ ...before, explorer: pane }));
      },
    };
  });
}
