import type { FieldName } from "../api";
import { h } from "../dom";
import { act } from "../state/store";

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
  const onchange = (event: Event) => {
    const value = (event.target as HTMLInputElement | HTMLTextAreaElement).value;
    void act({ action: "set_field", field, value });
  };
  const id = `field-${field}`;
  if (multiline) {
    return h("textarea", {
      id,
      "data-focus": field,
      rows: field === "body" ? 5 : 2,
      value,
      onchange,
    });
  }
  return h("input", { id, "data-focus": field, type: "text", value, onchange });
}
