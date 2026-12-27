import {
  ArrowLeft,
  ArrowRight,
  ArrowUp,
  ChevronRight,
  ClipboardPaste,
  Columns2,
  Copy,
  Eye,
  FolderPlus,
  ListFilter,
  PanelLeft,
  PencilLine,
  RotateCw,
  Scissors,
  Search,
  SlidersHorizontal,
  Trash2,
  X,
} from "lucide-react";
import { Fragment, useEffect, useLayoutEffect, useRef } from "react";
import { DropdownMenu, dropdownParts } from "../../components/menu";
import { IconButton } from "../../components/IconButton";
import {
  useDownloads,
  useExplorer,
  useExplorerStore,
  useOperations,
  useTabs,
} from "../../state/context";
import { lastName, parentPath } from "../../state/explorer";
import { usePreferences } from "../../state/preferences";
import { ViewItems } from "../explorer/ViewItems";
import { ViewModeButton } from "../explorer/ViewModes";
import { openSearch } from "../search/focus";
import { SearchBar } from "../search/SearchBar";
import { focusFileList } from "../explorer/focus";

interface Props {
  /** This is one of two sides. */
  split: boolean;
  editing: boolean;
  setEditing: (editing: boolean) => void;
  canToggleSidebar: boolean;
}

function AddressInput({ path, close }: { path: string; close: () => void }) {
  const navigate = useExplorer((s) => s.navigate);
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => {
    input.current?.focus();
    input.current?.select();
  }, []);
  return (
    <form
      className="min-w-0 flex-1"
      onSubmit={(event) => {
        event.preventDefault();
        const value = input.current?.value.trim() ?? "";
        close();
        if (value) void navigate(value);
      }}
    >
      <input
        ref={input}
        aria-label="Folder path"
        defaultValue={path}
        placeholder="C:\Users"
        spellCheck={false}
        autoComplete="off"
        onBlur={close}
        onKeyDown={(event) => {
          if (event.key === "Escape") close();
        }}
        className="h-7 w-full rounded-control bg-field px-2.5 select-text"
      />
    </form>
  );
}

function Breadcrumbs({ edit }: { edit: () => void }) {
  const route = useExplorer((s) => s.history.entries[s.history.index]);
  const folder = useExplorer((s) => s.folder);
  const navigate = useExplorer((s) => s.navigate);
  const segments =
    folder?.status === "ready" && folder.layout === "folder" ? folder.info.segments : null;
  const trail = useRef<HTMLElement>(null);

  // When the path does not fit, the current folder matters more than the root.
  useLayoutEffect(() => {
    const element = trail.current;
    if (!element) return;
    const showEnd = () => {
      element.scrollLeft = element.scrollWidth;
      element.toggleAttribute("data-clipped", element.scrollLeft > 0);
    };
    showEnd();
    const observer = new ResizeObserver(showEnd);
    observer.observe(element);
    return () => {
      observer.disconnect();
    };
  }, [segments]);

  return (
    <div className="flex h-7 min-w-0 flex-1 items-center">
      <nav
        ref={trail}
        aria-label="Address"
        onScroll={(event) => {
          event.currentTarget.toggleAttribute("data-clipped", event.currentTarget.scrollLeft > 0);
        }}
        className="no-scrollbar fade-clipped flex min-w-0 shrink items-center overflow-x-auto"
      >
        {segments ? (
          segments.map((segment, i) => {
            const last = i === segments.length - 1;
            return (
              <Fragment key={segment.path}>
                {i > 0 && <ChevronRight size={12} aria-hidden className="shrink-0 text-muted" />}
                <button
                  type="button"
                  title={segment.path}
                  data-drop={segment.path}
                  aria-current={last ? "location" : undefined}
                  onClick={() => void navigate(segment.path)}
                  className={`h-7 max-w-60 shrink-0 truncate rounded-control px-1.5 hover:bg-hover ${
                    last ? "font-semibold text-primary" : "text-secondary hover:text-primary"
                  }`}
                >
                  {segment.label}
                </button>
              </Fragment>
            );
          })
        ) : (
          <span className="truncate px-1.5 font-semibold">
            {route?.kind === "folder" && lastName(route.path)}
            {route?.kind === "downloads" && "Sources"}
            {route?.kind === "storage" && "Storage"}
            {route?.kind === "duplicates" && "Duplicates"}
          </span>
        )}
      </nav>
      {/* The empty rest of the bar edits the path, as in other browsers. */}
      <button
        type="button"
        aria-label={route?.kind === "home" ? undefined : "Edit path"}
        title="Edit path (Ctrl+L)"
        onClick={edit}
        className="h-7 min-w-6 flex-1 cursor-text rounded-control px-1.5 text-left text-muted"
      >
        {route?.kind === "home" && "Go to a folder path"}
      </button>
    </div>
  );
}

function FolderFilter() {
  const filter = useExplorer((s) => s.view.filter);
  const setFilter = useExplorer((s) => s.setFilter);
  return (
    <div className="relative w-52 shrink @max-[600px]:w-28">
      <ListFilter
        size={14}
        strokeWidth={1.75}
        aria-hidden
        className="absolute top-[7px] left-2.5 text-muted"
      />
      <input
        data-spot="filter"
        type="text"
        role="searchbox"
        aria-label="Filter this folder"
        title="Show only items here whose name contains this text (Ctrl+F)"
        placeholder="Filter"
        spellCheck={false}
        autoComplete="off"
        maxLength={255}
        value={filter}
        onChange={(event) => void setFilter(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === "Escape") {
            if (filter) void setFilter("");
            else focusFileList();
          } else if (event.key === "ArrowDown" || event.key === "Enter") {
            event.preventDefault();
            focusFileList();
          }
        }}
        className="h-7 w-full rounded-control bg-field pr-7 pl-8 select-text placeholder:text-muted"
      />
      {filter && (
        <button
          type="button"
          aria-label="Clear filter"
          onClick={() => void setFilter("")}
          className="absolute top-1 right-1 grid size-5 place-items-center rounded-row text-secondary hover:bg-pressed"
        >
          <X size={12} strokeWidth={2} aria-hidden />
        </button>
      )}
    </div>
  );
}

/** Hidden in narrow windows, where the context menu has the same commands. */
function FileCommands() {
  const count = useExplorer((s) => s.selection.size);
  const only = useExplorer((s) => (s.selection.size === 1 ? [...s.selection][0] : undefined));
  const startRename = useExplorer((s) => s.startRename);
  const canPaste = useOperations((s) => s.clipboard !== null);
  const inFolder = useExplorer(
    (s) => s.folder?.status === "ready" && s.folder.layout === "folder",
  );
  const createFolder = useOperations((s) => s.createFolder);
  const copy = useOperations((s) => s.copy);
  const paste = useOperations((s) => s.paste);
  const remove = useOperations((s) => s.remove);
  const setPreviewing = useExplorer((s) => s.setPreviewing);
  const none = count === 0;
  return (
    <div className="mr-2 flex shrink-0 items-center gap-0.5 @max-[760px]:hidden">
      <IconButton
        icon={Eye}
        label="Quick look"
        shortcut="Space"
        disabled={only === undefined}
        onClick={() => {
          setPreviewing(true);
        }}
      />
      {inFolder && (
        <IconButton
          icon={FolderPlus}
          label="New folder"
          shortcut="Ctrl+Shift+N"
          onClick={() => void createFolder()}
        />
      )}
      <IconButton
        icon={Scissors}
        label="Cut"
        shortcut="Ctrl+X"
        disabled={none}
        onClick={() => void copy(true)}
      />
      <IconButton
        icon={Copy}
        label="Copy"
        shortcut="Ctrl+C"
        disabled={none}
        onClick={() => void copy(false)}
      />
      {inFolder && (
        <IconButton
          icon={ClipboardPaste}
          label="Paste"
          shortcut="Ctrl+V"
          disabled={!canPaste}
          onClick={() => void paste()}
        />
      )}
      <IconButton
        icon={PencilLine}
        label="Rename"
        shortcut="F2"
        disabled={only === undefined}
        onClick={() => {
          startRename(only ?? null);
        }}
      />
      <IconButton
        icon={Trash2}
        label="Move to Recycle Bin"
        shortcut="Delete"
        disabled={none}
        onClick={() => void remove(false)}
      />
    </div>
  );
}

export function Toolbar({ split, editing, setEditing, canToggleSidebar }: Props) {
  const history = useExplorer((s) => s.history);
  const canGoUp = useExplorer((s) => parentPath(s.folder) !== null);
  const back = useExplorer((s) => s.back);
  const forward = useExplorer((s) => s.forward);
  const up = useExplorer((s) => s.up);
  const refresh = useExplorer((s) => s.refresh);
  const toggleSplit = useTabs((s) => s.toggleSplit);
  const closePane = useTabs((s) => s.closePane);
  const toggleSidebar = usePreferences((s) => s.toggleSidebar);
  const route = history.entries[history.index];
  const inFolder = route?.kind === "folder";
  const results = useExplorer((s) => s.folder?.status === "ready" && s.folder.total > 0);
  const explorer = useExplorerStore();
  const failed = useExplorer((s) => s.folder?.status === "error");
  const following = useDownloads((s) => s.status?.enabled ?? false);
  const showsDownloads = route?.kind === "downloads" && following;

  return (
    <div
      role="toolbar"
      aria-label="Navigation"
      className="flex h-(--toolbar-height) shrink-0 items-center gap-0.5 border-b border-border px-2"
    >
      {canToggleSidebar && (
        <IconButton icon={PanelLeft} label="Toggle sidebar" shortcut="Ctrl+B" onClick={toggleSidebar} />
      )}
      <IconButton
        icon={ArrowLeft}
        label="Back"
        shortcut="Alt+Left"
        disabled={history.index === 0}
        onClick={() => void back()}
      />
      <IconButton
        icon={ArrowRight}
        label="Forward"
        shortcut="Alt+Right"
        disabled={history.index === history.entries.length - 1}
        onClick={() => void forward()}
      />
      <IconButton
        icon={ArrowUp}
        label="Up one level"
        shortcut="Alt+Up"
        disabled={!canGoUp}
        onClick={() => void up()}
      />
      <div className="mx-1.5 flex min-w-0 flex-1">
        {editing ? (
          <AddressInput
            path={inFolder ? route.path : ""}
            close={() => {
              setEditing(false);
            }}
          />
        ) : route?.kind === "search" ? (
          <SearchBar route={route} />
        ) : (
          <Breadcrumbs
            edit={() => {
              setEditing(true);
            }}
          />
        )}
      </div>
      {route?.kind === "search" && results && <FileCommands />}
      {route?.kind !== "search" && (
        <IconButton
          icon={Search}
          label="Search"
          shortcut="Ctrl+K"
          onClick={() => {
            openSearch(explorer);
          }}
          className={`mr-1 ${split ? "@max-[480px]:hidden" : ""}`}
        />
      )}
      {(inFolder || showsDownloads || (route?.kind === "search" && results)) && (
        <>
          {route.kind !== "search" && !failed && <FileCommands />}
          {route.kind !== "search" && !failed && <FolderFilter />}
          <IconButton
            icon={RotateCw}
            label="Refresh"
            shortcut="F5"
            onClick={() => void refresh()}
            className={`ml-1 ${split ? "@max-[480px]:hidden" : ""}`}
          />
          <DropdownMenu trigger={<IconButton icon={SlidersHorizontal} label="View options" />}>
            <ViewItems menu={dropdownParts} />
          </DropdownMenu>
        </>
      )}
      {results && <ViewModeButton />}
      <IconButton
        icon={split ? X : Columns2}
        label={split ? "Close this side" : "Show two folders side by side"}
        shortcut={split ? undefined : "Ctrl+\\"}
        onClick={() => {
          if (split) closePane(explorer);
          else toggleSplit();
        }}
      />
    </div>
  );
}
