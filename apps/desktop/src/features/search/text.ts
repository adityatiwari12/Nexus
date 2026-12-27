import type { Chip } from "../../ipc/types";

/** Puts other words in the place a chip came from, or none. */
export function replaceWords(
  text: string,
  { start, end }: Pick<Chip, "start" | "end">,
  words: string,
): string {
  return [text.slice(0, start).trimEnd(), words, text.slice(end).trimStart()]
    .filter(Boolean)
    .join(" ");
}

/** Asks for the files that a search without a name leaves out. */
export function withToolFiles(text: string): string {
  // Behind an unfinished quotation the words would be part of it.
  const open = text.split('"').length % 2 === 0;
  return `${text.trim()}${open ? '"' : ""} including tool files`;
}

/** Characters worth showing before a match. */
const CONTEXT = 12;

export interface Part {
  text: string;
  match: boolean;
}

/** Shortens the part before the first match, so that narrow columns show it. */
export function startAtMatch(excerpt: string, terms: readonly string[]): string {
  const lower = excerpt.toLowerCase();
  const found = terms.map((term) => lower.indexOf(term)).filter((at) => at >= 0);
  const match = Math.min(...found);
  if (found.length === 0 || lower.length !== excerpt.length || match <= CONTEXT) return excerpt;
  const space = excerpt.indexOf(" ", match - CONTEXT);
  return `…${excerpt.slice(space >= 0 && space < match ? space + 1 : match)}`;
}

/** Splits a name into the parts that match and the parts between them. */
export function markMatches(name: string, terms: readonly string[]): Part[] {
  const lower = name.toLowerCase();
  // Positions only agree when lowercase letters are as long as the originals.
  if (lower.length !== name.length) return [{ text: name, match: false }];
  const marked = new Array<boolean>(name.length).fill(false);
  for (const term of terms) {
    if (!term) continue;
    for (let at = lower.indexOf(term); at !== -1; at = lower.indexOf(term, at + term.length)) {
      marked.fill(true, at, at + term.length);
    }
  }
  const parts: Part[] = [];
  for (let i = 0; i < name.length; i++) {
    const match = marked[i] ?? false;
    const last = parts.at(-1);
    if (last?.match === match) last.text += name.charAt(i);
    else parts.push({ text: name.charAt(i), match });
  }
  return parts;
}
