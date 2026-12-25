import { useState } from "react";
import { Dialog } from "../../components/Dialog";
import { FileIcon } from "../../components/FileIcon";
import type { Conflict, ConflictAction, ItemDetails, Operation } from "../../ipc/types";
import { categoryOf, formatDate, formatSize } from "../../lib/format";
import { useOperations } from "../../state/context";

function Side({ title, name, item }: { title: string; name: string; item: ItemDetails }) {
  const dot = name.lastIndexOf(".");
  const extension = dot > 0 ? name.slice(dot + 1).toLowerCase() : "";
  return (
    <div className="flex min-w-0 flex-1 items-center gap-3 rounded-control bg-field p-3">
      <FileIcon category={categoryOf({ kind: item.kind, extension, link: false })} size={20} />
      <div className="min-w-0">
        <h3 className="text-primary">{title}</h3>
        <p className="text-meta">{item.size === null ? "Folder" : formatSize(item.size)}</p>
        <p className="text-meta">{formatDate(item.modifiedMs)}</p>
      </div>
    </div>
  );
}

function ConflictDialog({ operation, conflict }: { operation: Operation; conflict: Conflict }) {
  const resolve = useOperations((s) => s.resolve);
  const cancel = useOperations((s) => s.cancel);
  const [all, setAll] = useState(false);
  const { totalItems, doneItems, skipped, failed } = operation;
  const more = totalItems - doneItems - skipped - failed > 1;
  const answer = (action: ConflictAction) => () =>
    void resolve(operation.id, conflict, action, all && more);
  return (
    <Dialog
      title={`${operation.destination ?? "The folder"} already has “${conflict.name}”`}
      onClose={() => void cancel(operation.id)}
      actions={
        <>
          <button type="button" onClick={answer("keepBoth")} className="button-primary">
            Keep both
          </button>
          <button type="button" onClick={answer("replace")} className="button-secondary">
            Replace
          </button>
          <button type="button" onClick={answer("skip")} className="button-secondary">
            Skip
          </button>
          <button
            type="button"
            onClick={() => void cancel(operation.id)}
            className="button-secondary mr-auto"
          >
            Stop
          </button>
        </>
      }
    >
      <div className="flex gap-2">
        <Side title="New" name={conflict.name} item={conflict.incoming} />
        <Side title="Already there" name={conflict.name} item={conflict.existing} />
      </div>
      <p className="mt-3">Replace moves the one already there to the Recycle Bin.</p>
      {more && (
        <label className="mt-3 flex items-center gap-2 text-primary">
          <input
            type="checkbox"
            checked={all}
            onChange={(event) => {
              setAll(event.target.checked);
            }}
            className="size-4 accent-accent-solid"
          />
          Do this for every item that already exists
        </label>
      )}
    </Dialog>
  );
}

export function OperationDialogs() {
  const waiting = useOperations((s) => s.running.find((operation) => operation.conflict));
  const deletion = useOperations((s) => s.deletion);
  const answerDeletion = useOperations((s) => s.answerDeletion);
  const closing = useOperations((s) => s.closing);
  const answerClosing = useOperations((s) => s.answerClosing);
  const [stopping, setStopping] = useState(false);

  if (closing) {
    return (
      <Dialog
        key="closing"
        title="Files are still being changed"
        onClose={() => void answerClosing(false)}
        actions={
          <>
            <button
              type="button"
              onClick={() => void answerClosing(false)}
              className="button-primary"
            >
              Keep open
            </button>
            <button
              type="button"
              disabled={stopping}
              onClick={() => {
                setStopping(true);
                void answerClosing(true).finally(() => {
                  setStopping(false);
                });
              }}
              className="button-secondary"
            >
              {stopping ? "Stopping…" : "Stop and close"}
            </button>
          </>
        }
      >
        <p>Closing stops the work. Items that are already done stay where they are.</p>
      </Dialog>
    );
  }
  if (waiting?.conflict) {
    return (
      <ConflictDialog
        key={`${waiting.id}-${waiting.conflict.id}`}
        operation={waiting}
        conflict={waiting.conflict}
      />
    );
  }
  if (deletion) {
    const count = deletion.ids.length.toLocaleString("en-US");
    return (
      <Dialog
        key="deletion"
        title={
          deletion.name === null
            ? `Permanently delete ${count} items?`
            : `Permanently delete “${deletion.name}”?`
        }
        onClose={() => void answerDeletion(false)}
        actions={
          <>
            <button
              type="button"
              onClick={() => void answerDeletion(false)}
              className="button-secondary"
            >
              Keep
            </button>
            <button
              type="button"
              onClick={() => void answerDeletion(true)}
              className="button-danger"
            >
              Delete permanently
            </button>
          </>
        }
      >
        <p>This skips the Recycle Bin and can’t be undone.</p>
      </Dialog>
    );
  }
  return null;
}
