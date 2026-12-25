import { Search, X } from "lucide-react";
import { useEffect, useRef } from "react";
import { useExplorer } from "../../state/context";
import type { Route } from "../../state/explorer";
import { focusFileList } from "../explorer/focus";
import { SEARCH_ID } from "./focus";

const MAX_LENGTH = 512;

/** Takes the place of the path while a tab shows a search. */
export function SearchBar({ route }: { route: Extract<Route, { kind: "search" }> }) {
  const search = useExplorer((s) => s.search);
  const back = useExplorer((s) => s.back);
  const total = useExplorer((s) => (s.folder?.status === "ready" ? s.folder.total : 0));
  const input = useRef<HTMLInputElement>(null);
  const { text, scope } = route;
  const empty = text === "";
  useEffect(() => {
    // Coming back to results, the list is more useful than the text.
    if (empty) input.current?.focus();
  }, [empty]);
  return (
    <div className="relative min-w-0 flex-1">
      <Search
        size={14}
        strokeWidth={1.75}
        aria-hidden
        className="absolute top-[7px] left-2.5 text-muted"
      />
      <input
        ref={input}
        id={SEARCH_ID}
        type="text"
        role="searchbox"
        aria-label="Search"
        placeholder="PDFs from last week"
        spellCheck={false}
        autoComplete="off"
        maxLength={MAX_LENGTH}
        value={text}
        onChange={(event) => void search(event.target.value, scope)}
        onKeyDown={(event) => {
          if (event.key === "Escape") {
            if (text) void search("", scope);
            else void back();
          } else if ((event.key === "ArrowDown" || event.key === "Enter") && total > 0) {
            event.preventDefault();
            focusFileList();
          }
        }}
        className="h-7 w-full rounded-control bg-field pr-7 pl-8 select-text placeholder:text-muted"
      />
      {text && (
        <button
          type="button"
          aria-label="Clear search"
          onClick={() => {
            void search("", scope);
            input.current?.focus();
          }}
          className="absolute top-1 right-1 grid size-5 place-items-center rounded-row text-secondary hover:bg-pressed"
        >
          <X size={12} strokeWidth={2} aria-hidden />
        </button>
      )}
    </div>
  );
}
