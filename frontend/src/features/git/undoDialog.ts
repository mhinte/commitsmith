// Confirmation before the last commit is taken back softly.

import { modal } from "../../components/modal";
import { h } from "../../dom";
import { cancelUndo, confirmUndo, state } from "../../state/store";

export function undoDialog(): HTMLElement {
  const pushed = state.snapshot?.head_pushed ?? false;
  return modal({
    id: "undo",
    title: "Letzten Commit rückgängig",
    onClose: cancelUndo,
    children: [
      h(
        "div",
        {},
        "Den letzten Commit zurücknehmen? Die Änderungen bleiben im Index (git reset --soft HEAD~1).",
      ),
      h(
        "div",
        { class: "hint" },
        "Merge-Commits lassen sich so nicht zurücknehmen.",
      ),
      pushed
        ? h(
            "div",
            { class: "banner warning" },
            "HEAD ist bereits gepusht — Undo schreibt die Historie um. Ein späterer Push braucht --force.",
          )
        : null,
      h(
        "div",
        { class: "row" },
        h(
          "button",
          { "data-focus": "undo:cancel", onclick: cancelUndo },
          "Abbrechen",
        ),
        h(
          "button",
          {
            class: "primary",
            "data-focus": "undo:confirm",
            disabled: state.busy > 0,
            onclick: confirmUndo,
          },
          "Rückgängig",
        ),
      ),
    ],
  });
}
