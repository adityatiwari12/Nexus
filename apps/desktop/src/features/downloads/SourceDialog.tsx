import { type SubmitEvent, useState } from "react";
import { Dialog } from "../../components/Dialog";
import { toNexusError } from "../../ipc/client";
import type { Selection } from "../../ipc/types";
import { useApi } from "../../state/context";
import { SourceInput } from "./SourceInput";

interface Props {
  selection: Selection;
  initial: string;
  close: () => void;
}

export function SourceDialog({ selection, initial, close }: Props) {
  const api = useApi();
  const [source, setSource] = useState(initial);
  const [failure, setFailure] = useState<string | null>(null);
  const count = selection.entryIds.length;
  function submit(event: SubmitEvent) {
    event.preventDefault();
    api.assignSource({ selection, source: source.trim() || null }).then(close, (error: unknown) => {
      setFailure(toNexusError(error).message);
    });
  }
  return (
    <Dialog
      title={count === 1 ? "Where did this file come from?" : `Where did these ${count} files come from?`}
      onClose={close}
      focus="input"
      actions={
        <>
          <button type="submit" form="source" className="button-primary">
            Set source
          </button>
          <button type="button" onClick={close} className="button-secondary">
            Cancel
          </button>
        </>
      }
    >
      <form id="source" onSubmit={submit}>
        <p className="mb-2">Nexus remembers this. The file itself does not change.</p>
        <SourceInput
          label="Source"
          placeholder="An app or a site. Empty means unknown"
          value={source}
          onChange={setSource}
        />
        {failure && (
          <p role="alert" className="mt-2 text-danger">
            {failure}
          </p>
        )}
      </form>
    </Dialog>
  );
}
