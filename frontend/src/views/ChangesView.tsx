import { useEffect, useRef, useState } from "react";
import type { FieldName, FileDto, Snapshot } from "../api";
import { DiffViewer } from "../features/diff/DiffViewer";
import {
  fileStatusLetter,
  filterFiles,
  isConflicted,
  splitPath,
  type FileScope,
} from "../features/files/fileList";
import { bisectActive, BISECT_COMMIT_BAR_HINT } from "../features/git/bisect";
import { conflictResolveKey } from "../features/git/paths";
import { footerHint, previewText, typeLabel } from "../format";
import {
  act,
  askDiscard,
  conflictModalBusy,
  diffOptions,
  openConflict,
  requestRender,
  state,
} from "../state/store";
import { clearDraft, draftOf, setDraft } from "../state/draft";

function useDraftField(field: FieldName, serverValue: string) {
  const [value, setValue] = useState(() => draftOf(field) ?? serverValue);
  const current = useRef(value);
  const dirty = useRef(false);
  const previous = useRef(serverValue);

  useEffect(() => {
    if (serverValue !== previous.current) {
      previous.current = serverValue;
      if (!dirty.current) {
        const next = draftOf(field) ?? serverValue;
        current.current = next;
        setValue(next);
      }
    }
  }, [field, serverValue]);

  return {
    value,
    onInput(next: string) {
      dirty.current = true;
      current.current = next;
      setValue(next);
      setDraft(field, next);
    },
    onBlur() {
      if (!dirty.current) {
        return;
      }
      const sent = current.current;
      void act({ action: "set_field", field, value: sent }, { quiet: true }).then(() => {
        clearDraft(field, sent);
        dirty.current = false;
        requestRender();
      });
    },
  };
}

interface DraftProps {
  field: FieldName;
  serverValue: string;
  multiline?: boolean;
  placeholder?: string;
  label?: string;
  hint?: string;
  rows?: number;
  datalist?: string;
  className?: string;
  title?: string;
  ariaLabel?: string;
}

function DraftControl(props: DraftProps) {
  const draft = useDraftField(props.field, props.serverValue);
  const id = `field-${props.field}`;
  return props.multiline ? (
    <textarea
      id={id}
      rows={props.rows ?? 2}
      value={draft.value}
      placeholder={props.placeholder}
      title={props.title}
      aria-label={props.ariaLabel ?? props.label}
      onInput={(event) => draft.onInput(event.currentTarget.value)}
      onBlur={draft.onBlur}
    />
  ) : (
    <input
      id={id}
      type="text"
      value={draft.value}
      placeholder={props.placeholder}
      title={props.title}
      list={props.datalist}
      className={props.className}
      aria-label={props.ariaLabel ?? props.label}
      onInput={(event) => draft.onInput(event.currentTarget.value)}
      onBlur={draft.onBlur}
    />
  );
}

function DraftInput(props: DraftProps) {
  return (
    <div className="field">
      <label htmlFor={`field-${props.field}`}>{props.label}</label>
      <div>
        <DraftControl {...props} />
        {props.hint ? <div className="hint">{props.hint}</div> : null}
      </div>
    </div>
  );
}

function CommitForm({ snapshot }: { snapshot: Snapshot }) {
  const form = snapshot.form;
  const config = snapshot.config;
  const [detailsOpen, setDetailsOpen] = useState(state.commitDetails);

  const severity = snapshot.issues.some((issue) => issue.severity === "error")
    ? "err"
    : snapshot.issues.some((issue) => issue.severity === "warning")
      ? "warn"
      : "";
  const amending = snapshot.amending === true;
  const headPushed = snapshot.head_pushed === true;
  const bisecting = bisectActive(snapshot);

  return (
    <section className="commit-bar" aria-label="Commit-Leiste">
      <div className="commit-row">
        <select
          id="field-type"
          className="type-select"
          aria-label="Typ"
          title="Typ des Commits"
          value={form.kind}
          onChange={(event) => {
            const kind = event.target.value;
            // Show the new type and preview immediately; the server answers
            // with validation right after.
            if (state.snapshot) {
              state.snapshot = {
                ...state.snapshot,
                form: { ...state.snapshot.form, kind },
              };
            }
            requestRender();
            void act({ action: "pick_type", kind }, { quiet: true });
          }}
        >
          {config.types.map((type) => (
            <option key={type.name} value={type.name} title={type.description}>
              {typeLabel(type.name, type.emoji, config.emoji)}
            </option>
          ))}
        </select>
        <DraftControl
          field="scope"
          serverValue={form.scope}
          ariaLabel="Scope"
          placeholder="scope"
          datalist="scopes"
          className="scope-input"
          title={config.scopes.length > 0 ? "Vorschläge aus der Konfiguration" : "optional"}
        />
        <datalist id="scopes">
          {config.scopes.map((scope) => (
            <option key={scope} value={scope} />
          ))}
        </datalist>
        <DraftControl
          field="subject"
          serverValue={form.subject}
          ariaLabel="Subject"
          placeholder="subject"
          className="subject-input"
          title={`max ${config.max_subject}, empfohlen ${config.recommended_subject}`}
        />
        <span className={`counter${form.subject.length > config.max_subject ? " over" : ""}`}>
          {form.subject.length}/{config.max_subject}
        </span>
      </div>
      <div className="row">
        <button
          type="button"
          className="details-toggle"
          aria-expanded={detailsOpen}
          onClick={() => {
            state.commitDetails = !state.commitDetails;
            setDetailsOpen(!detailsOpen);
          }}
        >
          {detailsOpen ? "▾" : "▸"} Body · Breaking · Footer · Vorlage · Vorschau
        </button>
      </div>
      {detailsOpen ? (
        <div className="commit-details">
          <DraftInput field="body" serverValue={form.body} label="body" multiline rows={5} />
          <DraftInput
            field="breaking"
            serverValue={form.breaking}
            label="breaking"
            multiline
            rows={2}
            hint="optional"
          />
          <DraftInput
            field="footer"
            serverValue={form.footer}
            label="footer"
            hint={footerHint(config.reference, config.ticket_prefix)}
          />
          <div className="row">
            <select
              aria-label="Vorlage aus der History"
              title="Nachricht von einem früheren Commit übernehmen"
              value=""
              onChange={(event) => {
                const id = event.target.value;
                if (id) {
                  void act({ action: "reuse", id }, { quiet: true });
                }
              }}
            >
              <option value="">Vorlage aus der History …</option>
              {snapshot.history.entries.map((entry) => (
                <option key={entry.id} value={entry.id}>
                  {entry.short_id} {entry.summary}
                </option>
              ))}
            </select>
          </div>
          <h2 className="subhead">Vorschau</h2>
          <pre>{previewText(form)}</pre>
        </div>
      ) : null}
      {amending ? (
        <div className={`banner amend-banner${headPushed ? " warning" : ""}`} role="status">
          <span className="chip ok">Amend aktiv</span>
          <span className="grow">
            {headPushed
              ? "HEAD ist bereits gepusht — Amend/Undo schreibt Historie um"
              : "Der nächste Commit ersetzt HEAD."}
          </span>
        </div>
      ) : null}
      {bisecting ? (
        <div className="banner warning bisect-lock-hint" role="status">
          <span className="chip sev-warning">Bisect</span>
          <span className="grow">{BISECT_COMMIT_BAR_HINT}</span>
        </div>
      ) : null}
      <div className={`commit-findings ${severity || "ok"}`} role="status">
        <div className="findings-head">
          <span className="findings-mark" aria-hidden="true">
            {severity === "err" ? "✕" : severity === "warn" ? "!" : "✓"}
          </span>
          <strong>
            {severity === "err" ? "Fehler" : severity === "warn" ? "Hinweise" : "Keine Befunde"}
          </strong>
          {snapshot.issues.length > 0 ? (
            <span className="findings-count">{snapshot.issues.length}</span>
          ) : null}
          <span className="grow" />
          {snapshot.issues.length > 0 ? (
            <button
              type="button"
              className="mini"
              data-tip="Sichere Korrekturen an der Commit-Nachricht anwenden"
              onClick={() => void act({ action: "repair" })}
            >
              Reparieren
            </button>
          ) : null}
        </div>
        {snapshot.issues.length > 0 ? (
          <ul className="findings-list">
            {snapshot.issues.map((issue, index) => (
              <li key={`${issue.field}-${index}`} className={`sev-${issue.severity}`}>
                <span className="findings-field">{issue.field}</span>
                <span>{issue.message}</span>
              </li>
            ))}
          </ul>
        ) : null}
        {snapshot.fixed.length > 0 ? (
          <div className="findings-fixed">Repariert: {snapshot.fixed.join(", ")}</div>
        ) : null}
      </div>
    </section>
  );
}

function FileRow({ file, selected }: { file: FileDto; selected: boolean }) {
  const paths = file.origin ? [file.origin, file.path] : [file.path];
  const [dir, name] = splitPath(file.path);
  const letter = fileStatusLetter(file);
  const badgeClass =
    file.staged === "staged" ? "badge staged" : file.staged === "partial" ? "badge partial" : "badge";
  const conflicted = isConflicted(file);
  const locked = state.busy > 0 || conflictModalBusy();
  const toggleStage = () => {
    void act({ action: file.staged === "staged" ? "unstage" : "stage", paths });
  };

  return (
    <div className="file-row">
      <span className={badgeClass} title={`Status ${letter} · ${file.staged}`}>
        {letter}
      </span>
      <button
        type="button"
        className={`list-row file-row-main${selected ? " selected" : ""}`}
        role="option"
        aria-selected={selected}
        title={`${file.origin ? `${file.origin} → ` : ""}${file.path} — Diff laden (Leertaste: ${
          file.staged === "staged" ? "unstagen" : "stagen"
        })`}
        onClick={() => {
          state.diffCollapsed = false;
          void act(
            {
              action: "diff",
              path: file.path,
              staged: file.index !== null,
              ...diffOptions(),
            },
            { quiet: true },
          );
        }}
        onKeyDown={(event) => {
          if (event.key === " ") {
            event.preventDefault();
            toggleStage();
          }
        }}
      >
        <span className="file-name">{name}</span>
        {dir ? <span className="file-dir">{dir}</span> : null}
        {file.origin ? <span className="file-origin">← {file.origin}</span> : null}
      </button>
      {file.add > 0 || file.del > 0 ? (
        <span className="file-stat" title={`${file.add} hinzugefügt, ${file.del} entfernt`}>
          <span className="add">+{file.add}</span>
          <span className="del">−{file.del}</span>
        </span>
      ) : null}
      {file.staged === "partial" ? <span className="badge partial">teilweise</span> : null}
      {conflicted ? (
        <button
          type="button"
          className="mini primary conflict-resolve-action"
          aria-label={`${file.path} auflösen`}
          disabled={locked}
          title="Konflikt öffnen und auflösen"
          onClick={() => openConflict(file.path, conflictResolveKey(file.path))}
        >
          Auflösen
        </button>
      ) : null}
      {conflicted || file.staged !== "staged" ? (
        <button
          type="button"
          className="mini"
          title="Datei stagen"
          onClick={() => void act({ action: "stage", paths })}
        >
          Stage
        </button>
      ) : null}
      {file.staged !== "unstaged" ? (
        <button
          type="button"
          className="mini"
          title="Datei unstagen"
          onClick={() => void act({ action: "unstage", paths })}
        >
          Unstage
        </button>
      ) : null}
      {file.worktree !== null ? (
        <button
          type="button"
          className="mini discard-action"
          aria-label={`${file.path} verwerfen`}
          title="Änderungen im Arbeitsbaum verwerfen (Index bleibt)"
          onClick={() => askDiscard([file.path])}
        >
          Verwerfen
        </button>
      ) : null}
    </div>
  );
}

function FilesPanel({ snapshot }: { snapshot: Snapshot }) {
  const filtered = filterFiles(snapshot.files, state.fileScope, state.fileFilter);
  const scopes: [FileScope, string][] = [
    ["all", `Alle ${snapshot.files.length}`],
    ["staged", "Gestaged"],
    ["open", "Offen"],
  ];

  return (
    <section className="panel files-panel">
      <h2>Dateien ({filtered.length})</h2>
      <input
        type="search"
        className="file-filter"
        placeholder="Datei suchen …"
        value={state.fileFilter}
        onChange={(event) => {
          state.fileFilter = event.target.value;
          requestRender();
        }}
      />
      <div className="scope-toggle" role="group" aria-label="Dateifilter">
        {scopes.map(([scope, label]) => (
          <button
            key={scope}
            type="button"
            className={`mini${state.fileScope === scope ? " primary" : ""}`}
            aria-pressed={state.fileScope === scope}
            onClick={() => {
              state.fileScope = scope;
              requestRender();
            }}
          >
            {label}
          </button>
        ))}
      </div>
      <div className="list file-list" role="listbox" aria-label="Dateien">
        {filtered.map((file) => (
          <FileRow key={file.path} file={file} selected={snapshot.diff?.path === file.path} />
        ))}
        {filtered.length === 0 ? (
          <div className="empty">
            {snapshot.files.length === 0 ? "keine Änderungen" : "keine Dateien im Filter"}
          </div>
        ) : null}
      </div>
    </section>
  );
}

function DiffPanel({ snapshot }: { snapshot: Snapshot }) {
  const diff = snapshot.diff;
  const file = diff ? (snapshot.files.find((entry) => entry.path === diff.path) ?? null) : null;
  const origin = file?.origin ?? null;
  const canSelect =
    file !== null &&
    snapshot.conflict == null &&
    !bisectActive(snapshot) &&
    !state.diffIgnoreWhitespace;
  const stageMode = !canSelect || diff === null
    ? null
    : diff.staged
      ? file.index !== null
        ? "unstage"
        : null
      : file.worktree !== null && file.worktree !== "untracked"
        ? "stage"
        : null;
  return (
    <section className="panel diff-panel">
      <h2>{diff ? `Diff · ${diff.path} (${diff.staged ? "index" : "worktree"})` : "Diff"}</h2>
      {diff && file && file.index !== null && file.worktree !== null ? (
        <div className="row diff-scope">
          <button
            type="button"
            className="mini"
            title={
              diff.staged
                ? "Den noch nicht gestagten Teil im Arbeitsbaum anzeigen"
                : "Den gestagten Teil im Index anzeigen"
            }
            onClick={() => {
              state.diffCollapsed = false;
              void act(
                {
                  action: "diff",
                  path: diff.path,
                  staged: !diff.staged,
                  ...diffOptions(),
                },
                { quiet: true },
              );
            }}
          >
            {diff.staged ? "Arbeitsbaum anzeigen" : "Index anzeigen"}
          </button>
        </div>
      ) : null}
      {state.busy > 0 ? <div className="loading-bar">lade …</div> : null}
      {diff ? (
        <DiffViewer diff={diff} origin={origin} stageMode={stageMode} />
      ) : (
        <div className="empty">Datei anklicken, um den Diff zu laden</div>
      )}
    </section>
  );
}

export function ChangesView() {
  const snapshot = state.snapshot;
  if (!snapshot) {
    return null;
  }
  return (
    <div className="commit-view">
      <CommitForm snapshot={snapshot} />
      <div className="split work">
        <FilesPanel snapshot={snapshot} />
        <DiffPanel snapshot={snapshot} />
      </div>
    </div>
  );
}
