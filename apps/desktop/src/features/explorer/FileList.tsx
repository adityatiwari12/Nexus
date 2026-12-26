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
import {
  useApi,
  useExplorer,
  useExplorerStore,
  useOperations,
  useTabs,
} from "../../state/context";
import { entryAt, type Layout, pathOf, type ReadyFolder, routeTo } from "../../state/explorer";
import { ROW_HEIGHT, usePreferences } from "../../state/preferences";
import { SourceDialog } from "../downloads/SourceDialog";
import { useExcerpts } from "../search/useExcerpts";
import { EntryMenu, FolderMenu } from "./EntryMenu";
import { useShellAction } from "./FileCommands";
import { COLUMNS, ColumnHeader, GRIDS, Row } from "./FileRow";
import { QuickLook } from "./QuickLook";

const HEADER_HEIGHT = 30;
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
