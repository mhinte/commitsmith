// The optional bearer token dialog. It is only reachable while the server
// answers 401 (LAN mode with --token-file); loopback needs no token at all.
// A validation error stays inside the dialog and the typed text is kept.

import { setToken } from "../../api";
import { h } from "../../dom";
import { modal } from "../../components/modal";
import { boot, closeTokenDialog, requestRender, state } from "../../state/store";

export function tokenDialogView(): HTMLElement {
  const input = h("input", {
    type: "password",
    "data-focus": "token",
    placeholder: "Token",
    "aria-label": "Token",
    value: state.tokenDraft,
    oninput: (event: Event) => {
      state.tokenDraft = (event.target as HTMLInputElement).value;
    },
    onkeydown: (event: KeyboardEvent) => {
      if (event.key === "Enter") {
        event.preventDefault();
        save();
      }
    },
  });
  const save = () => {
    const raw = state.tokenDraft.trim();
    if (raw && !/^[\x21-\x7e]+$/.test(raw)) {
      state.tokenError = "Token: nur sichtbares ASCII (Buchstaben, Ziffern, - . _ ~ + / =)";
      requestRender();
      return;
    }
    setToken(raw);
    state.tokenError = null;
    state.tokenDialog = false;
    state.tokenDraft = "";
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
      state.tokenError
        ? h("div", { class: "banner error", role: "alert" }, state.tokenError)
        : null,
      h("div", { class: "row" }, input),
      h(
        "div",
        { class: "row" },
        h("span", { class: "grow" }),
        h("button", { "data-focus": "token:cancel", onclick: closeTokenDialog }, "Abbrechen"),
        h("button", { class: "primary", "data-focus": "token:save", onclick: save }, "Speichern"),
      ),
    ],
  });
}
