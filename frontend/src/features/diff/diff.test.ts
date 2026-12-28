import { describe, expect, it } from "vitest";
import { diffNotice, diffStats, isEmptyDiff, parseDiff } from "./diff";

const SAMPLE = [
  "diff --git a/a.txt b/a.txt",
  "index 111..222 100644",
  "--- a/a.txt",
  "+++ b/a.txt",
  "@@ -1,3 +1,3 @@ function name()",
  " one",
  "-two",
  "+TWO",
  " three",
  "@@ -10,2 +10,3 @@",
  " ten",
  "+eleven",
  " twelve",
  "\\ No newline at end of file",
  "",
].join("\n");

describe("parseDiff", () => {
  it("numbers both sides and keeps the hunk context in the header", () => {
    const parsed = parseDiff(SAMPLE);
    expect(parsed.hunks).toHaveLength(2);
    expect(parsed.binary).toBe(false);
    expect(parsed.notice).toBeNull();
    const first = parsed.hunks[0];
    expect(first.header).toContain("function name()");
    expect([first.oldStart, first.oldLines, first.newStart, first.newLines]).toEqual([1, 3, 1, 3]);
    expect(first.lines.map((line) => [line.kind, line.oldNo, line.newNo, line.text])).toEqual([
      ["context", 1, 1, "one"],
      ["del", 2, null, "two"],
      ["add", null, 2, "TWO"],
      ["context", 3, 3, "three"],
    ]);
    const second = parsed.hunks[1];
    expect(second.lines.map((line) => [line.kind, line.oldNo, line.newNo, line.text])).toEqual([
      ["context", 10, 10, "ten"],
      ["add", null, 11, "eleven"],
      ["context", 11, 12, "twelve"],
      ["meta", null, null, "\\ No newline at end of file"],
    ]);
  });

  it("counts additions and deletions from the parsed lines", () => {
    expect(diffStats(parseDiff(SAMPLE))).toEqual({ add: 2, del: 1 });
  });

  it("reads a hunk header without explicit counts as one line", () => {
    const parsed = parseDiff("@@ -7 +9 @@\n-a\n+b\n");
    expect(parsed.hunks[0].oldLines).toBe(1);
    expect(parsed.hunks[0].newLines).toBe(1);
    expect(parsed.hunks[0].lines[1].newNo).toBe(9);
  });

  it("marks a new file with an empty old side", () => {
    const parsed = parseDiff(
      [
        "diff --git a/new.txt b/new.txt",
        "new file mode 100644",
        "--- /dev/null",
        "+++ b/new.txt",
        "@@ -0,0 +1,2 @@",
        "+a",
        "+b",
      ].join("\n"),
    );
    expect(parsed.hunks[0].lines.map((line) => [line.kind, line.oldNo, line.newNo])).toEqual([
      ["add", null, 1],
      ["add", null, 2],
    ]);
  });

  it("flags binary files", () => {
    const parsed = parseDiff("diff --git a/img.png b/img.png\nBinary files a/img.png and b/img.png differ\n");
    expect(parsed.binary).toBe(true);
    expect(parsed.hunks).toHaveLength(0);
    expect(isEmptyDiff(parsed)).toBe(false);
  });

  it("turns diff --cc into the merge notice", () => {
    const parsed = parseDiff("diff --cc a.txt\n");
    expect(parsed.notice).toBe("merge");
    expect(parseDiff("diff --combined a.txt\n").notice).toBe("merge");
  });

  it("handles CRLF text", () => {
    const parsed = parseDiff("@@ -1,2 +1,2 @@\r\n a\r\n-b\r\n+c\r\n");
    expect(parsed.hunks[0].lines.map((line) => line.text)).toEqual(["a", "b", "c"]);
    expect(parsed.hunks[0].lines[2].kind).toBe("add");
  });

  it("treats text without hunks as empty", () => {
    expect(isEmptyDiff(parseDiff(""))).toBe(true);
    expect(isEmptyDiff(parseDiff("diff --git a/a.txt b/a.txt\nindex 111..222\n"))).toBe(true);
  });

  it("picks the one notice line and adds the cut note to a shown diff", () => {
    expect(diffNotice(parseDiff("diff --cc a.txt\n"), false)).toBe("Merge-Commit — kein Diff");
    expect(diffNotice(parseDiff("Binary files a/x and b/x differ\n"), false)).toBe("Datei ist binär");
    expect(diffNotice(parseDiff(""), false)).toBe("keine Änderungen");
    expect(diffNotice(parseDiff(""), true)).toBe("keine Änderungen");
    expect(diffNotice(parseDiff(SAMPLE), true)).toBe("Diff zu groß — erste 20 000 Zeilen");
    expect(diffNotice(parseDiff(SAMPLE), false)).toBeNull();
  });
});
