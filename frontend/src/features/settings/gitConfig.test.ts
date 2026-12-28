import { describe, expect, it } from "vitest";
import type { GitConfigDto } from "../../api";
import {
  buildGitPatch,
  gitDraftDirty,
  newGitDraft,
  setGitDraftText,
} from "./gitConfig";

function config(overrides: Partial<GitConfigDto> = {}): GitConfigDto {
  return {
    name: "Marc",
    email: "marc@example.org",
    name_source: "global",
    email_source: "global",
    local_name: "",
    local_email: "",
    global_path: "/home/marc/.gitconfig",
    ...overrides,
  };
}

describe("git config draft", () => {
  it("starts from the effective values and is not dirty", () => {
    const draft = newGitDraft(config());
    expect(draft.name).toBe("Marc");
    expect(draft.email).toBe("marc@example.org");
    expect(gitDraftDirty(draft)).toBe(false);
    expect(buildGitPatch(draft)).toEqual({ patch: {}, problems: [] });
  });

  it("treats unset values as empty fields", () => {
    const draft = newGitDraft(config({ name: null, email: null }));
    expect(draft.name).toBe("");
    expect(gitDraftDirty(draft)).toBe(false);
  });

  it("sends only changed keys, trimmed", () => {
    const draft = newGitDraft(config());
    setGitDraftText(draft, "name", "  Marc Muster  ");
    expect(buildGitPatch(draft)).toEqual({
      patch: { name: "Marc Muster" },
      problems: [],
    });
  });

  it("sends both keys when both changed", () => {
    const draft = newGitDraft(config());
    setGitDraftText(draft, "name", "Neu");
    setGitDraftText(draft, "email", "neu@example.org");
    expect(buildGitPatch(draft).patch).toEqual({
      name: "Neu",
      email: "neu@example.org",
    });
  });

  it("reports a cleared field locally instead of sending it", () => {
    const draft = newGitDraft(config());
    setGitDraftText(draft, "email", "   ");
    expect(buildGitPatch(draft)).toEqual({
      patch: {},
      problems: ["user.email: darf nicht leer sein"],
    });
  });

  it("ignores whitespace-only changes", () => {
    const draft = newGitDraft(config());
    setGitDraftText(draft, "name", "Marc  ");
    expect(buildGitPatch(draft).patch).toEqual({});
  });
});
