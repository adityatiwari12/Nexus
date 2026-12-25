import { type ReactNode, useEffect, useId, useRef } from "react";

interface Props {
  title: string;
  /** Escape, or the least destructive answer. */
  onClose: () => void;
  children: ReactNode;
  /** The first button gets the focus. */
  actions: ReactNode;
}

/** The browser's own modal dialog: it holds the focus and returns it. */
export function Dialog({ title, onClose, children, actions }: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const footer = useRef<HTMLDivElement>(null);
  const titleId = useId();
  useEffect(() => {
    const element = dialog.current;
    element?.showModal();
    footer.current?.querySelector("button")?.focus();
    return () => {
      element?.close();
    };
  }, []);
  return (
    <dialog
      ref={dialog}
      aria-labelledby={titleId}
      onCancel={(event) => {
        event.preventDefault();
        onClose();
      }}
      className="m-auto flex max-h-[calc(100vh-64px)] w-[460px] max-w-[calc(100vw-32px)] flex-col rounded-panel border border-border-strong bg-raised p-5 text-primary shadow-menu backdrop:bg-scrim"
    >
      <h2 id={titleId} className="shrink-0 text-[14px] font-semibold break-words">
        {title}
      </h2>
      <div className="mt-2 min-h-0 flex-1 overflow-y-auto text-secondary">{children}</div>
      <div ref={footer} className="mt-5 flex shrink-0 flex-row-reverse flex-wrap gap-2">
        {actions}
      </div>
    </dialog>
  );
}
