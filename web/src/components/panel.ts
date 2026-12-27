import { h } from "../dom";

/** A bordered surface with a title. */
export function panel(title: string, ...children: (Node | string | null)[]): HTMLElement {
  return h("div", { class: "panel" }, h("h2", {}, title), ...children);
}
