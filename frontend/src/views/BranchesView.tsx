import type { BranchDto, Snapshot } from "../api";
import { bisectActive, bisectLockHint } from "../features/git/bisect";
import { stashPushEnabled } from "../features/git/helpers";
import { integrationEnabled, operationLabel } from "../features/git/operation";
import { entryLabel, syncBadge } from "../format";
import {
  act,
  askRemotePush,
  askStashDrop,
  cancelRebasePlan,
  openBranchPreview,
  openBranchWizard,
  openRebasePlan,
  pushStash,
  remoteFetch,
  remotePull,
  requestRender,
  setRebaseAction,
  setRebaseMessage,
  setStashMessage,
  setStashUntracked,
  startInteractiveRebase,
  state,
} from "../state/store";

function Fact({ label, value }: { label: string; value: string }) {
  return (
    <div className="fact">
      <span className="fact-label">{label}</span>
      <span className="fact-value">{value}</span>
    </div>
  );
}

function BranchRow({
  branch,
  selected,
  onSelect,
}: {
  branch: BranchDto;
  selected: boolean;
  onSelect: (name: string) => void;
}) {
  const sync = syncBadge(branch);
  return (
    <button
      type="button"
      className={`list-row${selected ? " selected" : ""}`}
      role="option"
      aria-selected={selected}
      title={branch.head ? "aktueller Branch" : `${branch.name} auswählen`}
      onClick={() => onSelect(branch.name)}
    >
      <span className={branch.head ? "badge accent" : "badge"}>{branch.head ? "●" : " "}</span>
      <span className="grow">{branch.name}</span>
      {branch.remote ? <span className="badge">remote</span> : null}
      {sync ? <span className="badge">{sync}</span> : null}
    </button>
  );
}

function Details({ snapshot, selected }: { snapshot: Snapshot; selected: BranchDto | null }) {
  if (!selected) {
    return (
      <section className="panel">
        <h2>Details</h2>
        <div className="empty">keinen Branch ausgewählt</div>
      </section>
    );
  }
  const sync = syncBadge(selected);
  const verify = state.remoteBusy || state.remotePush !== null;
  const branchAction = selected.head && !verify;
  const current =
    snapshot.repo?.branch ?? snapshot.branches.find((branch) => branch.head)?.name ?? "HEAD";
  const operation = snapshot.operation ?? null;
  const bisecting = bisectActive(snapshot);
  const integrate = integrationEnabled(operation, snapshot.conflict, state.busy > 0) && !bisecting;
  const integrateHint = bisecting
    ? "Bisect aktiv — erst beenden"
    : operation
      ? `${operationLabel(operation)} — erst fortsetzen oder abbrechen`
      : snapshot.conflict
        ? "Konflikt aktiv — erst auflösen"
        : null;
  const remoteTitle = (action: string) =>
    selected.head
      ? `aktuellen Branch ${action}`
      : `${action} wirkt nur auf den ausgecheckten Branch`;

  return (
    <section className="panel">
      <h2>Details · {selected.name}</h2>
      <Fact label="Kopf" value={selected.head ? "ja" : "nein"} />
      <Fact label="Remote" value={selected.remote ? "ja" : "nein"} />
      <Fact label="Upstream" value={selected.upstream ?? "—"} />
      <Fact label="Sync" value={sync ?? "—"} />

      <h2 className="subhead">Remote</h2>
      <div className="hint">
        {selected.upstream
          ? `Upstream: ${selected.upstream}${sync ? ` · ${sync}` : ""}`
          : "kein Upstream — Push legt origin als Upstream an"}
      </div>
      <div className="row branch-actions">
        <button
          type="button"
          disabled={verify}
          title="Remote-Stände holen und Verweise aufräumen (git fetch --prune)"
          onClick={() => void remoteFetch()}
        >
          Fetch
        </button>
        <button
          type="button"
          disabled={!branchAction}
          title={
            selected.head ? "aktuellen Branch fast-forwarden (git pull --ff-only)" : remoteTitle("Pull")
          }
          onClick={() => void remotePull()}
        >
          Pull
        </button>
        <button
          type="button"
          disabled={!branchAction}
          title={
            selected.head
              ? `aktuellen Branch pushen (${selected.upstream ?? "origin"}, kein Force)`
              : remoteTitle("Push")
          }
          onClick={askRemotePush}
        >
          Push
        </button>
        {state.remoteBusy ? (
          <span className="hint" role="status">
            läuft …
          </span>
        ) : null}
      </div>

      {selected.head && snapshot.history.entries.length > 0 ? (
        <>
          <h2 className="subhead">Letzte Commits</h2>
          <div className="list">
            {snapshot.history.entries.slice(0, 5).map((entry) => (
              <div key={entry.id} className="fact-value mono">
                {entryLabel(entry)}
              </div>
            ))}
          </div>
        </>
      ) : null}

      <div className="row branch-actions">
        <button
          type="button"
          className={selected.head ? "" : "primary"}
          disabled={selected.head || bisecting}
          title={
            selected.head ? "aktueller Branch" : bisectLockHint(`zu ${selected.name} wechseln`, bisecting)
          }
          onClick={() => void act({ action: "checkout", name: selected.name })}
        >
          {selected.head ? "ausgecheckt" : "Wechseln"}
        </button>
      </div>

      {!selected.head ? (
        <>
          <h2 className="subhead">Integration</h2>
          <div className="row branch-actions">
            <button
              type="button"
              disabled={!integrate}
              title={bisectLockHint(
                `${selected.name} in den aktuellen Branch (${current}) mergen — mit Vorschau`,
                bisecting,
              )}
              onClick={() => openBranchPreview("merge", selected.name)}
            >
              Merge in {current}
            </button>
            <button
              type="button"
              disabled={!integrate}
              title={bisectLockHint(
                `aktuellen Branch (${current}) auf ${selected.name} rebasen — mit Vorschau`,
                bisecting,
              )}
              onClick={() => openBranchPreview("rebase", selected.name)}
            >
              Rebase auf {selected.name}
            </button>
            <button
              type="button"
              disabled={!integrate}
              title={bisectLockHint(
                `Commits beim Rebase auf ${selected.name} einzeln wählen: pick, reword, squash oder drop`,
                bisecting,
              )}
              onClick={() => openRebasePlan(selected.name)}
            >
              Interaktiv…
            </button>
          </div>
          {integrateHint ? <div className="hint">{integrateHint}</div> : null}
        </>
      ) : null}
    </section>
  );
}

function StashCard({ snapshot }: { snapshot: Snapshot }) {
  const stashes = snapshot.stashes ?? [];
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
    <section className="panel">
      <h2>Stash ({stashes.length})</h2>
      <div className="stash-form">
        <input
          type="text"
          name="stash-message"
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
            name="stash-untracked"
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
      <div className="list stash-list" aria-label="Stashes">
        {stashes.map((stash) => (
          <div key={stash.index} className="stash-row">
            <span className="badge mono">stash@{`{${stash.index}}`}</span>
            <span className="grow mono stash-message" title={stash.message}>
              {stash.message || "(ohne Nachricht)"}
            </span>
            <button
              type="button"
              className="mini"
              disabled={conflict || busy || bisecting}
              title={bisectLockHint("Stash anwenden — der Eintrag bleibt", bisecting)}
              onClick={() => void act({ action: "stash_apply", index: stash.index })}
            >
              Anwenden
            </button>
            <button
              type="button"
              className="mini"
              disabled={conflict || busy || bisecting}
              title={bisectLockHint("Stash anwenden und den Eintrag entfernen", bisecting)}
              onClick={() => void act({ action: "stash_pop", index: stash.index })}
            >
              Pop
            </button>
            <button
              type="button"
              className="mini discard-action"
              disabled={busy}
              title="Stash-Eintrag verwerfen"
              onClick={() => askStashDrop(stash)}
            >
              Verwerfen
            </button>
          </div>
        ))}
        {stashes.length === 0 ? <div className="empty">keine Stashes</div> : null}
      </div>
    </section>
  );
}

function RebasePlanPanel({ snapshot }: { snapshot: Snapshot }) {
  const plan = snapshot.rebase_plan;
  if (!plan || state.rebasePlanClosed) {
    return null;
  }
  const editOf = (id: string) => state.rebaseEdits[id] ?? { action: "pick", message: "" };
  const canSquash = (index: number) =>
    plan.commits.slice(0, index).some((commit) => editOf(commit.id).action !== "drop");
  return (
    <section className="panel rebase-plan" aria-label="Interaktiver Rebase">
      <h2>Interaktiver Rebase auf {plan.onto}</h2>
      <div className="hint">
        Commits werden von alt nach neu abgearbeitet. Konflikte landen wie gewohnt im
        Operationsbanner; nichts wird automatisch committet oder fortgesetzt.
      </div>
      <div className="rebase-list">
        {plan.commits.map((commit, index) => {
          const edit = editOf(commit.id);
          return (
            <div className="rebase-row" key={commit.id}>
              <span className="badge mono">{commit.short_id}</span>
              <span className="grow">{commit.summary}</span>
              <select
                aria-label={`Aktion für ${commit.short_id}`}
                value={edit.action}
                onChange={(event) => setRebaseAction(commit.id, event.target.value)}
              >
                <option value="pick">pick</option>
                <option value="reword">reword</option>
                <option value="squash" disabled={!canSquash(index)}>
                  squash
                </option>
                <option value="drop">drop</option>
              </select>
              {edit.action === "reword" || edit.action === "squash" ? (
                <input
                  type="text"
                  className="rebase-message"
                  aria-label={`Nachricht für ${commit.short_id}`}
                  placeholder={
                    edit.action === "reword" ? "Neue Commit-Nachricht …" : "Nachricht (leer = erste behalten)"
                  }
                  value={edit.message}
                  onChange={(event) => setRebaseMessage(commit.id, event.target.value)}
                />
              ) : null}
            </div>
          );
        })}
      </div>
      <div className="row">
        <span className="hint grow">
          {plan.commits.filter((commit) => editOf(commit.id).action === "drop").length} drop ·{" "}
          {plan.commits.filter((commit) => editOf(commit.id).action === "squash").length} squash
        </span>
        <button type="button" onClick={cancelRebasePlan} title="Plan schließen, nichts ändern">
          Abbrechen
        </button>
        <button
          type="button"
          className="primary"
          disabled={state.busy > 0}
          title="Interaktiven Rebase mit dieser Liste starten"
          onClick={startInteractiveRebase}
        >
          Rebase starten
        </button>
      </div>
    </section>
  );
}

export function BranchesView() {
  const snapshot = state.snapshot;
  if (!snapshot) {
    return null;
  }
  const head = snapshot.branches.find((branch) => branch.head) ?? null;
  const selected =
    snapshot.branches.find((branch) => branch.name === state.selectedBranch) ??
    head ??
    snapshot.branches[0] ??
    null;
  const local = snapshot.branches.filter((branch) => !branch.remote);
  const remote = snapshot.branches.filter((branch) => branch.remote);
  const bisecting = bisectActive(snapshot);

  const select = (name: string) => {
    state.selectedBranch = name;
    requestRender();
  };

  return (
    <div className="branches-view">
      <RebasePlanPanel snapshot={snapshot} />
      <div className="split branches-split">
        <section className="panel">
          <h2>Branches</h2>
          <div className="list branch-list" role="listbox" aria-label="Branches">
            {local.map((branch) => (
              <BranchRow
                key={branch.name}
                branch={branch}
                selected={selected?.name === branch.name}
                onSelect={select}
              />
            ))}
            {remote.length > 0 ? (
              <>
                <h2 className="subhead group-head">remote</h2>
                {remote.map((branch) => (
                  <BranchRow
                    key={branch.name}
                    branch={branch}
                    selected={selected?.name === branch.name}
                    onSelect={select}
                  />
                ))}
              </>
            ) : null}
            {snapshot.branches.length === 0 ? <div className="empty">keine Branches</div> : null}
          </div>
          <div className="row create-row">
            <button
              type="button"
              className="primary"
              disabled={bisecting}
              title={bisectLockHint("Branch aus Typ, Ticket und Beschreibung anlegen", bisecting)}
              onClick={openBranchWizard}
            >
              Neuer Branch…
            </button>
          </div>
        </section>
        <div className="branches-side">
          <Details snapshot={snapshot} selected={selected} />
          <StashCard snapshot={snapshot} />
        </div>
      </div>
    </div>
  );
}
