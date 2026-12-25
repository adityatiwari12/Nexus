import { createStore, type StoreApi } from "zustand/vanilla";
import type { NexusApi } from "../ipc/client";
import { createExplorerStore, type ExplorerStore, type Route } from "./explorer";

export interface Tab {
  id: number;
  explorer: ExplorerStore;
}

export interface TabsState {
  tabs: readonly Tab[];
  activeId: number;
  /** Opens Home in a new tab and switches to it. */
  open: () => void;
  openInBackground: (route: Route) => void;
  /** Returns false for the last tab, which stays open. */
  close: (id: number) => boolean;
  activate: (id: number) => void;
  cycle: (step: 1 | -1) => void;
}

export type TabsStore = StoreApi<TabsState>;

export function createTabsStore(api: NexusApi): TabsStore {
  let nextId = 1;
  const create = (): Tab => ({ id: nextId++, explorer: createExplorerStore(api) });
  const first = create();

  return createStore<TabsState>((set, get) => {
    function insert(tab: Tab) {
      const { tabs, activeId } = get();
      const index = tabs.findIndex((candidate) => candidate.id === activeId);
      set({ tabs: tabs.toSpliced(index + 1, 0, tab) });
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
      close: (id) => {
        const { tabs, activeId } = get();
        const index = tabs.findIndex((tab) => tab.id === id);
        const closing = tabs[index];
        if (!closing) return true;
        if (tabs.length === 1) return false;
        closing.explorer.getState().dispose();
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
    };
  });
}
