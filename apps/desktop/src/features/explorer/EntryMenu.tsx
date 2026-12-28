import { contextParts as Menu } from "../../components/menu";
import type { Entry } from "../../ipc/types";
import { useExplorer, useIndex, useTabs } from "../../state/context";
import { pathOf, type ReadyFolder, routeTo } from "../../state/explorer";
import { samePath, usePreferences } from "../../state/preferences";
import { coverageOf } from "../../state/searchIndex";
import { FolderItems, SelectionItems, useShellAction } from "./FileCommands";
import { ViewItems } from "./ViewItems";
import { ViewModeItems } from "./ViewModes";

function copy(text: string) {
  void navigator.clipboard.writeText(text);
}

interface EntryMenuProps {
  folder: ReadyFolder;
  entry: Entry;
  onPreview: () => void;
  onSetSource: () => void;
}

export function EntryMenu({ folder, entry, onPreview, onSetSource }: EntryMenuProps) {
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
      {entry.kind === "directory" && <PinItem path={pathOf(folder, entry)} />}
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

function PinItem({ path }: { path: string }) {
  const pinned = usePreferences((s) => s.pins.some((pin) => samePath(pin, path)));
  const toggle = usePreferences((s) => s.togglePin);
  return (
    <Menu.Item
      onSelect={() => {
        toggle(path);
      }}
    >
      {pinned ? "Unpin from sidebar" : "Pin to sidebar"}
    </Menu.Item>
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
        <Menu.Submenu title="Show as">
          <ViewModeItems menu={Menu} />
        </Menu.Submenu>
        <ViewItems menu={Menu} />
      </>
    );
  }
  return (
    <>
      <FolderItems menu={Menu} />
      <Menu.Separator />
      <PinItem path={folder.info.path} />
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
      <Menu.Submenu title="Show as">
          <ViewModeItems menu={Menu} />
        </Menu.Submenu>
        <ViewItems menu={Menu} />
    </>
  );
}
