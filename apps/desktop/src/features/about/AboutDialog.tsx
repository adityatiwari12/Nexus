import { useEffect, useState } from "react";
import { Dialog } from "../../components/Dialog";
import type { Diagnostics } from "../../ipc/types";
import { formatSize } from "../../lib/format";
import { useApi, useIndexStore } from "../../state/context";
import { describeNexus } from "./report";

const SHORTCUTS: [string, string][] = [
  ["Alt+Left, Alt+Right", "Back, forward"],
  ["Alt+Up", "Up one level"],
  ["Ctrl+L", "Edit the path"],
  ["Ctrl+K", "Search"],
  ["Ctrl+F", "Filter this folder"],
  ["Ctrl+T, Ctrl+W", "New tab, close tab"],
  ["Ctrl+Tab", "Next tab"],
  ["Ctrl+Shift+1 to 5", "Show as details or icons"],
  ["Ctrl+\\", "Show two folders side by side"],
  ["F6", "Go to the other side"],
  ["Ctrl+B", "Show or collapse the sidebar"],
  ["Space", "Quick look"],
  ["Enter, Ctrl+Enter", "Open, open folder in a new tab"],
  ["Ctrl+C, Ctrl+X, Ctrl+V", "Copy, cut, paste"],
  ["Ctrl+Z", "Undo the last change"],
  ["F2", "Rename"],
  ["Delete", "Move to the Recycle Bin"],
  ["Shift+Delete", "Delete permanently"],
  ["Ctrl+Shift+N", "New folder"],
  ["Alt+Enter", "Properties"],
  ["F5", "Refresh"],
  ["Ctrl+,", "Settings"],
];

export function AboutDialog({ close }: { close: () => void }) {
  const api = useApi();
  const index = useIndexStore();
  const [facts, setFacts] = useState<Diagnostics | null>(null);
  const [copied, setCopied] = useState("");
  useEffect(() => {
    // Without it the rest of the dialog is still useful.
    api.diagnostics().then(setFacts, () => undefined);
  }, [api]);
  const kept = facts?.data.reduce((sum, { bytes }) => sum + bytes, 0) ?? 0;
  function copy(from: Diagnostics) {
    navigator.clipboard.writeText(describeNexus(from, index.getState())).then(
      () => {
        setCopied("Copied. It has no names or paths of your files.");
      },
      () => {
        setCopied("Windows did not let Nexus use the clipboard.");
      },
    );
  }
  return (
    <Dialog
      title={`Nexus ${facts?.version ?? ""}`}
      onClose={close}
      actions={
        <>
          <button type="button" onClick={close} className="button-primary">
            Close
          </button>
          <button
            type="button"
            disabled={!facts}
            onClick={() => {
              if (facts) copy(facts);
            }}
            className="button-secondary"
          >
            Copy details for a report
          </button>
          <span role="status" className="mr-auto self-center text-meta">
            {copied}
          </span>
        </>
      }
    >
      <p>
        Open source under the MIT license. Nexus makes no network requests of its own and sends
        nothing about you or your files.
      </p>
      {facts && (
        <p className="mt-2 break-all select-text">
          What it knows takes up {formatSize(kept)} in {facts.dataFolder}
        </p>
      )}
      <h3 className="mt-4 mb-1 font-semibold text-primary">Keyboard shortcuts</h3>
      <dl className="grid grid-cols-[auto_1fr] gap-x-5 gap-y-1">
        {SHORTCUTS.map(([keys, action]) => (
          <div key={keys} className="contents">
            <dt className="text-primary">{keys}</dt>
            <dd>{action}</dd>
          </div>
        ))}
      </dl>
    </Dialog>
  );
}
