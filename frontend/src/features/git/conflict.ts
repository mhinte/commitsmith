// Pure helpers for the conflict resolution modal (R8b): labels, gating and
// the next conflict path after a resolved file. No DOM, no state.

import type { ConflictFileDto } from "../../api";

export type ResolutionChoice = "ours" | "theirs" | "both";

export const RESOLUTION_CHOICES: { value: ResolutionChoice; label: string; hint: string }[] = [
  { value: "ours", label: "Meine übernehmen", hint: "Die Fassung dieses Branches (ours) stagen" },
  { value: "theirs", label: "Ihre übernehmen", hint: "Die Fassung der anderen Seite (theirs) stagen" },
  { value: "both", label: "Beide übernehmen", hint: "Beide Fassungen nacheinander, mit Zeilenumbruch dazwischen" },
];

/** Button text of a choice: "Meine übernehmen" / "Ihre übernehmen" / "Beide übernehmen". */
export function resolutionLabel(choice: ResolutionChoice): string {
  return RESOLUTION_CHOICES.find((entry) => entry.value === choice)?.label ?? choice;
}

/**
 * A resolution needs an open conflict file with a present side, no binary or
 * too-large file and no running request.
 */
export function canResolve(file: ConflictFileDto | null | undefined, busy: boolean): boolean {
  if (!file || busy || file.binary || file.too_large) {
    return false;
  }
  return file.ours !== null || file.theirs !== null;
}

/** True when the choice would delete the file: only the other side is present. */
export function isDeletionChoice(file: ConflictFileDto, choice: ResolutionChoice): boolean {
  const empty = (side: string | null) => side === null;
  if (choice === "ours") {
    return empty(file.ours);
  }
  if (choice === "theirs") {
    return empty(file.theirs);
  }
  return empty(file.ours) && empty(file.theirs);
}

/**
 * The next conflict path after `current` in `paths` (wrapping around), or the
 * first remaining path when `current` is gone. Null when nothing is left.
 */
export function nextConflictPath(paths: string[], current: string | null): string | null {
  if (paths.length === 0) {
    return null;
  }
  if (current === null) {
    return paths[0] ?? null;
  }
  const index = paths.indexOf(current);
  if (index < 0) {
    return paths[0] ?? null;
  }
  return paths[(index + 1) % paths.length] ?? null;
}

/** Why the three panes cannot be shown: binary, too large, or null when they can. */
export function conflictBlockReason(file: ConflictFileDto): string | null {
  if (file.binary) {
    return "Binärdatei — kann nicht im Browser aufgelöst werden.";
  }
  if (file.too_large) {
    return "Datei ist zu groß (über 2 MiB) — bitte im Editor auflösen.";
  }
  return null;
}

/** A side as pane text, with an explicit hint for an absent side. */
export function sideText(side: string | null): string {
  return side === null ? "(in dieser Fassung nicht vorhanden)" : side;
}
