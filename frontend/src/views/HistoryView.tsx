import { useMemo } from "react";
import type { Basis, HistoryEntryDto, Snapshot } from "../api";
import { DiffViewer } from "../features/diff/DiffViewer";
import { bisectActive, bisectLockHint, bisectStartBlocker } from "../features/git/bisect";
import { filterEntries } from "../features/history/search";
import { layoutGraph, type GraphRow } from "../features/history/graph";
import { entryLabel } from "../format";
import {
  act,
  askBisectStart,
  askCherryPick,
  askUndo,
  compareCommits,
  diffOptions,
  openReleasePreview,
  openResetDialog,
  openTagConfirm,
  requestRender,
  setAutoTag,
  setHistoryBasis,
  state,
} from "../state/store";

function GraphCell({ row, lanes }: { row: GraphRow | undefined; lanes: number }) {
  if (!row) {
    return null;
  }
  const cell = 14;
  const height = 32;
  const mid = height / 2;
  const x = (lane: number) => lane * cell + cell / 2;
  const width = Math.max(1, lanes) * cell;
  const laneClass = (lane: number) => `lane-${lane % 6}`;
  return (
    <svg
      className="commit-graph"
      width={width}
      height={height}
      viewBox={`0 0 ${width} ${height}`}
      aria-hidden="true"
    >
      {row.passing.map((lane) => (
        <line
          key={`pass-${lane}`}
          className={`graph-line ${laneClass(lane)}`}
          x1={x(lane)}
          y1="0"
          x2={x(lane)}
          y2={height}
        />
      ))}
      {row.incoming.map((lane) => (
        <g key={`in-${lane}`}>
          <line
            className={`graph-line ${laneClass(lane)}`}
            x1={x(lane)}
            y1="0"
            x2={x(lane)}
            y2={mid}
          />
          {lane !== row.lane ? (
            <line
              className={`graph-line ${laneClass(lane)}`}
              x1={x(lane)}
              y1={mid}
              x2={x(row.lane)}
              y2={mid}
            />
          ) : null}
        </g>
      ))}
      {row.outgoing.map((lane, index) => (
        <g key={`out-${lane}-${index}`}>
          {lane !== row.lane ? (
            <line
              className={`graph-line ${laneClass(lane)}`}
              x1={x(row.lane)}
              y1={mid}
              x2={x(lane)}
              y2={mid}
            />
          ) : null}
          <line
            className={`graph-line ${laneClass(lane)}`}
            x1={x(lane)}
            y1={mid}
            x2={x(lane)}
            y2={height}
          />
        </g>
      ))}
      <circle
        className={`graph-node ${laneClass(row.lane)}`}
        cx={x(row.lane)}
        cy={mid}
        r="3.6"
      />
    </svg>
  );
}

function refLabel(ref: string): string {
  return ref.replace(/^HEAD -> /, "HEAD → ").replace(/^tag: /, "⚑ ");
}

function SeverityIcon({ severity }: { severity: string }) {
  return (
    <svg viewBox="0 0 16 16" aria-hidden="true" className="badge-icon">
      {severity === "info" ? (
        <circle cx="8" cy="8" r="6.5" />
      ) : (
        <path d="M8 1.5 15 14H1Z" stroke="currentColor" strokeWidth="1.5" strokeLinejoin="round" fill="none" />
      )}
      <text
        x="8"
        y={severity === "info" ? "11" : "11.5"}
        textAnchor="middle"
        fontSize="9"
        fontWeight="700"
        fill="currentColor"
      >
        {severity === "info" ? "i" : "!"}
      </text>
    </svg>
  );
}

function Fact({ label, value }: { label: string; value: string }) {
  return (
    <div className="fact">
      <span className="fact-label">{label}</span>
      <span className="fact-value">{value}</span>
    </div>
  );
}

function EntryDetail({ snapshot, entry }: { snapshot: Snapshot; entry: HistoryEntryDto | null }) {
  if (!entry) {
    return (
      <section className="panel">
        <h2>Commit</h2>
        <div className="empty">keinen Commit ausgewählt</div>
      </section>
    );
  }
  const header = entry.kind
    ? `${entry.kind}${entry.scope ? `(${entry.scope})` : ""}: ${entry.summary}`
    : entry.summary;
  const detail = snapshot.commit?.id === entry.id ? snapshot.commit : null;
  const bisecting = bisectActive(snapshot);
  const startBlocker = bisectStartBlocker(snapshot);
  const headShort = snapshot.history.entries[0]?.short_id ?? "HEAD";
  const compareBase = state.compareBase;
  const isBase = compareBase === entry.id;
  const baseEntry = compareBase
    ? snapshot.history.entries.find((candidate) => candidate.id === compareBase) ?? null
    : null;

  return (
    <section className="panel">
      <h2>Commit · {entry.short_id}</h2>
      <div className="commit-header">{header}</div>
      <Fact label="Datum" value={entry.date} />
      <Fact label="Autor" value={entry.author} />
      <div className="row history-commit-actions">
        <button
          type="button"
          disabled={snapshot.conflict != null || bisecting || state.busy > 0}
          title={bisectLockHint(
            snapshot.conflict
              ? "Konflikt lösen oder abbrechen"
              : "Diesen Commit als neuen Commit auf HEAD anwenden",
            bisecting,
          )}
          onClick={() => askCherryPick(entry.id, entry.short_id)}
        >
          Auf HEAD anwenden
        </button>
        <button
          type="button"
          disabled={startBlocker !== null || state.busy > 0}
          title={startBlocker ?? `Diesen Commit als gut testen — HEAD (${headShort}) gilt als schlecht`}
          onClick={() => askBisectStart(entry)}
        >
          Diesen Commit als gut testen
        </button>
        <button
          type="button"
          className={isBase ? "primary" : ""}
          title={
            isBase
              ? "Dieser Commit ist als Vergleichsbasis markiert"
              : "Diesen Commit als Basis für einen Vergleich merken"
          }
          onClick={() => {
            state.compareBase = entry.id;
            requestRender();
          }}
        >
          {isBase ? "Basis ✓" : "Als Basis"}
        </button>
        {compareBase && !isBase ? (
          <button
            type="button"
            title={`${baseEntry?.short_id ?? compareBase} mit ${entry.short_id} vergleichen`}
            onClick={() => compareCommits(compareBase, entry.id)}
          >
            Mit Basis vergleichen
          </button>
        ) : null}
      </div>
      {entry.mark ? (
        <div className="mark">
          <span className={`chip sev-${entry.mark.severity}`}>{entry.mark.severity}</span>
          {entry.mark.issues.map((issue, index) => (
            <div key={index} className={`sev-${issue.severity} mono`}>
              {issue.field}: {issue.message}
            </div>
          ))}
        </div>
      ) : null}
      {detail ? (
        <>
          {detail.body.trim() ? <pre className="commit-body">{detail.body}</pre> : null}
          {detail.merge ? <div className="notice">Merge-Commit — kein Diff</div> : null}
          <div className="list commit-files" role="listbox" aria-label="Dateien des Commits">
            {detail.files.map((file) => {
              const selected = detail.diff?.path === file.path;
              return (
                <button
                  key={file.path}
                  type="button"
                  className={`list-row${selected ? " selected" : ""}`}
                  role="option"
                  aria-selected={selected}
                  title={`Diff laden: ${file.origin ? `${file.origin} → ` : ""}${file.path}`}
                  onClick={() => {
                    state.diffCollapsed = false;
                    void act(
                      {
                        action: "history_diff",
                        id: detail.id,
                        path: file.path,
                        ...diffOptions(),
                      },
                      { quiet: true },
                    );
                  }}
                >
                  <span className="grow mono">
                    {file.origin ? `${file.origin} → ${file.path}` : file.path}
                  </span>
                  <span className="file-stat" title={`${file.add} hinzugefügt, ${file.del} entfernt`}>
                    <span className="add">+{file.add}</span>
                    <span className="del">−{file.del}</span>
                  </span>
                </button>
              );
            })}
            {detail.files.length === 0 ? <div className="empty">keine Dateien</div> : null}
          </div>
          {detail.diff ? (
            <div className="diff-panel commit-diff">
              <h2>Diff · {detail.diff.path}</h2>
              {state.busy > 0 ? <div className="loading-bar">lade …</div> : null}
              <DiffViewer
                diff={detail.diff}
                origin={detail.files.find((file) => file.path === detail.diff?.path)?.origin ?? null}
              />
            </div>
          ) : null}
        </>
      ) : null}
    </section>
  );
}

function normalizeTagVersion(raw: string): string {
  const trimmed = raw.trim();
  const match = trimmed.match(/^v?(\d+)\.(\d+)\.(\d+)$/);
  return match ? `v${match[1]}.${match[2]}.${match[3]}` : trimmed;
}

function TagSection({ snapshot }: { snapshot: Snapshot }) {
  const suggestion = snapshot.tag_suggestion;
  if (!suggestion) {
    return null;
  }
  const suggested = `v${suggestion.next}`;
  const prefix = suggestion.prefix ?? "";
  const draftKey = `${snapshot.repo?.path ?? ""}|${suggested}`;
  const draft = state.tagDraftFor === draftKey ? state.tagDraft : suggested;
  const version = normalizeTagVersion(draft) || suggested;
  const versionOk = /^v\d+\.\d+\.\d+$/.test(version);
  const tag = versionOk ? `${prefix}${version}` : version;
  const current = suggestion.current ? `${prefix}v${suggestion.current}` : "kein Tag";
  const headline =
    suggestion.bump === "none"
      ? `${current} — keine neuen Release-Commits`
      : `${current} → ${tag} (${suggestion.bump})`;
  const disabled =
    draft.trim() === "" || !versionOk || (suggestion.exists && version === suggested);

  return (
    <div className="release-tags">
      <div className="row">
        <span className="hint">{headline}</span>
      </div>
      <div className="row">
        <input
          type="text"
          className="tag-input"
          aria-label="Tag-Name (Version)"
          placeholder={suggested}
          value={draft}
          title="SemVer mit oder ohne v — z. B. v1.2.3"
          onInput={(event) => {
            state.tagDraftFor = draftKey;
            state.tagDraft = event.currentTarget.value;
            requestRender();
          }}
        />
        <button
          type="button"
          disabled={disabled}
          onClick={() => openTagConfirm(version, tag)}
        >
          Tag {tag} setzen
        </button>
      </div>
      <label className="row tag-auto">
        <input
          type="checkbox"
          checked={state.autoTag}
          onChange={(event) => setAutoTag(event.currentTarget.checked)}
        />
        <span>Automatisch nach Commit taggen</span>
        <span className="hint">
          {suggestion.on_default_branch
            ? "nur lokal, nur bump-würdige Commits"
            : "nur auf dem Standard-Branch — hier nur manuell"}
        </span>
      </label>
      {snapshot.created_tag ? (
        <div className="hint">
          Tag {snapshot.created_tag} lokal gesetzt — veröffentlichen mit{" "}
          <code>git push origin {snapshot.created_tag}</code>
        </div>
      ) : null}
    </div>
  );
}

function ReleaseCard({ snapshot }: { snapshot: Snapshot }) {
  const plan = snapshot.plan;
  const bases: [Basis, string][] = [
    ["auto", "auto"],
    ["tag", "seit Tag"],
    ["branch", "Branch"],
    ["recent", "letzte 20"],
  ];
  const active = plan?.basis?.kind ?? null;
  const label = plan?.label ? ` · ${plan.label}` : "";

  return (
    <section className="panel release-card">
      <div className="card-head">
        <h2>Release-Notes{label}</h2>
        <button
          type="button"
          className="mini"
          aria-expanded={state.releaseOpen}
          onClick={() => {
            state.releaseOpen = !state.releaseOpen;
            requestRender();
          }}
        >
          {state.releaseOpen ? "einklappen" : "aufklappen"}
        </button>
      </div>
      {state.releaseOpen ? (
        <>
          <div className="row">
            {bases.map(([basis, basisLabel]) => (
              <button
                key={basis}
                type="button"
                className={`mini${basis === active ? " primary" : ""}`}
                onClick={() => setHistoryBasis(basis)}
              >
                {basisLabel}
              </button>
            ))}
            <span className="grow" />
            <button type="button" onClick={openReleasePreview}>
              Vorschau…
            </button>
          </div>
          {plan ? (
            <div className="release-body">
              <div className="hint">{plan.headline}</div>
              <pre>{plan.lines.join("\n")}</pre>
            </div>
          ) : (
            <div className="empty">keine Release-Notes</div>
          )}
          <TagSection snapshot={snapshot} />
        </>
      ) : null}
    </section>
  );
}

function ReflogPanel({ snapshot }: { snapshot: Snapshot }) {
  const entries = snapshot.reflog ?? [];
  const bisecting = bisectActive(snapshot);
  const disabled = snapshot.conflict != null || bisecting || state.busy > 0;
  return (
    <section className="panel">
      <h2>Reflog</h2>
      <div className="list reflog-list" aria-label="Reflog">
        {entries.map((entry) => (
          <div key={entry.id} className="reflog-row">
            <span className="mono reflog-id" title={entry.id}>
              {entry.short_id}
            </span>
            {entry.action ? <span className="badge">{entry.action}</span> : null}
            <span className="grow mono reflog-summary" title={entry.summary}>
              {entry.summary}
            </span>
            <button
              type="button"
              className="mini"
              disabled={disabled}
              title={bisectLockHint("Branch auf diesen Stand zurücksetzen", bisecting)}
              onClick={() => openResetDialog(entry)}
            >
              hierher
            </button>
          </div>
        ))}
        {entries.length === 0 ? <div className="empty">kein Reflog</div> : null}
      </div>
    </section>
  );
}

export function HistoryView() {
  const snapshot = state.snapshot;
  const entries = snapshot?.history.entries ?? [];
  // Selection, compare marking and other snapshot-only changes keep the same
  // commit ids; only a real history change should redo graph/layout work.
  const historyKey = entries.map((entry) => entry.id).join("|");
  const query = state.historyQuery;
  const filtered = useMemo(() => filterEntries(entries, query), [historyKey, query]);
  const layout = useMemo(() => layoutGraph(entries), [historyKey]);
  const graphById = useMemo(
    () => new Map(entries.map((entry, index) => [entry.id, layout.rows[index]])),
    [historyKey, layout],
  );
  if (!snapshot) {
    return null;
  }
  const selected =
    snapshot.history.entries.find((entry) => entry.id === snapshot.history.selected) ?? null;
  const compareBaseEntry = state.compareBase
    ? snapshot.history.entries.find((entry) => entry.id === state.compareBase) ?? null
    : null;
  const bisecting = bisectActive(snapshot);

  return (
    <div className="history-view">
      <div className="split history-split">
        <section className="panel">
          <h2>
            History ({filtered.length} von {snapshot.history.total})
          </h2>
          <div className="row history-actions">
            <button
              type="button"
              disabled={snapshot.conflict != null || bisecting || state.busy > 0}
              title={bisectLockHint(
                snapshot.conflict
                  ? "Konflikt lösen oder abbrechen"
                  : "Letzten Commit weich zurücknehmen (reset --soft HEAD~1)",
                bisecting,
              )}
              onClick={askUndo}
            >
              Letzten Commit rückgängig
            </button>
            {state.compareBase ? (
              <span className="compare-bar">
                <span className="hint">
                  Basis: {compareBaseEntry?.short_id ?? state.compareBase} — zweiten Commit
                  auswählen
                </span>
                <button
                  type="button"
                  className="mini"
                  title="Aktuellen Vergleich öffnen"
                  onClick={() => {
                    state.view = "compare";
                    requestRender();
                  }}
                >
                  Vergleich öffnen
                </button>
                <button
                  type="button"
                  className="mini"
                  title="Basis-Auswahl verwerfen"
                  onClick={() => {
                    state.compareBase = null;
                    requestRender();
                  }}
                >
                  Auswahl lösen
                </button>
              </span>
            ) : null}
          </div>
          <input
            type="search"
            className="history-search"
            placeholder="Commits durchsuchen …"
            value={state.historyQuery}
            onChange={(event) => {
              state.historyQuery = event.target.value;
              requestRender();
            }}
          />
          <div className="list history-list" role="listbox" aria-label="Commits">
            {filtered.map((entry) => {
              const severity = entry.mark ? entry.mark.severity : "info";
              const isSelected = snapshot.history.selected === entry.id;
              const refs = entry.refs ?? [];
              return (
                <button
                  key={entry.id}
                  type="button"
                  className={`list-row history-row${isSelected ? " selected" : ""}`}
                  role="option"
                  aria-selected={isSelected}
                  aria-label={
                    entry.mark
                      ? `Meldung: ${entry.mark.severity} — ${entryLabel(entry)}`
                      : entryLabel(entry)
                  }
                  onClick={() => {
                    state.diffCollapsed = false;
                    if (state.snapshot) {
                      state.snapshot = {
                        ...state.snapshot,
                        history: { ...state.snapshot.history, selected: entry.id },
                      };
                      requestRender();
                    }
                    void act({ action: "history_select", id: entry.id }, { quiet: true });
                  }}
                >
                  <GraphCell row={graphById.get(entry.id)} lanes={layout.lanes} />
                  {entry.mark ? (
                    <span
                      className={`badge sev-${severity}`}
                      title={`Meldung: ${entry.mark.severity}`}
                    >
                      <SeverityIcon severity={severity} />
                      <span className="sr-only">{entry.mark.severity}</span>
                    </span>
                  ) : (
                    <span className="muted">—</span>
                  )}
                  {refs.length > 0 ? (
                    <span className="history-refs" title={refs.join(", ")}>
                      {refs.slice(0, 2).map((ref) => (
                        <span
                          key={ref}
                          className={`badge history-ref${ref.startsWith("HEAD") ? " accent" : ""}`}
                        >
                          {refLabel(ref)}
                        </span>
                      ))}
                      {refs.length > 2 ? (
                        <span className="badge history-ref">+{refs.length - 2}</span>
                      ) : null}
                    </span>
                  ) : null}
                  <span className="grow">{entryLabel(entry)}</span>
                  <span className="muted">{entry.date}</span>
                </button>
              );
            })}
            {filtered.length === 0 ? (
              <div className="empty">
                {snapshot.history.entries.length === 0
                  ? "keine Commits"
                  : "keine Commits im Filter"}
              </div>
            ) : null}
          </div>
        </section>
        <div className="history-side">
          <EntryDetail snapshot={snapshot} entry={selected} />
          <ReflogPanel snapshot={snapshot} />
          <ReleaseCard snapshot={snapshot} />
        </div>
      </div>
    </div>
  );
}
