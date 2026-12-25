import { CircleAlert, CircleCheck, X } from "lucide-react";
import { useEffect, useState } from "react";
import { IconButton } from "../../components/IconButton";
import type { Operation } from "../../ipc/types";
import {
  describeAmount,
  describeProgress,
  describeResult,
  progressOf,
} from "../../lib/operations";
import { useOperations } from "../../state/context";

const BAR =
  "mx-3 mb-2 flex shrink-0 items-center gap-2.5 rounded-panel border border-border-strong bg-raised py-1.5 pr-1.5 pl-3";
const SUCCESS_VISIBLE_MS = 8000;

function Running({ operation, waiting }: { operation: Operation; waiting: number }) {
  const cancel = useOperations((s) => s.cancel);
  const [stopping, setStopping] = useState(false);
  const progress = progressOf(operation);
  const label = describeProgress(operation);
  return (
    <div className={`${BAR} reveal-late`}>
      <div className="min-w-0 flex-1">
        <div className="flex items-baseline gap-3">
          <p className="min-w-0 truncate">{label}</p>
          <p className="ml-auto shrink-0 text-meta text-secondary">
            {describeAmount(operation)}
            {waiting > 0 && ` (${waiting} waiting)`}
          </p>
        </div>
        <div
          role="progressbar"
          aria-label={label}
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={progress === null ? undefined : Math.round(progress * 100)}
          className="mt-1 h-1 overflow-hidden rounded-full bg-pressed"
        >
          <div
            className="h-full origin-left bg-accent-solid"
            style={{ transform: `scaleX(${progress ?? 0})` }}
          />
        </div>
      </div>
      <button
        type="button"
        disabled={stopping}
        onClick={() => {
          setStopping(true);
          void cancel(operation.id);
        }}
        className="button-secondary"
      >
        {stopping ? "Stopping…" : "Stop"}
      </button>
    </div>
  );
}

function Outcome({ operation, showDetails }: { operation: Operation; showDetails: () => void }) {
  const undo = useOperations((s) => s.undo);
  const dismiss = useOperations((s) => s.dismissOutcome);
  const good = operation.state === "succeeded";
  useEffect(() => {
    if (!good) return;
    const timer = setTimeout(dismiss, SUCCESS_VISIBLE_MS);
    return () => {
      clearTimeout(timer);
    };
  }, [good, dismiss]);
  const unrecyclable = operation.failures.some(({ error }) => error.code === "RECYCLE_UNAVAILABLE");
  return (
    <div role={good ? "status" : "alert"} className={BAR}>
      {good ? (
        <CircleCheck size={16} strokeWidth={1.75} aria-hidden className="shrink-0 text-accent" />
      ) : (
        <CircleAlert size={16} strokeWidth={1.75} aria-hidden className="shrink-0 text-warning" />
      )}
      <p className="min-w-0 flex-1 break-words">
        {describeResult(operation)}
        {unrecyclable && " To delete without the Recycle Bin, press Shift+Delete."}
      </p>
      {operation.failed > 1 && (
        <button type="button" onClick={showDetails} className="button-secondary">
          Details
        </button>
      )}
      {operation.canUndo && (
        <button type="button" onClick={() => void undo(operation.id)} className="button-secondary">
          Undo
        </button>
      )}
      <IconButton icon={X} label="Dismiss" onClick={dismiss} />
    </div>
  );
}

export function OperationBar({ showDetails }: { showDetails: () => void }) {
  const running = useOperations((s) => s.running);
  const outcome = useOperations((s) => s.outcome);
  const current = running.find(({ state }) => state !== "queued") ?? running[0];
  return (
    <>
      {outcome && <Outcome key={outcome.id} operation={outcome} showDetails={showDetails} />}
      {current && (
        <Running key={current.id} operation={current} waiting={running.length - 1} />
      )}
    </>
  );
}
