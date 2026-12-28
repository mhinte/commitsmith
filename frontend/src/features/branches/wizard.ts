// Pure pieces of the branch wizard: the kind list the server accepts and the
// suggest action built from the fields. The name itself is composed on the
// server; the browser never carries a second naming rule.

import type { Action } from "../../api";

export interface BranchWizardState {
  kind: string;
  ticket: string;
  description: string;
}

export type BranchWizardField = keyof BranchWizardState;

export interface BranchKindOption {
  value: string;
  description: string;
}

/** Mirrors `BranchKind::ALL` and its one-line descriptions. */
export const BRANCH_KINDS: BranchKindOption[] = [
  { value: "feat", description: "neue Funktionalität" },
  { value: "fix", description: "Fehlerbehebung auf develop" },
  { value: "hotfix", description: "dringender Fix auf einem Release" },
  { value: "release", description: "Version vorbereiten" },
  { value: "chore", description: "Aufräumen und Wartung" },
  { value: "docs", description: "nur Dokumentation" },
];

export function emptyBranchWizard(): BranchWizardState {
  return { kind: "feat", ticket: "", description: "" };
}

/** An empty ticket means "no ticket"; the server applies the prefix. */
export function suggestBranchAction(wizard: BranchWizardState): Action {
  const ticket = wizard.ticket.trim();
  return {
    action: "suggest_branch",
    kind: wizard.kind,
    ticket: ticket || null,
    description: wizard.description,
  };
}
