// Pure helpers for merge/rebase preview and the operation banner (R8).
// No DOM, no state: the views, banner and dialog only ask these functions.

import type { MergePreviewDto, OperationDto, OperationKind } from "../../api";

/** Sidebar/tool label of a running operation: "Merge" or "Rebase". */
export function operationBadge(operation: OperationDto): string {
  return previewKindLabel(operation.kind);
}

/** Banner headline: "Merge läuft · <source>" (source may be unknown). */
export function operationLabel(operation: OperationDto): string {
  const base = `${previewKindLabel(operation.kind)} läuft`;
  return operation.source ? `${base} · ${operation.source}` : base;
}

/** "1 Konflikt" / "3 Konflikte" for the banner and the preview dialog. */
export function conflictCountLabel(count: number): string {
  return count === 1 ? "1 Konflikt" : `${count} Konflikte`;
}

/** "1 Commit" / "3 Commits" for the preview summary. */
export function commitCountLabel(count: number): string {
  return count === 1 ? "1 Commit" : `${count} Commits`;
}

/** Weiter is only clickable with no unmerged files left and no request running. */
export function operationCanContinue(operation: OperationDto, busy: boolean): boolean {
  return operation.can_continue && !busy;
}

/** Merge/Rebase stay available on a clean tree while no conflict or operation runs. */
export function integrationEnabled(
  operation: OperationDto | null | undefined,
  conflict: unknown,
  busy: boolean,
): boolean {
  return !operation && conflict == null && !busy;
}

/** "Merge" / "Rebase" for a preview kind string, falling back to the raw value. */
export function previewKindLabel(kind: string): string {
  if (kind === "merge") {
    return "Merge";
  }
  if (kind === "rebase") {
    return "Rebase";
  }
  return kind;
}

/** Modal heading: "Merge-Vorschau · origin/main". */
export function previewTitle(kind: string, source: string): string {
  return `${previewKindLabel(kind)}-Vorschau · ${source}`;
}

/** The fast-forward fact of the preview. */
export function previewFastForwardLabel(fastForward: boolean): string {
  return `Fast-Forward: ${fastForward ? "ja" : "nein"}`;
}

/** Ausführen needs a clean preview with no conflicts and no running request. */
export function previewExecuteEnabled(preview: MergePreviewDto | null, busy: boolean): boolean {
  return preview !== null && preview.can_execute && preview.conflicts.length === 0 && !busy;
}

/** The branch button that opened the preview, so closing restores its focus. */
export function previewFocusKey(kind: OperationKind, source: string): string {
  return `branch:${kind}:${source}`;
}

/** The action that executes a preview of the given kind. */
export function executeAction(kind: OperationKind): "branch_merge" | "branch_rebase" {
  return kind === "rebase" ? "branch_rebase" : "branch_merge";
}
