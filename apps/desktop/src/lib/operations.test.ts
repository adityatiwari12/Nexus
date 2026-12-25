import { describe, expect, it } from "vitest";
import { makeOperation } from "../test/fakeApi";
import { describeAmount, describeProgress, describeResult, progressOf } from "./operations";

const failure = (name: string) => ({
  name,
  error: { code: "IN_USE" as const, message: "Close the program." },
});

describe("operation wording", () => {
  it("names a single item and counts several", () => {
    expect(describeResult(makeOperation())).toBe("Copied “file-1.txt” to Work");
    expect(
      describeResult(makeOperation({ kind: "recycle", destination: null, totalItems: 3, doneItems: 3 })),
    ).toBe("Moved 3 items to the Recycle Bin");
    expect(describeResult(makeOperation({ kind: "rename", destination: "b.txt" }))).toBe(
      "Renamed “file-1.txt” to “b.txt”",
    );
  });

  it("does not overstate partial, failed and stopped work", () => {
    expect(
      describeResult(
        makeOperation({
          state: "partial",
          totalItems: 5,
          doneItems: 4,
          failed: 1,
          failures: [failure("b.txt")],
        }),
      ),
    ).toBe("Copied 4 of 5 items to Work. “b.txt”: Close the program.");
    expect(
      describeResult(makeOperation({ state: "failed", doneItems: 0, failures: [failure("x")], failed: 1 })),
    ).toBe("“file-1.txt” was not copied. Close the program.");
    expect(
      describeResult(makeOperation({ kind: "move", state: "cancelled", totalItems: 9, doneItems: 1 })),
    ).toBe("Stopped. 1 of 9 items was moved.");
    expect(describeResult(makeOperation({ state: "cancelled", totalItems: 5, doneItems: 0 }))).toBe(
      "None of the 5 items were copied.",
    );
    expect(
      describeResult(makeOperation({ state: "partial", failed: 2, failures: [failure("a\\b")] })),
    ).toBe("Copied “file-1.txt” to Work, except 2 items inside.");
  });

  it("reports progress in bytes when they are known", () => {
    const running = makeOperation({ state: "running", totalBytes: 2048, doneBytes: 1024 });
    expect(describeProgress(running)).toBe("Copying “file-1.txt” to Work");
    expect(describeAmount(running)).toBe("1 KB of 2 KB");
    expect(progressOf(running)).toBe(0.5);
    expect(progressOf(makeOperation({ totalBytes: 0 }))).toBeNull();
  });
});
