import { Copy, FolderInput } from "lucide-react";
import { type RefObject, useLayoutEffect } from "react";
import { FileIcon } from "../../components/FileIcon";
import { useDrag } from "../../state/drag";
import { lastName } from "../../state/explorer";

/** Next to the pointer, not below it. */
const GAP = 14;
const MARGIN = 8;

export interface Point {
  x: number;
  y: number;
}

/** Puts the card next to the pointer, inside the window. */
export function place(card: HTMLElement | null, { x, y }: Point) {
  if (!card) return;
  const { offsetWidth: width, offsetHeight: height } = card;
  const left = Math.min(x + GAP, innerWidth - width - MARGIN);
  const below = y + GAP;
  const top = below + height + MARGIN > innerHeight ? y - height - GAP : below;
  card.style.transform = `translate(${Math.max(MARGIN, left)}px, ${Math.max(MARGIN, top)}px)`;
}

/** Follows the pointer and says what letting go of the files would do. */
export function DragCard({ card, at }: { card: RefObject<HTMLDivElement | null>; at: RefObject<Point> }) {
  const own = useDrag((s) => s.own);
  const over = useDrag((s) => s.over);
  useLayoutEffect(() => {
    place(card.current, at.current);
  }, [card, at, own, over]);
  if (!over) return null;
  const { count, effect, folder } = over;
  const items = `${count.toLocaleString("en-US")} ${count === 1 ? "item" : "items"}`;
  const what = own && count === 1 ? own.name : items;
  const active = effect !== "none" && folder !== null;
  const action = active
    ? `${effect === "move" ? "Move" : "Copy"} to ${lastName(folder)}`
    : "Drop on a folder";
  const Icon = effect === "move" ? FolderInput : Copy;
  return (
    <div
      ref={card}
      data-spot="drag"
      className="pointer-events-none fixed top-0 left-0 z-[60] max-w-72 will-change-transform"
    >
      {count > 1 && (
        <div className="absolute inset-0 translate-x-1.5 translate-y-1.5 rounded-panel border border-border-strong bg-raised" />
      )}
      <div className="relative flex items-center gap-2.5 rounded-panel border border-border-strong bg-raised py-2 pr-3.5 pl-2.5 shadow-menu">
        <span className={`relative shrink-0 ${count > 1 ? "mr-1.5" : ""}`}>
          <FileIcon category={own?.category ?? "other"} size={28} />
          {count > 1 && (
            <span
              aria-hidden
              className="absolute -top-1.5 -right-2 min-w-4 rounded-full bg-accent-solid px-1 text-center text-[10px] leading-4 font-semibold text-accent-solid-text"
            >
              {count > 999 ? "999+" : count}
            </span>
          )}
        </span>
        <span className="min-w-0">
          <span dir="auto" className="block truncate font-semibold">
            {what}
          </span>
          <span
            role="status"
            className={`flex items-center gap-1 text-meta ${active ? "text-accent" : "text-secondary"}`}
          >
            {active && <Icon size={12} strokeWidth={2} aria-hidden className="shrink-0" />}
            <span className="truncate">{action}</span>
          </span>
          {active && effect === "move" && (
            <span className="block text-meta text-muted">Hold Ctrl to copy</span>
          )}
        </span>
      </div>
    </div>
  );
}
