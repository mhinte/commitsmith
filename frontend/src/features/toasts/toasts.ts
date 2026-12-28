// Toasts live outside the re-rendered #app: the shell (#toasts in index.html)
// is a sibling of #app, so rebuilding the page never destroys a visible toast.
// A note disappears after 5 s, a problem after 8 s; hovering pauses the timer.

import { h } from "../../dom";

export type ToastKind = "note" | "problem";

const DURATION: Record<ToastKind, number> = { note: 5000, problem: 8000 };

interface Entry {
  el: HTMLElement;
  kind: ToastKind;
  text: string;
  timer: number | null;
  deadline: number;
  remaining: number;
}

const entries = new Map<number, Entry>();
let seq = 0;

function region(): HTMLElement | null {
  return document.getElementById("toasts");
}

function arm(id: number): void {
  const entry = entries.get(id);
  if (!entry) {
    return;
  }
  entry.deadline = Date.now() + entry.remaining;
  entry.timer = window.setTimeout(() => dismiss(id), entry.remaining);
}

function dismiss(id: number): void {
  const entry = entries.get(id);
  if (!entry) {
    return;
  }
  if (entry.timer !== null) {
    window.clearTimeout(entry.timer);
  }
  entry.el.remove();
  entries.delete(id);
}

/** Shows `text` once; an identical visible toast only gets a fresh timer. */
export function toast(text: string, kind: ToastKind = "note"): void {
  const host = region();
  if (!host) {
    return;
  }
  for (const [id, entry] of entries) {
    if (entry.text === text && entry.kind === kind) {
      // While hovered the timer is paused; a repeat must not start it again.
      if (entry.timer !== null) {
        window.clearTimeout(entry.timer);
        entry.remaining = DURATION[kind];
        arm(id);
      }
      return;
    }
  }
  seq += 1;
  const id = seq;
  const el = h(
    "div",
    { class: `toast ${kind}`, role: kind === "problem" ? "alert" : "status" },
    h("span", { class: "toast-text" }, text),
    h(
      "button",
      { class: "toast-close", "aria-label": "Meldung schließen", title: "Schließen", onclick: () => dismiss(id) },
      "×",
    ),
  );
  const entry: Entry = {
    el,
    kind,
    text,
    timer: null,
    deadline: 0,
    remaining: DURATION[kind],
  };
  el.addEventListener("mouseenter", () => {
    if (entry.timer !== null) {
      window.clearTimeout(entry.timer);
      entry.timer = null;
      entry.remaining = Math.max(0, entry.deadline - Date.now());
    }
  });
  el.addEventListener("mouseleave", () => {
    if (entry.timer === null && entries.has(id)) {
      arm(id);
    }
  });
  entries.set(id, entry);
  host.append(el);
  arm(id);
}
