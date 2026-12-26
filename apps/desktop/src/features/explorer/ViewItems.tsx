import type { MenuParts } from "../../components/menu";
import type { SortKey } from "../../ipc/types";
import { useExplorer } from "../../state/context";
import { viewKeyOf } from "../../state/explorer";
import { type Density, usePreferences, viewModeOf } from "../../state/preferences";

const SORTS: { value: SortKey; label: string }[] = [
  { value: "name", label: "Name" },
  { value: "modified", label: "Date modified" },
  { value: "type", label: "Type" },
  { value: "size", label: "Size" },
];

const DENSITIES: { value: Density; label: string }[] = [
  { value: "compact", label: "Compact" },
  { value: "standard", label: "Standard" },
  { value: "comfortable", label: "Comfortable" },
];

/** The same view options for the toolbar menu and the context menu. */
export function ViewItems({ menu: Menu }: { menu: MenuParts }) {
  const view = useExplorer((s) => s.view);
  const setSort = useExplorer((s) => s.setSort);
  const toggleHidden = useExplorer((s) => s.toggleHidden);
  const layout = useExplorer((s) => (s.folder?.status === "ready" ? s.folder.layout : "folder"));
  const ready = useExplorer((s) => (s.folder?.status === "ready" ? viewKeyOf(s.folder) : null));
  const details = usePreferences(
    (s) => ready === null || viewModeOf(s, ready) === "details",
  );
  const density = usePreferences((s) => s.density);
  const setDensity = usePreferences((s) => s.setDensity);
  return (
    <>
      <Menu.Choices
        title="Sort by"
        value={view.sort}
        options={layout === "search" ? [{ value: "relevance", label: "Best match" }, ...SORTS] : SORTS}
        onChange={(sort) => void setSort(sort, view.direction)}
      />
      <Menu.Separator />
      <Menu.Checkbox
        checked={view.direction === "descending"}
        onCheckedChange={(descending) =>
          void setSort(view.sort, descending ? "descending" : "ascending")
        }
      >
        Reverse order
      </Menu.Checkbox>
      {details && (
        <>
          <Menu.Separator />
          <Menu.Choices
            title="Row height"
            value={density}
            options={DENSITIES}
            onChange={setDensity}
          />
        </>
      )}
      {layout === "folder" && (
        <>
          <Menu.Separator />
          <Menu.Checkbox checked={view.showHidden} onCheckedChange={() => void toggleHidden()}>
            Hidden items
          </Menu.Checkbox>
        </>
      )}
    </>
  );
}
