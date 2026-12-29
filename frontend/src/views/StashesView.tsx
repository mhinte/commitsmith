import type { Snapshot, StashDto } from "../api";
import { DiffViewer } from "../features/diff/DiffViewer";
import { bisectActive, bisectLockHint } from "../features/git/bisect";
import { stashPushEnabled } from "../features/git/helpers";
import { act, askStashDrop, diffOptions, pushStash, requestRender, setStashMessage, setStashUntracked, state } from "../state/store";

function StashRow({
  stash,
  selected,
  onSelect,
}: {
  stash: StashDto;
  selected: boolean;
  onSelect: (index: number) => void;
}) {
  return (
    <button
      type="button"
      className={`list-row${selected ? " selected" : ""}`}
      role="option"
      aria-selected={selected}
      title={`stash@${`{${stash.index}}`} anzeigen`}
      onClick={() => onSelect(stash.index)}
    >
      <span className="badge mono">stash@{`{${stash.index}}`}</span>
      <span className="grow mono stash-message">{stash.message || "(ohne Nachricht)"}</span>
    </button>
  );
}

function StashDetail({ snapshot }: { snapshot: Snapshot }) {
  const detail = snapshot.stash_detail ?? null;
  const conflict = snapshot.conflict != null;
  const busy = state.busy > 0;
  const bisecting = bisectActive(snapshot);
  if (!detail) {
    return (
      <section className="panel">
        <h2>Stash-Inhalt</h2>
        <div className="empty">Link einen Stash auswählen, um Dateien und Diffs zu sehen.</div>
      </section>
    );
  }

  return (
    <section className="panel">
      <div className="card-head">
        <h2>stash@{`{${detail.index}}`}</h2>
        <span className="row">
          <button
            type="button"
            className="mini"
            disabled={conflict || busy || bisecting}
            title={bisectLockHint("Stash anwenden — der Eintrag bleibt", bisecting)}
            onClick={() => void act({ action: "stash_apply", index: detail.index })}
          >
            Anwenden
          </button>
          <button
            type="button"
            className="mini"
            disabled={conflict || busy || bisecting}
            title={bisectLockHint("Stash anwenden und den Eintrag entfernen", bisecting)}
            onClick={() => void act({ action: "stash_pop", index: detail.index })}
          >
            Pop
          </button>
          <button
            type="button"
            className="mini discard-action"
            disabled={busy}
            title="Stash-Eintrag verwerfen"
            onClick={() => {
              const stash = snapshot.stashes.find((entry) => entry.id === detail.id);
              if (stash) {
                askStashDrop(stash);
              }
            }}
          >
            Verwerfen
          </button>
        </span>
      </div>
      <div className="hint">{detail.message || "(ohne Nachricht)"}</div>
      <div className="list stash-file-list" role="listbox" aria-label="Dateien im Stash">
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
                    action: "stash_show",
                    index: detail.index,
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
          <DiffViewer
            diff={detail.diff}
            origin={detail.files.find((file) => file.path === detail.diff?.path)?.origin ?? null}
          />
        </div>
      ) : (
        <div className="hint">Datei auswählen, um den Diff zu laden.</div>
      )}
    </section>
  );
}

export function StashesView() {
  const snapshot = state.snapshot;
  if (!snapshot) {
    return null;
  }
  const stashes = snapshot.stashes ?? [];
  const detail = snapshot.stash_detail ?? null;
  const conflict = snapshot.conflict != null;
  const busy = state.busy > 0;
  const bisecting = bisectActive(snapshot);
  const canPush = stashPushEnabled(snapshot.files.length, conflict, busy, bisecting);
  const hint = conflict
    ? "Konflikt aktiv — Stash anwenden/pop ist gesperrt"
    : bisecting
      ? "Bisect aktiv — Stash anwenden/pop ist gesperrt"
      : snapshot.files.length === 0
        ? "keine Änderungen zum Stashen"
        : "";

  return (
    <div className="stashes-view">
      <div className="split branches-split">
        <section className="panel">
          <h2>Stashes ({stashes.length})</h2>
          <div className="stash-form">
            <input
              type="text"
              name="stash-message-new"
              aria-label="Stash-Nachricht"
              placeholder="Nachricht (optional) …"
              value={state.stashMessage}
              onChange={(event) => {
                setStashMessage(event.target.value);
                requestRender();
              }}
            />
          </div>
          <div className="row stash-controls">
            <label className="row stash-untracked">
              <input
                type="checkbox"
                name="stash-untracked-new"
                checked={state.stashUntracked}
                onChange={(event) => setStashUntracked(event.target.checked)}
              />
              <span>unversionierte einschließen</span>
            </label>
            <span className="grow" />
            <button
              type="button"
              className="primary"
              disabled={!canPush}
              title={bisectLockHint(hint || "Änderungen in den Stash legen", bisecting)}
              onClick={pushStash}
            >
              Stashen
            </button>
          </div>
          {hint ? <div className="hint">{hint}</div> : null}
          <div className="list stash-list" role="listbox" aria-label="Stashes">
            {stashes.map((stash) => (
              <StashRow
                key={stash.id}
                stash={stash}
                selected={detail?.id === stash.id}
                onSelect={(index) => {
                  void act({ action: "stash_show", index }, { quiet: true });
                }}
              />
            ))}
            {stashes.length === 0 ? <div className="empty">keine Stashes</div> : null}
          </div>
        </section>
        <div className="branches-side">
          <StashDetail snapshot={snapshot} />
        </div>
      </div>
    </div>
  );
}
