// The operation banner above the views: a running merge or rebase with its
// conflicts as clickable paths (they open the resolution modal), plus Weiter /
// Abbrechen. Replaces the conflict banner while active.

import type { OperationDto } from "../../api";
import { h } from "../../dom";
import {
  abortOperation,
  conflictModalBusy,
  continueOperation,
  openConflict,
  state,
} from "../../state/store";
import {
  conflictCountLabel,
  operationBadge,
  operationCanContinue,
  operationLabel,
} from "./operation";
import { conflictOpenKey, conflictPaths } from "./paths";

export function operationBanner(operation: OperationDto): HTMLElement {
  const busy = state.busy > 0 || conflictModalBusy();
  const canContinue = operationCanContinue(operation, busy);
  const conflicts = conflictPaths(state.snapshot);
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
          h(
            "span",
            { class: "operation-conflict-list", role: "group", "aria-label": "Konfliktdateien" },
            ...conflicts.map((path) =>
              h(
                "button",
                {
                  class: "mini conflict-path-button mono",
                  "data-focus": conflictOpenKey(path),
                  title: `${path} — Konflikt öffnen und auflösen`,
                  disabled: busy,
                  onclick: () => openConflict(path, conflictOpenKey(path)),
                },
                path,
              ),
            ),
          ),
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
        title: "Merge/Rebase abbrechen — fragt vorher nach",
        onclick: abortOperation,
      },
      "Abbrechen",
    ),
  );
}
