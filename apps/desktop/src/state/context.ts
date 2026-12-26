import { createContext, useContext } from "react";
import { useStore } from "zustand";
import type { NexusApi } from "../ipc/client";
import type { NexusError, Places } from "../ipc/types";
import type { DownloadsState, DownloadsStore } from "./downloads";
import type { ExplorerState, ExplorerStore } from "./explorer";
import type { IndexState, IndexStore } from "./searchIndex";
import type { OperationsState, OperationsStore } from "./operations";
import type { TabsState, TabsStore } from "./tabs";
import { ThumbnailStore } from "./thumbnails";
import type { UsageStore } from "./usage";

/** For answers that only one part of the interface needs. */
export const ApiContext = createContext<NexusApi | null>(null);

export function useApi(): NexusApi {
  const api = useContext(ApiContext);
  if (!api) throw new Error("ApiContext is missing");
  return api;
}

/** The explorer of the active tab. */
export const ExplorerContext = createContext<ExplorerStore | null>(null);
/** Which side of a split view this is: 0 or 1. */
export const PaneContext = createContext(0);
/** Shared by all tabs. */
export const ThumbnailsContext = createContext(new ThumbnailStore());
export const UsageContext = createContext<UsageStore | null>(null);
export const TabsContext = createContext<TabsStore | null>(null);

export function useExplorerStore(): ExplorerStore {
  const store = useContext(ExplorerContext);
  if (!store) throw new Error("ExplorerContext is missing");
  return store;
}

export function useExplorer<T>(selector: (state: ExplorerState) => T): T {
  return useStore(useExplorerStore(), selector);
}

export function useTabsStore(): TabsStore {
  const store = useContext(TabsContext);
  if (!store) throw new Error("TabsContext is missing");
  return store;
}

export function useTabs<T>(selector: (state: TabsState) => T): T {
  return useStore(useTabsStore(), selector);
}

export const OperationsContext = createContext<OperationsStore | null>(null);

export function useOperationsStore(): OperationsStore {
  const store = useContext(OperationsContext);
  if (!store) throw new Error("OperationsContext is missing");
  return store;
}

export function useOperations<T>(selector: (state: OperationsState) => T): T {
  return useStore(useOperationsStore(), selector);
}

export const IndexContext = createContext<IndexStore | null>(null);

export function useIndexStore(): IndexStore {
  const store = useContext(IndexContext);
  if (!store) throw new Error("IndexContext is missing");
  return store;
}

export function useIndex<T>(selector: (state: IndexState) => T): T {
  return useStore(useIndexStore(), selector);
}

export const DownloadsContext = createContext<DownloadsStore | null>(null);

export function useDownloadsStore(): DownloadsStore {
  const store = useContext(DownloadsContext);
  if (!store) throw new Error("DownloadsContext is missing");
  return store;
}

export function useDownloads<T>(selector: (state: DownloadsState) => T): T {
  return useStore(useDownloadsStore(), selector);
}

export type PlacesState =
  | { status: "loading" }
  | { status: "ready"; places: Places }
  | { status: "error"; error: NexusError };
