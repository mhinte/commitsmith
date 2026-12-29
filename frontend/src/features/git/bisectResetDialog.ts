// Confirmation before the bisect is ended (Beenden of the banner or of the
// result): bisect_reset returns to the branch/commit the bisect started on.

import { modal } from "../../components/modal";
import { h } from "../../dom";
import { bisectOf, BISECT_RESET_TITLE, bisectResetText } from "./bisect";
import { cancelBisectReset, confirmBisectReset, state } from "../../state/store";

export function bisectResetDialog(): HTMLElement {
  const bisect = bisectOf(state.snapshot);
  const original = bisect?.original ?? null;
  const busy = state.busy > 0;
  return modal({
    id: "bisect-reset",
    title: BISECT_RESET_TITLE,
    onClose: cancelBisectReset,
    children: [
      h("div", {}, bisectResetText(original)),
      h(
        "div",
        { class: "hint" },
        "git bisect reset beendet die Suche, setzt den HEAD zurück und räumt die Bisect-Markierungen auf.",
      ),
      bisect?.running
        ? h(
            "div",
            { class: "banner warning" },
            "Ein laufender Bisect wird abgebrochen — getestete Commits bleiben nur im Reflog erhalten.",
          )
        : null,
      h(
        "div",
        { class: "row" },
        h("span", { class: "grow" }),
        h(
          "button",
          { "data-focus": "bisect-reset:cancel", onclick: cancelBisectReset },
          "Abbrechen",
        ),
        h(
          "button",
          {
            class: "primary",
            "data-focus": "bisect-reset:confirm",
            disabled: busy || !bisect,
            onclick: confirmBisectReset,
          },
          "Bisect beenden",
        ),
      ),
    ],
  });
}
