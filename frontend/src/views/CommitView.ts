// The commit view: the commit bar on top, the working-copy file list and the
// diff of the selected file below it.

import { arrowsMoveRows, h } from "../dom";
import type { FileDto, Snapshot } from "../api";
import { fieldRow, textField } from "../components/field";
import { panel } from "../components/panel";
import { diffView } from "../features/diff/view";
import {
  discardablePaths,
  fileStatusLetter,
  filterFiles,
  isConflicted,
  splitPath,
  type FileScope,
} from "../features/files/fileList";
import { conflictResolveKey } from "../features/git/paths";
import { bisectActive, BISECT_COMMIT_BAR_HINT, bisectLockHint } from "../features/git/bisect";
import { previewText, footerHint, typeLabel } from "../format";
import {
  act,
  askAmend,
  askDiscard,
  cancelAmend,
  conflictModalBusy,
  diffOptions,
  openCommitPreview,
  openConflict,
  requestRender,
  state,
} from "../state/store";

function commitBar(snapshot: Snapshot): HTMLElement {
  const form = snapshot.form;
  const config = snapshot.config;

  const typeSelect = h(
    "select",
    {
      id: "field-type",
      class: "type-select",
      "data-focus": "type",
      title: "Typ",
      "aria-label": "Typ",
      onchange: (event: Event) => {
        void act({ action: "pick_type", kind: (event.target as HTMLSelectElement).value });
      },
    },
    ...config.types.map((type) =>
      h(
        "option",
        { value: type.name, title: type.description },
        typeLabel(type.name, type.emoji, config.emoji),
      ),
    ),
  );
  typeSelect.value = form.kind;

  const scopes = h("datalist", { id: "scopes" }, ...config.scopes.map((scope) => h("option", { value: scope })));
  const scopeInput = textField("scope", form.scope);
  scopeInput.setAttribute("list", "scopes");
  scopeInput.classList.add("scope-input");
  scopeInput.setAttribute("placeholder", "scope");
  scopeInput.setAttribute("aria-label", "Scope");
  const scopeHint = config.scopes.length > 0 ? "Vorschläge aus der Konfiguration" : "optional";

  const subject = textField("subject", form.subject);
  subject.classList.add("subject-input");
  subject.setAttribute("placeholder", "subject");
  subject.setAttribute("aria-label", "Subject");
  subject.setAttribute(
    "title",
    `max ${config.max_subject}, empfohlen ${config.recommended_subject}`,
  );

  const severity = snapshot.issues.some((issue) => issue.severity === "error")
    ? "err"
    : snapshot.issues.some((issue) => issue.severity === "warning")
      ? "warn"
      : "";
  const counter = h(
    "span",
    { class: `counter${form.subject.length > config.max_subject ? " over" : ""}` },
    `${form.subject.length}/${config.max_subject}`,
  );

  const detailsToggle = h(
    "button",
    {
      class: "details-toggle",
      "data-focus": "commit:details",
      "aria-expanded": state.commitDetails ? "true" : "false",
      onclick: () => {
        state.commitDetails = !state.commitDetails;
        requestRender();
      },
    },
    `${state.commitDetails ? "▾" : "▸"} Body · Breaking · Footer · Vorlage · Vorschau`,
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

  const details = state.commitDetails
    ? h(
        "div",
        { class: "commit-details" },
        fieldRow("body", textField("body", form.body, true)),
        fieldRow("breaking", textField("breaking", form.breaking, true), "optional"),
        fieldRow(
          "footer",
          textField("footer", form.footer),
          footerHint(config.reference, config.ticket_prefix),
        ),
        h("div", { class: "row" }, reuseSelect),
        scopes,
        h("h2", { class: "subhead" }, "Vorschau"),
        h("pre", {}, previewText(form)),
      )
    : null;

  const amending = snapshot.amending === true;
  const headPushed = snapshot.head_pushed === true;
  const conflict = snapshot.conflict != null;
  const bisecting = bisectActive(snapshot);

  const amendBanner = amending
    ? h(
        "div",
        { class: `banner amend-banner${headPushed ? " warning" : ""}`, role: "status" },
        h("span", { class: "chip ok" }, "Amend aktiv"),
        h(
          "span",
          { class: "grow" },
          headPushed
            ? "HEAD ist bereits gepusht — Amend/Undo schreibt Historie um"
            : "Der nächste Commit ersetzt HEAD.",
        ),
      )
    : null;

  const bisectHint = bisecting
    ? h(
        "div",
        { class: "banner warning bisect-lock-hint", role: "status" },
        h("span", { class: "chip sev-warning" }, "Bisect"),
        h("span", { class: "grow" }, BISECT_COMMIT_BAR_HINT),
      )
    : null;

  const actions = h(
    "div",
    { class: "commit-actions" },
    h("span", { class: `lint-dot ${severity}`, title: "Hinweise zur Nachricht" }),
    ...snapshot.issues.map((issue) =>
      h("span", { class: `chip sev-${issue.severity}`, title: issue.message }, `${issue.field}: ${issue.message}`),
    ),
    snapshot.issues.length === 0
      ? h("span", { class: "chip ok" }, "keine Befunde")
      : null,
    snapshot.fixed.length > 0
      ? h("span", { class: "chip ok" }, `Repariert: ${snapshot.fixed.join(", ")}`)
      : null,
    h("span", { class: "grow" }),
    snapshot.issues.length > 0
      ? h("button", { "data-focus": "commit:repair", onclick: () => void act({ action: "repair" }) }, "Reparieren")
      : null,
    h(
      "button",
      {
        "data-focus": "commit:amend",
        disabled: amending || conflict || bisecting || state.busy > 0,
        title: bisectLockHint(
          conflict ? "Konflikt lösen oder abbrechen" : "Nachricht von HEAD laden und beim Commit ersetzen",
          bisecting,
        ),
        onclick: askAmend,
      },
      "Amend",
    ),
    amending
      ? h(
          "button",
          {
            "data-focus": "commit:amend-cancel",
            disabled: state.busy > 0,
            title: "Amend beenden und den Entwurf leeren",
            onclick: cancelAmend,
          },
          "Amend abbrechen",
        )
      : null,
    h(
      "button",
      {
        "data-focus": "commit:preview",
        title: "Vorschau der Nachricht — es wird nichts geschrieben",
        onclick: openCommitPreview,
      },
      "Vorschau",
    ),
    h(
      "button",
      {
        class: "primary",
        "data-focus": "commit:commit",
        disabled: conflict || bisecting || state.busy > 0,
        title: bisectLockHint(conflict ? "Konflikt lösen oder abbrechen" : undefined, bisecting),
        onclick: () => void act({ action: "commit" }),
      },
      amending ? "Amendieren" : "Commit",
    ),
  );

  return h(
    "section",
    { class: "commit-bar", "aria-label": "Commit-Leiste" },
    h("div", { class: "commit-row" }, typeSelect, scopeInput, subject, counter),
    h("div", { class: "row" }, detailsToggle),
    details,
    amendBanner,
    bisectHint,
    actions,
    h("div", { class: "commit-hints" }, h("span", { class: "hint" }, `scope: ${scopeHint}`)),
  );
}

function fileRow(file: FileDto, selected: boolean): HTMLElement {
  const paths = file.origin ? [file.origin, file.path] : [file.path];
  const [dir, name] = splitPath(file.path);
  const letter = fileStatusLetter(file);
  const badgeClass =
    file.staged === "staged" ? "badge staged" : file.staged === "partial" ? "badge partial" : "badge";
  const toggleStage = () => {
    void act({ action: file.staged === "staged" ? "unstage" : "stage", paths });
  };
  const conflicted = isConflicted(file);
  const locked = state.busy > 0 || conflictModalBusy();
  return h(
    "div",
    { class: "file-row" },
    h("span", { class: badgeClass, title: `Status ${letter} · ${file.staged}` }, letter),
    h(
      "button",
      {
        class: `list-row file-row-main${selected ? " selected" : ""}`,
        role: "option",
        "aria-selected": selected ? "true" : "false",
        "data-list-row": true,
        "data-focus": `file:${file.path}`,
        title: `${file.origin ? `${file.origin} → ` : ""}${file.path} — Diff laden (Leertaste: ${file.staged === "staged" ? "unstagen" : "stagen"})`,
        onclick: () => {
          state.diffCollapsed = false;
          void act({ action: "diff", path: file.path, staged: file.index !== null, ...diffOptions() });
        },
        onkeydown: (event: KeyboardEvent) => {
          if (event.key === " ") {
            event.preventDefault();
            toggleStage();
          }
        },
      },
      h("span", { class: "file-name" }, name),
      dir ? h("span", { class: "file-dir" }, dir) : null,
      file.origin ? h("span", { class: "file-origin" }, `← ${file.origin}`) : null,
    ),
    file.add > 0 || file.del > 0
      ? h(
          "span",
          { class: "file-stat", title: `${file.add} hinzugefügt, ${file.del} entfernt` },
          h("span", { class: "add" }, `+${file.add}`),
          h("span", { class: "del" }, `−${file.del}`),
        )
      : null,
    file.staged === "partial" ? h("span", { class: "badge partial" }, "teilweise") : null,
    conflicted
      ? h(
          "button",
          {
            class: "mini primary conflict-resolve-action",
            "data-focus": conflictResolveKey(file.path),
            "aria-label": `${file.path} auflösen`,
            disabled: locked,
            title: "Konflikt öffnen und auflösen",
            onclick: () => openConflict(file.path, conflictResolveKey(file.path)),
          },
          "Auflösen",
        )
      : null,
    (conflicted || file.staged !== "staged")
      ? h(
          "button",
          {
            class: "mini",
            "data-focus": `file:stage:${file.path}`,
            title: "Datei stagen",
            onclick: () => {
              void act({ action: "stage", paths });
            },
          },
          "Stage",
        )
      : null,
    file.staged !== "unstaged"
      ? h(
          "button",
          {
            class: "mini",
            "data-focus": `file:unstage:${file.path}`,
            title: "Datei unstagen",
            onclick: () => {
              void act({ action: "unstage", paths });
            },
          },
          "Unstage",
        )
      : null,
    file.worktree !== null
      ? h(
          "button",
          {
            class: "mini discard-action",
            "data-focus": `file:discard:${file.path}`,
            "aria-label": `${file.path} verwerfen`,
            title: "Änderungen im Arbeitsbaum verwerfen (Index bleibt)",
            onclick: () => askDiscard([file.path]),
          },
          "Verwerfen",
        )
      : null,
  );
}

function filesPanel(snapshot: Snapshot): HTMLElement {
  const counts = { all: snapshot.files.length };
  const filtered = filterFiles(snapshot.files, state.fileScope, state.fileFilter);
  const allPaths = snapshot.files.flatMap((file) => (file.origin ? [file.origin, file.path] : [file.path]));
  const discardPaths = discardablePaths(snapshot.files);

  const filterInput = h("input", {
    type: "search",
    class: "file-filter",
    "data-focus": "file-filter",
    placeholder: "Datei suchen …",
    value: state.fileFilter,
    oninput: (event: Event) => {
      state.fileFilter = (event.target as HTMLInputElement).value;
      requestRender();
    },
  });

  const scopes: [FileScope, string][] = [
    ["all", `Alle ${counts.all}`],
    ["staged", "Gestaged"],
    ["open", "Offen"],
  ];
  const scopeRow = h(
    "div",
    { class: "scope-toggle", role: "group", "aria-label": "Dateifilter" },
    ...scopes.map(([scope, label]) =>
      h(
        "button",
        {
          class: `mini${state.fileScope === scope ? " primary" : ""}`,
          "data-focus": `file-scope:${scope}`,
          "aria-pressed": state.fileScope === scope ? "true" : "false",
          onclick: () => {
            state.fileScope = scope;
            requestRender();
          },
        },
        label,
      ),
    ),
  );

  const bulkRow = h(
    "div",
    { class: "row file-bulk" },
    h(
      "button",
      {
        class: "mini",
        "data-focus": "files:stage-all",
        disabled: snapshot.files.length === 0,
        onclick: () => void act({ action: "stage", paths: allPaths }),
      },
      "Alles stagen",
    ),
    h(
      "button",
      {
        class: "mini",
        "data-focus": "files:unstage-all",
        disabled: snapshot.files.length === 0,
        onclick: () => void act({ action: "unstage", paths: allPaths }),
      },
      "Alles entstagen",
    ),
    h(
      "button",
      {
        class: "mini discard-action",
        "data-focus": "files:discard-all",
        disabled: discardPaths.length === 0,
        title: "alle Änderungen im Arbeitsbaum verwerfen (Index bleibt)",
        onclick: () => askDiscard(discardPaths, true),
      },
      "Alle verwerfen",
    ),
  );

  const list = h("div", {
    class: "list file-list",
    role: "listbox",
    "aria-label": "Dateien",
    "data-scroll": "files",
    onkeydown: arrowsMoveRows,
  });
  for (const file of filtered) {
    list.append(fileRow(file, snapshot.diff?.path === file.path));
  }
  if (filtered.length === 0) {
    list.append(
      h(
        "div",
        { class: "empty" },
        snapshot.files.length === 0 ? "keine Änderungen" : "keine Dateien im Filter",
      ),
    );
  }

  return panel(
    `Dateien (${filtered.length})`,
    filterInput,
    scopeRow,
    bulkRow,
    list,
  );
}

function diffPanel(snapshot: Snapshot): HTMLElement {
  const diff = snapshot.diff;
  const title = diff
    ? `Diff · ${diff.path} (${diff.staged ? "index" : "worktree"})`
    : "Diff";
  const origin = diff ? snapshot.files.find((file) => file.path === diff.path)?.origin : null;
  return h(
    "div",
    { class: "panel diff-panel" },
    h("h2", {}, title),
    state.busy > 0 ? h("div", { class: "loading-bar" }, "lade …") : null,
    diff
      ? diffView({ diff, origin })
      : h("div", { class: "empty" }, "Datei anklicken, um den Diff zu laden"),
  );
}

export function commitView(snapshot: Snapshot): HTMLElement {
  return h(
    "div",
    { class: "commit-view" },
    commitBar(snapshot),
    h("div", { class: "split work" }, filesPanel(snapshot), diffPanel(snapshot)),
  );
}
