import { useLayoutEffect, useRef } from "react";
import type { Entry } from "../../ipc/types";
import { useExplorer, useOperations } from "../../state/context";
import { focusFileList } from "./focus";

/** Edits a name in place. Enter and leaving the field apply it. */
export function RenameInput({ entry }: { entry: Entry }) {
  const input = useRef<HTMLInputElement>(null);
  const busy = useRef(false);
  const startRename = useExplorer((s) => s.startRename);
  const rename = useOperations((s) => s.rename);

  useLayoutEffect(() => {
    const dot = entry.kind === "directory" ? -1 : entry.name.lastIndexOf(".");
    input.current?.focus();
    // The extension stays unless the user selects it on purpose.
    input.current?.setSelectionRange(0, dot > 0 ? dot : entry.name.length);
  }, [entry]);

  function stop() {
    busy.current = true;
    startRename(null);
    focusFileList();
  }

  async function apply(retry: boolean) {
    const name = input.current?.value ?? "";
    if (busy.current) return;
    if (name === entry.name || name.trim() === "") {
      stop();
      return;
    }
    busy.current = true;
    const renamed = await rename(entry.id, name);
    busy.current = false;
    // The reason is on screen; with Enter the user can correct the name.
    if (!renamed && retry) input.current?.select();
    else stop();
  }

  return (
    <input
      ref={input}
      aria-label={`New name for ${entry.name}`}
      defaultValue={entry.name}
      spellCheck={false}
      autoComplete="off"
      maxLength={255}
      onBlur={() => void apply(false)}
      onKeyDown={(event) => {
        event.stopPropagation();
        if (event.key === "Enter") void apply(true);
        else if (event.key === "Escape") stop();
      }}
      className="h-6 min-w-0 flex-1 rounded-row bg-raised px-1 outline-2 outline-focus select-text"
    />
  );
}
