import { describe, expect, it } from "vitest";
import type { BranchDto, FormDto, HistoryEntryDto } from "./api";
import { entryLabel, footerHint, previewText, syncBadge, typeLabel, versionLabel } from "./format";

const form = (patch: Partial<FormDto> = {}): FormDto => ({
  kind: "feat",
  scope: "",
  subject: "",
  body: "",
  footer: "",
  breaking: "",
  ...patch,
});

describe("previewText", () => {
  it("renders a bare subject", () => {
    expect(previewText(form({ subject: "add login" }))).toBe("feat: add login");
  });

  it("adds scope, bang, body, breaking and footer", () => {
    const text = previewText(
      form({
        scope: "ui",
        subject: "drop old theme",
        body: "why\n\nmore",
        breaking: "the theme key is gone",
        footer: "Refs ABC-1",
      }),
    );
    expect(text).toBe(
      "feat(ui)!: drop old theme\n\nwhy\n\nmore\n\nBREAKING CHANGE: the theme key is gone\n\nRefs ABC-1",
    );
  });

  it("trims each part and drops empty ones", () => {
    expect(previewText(form({ scope: " ui ", subject: " x ", body: "  ", footer: "  " }))).toBe(
      "feat(ui): x",
    );
  });
});

const branch = (patch: Partial<BranchDto> = {}): BranchDto => ({
  name: "main",
  head: true,
  remote: false,
  upstream: null,
  ahead: 0,
  behind: 0,
  ...patch,
});

describe("syncBadge", () => {
  it("is none without tracking numbers", () => {
    expect(syncBadge(branch({ ahead: null, behind: null }))).toBeNull();
  });

  it("ticks a branch in sync", () => {
    expect(syncBadge(branch())).toBe("✓");
  });

  it("reports ahead and behind", () => {
    expect(syncBadge(branch({ ahead: 2, behind: 1 }))).toBe("↑2↓1");
  });
});

const entry = (patch: Partial<HistoryEntryDto> = {}): HistoryEntryDto => ({
  id: "a".repeat(40),
  short_id: "aaaaaaa",
  summary: "s",
  kind: null,
  scope: null,
  date: "2026-12-27",
  author: "M",
  mark: null,
  ...patch,
});

describe("entryLabel", () => {
  it("labels a plain commit", () => {
    expect(entryLabel(entry())).toBe("aaaaaaa  plain  s");
  });

  it("includes the scope", () => {
    expect(entryLabel(entry({ kind: "fix", scope: "ui" }))).toBe("aaaaaaa  fix(ui)  s");
  });
});

describe("versionLabel", () => {
  it("prefixes a bare version", () => {
    expect(versionLabel("0.8.1")).toBe("v0.8.1");
  });

  it("keeps an existing v", () => {
    expect(versionLabel("v0.8.1")).toBe("v0.8.1");
  });

  it("is empty for an empty answer", () => {
    expect(versionLabel("  ")).toBe("");
  });
});

describe("typeLabel", () => {
  it("shows the emoji when enabled and present", () => {
    expect(typeLabel("feat", "✨", true)).toBe("✨ feat");
  });

  it("hides the emoji when disabled or missing", () => {
    expect(typeLabel("feat", "✨", false)).toBe("feat");
    expect(typeLabel("feat", null, true)).toBe("feat");
    expect(typeLabel("feat", "", true)).toBe("feat");
  });
});

describe("footerHint", () => {
  it("uses reference and ticket prefix", () => {
    expect(footerHint("Closes", "TICKET-")).toBe("z. B. Closes TICKET-12");
  });

  it("drops an empty reference", () => {
    expect(footerHint("", "ABC-")).toBe("z. B. ABC-12");
  });

  it("keeps the number when the prefix is empty", () => {
    expect(footerHint("Refs", "")).toBe("z. B. Refs 12");
  });
});
