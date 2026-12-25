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
      className="mx-3 mb-2 flex shrink-0 items-center gap-2.5 rounded-panel border border-border-strong bg-raised py-1.5 pr-1.5 pl-3"
    >
      <CircleAlert size={16} strokeWidth={1.75} aria-hidden className="shrink-0 text-warning" />
      <p className="min-w-0 flex-1 break-words">{notice.message}</p>
      {notice.confirm && (
        <button type="button" onClick={notice.confirm.run} className="button-primary">
          {notice.confirm.label}
        </button>
      )}
      <IconButton icon={X} label="Dismiss" onClick={dismiss} />
    </div>
  );
}
