import { ChartPie, History, House, Inbox, Info, Search, Settings } from "lucide-react";
import { type ReactNode, useRef } from "react";
import { ResizeHandle } from "../../components/ResizeHandle";
import {
  type PlacesState,
  useDownloads,
  useExplorer,
  useExplorerStore,
} from "../../state/context";
import { samePath, sameSearch, SIDEBAR, usePreferences } from "../../state/preferences";
import { CollectionItem } from "./CollectionItem";
import { PinnedItem } from "./PinnedItem";
import { Item } from "./SidebarItem";
import { openSearch } from "../search/focus";
import { KNOWN_FOLDERS, VOLUME_ICONS, volumeName } from "./places";

function Group(props: { title: string; collapsed: boolean; children: ReactNode }) {
  return (
    // Not a region: Home has sections of the same names.
    <div role="group" aria-label={props.title} className="flex flex-col gap-px">
      {props.collapsed ? (
        <hr className="mx-1 my-2 border-border-strong" />
      ) : (
        <h2 className="px-2 pt-4 pb-1 text-meta text-muted">{props.title}</h2>
      )}
      {props.children}
    </div>
  );
}

interface Props {
  places: PlacesState;
  collapsed: boolean;
  showActivity: () => void;
  showSettings: () => void;
  showAbout: () => void;
}

export function Sidebar({ places, collapsed, showActivity, showSettings, showAbout }: Props) {
  const width = usePreferences((s) => s.sidebarWidth);
  const setWidth = usePreferences((s) => s.setSidebarWidth);
  const route = useExplorer((s) => s.history.entries[s.history.index]);
  const navigate = useExplorer((s) => s.navigate);
  const goHome = useExplorer((s) => s.goHome);
  const aside = useRef<HTMLElement>(null);
  const currentPath = route?.kind === "folder" ? route.path : null;
  const explorer = useExplorerStore();
  const showDownloads = useExplorer((s) => s.showDownloads);
  const showStorage = useExplorer((s) => s.showStorage);
  const waiting = useDownloads((s) => s.status?.waiting) ?? 0;
  const searches = usePreferences((s) => s.searches);
  const pins = usePreferences((s) => s.pins);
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
        <Item
          icon={ChartPie}
          label="Storage"
          active={route?.kind === "storage" || route?.kind === "duplicates"}
          collapsed={collapsed}
          onClick={() => void showStorage()}
        />
        {pins.length > 0 && (
          <Group title="Pinned" collapsed={collapsed}>
            {pins.map((path) => (
              <PinnedItem
                key={path}
                path={path}
                active={currentPath !== null && samePath(currentPath, path)}
                collapsed={collapsed}
              />
            ))}
          </Group>
        )}
        {searches.length > 0 && (
          <Group title="Collections" collapsed={collapsed}>
            {searches.map((item) => (
              <CollectionItem
                key={`${item.scope ?? ""} ${item.text}`}
                collection={item}
                active={item === saved}
                collapsed={collapsed}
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
        <Item
          icon={Settings}
          label="Settings"
          active={false}
          collapsed={collapsed}
          onClick={showSettings}
        />
        <Item
          icon={Info}
          label="About and shortcuts"
          active={false}
          collapsed={collapsed}
          onClick={showAbout}
        />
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
