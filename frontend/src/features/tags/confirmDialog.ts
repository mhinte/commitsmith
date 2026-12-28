// Manual tag confirmation: the button on the release card opens this dialog;
// it says plainly that the tag stays local and names the command to publish it.

import { h } from "../../dom";
import { modal } from "../../components/modal";
import { closeTagConfirm, confirmTag, state } from "../../state/store";

export function tagConfirmDialog(): HTMLElement {
  const tag = state.tagConfirm?.tag ?? "";
  return modal({
    id: "tag-confirm",
    title: "Tag setzen",
    onClose: closeTagConfirm,
    children: [
      h("div", {}, "Tag ", h("code", {}, tag), " lokal auf HEAD setzen?"),
      h(
        "div",
        { class: "hint" },
        "Nur lokal — veröffentlichen mit ",
        h("code", {}, `git push origin ${tag}`),
        ".",
      ),
      h(
        "div",
        { class: "row" },
        h("span", { class: "grow" }),
        h(
          "button",
          { "data-focus": "tag-confirm:cancel", onclick: closeTagConfirm },
          "Abbrechen",
        ),
        h(
          "button",
          { class: "primary", "data-focus": "tag-confirm:write", onclick: confirmTag },
          "Tag setzen",
        ),
      ),
    ],
  });
}
