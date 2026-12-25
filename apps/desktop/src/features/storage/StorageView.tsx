import { ArrowUp, FolderSearch } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { FileIcon } from "../../components/FileIcon";
import { toNexusError } from "../../ipc/client";
import type { NexusError, StorageItem, StorageReport } from "../../ipc/types";
import { categoryOf, formatSize } from "../../lib/format";
import { useApi, useExplorer, useIndex } from "../../state/context";
import { lastName } from "../../state/explorer";
import { describeIndex } from "../../state/searchIndex";
import { Message } from "../explorer/Message";

/** While many files change, sizes are added up this often. */
const INTERVAL = 2000;

const files = (n: number) => `${n.toLocaleString("en-US")} ${n === 1 ? "file" : "files"}`;

type Result = StorageReport | NexusError;

function useReport(path: string | null): Result | null {
  const api = useApi();
  const generation = useIndex((s) => (s.status?.loaded ? s.status.generation : null));
  const [shown, setShown] = useState<{ path: string | null; result: Result } | null>(null);
  const last = useRef({ path, at: -Infinity });
  useEffect(() => {
    if (generation === null) return;
    let current = true;
    const wait = last.current.path === path ? last.current.at + INTERVAL - performance.now() : 0;
    const timer = window.setTimeout(
      () => {
        last.current = { path, at: performance.now() };
        const show = (result: Result) => {
          if (current) setShown({ path, result });
        };
        api.storage(path).then(show, (error: unknown) => {
          show(toNexusError(error));
        });
      },
      Math.max(0, wait),
    );
    return () => {
      current = false;
      window.clearTimeout(timer);
    };
  }, [api, path, generation]);
  return shown?.path === path ? shown.result : null;
}

const iconOf = ({ name, directory }: StorageItem) =>
  categoryOf({
    kind: directory ? "directory" : "file",
    link: false,
    extension: name.includes(".") ? (name.split(".").at(-1) ?? "").toLowerCase() : "",
  });

function Row({ item, largest, open }: { item: StorageItem; largest: number; open: () => void }) {
  const share = largest > 0 ? (item.bytes / largest) * 100 : 0;
  return (
    <li>
      <button
        type="button"
        title={item.path}
        onClick={open}
        className="grid h-9 w-full grid-cols-[16px_minmax(0,1fr)_minmax(60px,200px)_80px_100px] items-center gap-3 rounded-control px-3 text-left hover:bg-hover active:bg-pressed @max-[560px]:grid-cols-[16px_minmax(0,1fr)_80px]"
      >
        <FileIcon category={iconOf(item)} />
        <span dir="auto" className="truncate">
          {lastName(item.name)}
        </span>
        <span aria-hidden className="block h-1.5 @max-[560px]:hidden">
          <span
            className="share-bar block h-full min-w-px rounded-full bg-accent-solid"
            style={{ width: `${share}%` }}
          />
        </span>
        <span className="text-right text-meta">{formatSize(item.bytes)}</span>
        <span className="text-right text-meta text-muted @max-[560px]:hidden">
          {item.directory && files(item.files)}
        </span>
      </button>
    </li>
  );
}

interface Props {
  path: string | null;
  showLocations: () => void;
}

/** What takes up space, as far as the search index knows. */
export function StorageView({ path, showLocations }: Props) {
  const result = useReport(path);
  const showStorage = useExplorer((s) => s.showStorage);
  const showDuplicates = useExplorer((s) => s.showDuplicates);
  const navigate = useExplorer((s) => s.navigate);
  const reveal = useExplorer((s) => s.reveal);
  const incomplete = useIndex((s) => describeIndex(s.status));
  const empty = useIndex((s) => s.status?.loaded === true && s.status.roots.length === 0);
  if (empty || (result && "code" in result)) {
    return (
      <main className="flex min-h-0 flex-1 flex-col">
        <Message icon={FolderSearch} title={empty ? "Choose what to look at" : "No sizes here"}>
          <p className="mt-1 text-secondary">
            {result && "code" in result && !empty
              ? result.message
              : "Nexus adds up the sizes of files in places you make searchable."}
          </p>
          <button type="button" onClick={showLocations} className="button-primary mt-4">
            Searchable places
          </button>
        </Message>
      </main>
    );
  }
  if (!result) {
    return <p className="reveal-late mx-auto mt-[20vh] text-secondary">Adding up sizes…</p>;
  }
  const { items, parent, leftOut } = result;
  return (
    <main className="min-h-0 flex-1 overflow-y-auto">
      <div className="flex max-w-4xl flex-col px-1.5 py-3">
        <header className="mb-2 flex items-start gap-2 px-3">
          {path !== null && (
            <button
              type="button"
              aria-label="Sizes one level up"
              title="Sizes one level up"
              onClick={() => void showStorage(parent)}
              className="flex size-7 shrink-0 items-center justify-center rounded-control hover:bg-hover"
            >
              <ArrowUp size={16} strokeWidth={1.75} aria-hidden />
            </button>
          )}
          <div className="min-w-0 flex-1">
            <h1 title={path ?? undefined} className="truncate text-[14px] leading-7 font-semibold">
              {path === null ? "All searchable places" : lastName(path)}
            </h1>
            <p role="status" className="text-secondary">
              {formatSize(result.bytes)} in {files(result.files)}
              {incomplete && `. ${incomplete}`}
            </p>
          </div>
          {path !== null && (
            <button type="button" onClick={() => void navigate(path)} className="button-secondary">
              Open folder
            </button>
          )}
          <button type="button" onClick={() => void showDuplicates()} className="button-secondary">
            Find duplicates
          </button>
        </header>
        <ul aria-label="What takes up space">
          {items.map((item) => (
            <Row
              key={item.path}
              item={item}
              largest={items[0]?.bytes ?? 0}
              open={() => void (item.directory ? showStorage(item.path) : reveal(path ?? "", item.name))}
            />
          ))}
        </ul>
        <p className="px-3 pt-3 text-meta text-muted">
          {leftOut > 0 && `${leftOut.toLocaleString("en-US")} smaller items are not shown. `}
          Files that are stored online only count as nothing.
        </p>
      </div>
    </main>
  );
}
