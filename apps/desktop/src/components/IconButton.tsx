import type { LucideIcon } from "lucide-react";
import type { ComponentProps } from "react";

interface Props extends Omit<ComponentProps<"button">, "children"> {
  icon: LucideIcon;
  label: string;
  shortcut?: string;
}

export function IconButton({ icon: Icon, label, shortcut, className = "", ...rest }: Props) {
  return (
    <button
      type="button"
      aria-label={label}
      title={shortcut ? `${label} (${shortcut})` : label}
      className={`grid size-9 shrink-0 place-items-center rounded-control text-secondary transition-colors duration-100 enabled:hover:bg-accent-soft enabled:hover:text-accent enabled:active:bg-border disabled:opacity-40 aria-pressed:bg-accent-soft aria-pressed:text-accent ${className}`}
      {...rest}
    >
      <Icon size={18} strokeWidth={1.75} aria-hidden />
    </button>
  );
}
