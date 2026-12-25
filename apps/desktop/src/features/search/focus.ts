import type { ExplorerStore } from "../../state/explorer";
import { focusField } from "../explorer/focus";

/** Starts a new search, or returns to the text of the one that is open. */
export function openSearch(explorer: ExplorerStore): void {
  const { history, search } = explorer.getState();
  if (history.entries[history.index]?.kind === "search") focusField("search");
  else void search("");
}
