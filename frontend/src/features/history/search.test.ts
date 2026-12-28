import { describe, expect, it } from "vitest";
import type { HistoryEntryDto } from "../../api";
import { filterEntries } from "./search";

const entry = (patch: Partial<HistoryEntryDto>): HistoryEntryDto => ({
  id: "a".repeat(40),
  short_id: "aaaaaaa",
  summary: "add login",
  kind: "feat",
  scope: null,
  date: "2026-12-27",
  author: "Marc",
  mark: null,
  ...patch,
});

describe("filterEntries", () => {
  const entries = [
    entry({ id: "1".repeat(40), short_id: "1111111", summary: "add login", kind: "feat", scope: "ui" }),
    entry({ id: "2".repeat(40), short_id: "2222222", summary: "fix logout", kind: "fix", author: "Laura" }),
    entry({ id: "3".repeat(40), short_id: "3333333", summary: "merge branch main", kind: null, scope: null }),
  ];

  it("keeps everything for a blank query", () => {
    expect(filterEntries(entries, "").length).toBe(3);
    expect(filterEntries(entries, "   ").length).toBe(3);
  });

  it("matches summary, type(scope), id and author, case-insensitively", () => {
    expect(filterEntries(entries, "LOGIN").map((e) => e.short_id)).toStrictEqual(["1111111"]);
    expect(filterEntries(entries, "ui").map((e) => e.short_id)).toStrictEqual(["1111111"]);
    expect(filterEntries(entries, "2222222").map((e) => e.short_id)).toStrictEqual(["2222222"]);
    expect(filterEntries(entries, "laura").map((e) => e.short_id)).toStrictEqual(["2222222"]);
    expect(filterEntries(entries, "plain").map((e) => e.short_id)).toStrictEqual(["3333333"]);
  });
});
