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

export interface Part {
  text: string;
  match: boolean;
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
