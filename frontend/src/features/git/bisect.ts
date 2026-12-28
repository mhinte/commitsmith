// Pure helpers for the R9 bisect banner, its confirmation dialog and the
// disabled states while a bisect runs. No DOM, no state: the banner, dialogs
// and views only ask these functions.

import type { BisectDto, BisectVerdict, CurrentCommitDto, Snapshot } from "../../api";

/** The action that marks the checked-out commit: bisect_mark good|bad. */
export function bisectMarkAction(verdict: BisectVerdict): {
  action: "bisect_mark";
  verdict: BisectVerdict;
} {
  return { action: "bisect_mark", verdict };
}

/** The action that skips the checked-out commit: bisect_skip. */
export function bisectSkipAction(): { action: "bisect_skip" } {
  return { action: "bisect_skip" };
}

/** The action that ends the bisect: bisect_reset. */
export function bisectResetAction(): { action: "bisect_reset" } {
  return { action: "bisect_reset" };
}

/**
 * The action that starts a bisect from a History commit: the selected commit
 * is good, HEAD is bad. Only call when bisectStartBlocker is null.
 */
export function bisectStartAction(good: string, bad: string): {
  action: "bisect_start";
  good: string;
  bad: string;
} {
  return { action: "bisect_start", good, bad };
}

/** Sidebar/tool badge and the banner chip: "Bisect". */
export const BISECT_BADGE = "Bisect";

/**
 * Exact wording of the hint in disabled tooltips while a bisect is active.
 * The commit bar shows the longer line (BISECT_COMMIT_BAR_HINT).
 */
export const BISECT_ACTIVE_HINT = "Bisect aktiv";

/** Exact wording of the commit bar hint line (contract R9). */
export const BISECT_COMMIT_BAR_HINT = "Bisect aktiv — Ordnen/Committen gesperrt";

/** Title of the reset confirmation. */
export const BISECT_RESET_TITLE = "Bisect beenden?";

/** Title of the start confirmation (from a History detail commit). */
export const BISECT_START_TITLE = "Bisect starten?";

/** The bisect of a snapshot; absent (old server) and null both mean none. */
export function bisectOf(snapshot: Snapshot | null | undefined): BisectDto | null {
  return snapshot?.bisect ?? null;
}

/** True while a bisect runs or its result waits for reset. */
export function bisectActive(snapshot: Snapshot | null | undefined): boolean {
  return bisectOf(snapshot) !== null;
}

/** True while git is waiting for a verdict (the banner's Gut/Schlecht mode). */
export function bisectRunning(snapshot: Snapshot | null | undefined): boolean {
  return bisectOf(snapshot)?.running === true;
}

/** "noch ~1 Schritt" / "noch ~3 Schritte"; unknown steps (restart): "läuft". */
export function bisectStepsLabel(stepsLeft: number | null | undefined): string {
  if (stepsLeft === null || stepsLeft === undefined) {
    return "läuft";
  }
  return stepsLeft === 1 ? "noch ~1 Schritt" : `noch ~${stepsLeft} Schritte`;
}

/** Short form of a commit: the short id when the server sent one. */
function commitLabel(commit: Pick<CurrentCommitDto, "short_id" | "id">): string {
  return commit.short_id || commit.id;
}

/**
 * Banner heading while running:
 * "Bisect läuft · <short> <summary> · noch ~N Schritte" (or "· läuft" when
 * the step count is unknown, e.g. after a restart).
 */
export function bisectRunningLabel(bisect: BisectDto): string {
  const parts = ["Bisect läuft"];
  if (bisect.current) {
    parts.push(`${commitLabel(bisect.current)} ${bisect.current.summary}`.trim());
  }
  parts.push(bisectStepsLabel(bisect.steps_left));
  return parts.join(" · ");
}

/**
 * Banner heading of a finished bisect:
 * "Erster schlechter Commit: <short> <summary>".
 */
export function bisectResultLabel(bisect: BisectDto): string {
  const firstBad = bisect.first_bad;
  if (!firstBad) {
    return "Bisect beendet — kein schlechter Commit gefunden";
  }
  return `Erster schlechter Commit: ${commitLabel(firstBad)} ${firstBad.summary}`.trim();
}

/**
 * The heading the banner shows: result when the bisect ended, running text
 * while git waits for a verdict, null when no bisect is active.
 */
export function bisectBannerLabel(bisect: BisectDto | null): string | null {
  if (!bisect) {
    return null;
  }
  return bisect.running ? bisectRunningLabel(bisect) : bisectResultLabel(bisect);
}

/** True when the banner shows the result (first bad commit) with Beenden. */
export function bisectResultVisible(bisect: BisectDto | null): boolean {
  return bisect !== null && !bisect.running && bisect.first_bad !== null;
}

/** True when the banner has something to show: running or a pending result. */
export function bisectBannerVisible(bisect: BisectDto | null | undefined): boolean {
  return bisect != null && (bisect.running || bisectResultVisible(bisect));
}

/**
 * Why the start confirmation may not be confirmed: a bisect is already active
 * or a merge/rebase or conflict is open. Null when starting is allowed.
 */
export function bisectStartBlocker(snapshot: Snapshot | null): string | null {
  if (bisectOf(snapshot)) {
    return "Bisect läuft bereits";
  }
  if (snapshot?.operation) {
    return "Merge/Rebase läuft";
  }
  if (snapshot?.conflict) {
    return "Konflikt offen";
  }
  return null;
}

/** The verdict buttons of the running banner are usable only while running. */
export function bisectVerdictEnabled(bisect: BisectDto | null, busy: boolean): boolean {
  return bisect?.running === true && !busy;
}

/** Beenden is always possible when a bisect is present and nothing runs. */
export function bisectResetEnabled(bisect: BisectDto | null, busy: boolean): boolean {
  return bisect !== null && !busy;
}

/** The verdict payload for a button: "good" or "bad". */
export function bisectVerdict(value: "good" | "bad"): BisectVerdict {
  return value;
}

/** The button label of a verdict: "Gut" / "Schlecht". */
export function bisectVerdictLabel(verdict: BisectVerdict): string {
  return verdict === "good" ? "Gut" : "Schlecht";
}

/** The dialog body: "<short> als gut, HEAD (<bad short>) als schlecht. Sauberer Arbeitsbaum nötig." */
export function bisectStartText(goodShort: string, badShort: string): string {
  return `${goodShort} als gut, HEAD (${badShort}) als schlecht. Sauberer Arbeitsbaum nötig.`;
}

/** Body of the reset confirmation: what Beenden restores. */
export function bisectResetText(original: string | null): string {
  return original && original.trim() !== ""
    ? `Bisect beenden und auf ${original} zurückkehren?`
    : "Bisect beenden und zum ursprünglichen Stand zurückkehren?";
}

/**
 * Disabled-state hint of a commit-level control: true when commit / amend /
 * checkout / create / stash / undo / reset / cherry-pick are refused because a
 * bisect is present (running or awaiting reset).
 */
export function bisectLocksCommit(snapshot: Snapshot | null | undefined): boolean {
  return bisectActive(snapshot);
}

/**
 * Tooltip text while a bisect is active: the hint "Bisect aktiv" plus the
 * normal explanation, so the disabled control says why.
 */
export function bisectLockHint(busyHint: string | null | undefined, active: boolean): string | undefined {
  if (!active) {
    return busyHint ?? undefined;
  }
  return busyHint ? `${BISECT_ACTIVE_HINT} — ${busyHint}` : BISECT_ACTIVE_HINT;
}
