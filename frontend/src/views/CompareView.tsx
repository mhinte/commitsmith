import { DiffViewer } from "../features/diff/DiffViewer";
import { act, diffOptions, requestRender, state } from "../state/store";

export function CompareView() {
  const snapshot = state.snapshot;
  if (!snapshot) {
    return null;
  }
  const compare = snapshot.compare ?? null;

  if (!compare) {
    return (
      <div className="compare-view">
        <section className="panel">
          <h2>Vergleich</h2>
          <div className="empty">
            Im Verlauf einen Commit als Basis markieren und dann einen zweiten Commit mit
            „Mit Basis vergleichen“ öffnen.
          </div>
          <div className="row">
            <button
              type="button"
              onClick={() => {
                state.view = "history";
                requestRender();
              }}
            >
              Zum Verlauf
            </button>
          </div>
        </section>
      </div>
    );
  }

  const swap = () => {
    void act(
      { action: "compare", base: compare.target_id, target: compare.base_id },
      { quiet: true },
    );
  };

  return (
    <div className="compare-view">
      <div className="split branches-split">
        <section className="panel">
          <div className="card-head">
            <h2>Vergleich</h2>
            <button
              type="button"
              className="mini"
              title="Basis und Ziel tauschen"
              onClick={swap}
            >
              ⇄ Tauschen
            </button>
          </div>
          <div className="compare-range" title={`${compare.base_id} → ${compare.target_id}`}>
            <span className="badge accent" title={compare.base_id}>
              Basis {compare.base_short}
            </span>
            <span className="muted">→</span>
            <span className="badge" title={compare.target_id}>
              Ziel {compare.target_short}
            </span>
          </div>
          <div className="list compare-files" role="listbox" aria-label="Geänderte Dateien">
            {compare.files.map((file) => {
              const selected = compare.diff?.path === file.path;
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
                        action: "compare",
                        base: compare.base_id,
                        target: compare.target_id,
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
            {compare.files.length === 0 ? (
              <div className="empty">keine Unterschiede zwischen den Commits</div>
            ) : null}
          </div>
        </section>
        <div className="branches-side">
          <section className="panel">
            <h2>Diff</h2>
            {compare.diff ? (
              <>
                <div className="hint">{compare.diff.path}</div>
                <DiffViewer
                  diff={compare.diff}
                  origin={
                    compare.files.find((file) => file.path === compare.diff?.path)?.origin ?? null
                  }
                />
              </>
            ) : (
              <div className="empty">Datei auswählen, um den Diff zu laden.</div>
            )}
          </section>
        </div>
      </div>
    </div>
  );
}
