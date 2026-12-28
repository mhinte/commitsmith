import { describe, expect, it } from "vitest";
import type { FileDto, FileState, StagedState } from "../../api";
import { discardablePaths, fileStatusLetter, filterFiles, splitPath } from "./fileList";

const file = (
  patch: Partial<FileDto> & { staged?: StagedState; index?: FileState | null },
): FileDto => ({
  path: "src/app.ts",
  origin: null,
  index: null,
  worktree: "modified",
  staged: "unstaged",
  add: 0,
  del: 0,
  ...patch,
});

describe("fileStatusLetter", () => {
  it("prefers the worktree state and falls back to the index", () => {
    expect(fileStatusLetter(file({ index: "added", worktree: "modified" }))).toBe("M");
    expect(fileStatusLetter(file({ index: "added", worktree: null }))).toBe("A");
    expect(fileStatusLetter(file({ index: null, worktree: "untracked" }))).toBe("?");
    expect(fileStatusLetter(file({ worktree: "deleted", staged: "staged" }))).toBe("D");
    expect(fileStatusLetter(file({ worktree: "renamed" }))).toBe("R");
    expect(fileStatusLetter(file({ worktree: "copied" }))).toBe("C");
    expect(fileStatusLetter(file({ worktree: "conflicted" }))).toBe("U");
  });
});

describe("filterFiles", () => {
  const files = [
    file({ path: "src/app.ts", staged: "unstaged" }),
    file({ path: "notes.txt", worktree: "untracked", staged: "unstaged" }),
    file({ path: "src/ui/theme.ts", staged: "partial" }),
    file({ path: "NEW.md", worktree: "added", index: "added", staged: "staged" }),
    file({ path: "lib/moved.ts", origin: "old/place.ts", worktree: "renamed", staged: "staged" }),
  ];

  it("keeps everything for scope all without a query", () => {
    expect(filterFiles(files, "all", "").length).toBe(5);
  });

  it("treats partial files as staged and open", () => {
    const paths = (scope: "staged" | "open") => filterFiles(files, scope, "").map((f) => f.path);
    expect(paths("staged")).toStrictEqual(["src/ui/theme.ts", "NEW.md", "lib/moved.ts"]);
    expect(paths("open")).toStrictEqual(["src/app.ts", "notes.txt", "src/ui/theme.ts"]);
  });

  it("searches path and origin case-insensitively", () => {
    expect(filterFiles(files, "all", "THEME").map((f) => f.path)).toStrictEqual(["src/ui/theme.ts"]);
    expect(filterFiles(files, "all", "old/place").map((f) => f.path)).toStrictEqual(["lib/moved.ts"]);
    expect(filterFiles(files, "all", "  ").length).toBe(5);
  });

  it("combines scope and query", () => {
    expect(filterFiles(files, "staged", "new").map((f) => f.path)).toStrictEqual(["NEW.md"]);
  });
});

describe("discardablePaths", () => {
  it("keeps rows with a worktree change and drops index-only rows", () => {
    const files = [
      file({ path: "modified.ts", worktree: "modified" }),
      file({ path: "deleted.ts", worktree: "deleted", staged: "staged" }),
      file({ path: "notes.txt", worktree: "untracked", index: null }),
      file({ path: "staged-only.ts", worktree: null, index: "added", staged: "staged" }),
      file({ path: "staged-rename.ts", worktree: null, index: "renamed", staged: "staged" }),
    ];
    expect(discardablePaths(files)).toStrictEqual(["modified.ts", "deleted.ts", "notes.txt"]);
  });

  it("is empty when only index changes exist", () => {
    expect(
      discardablePaths([file({ path: "new.ts", worktree: null, index: "added", staged: "staged" })]),
    ).toStrictEqual([]);
  });
});

describe("splitPath", () => {
  it("splits directory and file name", () => {
    expect(splitPath("src/ui/theme.ts")).toStrictEqual(["src/ui/", "theme.ts"]);
    expect(splitPath("notes.txt")).toStrictEqual(["", "notes.txt"]);
    expect(splitPath("a\\b\\c.ts")).toStrictEqual(["a\\b\\", "c.ts"]);
  });
});
