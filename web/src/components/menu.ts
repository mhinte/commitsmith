// A dropdown menu: trigger button plus a popup with role="menu". Open state
// lives in the store; the component only renders it and reports intent.

import { h } from "../dom";

export interface MenuItem {
  key: string;
  label: string;
  icon?: string;
  checked?: boolean;
  disabled?: boolean;
  onSelect: () => void;
}

export interface MenuProps {
  id: string;
  /** Visible text of the trigger; icon-only triggers pass a glyph here. */
  label: string;
  /** Accessible name of the trigger and label of the popup. */
  title: string;
  items: MenuItem[];
  open: boolean;
  onToggle: () => void;
  onClose: () => void;
}

/** Move a menu selection by delta with wrap-around (0..count-1). */
export function menuIndex(current: number, delta: number, count: number): number {
  if (count <= 0) {
    return -1;
  }
  return (((current + delta) % count) + count) % count;
}

function itemButtons(list: HTMLElement): HTMLButtonElement[] {
  return [
    ...list.querySelectorAll<HTMLButtonElement>(
      '[role="menuitem"]:not(:disabled), [role="menuitemradio"]:not(:disabled)',
    ),
  ];
}

export function menu(props: MenuProps): HTMLElement {
  const trigger = h(
    "button",
    {
      class: "menu-trigger",
      "data-focus": `menu:${props.id}:trigger`,
      "aria-haspopup": "menu",
      "aria-expanded": props.open ? "true" : "false",
      title: props.title,
      "aria-label": props.title,
      onclick: () => props.onToggle(),
      onkeydown: (event: KeyboardEvent) => {
        if (event.key === "ArrowDown" || event.key === "Enter" || event.key === " ") {
          if (!props.open) {
            event.preventDefault();
            props.onToggle();
          }
        } else if (event.key === "Escape" && props.open) {
          event.preventDefault();
          props.onClose();
        }
      },
    },
    props.label,
  );
  if (!props.open) {
    return h("div", { class: "menu" }, trigger);
  }
  const list = h("div", {
    class: "menu-popup",
    role: "menu",
    "aria-label": props.title,
    onkeydown: (event: KeyboardEvent) => {
      const items = itemButtons(list);
      const active = items.indexOf(event.target as HTMLButtonElement);
      if (event.key === "ArrowDown" || event.key === "ArrowUp") {
        event.preventDefault();
        const delta = event.key === "ArrowDown" ? 1 : -1;
        const next = menuIndex(Math.max(active, 0), delta, items.length);
        items[next]?.focus();
      } else if (event.key === "Home" || event.key === "End") {
        event.preventDefault();
        (event.key === "Home" ? items[0] : items[items.length - 1])?.focus();
      } else if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        props.onClose();
      }
    },
  });
  for (const item of props.items) {
    list.append(
      h(
        "button",
        {
          class: "menu-item",
          role: item.checked === undefined ? "menuitem" : "menuitemradio",
          "data-focus": `menu:${props.id}:${item.key}`,
          "aria-checked": item.checked === undefined ? undefined : item.checked ? "true" : "false",
          disabled: item.disabled,
          onclick: () => item.onSelect(),
        },
        h("span", { class: "menu-icon", "aria-hidden": "true" }, item.checked ? "●" : (item.icon ?? " ")),
        h("span", { class: "grow" }, item.label),
      ),
    );
  }
  // The click-catcher layer is a sibling behind the popup, so the popup stays
  // positioned against the trigger and not against the viewport.
  return h(
    "div",
    { class: "menu open" },
    trigger,
    h("div", {
      class: "menu-layer",
      onclick: (event: MouseEvent) => {
        if (event.target === event.currentTarget) {
          props.onClose();
        }
      },
    }),
    list,
  );
}
