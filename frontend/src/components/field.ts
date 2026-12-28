import type { FieldName } from "../api";
import { h } from "../dom";
import { act, requestRender } from "../state/store";
import { clearDraft, draftOf, setDraft } from "../state/draft";

/** A form row: label, control, optional hint. */
export function fieldRow(label: string, input: HTMLElement, hint?: string): HTMLElement {
  return h(
    "div",
    { class: "field" },
    h("label", { for: input.id || undefined }, label),
    h("div", {}, input, hint ? h("div", { class: "hint" }, hint) : null),
  );
}

/**
 * A composer field wired to `set_field`. `data-focus` lets the renderer put
 * the keyboard back after the view was rebuilt from the new snapshot.
 */
export function textField(field: FieldName, value: string, multiline = false): HTMLElement {
  // Typed text lives in the draft map until the change was sent; every render
  // (including a live reload) reads the draft first, so nothing is wiped.
  const shown = draftOf(field) ?? value;
  const oninput = (event: Event) => {
    const typed = (event.target as HTMLInputElement | HTMLTextAreaElement).value;
    setDraft(field, typed);
  };
  const onchange = (event: Event) => {
    const sent = (event.target as HTMLInputElement | HTMLTextAreaElement).value;
    void act({ action: "set_field", field, value: sent }).then(() => {
      clearDraft(field, sent);
      requestRender();
    });
  };
  const id = `field-${field}`;
  if (multiline) {
    return h("textarea", {
      id,
      "data-focus": field,
      rows: field === "body" ? 5 : 2,
      value: shown,
      oninput,
      onchange,
    });
  }
  return h("input", { id, "data-focus": field, type: "text", value: shown, oninput, onchange });
}
