import { describe, expect, it } from "vitest";
import type { ConflictFileDto, FileDto } from "../../api";
import { isConflicted } from "../files/fileList";
import {
  canResolve,
  conflictBlockReason,
  isDeletionChoice,
  nextConflictPath,
  RESOLUTION_CHOICES,
  resolutionLabel,
  sideText,
} from "./conflict";

const file = (patch: Partial<ConflictFileDto> = {}): ConflictFileDto => ({
  path: "src/a.ts",
  base: "base\n",
  ours: "ours\n",
  theirs: "theirs\n",
  binary: false,
  too_large: false,
  ...patch,
});

const listFile = (patch: Partial<FileDto> & { index?: FileDto["index"] }): FileDto => ({
  path: "src/a.ts",
  origin: null,
  index: "conflicted",
  worktree: "conflicted",
  staged: "unstaged",
  add: 0,
  del: 0,
  ...patch,
});

describe("resolution labels", () => {
  it("maps every choice to its German button text", () => {
    expect(resolutionLabel("ours")).toBe("Meine übernehmen");
    expect(resolutionLabel("theirs")).toBe("Ihre übernehmen");
    expect(resolutionLabel("both")).toBe("Beide übernehmen");
  });

  it("offers exactly three choices", () => {
    expect(RESOLUTION_CHOICES.map((entry) => entry.value)).toStrictEqual(["ours", "theirs", "both"]);
    expect(RESOLUTION_CHOICES.map((entry) => entry.label)).toStrictEqual([
      "Meine übernehmen",
      "Ihre übernehmen",
      "Beide übernehmen",
    ]);
  });
});

describe("canResolve", () => {
  it("is true only with an open, present, editable conflict file and no busy state", () => {
    expect(canResolve(file(), false)).toBe(true);
    expect(canResolve(file(), true)).toBe(false);
    expect(canResolve(null, false)).toBe(false);
    expect(canResolve(undefined, false)).toBe(false);
  });

  it("refuses binary, too large and fully deleted files", () => {
    expect(canResolve(file({ binary: true }), false)).toBe(false);
    expect(canResolve(file({ too_large: true }), false)).toBe(false);
    expect(canResolve(file({ ours: null, theirs: null }), false)).toBe(false);
    // One side present (add/add or delete/modify) stays resolvable.
    expect(canResolve(file({ ours: null, theirs: "x" }), false)).toBe(true);
    expect(canResolve(file({ ours: "x", theirs: null }), false)).toBe(true);
  });
});

describe("isDeletionChoice", () => {
  it("flags a choice whose side is absent and 'both' with no sides at all", () => {
    expect(isDeletionChoice(file(), "ours")).toBe(false);
    expect(isDeletionChoice(file({ ours: null }), "ours")).toBe(true);
    expect(isDeletionChoice(file({ theirs: null }), "theirs")).toBe(true);
    expect(isDeletionChoice(file({ ours: null, theirs: null }), "both")).toBe(true);
    expect(isDeletionChoice(file({ ours: null, theirs: "x" }), "both")).toBe(false);
  });
});

describe("nextConflictPath", () => {
  const paths = ["a.ts", "b.ts", "c.ts"];

  it("moves to the next path and wraps around", () => {
    expect(nextConflictPath(paths, "a.ts")).toBe("b.ts");
    expect(nextConflictPath(paths, "b.ts")).toBe("c.ts");
    expect(nextConflictPath(paths, "c.ts")).toBe("a.ts");
  });

  it("starts at the first remaining path when the current one is gone or unknown", () => {
    expect(nextConflictPath(["b.ts", "c.ts"], "a.ts")).toBe("b.ts");
    expect(nextConflictPath(paths, null)).toBe("a.ts");
  });

  it("returns null when nothing is left", () => {
    expect(nextConflictPath([], "a.ts")).toBeNull();
    expect(nextConflictPath([], null)).toBeNull();
  });
});

describe("file list conflict helpers", () => {
  it("detects conflicted rows from index or worktree state", () => {
    expect(isConflicted(listFile({}))).toBe(true);
    expect(isConflicted(listFile({ index: null, worktree: "conflicted" }))).toBe(true);
    expect(isConflicted(listFile({ index: "modified", worktree: "modified" }))).toBe(false);
  });

});

describe("conflictBlockReason and sideText", () => {
  it("explains binary and too-large files, null otherwise", () => {
    expect(conflictBlockReason(file())).toBeNull();
    expect(conflictBlockReason(file({ binary: true }))).toMatch(/Binärdatei/);
    expect(conflictBlockReason(file({ too_large: true }))).toMatch(/zu groß/);
  });

  it("marks an absent side explicitly", () => {
    expect(sideText("x")).toBe("x");
    expect(sideText(null)).toMatch(/nicht vorhanden/);
    expect(sideText(null)).not.toBe(sideText(""));
  });


});
