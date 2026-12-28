import { describe, expect, it } from "vitest";
import { parseDiff, type DiffLine } from "./diff";
import { pairHunk, sideNumber } from "./pair";

function lines(text: string): DiffLine[] {
  return parseDiff(text).hunks[0].lines;
}

describe("pairHunk", () => {
  it("pairs unequal deletion and addition runs and leaves empty cells", () => {
    const hunk = parseDiff("@@ -1,3 +1,2 @@\n-a\n-b\n-c\n+A\n").hunks[0];
    const rows = pairHunk(hunk);
    expect(rows.map((row) => [row.left?.kind ?? null, row.left?.text ?? null, row.right?.text ?? null])).toEqual([
      ["del", "a", "A"],
      ["del", "b", null],
      ["del", "c", null],
    ]);
  });

  it("leaves the left side empty when more lines are added", () => {
    const hunk = parseDiff("@@ -1 +1,3 @@\n-x\n+X\n+Y\n+Z\n").hunks[0];
    const rows = pairHunk(hunk);
    expect(rows).toHaveLength(3);
    expect(rows[0].left?.text).toBe("x");
    expect(rows[1].left).toBeNull();
    expect(rows[1].right?.text).toBe("Y");
    expect(rows[2].right?.text).toBe("Z");
  });

  it("puts context lines on both sides", () => {
    const hunk = parseDiff("@@ -1,3 +1,3 @@\n a\n-b\n+c\n d\n").hunks[0];
    const rows = pairHunk(hunk);
    expect(rows).toHaveLength(3);
    expect(rows[0].left).toBe(rows[0].right);
    expect(rows[0].left?.kind).toBe("context");
    expect(rows[2].left?.newNo).toBe(3);
  });

  it("keeps a no-newline marker on the left only and splits runs at context", () => {
    const rows = pairHunk(parseDiff("@@ -1,3 +1,3 @@\n-a\n+b\n c\n-d\n+e\n\\ No newline\n").hunks[0]);
    expect(rows.map((row) => [row.left?.kind ?? null, row.right?.kind ?? null])).toEqual([
      ["del", "add"],
      ["context", "context"],
      ["del", "add"],
      ["meta", null],
    ]);
  });

  it("ignores an empty hunk", () => {
    expect(pairHunk({ header: "@@ -0,0 +0,0 @@", oldStart: 0, oldLines: 0, newStart: 0, newLines: 0, lines: [] })).toEqual([]);
    expect(lines("@@ -1 +1 @@\n a\n")).toHaveLength(1);
  });

  it("gives a context line its own number on each side", () => {
    const hunk = parseDiff("@@ -1,3 +1,4 @@\n a\n+b\n c\n").hunks[0];
    const context = hunk.lines.find((line) => line.text === "c")!;
    expect([context.oldNo, context.newNo]).toEqual([2, 3]);
    expect(sideNumber(context, "left")).toBe(2);
    expect(sideNumber(context, "right")).toBe(3);
    const added = hunk.lines.find((line) => line.kind === "add")!;
    expect(sideNumber(added, "left")).toBeNull();
    expect(sideNumber(added, "right")).toBe(2);
  });
});
