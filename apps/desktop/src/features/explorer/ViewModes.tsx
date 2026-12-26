import {
  Grid2x2,
  Grid3x3,
  List,
  type LucideIcon,
  Square,
  Table2,
} from "lucide-react";
import { DropdownMenu, dropdownParts, type MenuParts } from "../../components/menu";
import { IconButton } from "../../components/IconButton";
import { useExplorer } from "../../state/context";
import { type ExplorerState, viewKeyOf } from "../../state/explorer";
import { usePreferences, VIEW_MODES, type ViewMode, viewModeOf } from "../../state/preferences";

const MODES: Record<ViewMode, { label: string; icon: LucideIcon }> = {
  details: { label: "Details", icon: Table2 },
  small: { label: "Small icons", icon: List },
  medium: { label: "Medium icons", icon: Grid3x3 },
  large: { label: "Large icons", icon: Grid2x2 },
  extraLarge: { label: "Extra large icons", icon: Square },
};

const OPTIONS = VIEW_MODES.map((value, index) => ({
  value,
  label: MODES[value].label,
  shortcut: `Ctrl+Shift+${index + 1}`,
}));

function keyOf({ folder }: ExplorerState): string | null {
  return folder?.status === "ready" ? viewKeyOf(folder) : null;
}

/** Changes how the list on screen is shown, if there is one. */
export function showAs(explorer: ExplorerState, mode: ViewMode): void {
  const key = keyOf(explorer);
  if (key !== null) usePreferences.getState().setViewMode(key, mode);
}

/** The same choices for the toolbar and the context menu. */
export function ViewModeItems({ menu: Menu }: { menu: MenuParts }) {
  const key = useExplorer(keyOf);
  const mode = usePreferences((s) => (key === null ? "details" : viewModeOf(s, key)));
  const setViewMode = usePreferences((s) => s.setViewMode);
  return (
    <Menu.Choices
      title="Show as"
      value={mode}
      options={OPTIONS}
      onChange={(next) => {
        if (key !== null) setViewMode(key, next);
      }}
    />
  );
}

export function ViewModeButton() {
  const key = useExplorer(keyOf);
  const mode = usePreferences((s) => (key === null ? null : viewModeOf(s, key)));
  if (mode === null) return null;
  const { icon, label } = MODES[mode];
  return (
    <DropdownMenu trigger={<IconButton icon={icon} label={`Show as: ${label}`} />}>
      <ViewModeItems menu={dropdownParts} />
    </DropdownMenu>
  );
}
