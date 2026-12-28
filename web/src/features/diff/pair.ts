// Side-by-side pairing: the pure half of the split view. Deletion runs and
// addition runs of a hunk are paired row by row; context lines sit on both
// sides; the longer run leaves empty cells on the short side.

import type { DiffLine, Hunk } from "./diff";

export interface PairRow {
  left: DiffLine | null;
  right: DiffLine | null;
}

/**
 * The line number a cell of the split view shows: strictly its own side.
 * A cell that only carries a deletion shows the old number on the left, an
 * addition the new number on the right, and a context line both.
 */
export function sideNumber(line: DiffLine, side: "left" | "right"): number | null {
  return side === "left" ? line.oldNo : line.newNo;
}

export function pairHunk(hunk: Hunk): PairRow[] {
  const rows: PairRow[] = [];
  const lines = hunk.lines;
  let index = 0;
  while (index < lines.length) {
    const line = lines[index];
    if (line.kind === "context") {
      rows.push({ left: line, right: line });
      index += 1;
      continue;
    }
    if (line.kind === "meta") {
      // `\ No newline at end of file` belongs to the line above: left only,
      // drawn full width by the view.
      rows.push({ left: line, right: null });
      index += 1;
      continue;
    }
    const dels: DiffLine[] = [];
    const adds: DiffLine[] = [];
    while (index < lines.length && (lines[index].kind === "del" || lines[index].kind === "add")) {
      const change = lines[index];
      if (change.kind === "del") {
        dels.push(change);
      } else {
        adds.push(change);
      }
      index += 1;
    }
    const count = Math.max(dels.length, adds.length);
    for (let k = 0; k < count; k += 1) {
      rows.push({ left: dels[k] ?? null, right: adds[k] ?? null });
    }
  }
  return rows;
}
