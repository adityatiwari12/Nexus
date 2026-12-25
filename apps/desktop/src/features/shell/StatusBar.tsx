import { useExplorer } from "../../state/context";

const count = (n: number, one: string, many: string) =>
  `${n.toLocaleString()} ${n === 1 ? one : many}`;

export function StatusBar() {
  const folder = useExplorer((s) => s.folder);
  const selected = useExplorer((s) => s.selectedId !== null);
  const parts: string[] = [];
  if (folder?.status === "ready") {
    parts.push(count(folder.total, "item", "items"));
    if (selected) parts.push("1 selected");
    if (folder.hiddenCount > 0) parts.push(`${folder.hiddenCount.toLocaleString()} hidden`);
    if (folder.unreadableCount > 0) {
      parts.push(count(folder.unreadableCount, "item could not be read", "items could not be read"));
    }
  } else if (folder?.status === "loading") {
    parts.push("Reading folder");
  }
  return (
    <footer className="flex h-7 shrink-0 items-center justify-between gap-4 border-t border-border bg-surface-subtle px-3 text-[12px] text-secondary">
      <span role="status" className="truncate">
        {parts.join(" · ")}
      </span>
      <span className="shrink-0 text-muted">Search index not set up</span>
    </footer>
  );
}
