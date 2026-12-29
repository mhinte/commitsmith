// The branch wizard: kind, optional ticket and a description. The server
// builds the name (template + author from the config) and this dialog only
// shows its preview; Anlegen sends that exact name.

import { modal } from "../../components/modal";
import { fieldRow } from "../../components/field";
import { h } from "../../dom";
import {
  closeBranchWizard,
  confirmBranchWizard,
  setBranchWizardField,
  state,
} from "../../state/store";
import { BRANCH_KINDS, emptyBranchWizard } from "./wizard";

export function branchWizardDialog(): HTMLElement {
  const wizard = state.branchWizard ?? emptyBranchWizard();
  const config = state.snapshot?.config;
  const prefix = config?.ticket_prefix.trim() ?? "";
  const ticketPlaceholder = `${prefix ? `${prefix.replace(/-$/, "")}-1234` : "1234"}…`;
  const kindDescription =
    BRANCH_KINDS.find((kind) => kind.value === wizard.kind)?.description ?? "";

  const kindSelect = h(
    "select",
    {
      id: "branch-wizard-kind",
      name: "branch-kind",
      "data-focus": "branch-wizard:kind",
      onchange: (event: Event) => {
        setBranchWizardField("kind", (event.target as HTMLSelectElement).value);
      },
    },
    ...BRANCH_KINDS.map((kind) =>
      h("option", { value: kind.value, title: kind.description }, kind.value),
    ),
  );
  kindSelect.value = wizard.kind;

  const ticketInput = h("input", {
    id: "branch-wizard-ticket",
    name: "branch-ticket",
    type: "text",
    autocomplete: "off",
    spellcheck: "false",
    "data-focus": "branch-wizard:ticket",
    placeholder: ticketPlaceholder,
    value: wizard.ticket,
    oninput: (event: Event) => {
      setBranchWizardField("ticket", (event.target as HTMLInputElement).value);
    },
  });

  const descriptionInput = h("input", {
    id: "branch-wizard-description",
    name: "branch-description",
    type: "text",
    autocomplete: "off",
    spellcheck: "false",
    "data-focus": "branch-wizard:description",
    placeholder: "z. B. Export als CSV…",
    value: wizard.description,
    oninput: (event: Event) => {
      setBranchWizardField("description", (event.target as HTMLInputElement).value);
    },
  });

  const preview = state.snapshot?.branch_preview ?? null;
  const author = preview?.author || config?.author?.trim() || "";
  const template = config?.branch_template ?? "";
  const usesAuthor = template.includes("{author}");
  const authorHint = usesAuthor
    ? author
      ? `aus Einstellungen/Identität: ${author}`
      : "Autor fehlt — in den Einstellungen setzen oder Git-Identität prüfen"
    : "wirkt nur, wenn die Vorlage {author} enthält";
  const hasDescription = wizard.description.trim() !== "";
  let previewText = "Name erscheint hier …";
  let previewClass = "branch-preview-name placeholder";
  if (hasDescription) {
    if (preview?.name) {
      previewText = preview.name;
      previewClass = "branch-preview-name";
    } else if (preview?.error) {
      previewText = preview.error;
      previewClass = "branch-preview-name error";
    } else {
      previewText = "…";
    }
  }

  const previewNode = h(
    "div",
    { class: "branch-preview" },
    h("span", { class: "branch-preview-label" }, "Vorschau"),
    h(
      "code",
      {
        class: previewClass,
        role: "status",
        "aria-live": "polite",
        "aria-atomic": "true",
      },
      previewText,
    ),
  );

  const canCreate = hasDescription && Boolean(preview?.name);

  return modal({
    id: "branch-wizard",
    title: "Neuer Branch",
    onClose: closeBranchWizard,
    children: [
      fieldRow("Typ", kindSelect, kindDescription),
      fieldRow(
        "Ticket",
        ticketInput,
        prefix ? `optional — Präfix ${prefix} wird ergänzt` : "optional — mit Präfix, z. B. TICKET-1234",
      ),
      fieldRow("Beschreibung", descriptionInput, "wird zum Slug, z. B. export-als-csv"),
      ...(usesAuthor
        ? [
            fieldRow(
              "Autor",
              h("code", { class: "mono" }, author || "—"),
              authorHint,
            ),
          ]
        : []),
      previewNode,
      h(
        "div",
        { class: "row" },
        h("span", { class: "grow" }),
        h(
          "button",
          { "data-focus": "branch-wizard:cancel", onclick: closeBranchWizard },
          "Abbrechen",
        ),
        h(
          "button",
          {
            class: "primary",
            "data-focus": "branch-wizard:create",
            disabled: !canCreate || state.busy > 0,
            title: canCreate ? "Branch anlegen" : "erst einen gültigen Namen erzeugen",
            onclick: confirmBranchWizard,
          },
          "Anlegen",
        ),
      ),
    ],
  });
}
