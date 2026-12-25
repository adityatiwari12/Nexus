import type { LucideIcon } from "lucide-react";
import type { ReactNode } from "react";

interface Props {
  icon: LucideIcon;
  title: string;
  role?: "alert";
  children?: ReactNode;
}

/** What is shown instead of a list. */
export function Message({ icon: Icon, title, role, children }: Props) {
  return (
    <div
      role={role}
      className="mx-auto mt-[16vh] flex max-w-md flex-col items-center px-6 text-center"
    >
      <Icon size={24} strokeWidth={1.5} aria-hidden className="text-muted" />
      <h1 className="mt-3 text-[14px] font-semibold">{title}</h1>
      {children}
    </div>
  );
}
