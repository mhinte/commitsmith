// Conflict resolution modal (R8b): read-only panes "Meine (ours)" / "Ihre
// (theirs)" (plus optional collapsed "Basis"), or a message for binary /
// too-large files, with "Meine übernehmen" / "Ihre übernehmen" /
// "Beide übernehmen" / "Schließen". The buttons send conflict_resolve.

import type { ConflictFileDto, Snapshot } from "../../api";
import { modal } from "../../components/modal";
import { h } from "../../dom";
import {
  applyConflictMagic,
  closeConflictDialog,
  previewConflictMagic,
  resolveConflict,
  saveConflictText,
  state,
  storeActionActive,
} from "../../state/store";
import {
  canResolve,
  conflictBlockReason,
  isDeletionChoice,
  RESOLUTION_CHOICES,
  sideText,
  type ResolutionChoice,
} from "./conflict";
import { conflictLabel } from "./helpers";
import { operationLabel } from "./operation";

/** Header: the running merge/rebase or cherry-pick kind plus the path. */
function dialogTitle(snapshot: Snapshot | null, path: string): string {
  return `${kindLabel(snapshot)} · ${path}`;
}

/** "Merge läuft · origin/main", "Cherry-pick" or "Konflikt". */
function kindLabel(snapshot: Snapshot | null): string {
  const operation = snapshot?.operation ?? null;
  if (operation) {
    return operationLabel(operation);
  }
  return snapshot?.conflict ? conflictLabel(snapshot.conflict) : "Konflikt";
}

function pane(label: string, text: string | null, extraClass = ""): HTMLElement {
  return h(
    "div",
    { class: `conflict-pane${extraClass}` },
    h("h3", { class: "conflict-pane-label" }, label),
    h("pre", { class: "conflict-pane-text", tabindex: "0" }, sideText(text)),
  );
}

function choiceTitle(choice: ResolutionChoice, file: ConflictFileDto | null): string {
  if (!file) {
    return "Konfliktdatei lädt noch";
  }
  if (isDeletionChoice(file, choice)) {
    return "In der gewählten Fassung nicht vorhanden — der Eintrag wird entfernt";
  }
  return RESOLUTION_CHOICES.find((entry) => entry.value === choice)?.hint ?? "";
}

function resolutionButtons(file: ConflictFileDto | null, busy: boolean): HTMLElement {
  return h(
    "div",
    { class: "row conflict-actions", role: "group", "aria-label": "Fassung übernehmen" },
    ...RESOLUTION_CHOICES.map((entry) =>
      h(
        "button",
        {
          class: entry.value === "ours" ? "primary" : undefined,
          "data-focus": `conflict:${entry.value}`,
          disabled: !file || !canResolve(file, busy),
          title: choiceTitle(entry.value, file),
          onclick: () => resolveConflict(entry.value),
        },
        entry.label,
      ),
    ),
  );
}

function conflictBody(file: ConflictFileDto | null): (Node | null)[] {
  if (!file) {
    return [h("div", { class: "empty" }, "Konfliktdatei ist nicht geöffnet …")];
  }
  const reason = conflictBlockReason(file);
  if (reason !== null) {
    return [
      h(
        "div",
        { class: "conflict-blocked", role: "alert" },
        h("p", { class: "conflict-blocked-title" }, reason),
        h(
          "p",
          { class: "hint" },
          "Bitte im Editor auflösen, die Datei in der Liste stagen und dann fortsetzen. Die Übernehmen-Schaltflächen sind hier deaktiviert.",
        ),
      ),
    ];
  }
  const panes = h(
    "div",
    { class: "conflict-panes", role: "group", "aria-label": "Fassungen" },
    pane("Meine (ours)", file.ours),
    pane("Ihre (theirs)", file.theirs, " theirs"),
  );
  const base =
    file.base === null || file.base === undefined
      ? null
      : h(
          "details",
          { class: "conflict-base" },
          h("summary", {}, "Basis (gemeinsamer Vorfahr)"),
          h("pre", { class: "conflict-pane-text", tabindex: "0" }, file.base),
        );
  return [panes, base];
}

/** The magic wand: preview safe regions, apply only what is safe. */
function magicSection(file: ConflictFileDto | null, path: string, busy: boolean): HTMLElement | null {
  if (!file || file.binary || file.too_large) {
    return null;
  }
  const magic =
    state.snapshot?.conflict_magic && state.snapshot.conflict_magic.path === path
      ? state.snapshot.conflict_magic
      : null;
  const children: (Node | null)[] = [
    h(
      "div",
      { class: "row conflict-magic-head" },
      h("strong", {}, "Zauberstab"),
      h(
        "span",
        { class: "hint grow" },
        "Sichere 3-Wege-Auflösung: eine Seite unverändert, gleiche Änderungen und nicht überlappende Stellen. Es wird nie automatisch committet.",
      ),
      h(
        "button",
        {
          type: "button",
          class: "mini",
          "data-focus": "conflict:magic",
          disabled: busy,
          title: "Sichere Teile der drei Fassungen zusammenführen und als Vorschau zeigen",
          onclick: () => previewConflictMagic(path),
        },
        "Vorschau",
      ),
    ),
  ];
  if (magic) {
    if (magic.status === "blocked") {
      children.push(
        h("div", { class: "banner warning", role: "status" }, magic.reason ?? "Manuell auflösen."),
      );
    } else if (magic.status === "clean") {
      children.push(
        h(
          "div",
          { class: "conflict-magic-status ok", role: "status" },
          "Vollständig sicher lösbar — keine überlappenden Änderungen.",
        ),
      );
    } else {
      children.push(
        h(
          "div",
          { class: "conflict-magic-status warn", role: "status" },
          `${magic.conflicts} Konflikt${magic.conflicts === 1 ? "" : "e"} überlappen — sichere Teile können übernommen werden, der Rest bleibt manuell.`,
        ),
      );
    }
    if (magic.text) {
      children.push(
        h(
          "details",
          { class: "conflict-base" },
          h(
            "summary",
            {},
            magic.status === "clean"
              ? "Vorschau der Auflösung"
              : "Vorschau (mit verbleibenden Konfliktmarkern)",
          ),
          h("pre", { class: "conflict-pane-text", tabindex: "0" }, magic.text),
        ),
      );
    }
    if (magic.can_apply) {
      children.push(
        h(
          "div",
          { class: "row" },
          h(
            "span",
            { class: "hint grow" },
            magic.status === "clean"
              ? "Wird gestaged — du entscheidest anschließend über Fortsetzen oder Abbrechen."
              : "Schreibt nur den Arbeitsbaum; der Index bleibt unverändert, die Datei bleibt offen.",
          ),
          h(
            "button",
            {
              type: "button",
              class: "mini primary",
              disabled: busy,
              "data-focus": "conflict:magic-apply",
              onclick: () => applyConflictMagic(path),
            },
            magic.status === "clean" ? "Auflösung anwenden" : "Sichere Teile übernehmen",
          ),
        ),
      );
    }
  }
  return h("section", { class: "conflict-magic", "aria-label": "Zauberstab" }, ...children);
}

function editor(file: ConflictFileDto | null, path: string, busy: boolean): HTMLElement | null {
  if (!file || file.binary || file.too_large) {
    return null;
  }
  const area = h("textarea", {
    class: "conflict-textarea",
    "aria-label": "Auflösung bearbeiten",
    spellcheck: "false",
    rows: 10,
  });
  area.value = state.conflictDraft ?? file.text ?? file.ours ?? file.theirs ?? "";
  area.addEventListener("input", () => {
    state.conflictDraft = area.value;
  });
  return h(
    "details",
    { class: "conflict-edit" },
    h("summary", {}, "Selbst bearbeiten"),
    h(
      "p",
      { class: "hint" },
      "Speichert den Text im Arbeitsbaum (nicht gestaget) — danach die Datei in der Liste stagen.",
    ),
    h(
      "div",
      { class: "conflict-edit-body" },
      area,
      h(
        "button",
        {
          class: "mini",
          "data-focus": "conflict:save",
          disabled: busy,
          onclick: () => saveConflictText(path, area.value),
        },
        "Speichern",
      ),
    ),
  );
}

export function conflictDialog(): HTMLElement {
  const dialog = state.conflictDialog;
  const snapshot = state.snapshot;
  const path = dialog?.path ?? "";
  const file =
    snapshot?.conflict_file && snapshot.conflict_file.path === path ? snapshot.conflict_file : null;
  // Busy only while this modal's own request runs; an unrelated refresh in the
  // queue must not disable the buttons.
  const busy = storeActionActive();
  const kindLine = kindLabel(snapshot);
    const rebaseHint =
    snapshot?.operation?.kind === "rebase"
      ? h(
          "p",
          { class: "hint" },
          "Rebase: „Meine (ours)“ ist der Ziel-Branch (onto), „Ihre (theirs)“ ist der gegossene Kopf.",
        )
      : null;

  return modal({
    id: "conflict-file",
    title: dialogTitle(snapshot, path),
    onClose: closeConflictDialog,
    children: [
      h(
        "div",
        { class: "conflict-meta" },
        h("span", { class: "badge warn" }, kindLine),
        h("span", { class: "conflict-path mono", title: path }, path),
      ),
      dialog?.error ? h("div", { class: "banner error", role: "alert" }, dialog.error) : null,
      rebaseHint,
      ...conflictBody(file),
      magicSection(file, path, busy),
      editor(file, path, busy),
      h(
        "div",
        { class: "row" },
        h(
          "span",
          { class: "grow hint", role: "status", "aria-live": "polite" },
          dialog?.loading ? "Konfliktdatei wird geladen …" : "",
        ),
        resolutionButtons(file, busy),
        h("button", { "data-focus": "conflict:close", onclick: closeConflictDialog }, "Schließen"),
      ),
    ],
  });
}
