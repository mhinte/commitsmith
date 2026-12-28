// Confirmation for pushing the current branch: names branch and target, says
// plainly that there is no force and that the push cannot be undone easily.

import { modal } from "../../components/modal";
import { h } from "../../dom";
import { cancelRemotePush, confirmRemotePush, state } from "../../state/store";

export function remotePushDialog(): HTMLElement {
  const pending = state.remotePush;
  const branch = pending?.branch ?? "";
  const upstream = pending?.upstream ?? null;
  const target = upstream ?? `origin/${branch}`;
  return modal({
    id: "remote-push",
    title: "Push",
    onClose: cancelRemotePush,
    children: [
      h(
        "div",
        {},
        "Branch ",
        h("code", {}, branch || "HEAD"),
        " nach ",
        h("code", {}, target),
        " pushen?",
      ),
      h(
        "div",
        { class: "hint" },
        upstream
          ? `Upstream: ${upstream}`
          : `Kein Upstream gesetzt — der Push legt origin als Upstream für ${branch || "diesen Branch"} an (-u).`,
      ),
      h(
        "div",
        { class: "banner warning" },
        "Kein Force-Push: nicht-fast-forward wird abgelehnt. Ein Push lässt sich nicht einfach rückgängig machen — der Stand ist danach für alle sichtbar.",
      ),
      h(
        "div",
        { class: "row" },
        h("span", { class: "grow" }),
        h(
          "button",
          { "data-focus": "remote-push:cancel", onclick: cancelRemotePush },
          "Abbrechen",
        ),
        h(
          "button",
          {
            class: "primary",
            "data-focus": "remote-push:confirm",
            disabled: state.busy > 0,
            onclick: confirmRemotePush,
          },
          "Push",
        ),
      ),
    ],
  });
}
