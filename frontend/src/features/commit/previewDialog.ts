// The preview of the commit message: built from the form in the browser, no
// request, nothing written. It also works while the message still has findings.

import { h } from "../../dom";
import { modal } from "../../components/modal";
import { previewText } from "../../format";
import { closeCommitPreview, state } from "../../state/store";

export function commitPreviewDialog(): HTMLElement {
  const form = state.snapshot?.form;
  const text = form ? previewText(form) : "";
  return modal({
    id: "commit-preview",
    title: "Vorschau der Commit-Nachricht",
    onClose: closeCommitPreview,
    children: [
      h("pre", { class: "commit-preview-text", "data-scroll": "commit-preview" }, text || "(leer)"),
      h("div", { class: "hint" }, "Wird nicht geschrieben."),
      h(
        "div",
        { class: "row" },
        h("span", { class: "grow" }),
        h(
          "button",
          { "data-focus": "commit-preview:done", onclick: closeCommitPreview },
          "Schließen",
        ),
      ),
    ],
  });
}
