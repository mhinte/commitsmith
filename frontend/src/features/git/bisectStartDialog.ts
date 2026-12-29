// Confirmation before a bisect starts from a History commit ("Diesen Commit
// als gut testen"): the selected commit is good, HEAD is bad. A clean working
// tree is required; a merge/rebase or conflict blocks the start.

import { modal } from "../../components/modal";
import { h } from "../../dom";
import { BISECT_START_TITLE, bisectStartText } from "./bisect";
import {
  cancelBisectStart,
  confirmBisectStart,
  state,
} from "../../state/store";

export function bisectStartDialog(): HTMLElement {
  const pending = state.bisectStartConfirm;
  const busy = state.busy > 0;
  const goodShort = pending?.shortId ?? "";
  const badShort = pending?.badShortId ?? "HEAD";
  return modal({
    id: "bisect-start",
    title: BISECT_START_TITLE,
    onClose: cancelBisectStart,
    children: [
      h("div", {}, bisectStartText(goodShort, badShort)),
      h(
        "div",
        { class: "hint" },
        "git bisect start prüft die Mitte zwischen gut und schlecht aus; danach fragt die Leiste nach Gut/Schlecht für jeden Commit.",
      ),
      h(
        "div",
        { class: "row" },
        h("span", { class: "grow" }),
        h(
          "button",
          { "data-focus": "bisect-start:cancel", onclick: cancelBisectStart },
          "Abbrechen",
        ),
        h(
          "button",
          {
            class: "primary",
            "data-focus": "bisect-start:confirm",
            disabled: busy || !pending,
            onclick: confirmBisectStart,
          },
          "Bisect starten",
        ),
      ),
    ],
  });
}
