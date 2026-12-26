/** What became of one file a pane asked a thumbnail of. */
export type ThumbnailAnswer =
  | { kind: "none" }
  | { kind: "image"; image: Uint8Array<ArrayBuffer> }
  /** The length of a video. Null: it does not say. */
  | { kind: "duration"; ms: number | null };

/** Reads what `thumbnail_message` in `commands.rs` writes. */
export function readThumbnail(message: ArrayBuffer): { id: number; answer: ThumbnailAnswer } {
  const view = new DataView(message);
  const id = view.getUint32(0, true);
  const kind = view.getUint32(4, true);
  if (kind === 1) return { id, answer: { kind: "image", image: new Uint8Array(message, 8) } };
  if (kind !== 2) return { id, answer: { kind: "none" } };
  const ms = view.getFloat64(8, true);
  return { id, answer: { kind: "duration", ms: ms < 0 ? null : ms } };
}
