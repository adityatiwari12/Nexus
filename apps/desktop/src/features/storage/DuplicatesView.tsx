import { Copy, CopyCheck } from "lucide-react";
import { useState } from "react";
import { toNexusError } from "../../ipc/client";
import type { DuplicatesStatus } from "../../ipc/types";
import { formatSize } from "../../lib/format";
import {
  useApi,
  useExplorer,
  useExplorerStore,
  useIndex,
  useIndexStore,
  useOperations,
} from "../../state/context";
import type { IndexState } from "../../state/searchIndex";
import { FileList } from "../explorer/FileList";
import { Message } from "../explorer/Message";
import { useFreshList } from "../explorer/useFreshList";

/** Progress alone does not change the list. */
const versionOf = ({ duplicates }: IndexState) =>
  `${String(duplicates?.groups)} ${String(duplicates?.running)}`;

const TOOL =
  "h-6 shrink-0 rounded-control px-2 text-meta text-secondary enabled:hover:bg-hover enabled:hover:text-primary disabled:opacity-45";

function describe(status: DuplicatesStatus): string {
  const { groups, extraBytes, skipped, stopped } = status;
  const found =
    groups === 0
      ? "No copies found"
      : `${groups.toLocaleString("en-US")} ${groups === 1 ? "file has" : "files have"} copies, which take up ${formatSize(extraBytes)}`;
  const parts = [stopped ? `Stopped early. ${found}` : found];
  if (skipped > 0) {
    parts.push(
      `${skipped.toLocaleString("en-US")} ${skipped === 1 ? "file" : "files"} could not be compared`,
    );
  }
  return parts.join(". ");
}

function Progress({ status, stop }: { status: DuplicatesStatus; stop: () => void }) {
  const { checkedBytes: checked, totalBytes: total } = status;
  const share = total > 0 ? Math.round((checked / total) * 100) : 0;
  return (
    <div className="mx-3 mb-2 flex shrink-0 items-center gap-3 rounded-control bg-field py-1 pr-1 pl-3">
      <p className="min-w-0 flex-1 truncate">
        Comparing files: {formatSize(checked)} of {formatSize(total)}
      </p>
      <span
        role="progressbar"
        aria-label="Files compared"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={share}
        className="block h-1 w-40 shrink overflow-hidden rounded-full bg-border-strong"
      >
        <span className="block h-full bg-accent-solid" style={{ width: `${share}%` }} />
      </span>
      <button type="button" onClick={stop} className="button-secondary">
        Stop
      </button>
    </div>
  );
}

function Tools({ status, start }: { status: DuplicatesStatus; start: () => void }) {
  const api = useApi();
  const explorer = useExplorerStore();
  const any = useExplorer((s) => s.folder?.status === "ready" && s.folder.total > 0);
  const chosen = useExplorer((s) => s.selection.size > 0);
  const remove = useOperations((s) => s.remove);
  function selectExtra() {
    const { folder, view } = explorer.getState();
    if (folder?.status !== "ready") return;
    const { listingId } = folder;
    api.extraCopies({ listingId, view }).then(
      (ids) => {
        const now = explorer.getState();
        if (now.folder === folder && now.view === view) now.select(ids);
      },
      (error: unknown) => {
        explorer.getState().notify({ message: toNexusError(error).message });
      },
    );
  }
  return (
    <div className="flex shrink-0 flex-wrap items-center gap-2 px-3 py-1.5">
      <p role="status" className="min-w-0 flex-1 px-1 text-secondary">
        {status.running ? "Files with copies appear as they are found" : describe(status)}
      </p>
      <button
        type="button"
        disabled={!any}
        title="Selects every copy except the oldest of each file"
        onClick={selectExtra}
        className={TOOL}
      >
        Select extra copies
      </button>
      <button
        type="button"
        disabled={!chosen}
        onClick={() => void remove(false)}
        className={TOOL}
      >
        Move to Recycle Bin
      </button>
      {!status.running && (
        <button type="button" onClick={start} className={TOOL}>
          Compare again
        </button>
      )}
    </div>
  );
}

export function DuplicatesView() {
  const status = useIndex((s) => s.duplicates);
  const change = useIndex((s) => s.changeDuplicates);
  const notify = useExplorer((s) => s.notify);
  const folder = useExplorer((s) => s.folder);
  const filter = useExplorer((s) => s.view.filter);
  const [starting, setStarting] = useState(false);
  useFreshList(useIndexStore(), versionOf, true);
  const run = (request: Parameters<typeof change>[0]) => {
    setStarting(true);
    void change(request).then((error) => {
      setStarting(false);
      if (error) notify({ message: error.message });
    });
  };
  const start = () => {
    run({ kind: "start", folder: null });
  };
  if (!status) return null;
  if (!status.running && status.finishedMs === null) {
    return (
      <main className="flex min-h-0 flex-1 flex-col">
        <Message icon={Copy} title="Find copies of documents, images and videos">
          <p className="mt-1 text-secondary">
            Nexus compares the content of PDFs, documents, images and videos in your searchable
            places, not their names. Code, program files and files under{" "}
            {formatSize(status.leastBytes)} are left out. Nothing is removed unless you choose it.
          </p>
          <button
            type="button"
            disabled={starting}
            onClick={start}
            className="button-primary mt-4"
          >
            Compare files
          </button>
        </Message>
      </main>
    );
  }
  let list = null;
  if (folder?.status === "error") {
    list = (
      <Message role="alert" icon={Copy} title="The copies can’t be shown">
        <p className="mt-1 text-secondary">{folder.error.message}</p>
      </Message>
    );
  } else if (folder?.status === "ready" && folder.total > 0) {
    list = <FileList key={folder.listingId} folder={folder} />;
  } else if (folder?.status === "ready" && !status.running) {
    list = (
      <Message
        icon={CopyCheck}
        title={filter.trim() ? "No names match your filter" : "No copies left"}
      />
    );
  }
  return (
    <main className="flex min-h-0 min-w-0 flex-1 flex-col">
      <Tools status={status} start={start} />
      {status.running && (
        <Progress
          status={status}
          stop={() => {
            run({ kind: "stop" });
          }}
        />
      )}
      {list}
    </main>
  );
}
