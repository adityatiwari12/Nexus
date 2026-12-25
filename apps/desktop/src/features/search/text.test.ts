import { describe, expect, it } from "vitest";
import { markMatches, replaceWords } from "./text";

describe("replaceWords", () => {
  const text = "red  pdf from today, big";
  it("puts other words in place and tidies the spaces around them", () => {
    expect(replaceWords(text, { start: 9, end: 19 }, "created 2026-01-02")).toBe(
      "red  pdf created 2026-01-02 , big",
    );
    expect(replaceWords("a pdf b", { start: 2, end: 5 }, "")).toBe("a b");
    expect(replaceWords("pdf", { start: 0, end: 3 }, "")).toBe("");
  });
});

describe("markMatches", () => {
  const marked = (name: string, terms: string[]) =>
    markMatches(name, terms)
      .map(({ text, match }) => (match ? `[${text}]` : text))
      .join("");
  it("marks every occurrence of every term, ignoring case", () => {
    expect(marked("Report on reports.pdf", ["report"])).toBe("[Report] on [report]s.pdf");
    expect(marked("abcd", ["bc", "cd"])).toBe("a[bcd]");
    expect(marked("plain.txt", [])).toBe("plain.txt");
  });
  it("marks nothing when lowercase text has other positions", () => {
    expect(marked("İstanbul report", ["report"])).toBe("İstanbul report");
  });
});
