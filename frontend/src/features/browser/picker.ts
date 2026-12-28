// The repository dialog: lists directories inside the server's browse roots.
// Listings are read-only and go straight to the API; opening a picked repo
// uses the normal open path. The state lives in the store (`state.picker`).

import { api, messageOf } from "../../api";
import { modal } from "../../components/modal";
import { arrowsMoveRows, h } from "../../dom";
import { openRepo, requestRender, state } from "../../state/store";
import { beginBrowse, openedPicker, settleBrowse } from "./pickerState";

/** Is the dialog showing (the page behind it must be inert)? */
export function pickerOpen(): boolean {
  return state.picker !== null;
}

export async function openPicker(): Promise<void> {
  state.menu = null;
  state.pickerSeq += 1;
  state.picker = openedPicker(state.pickerSeq);
  requestRender();
  await browseTo(null);
}

async function browseTo(path: string | null): Promise<void> {
  state.picker = beginBrowse(state.picker, path);
  const started = state.picker;
  requestRender();
  try {
    const data = await api.browse(path ?? undefined);
    if (state.picker) {
      state.picker = settleBrowse(state.picker, started.seq, { data });
    }
  } catch (error) {
    if (state.picker) {
      state.picker = settleBrowse(state.picker, started.seq, { error: messageOf(error) });
    }
  }
  requestRender();
}

export function closePicker(): void {
  state.picker = null;
  state.pendingFocus = "picker-open";
  requestRender();
}

function openPicked(path: string): void {
  state.picker = null;
  state.pendingFocus = "picker-open";
  requestRender();
  void openRepo(path);
}

export function pickerView(): HTMLElement {
  const picker = state.picker;
  const current = picker?.data ?? null;
  const pathInput = h("input", {
    type: "text",
    class: "grow",
    "data-focus": "picker-path",
    placeholder: "/pfad/zum/repo",
    value: picker?.input || current?.path || "",
    onkeydown: (event: KeyboardEvent) => {
      if (event.key === "Enter") {
        event.preventDefault();
        const value = (event.target as HTMLInputElement).value.trim();
        if (value) {
          void browseTo(value);
        }
      }
    },
  });
  const up = h(
    "button",
    {
      "data-focus": "picker:up",
      disabled: !current?.parent,
      onclick: () => {
        const parent = state.picker?.data?.parent;
        if (parent) {
          void browseTo(parent);
        }
      },
    },
    "↑ Übergeordnet",
  );
  const go = h(
    "button",
    {
      "data-focus": "picker:go",
      onclick: () => {
        const value = pathInput.value.trim();
        if (value) {
          void browseTo(value);
        }
      },
    },
    "Anzeigen",
  );
  const roots = h(
    "div",
    { class: "row roots" },
    ...(current?.roots ?? []).map((root) =>
      h(
        "button",
        {
          class: "chip",
          "data-focus": `picker:root:${root}`,
          title: `zu ${root} springen`,
          onclick: () => void browseTo(root),
        },
        root.split(/[\\/]/).filter(Boolean).pop() ?? root,
      ),
    ),
  );
  const rows = h("div", {
    class: "list picker-list",
    role: "listbox",
    "aria-label": "Unterordner",
    onkeydown: arrowsMoveRows,
  });
  for (const entry of current?.entries ?? []) {
    rows.append(
      h(
        "button",
        {
          class: "list-row",
          role: "option",
          "data-list-row": true,
          "data-focus": `picker:entry:${entry.path}`,
          title: `in ${entry.name} wechseln`,
          onclick: () => void browseTo(entry.path),
        },
        h("span", { class: "grow" }, `📁 ${entry.name}`),
        entry.repo ? h("span", { class: "badge accent" }, "Repo") : null,
      ),
    );
  }
  if (current && current.entries.length === 0) {
    rows.append(h("div", { class: "empty" }, "keine Unterordner"));
  }
  const note = picker?.error
    ? h("div", { class: "banner error" }, picker.error)
    : picker?.loading
      ? h("div", { class: "hint" }, "lade …")
      : null;
  const footer = h(
    "div",
    { class: "row" },
    current?.repo
      ? h("span", { class: "badge accent" }, "Repository")
      : h("span", { class: "muted" }, "kein Repository"),
    h("span", { class: "grow" }),
    h("button", { "data-focus": "picker:cancel", onclick: closePicker }, "Abbrechen"),
    h(
      "button",
      {
        class: "primary",
        "data-focus": "picker:open",
        disabled: !current?.repo,
        title: current?.repo ? "diesen Ordner als Repository öffnen" : "hier liegt kein Repository",
        onclick: () => {
          const path = state.picker?.data?.path;
          if (path) {
            openPicked(path);
          }
        },
      },
      "Öffnen",
    ),
  );
  return modal({
    id: "picker",
    title: "Repository wählen",
    onClose: closePicker,
    children: [
      h("div", { class: "row" }, up, pathInput, go),
      roots,
      note,
      rows,
      h(
        "div",
        { class: "hint" },
        "Nur Ordner innerhalb der Suchwurzeln erscheinen; versteckte Ordner (mit Punkt) per Pfad anspringen.",
      ),
      footer,
    ],
  });
}
