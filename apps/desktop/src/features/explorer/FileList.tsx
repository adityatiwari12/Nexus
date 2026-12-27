import { useVirtualizer } from "@tanstack/react-virtual";
import {
  type CSSProperties,
  type KeyboardEvent,
  type MouseEvent,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { ContextMenu } from "../../components/menu";
import { toNexusError } from "../../ipc/client";
import type { Entry, Selection } from "../../ipc/types";
import { categoryOf } from "../../lib/format";
import {
  useApi,
  useExplorer,
  useExplorerStore,
  useOperations,
  useTabs,
} from "../../state/context";
import { useDrag } from "../../state/drag";
import {
  entryAt,
  type Layout,
  pathOf,
  type ReadyFolder,
  routeTo,
  viewKeyOf,
} from "../../state/explorer";
import { ROW_HEIGHT, usePreferences, type ViewMode, viewModeOf } from "../../state/preferences";
import { SourceDialog } from "../downloads/SourceDialog";
import { useExcerpts } from "../search/useExcerpts";
import { EntryMenu, FolderMenu } from "./EntryMenu";
import { useShellAction } from "./FileCommands";
import { COLUMNS, ColumnHeader, GRIDS, Row } from "./FileRow";
import { FileTile } from "./FileTile";
import { QuickLook } from "./QuickLook";
import { thumbnailKey, useThumbnails } from "./useThumbnails";
import { arrowTarget, TILE_INSET, TILES, tilesPerLine } from "./tiles";

const HEADER_HEIGHT = 30;
const NO_ENTRIES: readonly undefined[] = [];
/** How far the pointer moves before a click becomes a drag. */
const DRAG_DISTANCE = 5;

const LABELS: Partial<Record<Layout, string>> = {
  search: "Search results",
  downloads: "Downloads",
  duplicates: "Files with copies",
};

/** Whether a row is the first copy of a file. */
function startsGroup(folder: ReadyFolder, index: number): boolean {
  const group = entryAt(folder, index)?.group ?? null;
  return index > 0 && group !== null && entryAt(folder, index - 1)?.group !== group;
}

export function FileList({ folder }: { folder: ReadyFolder }) {
  const mode = usePreferences((s) => viewModeOf(s, viewKeyOf(folder)));
  // Nothing in one view is of use in another, except the place in the list.
  return <Files key={mode} folder={folder} mode={mode} />;
}

function Files({ folder, mode }: { folder: ReadyFolder; mode: ViewMode }) {
  const api = useApi();
  const store = useExplorerStore();
  const tile = mode === "details" ? null : TILES[mode];
  const density = usePreferences((s) => s.density);
  const lineHeight = tile?.height ?? ROW_HEIGHT[density];
  const headerHeight = tile ? 0 : HEADER_HEIGHT;
  const [width, setWidth] = useState<number | null>(null);
  /** Items next to each other. */
  const perLine = tile && width !== null ? tilesPerLine(width, tile) : 1;
  const lineOf = (index: number) => Math.floor(index / perLine);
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
  const dragged = useDrag((s) => (s.own?.listingId === folder.listingId ? s.own.ids : null));
  const scroller = useRef<HTMLDivElement>(null);
  const listId = useId();
  const rowId = (index: number) => `${listId}-${index}`;
  const [menuEntry, setMenuEntry] = useState<Entry | null>(null);
  const previewing = useExplorer((s) => s.previewing);
  const setPreviewing = useExplorer((s) => s.setPreviewing);
  const [sourcing, setSourcing] = useState<{ selection: Selection; initial: string } | null>(null);
  // Returning to a tab restores its place in the list.
  const [restored] = useState(() => {
    const { viewport } = store.getState();
    const { listingId, scrollTop, active, reveal, visible } = viewport;
    if (listingId !== folder.listingId) {
      return { scrollTop: 0, active: 0, reveal: false, item: null };
    }
    if (viewport.mode === null || viewport.mode === mode) {
      return { scrollTop, active, reveal, item: null };
    }
    const inView = active >= visible[0] && active <= visible[1];
    return { scrollTop: 0, active, reveal: reveal || inView, item: visible[0] };
  });
  const [active, setActive] = useState(restored.active);
  /** Where a range selected with Shift begins. */
  const anchor = useRef(restored.active);
  /** The held button, and what a click does once it is not a drag. */
  const press = useRef<{ x: number; y: number; entry: Entry; finish: () => void } | null>(null);
  const [activeView, setActiveView] = useState(view);

  // Row positions change with the view, so the keyboard cursor starts over.
  if (activeView !== view) {
    setActiveView(view);
    setActive(0);
  }

  // eslint-disable-next-line react-hooks/incompatible-library -- compiler is not used
  const virtualizer = useVirtualizer({
    count: Math.ceil(folder.total / perLine),
    getScrollElement: () => scroller.current,
    estimateSize: () => lineHeight,
    overscan: tile ? 2 : 10,
    paddingStart: tile ? TILE_INSET : 0,
    scrollPaddingStart: headerHeight,
    scrollMargin: headerHeight,
    initialOffset: restored.scrollTop,
  });

  useEffect(() => {
    // Opening a folder removes the focused list; keep the keyboard on it.
    const list = scroller.current;
    if (document.activeElement === document.body && list?.closest("[data-pane=active]")) {
      list.focus();
    }
    store.getState().viewport.reveal = false;
    // Only when the list appears.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    virtualizer.measure();
  }, [virtualizer, lineHeight]);

  const inTiles = tile !== null;
  useLayoutEffect(() => {
    const element = scroller.current;
    if (!element || !inTiles) return;
    const measure = () => {
      setWidth(element.clientWidth);
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => {
      observer.disconnect();
    };
  }, [inTiles]);

  /** How many tiles were in a line, or 0 before the first layout. */
  const laidOut = useRef(0);
  const measured = !inTiles || width !== null;
  useLayoutEffect(() => {
    const element = scroller.current;
    if (!element || !measured || laidOut.current === perLine) return;
    const first = laidOut.current === 0;
    laidOut.current = perLine;
    // The same items stay in view when a line holds more or fewer.
    const item = first ? restored.item : store.getState().viewport.visible[0];
    if (item !== null) element.scrollTop = Math.floor(item / perLine) * lineHeight;
    if (first && restored.reveal) {
      virtualizer.scrollToIndex(Math.floor(restored.active / perLine));
    }
  }, [store, virtualizer, restored, measured, perLine, lineHeight]);

  const shownView = useRef(view);
  useLayoutEffect(() => {
    if (shownView.current === view) return;
    shownView.current = view;
    anchor.current = 0;
    scroller.current?.scrollTo({ top: 0 });
  }, [view]);

  useEffect(() => {
    Object.assign(store.getState().viewport, { listingId: folder.listingId, active, mode });
  }, [store, folder.listingId, active, mode]);

  const lines = virtualizer.getVirtualItems();
  const itemsIn = (line: number) =>
    Array.from(
      { length: Math.min(perLine, folder.total - line * perLine) },
      (_, column) => line * perLine + column,
    );
  const lastItem = Math.max(0, folder.total - 1);
  const first = Math.min(lastItem, (lines[0]?.index ?? 0) * perLine);
  const last = Math.min(lastItem, ((lines.at(-1)?.index ?? 0) + 1) * perLine - 1);
  const firstInView = Math.min(lastItem, (virtualizer.range?.startIndex ?? 0) * perLine);
  const lastInView = Math.min(lastItem, ((virtualizer.range?.endIndex ?? 0) + 1) * perLine - 1);
  const { pages } = folder;
  const excerpts = useExcerpts(
    folder,
    // Tiles have no room for a passage.
    tile ? NO_ENTRIES : lines.map((line) => entryAt(folder, line.index)),
  );
  // Small icons have no room for a picture. Before the width is known, it is
  // not clear which files are on the screen.
  const pictures = tile && mode !== "small" && width !== null;
  const pixels = pictures ? Math.ceil(tile.image * devicePixelRatio) : 0;
  useThumbnails(folder, firstInView, lastInView, pixels);
  useEffect(() => {
    Object.assign(store.getState().viewport, {
      firstRow: first,
      visible: [firstInView, lastInView],
    });
    void ensureRange(first, last);
  }, [store, ensureRange, first, last, firstInView, lastInView, pages]);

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
    virtualizer.scrollToIndex(lineOf(target));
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
    const at = { x: event.clientX, y: event.clientY, entry };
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
    const { listingId } = folder;
    const { begin, end } = useDrag.getState();
    const { name } = held.entry;
    begin({ listingId, ids: new Set(entryIds), name, category: categoryOf(held.entry) });
    api
      .dragEntries({ listingId, entryIds })
      .catch((error: unknown) => {
        store.getState().notify({ message: toNexusError(error).message });
      })
      .finally(end);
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
        clientY: row ? (box?.bottom ?? 0) : (box?.top ?? 0) + headerHeight,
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
    const pageLines = Math.max(
      1,
      Math.floor(((scroller.current?.clientHeight ?? 0) - headerHeight) / lineHeight) - 1,
    );
    // The first arrow press selects the current row instead of skipping it.
    const step = selection.size === 0 && !event.ctrlKey ? 0 : 1;
    const targets: Partial<Record<string, number>> = {
      ArrowDown: active + step,
      ArrowUp: active - step,
      PageDown: active + pageLines * perLine,
      PageUp: active - pageLines * perLine,
      Home: 0,
      End: folder.total - 1,
    };
    const arrow = tile && arrowTarget(event.key, active, folder.total, perLine);
    const target = typeof arrow === "number" ? (step ? arrow : active) : targets[event.key];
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

  /** What rows and tiles have in common. */
  const itemProps = (index: number) => {
    const entry = entryAt(folder, index);
    return {
      id: rowId(index),
      index,
      entry,
      selected: entry !== undefined && selection.has(entry.id),
      active: index === active,
      cut: entry !== undefined && ((cut?.has(entry.id) ?? false) || (dragged?.has(entry.id) ?? false)),
      terms,
      divided: startsGroup(folder, index),
      drop: entry?.kind === "directory" ? pathOf(folder, entry) : undefined,
      renaming: entry !== undefined && entry.id === renamingId,
    };
  };
  const excerptOf = (index: number) => {
    const entry = entryAt(folder, index);
    return entry && excerpts.get(entry.id);
  };

  const list = (
    <ContextMenu
      trigger={
        <div
          ref={scroller}
          data-spot="files"
          role="grid"
          aria-label={LABELS[layout] ?? `Files in ${folder.info.name}`}
          aria-rowcount={tile ? Math.ceil(folder.total / perLine) : folder.total + 1}
          aria-colcount={tile ? perLine : columns.length}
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
            } else if (
              event.target === event.currentTarget ||
              // The space between tiles.
              (tile && event.target instanceof Element && !event.target.closest("[data-index]"))
            ) {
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
          {!tile && (
            <div
              role="row"
              aria-rowindex={1}
              className={`sticky top-0 z-10 h-[30px] border-b border-border bg-surface px-2 ${GRIDS[layout]}`}
            >
              {columns.map((column) => (
                <ColumnHeader
                  key={column.key}
                  column={column}
                  onPreview={(size) => {
                    scroller.current?.style.setProperty(`--column-${column.key}`, `${size}px`);
                  }}
                />
              ))}
            </div>
          )}
          <div role="rowgroup" className="relative" style={{ height: virtualizer.getTotalSize() }}>
            {lines.map((line) =>
              mode === "details" ? (
                <Row
                  key={line.key}
                  {...itemProps(line.index)}
                  top={line.start - HEADER_HEIGHT}
                  height={lineHeight}
                  layout={layout}
                  excerpt={excerptOf(line.index)}
                />
              ) : (
                <div
                  key={line.key}
                  role="row"
                  aria-rowindex={line.index + 1}
                  className="absolute inset-x-2 grid"
                  style={{
                    top: line.start,
                    height: lineHeight,
                    gridTemplateColumns: `repeat(${perLine}, minmax(0, 1fr))`,
                  }}
                >
                  {itemsIn(line.index).map((index, column) => (
                    <FileTile
                      key={index}
                      {...itemProps(index)}
                      column={column}
                      mode={mode}
                      picture={thumbnailKey(folder, entryAt(folder, index), pixels)}
                    />
                  ))}
                </div>
              ),
            )}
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
