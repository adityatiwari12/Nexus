import { formatDate, formatSize } from "../../lib/format";
import type { Entry } from "../../ipc/types";
import { useExplorer, useIndex } from "../../state/context";
import type { ExplorerState } from "../../state/explorer";
import { describeIndex } from "../../state/searchIndex";

const count = (n: number, one: string, many: string) =>
  `${n.toLocaleString("en-US")} ${n === 1 ? one : many}`;

/** Details of the selection, as far as its entries are still in memory. */
function selectionSummary({ folder, selection }: ExplorerState): string | null {
  if (folder?.status !== "ready" || selection.size === 0) return null;
  const selected: Entry[] = [];
  for (const page of folder.pages.values()) {
    for (const entry of page) if (selection.has(entry.id)) selected.push(entry);
  }
  const label = `${selection.size.toLocaleString("en-US")} selected`;
  if (selected.length < selection.size) return label;
  const [only] = selected;
  if (selected.length === 1 && only) {
    const details = only.size === null ? formatDate(only.modifiedMs) : formatSize(only.size);
    return `${only.name} (${details})`;
  }
  // Folder sizes are unknown, so a total would be wrong.
  if (selected.some((entry) => entry.size === null)) return label;
  return `${label} (${formatSize(selected.reduce((sum, entry) => sum + (entry.size ?? 0), 0))})`;
}

function folderSummary({ folder, view }: ExplorerState): string {
  if (folder?.status === "loading") return folder.path ? "Reading folder…" : "Searching…";
  if (folder?.status !== "ready") return "";
  if (folder.search) {
    const { matches } = folder.search;
    return folder.total < matches
      ? `Best ${folder.total.toLocaleString("en-US")} of ${count(matches, "match", "matches")}`
      : count(matches, "match", "matches");
  }
  return view.filter.trim()
    ? count(folder.total, "match", "matches")
    : count(folder.total, "item", "items");
}

function omissions({ folder }: ExplorerState): string {
  if (folder?.status !== "ready") return "";
  const parts: string[] = [];
  if (folder.hiddenCount > 0) parts.push(`${folder.hiddenCount.toLocaleString("en-US")} hidden`);
  if (folder.unreadableCount > 0) {
    parts.push(count(folder.unreadableCount, "item could not be read", "items could not be read"));
  }
  return parts.join(", ");
}

function IndexButton({ showLocations }: { showLocations: () => void }) {
  const text = useIndex((s) => describeIndex(s.status));
  return (
    <button
      type="button"
      title="Choose what can be searched"
      onClick={showLocations}
      className="ml-auto h-5 min-w-0 truncate rounded-row px-1.5 hover:bg-hover hover:text-primary"
    >
      {text ?? "Searchable places"}
    </button>
  );
}

export function StatusBar({ showLocations }: { showLocations: () => void }) {
  const searching = useExplorer((s) => s.history.entries[s.history.index]?.kind === "search");
  const summary = useExplorer(folderSummary);
  const selection = useExplorer(selectionSummary);
  const omitted = useExplorer(omissions);
  return (
    <footer className="flex h-(--statusbar-height) shrink-0 items-center gap-5 border-t border-border px-3 text-meta text-secondary">
      <span role="status" className="shrink-0">
        {summary}
      </span>
      <span dir="auto" className="min-w-0 truncate">
        {selection}
      </span>
      {searching ? (
        <IndexButton showLocations={showLocations} />
      ) : (
        <span className="ml-auto shrink-0 text-muted">{omitted}</span>
      )}
    </footer>
  );
}
