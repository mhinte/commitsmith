// Confirmation for applying a past commit on HEAD.

import { modal } from "../../components/modal";
import { h } from "../../dom";
import { cancelCherryPick, confirmCherryPick, state } from "../../state/store";

export function cherryPickDialog(): HTMLElement {
  const pending = state.cherryConfirm;
  const short = pending?.shortId ?? "HEAD";
  return modal({
    id: "cherry-pick",
    title: "Cherry-pick",
    onClose: cancelCherryPick,
    children: [
      h(
        "div",
        {},
        "Commit ",
        h("code", {}, short),
        " auf HEAD anwenden? Sauberer Arbeitsbaum nötig.",
      ),
      h(
        "div",
        { class: "hint" },
        "Passt der Commit nicht konfliktfrei, zeigt die Leiste einen Konflikt zum Auflösen oder Abbrechen.",
      ),
      h(
        "div",
        { class: "row" },
        h("span", { class: "grow" }),
        h(
          "button",
          { "data-focus": "cherry-pick:cancel", onclick: cancelCherryPick },
          "Abbrechen",
        ),
        h(
          "button",
          {
            class: "primary",
            "data-focus": "cherry-pick:confirm",
            disabled: state.busy > 0 || !pending,
            onclick: confirmCherryPick,
          },
          "Anwenden",
        ),
      ),
    ],
  });
}
