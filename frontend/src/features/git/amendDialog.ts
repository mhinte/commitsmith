// Confirmation before amend_load replaces a non-empty composer draft.

import { modal } from "../../components/modal";
import { h } from "../../dom";
import { cancelAmendReplace, confirmAmendReplace, state } from "../../state/store";

export function amendDialog(): HTMLElement {
  return modal({
    id: "amend-confirm",
    title: "Entwurf ersetzen?",
    onClose: cancelAmendReplace,
    children: [
      h(
        "div",
        {},
        "Der Entwurf enthält bereits Text. Amend lädt die Nachricht von HEAD und ersetzt den Entwurf.",
      ),
      h(
        "div",
        { class: "banner warning" },
        "Nicht gespeicherter Entwurf geht verloren.",
      ),
      h(
        "div",
        { class: "row" },
        h("span", { class: "grow" }),
        h(
          "button",
          { "data-focus": "amend-confirm:cancel", onclick: cancelAmendReplace },
          "Abbrechen",
        ),
        h(
          "button",
          {
            class: "primary danger",
            "data-focus": "amend-confirm:confirm",
            disabled: state.busy > 0,
            onclick: confirmAmendReplace,
          },
          "Entwurf ersetzen",
        ),
      ),
    ],
  });
}
