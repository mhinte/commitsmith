// Confirmation before discarding working-tree changes: names the file or the
// batch, and says plainly that the index is untouched and nothing can be undone.

import { modal } from "../../components/modal";
import { h } from "../../dom";
import { cancelDiscard, confirmDiscard, state } from "../../state/store";

const SHORT_LIST = 8;

export function discardDialog(): HTMLElement {
  const pending = state.discardConfirm;
  const paths = pending?.paths ?? [];
  const batch = pending?.batch ?? false;

  const summary = batch
    ? h(
        "div",
        { class: "discard-summary" },
        paths.length === 1 ? "1 Datei verwerfen?" : `${paths.length} Dateien verwerfen?`,
      )
    : h(
        "div",
        { class: "discard-summary" },
        "Änderungen in ",
        h("code", {}, paths[0] ?? ""),
        " verwerfen?",
      );

  const list = batch
    ? [
        h(
          "ul",
          { class: "discard-paths" },
          ...paths
            .slice(0, SHORT_LIST)
            .map((path) => h("li", { class: "mono" }, path)),
        ),
        paths.length > SHORT_LIST
          ? h("div", { class: "hint" }, `… und ${paths.length - SHORT_LIST} weitere`)
          : null,
      ]
    : [];

  return modal({
    id: "discard",
    title: "Änderungen verwerfen",
    onClose: cancelDiscard,
    children: [
      summary,
      ...list,
      h(
        "div",
        { class: "banner warning" },
        "Nicht umkehrbar – Änderungen im Arbeitsbaum gehen verloren, der Index bleibt unberührt.",
      ),
      h(
        "div",
        { class: "row" },
        h("span", { class: "grow" }),
        h(
          "button",
          { "data-focus": "discard:cancel", onclick: cancelDiscard },
          "Abbrechen",
        ),
        h(
          "button",
          {
            class: "primary danger",
            "data-focus": "discard:confirm",
            disabled: state.busy > 0 || paths.length === 0,
            onclick: confirmDiscard,
          },
          "Verwerfen",
        ),
      ),
    ],
  });
}
