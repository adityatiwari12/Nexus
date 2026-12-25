import { Eye, EyeOff, FolderOpen, FolderX, Lock, Rows3, Unplug } from "lucide-react";
import type { ErrorCode, NexusError } from "../../ipc/types";
import { useExplorer } from "../../state/context";
import type { FolderState } from "../../state/explorer";
import { type Density, usePreferences } from "../../state/preferences";
import { FileList } from "./FileList";

const NEXT_DENSITY: Record<Density, Density> = {
  compact: "standard",
  standard: "comfortable",
  comfortable: "compact",
};

const ROW_LABEL: Record<Density, string> = {
  compact: "Compact rows",
  standard: "Standard rows",
  comfortable: "Comfortable rows",
};

const COMMAND =
  "flex h-8 items-center gap-2 rounded-control px-3 text-secondary transition-colors duration-100 hover:bg-accent-soft hover:text-accent";

function CommandRow() {
  const showHidden = useExplorer((s) => s.view.showHidden);
  const toggleHidden = useExplorer((s) => s.toggleHidden);
  const density = usePreferences((s) => s.density);
  const setDensity = usePreferences((s) => s.setDensity);
  const HiddenIcon = showHidden ? Eye : EyeOff;
  return (
    <div className="flex h-10.5 shrink-0 items-center justify-end gap-1 border-b border-border px-3">
      <button
        type="button"
        aria-pressed={showHidden}
        onClick={() => void toggleHidden()}
        className={`${COMMAND} aria-pressed:bg-accent-soft aria-pressed:text-accent`}
      >
        <HiddenIcon size={16} strokeWidth={1.75} aria-hidden />
        Hidden items
      </button>
      <button
        type="button"
        title="Change row height"
        onClick={() => {
          setDensity(NEXT_DENSITY[density]);
        }}
        className={COMMAND}
      >
        <Rows3 size={16} strokeWidth={1.75} aria-hidden />
        {ROW_LABEL[density]}
      </button>
    </div>
  );
}

const ERRORS: Partial<Record<ErrorCode, [typeof Lock, string]>> = {
  ACCESS_DENIED: [Lock, "You can’t open this folder"],
  NOT_FOUND: [FolderX, "This folder doesn’t exist"],
  OFFLINE: [Unplug, "This location is disconnected"],
  INVALID_PATH: [FolderX, "That isn’t a folder path"],
  NOT_A_DIRECTORY: [FolderX, "That’s a file, not a folder"],
};

function FolderError({ path, error }: { path: string; error: NexusError }) {
  const refresh = useExplorer((s) => s.refresh);
  const [Icon, title] = ERRORS[error.code] ?? [FolderX, "This folder couldn’t be read"];
  return (
    <div role="alert" className="m-auto flex max-w-lg flex-col items-center p-6 text-center">
      <Icon size={32} strokeWidth={1.5} aria-hidden className="text-danger" />
      <h1 className="mt-3 text-[16px] font-semibold">{title}</h1>
      <p className="mt-1 text-secondary">{error.message}</p>
      <p className="mt-1 max-w-full break-all text-muted select-text">{path}</p>
      <button
        type="button"
        onClick={() => void refresh()}
        className="mt-4 h-9 rounded-control bg-accent-solid px-4 font-medium text-accent-solid-text"
      >
        Try again
      </button>
    </div>
  );
}

function Content({ folder }: { folder: FolderState }) {
  if (folder.status === "loading") {
    return <p className="reveal-late m-auto text-secondary">Reading folder…</p>;
  }
  if (folder.status === "error") return <FolderError path={folder.path} error={folder.error} />;
  if (folder.total === 0) {
    return (
      <div className="m-auto flex flex-col items-center p-6 text-center">
        <FolderOpen size={32} strokeWidth={1.5} aria-hidden className="text-muted" />
        <h1 className="mt-3 text-[16px] font-semibold">
          {folder.hiddenCount > 0 ? "Everything here is hidden" : "This folder is empty"}
        </h1>
        {folder.hiddenCount > 0 && (
          <p className="mt-1 text-secondary">Turn on Hidden items to see it.</p>
        )}
      </div>
    );
  }
  return <FileList key={folder.listingId} folder={folder} />;
}

export function Explorer({ folder }: { folder: FolderState }) {
  return (
    <main className="flex min-h-0 min-w-0 flex-1 flex-col bg-surface">
      <CommandRow />
      <Content folder={folder} />
    </main>
  );
}
