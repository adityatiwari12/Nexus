import { ChartPie, Copy, House, Inbox, type LucideIcon, Plus, Search, X } from "lucide-react";
import { type KeyboardEvent, useEffect, useRef, useState } from "react";
import { useStore } from "zustand";
import { FileIcon } from "../../components/FileIcon";
import { IconButton } from "../../components/IconButton";
import { Mark } from "../../components/Mark";
import type { WindowApi } from "../../ipc/window";
import { useTabs } from "../../state/context";
import { sourceName } from "../../state/downloads";
import { type ExplorerState, lastName, type Route } from "../../state/explorer";
import type { Tab } from "../../state/tabs";

const ICONS: Record<Route["kind"], LucideIcon> = {
  home: House,
  folder: House,
  search: Search,
  downloads: Inbox,
  storage: ChartPie,
  duplicates: Copy,
};

function titleOf({ history, folder }: ExplorerState): string {
  const route = history.entries[history.index];
  if (route?.kind === "search") return route.text.trim() || "Search";
  if (route?.kind === "downloads") return route.source === null ? "Sources" : sourceName(route.source);
  if (route?.kind === "storage") return route.path === null ? "Storage" : lastName(route.path);
  if (route?.kind === "duplicates") return "Duplicates";
  if (route?.kind !== "folder") return "Home";
  if (folder?.status === "ready") return folder.info.name;
  return lastName(route.path);
}

function TabButton({ tab, active, onClose }: { tab: Tab; active: boolean; onClose: () => void }) {
  const title = useStore(tab.explorer, titleOf);
  const kind = useStore(tab.explorer, ({ history }) => history.entries[history.index]?.kind);
  const Icon = ICONS[kind ?? "home"];
  const activate = useTabs((s) => s.activate);
  const element = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (active) element.current?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }, [active]);

  return (
    <div
      ref={element}
      role="presentation"
      data-tab={tab.id}
      onMouseDown={(event) => {
        // Middle button would otherwise start autoscroll.
        if (event.button === 1) event.preventDefault();
      }}
      onAuxClick={(event) => {
        if (event.button === 1) onClose();
      }}
      className={`group/tab relative flex h-7 max-w-52 min-w-20 shrink items-center rounded-control ${
        active ? "bg-surface text-primary" : "text-secondary hover:bg-hover-frame"
      }`}
    >
      <button
        type="button"
        role="tab"
        aria-selected={active}
        aria-controls="tab-content"
        aria-keyshortcuts="Delete"
        tabIndex={active ? 0 : -1}
        title={title}
        onClick={() => {
          activate(tab.id);
        }}
        className="flex h-full min-w-0 flex-1 items-center gap-2 rounded-control pr-7 pl-2.5"
      >
        {kind === "folder" ? (
          <FileIcon category="folder" size={14} />
        ) : (
          <Icon size={14} strokeWidth={1.75} aria-hidden className="shrink-0" />
        )}
        <span className="truncate">{title}</span>
      </button>
      {/* A list of tabs may hold only tabs: the keyboard and screen readers close with Delete. */}
      <button
        type="button"
        aria-hidden
        title="Close tab (Ctrl+W)"
        tabIndex={-1}
        onClick={onClose}
        className={`absolute right-1 grid size-5 place-items-center rounded-row hover:bg-pressed ${
          active ? "" : "opacity-0 group-hover/tab:opacity-100"
        }`}
      >
        <X size={12} strokeWidth={2} aria-hidden />
      </button>
    </div>
  );
}

const CONTROL = "grid h-full w-[46px] place-items-center text-primary hover:bg-hover-frame";

function WindowControls({ host }: { host: WindowApi }) {
  const [maximized, setMaximized] = useState(false);
  useEffect(() => {
    const update = () => {
      host.isMaximized().then(setMaximized, () => undefined);
    };
    update();
    window.addEventListener("resize", update);
    return () => {
      window.removeEventListener("resize", update);
    };
  }, [host]);

  const glyph = (path: string) => (
    <svg width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor" aria-hidden>
      <path d={path} />
    </svg>
  );
  return (
    <div className="flex h-full shrink-0">
      <button
        type="button"
        aria-label="Minimize"
        tabIndex={-1}
        onClick={() => void host.minimize()}
        className={CONTROL}
      >
        {glyph("M0 5.5h10")}
      </button>
      <button
        type="button"
        aria-label={maximized ? "Restore" : "Maximize"}
        tabIndex={-1}
        onClick={() => void host.toggleMaximize()}
        className={CONTROL}
      >
        {glyph(maximized ? "M.5 2.5h7v7h-7ZM2.5 2.5v-2h7v7h-2" : "M.5.5h9v9h-9Z")}
      </button>
      <button
        type="button"
        aria-label="Close"
        tabIndex={-1}
        onClick={() => void host.close()}
        className={`${CONTROL} hover:bg-danger-solid hover:text-accent-solid-text`}
      >
        {glyph("M.5.5l9 9M9.5.5l-9 9")}
      </button>
    </div>
  );
}

interface Props {
  host: WindowApi;
  closeTab: (id: number) => void;
  /** Lines the first tab up with the content below it. */
  inset: number;
}

export function TitleBar({ host, closeTab, inset }: Props) {
  const tabs = useTabs((s) => s.tabs);
  const activeId = useTabs((s) => s.activeId);
  const open = useTabs((s) => s.open);
  const activate = useTabs((s) => s.activate);

  function onKeyDown(event: KeyboardEvent<HTMLDivElement>) {
    if (event.altKey || event.ctrlKey) return;
    const index = tabs.findIndex((tab) => tab.id === activeId);
    if (event.key === "Delete") {
      closeTab(activeId);
      return;
    }
    const target = { ArrowLeft: index - 1, ArrowRight: index + 1, Home: 0, End: tabs.length - 1 }[
      event.key
    ];
    const tab = target === undefined ? undefined : tabs[target];
    if (!tab) return;
    event.preventDefault();
    activate(tab.id);
    event.currentTarget.querySelectorAll<HTMLElement>("[role=tab]")[tabs.indexOf(tab)]?.focus();
  }

  return (
    <header
      data-tauri-drag-region
      onContextMenu={(event) => {
        event.preventDefault();
        void host.showMenu(true);
      }}
      className="flex h-(--titlebar-height) shrink-0 items-center"
    >
      <div
        data-tauri-drag-region
        className="flex h-full shrink-0 items-center gap-2 pl-4 text-accent"
        style={{ width: inset }}
      >
        <span className="pointer-events-none">
          <Mark />
        </span>
        {inset > 100 && (
          <span className="pointer-events-none font-display text-[13px] font-semibold text-primary">
            Nexus
          </span>
        )}
      </div>
      <div
        role="tablist"
        aria-label="Open folders"
        onKeyDown={onKeyDown}
        className="no-scrollbar flex min-w-0 items-center gap-1 overflow-x-auto"
      >
        {tabs.map((tab) => (
          <TabButton
            key={tab.id}
            tab={tab}
            active={tab.id === activeId}
            onClose={() => {
              closeTab(tab.id);
            }}
          />
        ))}
      </div>
      <IconButton
        icon={Plus}
        label="New tab"
        shortcut="Ctrl+T"
        onClick={open}
        className="ml-1 enabled:hover:bg-hover-frame"
      />
      <div data-tauri-drag-region className="h-full min-w-8 flex-1" />
      <WindowControls host={host} />
    </header>
  );
}
