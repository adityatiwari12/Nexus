import { type SubmitEvent, useEffect, useState } from "react";
import { Dialog } from "../../components/Dialog";
import { toNexusError } from "../../ipc/client";
import type { DownloadRule, FileType, RuleMode, RulePreview } from "../../ipc/types";
import { FILE_TYPES } from "../../state/downloads";
import { useApi, useDownloads } from "../../state/context";
import { SourceInput } from "./SourceInput";

const PREVIEW_DELAY = 250;
const SHOWN_EXAMPLES = 5;

const MODES: { value: RuleMode; label: string; detail: string }[] = [
  { value: "review", label: "Suggest a folder", detail: "Nothing moves until you agree." },
  {
    value: "move",
    label: "Move by itself",
    detail: "Only if your browser reported the download as complete. Otherwise it is suggested.",
  },
  { value: "leave", label: "Leave alone", detail: "Rules further down are not tried." },
];

export const NEW_RULE: DownloadRule = {
  id: 0,
  enabled: true,
  source: null,
  confirmedOnly: false,
  types: [],
  extensions: [],
  mode: "review",
  folder: "{source}\\{type}",
};

type Trial = { rule: DownloadRule } & (
  | { preview: RulePreview; error: null }
  | { preview: null; error: string }
);

/** Asks the engine what a rule would do, shortly after the last change. */
function useTrial(rule: DownloadRule): Trial | null {
  const api = useApi();
  const [trial, setTrial] = useState<Trial | null>(null);
  useEffect(() => {
    let current = true;
    const timer = setTimeout(() => {
      api.previewRule(rule).then(
        (preview) => {
          if (current) setTrial({ rule, preview, error: null });
        },
        (error: unknown) => {
          if (current) setTrial({ rule, preview: null, error: toNexusError(error).message });
        },
      );
    }, PREVIEW_DELAY);
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [api, rule]);
  return trial;
}

function Outcome({ trial }: { trial: Trial | null }) {
  if (!trial) return null;
  if (trial.error !== null) return <p className="text-danger">{trial.error}</p>;
  const { matches, examples } = trial.preview;
  if (trial.rule.mode === "leave") return <p>Matching downloads stay where they are.</p>;
  if (matches === 0) return <p>No file in your downloads folder matches at the moment.</p>;
  const files = matches === 1 ? "1 file" : `${matches.toLocaleString("en-US")} files`;
  return (
    <>
      <p>
        {files} there now would match. Files that are already there only move if you ask for it.
      </p>
      <ul className="mt-1 text-meta">
        {examples.slice(0, SHOWN_EXAMPLES).map(({ id, name, folder }) => (
          <li key={id} title={`${folder}\\${name}`} className="flex min-w-0">
            <span className="max-w-[60%] shrink-0 truncate">{folder}\</span>
            <span className="truncate text-primary">{name}</span>
          </li>
        ))}
      </ul>
    </>
  );
}

const LEGEND = "mb-1 font-semibold text-primary";

export function RuleEditor({ initial, close }: { initial: DownloadRule; close: () => void }) {
  const change = useDownloads((s) => s.change);
  const [draft, setDraft] = useState(initial);
  const [extensions, setExtensions] = useState(initial.extensions.join(", "));
  const [failure, setFailure] = useState<string | null>(null);
  const trial = useTrial(draft);
  const update = (part: Partial<DownloadRule>) => {
    setDraft((before) => ({ ...before, ...part }));
  };
  function submit(event: SubmitEvent) {
    event.preventDefault();
    void change({ kind: "saveRule", rule: draft }).then((error) => {
      if (error) setFailure(error.message);
      else close();
    });
  }
  return (
    <Dialog
      title={initial.id === 0 ? "New rule" : "Edit rule"}
      onClose={close}
      focus="input"
      actions={
        <>
          <button type="submit" form="rule" className="button-primary">
            Save rule
          </button>
          <button type="button" onClick={close} className="button-secondary">
            Cancel
          </button>
        </>
      }
    >
      <form id="rule" onSubmit={submit} className="flex flex-col gap-4">
        <div>
          <h3 className={LEGEND}>From</h3>
          <SourceInput
            label="Source"
            placeholder="Any source"
            value={draft.source ?? ""}
            onChange={(source) => {
              update({ source: source || null });
            }}
          />
          <label className="mt-1 flex h-7 items-center gap-2.5 px-0.5">
            <input
              type="checkbox"
              checked={draft.confirmedOnly}
              onChange={(event) => {
                update({ confirmedOnly: event.target.checked });
              }}
              className="size-4 shrink-0 accent-accent-solid"
            />
            Only if a browser or you confirmed the source
          </label>
        </div>
        <fieldset>
          <legend className={LEGEND}>Kinds of files</legend>
          <div className="grid grid-cols-3 max-[440px]:grid-cols-2">
            {(Object.entries(FILE_TYPES) as [FileType, string][]).map(([type, label]) => (
              <label key={type} className="flex h-7 min-w-0 items-center gap-2.5 px-0.5">
                <input
                  type="checkbox"
                  checked={draft.types.includes(type)}
                  onChange={(event) => {
                    const others = draft.types.filter((other) => other !== type);
                    update({ types: event.target.checked ? [...others, type] : others });
                  }}
                  className="size-4 shrink-0 accent-accent-solid"
                />
                <span className="truncate">{label}</span>
              </label>
            ))}
          </div>
          <input
            type="text"
            aria-label="Extensions"
            placeholder="Or extensions, such as torrent, ics. Nothing chosen means all files"
            spellCheck={false}
            autoComplete="off"
            value={extensions}
            onChange={(event) => {
              setExtensions(event.target.value);
              update({ extensions: event.target.value.split(/[\s,;]+/).filter(Boolean) });
            }}
            className="field mt-1"
          />
        </fieldset>
        <fieldset>
          <legend className={LEGEND}>What to do</legend>
          {MODES.map(({ value, label, detail }) => (
            <label key={value} className="flex items-start gap-2.5 px-0.5 py-1">
              <input
                type="radio"
                name="mode"
                checked={draft.mode === value}
                onChange={() => {
                  update({ mode: value });
                }}
                className="mt-px size-4 shrink-0 accent-accent-solid"
              />
              <span>
                <span className="text-primary">{label}</span>
                <span className="block text-meta text-muted">{detail}</span>
              </span>
            </label>
          ))}
        </fieldset>
        {draft.mode !== "leave" && (
          <div>
            <h3 className={LEGEND}>Folder inside your downloads folder</h3>
            <input
              type="text"
              aria-label="Folder"
              spellCheck={false}
              autoComplete="off"
              value={draft.folder}
              onChange={(event) => {
                update({ folder: event.target.value });
              }}
              className="field"
            />
            <p className="mt-1 text-meta text-muted">
              Filled in for each file: {"{source} {type} {year} {month}"}
            </p>
          </div>
        )}
        <div aria-live="polite" className="rounded-control bg-field px-3 py-2">
          <Outcome trial={trial} />
        </div>
        {failure && (
          <p role="alert" className="text-danger">
            {failure}
          </p>
        )}
      </form>
    </Dialog>
  );
}
