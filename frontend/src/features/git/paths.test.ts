import { describe, expect, it } from "vitest";
import type { Snapshot } from "../../api";
import { conflictFileKey, conflictOpenKey, conflictPaths, conflictResolveKey, hasConflict } from "./paths";

const snapshot = (patch: Partial<Snapshot>): Snapshot => ({
  revision: 1,
  version: "0.8.1",
  repo: null,
  config: {
    types: [],
    scopes: [],
    max_subject: 72,
    recommended_subject: 50,
    reference: "",
    ticket_prefix: "",
    emoji: false,
    co_author: false,
    author: "",
    branch_template: "",
  },
  form: { kind: "feat", scope: "", subject: "", body: "", footer: "", breaking: "" },
  issues: [],
  fixed: [],
  history: { total: 0, selected: null, entries: [] },
  plan: null,
  branches: [],
  files: [],
  diff: null,
  commit: null,
  message: null,
  message_id: 0,
  warnings: [],
  tag_suggestion: null,
  created_tag: null,
  branch_preview: null,
  head_pushed: false,
  stashes: [],
  reflog: [],
  conflict: null,
  amending: false,
  ...patch,
});

const file = (path: string) => ({ path, base: null, ours: "a", theirs: "b", binary: false, too_large: false });

describe("conflict path helpers", () => {
  it("builds the three focus keys", () => {
    expect(conflictOpenKey("src/a.ts")).toBe("conflict:open:src/a.ts");
    expect(conflictResolveKey("src/a.ts")).toBe("conflict:resolve:src/a.ts");
    expect(conflictFileKey("src/a.ts")).toBe("conflict-file:src/a.ts");
  });

  it("collects operation conflicts and stage files once, in order", () => {
    const s = snapshot({
      operation: {
        kind: "merge",
        source: "origin/main",
        conflicts: ["a.ts", "b.ts"],
        can_continue: false,
        files: [file("a.ts"), file("c.ts")],
      },
    });
    expect(conflictPaths(s)).toStrictEqual(["a.ts", "b.ts", "c.ts"]);
  });

  it("uses the cherry-pick/stash conflict files when no operation runs", () => {
    const s = snapshot({ conflict: { kind: "cherry_pick", summary: "x", files: [file("a.ts"), file("b.ts")] } });
    expect(conflictPaths(s)).toStrictEqual(["a.ts", "b.ts"]);
    expect(conflictPaths(null)).toStrictEqual([]);
  });

  it("tells whether a conflict is present at all", () => {
    expect(hasConflict(snapshot({}))).toBe(false);
    expect(hasConflict(null)).toBe(false);
    expect(hasConflict(snapshot({ conflict: { kind: "stash_pop", summary: "x" } }))).toBe(true);
  });
});
