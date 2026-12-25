import {
  ArrowLeft,
  ArrowRight,
  ArrowUp,
  ChevronRight,
  Pencil,
  RotateCw,
  Search,
} from "lucide-react";
import { useEffect, useLayoutEffect, useRef } from "react";
import { IconButton } from "../../components/IconButton";
import { useExplorer } from "../../state/context";
import { parentPath } from "../../state/explorer";

interface Props {
  editing: boolean;
  setEditing: (editing: boolean) => void;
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
        className="h-9 w-full rounded-input border border-accent bg-surface px-3 select-text"
      />
    </form>
  );
}

function Breadcrumbs({ edit }: { edit: () => void }) {
  const route = useExplorer((s) => s.history.entries[s.history.index]);
  const folder = useExplorer((s) => s.folder);
  const navigate = useExplorer((s) => s.navigate);
  const segments = folder?.status === "ready" ? folder.info.segments : null;
  const trail = useRef<HTMLElement>(null);

  // When the path does not fit, the current folder matters more than the root.
  useLayoutEffect(() => {
    const element = trail.current;
    if (!element) return;
    const showEnd = () => {
      element.scrollLeft = element.scrollWidth;
    };
    showEnd();
    const observer = new ResizeObserver(showEnd);
    observer.observe(element);
    return () => {
      observer.disconnect();
    };
  }, [segments]);

  return (
    <div className="flex h-9 min-w-0 flex-1 items-center rounded-input border border-border bg-surface pl-1">
      <nav
        ref={trail}
        aria-label="Address"
        className="flex min-w-0 flex-1 items-center overflow-x-auto [scrollbar-width:none]"
      >
        {segments ? (
          segments.map((segment, i) => (
            <span
              key={segment.path}
              className="flex max-w-full shrink-0 items-center"
            >
              {i > 0 && (
                <ChevronRight size={14} aria-hidden className="shrink-0 text-muted" />
              )}
              <button
                type="button"
                title={segment.path}
                aria-current={i === segments.length - 1 ? "location" : undefined}
                onClick={() => void navigate(segment.path)}
                className="h-8 max-w-60 min-w-0 truncate rounded-input px-2 text-secondary hover:bg-accent-soft hover:text-accent aria-[current]:font-semibold aria-[current]:text-primary"
              >
                {segment.label}
              </button>
            </span>
          ))
        ) : (
          <span className="truncate px-2 text-secondary">
            {route?.kind === "folder" ? route.path : "Home"}
          </span>
        )}
      </nav>
      <IconButton
        icon={Pencil}
        label="Edit path"
        shortcut="Ctrl+L"
        onClick={edit}
        className="h-8"
      />
    </div>
  );
}

export function Toolbar({ editing, setEditing }: Props) {
  const history = useExplorer((s) => s.history);
  const canGoUp = useExplorer((s) => parentPath(s.folder) !== null);
  const back = useExplorer((s) => s.back);
  const forward = useExplorer((s) => s.forward);
  const up = useExplorer((s) => s.up);
  const refresh = useExplorer((s) => s.refresh);
  const route = history.entries[history.index];
  const inFolder = route?.kind === "folder";

  return (
    <header className="flex h-13 shrink-0 items-center gap-1 border-b border-border bg-surface-subtle px-3">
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
      <IconButton
        icon={RotateCw}
        label="Refresh"
        shortcut="F5"
        disabled={!inFolder}
        onClick={() => void refresh()}
      />
      <div className="mx-1 flex min-w-0 flex-1">
        {editing ? (
          <AddressInput
            path={inFolder ? route.path : ""}
            close={() => {
              setEditing(false);
            }}
          />
        ) : (
          <Breadcrumbs
            edit={() => {
              setEditing(true);
            }}
          />
        )}
      </div>
      <div className="relative w-56 shrink-0" title="Search needs the file index, which is not built yet">
        <Search
          size={16}
          strokeWidth={1.75}
          aria-hidden
          className="absolute top-2.5 left-3 text-muted"
        />
        <input
          type="search"
          disabled
          aria-label="Search files"
          placeholder="Search not available yet"
          className="h-9 w-full rounded-input border border-border bg-canvas pl-9 placeholder:text-muted"
        />
      </div>
    </header>
  );
}
