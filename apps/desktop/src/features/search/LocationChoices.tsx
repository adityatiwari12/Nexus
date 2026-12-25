import { type SubmitEvent, useState } from "react";
import type { PlacesState } from "../../state/context";
import { useIndex } from "../../state/context";
import { coverageOf } from "../../state/searchIndex";
import { KNOWN_FOLDERS, volumeName } from "../shell/places";

interface Option {
  path: string;
  label: string;
  suggested: boolean;
}

function options(places: PlacesState): Option[] {
  if (places.status !== "ready") return [];
  const { knownFolders, volumes } = places.places;
  return [
    ...knownFolders.map(({ kind, path }) => ({
      path,
      label: KNOWN_FOLDERS[kind].label,
      suggested: true,
    })),
    ...volumes
      .filter(({ kind, ready }) => kind !== "network" && ready === true)
      .map((volume) => ({
        path: volume.path,
        label: volumeName(volume),
        suggested: false,
      })),
  ];
}

/** Lets the user choose folders. Nothing is read before they confirm. */
export function LocationChoices({ places, first }: { places: PlacesState; first: boolean }) {
  const status = useIndex((s) => s.status);
  const change = useIndex((s) => s.change);
  const [changed, setChanged] = useState<ReadonlyMap<string, boolean>>(new Map());
  const [typed, setTyped] = useState("");
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);
  const available = options(places).filter(({ path }) => coverageOf(status, path) === "none");
  const isChosen = ({ path, suggested }: Option) => changed.get(path) ?? (first && suggested);
  const chosen = available.filter(isChosen).map(({ path }) => path);
  const own = typed.trim();

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    setBusy(true);
    setFailure(null);
    const problems: string[] = [];
    for (const path of own ? [...chosen, own] : chosen) {
      const error = await change({
        kind: "include",
        location: { kind: "path", path },
      });
      if (error) problems.push(`${path}: ${error.message}`);
      else if (path === own) setTyped("");
    }
    setChanged(new Map());
    setFailure(problems.length > 0 ? problems.join("\n") : null);
    setBusy(false);
  }

  return (
    <form onSubmit={(event) => void submit(event)}>
      {available.length > 0 && (
        <fieldset className="grid grid-cols-[repeat(auto-fill,minmax(180px,1fr))]">
          <legend className="sr-only">Folders and drives</legend>
          {available.map((option) => (
            <label
              key={option.path}
              title={option.path}
              className="flex h-8 min-w-0 items-center gap-2.5 rounded-control px-2 text-primary hover:bg-hover"
            >
              <input
                type="checkbox"
                checked={isChosen(option)}
                onChange={(event) => {
                  setChanged(new Map(changed).set(option.path, event.target.checked));
                }}
                className="size-4 shrink-0 accent-accent-solid"
              />
              <span className="truncate">{option.label}</span>
            </label>
          ))}
        </fieldset>
      )}
      <div className="mt-2 flex gap-2 px-2">
        <input
          type="text"
          aria-label="Another folder"
          placeholder="Another folder, such as D:\Projects"
          spellCheck={false}
          autoComplete="off"
          value={typed}
          onChange={(event) => {
            setTyped(event.target.value);
          }}
          className="h-7 min-w-0 flex-1 rounded-control bg-field px-2.5 text-primary select-text placeholder:text-muted"
        />
        <button
          type="submit"
          disabled={busy || (chosen.length === 0 && !own)}
          className={first ? "button-primary" : "button-secondary"}
        >
          Make searchable
        </button>
      </div>
      {failure && (
        <p role="alert" className="mt-2 px-2 break-words whitespace-pre-line text-danger">
          {failure}
        </p>
      )}
    </form>
  );
}
