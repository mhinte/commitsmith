import { describe, expect, it } from "vitest";
import type { SettingsValues } from "../../api";
import {
  buildPatch,
  draftText,
  hasEdits,
  newDraft,
  parseCount,
  parseScopes,
  setDraftBool,
  setDraftText,
} from "./draft";

function values(overrides: Partial<SettingsValues> = {}): SettingsValues {
  return {
    author: "Marc",
    user: "marc",
    prefix: "",
    profile: "conventional",
    scopes: ["api", "ui"],
    ticket_prefix: "TICKET-",
    reference: "Refs",
    branch_template: "feat/{ticket}",
    emoji: false,
    co_author: false,
    co_author_name: "",
    max_subject: 72,
    recommended_subject: 50,
    release_tag_prefix: "v",
    release_base_branch: "",
    history_depth: 50,
    ...overrides,
  };
}

describe("settings draft", () => {
  it("starts without edits and shows scopes one per line", () => {
    const draft = newDraft(values());
    expect(buildPatch(draft)).toStrictEqual({ patch: {}, problems: [] });
    expect(hasEdits(draft)).toBe(false);
    expect(draftText(draft, "scopes")).toBe("api\nui");
    expect(draftText(draft, "max_subject")).toBe("72");
  });

  it("patches only the text field that changed", () => {
    const draft = newDraft(values());
    setDraftText(draft, "author", "Someone Else");
    expect(buildPatch(draft).patch).toStrictEqual({ author: "Someone Else" });
    setDraftText(draft, "co_author_name", "Co Person");
    expect(buildPatch(draft).patch).toStrictEqual({
      author: "Someone Else",
      co_author_name: "Co Person",
    });
  });

  it("reverting a field to its loaded value removes it from the patch", () => {
    const draft = newDraft(values());
    setDraftText(draft, "author", "Someone Else");
    setDraftText(draft, "author", "Marc");
    expect(buildPatch(draft).patch).toStrictEqual({});
    expect(hasEdits(draft)).toBe(false);
  });

  it("leaves the loaded values alone when the draft is edited", () => {
    const loaded = values();
    const draft = newDraft(loaded);
    setDraftText(draft, "author", "New");
    draft.values.scopes.push("extra");
    expect(draft.base.author).toBe("Marc");
    expect(loaded.author).toBe("Marc");
    expect(loaded.scopes).toStrictEqual(["api", "ui"]);
  });

  it("parses scopes from lines and commas, trimming and deduplicating", () => {
    expect(parseScopes("api\n ui, api\n\ncli ,")).toStrictEqual(["api", "ui", "cli"]);
    expect(parseScopes("  ")).toStrictEqual([]);
  });

  it("patches scopes only when the parsed list differs", () => {
    const draft = newDraft(values());
    setDraftText(draft, "scopes", "api, ui");
    expect(buildPatch(draft).patch).toStrictEqual({});
    setDraftText(draft, "scopes", "api\nui\ncli");
    expect(buildPatch(draft).patch).toStrictEqual({ scopes: ["api", "ui", "cli"] });
  });

  it("keeps a scope textarea text while the list stays parsed", () => {
    const draft = newDraft(values());
    setDraftText(draft, "scopes", "api, ui");
    expect(draftText(draft, "scopes")).toBe("api, ui");
    expect(draft.values.scopes).toStrictEqual(["api", "ui"]);
  });

  it("patches boolean switches", () => {
    const draft = newDraft(values());
    setDraftBool(draft, "emoji", true);
    setDraftBool(draft, "co_author", true);
    expect(buildPatch(draft).patch).toStrictEqual({ emoji: true, co_author: true });
    setDraftBool(draft, "emoji", false);
    expect(buildPatch(draft).patch).toStrictEqual({ co_author: true });
  });

  it("parses numbers and patches them as numbers", () => {
    const draft = newDraft(values());
    setDraftText(draft, "max_subject", " 60 ");
    expect(buildPatch(draft).patch).toStrictEqual({ max_subject: 60 });
    expect(draft.values.max_subject).toBe(60);
    expect(parseCount("80")).toBe(80);
    expect(parseCount("")).toBeNull();
    expect(parseCount("-1")).toBeNull();
    expect(parseCount("1.5")).toBeNull();
    expect(parseCount("abc")).toBeNull();
  });

  it("reports an invalid number with its field name and sends no patch", () => {
    const draft = newDraft(values());
    setDraftText(draft, "max_subject", "viel");
    setDraftText(draft, "author", "New");
    const result = buildPatch(draft);
    expect(result.patch).toStrictEqual({ author: "New" });
    expect(result.problems).toStrictEqual([
      { field: "max_subject", message: "max_subject: ganze Zahl erwartet" },
    ]);
    expect(draft.values.max_subject).toBe(72);
    expect(draftText(draft, "max_subject")).toBe("viel");
    expect(hasEdits(draft)).toBe(true);
  });

  it("flags edits for any number field, also when the value is unchanged", () => {
    for (const field of ["max_subject", "recommended_subject", "history_depth"] as const) {
      const draft = newDraft(values());
      setDraftText(draft, field, "7");
      expect(buildPatch(draft).patch).toStrictEqual({ [field]: 7 });
    }
  });
});
