// The unified-diff parser: pure, no DOM. It turns the raw `git diff` text the
// server sends into hunks whose lines carry their numbers on both sides.

export type DiffLineKind = "context" | "add" | "del" | "meta";

export interface DiffLine {
  kind: DiffLineKind;
  /** Line number in the old file, `null` for an added line. */
  oldNo: number | null;
  /** Line number in the new file, `null` for a deleted line. */
  newNo: number | null;
  text: string;
}

export interface Hunk {
  /** The `@@ -a,b +c,d @@ context` line as git wrote it. */
  header: string;
  oldStart: number;
  oldLines: number;
  newStart: number;
  newLines: number;
  lines: DiffLine[];
}

export interface ParsedDiff {
  hunks: Hunk[];
  binary: boolean;
  /** `diff --cc` / `diff --combined`: a merge commit has no single diff. */
  notice: "merge" | null;
}

const HUNK = /^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@/;
const BINARY = /^Binary files .* differ$/;

export function parseDiff(text: string): ParsedDiff {
  const hunks: Hunk[] = [];
  let binary = false;
  let notice: ParsedDiff["notice"] = null;
  let current: Hunk | null = null;
  let oldNo = 0;
  let newNo = 0;

  for (const line of text.split(/\r?\n/)) {
    if (line.startsWith("diff --cc ") || line.startsWith("diff --combined ")) {
      notice = "merge";
      current = null;
      continue;
    }
    if (BINARY.test(line) || line === "GIT binary patch") {
      binary = true;
      current = null;
      continue;
    }
    if (line.startsWith("diff --git ")) {
      current = null;
      continue;
    }
    const match = HUNK.exec(line);
    if (match) {
      oldNo = Number(match[1]);
      newNo = Number(match[3]);
      current = {
        header: line,
        oldStart: oldNo,
        oldLines: match[2] === undefined ? 1 : Number(match[2]),
        newStart: newNo,
        newLines: match[4] === undefined ? 1 : Number(match[4]),
        lines: [],
      };
      hunks.push(current);
      continue;
    }
    if (current === null) {
      // File headers (`index …`, `--- a/…`, `new file mode …`) and a trailing
      // empty line carry no line of their own.
      continue;
    }
    if (line.startsWith("\\")) {
      current.lines.push({ kind: "meta", oldNo: null, newNo: null, text: line });
    } else if (line.startsWith("+")) {
      current.lines.push({ kind: "add", oldNo: null, newNo: newNo++, text: line.slice(1) });
    } else if (line.startsWith("-")) {
      current.lines.push({ kind: "del", oldNo: oldNo++, newNo: null, text: line.slice(1) });
    } else if (line.startsWith(" ")) {
      current.lines.push({ kind: "context", oldNo: oldNo++, newNo: newNo++, text: line.slice(1) });
    } else if (line === "") {
      // A blank line is the empty context line some tools emit without the
      // leading space; ignore it (git itself always writes " ").
      continue;
    } else {
      // Anything else closes the hunk (e.g. `\ No newline` after the last line
      // is handled above; `-- ` signatures end it).
      current = null;
    }
  }
  return { hunks, binary, notice };
}

/** Added and deleted lines of the parsed diff, for the file header. */
export function diffStats(parsed: ParsedDiff): { add: number; del: number } {
  let add = 0;
  let del = 0;
  for (const hunk of parsed.hunks) {
    for (const line of hunk.lines) {
      if (line.kind === "add") {
        add += 1;
      } else if (line.kind === "del") {
        del += 1;
      }
    }
  }
  return { add, del };
}

/** True when the diff has nothing to show (no hunks, not binary, no notice). */
export function isEmptyDiff(parsed: ParsedDiff): boolean {
  return !parsed.binary && parsed.notice === null && parsed.hunks.length === 0;
}

/**
 * The one line a diff body shows instead of hunks: the merge notice, binary
 * files and an empty diff are exclusive states; a truncated diff shows its
 * hunks plus the cut notice.
 */
export function diffNotice(parsed: ParsedDiff, truncated: boolean): string | null {
  if (parsed.notice === "merge") {
    return "Merge-Commit — kein Diff";
  }
  if (parsed.binary) {
    return "Datei ist binär";
  }
  if (isEmptyDiff(parsed)) {
    return "keine Änderungen";
  }
  return truncated ? "Diff zu groß — erste 20 000 Zeilen" : null;
}
