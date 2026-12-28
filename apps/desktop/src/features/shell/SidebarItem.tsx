import type { LucideIcon } from "lucide-react";
import type { ComponentProps } from "react";

export const ROW = "flex h-7 w-full shrink-0 items-center gap-2.5 rounded-control px-2 text-left";

interface ItemProps extends Omit<ComponentProps<"button">, "onClick"> {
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

export function Item(props: ItemProps) {
  const {
    icon: Icon,
    label,
    title = label,
    active,
    collapsed,
    onClick,
    unavailable,
    waiting,
    drop,
    ...rest
  } = props;
  return (
    <button
      {...rest}
      type="button"
      aria-current={active ? "page" : undefined}
      aria-label={waiting ? `${label}, ${waiting.label}` : label}
      title={unavailable ?? waiting?.label ?? title}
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
