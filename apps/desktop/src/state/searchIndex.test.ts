import { describe, expect, it } from "vitest";
import type { IndexRoot, IndexStatus } from "../ipc/types";
import { coverageOf, describeIndex } from "./searchIndex";

const root = (path: string, state: IndexRoot["state"] = "ready"): IndexRoot => ({
  path,
  name: path,
  state,
  items: 1,
  unreadable: 0,
  watched: true,
});
const status = (roots: IndexRoot[], excluded: string[] = []): IndexStatus => ({
  loaded: true,
  paused: false,
  roots,
  excluded,
  generation: 1,
});

describe("coverageOf", () => {
  it("compares whole folder names and ignores case", () => {
    const current = status([root("C:\\Work"), root("D:\\")], ["C:\\Work\\Private"]);
    expect(coverageOf(current, "c:\\work")).toBe("location");
    expect(coverageOf(current, "C:\\Work\\A")).toBe("inside");
    expect(coverageOf(current, "C:\\Workshop")).toBe("none");
    expect(coverageOf(current, "C:\\work\\private\\x")).toBe("excluded");
    expect(coverageOf(current, "D:\\x")).toBe("inside");
    expect(coverageOf(null, "D:\\x")).toBe("none");
  });
});

describe("describeIndex", () => {
  it("names what makes results incomplete, and nothing otherwise", () => {
    expect(describeIndex(null)).toBe("Loading the index…");
    expect(describeIndex(status([root("A")]))).toBeNull();
    expect(describeIndex(status([root("A"), root("B", "scanning")]))).toBe("Still reading B…");
    expect(describeIndex(status([root("A", "offline")]))).toBe("Not connected: A");
  });
});
