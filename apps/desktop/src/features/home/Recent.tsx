import { useEffect, useRef, useState } from "react";
import { FileIcon } from "../../components/FileIcon";
import type { DirectoryPage, Entry } from "../../ipc/types";
import { categoryOf, formatDate } from "../../lib/format";
import { useApi, useExplorer, useIndex } from "../../state/context";
import { lastName } from "../../state/explorer";
import { Section } from "./Section";

/** Only what people work with: nobody looks for the log of an updater. */
const RECENT = "my files from last 30 days";
const SHOWN = 8;
/** Among this many, other folders are looked for. */
const CANDIDATES = 100;
/** Unpacking an archive must not push out everything else. */
const PER_FOLDER = 3;
/** While many files change, the list is read this often. */
const INTERVAL = 2000;

/** The newest, with few from the same folder unless there is nothing else. */
export function pickRecent(entries: readonly Entry[]): Entry[] {
  const seen = new Map<string | null, number>();
  const extra: Entry[] = [];
  const picked = entries.filter((entry) => {
    const count = (seen.get(entry.folder) ?? 0) + 1;
    seen.set(entry.folder, count);
    if (count > PER_FOLDER) extra.push(entry);
    return count <= PER_FOLDER;
  });
  const shown = new Set([...picked, ...extra].slice(0, SHOWN));
  return entries.filter((entry) => shown.has(entry));
}

function useRecent(): DirectoryPage | null {
  const api = useApi();
  const [page, setPage] = useState<DirectoryPage | null>(null);
  const generation = useIndex((s) =>
    s.status?.loaded && s.status.roots.length > 0 ? s.status.generation : null,
  );
  const last = useRef(-Infinity);
  useEffect(() => {
    if (generation === null) return;
    const requestId = crypto.randomUUID();
    const wait = last.current + INTERVAL - performance.now();
    let current = true;
    const timer = window.setTimeout(
      () => {
        last.current = performance.now();
        const view = {
          sort: "relevance",
          direction: "ascending",
          showHidden: false,
          filter: "",
        } as const;
        // Home is complete without it, and Search explains what is wrong.
        api.search({ requestId, text: RECENT, scope: null, view, pageSize: CANDIDATES }).then(
          (result) => {
            if (current) setPage(result.page);
          },
          () => undefined,
        );
      },
      Math.max(0, wait),
    );
    return () => {
      current = false;
      window.clearTimeout(timer);
    };
  }, [api, generation]);
  return generation === null ? null : page;
}

/** The user's files that changed last, in the places that are searchable. */
export function Recent() {
  const page = useRecent();
  const open = useExplorer((s) => s.open);
  const search = useExplorer((s) => s.search);
  if (!page || page.entries.length === 0) return null;
  return (
    <Section
      title="Recently changed"
      action={
        <button
          type="button"
          onClick={() => void search(RECENT)}
          className="h-6 rounded-control px-2 text-meta text-secondary hover:bg-hover hover:text-primary"
        >
          Show all
        </button>
      }
    >
      <ul>
        {pickRecent(page.entries).map((entry) => (
          <li key={entry.id}>
            <button
              type="button"
              title={`${entry.folder ?? ""}\\${entry.name}`}
              onClick={() =>
                void open({ listingId: page.listingId, entryId: entry.id }, entry.name)
              }
              className="grid h-8 w-full grid-cols-[16px_minmax(0,1fr)_minmax(0,160px)_150px] items-center gap-3 rounded-control px-3 text-left hover:bg-hover active:bg-pressed @max-[560px]:grid-cols-[16px_minmax(0,1fr)_150px]"
            >
              <FileIcon category={categoryOf(entry)} />
              <span dir="auto" className="truncate">
                {entry.name}
              </span>
              <span className="truncate text-meta text-secondary @max-[560px]:hidden">
                {lastName(entry.folder ?? "")}
              </span>
              <span className="text-right text-meta text-secondary">
                {formatDate(entry.modifiedMs)}
              </span>
            </button>
          </li>
        ))}
      </ul>
    </Section>
  );
}
