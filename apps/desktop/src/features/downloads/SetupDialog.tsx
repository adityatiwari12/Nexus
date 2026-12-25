import { useState } from "react";
import { Dialog } from "../../components/Dialog";
import type { DownloadsChange } from "../../ipc/types";
import { formatDate } from "../../lib/format";
import { useDownloads, useExplorer } from "../../state/context";

const STEPS = [
  "Open the extensions page of the browser: chrome://extensions or edge://extensions.",
  "Turn on Developer mode.",
  "Choose “Load unpacked” and pick the folder below.",
];

function Browsers({ run, close }: { run: (change: DownloadsChange) => void; close: () => void }) {
  const status = useDownloads((s) => s.status);
  const navigate = useExplorer((s) => s.navigate);
  const connected = status?.browsers.some((browser) => browser.connected) ?? false;
  const folder = status?.extensionFolder;
  return (
    <section className="mt-4 border-t border-border pt-3">
      <h3 className="font-semibold text-primary">Reports from your browser</h3>
      <p className="mt-1">
        An extension for Chrome and Edge tells Nexus when a download is complete and which site it
        came from. Only the name of the site is passed on, never the full address. Without it,
        sources are judged by weaker signs and rules can only suggest.
      </p>
      {connected && folder ? (
        <>
          <ol className="mt-2 list-decimal pl-5">
            {STEPS.map((step) => (
              <li key={step}>{step}</li>
            ))}
          </ol>
          <p className="mt-2 text-meta break-all text-primary select-text">{folder}</p>
          <p role="status" className="mt-2 text-meta text-muted">
            {status.lastReportMs === null
              ? "No report has arrived yet."
              : `Last report: ${formatDate(status.lastReportMs)}`}
          </p>
          <div className="mt-2 flex flex-wrap gap-2">
            <button
              type="button"
              onClick={() => void navigator.clipboard.writeText(folder)}
              className="button-secondary"
            >
              Copy folder path
            </button>
            <button
              type="button"
              onClick={() => {
                close();
                void navigate(folder);
              }}
              className="button-secondary"
            >
              Show folder
            </button>
            <button
              type="button"
              onClick={() => {
                run({ kind: "disconnect" });
              }}
              className="button-secondary"
            >
              Disconnect
            </button>
          </div>
        </>
      ) : (
        <button
          type="button"
          title="Lets the extension start Nexus, for your Windows account only"
          onClick={() => {
            run({ kind: "connect" });
          }}
          className="button-secondary mt-2"
        >
          Connect browsers
        </button>
      )}
    </section>
  );
}

export function SetupDialog({ close }: { close: () => void }) {
  const status = useDownloads((s) => s.status);
  const change = useDownloads((s) => s.change);
  const [failure, setFailure] = useState<string | null>(null);
  const run = (request: DownloadsChange) => {
    void change(request).then((error) => {
      setFailure(error?.message ?? null);
      if (!error && request.kind === "disable") close();
    });
  };
  return (
    <Dialog
      title="Downloads settings"
      onClose={close}
      actions={
        <>
          <button type="button" onClick={close} className="button-primary">
            Close
          </button>
          <button
            type="button"
            title="Forgets the sources of all files and disconnects browsers. Rules and files stay."
            onClick={() => {
              run({ kind: "disable" });
            }}
            className="button-secondary mr-auto"
          >
            Stop following
          </button>
        </>
      }
    >
      <p>Nexus follows this folder:</p>
      <p className="mt-1 break-all text-primary select-text">{status?.folder}</p>
      {failure && (
        <p role="alert" className="mt-2 text-danger">
          {failure}
        </p>
      )}
      <Browsers run={run} close={close} />
    </Dialog>
  );
}
