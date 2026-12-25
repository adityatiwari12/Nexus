import { formatDate, formatSize } from "../../lib/format";
import { useExplorer } from "../../state/context";
import type { ExplorerState } from "../../state/explorer";

const count = (n: number, one: string, many: string) =>
  `${n.toLocaleString("en-US")} ${n === 1 ? one : many}`;

/** Details of the selection. It may have been released from memory by then. */
function selectionSummary({ folder, selectedId }: ExplorerState): string | null {
  if (folder?.status !== "ready" || selectedId === null) return null;
  for (const page of folder.pages.values()) {
    const entry = page.find((candidate) => candidate.id === selectedId);
    if (!entry) continue;
    const details = entry.size === null ? formatDate(entry.modifiedMs) : formatSize(entry.size);
    return `${entry.name} (${details})`;
  }
  return "1 selected";
}

function folderSummary({ folder, view }: ExplorerState): string {
  if (folder?.status === "loading") return "Reading folder…";
  if (folder?.status !== "ready") return "";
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

export function StatusBar() {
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
      <span className="ml-auto shrink-0 text-muted">{omitted}</span>
    </footer>
  );
}
