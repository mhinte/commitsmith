// The operation banner above the views: a running merge or rebase with its
// conflicts plus Weiter / Abbrechen. Replaces the conflict banner while active.

import type { OperationDto } from "../../api";
import { h } from "../../dom";
import { abortOperation, continueOperation, state } from "../../state/store";
import {
  conflictCountLabel,
  operationBadge,
  operationCanContinue,
  operationLabel,
} from "./operation";

export function operationBanner(operation: OperationDto): HTMLElement {
  const busy = state.busy > 0;
  const canContinue = operationCanContinue(operation, busy);
  const conflicts = operation.conflicts ?? [];
  const continueTitle = operation.can_continue
    ? busy
      ? "läuft …"
      : "Operation fortfahren (git merge/rebase --continue)"
    : "Zuerst alle Konflikte lösen und stagen";
  return h(
    "div",
    { class: "banner warning operation-banner" },
    h("span", { class: "chip sev-warning" }, operationBadge(operation)),
    h(
      "span",
      { class: "grow operation-title", role: "status", "aria-live": "polite" },
      operationLabel(operation),
    ),
    conflicts.length > 0
      ? h(
          "span",
          { class: "operation-conflicts" },
          h("span", { class: "badge warn" }, conflictCountLabel(conflicts.length)),
          h("span", { class: "operation-conflict-list mono" }, conflicts.join(", ")),
        )
      : h("span", { class: "hint" }, "keine Konflikte"),
    h(
      "button",
      {
        class: "mini primary",
        "data-focus": "operation:continue",
        disabled: !canContinue,
        title: continueTitle,
        onclick: continueOperation,
      },
      "Weiter",
    ),
    h(
      "button",
      {
        class: "mini",
        "data-focus": "operation:abort",
        disabled: busy,
        title: "Merge/Rebase abbrechen und den vorherigen Stand wiederherstellen",
        onclick: abortOperation,
      },
      "Abbrechen",
    ),
  );
}
