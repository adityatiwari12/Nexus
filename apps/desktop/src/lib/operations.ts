import type { Operation, OperationKind } from "../ipc/types";
import { formatSize } from "./format";

const VERBS: Record<OperationKind, { doing: string; done: string; stem: string }> = {
  copy: { doing: "Copying", done: "Copied", stem: "copied" },
  move: { doing: "Moving", done: "Moved", stem: "moved" },
  recycle: { doing: "Recycling", done: "Moved", stem: "recycled" },
  delete: { doing: "Deleting", done: "Permanently deleted", stem: "deleted" },
  rename: { doing: "Renaming", done: "Renamed", stem: "renamed" },
  createFolder: { doing: "Creating", done: "Created", stem: "created" },
  undo: { doing: "Undoing changes to", done: "Undid changes to", stem: "undone" },
};

const items = (count: number) =>
  `${count.toLocaleString("en-US")} ${count === 1 ? "item" : "items"}`;

function subject(operation: Operation, count: number): string {
  return operation.totalItems === 1 ? `“${operation.name}”` : items(count);
}

function place({ kind, destination }: Operation): string {
  if (kind === "recycle") return " to the Recycle Bin";
  if (kind === "rename" && destination) return ` to “${destination}”`;
  return destination ? ` to ${destination}` : "";
}

export function describeProgress(operation: Operation): string {
  const { kind, totalItems, state } = operation;
  if (state === "queued") return `Waiting: ${subject(operation, totalItems)}`;
  const to = kind === "copy" || kind === "move" ? place(operation) : "";
  return `${VERBS[kind].doing} ${subject(operation, totalItems)}${to}`;
}

/** Null while the total is unknown. */
export function progressOf({ totalBytes, doneBytes, totalItems, doneItems }: Operation): number | null {
  if (totalBytes > 0) return Math.min(1, doneBytes / totalBytes);
  return totalItems > 1 ? doneItems / totalItems : null;
}

export function describeAmount({ totalBytes, doneBytes, totalItems, doneItems }: Operation): string {
  if (totalBytes > 0) return `${formatSize(doneBytes)} of ${formatSize(totalBytes)}`;
  return totalItems > 1
    ? `${doneItems.toLocaleString("en-US")} of ${totalItems.toLocaleString("en-US")}`
    : "";
}

/** One sentence about a finished operation. Never claims more than happened. */
export function describeResult(operation: Operation): string {
  const { kind, state, doneItems, totalItems, failed, failures } = operation;
  const { done, stem } = VERBS[kind];
  const [first] = failures;
  const why = first && failed === 1 ? ` “${first.name}”: ${first.error.message}` : "";
  const count = doneItems.toLocaleString("en-US");
  const nothing =
    totalItems === 1
      ? `“${operation.name}” was not ${stem}.`
      : `None of the ${items(totalItems)} were ${stem}.`;
  switch (state) {
    case "succeeded":
      return `${done} ${subject(operation, doneItems)}${place(operation)}`;
    case "partial":
      if (doneItems === totalItems) {
        return `${done} ${subject(operation, doneItems)}${place(operation)}, except ${items(failed)} inside.${why}`;
      }
      return `${done} ${count} of ${items(totalItems)}${place(operation)}.${why}`;
    case "failed":
      return totalItems === 1 && first
        ? `${nothing} ${first.error.message}`
        : `${nothing}${why}`;
    case "cancelled":
      return doneItems === 0
        ? nothing
        : `Stopped. ${count} of ${items(totalItems)} ${doneItems === 1 ? "was" : "were"} ${stem}.`;
    case "interrupted":
      return `Nexus closed while ${VERBS[kind].doing.toLowerCase()} ${subject(operation, totalItems)}.`;
    default:
      return describeProgress(operation);
  }
}
