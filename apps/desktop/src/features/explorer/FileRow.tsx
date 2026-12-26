import { ArrowDown, ArrowUp, BadgeCheck, Cloud, CornerUpRight } from "lucide-react";
import { memo } from "react";
import { FileIcon } from "../../components/FileIcon";
import { ResizeHandle } from "../../components/ResizeHandle";
import type { Entry, FileSource, SortKey } from "../../ipc/types";
import { categoryOf, formatDate, formatSize, typeLabel } from "../../lib/format";
import { useExplorer } from "../../state/context";
import { describeSource } from "../../state/downloads";
import type { Layout } from "../../state/explorer";
import { COLUMN, COLUMN_WIDTHS, type Column, usePreferences } from "../../state/preferences";
import { markMatches, startAtMatch } from "../search/text";
import { RenameInput } from "./RenameInput";

const FOUND_GRID =
  "grid grid-cols-[minmax(min(150px,var(--column-name)),var(--column-name))_minmax(min(100px,var(--column-folder)),var(--column-folder))_minmax(min(90px,var(--column-modified)),var(--column-modified))_minmax(64px,var(--column-type))_minmax(72px,var(--column-size))_1fr] items-center";
/** Columns shrink before the window scrolls; spare width stays at the end. */
export const GRIDS: Record<Layout, string> = {
  folder:
    "grid grid-cols-[minmax(min(150px,var(--column-name)),var(--column-name))_minmax(min(150px,var(--column-modified)),var(--column-modified))_minmax(72px,var(--column-type))_minmax(72px,var(--column-size))_1fr] items-center",
  search: FOUND_GRID,
  duplicates: FOUND_GRID,
  downloads:
    "grid grid-cols-[minmax(min(150px,var(--column-name)),var(--column-name))_minmax(min(100px,var(--column-source)),var(--column-source))_minmax(min(90px,var(--column-modified)),var(--column-modified))_minmax(64px,var(--column-type))_minmax(72px,var(--column-size))_1fr] items-center",
};
const CELL = "min-w-0 truncate px-2 text-meta text-secondary";

export interface ColumnInfo {
  key: Column;
  label: string;
}

const COMMON_COLUMNS: ColumnInfo[] = [
  { key: "name", label: "Name" },
  { key: "modified", label: "Date modified" },
  { key: "type", label: "Type" },
  { key: "size", label: "Size" },
];

const FOUND_COLUMNS = COMMON_COLUMNS.toSpliced(1, 0, { key: "folder", label: "Folder" });

export const COLUMNS: Record<Layout, ColumnInfo[]> = {
  folder: COMMON_COLUMNS,
  search: FOUND_COLUMNS,
  duplicates: FOUND_COLUMNS,
  downloads: COMMON_COLUMNS.toSpliced(1, 0, { key: "source", label: "Source" }),
};

/** The engine sorts by what it lists for every folder. */
const sortKeyOf = (column: Column): SortKey | null =>
  column === "folder" || column === "source" ? null : column;

interface RowProps {
  id: string;
  index: number;
  entry: Entry | undefined;
  top: number;
  height: number;
  selected: boolean;
  active: boolean;
  cut: boolean;
  renaming: boolean;
  layout: Layout;
  /** Text to point out in the name, or null outside of a search. */
  terms: readonly string[] | null;
  /** The passage that matches, when the name does not. */
  excerpt: string | undefined;
  /** The folder that takes files dropped on the row. */
  drop: string | undefined;
  /** A line above the row keeps copies of different files apart. */
  divided: boolean;
}

export function Marked({ name, terms }: { name: string; terms: readonly string[] }) {
  return markMatches(name, terms).map(({ text, match }, index) =>
    match ? (
      // The parts of one name never change places.
      <mark key={index} className="bg-transparent font-semibold text-inherit">
        {text}
      </mark>
    ) : (
      text
    ),
  );
}

/** The last folder says the most, so the path before it gives way first. */
function FolderCell({ path }: { path: string }) {
  const cut = path.lastIndexOf("\\", path.length - 2) + 1;
  return (
    <div role="gridcell" title={path} className="flex min-w-0 px-2 text-meta text-secondary">
      <span className="min-w-0 truncate whitespace-pre text-muted">{path.slice(0, cut)}</span>
      <span className="max-w-[80%] shrink-0 truncate">{path.slice(cut)}</span>
    </div>
  );
}

function SourceCell({ source }: { source: FileSource | null }) {
  const { text, reason } = describeSource(source);
  return (
    <div role="gridcell" title={reason} className={`${CELL} flex items-center gap-1.5`}>
      <span className={`truncate ${source ? "" : "text-muted"}`}>{text}</span>
      {source?.confidence === "confirmed" && (
        <BadgeCheck
          size={13}
          role="img"
          aria-label="Reported by your browser"
          className="shrink-0 text-accent"
        />
      )}
    </div>
  );
}

/** Has no handlers: the list listens once for all rows. */
export const Row = memo(function Row(props: RowProps) {
  const { id, index, entry, top, height, selected, active, cut, renaming, layout, terms, excerpt } =
    props;
  return (
    <div
      role="row"
      id={id}
      data-index={index}
      data-drop={props.drop}
      aria-rowindex={index + 2}
      aria-selected={selected}
      className={`absolute inset-x-2 rounded-row ${GRIDS[layout]} ${
        selected ? "bg-selected-inactive group-focus/list:bg-selected" : "hover:bg-hover"
      } ${props.divided ? "border-t border-border-strong" : ""} ${active ? "outline-offset-[-1px] outline-focus group-focus-visible/list:outline" : ""}`}
      style={{ height, top }}
    >
      {entry ? (
        <>
          <div
            role="gridcell"
            title={entry.name}
            className={`flex min-w-0 items-center gap-2 px-2 ${entry.hidden || cut ? "opacity-60" : ""}`}
          >
            <FileIcon category={categoryOf(entry)} size={height > 32 ? 20 : 16} />
            {renaming ? (
              <RenameInput entry={entry} />
            ) : (
              <span dir="auto" className={excerpt ? "max-w-[60%] shrink-0 truncate" : "truncate"}>
                {terms ? <Marked name={entry.name} terms={terms} /> : entry.name}
              </span>
            )}
            {terms && excerpt && !renaming && (
              <span dir="auto" title={excerpt} className="truncate text-meta text-muted">
                <Marked name={startAtMatch(excerpt, terms)} terms={terms} />
              </span>
            )}
            {entry.link && (
              <CornerUpRight size={12} role="img" aria-label="Link" className="shrink-0 text-muted" />
            )}
            {entry.cloudOnly && (
              <Cloud
                size={12}
                role="img"
                aria-label="Stored online only"
                className="shrink-0 text-muted"
              />
            )}
          </div>
          {(layout === "search" || layout === "duplicates") && (
            <FolderCell path={entry.folder ?? ""} />
          )}
          {layout === "downloads" && <SourceCell source={entry.source} />}
          <div role="gridcell" className={CELL}>
            {formatDate(entry.modifiedMs)}
          </div>
          <div role="gridcell" className={CELL}>
            {typeLabel(entry)}
          </div>
          <div role="gridcell" className={`${CELL} text-right`}>
            {entry.size === null ? "" : formatSize(entry.size)}
          </div>
        </>
      ) : (
        <div role="gridcell" className="px-2 text-muted">
          Loading…
        </div>
      )}
    </div>
  );
});

interface HeaderProps {
  column: ColumnInfo;
  onPreview: (width: number) => void;
}

export function ColumnHeader({ column: { key, label }, onPreview }: HeaderProps) {
  const sort = sortKeyOf(key);
  const sorted = useExplorer((s) => (s.view.sort === key ? s.view.direction : null));
  const sortBy = useExplorer((s) => s.sortBy);
  const width = usePreferences((s) => s.columns[key]);
  const setWidth = usePreferences((s) => s.setColumnWidth);
  const Arrow = sorted === "descending" ? ArrowDown : ArrowUp;
  return (
    <div role="columnheader" aria-sort={sorted ?? "none"} className="relative min-w-0">
      <button
        type="button"
        disabled={sort === null}
        onClick={() => {
          if (sort) void sortBy(sort);
        }}
        className={`flex h-[26px] w-full min-w-0 items-center gap-1 rounded-row px-2 text-meta enabled:hover:bg-hover ${
          sorted ? "text-primary" : "text-muted"
        } ${key === "size" ? "justify-end" : ""}`}
      >
        <span className="truncate">{label}</span>
        {sorted && <Arrow size={12} strokeWidth={2} aria-hidden className="shrink-0" />}
      </button>
      <ResizeHandle
        label={`${label} column width`}
        value={width}
        {...COLUMN}
        onPreview={onPreview}
        onCommit={(next) => {
          setWidth(key, next);
        }}
        onReset={() => {
          setWidth(key, COLUMN_WIDTHS[key]);
        }}
        className="-right-1"
      />
    </div>
  );
}
