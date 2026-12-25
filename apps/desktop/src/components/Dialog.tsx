import { type ReactNode, useEffect, useId, useRef } from "react";

interface Props {
  title: string;
  /** Escape, or the least destructive answer. */
  onClose: () => void;
  children: ReactNode;
  /** The first button gets the focus, unless `focus` names something else. */
  actions: ReactNode;
  /** A selector for what the user came to do. */
  focus?: string;
}

/** The browser's own modal dialog: it holds the focus and returns it. */
export function Dialog({ title, onClose, children, actions, focus = "footer button" }: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  useEffect(() => {
    const element = dialog.current;
    element?.showModal();
    element?.querySelector<HTMLElement>(focus)?.focus();
    return () => {
      element?.close();
    };
    // Only when the dialog appears.
    // eslint-disable-next-line react-hooks/exhaustive-deps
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
      <footer className="mt-5 flex shrink-0 flex-row-reverse flex-wrap gap-2">
        {actions}
      </footer>
    </dialog>
  );
}
