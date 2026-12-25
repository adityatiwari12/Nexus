import { useEffect, useState } from "react";
import type { Entry } from "../../ipc/types";
import { useApi } from "../../state/context";
import type { ReadyFolder } from "../../state/explorer";

/** The passages that made the visible results match, by entry. */
export function useExcerpts(
  { listingId, search }: ReadyFolder,
  visible: readonly (Entry | undefined)[],
): ReadonlyMap<number, string> {
  const api = useApi();
  const [found, setFound] = useState<ReadonlyMap<number, string>>(new Map());
  const [asked] = useState(() => new Set<number>());
  const terms = search?.terms;
  useEffect(() => {
    const entryIds = visible.flatMap((entry) =>
      entry?.inText && !asked.has(entry.id) ? [entry.id] : [],
    );
    if (!terms || entryIds.length === 0) return;
    for (const id of entryIds) asked.add(id);
    api.excerpts({ listingId, entryIds, terms }).then(
      (excerpts) => {
        setFound((before) => {
          const after = new Map(before);
          entryIds.forEach((id, index) => {
            const excerpt = excerpts[index];
            if (excerpt) after.set(id, excerpt);
          });
          return after;
        });
      },
      // The result itself is still right without its passage.
      () => undefined,
    );
  });
  return found;
}
