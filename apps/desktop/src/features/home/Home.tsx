import { Search } from "lucide-react";
import type { Volume } from "../../ipc/types";
import { formatSize } from "../../lib/format";
import { useExplorer, type PlacesState } from "../../state/context";
import { Recent } from "./Recent";
import { Section } from "./Section";
import { Sources } from "./Sources";
import { System } from "./System";
import { KNOWN_FOLDERS, VOLUME_ICONS, volumeName } from "../shell/places";

function VolumeRow({ volume }: { volume: Volume }) {
  const navigate = useExplorer((s) => s.navigate);
  const Icon = VOLUME_ICONS[volume.kind];
  const name = volumeName(volume);
  const { totalBytes: total, freeBytes: free } = volume;
  const measured = total !== null && free !== null && total > 0;
  const used = measured ? Math.round(((total - free) / total) * 100) : 0;
  let detail = "Space not checked";
  if (measured) detail = `${formatSize(free)} free of ${formatSize(total)}`;
  else if (volume.ready === false) detail = "Not ready";
  return (
    <button
      type="button"
      disabled={volume.ready === false}
      title={volume.path}
      onClick={() => void navigate(volume.path)}
      className="grid h-11 w-full grid-cols-[20px_minmax(120px,1fr)_minmax(80px,220px)_170px] items-center gap-3 rounded-control px-3 text-left enabled:hover:bg-hover enabled:active:bg-pressed disabled:opacity-50"
    >
      <Icon size={18} strokeWidth={1.5} aria-hidden className="text-secondary" />
      <span className="truncate">{name}</span>
      {measured ? (
        <span
          role="meter"
          aria-label={`${name} space used`}
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={used}
          className="block h-1 overflow-hidden rounded-full bg-border-strong"
        >
          <span
            className={`block h-full rounded-full ${used >= 90 ? "bg-danger" : "bg-secondary"}`}
            style={{ width: `${used}%` }}
          />
        </span>
      ) : (
        <span />
      )}
      <span className="text-right text-meta text-secondary">{detail}</span>
    </button>
  );
}

export function Home({ places, retry }: { places: PlacesState; retry: () => void }) {
  const search = useExplorer((s) => s.search);
  const navigate = useExplorer((s) => s.navigate);
  return (
    <main className="min-h-0 flex-1 overflow-y-auto">
      <div className="flex max-w-3xl flex-col gap-7 px-4 py-6">
        <h1 className="px-3 font-display text-[22px] leading-tight font-semibold">Home</h1>
        {/* Looks like the field it opens, which then has the focus. */}
        <button
          type="button"
          aria-keyshortcuts="Control+K"
          onClick={() => void search("")}
          className="-mt-2 mx-3 flex h-9 cursor-text items-center gap-2.5 rounded-control bg-field px-3 text-left text-muted hover:bg-pressed"
        >
          <Search size={15} strokeWidth={1.75} aria-hidden className="shrink-0" />
          <span className="sr-only">Search, for example</span>
          <span className="truncate">PDFs from last week</span>
          <span aria-hidden className="ml-auto shrink-0 text-meta">Ctrl+K</span>
        </button>
        {places.status === "loading" && (
          <p role="status" className="reveal-late px-3 text-secondary">
            Finding your folders and drives…
          </p>
        )}
        {places.status === "error" && (
          <div role="alert" className="px-3">
            <p className="mb-3">{places.error.message}</p>
            <button type="button" onClick={retry} className="button-primary">
              Try again
            </button>
          </div>
        )}
        {places.status === "ready" && (
          <>
            <Section title="Folders">
              <div className="grid grid-cols-[repeat(auto-fill,minmax(210px,1fr))]">
                {places.places.knownFolders.map(({ kind, path }) => {
                  const { label, icon: Icon } = KNOWN_FOLDERS[kind];
                  return (
                    <button
                      key={kind}
                      type="button"
                      title={path}
                      onClick={() => void navigate(path)}
                      className="flex h-13 min-w-0 items-center gap-3 rounded-control px-3 text-left hover:bg-hover active:bg-pressed"
                    >
                      <Icon size={18} strokeWidth={1.5} aria-hidden className="shrink-0 text-secondary" />
                      <span className="min-w-0">
                        <span className="block truncate">{label}</span>
                        <span className="block truncate text-meta text-muted">{path}</span>
                      </span>
                    </button>
                  );
                })}
              </div>
            </Section>
            <Recent />
            <Sources />
            <Section title="Drives">
              {places.places.volumes.map((volume) => (
                <VolumeRow key={volume.path} volume={volume} />
              ))}
            </Section>
          </>
        )}
        {places.status !== "loading" && <System />}
      </div>
    </main>
  );
}
