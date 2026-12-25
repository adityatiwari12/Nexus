import { CircleAlert, X } from "lucide-react";
import { IconButton } from "../../components/IconButton";
import { useExplorer } from "../../state/context";

export function NoticeBar() {
  const notice = useExplorer((s) => s.notice);
  const dismiss = useExplorer((s) => s.dismissNotice);
  if (!notice) return null;
  return (
    <div
      role="alert"
      className="flex shrink-0 items-center gap-3 border-t border-border bg-surface py-1.5 pr-2 pl-4"
    >
      <CircleAlert size={18} strokeWidth={1.75} aria-hidden className="shrink-0 text-warning" />
      <p className="min-w-0 flex-1 break-words">{notice.message}</p>
      {notice.confirm && (
        <button
          type="button"
          onClick={notice.confirm.run}
          className="h-9 shrink-0 rounded-control bg-accent-solid px-4 font-medium text-accent-solid-text hover:bg-accent-hover"
        >
          {notice.confirm.label}
        </button>
      )}
      <IconButton icon={X} label="Dismiss" onClick={dismiss} />
    </div>
  );
}
