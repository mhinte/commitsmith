// The optional bearer token dialog. It is only reachable while the server
// answers 401 (LAN mode with --token-file); loopback needs no token at all.

import { setToken, tokenValue } from "../../api";
import { h } from "../../dom";
import { modal } from "../../components/modal";
import { boot, closeTokenDialog, requestRender, state } from "../../state/store";

export function tokenDialogView(): HTMLElement {
  const input = h("input", {
    type: "password",
    "data-focus": "token",
    placeholder: "Token",
    value: tokenValue(),
    onkeydown: (event: KeyboardEvent) => {
      if (event.key === "Enter") {
        event.preventDefault();
        save();
      }
    },
  });
  const save = () => {
    const raw = input.value.trim();
    if (raw && !/^[\x21-\x7e]+$/.test(raw)) {
      state.error = "Token: nur sichtbares ASCII (Buchstaben, Ziffern, - . _ ~ + / =)";
      requestRender();
      return;
    }
    setToken(raw);
    state.tokenDialog = false;
    state.pendingFocus = null;
    void boot();
  };
  return modal({
    id: "token",
    title: "Token",
    onClose: closeTokenDialog,
    children: [
      h(
        "div",
        { class: "hint" },
        "Der Server verlangt ein Bearer-Token (LAN-Betrieb). Es bleibt in diesem Browser gespeichert.",
      ),
      h("div", { class: "row" }, input),
      h(
        "div",
        { class: "row" },
        h("span", { class: "grow" }),
        h("button", { onclick: closeTokenDialog }, "Abbrechen"),
        h("button", { class: "primary", onclick: save }, "Speichern"),
      ),
    ],
  });
}
