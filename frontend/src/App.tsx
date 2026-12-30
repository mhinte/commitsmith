import { useEffect, useReducer, useRef } from "react";
import { renderLegacy } from "./legacy";
import { openPicker } from "./features/browser/picker";
import { discardablePaths } from "./features/files/fileList";
import { bisectActive } from "./features/git/bisect";
import { selectedRepoValue } from "./features/shell/repoSelection";
import { versionLabel } from "./format";
import { ChangesView } from "./views/ChangesView";
import { BranchesView } from "./views/BranchesView";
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
  openBranchWizard,
  openCommitPreview,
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
    view: "branches",
    label: "Branches",
    icon: "⎇",
    tip: "Branches, Remote und Integration",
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
}) {
  return (
    <button
      type="button"
      className={`hub-btn${props.primary ? " primary" : ""}`}
      onClick={props.onClick}
      disabled={props.disabled}
      title={props.tip}
      aria-label={`${props.label} — ${props.tip}`}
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

  const options = repos.map((repo) => ({
    value: repo.path,
    label: repo.error
      ? `${repo.name} — ${repo.error}`
      : `${repo.name}${repo.branch ? ` (${repo.branch})` : ""}${repo.open ? " · offen" : ""}`,
    disabled: repo.error !== null,
  }));
  if (openRepoInfo && !repos.some((repo) => repo.path === openRepoInfo.path)) {
    options.push({
      value: openRepoInfo.path,
      label: `${openRepoInfo.name} (${openRepoInfo.branch}) · offen`,
      disabled: false,
    });
  }

  const nextTheme =
    state.themeMode === "system" ? "light" : state.themeMode === "light" ? "dark" : "system";
  const themeLabel = nextTheme === "light" ? "Hell" : nextTheme === "dark" ? "Dunkel" : "System";

  return (
    <header className="hub-top">
      <div className="hub-brand">
        <BrandMark />
        <span className="hub-brand-name">commitsmith</span>
        {state.version ? (
          <span className="hub-version" title={`Version ${versionLabel(state.version)}`}>
            {versionLabel(state.version)}
          </span>
        ) : null}
      </div>
      <select
        className="hub-repo-select"
        aria-label="Repository wechseln"
        title="Repository wechseln"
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
        <span className="hub-branch" title={openRepoInfo.path}>
          <span className="hub-branch-dot" aria-hidden="true">
            ●
          </span>
          <span className="hub-branch-name">{openRepoInfo.branch}</span>
        </span>
      ) : (
        <span className="hub-muted">kein Repo offen</span>
      )}
      <span className={`conn ${state.connection}`} title="Live-Aktualisierung">
        {state.connection === "live"
          ? "live"
          : state.connection === "polling"
            ? "Polling"
            : "offline"}
      </span>
      <span className="hub-spacer" />
      <TipButton
        label="Repo wählen…"
        tip="Repository über den Ordner-Dialog öffnen"
        onClick={() => void openPicker()}
      />
      <TipButton
        label={state.theme === "dark" ? "☾" : "☀"}
        tip={`Theme: ${state.themeMode} — klickt zu ${themeLabel}`}
        onClick={() => setTheme(nextTheme)}
      />
      <TipButton
        label="Token…"
        tip="Zugangs-Token für die Verbindung setzen"
        onClick={openTokenDialog}
      />
      <button
        type="button"
        className="hub-icon-btn"
        aria-label="Einstellungen"
        title="Einstellungen öffnen"
        data-tip="Einstellungen öffnen"
        onClick={() => openSettings()}
      >
        ⚙
      </button>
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
          title={item.tip}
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
              label="Alles stagen"
              tip="Alle Änderungen des Arbeitsbaums in den Index legen"
              icon="+"
              disabled={disabled || files.length === 0}
              onClick={() => void act({ action: "stage", paths: allPaths })}
            />
            <TipButton
              label="Alles entstagen"
              tip="Alle Einträge aus dem Index nehmen, der Arbeitsbaum bleibt unverändert"
              icon="−"
              disabled={disabled || files.length === 0}
              onClick={() => void act({ action: "unstage", paths: allPaths })}
            />
            <TipButton
              label="Alle verwerfen"
              tip="Alle Änderungen im Arbeitsbaum verwerfen — der Index bleibt unangetastet; es wird vorher gefragt"
              icon="↺"
              disabled={disabled || discardPaths.length === 0}
              onClick={() => askDiscard(discardPaths, true)}
            />
          </span>
          <span className="hub-group">
            <TipButton
              label={snapshot?.amending ? "Amendieren" : "Commit"}
              tip="Die gestagten Änderungen als neuen Commit schreiben"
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
              label={snapshot?.amending ? "Amend abbrechen" : "Amend"}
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
        <>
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
          <span className="hub-group">
            <TipButton
              label="Neuer Branch"
              tip="Branch aus dem Schema (Typ, Ticket, Beschreibung) anlegen"
              icon="⎇"
              disabled={disabled || bisecting}
              onClick={openBranchWizard}
            />
          </span>
        </>
      ) : null}
      <span className="hub-spacer" />
      <TipButton
        label="Aktualisieren"
        tip="Status und Ansicht sofort neu laden"
        icon="⟳"
        disabled={!snapshot || busy}
        onClick={() => void act({ action: "refresh" })}
      />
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
        <button type="button" className="hub-card" onClick={() => openView("branches")}>
          <span className="hub-card-label">Branch</span>
          <strong className="hub-card-branch">{snapshot.repo?.branch ?? "—"}</strong>
          <span className="hub-card-sub">{sync} gegenüber Remote</span>
        </button>
        <button type="button" className="hub-card" onClick={() => openView("history")}>
          <span className="hub-card-label">Verlauf</span>
          <strong>{snapshot.history.entries.length}</strong>
          <span className="hub-card-sub">geladene Commits</span>
        </button>
        <button type="button" className="hub-card" onClick={() => openView("branches")}>
          <span className="hub-card-label">Stashes</span>
          <strong>{stashCount}</strong>
          <span className="hub-card-sub">Einträge · verwalten in Branches</span>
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
      <div className="hub-overview-note">
        <span className="hub-card-label">Nächste Schritte</span>
        <p>
          Aktionen liegen jetzt immer über der Arbeitsfläche: links die Änderungen, oben die
          Werkzeuge. Alle Ansichten laufen auf React — als Nächstes folgen Stash-Ansicht,
          Commit-Graph, Vergleich, Hunk-Staging, Rebase und Worktrees.
        </p>
      </div>
    </section>
  );
}

function GlobalProgress() {
  const active = state.busy > 0 || state.remoteBusy;
  if (!active) {
    return null;
  }
  const label = state.busyLabel ?? (state.remoteBusy ? "Remote-Operation läuft …" : "Arbeite …");
  return (
    <div className="hub-progress" role="status" aria-live="polite">
      <span className="hub-spinner" aria-hidden="true" />
      <span>{label}</span>
    </div>
  );
}

function LegacyHost() {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (ref.current) {
      renderLegacy(ref.current);
    }
  });
  return <div ref={ref} className="hub-legacy" />;
}

export default function App() {
  const [, force] = useReducer((value: number) => value + 1, 0);
  useEffect(() => {
    setRerender(() => force());
    void boot();
    startLive();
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
        {state.view === "branches" ? <BranchesView /> : null}
        {state.view === "stashes" ? <StashesView /> : null}
        {state.view === "settings" ? <SettingsView /> : null}
      </div>
    </div>
  );
}
