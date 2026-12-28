// Pure helpers for the Git tools of R7 (amend, stash, cherry-pick, undo/reset).
// No DOM, no state: the views and dialogs only ask these functions.

import type { ConflictDto, FormDto, ResetMode } from "../../api";

/** The typed word that unlocks a hard reset in the dialog. */
export const RESET_CONFIRM_WORD = "RESET" as const;

/** True when the composer already holds something worth keeping. */
export function amendDraftHasContent(form: FormDto): boolean {
  return [form.subject, form.body, form.footer, form.scope, form.breaking].some(
    (value) => value.trim() !== "",
  );
}

export const RESET_MODES: { value: ResetMode; label: string; hint: string }[] = [
  { value: "soft", label: "soft", hint: "Commits zurücknehmen, Änderungen bleiben im Index" },
  { value: "mixed", label: "mixed", hint: "Commits zurücknehmen, Änderungen bleiben im Arbeitsbaum" },
  { value: "hard", label: "hard", hint: "Commits und Änderungen verwerfen" },
];

/** `hard` needs the typed word; every other mode is ready at once. */
export function resetConfirmEnabled(mode: ResetMode, typed: string): boolean {
  return mode !== "hard" || typed === RESET_CONFIRM_WORD;
}

/** The heading label of the conflict banner. */
export function conflictLabel(conflict: ConflictDto): string {
  if (conflict.kind === "cherry_pick") {
    return "Cherry-pick";
  }
  return conflict.kind === "stash_pop" ? "Stash-Pop" : "Konflikt";
}

/** The two actions behind "Weiter" / "Abbrechen"; none for unknown conflicts. */
export function conflictActions(conflict: ConflictDto): {
  continueAction: "cherry_pick_continue" | "stash_pop_continue";
  abortAction: "cherry_pick_abort" | "stash_pop_abort";
} | null {
  if (conflict.kind === "cherry_pick") {
    return { continueAction: "cherry_pick_continue", abortAction: "cherry_pick_abort" };
  }
  if (conflict.kind === "stash_pop") {
    return { continueAction: "stash_pop_continue", abortAction: "stash_pop_abort" };
  }
  return null;
}

/** A stash push needs at least one changed/untracked file. */
export function stashPushEnabled(
  fileCount: number,
  conflict: boolean,
  busy: boolean,
  bisecting = false,
): boolean {
  return fileCount > 0 && !conflict && !busy && !bisecting;
}

/** Trimmed message or null, so the server gets no empty `-m`. */
export function stashMessagePayload(raw: string): string | null {
  const trimmed = raw.trim();
  return trimmed === "" ? null : trimmed;
}
