// The bisect banner above the views (R9): the commit git bisect is at right
// now with Gut / Schlecht / Überspringen / Beenden while running, or the first
// bad commit as a success result with Beenden. Beenden always asks first.

import type { BisectDto } from "../../api";
import { h } from "../../dom";
import {
  askBisectReset,
  bisectMark,
  bisectSkip,
  conflictModalBusy,
  state,
} from "../../state/store";
import { BISECT_BADGE, bisectResultLabel, bisectRunningLabel } from "./bisect";

export function bisectBanner(bisect: BisectDto): HTMLElement {
  const busy = state.busy > 0 || conflictModalBusy();
  const result = !bisect.running && bisect.first_bad !== null;
  // Text for the steps: "noch ~N Schritte", or "läuft" when unknown (restart).
  const stepsText = bisect.steps_left === null ? "läuft" : `${bisect.steps_left} Schritte übrig`;

  if (result) {
    return h(
      "div",
      { class: "banner ok bisect-banner bisect-result" },
      h("span", { class: "chip ok" }, BISECT_BADGE),
      h(
        "span",
        { class: "grow bisect-title", role: "status", "aria-live": "polite" },
        bisectResultLabel(bisect),
      ),
      h(
        "button",
        {
          class: "mini primary",
          "data-focus": "bisect:reset",
          disabled: busy,
          title: "Bisect beenden und zum ursprünglichen Branch zurückkehren — fragt vorher nach",
          onclick: askBisectReset,
        },
        "Beenden",
      ),
    );
  }

  const verdict = bisect.running && !busy;
  return h(
    "div",
    { class: "banner warning bisect-banner", "aria-label": "Bisect" },
    h("span", { class: "chip sev-warning" }, BISECT_BADGE),
    h(
      "span",
      { class: "grow bisect-title", role: "status", "aria-live": "polite" },
      bisectRunningLabel(bisect),
    ),
    h(
      "button",
      {
        class: "mini primary",
        "data-focus": "bisect:good",
        disabled: !verdict,
        title: `Diesen Commit als gut werten (git bisect good) — ${stepsText}`,
        onclick: () => bisectMark("good"),
      },
      "Gut",
    ),
    h(
      "button",
      {
        class: "mini primary bisect-bad",
        "data-focus": "bisect:bad",
        disabled: !verdict,
        title: "Diesen Commit als schlecht werten (git bisect bad)",
        onclick: () => bisectMark("bad"),
      },
      "Schlecht",
    ),
    h(
      "button",
      {
        class: "mini",
        "data-focus": "bisect:skip",
        disabled: !verdict,
        title: "Diesen Commit überspringen (git bisect skip) — nicht testbar",
        onclick: bisectSkip,
      },
      "Überspringen",
    ),
    h(
      "button",
      {
        class: "mini",
        "data-focus": "bisect:reset",
        disabled: busy,
        title: "Bisect beenden und zum ursprünglichen Branch zurückkehren — fragt vorher nach",
        onclick: askBisectReset,
      },
      "Beenden",
    ),
  );
}
