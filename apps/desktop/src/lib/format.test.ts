import { describe, expect, it } from "vitest";
import { formatDuration, formatSize, typeLabel } from "./format";

describe("formatSize", () => {
  it.each([
    [0, "0 bytes"],
    [1, "1 byte"],
    [1023, "1,023 bytes"],
    [1024, "1 KB"],
    [1536, "1.5 KB"],
    [1024 * 1024 - 1, "1 MB"],
    [5 * 1024 ** 3, "5 GB"],
    [123 * 1024 ** 2, "123 MB"],
  ])("%d is shown as %s", (bytes, expected) => {
    expect(formatSize(bytes)).toBe(expected);
  });
});

describe("formatDuration", () => {
  it.each([
    [200, "0:01"],
    [5000, "0:05"],
    [75_400, "1:15"],
    [3_599_600, "1:00:00"],
    [3_723_000, "1:02:03"],
  ])("%d is shown as %s", (ms, expected) => {
    expect(formatDuration(ms)).toBe(expected);
  });
});

describe("typeLabel", () => {
  it("distinguishes folders, links, known and unknown types", () => {
    expect(typeLabel({ kind: "directory", extension: "", link: false })).toBe("Folder");
    expect(typeLabel({ kind: "directory", extension: "", link: true })).toBe("Folder link");
    expect(typeLabel({ kind: "file", extension: "pdf", link: false })).toBe("PDF document");
    expect(typeLabel({ kind: "file", extension: "xyz", link: false })).toBe("XYZ file");
    expect(typeLabel({ kind: "file", extension: "", link: false })).toBe("File");
  });
});
