import { useVirtualizer } from "@tanstack/react-virtual";
import { ArrowDown, ArrowUp, BadgeCheck, Cloud, CornerUpRight } from "lucide-react";
import {
  type CSSProperties,
  type KeyboardEvent,
  memo,
  type MouseEvent,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { FileIcon } from "../../components/FileIcon";
import { ContextMenu, contextParts as Menu } from "../../components/menu";
import { ResizeHandle } from "../../components/ResizeHandle";
import { toNexusError } from "../../ipc/client";
import type { Entry, FileSource, Selection, SortKey } from "../../ipc/types";
import { categoryOf, formatDate, formatSize, typeLabel } from "../../lib/format";
import {
  useApi,
  useExplorer,
  useExplorerStore,
  useIndex,
  useOperations,
  useTabs,
} from "../../state/context";
import { describeSource } from "../../state/downloads";
import { coverageOf } from "../../state/searchIndex";
import { SourceDialog } from "../downloads/SourceDialog";
import { markMatches, startAtMatch } from "../search/text";
import { useExcerpts } from "../search/useExcerpts";
import { entryAt, type Layout, pathOf, type ReadyFolder, routeTo } from "../../state/explorer";
import {
  COLUMN,
  COLUMN_WIDTHS,
  type Column,
  ROW_HEIGHT,
  usePreferences,
} from "../../state/preferences";
import { FolderItems, SelectionItems, useShellAction } from "./FileCommands";
import { QuickLook } from "./QuickLook";
import { RenameInput } from "./RenameInput";
import { ViewItems } from "./ViewItems";

const HEADER_HEIGHT = 30;
/** How far the pointer moves before a click becomes a drag. */
const DRAG_DISTANCE = 5;
const FOUND_GRID =
  "grid grid-cols-[minmax(min(150px,var(--column-name)),var(--column-name))_minmax(min(100px,var(--column-folder)),var(--column-folder))_minmax(min(90px,var(--column-modified)),var(--column-modified))_minmax(64px,var(--column-type))_minmax(72px,var(--column-size))_1fr] items-center";
/** Columns shrink before the window scrolls; spare width stays at the end. */
const GRIDS: Record<Layout, string> = {
  folder:
    "grid grid-cols-[minmax(min(150px,var(--column-name)),var(--column-name))_minmax(min(150px,var(--column-modified)),var(--column-modified))_minmax(72px,var(--column-type))_minmax(72px,var(--column-size))_1fr] items-center",
  search: FOUND_GRID,
  duplicates: FOUND_GRID,
  downloads:
    "grid grid-cols-[minmax(min(150px,var(--column-name)),var(--column-name))_minmax(min(100px,var(--column-source)),var(--column-source))_minmax(min(90px,var(--column-modified)),var(--column-modified))_minmax(64px,var(--column-type))_minmax(72px,var(--column-size))_1fr] items-center",
};
const CELL = "min-w-0 truncate px-2 text-meta text-secondary";

interface ColumnInfo {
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

const COLUMNS: Record<Layout, ColumnInfo[]> = {
  folder: COMMON_COLUMNS,
  search: FOUND_COLUMNS,
  duplicates: FOUND_COLUMNS,
  downloads: COMMON_COLUMNS.toSpliced(1, 0, { key: "source", label: "Source" }),
};

/** The engine sorts by what it lists for every folder. */
const sortKeyOf = (column: Column): SortKey | null =>
  column === "folder" || column === "source" ? null : column;

const LABELS: Partial<Record<Layout, string>> = {
  search: "Search results",
  downloads: "Downloads",
  duplicates: "Files with copies",
};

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

function Marked({ name, terms }: { name: string; terms: readonly string[] }) {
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
const Row = memo(function Row(props: RowProps) {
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

function ColumnHeader({ column: { key, label }, onPreview }: HeaderProps) {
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

/** Whether a row is the first copy of a file. */
function startsGroup(folder: ReadyFolder, index: number): boolean {
  const group = entryAt(folder, index)?.group ?? null;
  return index > 0 && group !== null && entryAt(folder, index - 1)?.group !== group;
}

function copy(text: string) {
  void navigator.clipboard.writeText(text);
}

interface EntryMenuProps {
  folder: ReadyFolder;
  entry: Entry;
  onPreview: () => void;
  onSetSource: () => void;
}

function EntryMenu({ folder, entry, onPreview, onSetSource }: EntryMenuProps) {
  const several = useExplorer((s) => s.selection.size > 1);
  const activate = useExplorer((s) => s.activate);
  const openInBackground = useTabs((s) => s.openInBackground);
  const reveal = useExplorer((s) => s.reveal);
  const shell = useShellAction();
  // These act on the clicked item, so they would mislead for a selection.
  const setSource = folder.layout === "downloads" && (
    <>
      <Menu.Item onSelect={onSetSource}>Set source…</Menu.Item>
      <Menu.Separator />
    </>
  );
  if (several) {
    return (
      <>
        {setSource}
        <SelectionItems menu={Menu} />
      </>
    );
  }
  return (
    <>
      <Menu.Item shortcut="Enter" onSelect={() => void activate(entry)}>
        Open
      </Menu.Item>
      {entry.kind !== "directory" && (
        <Menu.Item
          onSelect={() => {
            shell("openWith");
          }}
        >
          Open with…
        </Menu.Item>
      )}
      {entry.kind !== "directory" && (
        <Menu.Item shortcut="Space" onSelect={onPreview}>
          Quick look
        </Menu.Item>
      )}
      {entry.kind === "directory" && (
        <Menu.Item
          shortcut="Ctrl+Enter"
          onSelect={() => {
            openInBackground(routeTo(folder, entry));
          }}
        >
          Open in new tab
        </Menu.Item>
      )}
      {folder.layout !== "folder" && (
        <Menu.Item onSelect={() => void reveal(entry.folder ?? "", entry.name)}>
          Show in folder
        </Menu.Item>
      )}
      {entry.kind === "directory" && !entry.link && <SearchItems path={pathOf(folder, entry)} />}
      <Menu.Separator />
      {setSource}
      <SelectionItems menu={Menu} />
      <Menu.Separator />
      <Menu.Item
        onSelect={() => {
          copy(entry.name);
        }}
      >
        Copy name
      </Menu.Item>
      <Menu.Item
        onSelect={() => {
          copy(pathOf(folder, entry));
        }}
      >
        Copy path
      </Menu.Item>
    </>
  );
}

/** What a folder can do in search. */
function SearchItems({ path }: { path: string }) {
  const search = useExplorer((s) => s.search);
  const notify = useExplorer((s) => s.notify);
  const coverage = useIndex((s) => coverageOf(s.status, path));
  const change = useIndex((s) => s.change);
  const run = (kind: "include" | "exclude") => () => {
    void change({ kind, location: { kind: "path", path } }).then((error) => {
      if (error) notify({ message: error.message });
    });
  };
  return (
    <>
      <Menu.Separator />
      {(coverage === "inside" || coverage === "location") && (
        <Menu.Item onSelect={() => void search("", path)}>Search in this folder</Menu.Item>
      )}
      {coverage === "inside" && (
        <Menu.Item onSelect={run("exclude")}>Leave out of search</Menu.Item>
      )}
      {(coverage === "none" || coverage === "excluded") && (
        <Menu.Item onSelect={run("include")}>Make searchable</Menu.Item>
      )}
    </>
  );
}

export function FolderMenu({ folder }: { folder: ReadyFolder }) {
  const refresh = useExplorer((s) => s.refresh);
  if (folder.layout !== "folder") {
    return (
      <>
        <Menu.Item shortcut="F5" onSelect={() => void refresh()}>
          {folder.search ? "Search again" : "Refresh"}
        </Menu.Item>
        <Menu.Separator />
        <ViewItems menu={Menu} />
      </>
    );
  }
  return (
    <>
      <FolderItems menu={Menu} />
      <SearchItems path={folder.info.path} />
      <Menu.Separator />
      <Menu.Item shortcut="F5" onSelect={() => void refresh()}>
        Refresh
      </Menu.Item>
      <Menu.Item
        onSelect={() => {
          copy(folder.info.path);
        }}
      >
        Copy folder path
      </Menu.Item>
      <Menu.Separator />
      <ViewItems menu={Menu} />
    </>
  );
}

export function FileList({ folder }: { folder: ReadyFolder }) {
  const api = useApi();
  const store = useExplorerStore();
  const rowHeight = ROW_HEIGHT[usePreferences((s) => s.density)];
  const widths = usePreferences((s) => s.columns);
  const view = useExplorer((s) => s.view);
  const selection = useExplorer((s) => s.selection);
  const select = useExplorer((s) => s.select);
  const toggle = useExplorer((s) => s.toggle);
  const selectRange = useExplorer((s) => s.selectRange);
  const activate = useExplorer((s) => s.activate);
  const ensureRange = useExplorer((s) => s.ensureRange);
  const openInBackground = useTabs((s) => s.openInBackground);
  const renamingId = useExplorer((s) => s.renamingId);
  const shell = useShellAction();
  const cut = useOperations((s) => (s.cut?.listingId === folder.listingId ? s.cut.ids : null));
  const scroller = useRef<HTMLDivElement>(null);
  const listId = useId();
  const rowId = (index: number) => `${listId}-${index}`;
  const [menuEntry, setMenuEntry] = useState<Entry | null>(null);
  const [previewing, setPreviewing] = useState(false);
  const [sourcing, setSourcing] = useState<{ selection: Selection; initial: string } | null>(null);
  // Returning to a tab restores its place in the list.
  const [restored] = useState(() => {
    const { viewport } = store.getState();
    return viewport.listingId === folder.listingId
      ? { scrollTop: viewport.scrollTop, active: viewport.active, reveal: viewport.reveal }
      : { scrollTop: 0, active: 0, reveal: false };
  });
  const [active, setActive] = useState(restored.active);
  /** Where a range selected with Shift begins. */
  const anchor = useRef(restored.active);
  /** The held button, and what a click does once it is not a drag. */
  const press = useRef<{ x: number; y: number; finish: () => void } | null>(null);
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
    initialOffset: restored.scrollTop,
  });

  useEffect(() => {
    // Opening a folder removes the focused list; keep the keyboard on it.
    const list = scroller.current;
    if (document.activeElement === document.body && list?.closest("[data-pane=active]")) {
      list.focus();
    }
    if (restored.reveal) virtualizer.scrollToIndex(restored.active);
    store.getState().viewport.reveal = false;
    // Only when the list appears.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    virtualizer.measure();
  }, [virtualizer, rowHeight]);

  const shownView = useRef(view);
  useLayoutEffect(() => {
    if (shownView.current === view) return;
    shownView.current = view;
    anchor.current = 0;
    scroller.current?.scrollTo({ top: 0 });
  }, [view]);

  useEffect(() => {
    Object.assign(store.getState().viewport, { listingId: folder.listingId, active });
  }, [store, folder.listingId, active]);

  const rows = virtualizer.getVirtualItems();
  const first = rows[0]?.index ?? 0;
  const last = rows.at(-1)?.index ?? 0;
  const { pages } = folder;
  const excerpts = useExcerpts(
    folder,
    rows.map((row) => entryAt(folder, row.index)),
  );
  useEffect(() => {
    store.getState().viewport.firstRow = first;
    void ensureRange(first, last);
  }, [store, ensureRange, first, last, pages]);

  /** The row under the pointer, if its entry is loaded. */
  function hit(event: MouseEvent): { index: number; entry: Entry } | null {
    const row = event.target instanceof Element ? event.target.closest("[data-index]") : null;
    if (!row) return null;
    const index = Number(row.getAttribute("data-index"));
    const entry = entryAt(folder, index);
    return entry ? { index, entry } : null;
  }

  function moveTo(index: number, { extend = false, only = false } = {}) {
    const target = Math.max(0, Math.min(folder.total - 1, index));
    setActive(target);
    virtualizer.scrollToIndex(target);
    if (extend) {
      void selectRange(anchor.current, target);
    } else if (!only) {
      anchor.current = target;
      void selectRange(target, target);
    }
  }

  function click(event: MouseEvent, { index, entry }: { index: number; entry: Entry }) {
    setActive(index);
    // The menu applies to the whole selection when it opens on part of it.
    if (event.button === 2 && selection.has(entry.id)) return;
    const at = { x: event.clientX, y: event.clientY };
    if (event.button === 0) press.current = { ...at, finish: () => undefined };
    if (event.shiftKey) {
      void selectRange(anchor.current, index, event.ctrlKey);
      return;
    }
    const finish = () => {
      anchor.current = index;
      if (event.ctrlKey && event.button === 0) toggle(entry.id);
      else select([entry.id]);
    };
    // The user may be about to drag the whole selection.
    if (event.button === 0 && selection.has(entry.id)) press.current = { ...at, finish };
    else finish();
  }

  function drag(event: MouseEvent) {
    const held = press.current;
    if (!held) return;
    if (event.buttons !== 1) {
      press.current = null;
      return;
    }
    if (Math.hypot(event.clientX - held.x, event.clientY - held.y) < DRAG_DISTANCE) return;
    press.current = null;
    const entryIds = [...store.getState().selection];
    if (entryIds.length === 0) return;
    api.dragEntries({ listingId: folder.listingId, entryIds }).catch((error: unknown) => {
      store.getState().notify({ message: toNexusError(error).message });
    });
  }

  /** The Menu key and Shift+F10 open the menu next to the selected row. */
  function openMenuFromKeyboard() {
    const row = selection.size === 0 ? null : document.getElementById(rowId(active));
    const box = (row ?? scroller.current)?.getBoundingClientRect();
    (row ?? scroller.current)?.dispatchEvent(
      new globalThis.MouseEvent("contextmenu", {
        bubbles: true,
        cancelable: true,
        clientX: (box?.left ?? 0) + 32,
        clientY: row ? (box?.bottom ?? 0) : (box?.top ?? 0) + HEADER_HEIGHT,
      }),
    );
  }

  function onKeyDown(event: KeyboardEvent) {
    if (event.target === event.currentTarget && event.altKey && event.key === "Enter") {
      event.preventDefault();
      if (selection.size > 0) shell("properties");
      return;
    }
    if (event.target !== event.currentTarget || event.altKey) return;
    if (event.key === "ContextMenu" || (event.shiftKey && event.key === "F10")) {
      event.preventDefault();
      openMenuFromKeyboard();
      return;
    }
    if (event.key === "Enter") {
      const entry = entryAt(folder, active);
      if (!entry || !selection.has(entry.id)) return;
      if (!event.ctrlKey) void activate(entry);
      else if (entry.kind === "directory") openInBackground(routeTo(folder, entry));
      return;
    }
    if (event.key === "Escape") {
      select([]);
      return;
    }
    if (event.ctrlKey && event.key.toLowerCase() === "a") {
      event.preventDefault();
      void selectRange(0, folder.total - 1);
      return;
    }
    if (event.key === " ") {
      event.preventDefault();
      const entry = entryAt(folder, active);
      if (!entry || event.repeat) return;
      if (event.ctrlKey) {
        anchor.current = active;
        toggle(entry.id);
      } else {
        if (!selection.has(entry.id)) moveTo(active);
        setPreviewing(true);
      }
      return;
    }
    const pageRows = Math.max(
      1,
      Math.floor(((scroller.current?.clientHeight ?? 0) - HEADER_HEIGHT) / rowHeight) - 1,
    );
    // The first arrow press selects the current row instead of skipping it.
    const step = selection.size === 0 && !event.ctrlKey ? 0 : 1;
    const targets: Partial<Record<string, number>> = {
      ArrowDown: active + step,
      ArrowUp: active - step,
      PageDown: active + pageRows,
      PageUp: active - pageRows,
      Home: 0,
      End: folder.total - 1,
    };
    const target = targets[event.key];
    if (target === undefined) return;
    event.preventDefault();
    // With Ctrl only the cursor moves; Ctrl+Space then adds single items.
    moveTo(target, { extend: event.shiftKey, only: event.ctrlKey });
  }

  useEffect(() => {
    const list = scroller.current;
    if (!previewing && !sourcing) return;
    // The list can't take the focus before the dialog is gone.
    return () => {
      list?.focus();
    };
  }, [previewing, sourcing]);

  const terms = folder.search?.terms ?? null;
  const { layout } = folder;
  const columns = COLUMNS[layout];
  const columnStyle = Object.fromEntries(
    columns.map(({ key }) => [`--column-${key}`, `${widths[key]}px`]),
  ) as CSSProperties;

  const list = (
    <ContextMenu
      trigger={
        <div
          ref={scroller}
          data-spot="files"
          role="grid"
          aria-label={LABELS[layout] ?? `Files in ${folder.info.name}`}
          aria-rowcount={folder.total + 1}
          aria-colcount={columns.length}
          aria-multiselectable
          aria-activedescendant={active >= first && active <= last ? rowId(active) : undefined}
          tabIndex={0}
          onKeyDown={onKeyDown}
          onMouseDown={(event) => {
            if (event.target instanceof HTMLInputElement) return;
            const target = hit(event);
            if (event.button === 1 && target) event.preventDefault();
            if (event.button !== 1 && target) {
              click(event, target);
              // Shift would otherwise mark text across the window.
              if (event.shiftKey) {
                event.preventDefault();
                event.currentTarget.focus();
              }
            } else if (event.target === event.currentTarget) {
              select([]);
            }
          }}
          onMouseMove={drag}
          onMouseUp={() => {
            press.current?.finish();
            press.current = null;
          }}
          onDoubleClick={(event) => {
            const target = hit(event);
            if (event.target instanceof HTMLInputElement) return;
            if (target && !event.ctrlKey && !event.shiftKey) void activate(target.entry);
          }}
          onAuxClick={(event) => {
            const target = event.button === 1 ? hit(event) : null;
            if (target?.entry.kind === "directory") {
              openInBackground(routeTo(folder, target.entry));
            }
          }}
          onContextMenu={(event) => {
            setMenuEntry(hit(event)?.entry ?? null);
          }}
          onScroll={(event) => {
            store.getState().viewport.scrollTop = event.currentTarget.scrollTop;
          }}
          className="group/list min-h-0 flex-1 overflow-auto pb-2 focus-visible:outline-none"
          style={columnStyle}
        >
          <div
            role="row"
            aria-rowindex={1}
            className={`sticky top-0 z-10 h-[30px] border-b border-border bg-surface px-2 ${GRIDS[layout]}`}
          >
            {columns.map((column) => (
              <ColumnHeader
                key={column.key}
                column={column}
                onPreview={(width) => {
                  scroller.current?.style.setProperty(`--column-${column.key}`, `${width}px`);
                }}
              />
            ))}
          </div>
          <div role="rowgroup" className="relative" style={{ height: virtualizer.getTotalSize() }}>
            {rows.map((row) => {
              const entry = entryAt(folder, row.index);
              return (
                <Row
                  key={row.key}
                  id={rowId(row.index)}
                  index={row.index}
                  entry={entry}
                  top={row.start - HEADER_HEIGHT}
                  height={rowHeight}
                  selected={entry !== undefined && selection.has(entry.id)}
                  active={row.index === active}
                  cut={entry !== undefined && (cut?.has(entry.id) ?? false)}
                  layout={layout}
                  terms={terms}
                  excerpt={entry && excerpts.get(entry.id)}
                  divided={startsGroup(folder, row.index)}
                  drop={entry?.kind === "directory" ? pathOf(folder, entry) : undefined}
                  renaming={entry !== undefined && entry.id === renamingId}
                />
              );
            })}
          </div>
        </div>
      }
    >
      {menuEntry ? (
        <EntryMenu
          folder={folder}
          entry={menuEntry}
          onPreview={() => {
            setPreviewing(true);
          }}
          onSetSource={() => {
            setSourcing({
              selection: { listingId: folder.listingId, entryIds: [...selection] },
              initial: menuEntry.source?.label ?? "",
            });
          }}
        />
      ) : (
        <FolderMenu folder={folder} />
      )}
    </ContextMenu>
  );
  const closePreview = () => {
    setPreviewing(false);
  };
  return (
    <>
      {list}
      {sourcing && (
        <SourceDialog
          {...sourcing}
          close={() => {
            setSourcing(null);
          }}
        />
      )}
      {previewing && (
        <QuickLook
          listingId={folder.listingId}
          entry={entryAt(folder, active)}
          onMove={(step) => {
            moveTo(active + step);
          }}
          onOpen={(entry) => {
            closePreview();
            void activate(entry);
          }}
          onClose={closePreview}
        />
      )}
    </>
  );
}
