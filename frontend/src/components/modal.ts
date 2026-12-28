// Shared modal shell: backdrop, dialog role, labelled heading, close button.
// The page behind the dialog is made inert by the renderer while one is open.

import { h } from "../dom";

export interface ModalProps {
  /** Prefix for the dialog's ids and the close button's data-focus key. */
  id: string;
  title: string;
  onClose: () => void;
  children: (Node | string | null | undefined | false)[];
}

export function modal(props: ModalProps): HTMLElement {
  const titleId = `${props.id}-title`;
  return h(
    "div",
    {
      class: "modal-backdrop",
      onclick: (event: MouseEvent) => {
        if (event.target === event.currentTarget) {
          props.onClose();
        }
      },
    },
    h(
      "div",
      {
        class: "modal",
        role: "dialog",
        "aria-modal": "true",
        "aria-labelledby": titleId,
      },
      h(
        "div",
        { class: "modal-head" },
        h("h2", { id: titleId }, props.title),
        h(
          "button",
          {
            class: "close",
            "aria-label": "Schließen",
            "data-focus": `${props.id}:close`,
            title: "Schließen (Esc)",
            onclick: props.onClose,
          },
          "×",
        ),
      ),
      ...props.children,
    ),
  );
}
