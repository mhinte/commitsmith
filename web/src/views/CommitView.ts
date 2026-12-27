// The commit form: message fields, checks, reuse and preview. (The file list
// and the diff still live in BranchesView; slice 16 moves them below the bar.)

import { h } from "../dom";
import type { Snapshot } from "../api";
import { textField, fieldRow } from "../components/field";
import { issueList } from "../components/issues";
import { panel } from "../components/panel";
import { previewText } from "../format";
import { act } from "../state/store";

export function commitView(snapshot: Snapshot): HTMLElement {
  const form = snapshot.form;
  const config = snapshot.config;

  const typeSelect = h(
    "select",
    {
      id: "field-type",
      "data-focus": "type",
      onchange: (event: Event) => {
        void act({ action: "pick_type", kind: (event.target as HTMLSelectElement).value });
      },
    },
    ...config.types.map((type) => h("option", { value: type.name, title: type.description }, type.name)),
  );
  typeSelect.value = form.kind;

  const scopes = h("datalist", { id: "scopes" }, ...config.scopes.map((scope) => h("option", { value: scope })));
  const scopeInput = textField("scope", form.scope);
  scopeInput.setAttribute("list", "scopes");

  const formPanel = panel(
    "Nachricht",
    fieldRow("type", typeSelect, config.types.find((type) => type.name === form.kind)?.description ?? ""),
    fieldRow("scope", scopeInput, config.scopes.length > 0 ? "Vorschläge aus der Konfiguration" : "optional"),
    scopes,
    fieldRow("subject", textField("subject", form.subject), `max ${config.max_subject}, empfohlen ${config.recommended_subject}`),
    fieldRow("body", textField("body", form.body, true)),
    fieldRow("breaking", textField("breaking", form.breaking, true), "optional"),
    fieldRow("footer", textField("footer", form.footer), `z. B. ${config.reference} ABC-12`),
  );

  const reuseSelect = h(
    "select",
    {
      "data-focus": "reuse",
      onchange: (event: Event) => {
        const select = event.target as HTMLSelectElement;
        const id = select.value;
        select.value = "";
        if (id) {
          void act({ action: "reuse", id });
        }
      },
    },
    h("option", { value: "" }, "Vorlage aus der History …"),
    ...snapshot.history.entries.map((entry) =>
      h("option", { value: entry.id }, `${entry.short_id} ${entry.summary}`),
    ),
  );

  const actionsPanel = panel(
    "Prüfen und abschließen",
    issueList(snapshot.issues),
    snapshot.fixed.length > 0
      ? h("div", { class: "hint" }, `Repariert: ${snapshot.fixed.join(", ")}`)
      : null,
    h(
      "div",
      { class: "row" },
      h("button", { onclick: () => void act({ action: "repair" }) }, "Reparieren"),
      h("button", { onclick: () => void act({ action: "write" }) }, "Nur schreiben"),
      h("button", { class: "primary", onclick: () => void act({ action: "commit" }) }, "Commit"),
    ),
    h("div", { class: "row" }, reuseSelect),
    h("h2", { class: "subhead" }, "Vorschau"),
    h("pre", {}, previewText(form)),
  );

  return h("div", { class: "split" }, formPanel, actionsPanel);
}
