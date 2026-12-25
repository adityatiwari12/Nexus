import { createContext, useContext } from "react";
import { useStore } from "zustand";
import type { NexusError, Places } from "../ipc/types";
import type { ExplorerState, ExplorerStore } from "./explorer";

export const ExplorerContext = createContext<ExplorerStore | null>(null);

export function useExplorerStore(): ExplorerStore {
  const store = useContext(ExplorerContext);
  if (!store) throw new Error("ExplorerContext is missing");
  return store;
}

export function useExplorer<T>(selector: (state: ExplorerState) => T): T {
  return useStore(useExplorerStore(), selector);
}

export type PlacesState =
  | { status: "loading" }
  | { status: "ready"; places: Places }
  | { status: "error"; error: NexusError };
