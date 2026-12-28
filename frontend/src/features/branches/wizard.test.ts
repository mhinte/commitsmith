import { describe, expect, it } from "vitest";
import { BRANCH_KINDS, emptyBranchWizard, suggestBranchAction } from "./wizard";

describe("branch wizard helpers", () => {
  it("starts with feat and empty ticket/description", () => {
    expect(emptyBranchWizard()).toStrictEqual({ kind: "feat", ticket: "", description: "" });
  });

  it("offers the six server kinds in order with descriptions", () => {
    expect(BRANCH_KINDS.map((kind) => kind.value)).toStrictEqual([
      "feat",
      "fix",
      "hotfix",
      "release",
      "chore",
      "docs",
    ]);
    expect(BRANCH_KINDS.every((kind) => kind.description.length > 0)).toBe(true);
  });

  it("trims the ticket and sends null when it is empty", () => {
    expect(
      suggestBranchAction({ kind: "fix", ticket: "  TICKET-7 ", description: "typo" }),
    ).toStrictEqual({
      action: "suggest_branch",
      kind: "fix",
      ticket: "TICKET-7",
      description: "typo",
    });
    expect(
      suggestBranchAction({ kind: "chore", ticket: "   ", description: "deps" }),
    ).toStrictEqual({
      action: "suggest_branch",
      kind: "chore",
      ticket: null,
      description: "deps",
    });
  });

  it("passes the description unchanged so the server can slug it", () => {
    const action = suggestBranchAction({
      kind: "feat",
      ticket: "",
      description: "  Neue Ansicht für Export  ",
    });
    expect(action).toMatchObject({ description: "  Neue Ansicht für Export  " });
  });
});
