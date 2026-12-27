import { type ReactNode, useEffect, useRef, useState } from "react";
import type { DocumentLayout, Entry } from "../../ipc/types";
import { useApi } from "../../state/context";

/** Pages that only rush by are not drawn. */
const SETTLE = 60;
/** Slightly resized windows use the same picture. */
const WIDTH_STEP = 160;

interface PieceProps {
  listingId: number;
  entryId: number;
  index: number;
  alt: string;
}

/** A picture in the document, fetched when it comes near the visible part. */
function Piece({ listingId, entryId, index, alt }: PieceProps) {
  const api = useApi();
  const box = useRef<HTMLDivElement>(null);
  const [near, setNear] = useState(false);
  const [url, setUrl] = useState<string | null>(null);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    const element = box.current;
    if (!element) return;
    const observer = new IntersectionObserver(
      (changes) => {
        setNear(changes.at(-1)?.isIntersecting ?? false);
      },
      { root: element.closest("[data-scroll]"), rootMargin: "100% 0px" },
    );
    observer.observe(element);
    return () => {
      observer.disconnect();
    };
  }, []);

  useEffect(() => {
    if (!near) return;
    let gone = false;
    let made: string | null = null;
    const pixels = (box.current?.clientWidth ?? 0) * devicePixelRatio;
    const width = Math.ceil(pixels / WIDTH_STEP) * WIDTH_STEP;
    const timer = window.setTimeout(() => {
      api.previewPiece({ entry: { listingId, entryId }, index, width }).then(
        (bytes) => {
          if (gone) return;
          made = URL.createObjectURL(new Blob([bytes]));
          setUrl(made);
        },
        () => {
          if (!gone) setFailed(true);
        },
      );
    }, SETTLE);
    return () => {
      gone = true;
      window.clearTimeout(timer);
      // Hundreds of pages would not fit into memory.
      if (made) URL.revokeObjectURL(made);
      setUrl(null);
    };
  }, [api, near, listingId, entryId, index]);

  return (
    <div ref={box} className="grid h-full w-full place-items-center">
      {url !== null && (
        <img
          src={url}
          alt={alt}
          draggable={false}
          onError={() => {
            setFailed(true);
          }}
          className="h-full w-full object-contain"
        />
      )}
      {failed && url === null && (
        <p className="text-meta text-paper-muted">This part can’t be shown.</p>
      )}
    </div>
  );
}

interface Props {
  listingId: number;
  entry: Entry;
  layout: DocumentLayout;
  truncated: boolean;
}

/** A document as it looks, on paper that is white in every theme. */
export function DocumentView({ listingId, entry, layout, truncated }: Props) {
  const piece = (index: number, alt: string): ReactNode => (
    <Piece listingId={listingId} entryId={entry.id} index={index} alt={alt} />
  );
  const count = layout.pages.length;
  return (
    <div
      role="document"
      aria-label={entry.name}
      data-scroll
      // Lets the keyboard scroll.
      tabIndex={0}
      className="min-w-0 flex-1 overflow-y-auto bg-desk px-6 py-5"
    >
      <div className="flex flex-col items-center gap-4">
        {layout.pages.map(({ width, height }, index) => (
          <div
            key={index}
            className="w-full bg-paper shadow-paper"
            style={{ aspectRatio: `${width} / ${height}`, maxWidth: width }}
          >
            {piece(index, `Page ${index + 1} of ${count}`)}
          </div>
        ))}
        {truncated && (
          <p className="text-meta text-secondary">
            This is the beginning. Open the file to see the rest.
          </p>
        )}
      </div>
    </div>
  );
}
