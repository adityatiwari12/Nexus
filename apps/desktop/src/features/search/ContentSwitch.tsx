import { useIndex } from "../../state/context";
import { describeContent, describeUnread } from "../../state/searchIndex";
import type { ContentChange } from "../../ipc/types";

/** Lets the user choose whether documents are read at all. */
export function ContentSwitch({ onFailure }: { onFailure: (message: string | null) => void }) {
  const content = useIndex((s) => s.content);
  const change = useIndex((s) => s.changeContent);
  const run = (request: ContentChange) => {
    void change(request).then((error) => {
      onFailure(error?.message ?? null);
    });
  };
  const enabled = content?.enabled ?? false;
  const unread = describeUnread(content);
  return (
    <section className="mt-4 border-t border-border pt-3">
      <label className="flex items-start gap-2.5">
        <input
          type="checkbox"
          checked={enabled}
          disabled={!content}
          onChange={(event) => {
            run(event.target.checked ? "enable" : "disable");
          }}
          className="mt-px size-4 shrink-0 accent-accent-solid"
        />
        <span className="font-semibold text-primary">Also search the text of documents</span>
      </label>
      <div className="pl-[26px]">
        <p className="mt-1">
          Nexus reads PDF, Word, Excel, PowerPoint and text files in these places. It keeps their
          text on this computer, not encrypted. Turning this off deletes the text.
        </p>
        {enabled && (
          <div className="mt-2 flex items-center gap-3">
            <div className="min-w-0 flex-1 text-meta text-muted">
              <p role="status">{describeContent(content)}</p>
              {unread && <p>{unread}</p>}
            </div>
            <button
              type="button"
              title="Deletes the kept text and reads every document again"
              onClick={() => {
                run("rebuild");
              }}
              className="button-secondary"
            >
              Read again
            </button>
          </div>
        )}
      </div>
    </section>
  );
}
