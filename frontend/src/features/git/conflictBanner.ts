// The conflict banner above the views: what stopped, plus Weiter / Abbrechen.

import type { ConflictDto } from "../../api";
import { h } from "../../dom";
import { act, state } from "../../state/store";
import { conflictActions, conflictLabel } from "./helpers";

export function conflictBanner(conflict: ConflictDto): HTMLElement {
  const { continueAction, abortAction } = conflictActions(conflict);
  const busy = state.busy > 0;
  return h(
    "div",
    { class: "banner warning conflict-banner", role: "status", "aria-live": "polite" },
    h("span", { class: "chip sev-warning" }, conflictLabel(conflict)),
    h("span", { class: "grow" }, conflict.summary || "Konflikt"),
    h(
      "button",
      {
        class: "mini primary",
        "data-focus": "conflict:continue",
        disabled: busy,
        title: "Konflikt aufgelöst und gestaged — fortfahren",
        onclick: () => {
          void act({ action: continueAction });
        },
      },
      "Weiter",
    ),
    h(
      "button",
      {
        class: "mini",
        "data-focus": "conflict:abort",
        disabled: busy,
        title: "Konflikt abbrechen",
        onclick: () => {
          void act({ action: abortAction });
        },
      },
      "Abbrechen",
    ),
  );
}
