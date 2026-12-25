import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const css = readFileSync("src/tokens/tokens.css", "utf8");

function tokens(selector: string): Record<string, string> {
  const start = css.indexOf(`${selector} {`);
  if (start < 0) throw new Error(`Missing theme ${selector}`);
  const block = css.slice(start, css.indexOf("}", start));
  return Object.fromEntries(
    [...block.matchAll(/--(\S+):\s*(#[0-9a-fA-F]{6})/g)].map((m) => [m[1], m[2]]),
  ) as Record<string, string>;
}

function luminance(hex: string): number {
  const [r, g, b] = [1, 3, 5].map((i) => {
    const c = parseInt(hex.slice(i, i + 2), 16) / 255;
    return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  }) as [number, number, number];
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrast(a: string, b: string): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x) as [number, number];
  return (hi + 0.05) / (lo + 0.05);
}

const layers = ["frame", "surface", "raised", "field", "hover", "hover-frame", "pressed"];
const pairs = [
  ...[...layers, "selected", "selected-inactive"].flatMap((background) =>
    ["text-primary", "text-secondary"].map((text) => [text, background]),
  ),
  ...["frame", "surface", "raised", "field"].map((background) => ["text-muted", background]),
  ["accent", "surface"],
  ["accent", "frame"],
  ["accent", "raised"],
  ["accent", "hover-frame"],
  ["accent-solid-text", "accent-solid"],
  ["danger", "surface"],
  ["warning", "raised"],
] as [string, string][];

describe.each([":root", '[data-theme="dark"]'])("theme %s", (selector) => {
  const theme = { ...tokens(":root"), ...tokens(selector) };

  it.each(pairs)("%s on %s meets WCAG AA", (text, background) => {
    expect(contrast(theme[text] ?? "", theme[background] ?? "")).toBeGreaterThanOrEqual(4.5);
  });

  it("keeps the focus ring distinguishable on every layer", () => {
    for (const layer of ["frame", "surface", "raised", "field", "selected"]) {
      expect(contrast(theme.focus ?? "", theme[layer] ?? "")).toBeGreaterThanOrEqual(3);
    }
  });
});
