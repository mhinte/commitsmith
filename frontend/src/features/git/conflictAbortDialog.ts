// Confirmation before a merge/rebase or a cherry-pick/stash-pop is aborted
// (R8b): "Konflikte abbrechen? Bereits gelöste Änderungen gehen verloren."
// Abbrechen does nothing; "Abbrechen bestätigen" aborts and discards the
// resolved changes.

import { modal } from "../../components/modal";
import { h } from "../../dom";
import {
  cancelConflictAbort,
  confirmConflictAbort,
  state,
} from "../../state/store";

/** Exact wording of the confirmation (contract R8b). */
const ABORT_CONFLICT_TITLE = "Konflikte abbrechen?";
const ABORT_CONFLICT_TEXT = "Bereits gelöste Änderungen gehen verloren.";

/** Hint naming what is aborted: the operation kind/source or the conflict kind. */
function abortHint(): string {
  const snapshot = state.snapshot;
  const operation = snapshot?.operation ?? null;
  if (operation) {
    const source = operation.source ? ` · ${operation.source}` : "";
    const kind = operation.kind === "rebase" ? "Rebase" : "Merge";
    return `${kind}${source} wird abgebrochen; der vorherige Stand wird wiederhergestellt.`;
  }
  const conflict = snapshot?.conflict ?? null;
  if (conflict?.kind === "cherry_pick") {
    return "Der Cherry-pick wird abgebrochen; der vorherige Stand wird wiederhergestellt.";
  }
  if (conflict?.kind === "stash_pop") {
    return "Der Stash-Pop wird abgebrochen; der vorherige Stand wird wiederhergestellt.";
  }
  return "Der laufende Vorgang wird abgebrochen; der vorherige Stand wird wiederhergestellt.";
}

export function conflictAbortDialog(): HTMLElement {
  return modal({
    id: "conflict-abort",
    title: ABORT_CONFLICT_TITLE,
    onClose: cancelConflictAbort,
    children: [
      h("div", {}, ABORT_CONFLICT_TEXT),
      h("div", { class: "hint" }, abortHint()),
      h(
        "div",
        { class: "row" },
        h(
          "span",
          { class: "grow" },
        ),
        h(
          "button",
          { "data-focus": "conflict-abort:cancel", onclick: cancelConflictAbort },
          "Abbrechen",
        ),
        h(
          "button",
          {
            class: "primary",
            "data-focus": "conflict-abort:confirm",
            disabled: state.busy > 0,
            onclick: confirmConflictAbort,
          },
          "Abbrechen bestätigen",
        ),
      ),
    ],
  });
}
