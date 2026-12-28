// Confirmation for removing a repository from the list: names the entry, says
// that files are untouched and warns when the open session closes with it.

import { modal } from "../../components/modal";
import { h } from "../../dom";
import { cancelRemoveRepo, confirmRemoveRepo, state } from "../../state/store";

export function removeRepoDialog(): HTMLElement {
  const path = state.removeConfirm ?? "";
  const repo = state.settings?.repos.find((entry) => entry.path === path) ?? null;
  return modal({
    id: "repo-remove",
    title: "Repository entfernen",
    onClose: cancelRemoveRepo,
    children: [
      h(
        "div",
        {},
        "Repository ",
        h("code", {}, repo?.name ?? path),
        " aus der Liste entfernen?",
      ),
      h("div", { class: "hint mono" }, path),
      h(
        "div",
        { class: "hint" },
        "Nur der Listeneintrag und die User-Config werden geändert — die Dateien im Repository bleiben unberührt.",
      ),
      repo?.open
        ? h(
            "div",
            { class: "banner warning" },
            "Dies ist das geöffnete Repository — die Sitzung wird danach geschlossen.",
          )
        : null,
      h(
        "div",
        { class: "row" },
        h("span", { class: "grow" }),
        h(
          "button",
          { "data-focus": "repo-remove:cancel", onclick: cancelRemoveRepo },
          "Abbrechen",
        ),
        h(
          "button",
          {
            class: "primary",
            "data-focus": "repo-remove:confirm",
            disabled: state.busy > 0,
            onclick: confirmRemoveRepo,
          },
          "Entfernen",
        ),
      ),
    ],
  });
}
