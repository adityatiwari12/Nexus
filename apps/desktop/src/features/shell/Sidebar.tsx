import { History, House, Inbox, type LucideIcon, Search, Star, SunMoon } from "lucide-react";
import { type ReactNode, useRef } from "react";
import { DropdownMenu, dropdownParts as Menu } from "../../components/menu";
import { ResizeHandle } from "../../components/ResizeHandle";
import {
  type PlacesState,
  useDownloads,
  useExplorer,
  useExplorerStore,
} from "../../state/context";
import { lastName } from "../../state/explorer";
import { sameSearch, SIDEBAR, type ThemePreference, usePreferences } from "../../state/preferences";
import { openSearch } from "../search/focus";
import { KNOWN_FOLDERS, VOLUME_ICONS, volumeName } from "./places";

const ROW = "flex h-7 w-full shrink-0 items-center gap-2.5 rounded-control px-2 text-left";

interface ItemProps {
  icon: LucideIcon;
  label: string;
  active: boolean;
  collapsed: boolean;
  onClick: () => void;
  unavailable?: string | undefined;
  /** The folder that takes files dropped here. */
  drop?: string;
  /** How much needs attention, and what it is. */
  waiting?: { count: number; label: string } | undefined;
}

function Item(props: ItemProps) {
  const { icon: Icon, label, active, collapsed, onClick, unavailable, waiting, drop } = props;
  return (
    <button
      type="button"
      aria-current={active ? "page" : undefined}
      aria-label={waiting ? `${label}, ${waiting.label}` : label}
      title={unavailable ?? waiting?.label ?? label}
      disabled={unavailable !== undefined}
      data-drop={unavailable === undefined ? drop : undefined}
      onClick={onClick}
      className={`${ROW} disabled:opacity-45 ${
        active
          ? "bg-hover-frame font-semibold text-primary"
          : "text-secondary enabled:hover:bg-hover-frame enabled:hover:text-primary"
      }`}
    >
      <Icon
        size={16}
        strokeWidth={1.75}
        aria-hidden
        className={`shrink-0 ${active ? "text-accent" : ""}`}
      />
      {!collapsed && <span className="truncate">{label}</span>}
      {!collapsed && waiting && (
        <span className="ml-auto shrink-0 text-meta font-semibold text-accent">
          {waiting.count.toLocaleString("en-US")}
        </span>
      )}
    </button>
  );
}

function Group(props: { title: string; collapsed: boolean; children: ReactNode }) {
  return (
    <section aria-label={props.title} className="flex flex-col gap-px">
      {props.collapsed ? (
        <hr className="mx-1 my-2 border-border-strong" />
      ) : (
        <h2 className="px-2 pt-4 pb-1 text-meta text-muted">{props.title}</h2>
      )}
      {props.children}
    </section>
  );
}

const THEMES: { value: ThemePreference; label: string }[] = [
  { value: "system", label: "Match Windows" },
  { value: "light", label: "Light" },
  { value: "dark", label: "Dark" },
];

function ThemeMenu({ collapsed }: { collapsed: boolean }) {
  const theme = usePreferences((s) => s.theme);
  const setTheme = usePreferences((s) => s.setTheme);
  return (
    <DropdownMenu
      side="top"
      align="start"
      trigger={
        <button
          type="button"
          aria-label="Theme"
          title="Theme"
          className={`${ROW} text-secondary hover:bg-hover-frame hover:text-primary data-[state=open]:bg-hover-frame`}
        >
          <SunMoon size={16} strokeWidth={1.75} aria-hidden className="shrink-0" />
          {!collapsed && <span>Theme</span>}
        </button>
      }
    >
      <Menu.Choices title="Theme" value={theme} options={THEMES} onChange={setTheme} />
    </DropdownMenu>
  );
}

interface Props {
  places: PlacesState;
  collapsed: boolean;
  showActivity: () => void;
}

export function Sidebar({ places, collapsed, showActivity }: Props) {
  const width = usePreferences((s) => s.sidebarWidth);
  const setWidth = usePreferences((s) => s.setSidebarWidth);
  const route = useExplorer((s) => s.history.entries[s.history.index]);
  const navigate = useExplorer((s) => s.navigate);
  const goHome = useExplorer((s) => s.goHome);
  const aside = useRef<HTMLElement>(null);
  const currentPath = route?.kind === "folder" ? route.path : null;
  const explorer = useExplorerStore();
  const search = useExplorer((s) => s.search);
  const showDownloads = useExplorer((s) => s.showDownloads);
  const waiting = useDownloads((s) => s.status?.waiting) ?? 0;
  const searches = usePreferences((s) => s.searches);
  const current = route?.kind === "search" ? { ...route, text: route.text.trim() } : null;
  const saved = current && searches.find((item) => sameSearch(item, current));

  return (
    <aside
      ref={aside}
      className="relative flex shrink-0 flex-col"
      style={{ width: collapsed ? 48 : width }}
    >
      <nav
        aria-label="Places"
        className="no-scrollbar flex min-h-0 flex-1 flex-col overflow-y-auto px-2 pb-2"
      >
        <Item
          icon={House}
          label="Home"
          active={route?.kind === "home"}
          collapsed={collapsed}
          onClick={goHome}
        />
        <Item
          icon={Search}
          label="Search"
          active={current !== null && !saved}
          collapsed={collapsed}
          onClick={() => {
            openSearch(explorer);
          }}
        />
        <Item
          icon={Inbox}
          label="Sources"
          active={route?.kind === "downloads"}
          collapsed={collapsed}
          onClick={() => void showDownloads()}
          waiting={
            waiting > 0
              ? { count: waiting, label: `${waiting.toLocaleString("en-US")} to review` }
              : undefined
          }
        />
        {searches.length > 0 && (
          <Group title="Saved searches" collapsed={collapsed}>
            {searches.map((item) => (
              <Item
                key={`${item.scope ?? ""} ${item.text}`}
                icon={Star}
                label={item.scope ? `${item.text} in ${lastName(item.scope)}` : item.text}
                active={item === saved}
                collapsed={collapsed}
                onClick={() => void search(item.text, item.scope)}
              />
            ))}
          </Group>
        )}
        {places.status === "ready" && (
          <>
            <Group title="Folders" collapsed={collapsed}>
              {places.places.knownFolders.map(({ kind, path }) => (
                <Item
                  key={kind}
                  icon={KNOWN_FOLDERS[kind].icon}
                  label={KNOWN_FOLDERS[kind].label}
                  active={currentPath === path}
                  collapsed={collapsed}
                  drop={path}
                  onClick={() => void navigate(path)}
                />
              ))}
            </Group>
            <Group title="Drives" collapsed={collapsed}>
              {places.places.volumes.map((volume) => (
                <Item
                  key={volume.path}
                  icon={VOLUME_ICONS[volume.kind]}
                  label={volumeName(volume)}
                  active={currentPath === volume.path}
                  collapsed={collapsed}
                  unavailable={volume.ready === false ? "This drive is not ready" : undefined}
                  drop={volume.path}
                  onClick={() => void navigate(volume.path)}
                />
              ))}
            </Group>
          </>
        )}
      </nav>
      <div className="flex flex-col gap-px p-2">
        <Item
          icon={History}
          label="Activity"
          active={false}
          collapsed={collapsed}
          onClick={showActivity}
        />
        <ThemeMenu collapsed={collapsed} />
      </div>
      {!collapsed && (
        <ResizeHandle
          label="Sidebar width"
          value={width}
          {...SIDEBAR}
          onPreview={(next) => {
            if (aside.current) aside.current.style.width = `${next}px`;
          }}
          onCommit={setWidth}
          onReset={() => {
            setWidth(SIDEBAR.initial);
          }}
          className="-right-1"
        />
      )}
    </aside>
  );
}
