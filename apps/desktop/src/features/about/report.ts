import type { Diagnostics } from "../../ipc/types";
import { formatSize } from "../../lib/format";
import type { IndexState } from "../../state/searchIndex";

/** Everything a report about a problem has. No names or paths of the user. */
export function describeNexus(facts: Diagnostics, { status, content }: IndexState): string {
  const roots = (status?.roots ?? []).map(
    ({ state, items, unreadable, watched }, index) =>
      `  ${String(index + 1)}. ${state}, ${String(items)} items, ${String(unreadable)} unreadable, ${watched ? "watched" : "not watched"}`,
  );
  return [
    `Nexus ${facts.version}`,
    `Windows build ${facts.windows ?? "unknown"}`,
    `WebView2 ${facts.webView ?? "unknown"}`,
    `Window ${String(innerWidth)} x ${String(innerHeight)}, scale ${String(devicePixelRatio)}`,
    `Searchable places: ${String(roots.length)}${status?.paused ? ", paused" : ""}`,
    ...roots,
    content?.enabled
      ? `Text of documents: ${content.state}, ${String(content.documents)} read, ${String(content.pending)} left`
      : "Text of documents: off",
    "Data kept by Nexus:",
    ...facts.data.map(({ name, bytes }) => `  ${name}: ${formatSize(bytes)}`),
  ].join("\n");
}
