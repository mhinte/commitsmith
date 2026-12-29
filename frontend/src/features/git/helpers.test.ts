import { describe, expect, it } from "vitest";
import type { FormDto } from "../../api";
import {
  amendDraftHasContent,
  conflictActions,
  conflictLabel,
  RESET_CONFIRM_WORD,
  resetConfirmEnabled,
  stashMessagePayload,
  stashPushEnabled,
} from "./helpers";

const empty: FormDto = { kind: "feat", scope: "", subject: "", body: "", footer: "", breaking: "" };

describe("git tool helpers", () => {
  it("treats a form with only a kind and whitespace as empty", () => {
    expect(amendDraftHasContent(empty)).toBe(false);
    expect(amendDraftHasContent({ ...empty, subject: "  ", scope: "\t" })).toBe(false);
  });

  it("detects content in every draft field", () => {
    for (const field of ["subject", "body", "footer", "scope", "breaking"] as const) {
      expect(amendDraftHasContent({ ...empty, [field]: "x" })).toBe(true);
    }
  });

  it("requires RESET only for hard mode", () => {
    expect(resetConfirmEnabled("soft", "")).toBe(true);
    expect(resetConfirmEnabled("mixed", "RESET")).toBe(true);
    expect(resetConfirmEnabled("hard", "")).toBe(false);
    expect(resetConfirmEnabled("hard", "reset")).toBe(false);
    expect(resetConfirmEnabled("hard", RESET_CONFIRM_WORD)).toBe(true);
  });

  it("maps conflict kinds to labels and actions", () => {
    expect(conflictLabel({ kind: "cherry_pick", summary: "x" })).toBe("Cherry-pick");
    expect(conflictLabel({ kind: "stash_pop", summary: "x" })).toBe("Stash-Pop");
    expect(conflictActions({ kind: "cherry_pick", summary: "x" })).toStrictEqual({
      continueAction: "cherry_pick_continue",
      abortAction: "cherry_pick_abort",
    });
    expect(conflictActions({ kind: "stash_pop", summary: "x" })).toStrictEqual({
      continueAction: "stash_pop_continue",
      abortAction: "stash_pop_abort",
    });
    expect(conflictLabel({ kind: "other", summary: "x" })).toBe("Konflikt");
    expect(conflictActions({ kind: "other", summary: "x" })).toBeNull();
  });

  it("disables stash push without files, in conflict or while busy", () => {
    expect(stashPushEnabled(1, false, false)).toBe(true);
    expect(stashPushEnabled(0, false, false)).toBe(false);
    expect(stashPushEnabled(1, true, false)).toBe(false);
    expect(stashPushEnabled(1, false, true)).toBe(false);
  });

  it("disables stash push while a bisect is active (R9)", () => {
    expect(stashPushEnabled(1, false, false, true)).toBe(false);
    expect(stashPushEnabled(1, false, false, false)).toBe(true);
  });

  it("sends null for an empty stash message and trims otherwise", () => {
    expect(stashMessagePayload("   ")).toBeNull();
    expect(stashMessagePayload("  wip: form ")).toBe("wip: form");
  });
});
