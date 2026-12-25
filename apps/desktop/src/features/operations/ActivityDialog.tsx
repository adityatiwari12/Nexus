import { useEffect, useState } from "react";
import { Dialog } from "../../components/Dialog";
import { type NexusApi, toNexusError } from "../../ipc/client";
import type { Operation } from "../../ipc/types";
import { formatDate } from "../../lib/format";
import { describeResult } from "../../lib/operations";
import { useOperations } from "../../state/context";

const SHOWN_FAILURES = 5;

function Item({ operation, onUndo }: { operation: Operation; onUndo: () => void }) {
  const { failures, failed, state } = operation;
  const more = failed - Math.min(failures.length, SHOWN_FAILURES);
  return (
    <li className="flex items-start gap-3 border-t border-border py-2.5 first:border-t-0">
      <div className="min-w-0 flex-1">
        <p className="break-words text-primary">{describeResult(operation)}</p>
        <p className="text-meta text-muted">{formatDate(operation.finishedMs)}</p>
        {state === "interrupted" && (
          <p className="mt-1">
            Check the folders involved. An unfinished copy may be left with a name ending in
            .nexus-partial.
          </p>
        )}
        {failed > 1 && (
          <ul className="mt-1">
            {failures.slice(0, SHOWN_FAILURES).map(({ name, error }, index) => (
              // The list never changes, and names can repeat.
              <li key={index} className="break-words">
                “{name}”: {error.message}
              </li>
            ))}
            {more > 0 && <li>And {more.toLocaleString("en-US")} more</li>}
          </ul>
        )}
      </div>
      {operation.canUndo && (
        <button type="button" onClick={onUndo} className="button-secondary">
          Undo
        </button>
      )}
    </li>
  );
}

type History =
  | { status: "loading" }
  | { status: "ready"; operations: Operation[] }
  | { status: "error"; message: string };

export function ActivityDialog({ api, close }: { api: NexusApi; close: () => void }) {
  const undo = useOperations((s) => s.undo);
  const [history, setHistory] = useState<History>({ status: "loading" });
  useEffect(() => {
    let current = true;
    api.operationHistory().then(
      (operations) => {
        if (current) setHistory({ status: "ready", operations });
      },
      (error: unknown) => {
        if (current) setHistory({ status: "error", message: toNexusError(error).message });
      },
    );
    return () => {
      current = false;
    };
  }, [api]);
  const operations = history.status === "ready" ? history.operations : [];
  return (
    <Dialog
      title="Activity"
      onClose={close}
      actions={
        <>
          <button type="button" onClick={close} className="button-primary">
            Close
          </button>
          {operations.length > 0 && (
            <button
              type="button"
              title="Forgets these entries. They can no longer be undone."
              onClick={() => {
                api.clearOperationHistory().then(
                  () => {
                    setHistory({ status: "ready", operations: [] });
                  },
                  (error: unknown) => {
                    setHistory({ status: "error", message: toNexusError(error).message });
                  },
                );
              }}
              className="button-secondary mr-auto"
            >
              Clear history
            </button>
          )}
        </>
      }
    >
      {history.status === "error" && <p role="alert">{history.message}</p>}
      {history.status === "ready" && operations.length === 0 && (
        <p>Copies, moves, renames and deletions you make in Nexus appear here.</p>
      )}
      <ul>
        {operations.map((operation) => (
          <Item
            key={operation.id}
            operation={operation}
            onUndo={() => {
              close();
              void undo(operation.id);
            }}
          />
        ))}
      </ul>
    </Dialog>
  );
}
