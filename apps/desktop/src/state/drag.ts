import { create } from "zustand";
import type { DragEffect } from "../ipc/types";
import type { FileCategory } from "../lib/format";

/** What the user drags out of a list of Nexus. */
export interface OwnDrag {
  listingId: number;
  ids: ReadonlySet<number>;
  /** Of the item under the pointer. */
  name: string;
  category: FileCategory;
}

interface DragState {
  /** Set from the start of a drag in Nexus until its end. */
  own: OwnDrag | null;
  /** Files are over the window. Only their number is known. */
  over: { count: number; effect: DragEffect; folder: string | null } | null;
  begin: (own: OwnDrag) => void;
  end: () => void;
  show: (over: DragState["over"]) => void;
}

/** There is one pointer, so one drag. */
export const useDrag = create<DragState>()((set) => ({
  own: null,
  over: null,
  begin: (own) => {
    set({ own });
  },
  end: () => {
    set({ own: null, over: null });
  },
  show: (over) => {
    set({ over });
  },
}));
