import { ArrowRight } from "lucide-react";
import { useState } from "react";
import { Dialog } from "../../components/Dialog";
import type { DownloadsChange, Proposal } from "../../ipc/types";
import { describeSource } from "../../state/downloads";
import { useDownloads } from "../../state/context";

interface ItemProps {
  proposal: Proposal;
  busy: boolean;
  run: (kind: "accept" | "dismiss", ids: number[]) => void;
}

function Item({ proposal: { id, name, folder, source, note }, busy, run }: ItemProps) {
  const { text, reason } = describeSource(source);
  return (
    <li className="flex items-start gap-3 border-t border-border py-2.5 first:border-t-0">
      <div className="min-w-0 flex-1">
        <p dir="auto" title={name} className="truncate text-primary">
          {name}
        </p>
        <p className="flex items-center gap-1 text-meta text-muted">
          <span title={reason} className="shrink-0">
            {text}
          </span>
          <ArrowRight size={12} role="img" aria-label="to" className="shrink-0" />
          <span title={folder} className="truncate">
            {folder}
          </span>
        </p>
        {note && <p className="text-meta">{note}</p>}
      </div>
      <button
        type="button"
        disabled={busy}
        aria-label={`Move ${name} to ${folder}`}
        onClick={() => {
          run("accept", [id]);
        }}
        className="button-secondary"
      >
        Move
      </button>
      <button
        type="button"
        disabled={busy}
        aria-label={`Leave ${name} where it is`}
        onClick={() => {
          run("dismiss", [id]);
        }}
        className="button-secondary"
      >
        Leave
      </button>
    </li>
  );
}

export function ReviewDialog({ close }: { close: () => void }) {
  const status = useDownloads((s) => s.status);
  const change = useDownloads((s) => s.change);
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);
  const proposals = status?.proposals ?? [];
  const waiting = status?.waiting ?? 0;
  const run = (kind: "accept" | "dismiss", ids: number[]) => {
    setBusy(true);
    void change({ kind, ids } satisfies DownloadsChange).then((error) => {
      setFailure(error?.message ?? null);
      setBusy(false);
    });
  };
  const all = proposals.map(({ id }) => id);
  return (
    <Dialog
      title="Review downloads"
      onClose={close}
      actions={
        <>
          <button type="button" onClick={close} className="button-primary">
            Close
          </button>
          {proposals.length > 1 && (
            <div className="mr-auto flex gap-2">
              <button
                type="button"
                disabled={busy}
                onClick={() => {
                  run("accept", all);
                }}
                className="button-secondary"
              >
                Move all {all.length.toLocaleString("en-US")}
              </button>
              <button
                type="button"
                disabled={busy}
                onClick={() => {
                  run("dismiss", all);
                }}
                className="button-secondary"
              >
                Leave all
              </button>
            </div>
          )}
        </>
      }
    >
      {proposals.length === 0 ? (
        <p>Nothing is waiting. Suggestions from your rules appear here.</p>
      ) : (
        <p>
          Your rules suggest these folders inside your downloads folder. Files are never replaced, and
          every move can be undone.
        </p>
      )}
      {failure && (
        <p role="alert" className="mt-2 text-danger">
          {failure}
        </p>
      )}
      <ul className="mt-2">
        {proposals.map((proposal) => (
          <Item key={proposal.id} proposal={proposal} busy={busy} run={run} />
        ))}
      </ul>
      {waiting > proposals.length && (
        <p className="text-meta text-muted">
          {(waiting - proposals.length).toLocaleString("en-US")} more follow after these.
        </p>
      )}
    </Dialog>
  );
}
