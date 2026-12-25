import { createElement, type ReactNode } from "react";
import type { Volume } from "../../ipc/types";
import { formatSize } from "../../lib/format";
import { useExplorer, type PlacesState } from "../../state/context";
import { KNOWN_FOLDERS, volumeIcon, volumeName } from "../shell/places";

const CARD =
  "rounded-card border border-border bg-surface p-4 text-left shadow-[0_2px_8px_var(--shadow)] transition-colors duration-100 enabled:hover:border-accent";

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section>
      <h2 className="mb-3 text-[16px] font-semibold">{title}</h2>
      {children}
    </section>
  );
}

function VolumeCard({ volume }: { volume: Volume }) {
  const navigate = useExplorer((s) => s.navigate);
  const name = volumeName(volume);
  const { totalBytes: total, freeBytes: free } = volume;
  const measured = total !== null && free !== null && total > 0;
  const used = measured ? Math.round(((total - free) / total) * 100) : 0;
  let detail = "Capacity not checked";
  if (measured) detail = `${formatSize(free)} free of ${formatSize(total)}`;
  else if (volume.ready === false) detail = "Not ready";
  return (
    <button
      type="button"
      disabled={volume.ready === false}
      title={volume.path}
      onClick={() => void navigate(volume.path)}
      className={`${CARD} disabled:opacity-60`}
    >
      <span className="flex items-center gap-3">
        {createElement(volumeIcon(volume), {
          size: 20,
          strokeWidth: 1.75,
          "aria-hidden": true,
          className: "shrink-0 text-accent",
        })}
        <span className="truncate font-semibold">{name}</span>
      </span>
      {measured && (
        <span
          role="meter"
          aria-label={`${name} space used`}
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={used}
          className="mt-3 block h-1.5 overflow-hidden rounded-full bg-border"
        >
          <span
            className={`block h-full rounded-full ${used >= 90 ? "bg-danger" : "bg-accent"}`}
            style={{ width: `${used}%` }}
          />
        </span>
      )}
      <span className="mt-2 block text-[12px] text-secondary">{detail}</span>
    </button>
  );
}

export function Home({ places, retry }: { places: PlacesState; retry: () => void }) {
  const navigate = useExplorer((s) => s.navigate);
  return (
    <main className="flex min-h-0 flex-1 flex-col gap-8 overflow-y-auto p-5">
      <h1 className="text-[28px] leading-tight font-semibold">Home</h1>
      {places.status === "loading" && (
        <p role="status" className="reveal-late text-secondary">
          Finding your folders and drives…
        </p>
      )}
      {places.status === "error" && (
        <div role="alert">
          <p>{places.error.message}</p>
          <button type="button" onClick={retry} className="mt-2 h-9 font-medium text-accent">
            Try again
          </button>
        </div>
      )}
      {places.status === "ready" && (
        <>
          <Section title="Folders">
            <div className="grid grid-cols-[repeat(auto-fill,minmax(200px,1fr))] gap-4">
              {places.places.knownFolders.map(({ kind, path }) => {
                const { label, icon: Icon } = KNOWN_FOLDERS[kind];
                return (
                  <button
                    key={kind}
                    type="button"
                    title={path}
                    onClick={() => void navigate(path)}
                    className={`${CARD} flex h-24 flex-col justify-between`}
                  >
                    <span className="grid size-8 place-items-center rounded-control bg-accent-soft text-accent">
                      <Icon size={18} strokeWidth={1.75} aria-hidden />
                    </span>
                    <span className="font-semibold">{label}</span>
                  </button>
                );
              })}
            </div>
          </Section>
          <Section title="Drives">
            <div className="grid grid-cols-[repeat(auto-fill,minmax(240px,1fr))] gap-4">
              {places.places.volumes.map((volume) => (
                <VolumeCard key={volume.path} volume={volume} />
              ))}
            </div>
          </Section>
        </>
      )}
    </main>
  );
}
