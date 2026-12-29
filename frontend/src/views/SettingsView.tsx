import type { ReactNode } from "react";
import type { SettingsDto, SettingsField } from "../api";
import { openPicker } from "../features/browser/picker";
import { versionLabel } from "../format";
import {
  draftText,
  hasEdits,
  setDraftBool,
  setDraftText,
  type SettingsDraft,
} from "../features/settings/draft";
import {
  askRemoveRepo,
  gitDraftHasEdits,
  loadGitConfig,
  loadSettings,
  requestRender,
  saveGitConfig,
  saveSettings,
  setGitField,
  state,
} from "../state/store";

function isEditable(settings: SettingsDto, field: SettingsField): boolean {
  return settings.editable[field] !== false;
}

function fieldHint(settings: SettingsDto, field: SettingsField, hint?: string): string | undefined {
  if (isEditable(settings, field)) {
    return hint;
  }
  const locked = settings.overridden.includes(field)
    ? "durch Projektdatei überschrieben"
    : "schreibgeschützt";
  return [hint, locked].filter(Boolean).join(" · ");
}

function FieldRow({
  label,
  htmlFor,
  hint,
  children,
}: {
  label: string;
  htmlFor?: string;
  hint?: string;
  children: ReactNode;
}) {
  return (
    <div className="field">
      <label htmlFor={htmlFor}>{label}</label>
      <div>
        {children}
        {hint ? <div className="hint">{hint}</div> : null}
      </div>
    </div>
  );
}

function TextRow({
  settings,
  draft,
  field,
  label,
  hint,
  placeholder,
  numeric = false,
}: {
  settings: SettingsDto;
  draft: SettingsDraft;
  field: SettingsField;
  label: string;
  hint?: string;
  placeholder?: string;
  numeric?: boolean;
}) {
  const id = `setting-${field}`;
  return (
    <FieldRow label={label} htmlFor={id} hint={fieldHint(settings, field, hint)}>
      <input
        id={id}
        data-focus={`setting:${field}`}
        type="text"
        className={numeric ? "settings-number" : undefined}
        inputMode={numeric ? "numeric" : undefined}
        autoComplete="off"
        spellCheck={false}
        placeholder={placeholder}
        value={draftText(draft, field)}
        disabled={!isEditable(settings, field)}
        onInput={(event) => {
          setDraftText(draft, field, event.currentTarget.value);
          requestRender();
        }}
      />
    </FieldRow>
  );
}

function ScopesRow({ settings, draft }: { settings: SettingsDto; draft: SettingsDraft }) {
  const id = "setting-scopes";
  return (
    <FieldRow
      label="scopes"
      htmlFor={id}
      hint={fieldHint(settings, "scopes", "einer pro Zeile oder durch Komma getrennt")}
    >
      <textarea
        id={id}
        data-focus="setting:scopes"
        rows={4}
        autoComplete="off"
        spellCheck={false}
        placeholder={"z. B. api\nui"}
        value={draftText(draft, "scopes")}
        disabled={!isEditable(settings, "scopes")}
        onInput={(event) => {
          setDraftText(draft, "scopes", event.currentTarget.value);
          requestRender();
        }}
      />
    </FieldRow>
  );
}

function CheckRow({
  settings,
  draft,
  field,
  label,
  hint,
}: {
  settings: SettingsDto;
  draft: SettingsDraft;
  field: "emoji" | "co_author";
  label: string;
  hint: string;
}) {
  const id = `setting-${field}`;
  return (
    <FieldRow label={label} htmlFor={id} hint={fieldHint(settings, field, hint)}>
      <div className="row settings-check">
        <input
          id={id}
          data-focus={`setting:${field}`}
          type="checkbox"
          checked={draft.values[field]}
          disabled={!isEditable(settings, field)}
          onChange={(event) => {
            setDraftBool(draft, field, event.currentTarget.checked);
            requestRender();
          }}
        />
      </div>
    </FieldRow>
  );
}

function Panel({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="panel">
      <h2>{title}</h2>
      {children}
    </section>
  );
}

function ReposPanel({ settings }: { settings: SettingsDto }) {
  const locked = settings.repos_locked;
  const reason = settings.repos_lock_reason ? ` (${settings.repos_lock_reason})` : "";
  return (
    <section className="panel settings-repos">
      <h2>Repositories</h2>
      {locked ? (
        <div className="banner warning" role="status">
          Die Repository-Liste ist fest{reason} — Hinzufügen und Entfernen sind gesperrt.
        </div>
      ) : (
        <div className="hint">
          Entfernen nimmt nur den Listeneintrag aus der User-Config — die Dateien im Repository
          bleiben unberührt. Ein neues Repository kommt über den Dialog dazu.
        </div>
      )}
      <div className="list repo-list" role="list" aria-label="Repositories">
        {settings.repos.map((repo) => (
          <div key={repo.path} className="repo-row" role="listitem">
            <div className="repo-main">
              <div className="repo-title">
                <span className="repo-name">{repo.name}</span>
                {repo.open ? <span className="badge accent">offen</span> : null}
                {repo.branch ? <span className="badge">{repo.branch}</span> : null}
                {repo.error ? <span className="badge sev-error">Fehler</span> : null}
              </div>
              <div className="repo-path mono" title={repo.path}>
                {repo.path}
              </div>
              {repo.error ? <div className="hint sev-error">{repo.error}</div> : null}
            </div>
            <button
              type="button"
              className="mini"
              data-focus={`settings:remove:${repo.path}`}
              disabled={locked || state.busy > 0}
              title={
                locked
                  ? "Liste ist fest"
                  : `${repo.name} aus der Liste entfernen (Dateien bleiben unberührt)`
              }
              onClick={() => askRemoveRepo(repo.path)}
            >
              Entfernen
            </button>
          </div>
        ))}
        {settings.repos.length === 0 ? <div className="empty">keine Repositories</div> : null}
      </div>
      <div className="row settings-repo-actions">
        <button
          type="button"
          data-focus="settings:add-repo"
          disabled={locked}
          title={locked ? "Liste ist fest" : "Repository über den Ordner-Dialog hinzufügen"}
          onClick={() => void openPicker()}
        >
          Hinzufügen über Dialog…
        </button>
      </div>
    </section>
  );
}

function IdentityPanel({ settings, draft }: { settings: SettingsDto; draft: SettingsDraft }) {
  return (
    <Panel title="Identität">
      <TextRow
        settings={settings}
        draft={draft}
        field="author"
        label="Autor-Kürzel"
        hint="Kürzel für Branch-Namen, z. B. mmu (a-z, 0-9, Punkt, Bindestrich) · wirkt im Branch-Wizard"
      />
    </Panel>
  );
}

function CommitsPanel({ settings, draft }: { settings: SettingsDto; draft: SettingsDraft }) {
  return (
    <Panel title="Commits">
      <TextRow
        settings={settings}
        draft={draft}
        field="ticket_prefix"
        label="Ticket-Präfix"
        hint="Präfix für Ticket-IDs, z. B. TICKET — wird an der Ticket-Nummer ergänzt"
      />
      <TextRow
        settings={settings}
        draft={draft}
        field="reference"
        label="Footer-Schlüsselwort"
        hint="z. B. Refs oder Closes — steht vor der Ticket-Nummer im Footer"
      />
      <TextRow
        settings={settings}
        draft={draft}
        field="branch_template"
        label="Branch-Muster"
        hint="z. B. {type}/{author}/{ticket}/{slug} · wirkt im Branch-Wizard"
      />
      <ScopesRow settings={settings} draft={draft} />
      <CheckRow
        settings={settings}
        draft={draft}
        field="emoji"
        label="Emoji im Typ"
        hint="Typ-Auswahl mit Emoji vor dem Typ anzeigen"
      />
      <CheckRow
        settings={settings}
        draft={draft}
        field="co_author"
        label="Co-Autor anhängen"
        hint="Co-authored-by-Zeile beim neuen Commit-Footer anhängen"
      />
      <TextRow
        settings={settings}
        draft={draft}
        field="co_author_name"
        label="Co-Autor-Name"
        hint="Text nach Co-authored-by: — leer nutzt das Kürzel aus der Einrichtung"
      />
      <TextRow
        settings={settings}
        draft={draft}
        field="max_subject"
        label="Max. Betrefflänge"
        numeric
        hint="harte Obergrenze — längere Betreffzeilen werden abgelehnt"
      />
      <TextRow
        settings={settings}
        draft={draft}
        field="recommended_subject"
        label="Empfohlene Betrefflänge"
        numeric
        hint="weiche Warnschwelle — längere Betreffzeilen werden nur markiert"
      />
    </Panel>
  );
}

function ReleasePanel({ settings, draft }: { settings: SettingsDto; draft: SettingsDraft }) {
  return (
    <Panel title="Release">
      <TextRow
        settings={settings}
        draft={draft}
        field="release_tag_prefix"
        label="Tag-Präfix"
        hint="z. B. v — leer zählt alle Versions-Tags"
      />
      <TextRow
        settings={settings}
        draft={draft}
        field="release_base_branch"
        label="Basis-Branch"
        hint="Branch für die Basis „seit Branch“, optional"
      />
    </Panel>
  );
}

function HistoryPanel({ settings, draft }: { settings: SettingsDto; draft: SettingsDraft }) {
  return (
    <Panel title="Historie">
      <TextRow
        settings={settings}
        draft={draft}
        field="history_depth"
        label="Verlaufstiefe"
        numeric
        hint="Anzahl der geladenen Commits für Verlauf und Scopes"
      />
    </Panel>
  );
}

function ConfigPanel({ settings, draft }: { settings: SettingsDto; draft: SettingsDraft }) {
  const dirty = hasEdits(draft);
  const overridden = settings.overridden.length > 0 ? settings.overridden.join(", ") : null;
  return (
    <Panel title="Konfiguration">
      <div className="fact">
        <span className="fact-label">User-Config</span>
        <span className="fact-value mono">{settings.user_config}</span>
      </div>
      <div className="fact">
        <span className="fact-label">Projektdatei</span>
        <span className="fact-value mono">{settings.project_file ?? "—"}</span>
      </div>
      <div className="fact">
        <span className="fact-label">Aktives Profil</span>
        <span className="fact-value mono">{settings.values.profile}</span>
      </div>
      {overridden ? (
        <div className="hint">Von der Projektdatei überschrieben: {overridden}</div>
      ) : null}
      <div className="hint">
        {settings.project_file
          ? "Die Projektdatei überschreibt markierte Felder und ist schreibgeschützt. Gespeichert wird nur in die User-Config; Kommentare und Reihenfolge bleiben erhalten."
          : "Gespeichert wird nur in die User-Config; Kommentare und Reihenfolge bleiben erhalten."}
      </div>
      <div className="row settings-actions">
        <span className="grow hint">
          {state.busy > 0
            ? "speichere …"
            : dirty
              ? "Änderungen noch nicht gespeichert"
              : state.settingsLoading
                ? "lade …"
                : ""}
        </span>
        <button
          type="button"
          className="primary"
          data-focus="settings:save"
          disabled={state.busy > 0 || !dirty}
          title={dirty ? "geänderte Felder speichern" : "keine Änderungen"}
          onClick={() => void saveSettings()}
        >
          Speichern
        </button>
      </div>
    </Panel>
  );
}

function GitPanel() {
  const config = state.gitConfig;
  const draft = state.gitDraft;
  if (!config || !draft) {
    const loading = state.gitLoading || (!state.gitError && state.gitSeq === 0);
    return (
      <Panel title="Git">
        <div className="hint">
          {loading ? "lade …" : "Git-Identität konnte nicht geladen werden."}
        </div>
        {state.gitError ? (
          <div className="banner error settings-banner" role="alert">
            {state.gitError}
          </div>
        ) : null}
        <div className="row">
          <button
            type="button"
            data-focus="git:reload"
            disabled={state.gitLoading}
            onClick={() => void loadGitConfig()}
          >
            Erneut versuchen
          </button>
        </div>
      </Panel>
    );
  }

  const row = (field: "name" | "email", label: string) => {
    const source = field === "name" ? config.name_source : config.email_source;
    const local = field === "name" ? config.local_name : config.local_email;
    const hint =
      source === "local"
        ? `lokal: ${local || "—"} — überschreibt die globale Git-Config`
        : source === "unset"
          ? "nicht gesetzt"
          : undefined;
    const id = `git-${field}`;
    return (
      <FieldRow label={label} htmlFor={id} hint={hint}>
        <input
          id={id}
          data-focus={`git:${field}`}
          type="text"
          name={field === "name" ? "git-user-name" : "git-user-email"}
          autoComplete="off"
          spellCheck={false}
          value={draft[field]}
          disabled={state.busy > 0}
          onInput={(event) => {
            setGitField(field, event.currentTarget.value);
            requestRender();
          }}
        />
      </FieldRow>
    );
  };

  const dirty = gitDraftHasEdits();
  const globalPath = config.global_path ? ` (${config.global_path})` : "";
  return (
    <Panel title="Git">
      <div className="hint">Git-Identität für Commits.</div>
      {row("name", "user.name")}
      {row("email", "user.email")}
      <div className="hint">schreibt in die globale Git-Config{globalPath}.</div>
      {state.gitError ? (
        <div className="banner error settings-banner" role="alert">
          {state.gitError}
        </div>
      ) : null}
      {state.gitNotice ? (
        <div className="banner settings-notice" role="status">
          {state.gitNotice}
        </div>
      ) : null}
      <div className="row settings-actions">
        <span className="grow hint">
          {state.busy > 0 ? "speichere …" : dirty ? "Änderungen noch nicht gespeichert" : ""}
        </span>
        <button
          type="button"
          className="primary"
          data-focus="git:save"
          disabled={state.busy > 0 || !dirty}
          title={
            dirty ? "geänderte Werte in die globale Git-Config schreiben" : "keine Änderungen"
          }
          onClick={() => void saveGitConfig()}
        >
          Speichern
        </button>
      </div>
    </Panel>
  );
}

function Banners() {
  return (
    <>
      {state.settingsError ? (
        <div className="banner error settings-banner" role="alert">
          {state.settingsError}
        </div>
      ) : null}
      {state.settingsNotice ? (
        <div className="banner settings-notice" role="status">
          {state.settingsNotice}
        </div>
      ) : null}
    </>
  );
}

function SettingsHead() {
  return (
    <div className="settings-head">
      <h1>Einstellungen</h1>
      {state.version ? (
        <span
          className="badge version-badge"
          title={`Version ${versionLabel(state.version)}`}
        >
          {versionLabel(state.version)}
        </span>
      ) : null}
    </div>
  );
}

export function SettingsView() {
  const settings = state.settings;
  const draft = state.settingsDraft;
  if (!settings || !draft) {
    return (
      <div className="settings-view">
        <SettingsHead />
        <Banners />
        <Panel title="Konfiguration">
          {state.settingsLoading ? (
            <div className="hint">lade …</div>
          ) : (
            <div className="empty">Einstellungen konnten nicht geladen werden.</div>
          )}
          {state.settingsError ? (
            <div className="row">
              <button
                type="button"
                data-focus="settings:reload"
                onClick={() => void loadSettings()}
              >
                Erneut versuchen
              </button>
            </div>
          ) : null}
        </Panel>
        <GitPanel />
      </div>
    );
  }

  return (
    <div className="settings-view">
      <SettingsHead />
      <Banners />
      <ReposPanel settings={settings} />
      <div className="settings-grid">
        <div className="settings-col">
          <IdentityPanel settings={settings} draft={draft} />
          <ReleasePanel settings={settings} draft={draft} />
          <HistoryPanel settings={settings} draft={draft} />
        </div>
        <div className="settings-col">
          <CommitsPanel settings={settings} draft={draft} />
        </div>
      </div>
      <GitPanel />
      <ConfigPanel settings={settings} draft={draft} />
    </div>
  );
}
