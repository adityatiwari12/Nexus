import { FolderSearch } from "lucide-react";
import { type SubmitEvent, useState } from "react";
import { Dialog } from "../../components/Dialog";
import { ContextMenu, contextParts as Menu } from "../../components/menu";
import { useExplorer } from "../../state/context";
import { lastName } from "../../state/explorer";
import {
  type Collection,
  MAX_COLLECTION_NAME,
  MAX_SAVED_LENGTH,
  sameSearch,
  usePreferences,
} from "../../state/preferences";
import { Item } from "./SidebarItem";

function nameOf({ name, text, scope }: Collection): string {
  return name || (scope ? `${text} in ${lastName(scope)}` : text);
}

function EditDialog({ collection, close }: { collection: Collection; close: () => void }) {
  const change = usePreferences((s) => s.changeCollection);
  const search = useExplorer((s) => s.search);
  const [name, setName] = useState(collection.name);
  const [text, setText] = useState(collection.text);
  function submit(event: SubmitEvent) {
    event.preventDefault();
    const next = { ...collection, name: name.trim(), text: text.trim() };
    change(collection, next);
    close();
    if (!sameSearch(collection, next)) void search(next.text, next.scope);
  }
  return (
    <Dialog
      title="Edit collection"
      onClose={close}
      focus="input"
      actions={
        <>
          <button
            type="submit"
            form="collection"
            disabled={!text.trim()}
            className="button-primary"
          >
            Save
          </button>
          <button type="button" onClick={close} className="button-secondary">
            Cancel
          </button>
        </>
      }
    >
      <form id="collection" onSubmit={submit} className="flex flex-col gap-3">
        <label>
          Name
          <input
            type="text"
            value={name}
            maxLength={MAX_COLLECTION_NAME}
            placeholder={text}
            onChange={(event) => {
              setName(event.target.value);
            }}
            className="field mt-1"
          />
        </label>
        <label>
          Shows what this search finds
          <input
            type="text"
            value={text}
            maxLength={MAX_SAVED_LENGTH}
            spellCheck={false}
            onChange={(event) => {
              setText(event.target.value);
            }}
            className="field mt-1"
          />
        </label>
        {collection.scope && <p className="break-all">Only in {collection.scope}</p>}
      </form>
    </Dialog>
  );
}

interface Props {
  collection: Collection;
  active: boolean;
  collapsed: boolean;
}

export function CollectionItem({ collection, active, collapsed }: Props) {
  const search = useExplorer((s) => s.search);
  const change = usePreferences((s) => s.changeCollection);
  const move = usePreferences((s) => s.moveCollection);
  const [editing, setEditing] = useState(false);
  return (
    <>
      <ContextMenu
        trigger={
          <Item
            icon={FolderSearch}
            label={nameOf(collection)}
            active={active}
            collapsed={collapsed}
            onClick={() => void search(collection.text, collection.scope)}
          />
        }
      >
        <Menu.Item
          onSelect={() => {
            setEditing(true);
          }}
        >
          Edit…
        </Menu.Item>
        <Menu.Item
          onSelect={() => {
            move(collection, -1);
          }}
        >
          Move up
        </Menu.Item>
        <Menu.Item
          onSelect={() => {
            move(collection, 1);
          }}
        >
          Move down
        </Menu.Item>
        <Menu.Separator />
        <Menu.Item
          onSelect={() => {
            change(collection, null);
          }}
        >
          Remove from sidebar
        </Menu.Item>
      </ContextMenu>
      {editing && (
        <EditDialog
          collection={collection}
          close={() => {
            setEditing(false);
          }}
        />
      )}
    </>
  );
}
