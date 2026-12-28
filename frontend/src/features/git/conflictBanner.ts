// The conflict banner above the views: what stopped, its unmerged paths as
// buttons that open the resolution modal, plus Weiter / Abbrechen (R8b). The
// abort button asks in a confirmation modal before the conflict is discarded.

import type { ConflictDto } from "../../api";
import { h } from "../../dom";
import { act, askConflictAbort, conflictModalBusy, openConflict, state } from "../../state/store";
import { conflictActions, conflictLabel } from "./helpers";
import { conflictOpenKey, conflictPaths } from "./paths";

function conflictPathButtons(): HTMLElement | null {
  const paths = conflictPaths(state.snapshot);
  if (paths.length === 0) {
    return null;
  }
  const locked = state.busy > 0 || conflictModalBusy();
  return h(
    "span",
    { class: "conflict-path-list", role: "group", "aria-label": "Konfliktdateien" },
    ...paths.map((path) =>
      h(
        "button",
        {
          class: "mini conflict-path-button mono",
          "data-focus": conflictOpenKey(path),
          title: `${path} — Konflikt öffnen und auflösen`,
          disabled: locked,
          onclick: () => openConflict(path, conflictOpenKey(path)),
        },
        path,
      ),
    ),
  );
}

export function conflictBanner(conflict: ConflictDto): HTMLElement {
  const actions = conflictActions(conflict);
  const locked = state.busy > 0 || conflictModalBusy();
  return h(
    "div",
    { class: "banner warning conflict-banner" },
    h("span", { class: "chip sev-warning" }, conflictLabel(conflict)),
    h(
      "span",
      { class: "grow", role: "status", "aria-live": "polite" },
      conflict.summary || "Konflikt",
    ),
    conflictPathButtons(),
    actions
      ? h(
          "button",
          {
            class: "mini primary",
            "data-focus": "conflict:continue",
            disabled: locked,
            title: "Konflikt aufgelöst und gestaged — fortfahren",
            onclick: () => {
              void act({ action: actions.continueAction });
            },
          },
          "Weiter",
        )
      : null,
    actions
      ? h(
          "button",
          {
            class: "mini",
            "data-focus": "conflict:abort",
            disabled: locked,
            title: "Konflikt abbrechen — fragt vorher nach",
            onclick: () => askConflictAbort("conflict"),
          },
          "Abbrechen",
        )
      : null,
  );
}
