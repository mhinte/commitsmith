// Pure display helpers: the commit preview text and the labels/badges the
// lists render. No DOM, no state — tested in format.test.ts.

import type { BranchDto, FormDto, HistoryEntryDto } from "./api";

/** The message the composer would write for the current form. */
export function previewText(form: FormDto): string {
  const kind = form.kind.trim();
  const scope = form.scope.trim();
  const bang = form.breaking.trim() ? "!" : "";
  const header = `${kind}${scope ? `(${scope})` : ""}${bang}: ${form.subject.trim()}`;
  const parts = [header];
  if (form.body.trim()) {
    parts.push(form.body.trim());
  }
  if (form.breaking.trim()) {
    parts.push(`BREAKING CHANGE: ${form.breaking.trim()}`);
  }
  if (form.footer.trim()) {
    parts.push(form.footer.trim());
  }
  return parts.join("\n\n");
}

/** The sync badge of a branch row: none, ✓ in sync, or ↑n↓n. */
export function syncBadge(branch: BranchDto): string | null {
  if (branch.ahead === null || branch.behind === null) {
    return null;
  }
  if (branch.ahead === 0 && branch.behind === 0) {
    return "✓";
  }
  return `↑${branch.ahead}↓${branch.behind}`;
}

/** One history row: short id, type(scope), summary. */
export function entryLabel(entry: HistoryEntryDto): string {
  const kind = entry.kind ? (entry.scope ? `${entry.kind}(${entry.scope})` : entry.kind) : "plain";
  return `${entry.short_id}  ${kind}  ${entry.summary}`;
}

/** Topbar/settings badge: `0.8.1` and `v0.8.1` both become `v0.8.1`. */
export function versionLabel(version: string): string {
  const trimmed = version.trim();
  if (!trimmed) {
    return "";
  }
  return trimmed.startsWith("v") ? trimmed : `v${trimmed}`;
}

/** Type option: emoji before the name only when enabled and present. */
export function typeLabel(name: string, emoji: string | null, enabled: boolean): string {
  return enabled && emoji ? `${emoji} ${name}` : name;
}

/** Footer example: `z. B. <reference> <ticket_prefix>12`. */
export function footerHint(reference: string, ticketPrefix: string): string {
  const parts = [reference.trim(), `${ticketPrefix}12`].filter(Boolean);
  return `z. B. ${parts.join(" ")}`;
}
