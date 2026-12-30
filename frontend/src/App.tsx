import { useEffect, useReducer, useRef, useState } from "react";
import type { Snapshot } from "./api";
import { legacySurfaceVisible, renderLegacy } from "./legacy";
import { openPicker } from "./features/browser/picker";
import { discardablePaths } from "./features/files/fileList";
import { bisectActive } from "./features/git/bisect";
import { repositoryOptions, selectedRepoValue } from "./features/shell/repoSelection";
import { installTooltips } from "./features/shell/tooltip";
import { versionLabel } from "./format";
import { ChangesView } from "./views/ChangesView";
import { HistoryView } from "./views/HistoryView";
import { CompareView } from "./views/CompareView";
import { StashesView } from "./views/StashesView";
import { SettingsView } from "./views/SettingsView";
import {
  act,
  askAmend,
  askDiscard,
  askRemotePush,
  boot,
  cancelAmend,
  openBranchPreview,
  openBranchWizard,
  openCommitPreview,
  openRebasePlan,
  openRepo,
  openSettings,
  openTokenDialog,
  remoteFetch,
  remotePull,
  requestRender,
  setRerender,
  setTheme,
  state,
  type View,
} from "./state/store";
import { startLive } from "./features/live";

const VIEWS: { view: View; label: string; icon: string; tip: string }[] = [
  {
    view: "overview",
    label: "Übersicht",
    icon: "◈",
    tip: "Status des Repositorys und Schnellzugriffe",
  },
  {
    view: "commit",
    label: "Änderungen",
    icon: "✎",
    tip: "Arbeitsbaum, Staging und Commit",
  },
  {
    view: "history",
    label: "Verlauf",
    icon: "◷",
    tip: "Commits, Release-Notes und Bisect",
  },
  {
    view: "compare",
    label: "Vergleich",
    icon: "⇄",
    tip: "Zwei Commits vergleichen",
  },
  {
    view: "stashes",
    label: "Stashes",
    icon: "⌸",
    tip: "Stashes ansehen, anwenden und verwalten",
  },
  {
    view: "settings",
    label: "Einstellungen",
    icon: "⚙",
    tip: "Konfiguration, Repositories und Git-Identität",
  },
];

function BrandMark() {
  return (
    <span className="hub-mark" aria-hidden="true">
      <svg viewBox="0 0 64 64" width="22" height="22" focusable="false">
        <path
          d="M14 45 H22 a8 8 0 0 0 8 -8 V33 a8 8 0 0 1 8 -8 H38"
          fill="none"
          stroke="var(--accent)"
          strokeWidth="4.5"
          strokeLinecap="round"
          strokeLinejoin="round"
        />
        <circle cx="14" cy="45" r="6.5" fill="none" stroke="var(--accent)" strokeWidth="3.6" />
        <circle cx="43" cy="24" r="7" fill="var(--accent)" />
      </svg>
    </span>
  );
}

function openView(view: View): void {
  state.menu = null;
  if (view === "settings") {
    openSettings();
    return;
  }
  state.view = view;
  requestRender();
}

function selectRepo(path: string): void {
  if (!path) {
    return;
  }
  state.chosenRepo = path;
  requestRender();
  void openRepo(path);
}

/**
 * Text for a visible tooltip. The native title is kept as a fallback, while
 * the CSS pseudo element makes the explanation readable on hover and focus.
 */
function TipButton(props: {
  label: string;
  tip: string;
  icon?: string;
  onClick: () => void;
  disabled?: boolean;
  primary?: boolean;
  ariaLabel?: string;
}) {
  return (
    <button
      type="button"
      className={`hub-btn${props.primary ? " primary" : ""}`}
      onClick={props.onClick}
      disabled={props.disabled}
      aria-label={props.ariaLabel ?? `${props.label} — ${props.tip}`}
      data-tip={props.tip}
    >
      {props.icon ? <span aria-hidden="true">{props.icon}</span> : null}
      {props.label}
    </button>
  );
}

function TopBar() {
  const snapshot = state.snapshot;
  const repos = state.repos ?? [];
  const openRepoInfo = snapshot?.repo ?? null;
  const selected = selectedRepoValue(repos, openRepoInfo?.path ?? null, state.chosenRepo);

  const options = repositoryOptions(repos, openRepoInfo);

  const nextTheme =
    state.themeMode === "system" ? "light" : state.themeMode === "light" ? "dark" : "system";
  const themeLabel = nextTheme === "light" ? "Hell" : nextTheme === "dark" ? "Dunkel" : "System";

  return (
    <header className="hub-top">
      <div className="hub-brand">
        <BrandMark />
        <span className="hub-brand-name">commitsmith</span>
        {state.version ? (
          <span className="hub-version">{versionLabel(state.version)}</span>
        ) : null}
      </div>
      <select
        className="hub-repo-select"
        aria-label="Repository wechseln"
        disabled={state.repoLoading}
        value={selected}
        onChange={(event) => selectRepo(event.target.value)}
      >
        {options.length === 0 ? <option value="">keine Repositories</option> : null}
        {options.map((option) => (
          <option key={option.value} value={option.value} disabled={option.disabled}>
            {option.label}
          </option>
        ))}
      </select>
      {openRepoInfo ? (
        <>
          <select
            id="hub-branch-select"
            className="hub-branch-select"
            aria-label="Branch wechseln"
            data-tip={openRepoInfo.path}
            disabled={
              !snapshot ||
              state.busy > 0 ||
              state.remoteBusy ||
              snapshot.conflict != null ||
              snapshot.operation != null ||
              bisectActive(snapshot)
            }
            value={openRepoInfo.branch}
            onChange={(event) => {
              const name = event.target.value;
              if (name && name !== openRepoInfo.branch) {
                void act({ action: "checkout", name });
              }
            }}
          >
            {(snapshot?.branches ?? [])
              .filter((branch) => !branch.remote)
              .some((branch) => branch.name === openRepoInfo.branch) ? null : (
              <option value={openRepoInfo.branch}>{openRepoInfo.branch}</option>
            )}
            {(snapshot?.branches ?? [])
              .filter((branch) => !branch.remote)
              .map((branch) => (
                <option key={branch.name} value={branch.name}>
                  {branch.name}
                  {branch.head ? " ✓" : ""}
                </option>
              ))}
          </select>
          <TipButton
            label="+"
            ariaLabel="Neuer Branch"
            tip="Neuen Branch aus dem Schema (Typ, Ticket, Beschreibung) anlegen"
            disabled={!snapshot || state.busy > 0 || bisectActive(snapshot)}
            onClick={openBranchWizard}
          />
        </>
      ) : (
        <span className="hub-muted">kein Repo offen</span>
      )}
      <span className={`conn ${state.connection}`} data-tip="Live-Aktualisierung">
        {state.connection === "live"
          ? "live"
          : state.connection === "polling"
            ? "Polling"
            : "offline"}
      </span>
      <span className="hub-spacer" />
      <TipButton
        label="Öffnen"
        tip="Repository über den Ordner-Dialog öffnen"
        onClick={() => void openPicker()}
      />
      <TipButton
        label={state.theme === "dark" ? "☾" : "☀"}
        tip={`Theme: ${state.themeMode} — klickt zu ${themeLabel}`}
        onClick={() => setTheme(nextTheme)}
      />
      <TipButton
        label="Token"
        tip="Zugangs-Token für die Verbindung setzen"
        onClick={openTokenDialog}
      />
    </header>
  );
}

function Nav() {
  return (
    <nav className="hub-nav" aria-label="Bereiche">
      {VIEWS.map((item) => (
        <button
          key={item.view}
          type="button"
          className={`hub-tab${state.view === item.view ? " active" : ""}`}
          disabled={item.view !== "settings" && !state.snapshot}
          aria-current={state.view === item.view ? "page" : undefined}
          data-tip={item.tip}
          onClick={() => openView(item.view)}
        >
          <span aria-hidden="true">{item.icon}</span>
          {item.label}
        </button>
      ))}
    </nav>
  );
}

function ActionBar() {
  const snapshot = state.snapshot;
  const busy = state.busy > 0 || state.remoteBusy;
  const disabled = !snapshot || busy;
  const view = state.view;
  const files = snapshot?.files ?? [];
  const allPaths = files.flatMap((file) => (file.origin ? [file.origin, file.path] : [file.path]));
  const discardPaths = discardablePaths(files);
  const conflict = snapshot?.conflict != null;
  const bisecting = bisectActive(snapshot);
  const canCommit = Boolean(snapshot) && !busy && !conflict && !bisecting;

  return (
    <div className="hub-actionbar" role="toolbar" aria-label="Aktionen">
      {view === "overview" || view === "commit" ? (
        <>
          <span className="hub-group">
            <TipButton
              label="Stagen"
              tip="Alle Änderungen des Arbeitsbaums in den Index legen"
              icon="+"
              disabled={disabled || files.length === 0}
              onClick={() => void act({ action: "stage", paths: allPaths })}
            />
            <TipButton
              label="Entstagen"
              tip="Alle Einträge aus dem Index nehmen, der Arbeitsbaum bleibt unverändert"
              icon="−"
              disabled={disabled || files.length === 0}
              onClick={() => void act({ action: "unstage", paths: allPaths })}
            />
            <TipButton
              label="Verwerfen"
              tip="Alle Änderungen im Arbeitsbaum verwerfen — der Index bleibt unangetastet; es wird vorher gefragt"
              icon="↺"
              disabled={disabled || discardPaths.length === 0}
              onClick={() => askDiscard(discardPaths, true)}
            />
          </span>
          <span className="hub-group">
            <TipButton
              label="Commit"
              tip={
                snapshot?.amending
                  ? "Den letzten Commit mit den gestagten Änderungen ersetzen"
                  : "Die gestagten Änderungen als neuen Commit schreiben"
              }
              icon="✓"
              primary
              disabled={!canCommit}
              onClick={() => void act({ action: "commit" })}
            />
            <TipButton
              label="Vorschau"
              tip="Commit-Nachricht als Text anzeigen — es wird nichts geschrieben"
              icon="◧"
              disabled={!snapshot || busy}
              onClick={openCommitPreview}
            />
            <TipButton
              label={snapshot?.amending ? "Abbrechen" : "Amend"}
              tip={
                snapshot?.amending
                  ? "Amend beenden und den Entwurf leeren"
                  : "Den letzten Commit durch einen neuen ersetzen"
              }
              icon="↺"
              disabled={!snapshot || busy || snapshot.conflict != null}
              onClick={snapshot?.amending ? cancelAmend : askAmend}
            />
          </span>
        </>
      ) : null}
      {view !== "settings" ? (
        <span className="hub-group">
          <TipButton
            label="Fetch"
            tip="Holt neue Commits und Branches vom Remote, ohne den Arbeitsbaum zu ändern"
            icon="⇣"
            disabled={!snapshot || state.remoteBusy || busy}
            onClick={() => void remoteFetch()}
          />
          <TipButton
            label="Pull"
            tip="Holt den Upstream und spult den aktuellen Branch nur fast-forward weiter"
            icon="⇅"
            disabled={!snapshot || state.remoteBusy || busy}
            onClick={() => void remotePull()}
          />
          <TipButton
            label="Push"
            tip="Schickt den aktuellen Branch zum Remote; nicht umkehrbar, fragt vorher nach"
            icon="⇡"
            disabled={!snapshot || state.remoteBusy || busy}
            onClick={askRemotePush}
          />
        </span>
      ) : null}
      <span className="hub-spacer" />
      <TipButton
        label="Laden"
        tip="Status und Ansicht sofort neu laden"
        icon="⟳"
        disabled={!snapshot || busy}
        onClick={() => void act({ action: "refresh" })}
      />
    </div>
  );
}

function BranchIntegration({ snapshot }: { snapshot: Snapshot }) {
  const head = snapshot.branches.find((branch) => branch.head) ?? null;
  const targets = snapshot.branches.filter((branch) => !branch.remote && !branch.head);
  const [target, setTarget] = useState("");
  const valid = targets.some((branch) => branch.name === target)
    ? target
    : (targets[0]?.name ?? "");
  const bisecting = bisectActive(snapshot);
  const blocked =
    snapshot.operation != null ||
    snapshot.conflict != null ||
    bisecting ||
    state.busy > 0 ||
    state.remoteBusy;
  const current = head?.name ?? snapshot.repo?.branch ?? "HEAD";
  return (
    <div className="hub-overview-note hub-integration">
      <span className="hub-card-label">Branch-Integration</span>
      {targets.length === 0 ? (
        <p className="hint">Kein anderer lokaler Branch vorhanden.</p>
      ) : (
        <div className="row hub-integration-row">
          <label htmlFor="integration-target">Ziel</label>
          <select
            id="integration-target"
            value={valid}
            onChange={(event) => setTarget(event.target.value)}
            disabled={blocked}
          >
            {targets.map((branch) => (
              <option key={branch.name} value={branch.name}>
                {branch.name}
              </option>
            ))}
          </select>
          <button
            type="button"
            className="mini"
            disabled={blocked}
            title={`${valid} in ${current} mergen — mit Vorschau`}
            onClick={() => openBranchPreview("merge", valid)}
          >
            Merge
          </button>
          <button
            type="button"
            className="mini"
            disabled={blocked}
            title={`${current} auf ${valid} rebasen — mit Vorschau`}
            onClick={() => openBranchPreview("rebase", valid)}
          >
            Rebase
          </button>
          <button
            type="button"
            className="mini"
            disabled={blocked}
            title={`Commits beim Rebase auf ${valid} einzeln wählen: pick, reword, squash oder drop`}
            onClick={() => openRebasePlan(valid)}
          >
            Interaktiv…
          </button>
        </div>
      )}
    </div>
  );
}

function Overview() {
  const snapshot = state.snapshot;
  if (!snapshot) {
    return null;
  }
  const branch = snapshot.branches.find((entry) => entry.head) ?? null;
  const ahead = branch?.ahead ?? null;
  const behind = branch?.behind ?? null;
  const sync =
    ahead === null && behind === null
      ? "kein Upstream"
      : `↑ ${ahead ?? 0} · ↓ ${behind ?? 0}`;
  const active = snapshot.operation ?? snapshot.conflict ?? snapshot.bisect ?? null;
  const stashCount = snapshot.stashes?.length ?? 0;
  const changed = snapshot.files.length;
  const staged = snapshot.files.filter((file) => file.staged === "staged").length;

  return (
    <section className="hub-overview" aria-label="Übersicht">
      <div className="hub-cards">
        <button type="button" className="hub-card" onClick={() => openView("commit")}>
          <span className="hub-card-label">Änderungen</span>
          <strong>{changed}</strong>
          <span className="hub-card-sub">
            {staged} gestaged · {changed - staged} offen
          </span>
        </button>
        <button
          type="button"
          className="hub-card"
          onClick={() => document.getElementById("hub-branch-select")?.focus()}
        >
          <span className="hub-card-label">Branch</span>
          <strong className="hub-card-branch">{snapshot.repo?.branch ?? "—"}</strong>
          <span className="hub-card-sub">{sync} gegenüber Remote</span>
        </button>
        <button type="button" className="hub-card" onClick={() => openView("history")}>
          <span className="hub-card-label">Verlauf</span>
          <strong>{snapshot.history.entries.length}</strong>
          <span className="hub-card-sub">geladene Commits</span>
        </button>
        <button type="button" className="hub-card" onClick={() => openView("stashes")}>
          <span className="hub-card-label">Stashes</span>
          <strong>{stashCount}</strong>
          <span className="hub-card-sub">Einträge · verwalten in Stashes</span>
        </button>
      </div>
      {active ? (
        <div className="hub-callout">
          <strong>Achtung:</strong> Eine Git-Operation ist aktiv. Öffne Branches oder den
          Verlauf, um sie fortzusetzen oder abzubrechen.
        </div>
      ) : (
        <div className="hub-callout ok">
          Arbeitsbaum ist ruhig — keine laufende Operation.
        </div>
      )}
      <BranchIntegration snapshot={snapshot} />
      <div className="hub-overview-note">
        <span className="hub-card-label">Nächste Schritte</span>
        <p>
          Aktionen liegen jetzt immer über der Arbeitsfläche: links die Änderungen, oben die
          Werkzeuge. Als Nächstes folgen Worktrees und die Browser-Navigation.
        </p>
      </div>
    </section>
  );
}

function GlobalProgress() {
  const active = state.busy > 0 || state.remoteBusy || state.repoLoading;
  if (!active) {
    return null;
  }
  const label = state.repoLoading
    ? "Repository wird geöffnet …"
    : (state.busyLabel ?? (state.remoteBusy ? "Remote-Operation läuft …" : "Arbeite …"));
  return (
    <div className="hub-progress" role="status" aria-live="polite">
      <span className="hub-spinner" aria-hidden="true" />
      <span>{label}</span>
    </div>
  );
}

function LegacyHost() {
  const ref = useRef<HTMLDivElement>(null);
  const shown = useRef(false);
  useEffect(() => {
    const host = ref.current;
    if (!host) {
      return;
    }
    if (!legacySurfaceVisible()) {
      // No dialog/banner: drop an old legacy tree instead of rebuilding it on
      // every React render (settings inputs, diff selection, commit details).
      if (shown.current) {
        host.replaceChildren();
        shown.current = false;
      }
      return;
    }
    renderLegacy(host);
    shown.current = true;
  });
  return <div ref={ref} className="hub-legacy" />;
}

export default function App() {
  const [, force] = useReducer((value: number) => value + 1, 0);
  useEffect(() => {
    setRerender(() => force());
    const removeTooltips = installTooltips();
    void boot();
    startLive();
    return removeTooltips;
  }, []);

  return (
    <div className="hub-page">
      <TopBar />
      <Nav />
      <ActionBar />
      <GlobalProgress />
      <div className="hub-main">
        {state.view === "overview" ? <Overview /> : null}
        <LegacyHost />
        {state.view === "commit" ? <ChangesView /> : null}
        {state.view === "history" ? <HistoryView /> : null}
        {state.view === "compare" ? <CompareView /> : null}
        {state.view === "stashes" ? <StashesView /> : null}
        {state.view === "settings" ? <SettingsView /> : null}
      </div>
    </div>
  );
}
