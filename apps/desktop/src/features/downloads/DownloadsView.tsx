import { Inbox, SearchX } from "lucide-react";
import { type SubmitEvent, useState } from "react";
import { DropdownMenu, dropdownParts as Menu } from "../../components/menu";
import { useDownloads, useDownloadsStore, useExplorer } from "../../state/context";
import { type DownloadsState, sourceName } from "../../state/downloads";
import { FileList } from "../explorer/FileList";
import { Message } from "../explorer/Message";
import { useFreshList } from "../explorer/useFreshList";
import { ReviewDialog } from "./ReviewDialog";
import { RulesDialog } from "./RulesDialog";
import { SetupDialog } from "./SetupDialog";

const versionOf = ({ status }: DownloadsState) => String(status?.generation);

const TOOL =
  "h-6 shrink-0 rounded-control px-2 text-meta text-secondary hover:bg-hover hover:text-primary";

/** Nothing is read before the user agrees. */
function Start() {
  const usual = useDownloads((s) => s.status?.folder) ?? "";
  const change = useDownloads((s) => s.change);
  const [typed, setTyped] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);
  const folder = typed ?? usual;
  function submit(event: SubmitEvent) {
    event.preventDefault();
    setBusy(true);
    void change({ kind: "enable", folder: folder.trim() }).then((error) => {
      setFailure(error?.message ?? null);
      setBusy(false);
    });
  }
  return (
    <form onSubmit={submit} className="mx-auto mt-[10vh] w-full max-w-lg px-6 text-secondary">
      <h1 className="text-[14px] font-semibold text-primary">See where your downloads came from</h1>
      <p className="mt-1">
        Nexus can follow your downloads folder, sort files by the app or site they came from, and
        suggest folders for them by rules you make. It keeps the names of files and sites on this
        computer. Nothing moves unless a rule of yours says so, and nothing leaves this computer.
      </p>
      <label className="mt-4 block">
        <span className="font-semibold text-primary">Folder to follow</span>
        <input
          type="text"
          spellCheck={false}
          autoComplete="off"
          value={folder}
          onChange={(event) => {
            setTyped(event.target.value);
          }}
          className="field mt-1"
        />
      </label>
      <button type="submit" disabled={busy || !folder.trim()} className="button-primary mt-3">
        Follow downloads
      </button>
      {failure && (
        <p role="alert" className="mt-2 text-danger">
          {failure}
        </p>
      )}
    </form>
  );
}

/** More would push the files out of view; the rest are in a menu. */
const SHOWN_SOURCES = 8;

function SourceFilter({ source }: { source: string | null }) {
  const status = useDownloads((s) => s.status);
  const showDownloads = useExplorer((s) => s.showDownloads);
  const sources = (status?.sources ?? []).map(({ label, files }) => ({
    value: label ?? "",
    label: sourceName(label),
    files,
  }));
  const isShown = ({ value }: { value: string }, index: number) =>
    index < SHOWN_SOURCES || value === "" || value === source;
  const rest = sources.filter((option, index) => !isShown(option, index));
  const options = [
    { value: null, label: "All", files: status?.total ?? 0 },
    ...sources.filter(isShown),
  ];
  return (
    <div role="group" aria-label="Source" className="flex min-w-0 flex-1 flex-wrap gap-1">
      {options.map(({ value, label, files }) => (
        <button
          key={value ?? "all"}
          type="button"
          aria-pressed={value === source}
          onClick={() => void showDownloads(value)}
          className={`flex h-6 max-w-52 items-center gap-1.5 rounded-control px-2 text-meta ${
            value === source
              ? "bg-selected font-semibold text-primary"
              : "text-secondary hover:bg-hover hover:text-primary"
          }`}
        >
          <span className="truncate">{label}</span>
          <span className={value === source ? "" : "text-muted"}>
            {files.toLocaleString("en-US")}
          </span>
        </button>
      ))}
      {rest.length > 0 && (
        <DropdownMenu
          trigger={
            <button type="button" className={TOOL}>
              {rest.length.toLocaleString("en-US")} more
            </button>
          }
        >
          {rest.map(({ value, label, files }) => (
            <Menu.Item
              key={value}
              shortcut={files.toLocaleString("en-US")}
              onSelect={() => void showDownloads(value)}
            >
              {label}
            </Menu.Item>
          ))}
        </DropdownMenu>
      )}
    </div>
  );
}

function Files({ source }: { source: string | null }) {
  const folder = useExplorer((s) => s.folder);
  const refresh = useExplorer((s) => s.refresh);
  const filter = useExplorer((s) => s.view.filter);
  const setFilter = useExplorer((s) => s.setFilter);
  if (folder?.status === "error") {
    return (
      <Message role="alert" icon={SearchX} title="The downloads can’t be shown">
        <p className="mt-1 text-secondary">{folder.error.message}</p>
        <button type="button" onClick={() => void refresh()} className="button-primary mt-4">
          Try again
        </button>
      </Message>
    );
  }
  if (folder?.status !== "ready") {
    return <p className="reveal-late mx-auto mt-[20vh] text-secondary">Reading downloads…</p>;
  }
  if (folder.total > 0) return <FileList key={folder.listingId} folder={folder} />;
  if (filter.trim()) {
    return (
      <Message icon={SearchX} title="No names match your filter">
        <button type="button" onClick={() => void setFilter("")} className="button-primary mt-4">
          Show all files
        </button>
      </Message>
    );
  }
  return (
    <Message
      icon={Inbox}
      title={source === null ? "No downloads yet" : `Nothing from ${sourceName(source)}`}
    >
      <p className="mt-1 text-secondary">New files in the followed folder appear here.</p>
    </Message>
  );
}

type Open = "review" | "rules" | "setup" | null;

export function DownloadsView({ source }: { source: string | null }) {
  const status = useDownloads((s) => s.status);
  const enabled = status?.enabled ?? false;
  const [open, setOpen] = useState<Open>(null);
  useFreshList(useDownloadsStore(), versionOf, true);
  if (!status) {
    return <p className="reveal-late mx-auto mt-[20vh] text-secondary">Reading downloads…</p>;
  }
  if (!enabled) {
    return (
      <main className="min-h-0 flex-1 overflow-y-auto">
        <Start />
      </main>
    );
  }
  const show = (which: Open) => () => {
    setOpen(which);
  };
  const close = show(null);
  const { waiting, problem } = status;
  return (
    <main className="flex min-h-0 min-w-0 flex-1 flex-col">
      <div className="flex shrink-0 gap-2 px-3 py-1.5">
        <SourceFilter source={source} />
        <button type="button" onClick={show("rules")} className={TOOL}>
          Rules
        </button>
        <button type="button" onClick={show("setup")} className={TOOL}>
          Download settings
        </button>
      </div>
      {problem && (
        <p role="alert" className="shrink-0 px-4 pb-1.5 text-warning">
          {problem}
        </p>
      )}
      {waiting > 0 && (
        <div className="mx-3 mb-2 flex shrink-0 items-center gap-3 rounded-control bg-field py-1 pr-1 pl-3">
          <p role="status" className="min-w-0 flex-1 truncate">
            {waiting === 1
              ? "A rule suggests a folder for 1 download"
              : `Rules suggest folders for ${waiting.toLocaleString("en-US")} downloads`}
          </p>
          <button type="button" onClick={show("review")} className="button-primary">
            Review
          </button>
        </div>
      )}
      <Files source={source} />
      {open === "review" && <ReviewDialog close={close} />}
      {open === "rules" && <RulesDialog close={close} />}
      {open === "setup" && <SetupDialog close={close} />}
    </main>
  );
}
