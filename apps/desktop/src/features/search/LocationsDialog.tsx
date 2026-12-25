import { useState } from "react";
import { Dialog } from "../../components/Dialog";
import type { IndexChange } from "../../ipc/types";
import { type PlacesState, useIndex } from "../../state/context";
import { describeState } from "../../state/searchIndex";
import { ContentSwitch } from "./ContentSwitch";
import { LocationChoices } from "./LocationChoices";

interface RowProps {
  title: string;
  path: string;
  detail: string;
  action: string;
  onAction: () => void;
}

function Row({ title, path, detail, action, onAction }: RowProps) {
  return (
    <li className="flex items-center gap-3 border-t border-border py-2.5 first:border-t-0">
      <div className="min-w-0 flex-1">
        <p title={path} className="truncate text-primary">
          {title}
        </p>
        <p className="text-meta text-muted">{detail}</p>
      </div>
      <button
        type="button"
        aria-label={`${action} ${path}`}
        onClick={onAction}
        className="button-secondary"
      >
        {action}
      </button>
    </li>
  );
}

export function LocationsDialog({ places, close }: { places: PlacesState; close: () => void }) {
  const status = useIndex((s) => s.status);
  const change = useIndex((s) => s.change);
  const [failure, setFailure] = useState<string | null>(null);
  const run = (request: IndexChange) => {
    void change(request).then((error) => {
      setFailure(error?.message ?? null);
    });
  };
  const roots = status?.roots ?? [];
  return (
    <Dialog
      title="Searchable places"
      onClose={close}
      actions={
        <>
          <button type="button" onClick={close} className="button-primary">
            Close
          </button>
          {roots.length > 0 && (
            <div className="mr-auto flex gap-2">
              <button
                type="button"
                disabled={status?.paused}
                title="Compares every searchable folder with the disk"
                onClick={() => {
                  run({ kind: "rescan" });
                }}
                className="button-secondary"
              >
                Check now
              </button>
              <button
                type="button"
                title="Stops reading folders. Searches use what is already known."
                onClick={() => {
                  run({ kind: status?.paused ? "resume" : "pause" });
                }}
                className="button-secondary"
              >
                {status?.paused ? "Resume" : "Pause"}
              </button>
            </div>
          )}
        </>
      }
    >
      <p>
        Nexus keeps the names, dates and sizes of files in these folders on this computer. Hidden
        items, the Windows folder and anything behind links are left out.
      </p>
      {failure && (
        <p role="alert" className="mt-2 text-danger">
          {failure}
        </p>
      )}
      <ul className="mt-2">
        {roots.map((root) => (
          <Row
            key={root.path}
            title={root.path}
            path={root.path}
            detail={`${root.items.toLocaleString("en-US")} items. ${describeState(root)}`}
            action="Remove"
            onAction={() => {
              run({ kind: "remove", path: root.path });
            }}
          />
        ))}
        {status?.excluded.map((path) => (
          <Row
            key={path}
            title={path}
            path={path}
            detail="Left out of search"
            action="Include"
            onAction={() => {
              run({ kind: "remove", path });
            }}
          />
        ))}
      </ul>
      <h3 className="mt-4 mb-1 font-semibold text-primary">Add places</h3>
      <LocationChoices places={places} first={false} />
      <ContentSwitch onFailure={setFailure} />
    </Dialog>
  );
}
