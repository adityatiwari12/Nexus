import { Folder } from "lucide-react";
import { ContextMenu, contextParts as Menu } from "../../components/menu";
import { useExplorer, useTabs } from "../../state/context";
import { lastName } from "../../state/explorer";
import { usePreferences } from "../../state/preferences";
import { Item } from "./SidebarItem";

interface Props {
  path: string;
  active: boolean;
  collapsed: boolean;
}

/** A folder the user keeps in the sidebar. */
export function PinnedItem({ path, active, collapsed }: Props) {
  const navigate = useExplorer((s) => s.navigate);
  const openInBackground = useTabs((s) => s.openInBackground);
  const toggle = usePreferences((s) => s.togglePin);
  const move = usePreferences((s) => s.movePin);
  return (
    <ContextMenu
      trigger={
        <Item
          icon={Folder}
          label={lastName(path)}
          title={path}
          active={active}
          collapsed={collapsed}
          drop={path}
          onClick={() => void navigate(path)}
        />
      }
    >
      <Menu.Item
        onSelect={() => {
          openInBackground({ kind: "folder", path, entry: null });
        }}
      >
        Open in new tab
      </Menu.Item>
      <Menu.Separator />
      <Menu.Item
        onSelect={() => {
          move(path, -1);
        }}
      >
        Move up
      </Menu.Item>
      <Menu.Item
        onSelect={() => {
          move(path, 1);
        }}
      >
        Move down
      </Menu.Item>
      <Menu.Separator />
      <Menu.Item
        onSelect={() => {
          toggle(path);
        }}
      >
        Unpin from sidebar
      </Menu.Item>
    </ContextMenu>
  );
}
