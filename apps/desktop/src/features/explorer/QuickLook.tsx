import { X } from "lucide-react";
import { type KeyboardEvent, useEffect, useId, useRef, useState } from "react";
import { FileIcon } from "../../components/FileIcon";
import { toNexusError } from "../../ipc/client";
import type { Entry, Preview } from "../../ipc/types";
import { categoryOf, formatDate, formatSize, typeLabel } from "../../lib/format";
import { useApi } from "../../state/context";
import { DocumentView } from "./DocumentView";

/** Holding an arrow key passes files without reading each of them. */
const SETTLE = 100;

type Shown =
  | { kind: "loading" }
  | { kind: "image"; url: string; still: boolean }
  | Exclude<Preview, { kind: "image" }>;

/** Known without looking into the file. */
function reasonAgainst(entry: Entry): string | null {
  if (entry.kind === "directory") return "Open the folder to see what is in it.";
  if (entry.cloudOnly) return "This file is stored online only. Open it to download it.";
  return null;
}

/** Mounted anew for every file. */
function Content({ listingId, entry, delay }: { listingId: number; entry: Entry; delay: number }) {
  const api = useApi();
  const against = reasonAgainst(entry);
  const [shown, setShown] = useState<Shown>(
    against ? { kind: "none", reason: against } : { kind: "loading" },
  );
  useEffect(() => {
    if (against) return;
    let gone = false;
    let url: string | null = null;
    const request = { entry: { listingId, entryId: entry.id } };
    const load = async (): Promise<Shown> => {
      const preview = await api.preview(request);
      if (preview.kind !== "image") return preview;
      const bytes = await api.previewImage(request);
      url = URL.createObjectURL(new Blob([bytes], { type: preview.type }));
      if (gone) URL.revokeObjectURL(url);
      return { kind: "image", url, still: preview.still };
    };
    const timer = window.setTimeout(() => {
      void load()
        .catch((error: unknown) => ({ kind: "none" as const, reason: toNexusError(error).message }))
        .then((next) => {
          if (!gone) setShown(next);
        });
    }, delay);
    return () => {
      gone = true;
      window.clearTimeout(timer);
      if (url) URL.revokeObjectURL(url);
    };
  }, [api, against, listingId, entry.id, delay]);

  if (shown.kind === "loading") {
    return (
      <p role="status" className="reveal-late m-auto text-secondary">
        Reading the file…
      </p>
    );
  }
  if (shown.kind === "none") {
    return (
      <div className="m-auto flex flex-col items-center gap-3 p-6 text-center">
        <FileIcon category={categoryOf(entry)} size={48} />
        <p role="status" className="text-secondary">
          {shown.reason}
        </p>
      </div>
    );
  }
  if (shown.kind === "image") {
    return (
      <figure className="flex min-w-0 flex-1 flex-col">
        <img
          src={shown.url}
          alt={shown.still ? `Picture from ${entry.name}` : entry.name}
          draggable={false}
          onError={() => {
            setShown({ kind: "none", reason: "Nexus can’t read this image." });
          }}
          className="m-auto min-h-0 max-w-full object-contain"
        />
        {shown.still && (
          <figcaption className="shrink-0 py-2 text-center text-meta text-secondary">
            This is one picture from the video. Open it to play it.
          </figcaption>
        )}
      </figure>
    );
  }
  if (shown.kind === "document") {
    return (
      <DocumentView
        listingId={listingId}
        entry={entry}
        layout={shown.layout}
        truncated={shown.truncated}
      />
    );
  }
  const notes = [
    shown.plain && "Only the text is shown, without its layout.",
    shown.truncated && "This is the beginning. Open the file to see the rest.",
  ].filter(Boolean);
  return (
    <div
      role="document"
      aria-label={`Text of ${entry.name}`}
      data-scroll
      // Lets the keyboard scroll.
      tabIndex={0}
      className="min-w-0 flex-1 overflow-y-auto px-6 py-4"
    >
      {notes.length > 0 && <p className="mb-3 text-meta text-muted">{notes.join(" ")}</p>}
      <pre
        dir="auto"
        className={`max-w-[90ch] whitespace-pre-wrap break-words text-primary select-text ${shown.plain ? "font-sans leading-relaxed" : "font-mono text-[12px]"}`}
      >
        {shown.text}
      </pre>
    </div>
  );
}

interface Props {
  listingId: number;
  /** Missing while its part of the list is loading. */
  entry: Entry | undefined;
  onMove: (step: number) => void;
  onOpen: (entry: Entry) => void;
  onClose: () => void;
}

/** Shows the selected file without opening it. */
export function QuickLook({ listingId, entry, onMove, onOpen, onClose }: Props) {
  const api = useApi();
  const dialog = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  const [moved, setMoved] = useState(false);
  useEffect(() => {
    const element = dialog.current;
    element?.showModal();
    element?.focus();
    return () => {
      element?.close();
    };
  }, []);
  useEffect(
    () => () => {
      // Ends by itself with Nexus, if this fails.
      api.closePreview().catch(() => undefined);
    },
    [api],
  );

  /** The arrow keys go to other files, so these are for long documents. */
  function scroll(key: string): boolean {
    const area = dialog.current?.querySelector("[data-scroll]");
    if (!area) return false;
    const page = area.clientHeight * 0.9;
    const top = {
      PageDown: area.scrollTop + page,
      PageUp: area.scrollTop - page,
      Home: 0,
      End: area.scrollHeight,
    }[key];
    if (top === undefined) return false;
    area.scrollTo({ top });
    return true;
  }

  function onKeyDown(event: KeyboardEvent) {
    if (event.ctrlKey || event.altKey || event.shiftKey) return;
    const onButton = event.target instanceof HTMLButtonElement;
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      setMoved(true);
      onMove(event.key === "ArrowDown" ? 1 : -1);
    } else if (event.key === " " && !onButton) {
      if (!event.repeat) onClose();
    } else if (event.key === "Enter" && !onButton) {
      if (entry) onOpen(entry);
    } else if (!scroll(event.key)) {
      return;
    }
    event.preventDefault();
  }

  const details = entry
    ? [
        typeLabel(entry),
        entry.size === null ? null : formatSize(entry.size),
        entry.modifiedMs === null ? null : `Modified ${formatDate(entry.modifiedMs)}`,
      ]
        .filter(Boolean)
        .join(", ")
    : "";
  return (
    <dialog
      ref={dialog}
      tabIndex={-1}
      aria-labelledby={titleId}
      onKeyDown={onKeyDown}
      onCancel={(event) => {
        event.preventDefault();
        onClose();
      }}
      onMouseDown={(event) => {
        // Only the area around the dialog belongs to the dialog itself.
        if (event.target === event.currentTarget) onClose();
      }}
      className="m-auto h-[min(1000px,calc(100vh-48px))] w-[min(1080px,calc(100vw-48px))] max-w-none overflow-hidden rounded-panel border border-border-strong bg-raised text-primary shadow-menu outline-none backdrop:bg-scrim"
    >
      <div className="flex h-full flex-col">
        <header className="flex shrink-0 items-center gap-3 border-b border-border py-2.5 pr-2.5 pl-4">
          <div className="min-w-0 flex-1">
            <h2 id={titleId} dir="auto" title={entry?.name} className="truncate font-semibold">
              {entry?.name ?? "Loading…"}
            </h2>
            <p className="truncate text-meta text-muted">{details}</p>
          </div>
          <button
            type="button"
            disabled={!entry}
            onClick={() => {
              if (entry) onOpen(entry);
            }}
            className="button-secondary"
          >
            Open
          </button>
          <button
            type="button"
            aria-label="Close"
            title="Close (Space)"
            onClick={onClose}
            className="grid size-7 place-items-center rounded-control text-secondary hover:bg-hover hover:text-primary"
          >
            <X size={15} strokeWidth={1.75} aria-hidden />
          </button>
        </header>
        <div className="flex min-h-0 flex-1 bg-surface">
          {entry && (
            <Content
              key={entry.id}
              listingId={listingId}
              entry={entry}
              delay={moved ? SETTLE : 0}
            />
          )}
        </div>
      </div>
    </dialog>
  );
}
