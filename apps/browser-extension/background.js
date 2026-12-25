// Runs when a download finishes, and sends one message to Nexus on this
// computer. Addresses are cut down to the name of the site before they leave
// this file, so Nexus never sees what was requested from it.

const NEXUS = "io.github.adityatiwari12.nexus";

/** The site in an address, or null for anything that has none. */
export function siteOf(address) {
  try {
    // A page can build a file itself: "blob:https://example.com/…".
    const url = new URL(address?.startsWith("blob:") ? address.slice(5) : address);
    return url.protocol === "https:" || url.protocol === "http:" ? url.hostname : null;
  } catch {
    return null;
  }
}

/** What Nexus is told about a finished download. */
export function describe(item) {
  return {
    version: 1,
    path: item.filename,
    page: siteOf(item.referrer),
    host: siteOf(item.finalUrl || item.url),
    size: item.fileSize >= 0 ? item.fileSize : null,
    finishedMs: Date.parse(item.endTime) || Date.now(),
  };
}

async function report(id) {
  const [item] = await chrome.downloads.search({ id });
  if (!item || item.incognito || item.state !== "complete") return;
  try {
    await chrome.runtime.sendNativeMessage(NEXUS, describe(item));
  } catch {
    // Nexus is not installed or not connected. It judges by other signs then.
  }
}

globalThis.chrome?.downloads?.onChanged.addListener(({ id, state }) => {
  if (state?.current === "complete") void report(id);
});
