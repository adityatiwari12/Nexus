import { ArrowUp, Pencil, Trash2 } from "lucide-react";
import { useState } from "react";
import { Dialog } from "../../components/Dialog";
import { IconButton } from "../../components/IconButton";
import type { DownloadRule, DownloadsChange } from "../../ipc/types";
import { describeRule } from "../../state/downloads";
import { useDownloads } from "../../state/context";
import { NEW_RULE, RuleEditor } from "./RuleEditor";

export function RulesDialog({ close }: { close: () => void }) {
  const rules = useDownloads((s) => s.status?.rules) ?? [];
  const waiting = useDownloads((s) => s.status?.waiting) ?? 0;
  const change = useDownloads((s) => s.change);
  const [editing, setEditing] = useState<DownloadRule | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const run = (request: DownloadsChange) => {
    void change(request).then((error) => {
      setFailure(error?.message ?? null);
    });
  };
  if (editing) {
    return (
      <RuleEditor
        key="editor"
        initial={editing}
        close={() => {
          setEditing(null);
        }}
      />
    );
  }
  return (
    <Dialog
      key="rules"
      title="Download rules"
      onClose={close}
      actions={
        <>
          <button type="button" onClick={close} className="button-primary">
            Close
          </button>
          <button
            type="button"
            onClick={() => {
              setEditing(NEW_RULE);
            }}
            className="button-secondary mr-auto"
          >
            New rule
          </button>
        </>
      }
    >
      <p>
        Rules decide about new downloads. They are tried from the top, and the first one that matches
        counts. Files only move inside your downloads folder.
      </p>
      {failure && (
        <p role="alert" className="mt-2 text-danger">
          {failure}
        </p>
      )}
      <ul className="mt-2">
        {rules.map((rule, index) => {
          const text = describeRule(rule);
          return (
            <li
              key={rule.id}
              className="flex items-start gap-1 border-t border-border py-2 first:border-t-0"
            >
              <label className="flex min-w-0 flex-1 items-start gap-2.5">
                <input
                  type="checkbox"
                  aria-label={`Use this rule. ${text}`}
                  checked={rule.enabled}
                  onChange={(event) => {
                    run({ kind: "saveRule", rule: { ...rule, enabled: event.target.checked } });
                  }}
                  className="mt-px size-4 shrink-0 accent-accent-solid"
                />
                <span
                  className={`min-w-0 break-words ${rule.enabled ? "text-primary" : "text-muted"}`}
                >
                  {text}
                </span>
              </label>
              {rule.enabled && rule.mode !== "leave" && (
                <button
                  type="button"
                  title="Suggests what this rule would do with files that are already there"
                  aria-label={`Apply to existing files. ${text}`}
                  onClick={() => {
                    run({ kind: "propose", ruleId: rule.id });
                  }}
                  className="button-secondary mr-1"
                >
                  Check existing
                </button>
              )}
              <IconButton
                icon={ArrowUp}
                label="Try earlier"
                disabled={index === 0}
                onClick={() => {
                  run({ kind: "raiseRule", id: rule.id });
                }}
              />
              <IconButton
                icon={Pencil}
                label="Edit rule"
                onClick={() => {
                  setEditing(rule);
                }}
              />
              <IconButton
                icon={Trash2}
                label="Delete rule"
                onClick={() => {
                  run({ kind: "deleteRule", id: rule.id });
                }}
              />
            </li>
          );
        })}
      </ul>
      {rules.length === 0 && <p className="mt-2">There are no rules yet, so nothing is moved.</p>}
      {waiting > 0 && (
        <p role="status" className="mt-2 text-primary">
          {waiting === 1 ? "1 download waits" : `${waiting.toLocaleString("en-US")} downloads wait`}{" "}
          for your review.
        </p>
      )}
    </Dialog>
  );
}
