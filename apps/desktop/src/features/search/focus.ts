import type { ExplorerStore } from "../../state/explorer";

export const SEARCH_ID = "search";

/** Starts a new search, or returns to the text of the one that is open. */
export function openSearch(explorer: ExplorerStore): void {
  const { history, search } = explorer.getState();
  if (history.entries[history.index]?.kind !== "search") {
    void search("");
    return;
  }
  const input = document.getElementById(SEARCH_ID);
  if (input instanceof HTMLInputElement) {
    input.focus();
    input.select();
  }
}
