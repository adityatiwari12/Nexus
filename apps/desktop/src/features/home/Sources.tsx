import { useDownloads, useExplorer } from "../../state/context";
import { sourceName } from "../../state/downloads";
import { Section } from "./Section";

const SHOWN = 8;

/** Where followed downloads came from, and what waits for an answer. */
export function Sources() {
  const status = useDownloads((s) => s.status);
  const showDownloads = useExplorer((s) => s.showDownloads);
  if (!status?.enabled || status.sources.length === 0) return null;
  const { sources, waiting } = status;
  return (
    <Section
      title="Downloads by source"
      action={
        waiting > 0 && (
          <button
            type="button"
            onClick={() => void showDownloads()}
            className="h-6 rounded-control px-2 text-meta font-semibold text-accent hover:bg-hover"
          >
            {waiting.toLocaleString("en-US")} to review
          </button>
        )
      }
    >
      <div className="flex flex-wrap gap-1 px-1.5">
        {sources.slice(0, SHOWN).map(({ label, files }) => (
          <button
            key={label ?? ""}
            type="button"
            onClick={() => void showDownloads(label ?? "")}
            className="flex h-7 max-w-60 items-center gap-2 rounded-control px-1.5 hover:bg-hover active:bg-pressed"
          >
            <span className="truncate">{sourceName(label)}</span>
            <span className="text-meta text-muted">{files.toLocaleString("en-US")}</span>
          </button>
        ))}
      </div>
    </Section>
  );
}
