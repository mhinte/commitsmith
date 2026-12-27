// History list, release basis and the release plan.

import { h } from "../dom";
import type { Basis, Snapshot } from "../api";
import { panel } from "../components/panel";
import { entryLabel } from "../format";
import { act } from "../state/store";

export function historyView(snapshot: Snapshot): HTMLElement {
  const bases: [Basis, string][] = [
    ["auto", "auto"],
    ["tag", "seit Tag"],
    ["branch", "Branch"],
    ["recent", "letzte 20"],
    ["next", "weiter"],
  ];
  const active = snapshot.plan?.basis?.kind ?? null;
  const basisRow = h(
    "div",
    { class: "row" },
    ...bases.map(([basis, label]) =>
      h(
        "button",
        {
          class: basis === active ? "primary" : "",
          onclick: () => {
            void act({ action: "history_basis", basis });
          },
        },
        label,
      ),
    ),
    h("button", { onclick: () => void act({ action: "export" }) }, "Notiz exportieren"),
  );

  const list = h(
    "div",
    { class: "list" },
    ...snapshot.history.entries.map((entry) => {
      const mark = entry.mark ? entry.mark.severity : "—";
      const severity = entry.mark ? entry.mark.severity : "info";
      return h(
        "button",
        {
          class: `list-row${snapshot.history.selected === entry.id ? " selected" : ""}`,
          onclick: () => {
            void act({ action: "history_select", id: entry.id });
          },
        },
        h("span", { class: `badge sev-${severity}` }, mark),
        h("span", { class: "grow" }, entryLabel(entry)),
        h("span", { class: "muted" }, entry.date),
      );
    }),
  );
  if (snapshot.history.entries.length === 0) {
    list.append(h("div", { class: "empty" }, "keine Commits"));
  }

  const plan = snapshot.plan
    ? panel(
        `Release-Plan${snapshot.plan.label ? ` · ${snapshot.plan.label}` : ""}`,
        h("div", { class: "hint" }, snapshot.plan.headline),
        h("pre", {}, snapshot.plan.lines.join("\n")),
      )
    : panel("Release-Plan", h("div", { class: "empty" }, "kein Plan"));

  return h(
    "div",
    {},
    h("div", { class: "panel" }, basisRow),
    h("div", { class: "split" }, panel(`History (${snapshot.history.total})`, list), plan),
  );
}
