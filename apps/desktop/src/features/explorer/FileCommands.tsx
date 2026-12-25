import type { MenuParts } from "../../components/menu";
import type { ShellAction } from "../../ipc/types";
import { toNexusError } from "../../ipc/client";
import { activeTab } from "../../state/tabs";
import { useApi, useExplorer, useExplorerStore, useOperations, useTabs } from "../../state/context";

/** Opens a window of Windows about the selection, or says why not. */
export function useShellAction(): (action: ShellAction) => void {
  const api = useApi();
  const explorer = useExplorerStore();
  return (action) => {
    const { folder, selection, notify } = explorer.getState();
    if (folder?.status !== "ready") return;
    const request = {
      selection: { listingId: folder.listingId, entryIds: [...selection] },
      action,
    };
    api.shellAction(request).catch((error: unknown) => {
      notify({ message: toNexusError(error).message });
    });
  };
}

/** What can be done with the selection, for the context menu. */
export function SelectionItems({ menu: Menu }: { menu: MenuParts }) {
  const count = useExplorer((s) => s.selection.size);
  const copy = useOperations((s) => s.copy);
  const remove = useOperations((s) => s.remove);
  const startRename = useExplorer((s) => s.startRename);
  const shell = useShellAction();
  const split = useTabs((s) => activeTab(s).panes.length > 1);
  const send = useOperations((s) => s.sendToOtherPane);
  const only = useExplorer((s) => (s.selection.size === 1 ? [...s.selection][0] : undefined));
  return (
    <>
      <Menu.Item shortcut="Ctrl+X" disabled={count === 0} onSelect={() => void copy(true)}>
        Cut
      </Menu.Item>
      <Menu.Item shortcut="Ctrl+C" disabled={count === 0} onSelect={() => void copy(false)}>
        Copy
      </Menu.Item>
      {split && (
        <>
          <Menu.Item disabled={count === 0} onSelect={() => void send(false)}>
            Copy to the other side
          </Menu.Item>
          <Menu.Item disabled={count === 0} onSelect={() => void send(true)}>
            Move to the other side
          </Menu.Item>
        </>
      )}
      <Menu.Separator />
      {only !== undefined && (
        <Menu.Item
          shortcut="F2"
          onSelect={() => {
            startRename(only);
          }}
        >
          Rename
        </Menu.Item>
      )}
      <Menu.Item shortcut="Delete" disabled={count === 0} onSelect={() => void remove(false)}>
        Move to Recycle Bin
      </Menu.Item>
      <Menu.Separator />
      <Menu.Item
        disabled={count === 0}
        onSelect={() => {
          shell("showInExplorer");
        }}
      >
        Show in Explorer
      </Menu.Item>
      <Menu.Item
        shortcut="Alt+Enter"
        disabled={count === 0}
        onSelect={() => {
          shell("properties");
        }}
      >
        Properties
      </Menu.Item>
    </>
  );
}

/** What can be done in the folder itself. */
export function FolderItems({ menu: Menu }: { menu: MenuParts }) {
  const createFolder = useOperations((s) => s.createFolder);
  const paste = useOperations((s) => s.paste);
  const canPaste = useOperations((s) => s.clipboard !== null);
  return (
    <>
      <Menu.Item shortcut="Ctrl+Shift+N" onSelect={() => void createFolder()}>
        New folder
      </Menu.Item>
      <Menu.Item shortcut="Ctrl+V" disabled={!canPaste} onSelect={() => void paste()}>
        Paste
      </Menu.Item>
    </>
  );
}
