import type { ReactNode } from "react";

interface Props {
  title: string;
  action?: ReactNode;
  children: ReactNode;
}

export function Section({ title, action, children }: Props) {
  return (
    <section aria-label={title}>
      <div className="mb-1.5 flex min-h-6 items-center justify-between px-3">
        <h2 className="font-semibold text-secondary">{title}</h2>
        {action}
      </div>
      {children}
    </section>
  );
}
