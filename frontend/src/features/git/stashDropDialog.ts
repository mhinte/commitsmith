// Confirmation before a stash entry is dropped for good.

import { modal } from "../../components/modal";
import { h } from "../../dom";
import { cancelStashDrop, confirmStashDrop, state } from "../../state/store";

export function stashDropDialog(): HTMLElement {
  const pending = state.stashConfirm;
  const index = pending?.index ?? 0;
  const message = pending?.message?.trim() ?? "";
  return modal({
    id: "stash-drop",
    title: "Stash verwerfen",
    onClose: cancelStashDrop,
    children: [
      h(
        "div",
        {},
        "Stash-Eintrag ",
        h("code", {}, `stash@{${index}}`),
        " verwerfen?",
      ),
      message ? h("div", { class: "hint mono" }, message) : null,
      h(
        "div",
        { class: "banner warning" },
        "Nicht umkehrbar — der Eintrag wird aus der Stash-Liste gelöscht.",
      ),
      h(
        "div",
        { class: "row" },
        h("span", { class: "grow" }),
        h(
          "button",
          { "data-focus": "stash-drop:cancel", onclick: cancelStashDrop },
          "Abbrechen",
        ),
        h(
          "button",
          {
            class: "primary danger",
            "data-focus": "stash-drop:confirm",
            disabled: state.busy > 0 || !pending,
            onclick: confirmStashDrop,
          },
          "Verwerfen",
        ),
      ),
    ],
  });
}
