// Pure helpers for the working-copy file list: status letter, scope + text
// filter, directory/file split. No DOM.

import type { FileDto, FileState } from "../../api";

export type FileScope = "all" | "staged" | "open";

const LETTERS: Record<FileState, string> = {
  added: "A",
  modified: "M",
  deleted: "D",
  renamed: "R",
  copied: "C",
  untracked: "?",
  conflicted: "U",
};

/** One-letter status: the worktree state wins over the index state. */
export function fileStatusLetter(file: FileDto): string {
  const state = file.worktree ?? file.index;
  return state ? LETTERS[state] : "M";
}

/** Files that match a stage scope and a text query (path or origin). */
export function filterFiles(files: FileDto[], scope: FileScope, query: string): FileDto[] {
  const needle = query.trim().toLowerCase();
  return files.filter((file) => {
    if (scope === "staged" && file.staged === "unstaged") {
      return false;
    }
    if (scope === "open" && file.staged === "staged") {
      return false;
    }
    if (!needle) {
      return true;
    }
    return (
      file.path.toLowerCase().includes(needle) ||
      (file.origin?.toLowerCase().includes(needle) ?? false)
    );
  });
}

/** Paths with a working-tree change: the only rows "Verwerfen" may touch. */
export function discardablePaths(files: FileDto[]): string[] {
  return files.filter((file) => file.worktree !== null).map((file) => file.path);
}

/** True for a row whose index or worktree state is conflicted (unmerged). */
export function isConflicted(file: FileDto): boolean {
  return file.index === "conflicted" || file.worktree === "conflicted";
}

/** `dir/` and `name` of a path; the directory keeps its separator. */
export function splitPath(path: string): [string, string] {
  const cut = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
  return cut < 0 ? ["", path] : [path.slice(0, cut + 1), path.slice(cut + 1)];
}
