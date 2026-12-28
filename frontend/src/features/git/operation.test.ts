import { describe, expect, it } from "vitest";
import type { MergePreviewDto, OperationDto } from "../../api";
import {
  commitCountLabel,
  conflictCountLabel,
  executeAction,
  integrationEnabled,
  operationBadge,
  operationCanContinue,
  operationLabel,
  previewExecuteEnabled,
  previewFastForwardLabel,
  previewFocusKey,
  previewKindLabel,
  previewTitle,
} from "./operation";

const merge: OperationDto = {
  kind: "merge",
  source: "origin/main",
  conflicts: ["src/a.ts"],
  can_continue: false,
};

const cleanPreview: MergePreviewDto = {
  kind: "merge",
  source: "origin/main",
  head: "aaa",
  source_id: "bbb",
  commits: [{ id: "bbb", short_id: "bbb", summary: "feat: x" }],
  fast_forward: true,
  conflicts: [],
  can_execute: true,
};

describe("merge/rebase operation helpers", () => {
  it("labels the operation banner with kind and source", () => {
    expect(operationLabel(merge)).toBe("Merge läuft · origin/main");
    expect(operationLabel({ ...merge, kind: "rebase", source: "main" })).toBe(
      "Rebase läuft · main",
    );
    expect(operationLabel({ ...merge, source: null })).toBe("Merge läuft");
  });

  it("maps kinds to sidebar badges", () => {
    expect(operationBadge(merge)).toBe("Merge");
    expect(operationBadge({ ...merge, kind: "rebase" })).toBe("Rebase");
  });

  it("counts conflicts and commits with German plurals", () => {
    expect(conflictCountLabel(0)).toBe("0 Konflikte");
    expect(conflictCountLabel(1)).toBe("1 Konflikt");
    expect(conflictCountLabel(3)).toBe("3 Konflikte");
    expect(commitCountLabel(1)).toBe("1 Commit");
    expect(commitCountLabel(2)).toBe("2 Commits");
  });

  it("gates Weiter on can_continue and busy", () => {
    expect(operationCanContinue({ ...merge, can_continue: true }, false)).toBe(true);
    expect(operationCanContinue({ ...merge, can_continue: true }, true)).toBe(false);
    expect(operationCanContinue(merge, false)).toBe(false);
  });

  it("disables merge/rebase during operation, conflict or busy", () => {
    expect(integrationEnabled(null, null, false)).toBe(true);
    expect(integrationEnabled(undefined, null, false)).toBe(true);
    expect(integrationEnabled(merge, null, false)).toBe(false);
    expect(integrationEnabled(null, { kind: "cherry_pick", summary: "x" }, false)).toBe(false);
    expect(integrationEnabled(null, null, true)).toBe(false);
  });

  it("labels previews, fast-forward and the trigger focus key", () => {
    expect(previewKindLabel("merge")).toBe("Merge");
    expect(previewKindLabel("rebase")).toBe("Rebase");
    expect(previewTitle("merge", "feature/x")).toBe("Merge-Vorschau · feature/x");
    expect(previewTitle("rebase", "origin/main")).toBe("Rebase-Vorschau · origin/main");
    expect(previewFastForwardLabel(true)).toBe("Fast-Forward: ja");
    expect(previewFastForwardLabel(false)).toBe("Fast-Forward: nein");
    expect(previewFocusKey("merge", "feature/x")).toBe("branch:merge:feature/x");
    expect(previewFocusKey("rebase", "origin/main")).toBe("branch:rebase:origin/main");
  });

  it("enables Ausführen only for a clean preview and no busy state", () => {
    expect(previewExecuteEnabled(cleanPreview, false)).toBe(true);
    expect(previewExecuteEnabled(cleanPreview, true)).toBe(false);
    expect(previewExecuteEnabled(null, false)).toBe(false);
    expect(previewExecuteEnabled({ ...cleanPreview, can_execute: false }, false)).toBe(false);
    expect(
      previewExecuteEnabled({ ...cleanPreview, conflicts: ["a.ts"], can_execute: false }, false),
    ).toBe(false);
    // A conflict list always blocks, even if the server flag disagrees.
    expect(previewExecuteEnabled({ ...cleanPreview, conflicts: ["a.ts"] }, false)).toBe(false);
  });

  it("maps preview kinds to execute actions", () => {
    expect(executeAction("merge")).toBe("branch_merge");
    expect(executeAction("rebase")).toBe("branch_rebase");
  });
});
