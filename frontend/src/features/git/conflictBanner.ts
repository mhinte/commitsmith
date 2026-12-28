// The conflict banner above the views: what stopped, plus Weiter / Abbrechen.

import type { ConflictDto } from "../../api";
import { h } from "../../dom";
import { act, state } from "../../state/store";
import { conflictActions, conflictLabel } from "./helpers";

export function conflictBanner(conflict: ConflictDto): HTMLElement {
  const actions = conflictActions(conflict);
  const busy = state.busy > 0;
  return h(
    "div",
    { class: "banner warning conflict-banner" },
    h("span", { class: "chip sev-warning" }, conflictLabel(conflict)),
    h(
      "span",
      { class: "grow", role: "status", "aria-live": "polite" },
      conflict.summary || "Konflikt",
    ),
    actions
      ? h(
          "button",
          {
            class: "mini primary",
            "data-focus": "conflict:continue",
            disabled: busy,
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
            disabled: busy,
            title: "Konflikt abbrechen",
            onclick: () => {
              void act({ action: actions.abortAction });
            },
          },
          "Abbrechen",
        )
      : null,
  );
}
