// Reset dialog for a reflog entry: mode select, pushed warning, and the typed
// RESET word for hard mode.

import { modal } from "../../components/modal";
import { fieldRow } from "../../components/field";
import { h } from "../../dom";
import type { ResetMode } from "../../api";
import {
  closeResetDialog,
  confirmReset,
  setResetHardText,
  setResetMode,
  state,
} from "../../state/store";
import { RESET_CONFIRM_WORD, RESET_MODES, resetConfirmEnabled } from "./helpers";

export function resetDialog(): HTMLElement {
  const pending = state.resetDialog;
  const mode: ResetMode = pending?.mode ?? "soft";
  const typed = pending?.hardText ?? "";
  const pushed = state.snapshot?.head_pushed ?? false;
  const hard = mode === "hard";
  const allowed = resetConfirmEnabled(mode, typed);
  const current = RESET_MODES.find((entry) => entry.value === mode);

  const select = h(
    "select",
    {
      id: "reset-mode",
      name: "reset-mode",
      "data-focus": "reset:mode",
      onchange: (event: Event) => {
        setResetMode((event.target as HTMLSelectElement).value as ResetMode);
      },
    },
    ...RESET_MODES.map((entry) => h("option", { value: entry.value }, entry.label)),
  );
  select.value = mode;

  const confirmInput = h("input", {
    id: "reset-confirm",
    name: "reset-confirm",
    type: "text",
    "data-focus": "reset:confirm-word",
    autocomplete: "off",
    spellcheck: "false",
    value: typed,
    oninput: (event: Event) => {
      setResetHardText((event.target as HTMLInputElement).value);
    },
  });

  return modal({
    id: "reset",
    title: "Reset",
    onClose: closeResetDialog,
    children: [
      h(
        "div",
        {},
        "Branch ",
        h("code", {}, pending?.branch ?? "HEAD"),
        " auf ",
        h("code", {}, pending?.shortId ?? ""),
        " zurücksetzen?",
      ),
      fieldRow(
        "Modus",
        select,
        current?.hint,
      ),
      pushed
        ? h(
            "div",
            { class: "banner warning" },
            "HEAD ist bereits gepusht — Reset schreibt die Historie um. Ein späterer Push braucht --force.",
          )
        : null,
      hard
        ? h(
            "div",
            { class: "reset-hard" },
            h(
              "div",
              { class: "banner error" },
              "hard verwirft alle Änderungen im Arbeitsbaum und im Index unwiderruflich.",
            ),
            fieldRow(
              `Bestätigung (${RESET_CONFIRM_WORD})`,
              confirmInput,
              `Zur Bestätigung ${RESET_CONFIRM_WORD} eingeben.`,
            ),
          )
        : null,
      h(
        "div",
        { class: "row" },
        h("span", { class: "grow" }),
        h(
          "button",
          { "data-focus": "reset:cancel", onclick: closeResetDialog },
          "Abbrechen",
        ),
        h(
          "button",
          {
            class: hard ? "primary danger" : "primary",
            "data-focus": "reset:confirm",
            disabled: state.busy > 0 || !pending || !allowed,
            onclick: confirmReset,
          },
          "Reset",
        ),
      ),
    ],
  });
}
