import {
  House,
  type LucideIcon,
  Monitor,
  Moon,
  PanelLeftClose,
  PanelLeftOpen,
  Sun,
} from "lucide-react";
import { type KeyboardEvent, useRef } from "react";
import { IconButton } from "../../components/IconButton";
import { useExplorer, type PlacesState } from "../../state/context";
import { type ThemePreference, usePreferences } from "../../state/preferences";
import { KNOWN_FOLDERS, volumeIcon, volumeName } from "./places";

interface ItemProps {
  icon: LucideIcon;
  label: string;
  active: boolean;
  collapsed: boolean;
  onClick: () => void;
  unavailable?: string | undefined;
}

function Item({ icon: Icon, label, active, collapsed, onClick, unavailable }: ItemProps) {
  return (
    <button
      type="button"
      aria-current={active ? "page" : undefined}
      aria-label={label}
      title={unavailable ?? label}
      disabled={unavailable !== undefined}
      onClick={onClick}
      className={`flex h-9 w-full shrink-0 items-center gap-3 rounded-control text-left transition-colors duration-100 disabled:opacity-50 ${
        collapsed ? "justify-center" : "px-3"
      } ${
        active
          ? "bg-accent-soft font-semibold text-accent"
          : "text-secondary enabled:hover:bg-surface enabled:hover:text-primary"
      }`}
    >
      <Icon size={18} strokeWidth={1.75} aria-hidden className="shrink-0" />
      {!collapsed && <span className="truncate">{label}</span>}
    </button>
  );
}

function Heading({ collapsed, children }: { collapsed: boolean; children: string }) {
  return collapsed ? (
    <hr className="mx-2 my-2 border-border" />
  ) : (
    <h2 className="px-3 pt-4 pb-1 text-[12px] font-semibold text-muted">{children}</h2>
  );
}

const THEMES: { value: ThemePreference; label: string; icon: LucideIcon }[] = [
  { value: "system", label: "System", icon: Monitor },
  { value: "light", label: "Light", icon: Sun },
  { value: "dark", label: "Dark", icon: Moon },
];

function ThemeSwitch({ collapsed }: { collapsed: boolean }) {
  const theme = usePreferences((s) => s.theme);
  const setTheme = usePreferences((s) => s.setTheme);
  const group = useRef<HTMLDivElement>(null);

  function onKeyDown(event: KeyboardEvent) {
    const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[event.key];
    if (step === undefined || event.altKey) return;
    event.preventDefault();
    const index = THEMES.findIndex((t) => t.value === theme);
    const next = (index + step + THEMES.length) % THEMES.length;
    setTheme(THEMES[next]?.value ?? "system");
    (group.current?.children[next] as HTMLElement | undefined)?.focus();
  }

  return (
    <div
      ref={group}
      role="radiogroup"
      aria-label="Theme"
      onKeyDown={onKeyDown}
      className={`flex rounded-control border border-border bg-surface p-0.5 ${collapsed ? "flex-col" : ""}`}
    >
      {THEMES.map(({ value, label, icon: Icon }) => (
        <button
          key={value}
          type="button"
          role="radio"
          aria-checked={theme === value}
          aria-label={label}
          title={`${label} theme`}
          tabIndex={theme === value ? 0 : -1}
          onClick={() => {
            setTheme(value);
          }}
          className={`grid h-8 flex-1 place-items-center rounded-input transition-colors duration-100 ${collapsed ? "min-h-8" : ""} ${
            theme === value ? "bg-accent-soft text-accent" : "text-muted hover:text-primary"
          }`}
        >
          <Icon size={16} strokeWidth={1.75} aria-hidden />
        </button>
      ))}
    </div>
  );
}

export function Sidebar({ places, narrow }: { places: PlacesState; narrow: boolean }) {
  const collapsed = usePreferences((s) => s.sidebarCollapsed) || narrow;
  const toggleSidebar = usePreferences((s) => s.toggleSidebar);
  const route = useExplorer((s) => s.history.entries[s.history.index]);
  const navigate = useExplorer((s) => s.navigate);
  const goHome = useExplorer((s) => s.goHome);
  const currentPath = route?.kind === "folder" ? route.path : null;

  return (
    <aside
      className={`flex shrink-0 flex-col border-r border-border bg-rail ${collapsed ? "w-14" : "w-54"}`}
    >
      <nav
        aria-label="Places"
        className={`flex min-h-0 flex-1 flex-col gap-0.5 overflow-y-auto p-2 ${collapsed ? "[scrollbar-width:none]" : ""}`}
      >
        <Item
          icon={House}
          label="Home"
          active={route?.kind === "home"}
          collapsed={collapsed}
          onClick={goHome}
        />
        {places.status === "ready" && (
          <>
            <Heading collapsed={collapsed}>Folders</Heading>
            {places.places.knownFolders.map(({ kind, path }) => (
              <Item
                key={kind}
                icon={KNOWN_FOLDERS[kind].icon}
                label={KNOWN_FOLDERS[kind].label}
                active={currentPath === path}
                collapsed={collapsed}
                onClick={() => void navigate(path)}
              />
            ))}
            <Heading collapsed={collapsed}>Drives</Heading>
            {places.places.volumes.map((volume) => (
              <Item
                key={volume.path}
                icon={volumeIcon(volume)}
                label={volumeName(volume)}
                active={currentPath === volume.path}
                collapsed={collapsed}
                unavailable={volume.ready === false ? "This drive is not ready" : undefined}
                onClick={() => void navigate(volume.path)}
              />
            ))}
          </>
        )}
      </nav>
      <div className={`flex gap-1 border-t border-border p-2 ${collapsed ? "flex-col" : ""}`}>
        <div className="flex-1">
          <ThemeSwitch collapsed={collapsed} />
        </div>
        {!narrow && (
          <IconButton
            icon={collapsed ? PanelLeftOpen : PanelLeftClose}
            label={collapsed ? "Expand sidebar" : "Collapse sidebar"}
            onClick={toggleSidebar}
          />
        )}
      </div>
    </aside>
  );
}
