import { FolderOpen, FolderX, Lock, type LucideIcon, SearchX, Unplug } from "lucide-react";
import type { ReactNode } from "react";
import type { ErrorCode } from "../../ipc/types";
import { useExplorer } from "../../state/context";
import type { FolderState } from "../../state/explorer";
import { ContextMenu } from "../../components/menu";
import { FileList, FolderMenu } from "./FileList";

const ERRORS: Partial<Record<ErrorCode, [LucideIcon, string]>> = {
  ACCESS_DENIED: [Lock, "You can’t open this folder"],
  NOT_FOUND: [FolderX, "This folder doesn’t exist"],
  OFFLINE: [Unplug, "This location is disconnected"],
  INVALID_PATH: [FolderX, "That isn’t a folder path"],
  NOT_A_DIRECTORY: [FolderX, "That’s a file, not a folder"],
};

interface MessageProps {
  icon: LucideIcon;
  title: string;
  role?: "alert";
  children?: ReactNode;
}

function Message({ icon: Icon, title, role, children }: MessageProps) {
  return (
    <div role={role} className="mx-auto mt-[16vh] flex max-w-md flex-col items-center px-6 text-center">
      <Icon size={24} strokeWidth={1.5} aria-hidden className="text-muted" />
      <h1 className="mt-3 text-[14px] font-semibold">{title}</h1>
      {children}
    </div>
  );
}

function Content({ folder }: { folder: FolderState }) {
  const filter = useExplorer((s) => s.view.filter);
  const setFilter = useExplorer((s) => s.setFilter);
  const toggleHidden = useExplorer((s) => s.toggleHidden);
  const refresh = useExplorer((s) => s.refresh);

  if (folder.status === "loading") {
    return <p className="reveal-late mx-auto mt-[20vh] text-secondary">Reading folder…</p>;
  }
  if (folder.status === "error") {
    const [icon, title] = ERRORS[folder.error.code] ?? [FolderX, "This folder couldn’t be read"];
    return (
      <Message role="alert" icon={icon} title={title}>
        <p className="mt-1 text-secondary">{folder.error.message}</p>
        <p className="mt-2 max-w-full text-meta break-all text-muted select-text">{folder.path}</p>
        <button type="button" onClick={() => void refresh()} className="button-primary mt-4">
          Try again
        </button>
      </Message>
    );
  }
  if (folder.total > 0) return <FileList key={folder.listingId} folder={folder} />;
  if (filter.trim()) {
    return (
      <Message icon={SearchX} title="No names match your filter">
        <p className="mt-1 text-secondary">Only this folder is checked, not the folders inside it.</p>
        <button type="button" onClick={() => void setFilter("")} className="button-primary mt-4">
          Show all items
        </button>
      </Message>
    );
  }
  if (folder.hiddenCount > 0) {
    return (
      <Message icon={FolderOpen} title="Everything here is hidden">
        <button type="button" onClick={() => void toggleHidden()} className="button-primary mt-4">
          Show hidden items
        </button>
      </Message>
    );
  }
  return (
    <ContextMenu
      trigger={
        <div className="min-h-0 flex-1">
          <Message icon={FolderOpen} title="This folder is empty" />
        </div>
      }
    >
      <FolderMenu folder={folder} />
    </ContextMenu>
  );
}

export function Explorer({ folder }: { folder: FolderState }) {
  return (
    <main className="flex min-h-0 min-w-0 flex-1 flex-col">
      <Content folder={folder} />
    </main>
  );
}
