import { beforeEach, describe, expect, it, vi } from "vitest";
import { readThumbnail } from "../ipc/thumbnails";
import { ThumbnailStore } from "./thumbnails";

const revoked: string[] = [];
beforeEach(() => {
  let next = 1;
  revoked.length = 0;
  URL.createObjectURL = () => `blob:${String(next++)}`;
  URL.revokeObjectURL = (url) => revoked.push(url);
});

const image = (bytes: number) => ({ kind: "image" as const, image: new Uint8Array(bytes) });

describe("ThumbnailStore", () => {
  it("drops the image used longest ago when it is full", () => {
    const store = new ThumbnailStore(10_000);
    store.put("a", image(3000));
    store.put("b", image(3000));
    expect(store.has("a", false)).toBe(true);
    store.put("c", image(3000));
    expect(["a", "b", "c"].map((key) => store.url(key))).toEqual(["blob:1", undefined, "blob:3"]);
    expect(revoked).toEqual(["blob:2"]);
  });

  it("remembers that there is no thumbnail", () => {
    const store = new ThumbnailStore();
    expect(store.has("a", false)).toBe(false);
    store.put("a", { kind: "none" });
    expect(store.has("a", false)).toBe(true);
    expect(store.url("a")).toBeNull();
  });

  it("tells only those who wait for the file", () => {
    const store = new ThumbnailStore();
    const [a, b] = [vi.fn(), vi.fn()];
    const stop = store.subscribe("a", a);
    store.subscribe("b", b);
    store.put("a", image(1));
    stop();
    store.put("a", image(1));
    expect(a).toHaveBeenCalledTimes(1);
    expect(b).not.toHaveBeenCalled();
    expect(revoked).toEqual(["blob:1"]);
  });
});

describe("the length of a video", () => {
  it("is asked for until it is known, and stays with a newer picture", () => {
    const store = new ThumbnailStore();
    store.put("a", { kind: "duration", ms: 5000 });
    expect(store.duration("a")).toBeUndefined();
    store.put("a", image(1));
    expect(store.has("a", true)).toBe(false);
    const notify = vi.fn();
    store.subscribe("a", notify);
    store.put("a", { kind: "duration", ms: 5000 });
    expect(notify).toHaveBeenCalledTimes(1);
    expect(store.has("a", true)).toBe(true);
    store.put("a", image(1));
    expect(store.duration("a")).toBe(5000);
    store.put("b", { kind: "none" });
    expect(store.has("b", true)).toBe(true);
  });
});

describe("readThumbnail", () => {
  function message(id: number, kind: number, content: Uint8Array) {
    const bytes = new Uint8Array(8 + content.length);
    new DataView(bytes.buffer).setUint32(0, id, true);
    new DataView(bytes.buffer).setUint32(4, kind, true);
    bytes.set(content, 8);
    return bytes.buffer;
  }

  it("reads each kind of answer", () => {
    expect(readThumbnail(message(7, 0, new Uint8Array()))).toEqual({
      id: 7,
      answer: { kind: "none" },
    });
    const { answer } = readThumbnail(message(8, 1, new Uint8Array([1, 2])));
    expect(answer.kind === "image" && [...answer.image]).toEqual([1, 2]);
    const length = (ms: number) => new Uint8Array(new Float64Array([ms]).buffer);
    expect(readThumbnail(message(9, 2, length(5000))).answer).toEqual({ kind: "duration", ms: 5000 });
    expect(readThumbnail(message(9, 2, length(-1))).answer).toEqual({ kind: "duration", ms: null });
  });
});
