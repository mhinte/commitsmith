import { describe, expect, it } from "vitest";
import type { BisectDto, Snapshot } from "../../api";
import {
  BISECT_ACTIVE_HINT,
  BISECT_BADGE,
  BISECT_COMMIT_BAR_HINT,
  BISECT_RESET_TITLE,
  BISECT_START_TITLE,
  bisectActive,
  bisectBannerLabel,
  bisectBannerVisible,
  bisectLocksCommit,
  bisectLockHint,
  bisectMarkAction,
  bisectOf,
  bisectResetAction,
  bisectResetEnabled,
  bisectResetText,
  bisectResultLabel,
  bisectResultVisible,
  bisectRunning,
  bisectRunningLabel,
  bisectSkipAction,
  bisectStartAction,
  bisectStartBlocker,
  bisectStartText,
  bisectStepsLabel,
  bisectVerdict,
  bisectVerdictEnabled,
  bisectVerdictLabel,
} from "./bisect";

const running: BisectDto = {
  running: true,
  original: "main",
  current: { id: "1234567890abcdef", short_id: "1234567", summary: "feat: kaputt" },
  steps_left: 3,
  first_bad: null,
};

const finished: BisectDto = {
  running: false,
  original: "main",
  current: null,
  steps_left: null,
  first_bad: { id: "abcdef1234567890", short_id: "abcdef1", summary: "feat: der Übeltäter" },
};

function snapshotWith(bisect: BisectDto | null | undefined): Snapshot {
  return { bisect } as Snapshot;
}

describe("bisect banner labels", () => {
  it("builds the running heading with commit, summary and steps", () => {
    expect(bisectRunningLabel(running)).toBe(
      "Bisect läuft · 1234567 feat: kaputt · noch ~3 Schritte",
    );
  });

  it("says just 'läuft' when the step count is unknown after a restart", () => {
    expect(bisectRunningLabel({ ...running, steps_left: null })).toBe(
      "Bisect läuft · 1234567 feat: kaputt · läuft",
    );
    expect(bisectStepsLabel(null)).toBe("läuft");
    expect(bisectStepsLabel(undefined)).toBe("läuft");
  });

  it("uses the singular for one remaining step", () => {
    expect(bisectStepsLabel(1)).toBe("noch ~1 Schritt");
    expect(bisectStepsLabel(0)).toBe("noch ~0 Schritte");
    expect(bisectStepsLabel(2)).toBe("noch ~2 Schritte");
  });

  it("leaves out the commit when the server did not send one", () => {
    expect(bisectRunningLabel({ ...running, current: null })).toBe(
      "Bisect läuft · noch ~3 Schritte",
    );
  });

  it("falls back to the full id when short_id is empty", () => {
    expect(
      bisectRunningLabel({
        ...running,
        current: { id: "1234567890abcdef", short_id: "", summary: "feat: x" },
      }),
    ).toBe("Bisect läuft · 1234567890abcdef feat: x · noch ~3 Schritte");
  });

  it("shows the first bad commit as the result heading", () => {
    expect(bisectResultLabel(finished)).toBe(
      "Erster schlechter Commit: abcdef1 feat: der Übeltäter",
    );
  });

  it("explains a finished bisect without a bad commit", () => {
    expect(bisectResultLabel({ ...finished, first_bad: null })).toBe(
      "Bisect beendet — kein schlechter Commit gefunden",
    );
  });

  it("picks the heading from the state and null without a bisect", () => {
    expect(bisectBannerLabel(running)).toBe(bisectRunningLabel(running));
    expect(bisectBannerLabel(finished)).toBe(bisectResultLabel(finished));
    expect(bisectBannerLabel(null)).toBeNull();
  });

  it("shows the banner while running or with a first bad commit", () => {
    expect(bisectBannerVisible(running)).toBe(true);
    expect(bisectBannerVisible(finished)).toBe(true);
    expect(bisectBannerVisible({ ...finished, first_bad: null })).toBe(false);
    expect(bisectBannerVisible(null)).toBe(false);
    expect(bisectBannerVisible(undefined)).toBe(false);
  });

  it("treats only the finished-with-bad-commit state as the result", () => {
    expect(bisectResultVisible(finished)).toBe(true);
    expect(bisectResultVisible(running)).toBe(false);
    expect(bisectResultVisible(null)).toBe(false);
  });

  it("keeps the German copy of badge, hints and dialog titles", () => {
    expect(BISECT_BADGE).toBe("Bisect");
    expect(BISECT_ACTIVE_HINT).toBe("Bisect aktiv");
    expect(BISECT_COMMIT_BAR_HINT).toBe("Bisect aktiv — Ordnen/Committen gesperrt");
    expect(BISECT_RESET_TITLE).toBe("Bisect beenden?");
    expect(BISECT_START_TITLE).toBe("Bisect starten?");
  });
});

describe("bisect state from the snapshot", () => {
  it("is inactive when the server omits bisect or sends null", () => {
    expect(bisectOf(null)).toBeNull();
    expect(bisectOf(snapshotWith(undefined))).toBeNull();
    expect(bisectOf(snapshotWith(null))).toBeNull();
    expect(bisectActive(snapshotWith(undefined))).toBe(false);
    expect(bisectRunning(snapshotWith(undefined))).toBe(false);
  });

  it("is active and running while a bisect runs", () => {
    expect(bisectOf(snapshotWith(running))).toBe(running);
    expect(bisectActive(snapshotWith(running))).toBe(true);
    expect(bisectRunning(snapshotWith(running))).toBe(true);
    expect(bisectLocksCommit(snapshotWith(running))).toBe(true);
  });

  it("stays active but not running for the result waiting for reset", () => {
    expect(bisectActive(snapshotWith(finished))).toBe(true);
    expect(bisectRunning(snapshotWith(finished))).toBe(false);
    expect(bisectLocksCommit(snapshotWith(finished))).toBe(true);
  });
});

describe("bisect button gating", () => {
  it("enables verdict buttons only while running and idle", () => {
    expect(bisectVerdictEnabled(running, false)).toBe(true);
    expect(bisectVerdictEnabled(running, true)).toBe(false);
    expect(bisectVerdictEnabled(finished, false)).toBe(false);
    expect(bisectVerdictEnabled(null, false)).toBe(false);
  });

  it("enables Beenden for running and result alike, unless busy", () => {
    expect(bisectResetEnabled(running, false)).toBe(true);
    expect(bisectResetEnabled(finished, false)).toBe(true);
    expect(bisectResetEnabled(finished, true)).toBe(false);
    expect(bisectResetEnabled(null, false)).toBe(false);
  });

  it("maps verdicts to action payloads and button labels", () => {
    expect(bisectVerdict("good")).toBe("good");
    expect(bisectVerdict("bad")).toBe("bad");
    expect(bisectMarkAction("good")).toStrictEqual({ action: "bisect_mark", verdict: "good" });
    expect(bisectMarkAction("bad")).toStrictEqual({ action: "bisect_mark", verdict: "bad" });
    expect(bisectSkipAction()).toStrictEqual({ action: "bisect_skip" });
    expect(bisectResetAction()).toStrictEqual({ action: "bisect_reset" });
    expect(bisectStartAction("aaa111", "bbb222")).toStrictEqual({
      action: "bisect_start",
      good: "aaa111",
      bad: "bbb222",
    });
    expect(bisectVerdictLabel("good")).toBe("Gut");
    expect(bisectVerdictLabel("bad")).toBe("Schlecht");
  });

  it("blocks a start while bisect, operation or conflict is active", () => {
    expect(bisectStartBlocker(snapshotWith(running))).toBe("Bisect läuft bereits");
    expect(bisectStartBlocker(snapshotWith(finished))).toBe("Bisect läuft bereits");
    expect(
      bisectStartBlocker({
        bisect: null,
        operation: { kind: "merge", source: "main", conflicts: [], can_continue: true },
      } as unknown as Snapshot),
    ).toBe("Merge/Rebase läuft");
    expect(
      bisectStartBlocker({
        bisect: null,
        conflict: { kind: "cherry_pick", summary: "x" },
      } as unknown as Snapshot),
    ).toBe("Konflikt offen");
    expect(bisectStartBlocker({ bisect: null } as unknown as Snapshot)).toBeNull();
    expect(bisectStartBlocker(null)).toBeNull();
  });

  it("prefixes disabled tooltips with the bisect hint", () => {
    expect(bisectLockHint("zu feature/x wechseln", true)).toBe(
      "Bisect aktiv — zu feature/x wechseln",
    );
    expect(bisectLockHint("zu feature/x wechseln", false)).toBe("zu feature/x wechseln");
    expect(bisectLockHint(undefined, true)).toBe("Bisect aktiv");
    expect(bisectLockHint(null, false)).toBeUndefined();
  });
});

describe("bisect dialog texts", () => {
  it("names the selected commit as good and HEAD as bad", () => {
    expect(bisectStartText("aaa1111", "bbb2222")).toBe(
      "aaa1111 als gut, HEAD (bbb2222) als schlecht. Sauberer Arbeitsbaum nötig.",
    );
  });

  it("names the original branch in the reset confirmation", () => {
    expect(bisectResetText("main")).toBe("Bisect beenden und auf main zurückkehren?");
    expect(bisectResetText(null)).toBe("Bisect beenden und zum ursprünglichen Stand zurückkehren?");
    expect(bisectResetText("  ")).toBe("Bisect beenden und zum ursprünglichen Stand zurückkehren?");
  });
});
