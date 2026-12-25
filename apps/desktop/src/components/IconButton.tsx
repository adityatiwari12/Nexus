import type { LucideIcon } from "lucide-react";
import type { ComponentProps } from "react";

interface Props extends Omit<ComponentProps<"button">, "children"> {
  icon: LucideIcon;
  label: string;
  shortcut?: string | undefined;
}

/** Passes unknown props on, so it can be the trigger of a menu. */
export function IconButton({ icon: Icon, label, shortcut, className = "", ...rest }: Props) {
  return (
    <button
      type="button"
      aria-label={label}
      title={shortcut ? `${label} (${shortcut})` : label}
      className={`grid size-7 shrink-0 place-items-center rounded-control text-secondary enabled:hover:bg-hover enabled:hover:text-primary enabled:active:bg-pressed disabled:opacity-35 data-[state=open]:bg-pressed data-[state=open]:text-primary ${className}`}
      {...rest}
    >
      <Icon size={16} strokeWidth={1.75} aria-hidden />
    </button>
  );
}
