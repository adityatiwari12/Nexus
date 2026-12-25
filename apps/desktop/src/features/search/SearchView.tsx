import { CircleSlash, FolderSearch, Search, SearchX, Star } from "lucide-react";
import { useEffect, useRef } from "react";
import {
  type PlacesState,
  useExplorer,
  useExplorerStore,
  useIndex,
  useIndexStore,
} from "../../state/context";
import { lastName, type ReadyFolder, type Route } from "../../state/explorer";
import { sameSearch, usePreferences } from "../../state/preferences";
import { coverageOf, describeSearch, type IndexState } from "../../state/searchIndex";
import { FileList } from "../explorer/FileList";
import { Message } from "../explorer/Message";
import { Chips } from "./Chips";
import { LocationChoices } from "./LocationChoices";

type SearchRoute = Extract<Route, { kind: "search" }>;

/** Results are looked up again at most this often while files change. */
const REFRESH_INTERVAL = 1000;

const EXAMPLES = [
  "PDFs from last week",
  "images larger than 5 MB",
  "budget modified this month",
  "screenshots from yesterday",
];

/** Changes whenever results could differ. */
const versionOf = ({ status, content }: IndexState) =>
  `${String(status?.generation)} ${String(content?.generation)}`;

/** Follows changes to the index without disturbing what the user is doing. */
function useFreshResults(text: string) {
  const explorer = useExplorerStore();
  const index = useIndexStore();
  useEffect(() => {
    if (!text.trim()) return;
    let timer: number | undefined;
    let seen = versionOf(index.getState());
    let refreshed = -Infinity;
    const refresh = () => {
      timer = undefined;
      const { renamingId, refresh: again, folder } = explorer.getState();
      const busy =
        folder?.status === "loading" ||
        renamingId !== null ||
        document.querySelector("[role=menu], dialog[open]");
      if (busy) {
        timer = window.setTimeout(refresh, REFRESH_INTERVAL);
        return;
      }
      refreshed = performance.now();
      void again();
    };
    const unsubscribe = index.subscribe((state) => {
      if (versionOf(state) === seen) return;
      seen = versionOf(state);
      // One change shows at once; many in a row show together.
      const wait = refreshed + REFRESH_INTERVAL - performance.now();
      timer ??= window.setTimeout(refresh, Math.max(0, wait));
    });
    return () => {
      unsubscribe();
      window.clearTimeout(timer);
    };
  }, [explorer, index, text]);
  // A tab may have been out of view while files changed.
  const returned = useRef(false);
  useEffect(() => {
    if (returned.current) return;
    returned.current = true;
    const { folder, refresh } = explorer.getState();
    if (folder?.status === "ready") void refresh();
  }, [explorer]);
}

function SaveButton({ text, scope }: { text: string; scope: string | null }) {
  const saved = usePreferences((s) =>
    s.searches.some((other) => sameSearch(other, { text, scope })),
  );
  const toggle = usePreferences((s) => s.toggleSearch);
  return (
    <button
      type="button"
      aria-pressed={saved}
      title={saved ? "Remove from the sidebar" : "Keep this search in the sidebar"}
      onClick={() => {
        toggle({ text, scope });
      }}
      className="ml-auto flex h-6 shrink-0 items-center gap-1.5 self-start rounded-control px-2 text-meta text-secondary hover:bg-hover hover:text-primary"
    >
      <Star
        size={12}
        strokeWidth={1.75}
        aria-hidden
        className={saved ? "fill-current text-accent" : ""}
      />
      {saved ? "Saved" : "Save search"}
    </button>
  );
}

function Setup({ places }: { places: PlacesState }) {
  return (
    <div className="mx-auto mt-[10vh] w-full max-w-lg px-6 text-secondary">
      <h1 className="px-2 text-[14px] font-semibold text-primary">Choose what to search</h1>
      <p className="mt-1 mb-4 px-2">
        Nexus keeps the names, dates and sizes of files in these folders on this computer. It does
        not read what is in the files unless you turn that on later, and nothing leaves this computer.
      </p>
      <LocationChoices places={places} first />
    </div>
  );
}

function Examples() {
  const search = useExplorer((s) => s.search);
  return (
    <Message icon={Search} title="Search by name, type, date, size or folder">
      <ul className="mt-3 flex flex-col items-center gap-0.5">
        {EXAMPLES.map((example) => (
          <li key={example}>
            <button
              type="button"
              onClick={() => void search(example)}
              className="h-7 rounded-control px-2.5 text-secondary hover:bg-hover hover:text-primary"
            >
              {example}
            </button>
          </li>
        ))}
      </ul>
    </Message>
  );
}

interface NoResultsProps {
  folder: ReadyFolder;
  scope: string | null;
  showLocations: () => void;
}

function NoResults({ folder, scope, showLocations }: NoResultsProps) {
  const search = useExplorer((s) => s.search);
  const status = useIndex((s) => s.status);
  const change = useIndex((s) => s.change);
  const notify = useExplorer((s) => s.notify);
  const text = useExplorer((s) => {
    const route = s.history.entries[s.history.index];
    return route?.kind === "search" ? route.text : "";
  });
  const incomplete = useIndex(describeSearch);
  const inText = useIndex((s) => s.content?.enabled ?? false);
  if (folder.search && !folder.search.scopeCovered) {
    const place = scope ?? folder.search.chips.find(({ kind }) => kind === "place")?.note;
    return (
      <Message icon={CircleSlash} title="This folder is not searchable">
        {place && <p className="mt-1 break-all text-secondary select-text">{place}</p>}
        {place && coverageOf(status, place) !== "inside" && (
          <button
            type="button"
            onClick={() =>
              void change({
                kind: "include",
                location: { kind: "path", path: place },
              }).then((error) => {
                if (error) notify({ message: error.message });
                else void search(text, scope);
              })
            }
            className="button-primary mt-4"
          >
            Make it searchable
          </button>
        )}
      </Message>
    );
  }
  const searched = inText
    ? "Names and the text of documents were searched."
    : "Only names were searched, not what is in the files.";
  return (
    <Message icon={SearchX} title="Nothing found">
      <p className="mt-1 text-secondary">{incomplete ?? searched}</p>
      <div className="mt-4 flex justify-center gap-2">
        {scope !== null && (
          <button
            type="button"
            onClick={() => void search(text, null)}
            className="button-primary"
          >
            Search everywhere
          </button>
        )}
        {!inText && (
          <button type="button" onClick={showLocations} className="button-secondary">
            Search text in documents
          </button>
        )}
      </div>
    </Message>
  );
}

interface Props {
  route: SearchRoute;
  showLocations: () => void;
}

function Results({ route, showLocations }: Props) {
  const folder = useExplorer((s) => s.folder);
  const refresh = useExplorer((s) => s.refresh);
  const { text, scope } = route;
  if (!text.trim()) {
    return scope === null ? (
      <Examples />
    ) : (
      <Message icon={FolderSearch} title={`Search in ${lastName(scope)} and its subfolders`} />
    );
  }
  if (folder?.status === "error") {
    return (
      <Message role="alert" icon={SearchX} title="The search did not work">
        <p className="mt-1 text-secondary">{folder.error.message}</p>
        <button type="button" onClick={() => void refresh()} className="button-primary mt-4">
          Try again
        </button>
      </Message>
    );
  }
  if (folder?.status !== "ready") {
    return <p className="reveal-late mx-auto mt-[20vh] text-secondary">Searching…</p>;
  }
  if (folder.total === 0) {
    return <NoResults folder={folder} scope={scope} showLocations={showLocations} />;
  }
  return (
    <>
      {folder.search?.similar && (
        <p role="status" className="shrink-0 px-4 pb-1.5 text-secondary">
          No exact matches. These names are spelled similarly.
        </p>
      )}
      <FileList key={folder.listingId} folder={folder} />
    </>
  );
}

export function SearchView({ route, places, showLocations }: Props & { places: PlacesState }) {
  const status = useIndex((s) => s.status);
  const { text, scope } = route;
  useFreshResults(text);
  if (status?.loaded && status.roots.length === 0) {
    return (
      <main className="min-h-0 flex-1 overflow-y-auto">
        <Setup places={places} />
      </main>
    );
  }
  return (
    <main className="flex min-h-0 min-w-0 flex-1 flex-col">
      {(text.trim() !== "" || scope !== null) && (
        <div className="flex shrink-0 gap-2 px-3 py-1.5">
          <Chips route={route} />
          {text.trim() !== "" && <SaveButton text={text.trim()} scope={scope} />}
        </div>
      )}
      <Results route={route} showLocations={showLocations} />
    </main>
  );
}
