import { useVirtualizer } from "@tanstack/react-virtual";
import { ChevronDown, ChevronUp, Cloud, Link } from "lucide-react";
import { type KeyboardEvent, memo, useEffect, useRef, useState } from "react";
import { FileIcon } from "../../components/FileIcon";
import type { Entry, SortKey } from "../../ipc/types";
import { categoryOf, formatDate, formatSize, typeLabel } from "../../lib/format";
import { useExplorer } from "../../state/context";
import { entryAt, type ReadyFolder } from "../../state/explorer";
import { ROW_HEIGHT, usePreferences } from "../../state/preferences";

const HEADER_HEIGHT = 32;
const GRID =
  "grid grid-cols-[minmax(200px,1fr)_180px_170px_100px] items-center gap-3 px-3 max-[900px]:grid-cols-[minmax(160px,1fr)_170px_90px]";
const COLUMNS: { key: SortKey; label: string; className: string }[] = [
  { key: "name", label: "Name", className: "" },
  { key: "modified", label: "Date modified", className: "" },
  { key: "type", label: "Type", className: "max-[900px]:hidden" },
  { key: "size", label: "Size", className: "justify-end" },
];

interface RowProps {
  index: number;
  entry: Entry | undefined;
  top: number;
  height: number;
  selected: boolean;
  /** Holds the keyboard cursor. */
  active: boolean;
  onSelect: (index: number, entry: Entry) => void;
  onActivate: (entry: Entry) => void;
}

const Row = memo(function Row(props: RowProps) {
  const { index, entry, top, height, selected, active, onSelect, onActivate } = props;
  return (
    <div
      role="row"
      id={`row-${index}`}
      aria-rowindex={index + 2}
      aria-selected={selected}
      onMouseDown={() => {
        if (entry) onSelect(index, entry);
      }}
      onDoubleClick={() => {
        if (entry) onActivate(entry);
      }}
      className={`absolute inset-x-0 rounded-input ${GRID} ${
        selected ? "bg-accent-soft" : "hover:bg-surface-subtle"
      } ${active ? "outline-offset-[-2px] outline-focus group-focus-visible:outline-2" : ""}`}
      style={{ height, top }}
    >
      {entry ? (
        <>
          <div
            role="gridcell"
            title={entry.name}
            className={`flex min-w-0 items-center gap-2.5 ${entry.hidden ? "opacity-70" : ""}`}
          >
            <FileIcon category={categoryOf(entry)} />
            <span dir="auto" className={`truncate ${selected ? "font-semibold" : ""}`}>
              {entry.name}
            </span>
            {entry.link && (
              <Link size={14} role="img" aria-label="Link" className="shrink-0 text-muted" />
            )}
            {entry.cloudOnly && (
              <Cloud
                size={14}
                role="img"
                aria-label="Stored online only"
                className="shrink-0 text-muted"
              />
            )}
          </div>
          <div role="gridcell" className="truncate text-[12px] text-secondary">
            {formatDate(entry.modifiedMs)}
          </div>
          <div
            role="gridcell"
            className="truncate text-[12px] text-secondary max-[900px]:hidden"
          >
            {typeLabel(entry)}
          </div>
          <div role="gridcell" className="text-right text-[12px] text-secondary tabular-nums">
            {entry.size === null ? "" : formatSize(entry.size)}
          </div>
        </>
      ) : (
        <div role="gridcell" className="text-muted">
          Loading…
        </div>
      )}
    </div>
  );
});

function ColumnHeader({ column }: { column: (typeof COLUMNS)[number] }) {
  const view = useExplorer((s) => s.view);
  const sortBy = useExplorer((s) => s.sortBy);
  const sorted = view.sort === column.key;
  const Arrow = view.direction === "ascending" ? ChevronUp : ChevronDown;
  return (
    <div
      role="columnheader"
      aria-sort={sorted ? view.direction : "none"}
      className={`flex min-w-0 ${column.className}`}
    >
      <button
        type="button"
        onClick={() => void sortBy(column.key)}
        className="flex h-8 items-center gap-1 rounded-input text-[12px] font-medium text-secondary hover:text-accent"
      >
        {column.label}
        {sorted && <Arrow size={14} aria-hidden />}
      </button>
    </div>
  );
}

export function FileList({ folder }: { folder: ReadyFolder }) {
  const rowHeight = ROW_HEIGHT[usePreferences((s) => s.density)];
  const view = useExplorer((s) => s.view);
  const selectedId = useExplorer((s) => s.selectedId);
  const select = useExplorer((s) => s.select);
  const activate = useExplorer((s) => s.activate);
  const ensureRange = useExplorer((s) => s.ensureRange);
  const scroller = useRef<HTMLDivElement>(null);
  const [active, setActive] = useState(0);
  const [activeView, setActiveView] = useState(view);

  // Row positions change with the view, so the keyboard cursor starts over.
  if (activeView !== view) {
    setActiveView(view);
    setActive(0);
  }

  // eslint-disable-next-line react-hooks/incompatible-library -- compiler is not used
  const virtualizer = useVirtualizer({
    count: folder.total,
    getScrollElement: () => scroller.current,
    estimateSize: () => rowHeight,
    overscan: 10,
    scrollPaddingStart: HEADER_HEIGHT,
    scrollMargin: HEADER_HEIGHT,
  });

  // Opening a folder removes the focused list; keep the keyboard where it was.
  useEffect(() => {
    if (document.activeElement === document.body) scroller.current?.focus();
  }, []);

  useEffect(() => {
    virtualizer.measure();
  }, [virtualizer, rowHeight]);

  useEffect(() => {
    scroller.current?.scrollTo({ top: 0 });
  }, [view]);

  const rows = virtualizer.getVirtualItems();
  const first = rows[0]?.index ?? 0;
  const last = rows.at(-1)?.index ?? 0;
  const { pages } = folder;
  useEffect(() => {
    void ensureRange(first, last);
  }, [ensureRange, first, last, pages]);

  const [onSelect] = useState(() => (index: number, entry: Entry) => {
    setActive(index);
    select(entry.id);
  });
  const [onActivate] = useState(() => (entry: Entry) => void activate(entry));

  function moveTo(index: number) {
    const target = Math.max(0, Math.min(folder.total - 1, index));
    setActive(target);
    select(entryAt(folder, target)?.id ?? null);
    virtualizer.scrollToIndex(target);
  }

  function onKeyDown(event: KeyboardEvent) {
    if (event.target !== event.currentTarget || event.altKey || event.ctrlKey) return;
    const pageRows = Math.max(
      1,
      Math.floor(((scroller.current?.clientHeight ?? 0) - HEADER_HEIGHT) / rowHeight) - 1,
    );
    // The first arrow press selects the current row instead of skipping it.
    const step = selectedId === null ? 0 : 1;
    const targets: Partial<Record<string, number>> = {
      ArrowDown: active + step,
      ArrowUp: active - step,
      PageDown: active + pageRows,
      PageUp: active - pageRows,
      Home: 0,
      End: folder.total - 1,
    };
    const target = targets[event.key];
    if (target !== undefined) {
      event.preventDefault();
      moveTo(target);
    } else if (event.key === "Enter") {
      const entry = entryAt(folder, active);
      if (entry && entry.id === selectedId) void activate(entry);
    }
  }

  return (
    <div
      ref={scroller}
      role="grid"
      aria-label={`Files in ${folder.info.name}`}
      aria-rowcount={folder.total + 1}
      aria-colcount={COLUMNS.length}
      aria-activedescendant={
        active >= first && active <= last ? `row-${active}` : undefined
      }
      tabIndex={0}
      onKeyDown={onKeyDown}
      className="group min-h-0 flex-1 overflow-auto px-3 pb-2 focus-visible:outline-none"
    >
      <div
        role="row"
        aria-rowindex={1}
        className={`sticky top-0 z-10 h-8 border-b border-border bg-surface ${GRID}`}
      >
        {COLUMNS.map((column) => (
          <ColumnHeader key={column.key} column={column} />
        ))}
      </div>
      <div role="rowgroup" className="relative" style={{ height: virtualizer.getTotalSize() }}>
        {rows.map((row) => {
          const entry = entryAt(folder, row.index);
          return (
            <Row
              key={row.key}
              index={row.index}
              entry={entry}
              top={row.start - HEADER_HEIGHT}
              height={rowHeight}
              selected={entry !== undefined && entry.id === selectedId}
              active={row.index === active}
              onSelect={onSelect}
              onActivate={onActivate}
            />
          );
        })}
      </div>
    </div>
  );
}
