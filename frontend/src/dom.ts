// Tiny DOM helpers. Every string goes in through text nodes or `value`, never
// through `innerHTML`, so commit messages and branch names cannot inject markup.

import { chooseCaret, type Caret } from "./focus";

type Child = Node | string | null | undefined | false;

type Attrs = Record<string, unknown>;

export function h<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  attrs: Attrs = {},
  ...children: Child[]
): HTMLElementTagNameMap[K] {
  const element = document.createElement(tag);
  for (const [key, value] of Object.entries(attrs)) {
    if (value === undefined || value === null || value === false) {
      continue;
    }
    if (key.startsWith("on") && typeof value === "function") {
      element.addEventListener(key.slice(2), value as EventListener);
    } else if (key === "class") {
      element.className = String(value);
    } else if (
      key === "value" &&
      (element instanceof HTMLInputElement ||
        element instanceof HTMLTextAreaElement ||
        element instanceof HTMLSelectElement)
    ) {
      element.value = String(value);
    } else if (value === true) {
      element.setAttribute(key, "");
    } else {
      element.setAttribute(key, String(value));
    }
  }
  for (const child of children) {
    if (child === null || child === undefined || child === false) {
      continue;
    }
    element.append(child instanceof Node ? child : document.createTextNode(String(child)));
  }
  return element;
}

export function clear(element: HTMLElement): void {
  element.replaceChildren();
}

/** Keys the renderer restores focus to: the focused element's `data-focus`. */
export function focusedKey(active: Element | null): string | undefined {
  return active instanceof HTMLElement ? active.dataset.focus : undefined;
}

export function caretOf(element: Element | null): Caret | null {
  if (element instanceof HTMLInputElement || element instanceof HTMLTextAreaElement) {
    const start = element.selectionStart;
    const end = element.selectionEnd;
    return start === null || end === null ? null : [start, end];
  }
  return null;
}

/**
 * Find the element carrying `key`. Compared against the dataset instead of
 * an attribute selector so keys may contain quotes or backslashes (file paths).
 */
export function findByFocusKey(root: ParentNode, key: string): HTMLElement | null {
  for (const element of root.querySelectorAll<HTMLElement>("[data-focus]")) {
    if (element.dataset.focus === key) {
      return element;
    }
  }
  return null;
}

/** ArrowUp/ArrowDown move between the `[data-list-row]` rows inside a list. */
export function arrowsMoveRows(event: KeyboardEvent): void {
  if (event.key !== "ArrowDown" && event.key !== "ArrowUp") {
    return;
  }
  const rows = [
    ...(event.currentTarget as HTMLElement).querySelectorAll<HTMLElement>("[data-list-row]"),
  ];
  const index = rows.indexOf(document.activeElement as HTMLElement);
  if (index < 0) {
    return;
  }
  event.preventDefault();
  const step = event.key === "ArrowDown" ? 1 : -1;
  rows[Math.min(Math.max(index + step, 0), rows.length - 1)]?.focus();
}

/**
 * Put the keyboard back into the rebuilt element carrying `key`, with the
 * remembered selection or the element's own start as the caret.
 */
export function restoreFocus(root: HTMLElement, key: string, saved: Caret | null): void {
  const again = findByFocusKey(root, key);
  if (!again) {
    return;
  }
  again.focus({ preventScroll: true });
  if (again instanceof HTMLInputElement || again instanceof HTMLTextAreaElement) {
    const target = chooseCaret(saved, caretOf(again));
    if (target) {
      try {
        again.setSelectionRange(target[0], target[1]);
      } catch {
        // Selects and number inputs have no text selection; focus is enough.
      }
    }
  }
}
