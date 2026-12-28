// Pure helpers for the paths of an open conflict: which paths the operation or
// cherry-pick/stash conflict lists, and how focus keys are spelled. Shared by
// the store (focus/next path) and the banners (buttons).

import type { Snapshot } from "../../api";

/** Focus key of a clickable conflict path in a banner. */
export function conflictOpenKey(path: string): string {
  return `conflict:open:${path}`;
}

/** Focus key of the "Auflösen" button of a conflicted file row. */
export function conflictResolveKey(path: string): string {
  return `conflict:resolve:${path}`;
}

/**
 * In the conflict modal, the pane's focus target for a path (so a resolve that
 * moves to the next file puts the keyboard on the new pane).
 */
export function conflictFileKey(path: string): string {
  return `conflict-file:${path}`;
}

/**
 * Unmerged paths of the current snapshot: the running operation's conflict
 * list (plus its stage files, which carry the same paths), else the
 * cherry-pick/stash conflict files; unique, order kept.
 */
export function conflictPaths(snapshot: Snapshot | null): string[] {
  if (!snapshot) {
    return [];
  }
  const operation = snapshot.operation ?? null;
  const list = operation
    ? [...(operation.conflicts ?? []), ...(operation.files ?? []).map((file) => file.path)]
    : (snapshot.conflict?.files ?? []).map((file) => file.path);
  return [...new Set(list)];
}

/** True when the snapshot is in a state where the conflict modal makes sense. */
export function hasConflict(snapshot: Snapshot | null): boolean {
  return snapshot !== null && (snapshot.operation != null || snapshot.conflict != null);
}
