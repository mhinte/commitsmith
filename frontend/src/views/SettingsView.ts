// The settings page: repo list (add via the repository dialog, remove with
// confirmation) and the config sections. Works without an open session. Only
// changed fields are sent as a patch; overridden fields are read-only.

import type { SettingsDto, SettingsField } from "../api";
import { fieldRow } from "../components/field";
import { panel } from "../components/panel";
import { h } from "../dom";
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

/** Hint text for a field; locked fields name the project file as the reason. */
function fieldHint(settings: SettingsDto, field: SettingsField, hint?: string): string | undefined {
  if (isEditable(settings, field)) {
    return hint;
  }
  const locked = settings.overridden.includes(field)
    ? "durch Projektdatei überschrieben"
    : "schreibgeschützt";
  return [hint, locked].filter(Boolean).join(" · ");
}

interface TextOptions {
  hint?: string;
  placeholder?: string;
  numeric?: boolean;
  datalist?: string;
}

function textRow(
  settings: SettingsDto,
  draft: SettingsDraft,
  field: SettingsField,
  label: string,
  options: TextOptions = {},
): HTMLElement {
  const input = h("input", {
    type: "text",
    class: options.numeric ? "settings-number" : undefined,
    inputmode: options.numeric ? "numeric" : undefined,
    autocomplete: "off",
    spellcheck: "false",
    placeholder: options.placeholder,
    list: options.datalist,
    value: draftText(draft, field),
    disabled: !isEditable(settings, field),
    oninput: (event: Event) => {
      setDraftText(draft, field, (event.target as HTMLInputElement).value);
      requestRender();
    },
  });
  input.id = `setting-${field}`;
  input.setAttribute("data-focus", `setting:${field}`);
  return fieldRow(label, input, fieldHint(settings, field, options.hint));
}

function scopesRow(settings: SettingsDto, draft: SettingsDraft): HTMLElement {
  const area = h("textarea", {
    rows: 4,
    autocomplete: "off",
    spellcheck: "false",
    placeholder: "z. B. api\nui",
    value: draftText(draft, "scopes"),
    disabled: !isEditable(settings, "scopes"),
    oninput: (event: Event) => {
      setDraftText(draft, "scopes", (event.target as HTMLTextAreaElement).value);
      requestRender();
    },
  });
  area.id = "setting-scopes";
  area.setAttribute("data-focus", "setting:scopes");
  return fieldRow(
    "scopes",
    area,
    fieldHint(settings, "scopes", "einer pro Zeile oder durch Komma getrennt"),
  );
}

function checkRow(
  settings: SettingsDto,
  draft: SettingsDraft,
  field: "emoji" | "co_author",
  label: string,
  hint: string,
): HTMLElement {
  const input = h("input", {
    type: "checkbox",
    checked: draft.values[field],
    disabled: !isEditable(settings, field),
    onchange: (event: Event) => {
      setDraftBool(draft, field, (event.target as HTMLInputElement).checked);
      requestRender();
    },
  });
  input.id = `setting-${field}`;
  input.setAttribute("data-focus", `setting:${field}`);
  return fieldRow(
    label,
    h("div", { class: "row settings-check" }, input, h("span", { class: "hint" }, fieldHint(settings, field, hint))),
  );
}

function reposPanel(settings: SettingsDto): HTMLElement {
  const locked = settings.repos_locked;
  const reason = settings.repos_lock_reason ? ` (${settings.repos_lock_reason})` : "";
  const lockedHint = `Die Repository-Liste ist fest${reason} — Hinzufügen und Entfernen sind gesperrt.`;
  const list = h("div", { class: "list repo-list", role: "list", "aria-label": "Repositories" });
  for (const repo of settings.repos) {
    list.append(
      h(
        "div",
        { class: "repo-row", role: "listitem" },
        h(
          "div",
          { class: "repo-main" },
          h(
            "div",
            { class: "repo-title" },
            h("span", { class: "repo-name" }, repo.name),
            repo.open ? h("span", { class: "badge accent" }, "offen") : null,
            repo.branch ? h("span", { class: "badge" }, repo.branch) : null,
            repo.error ? h("span", { class: "badge sev-error" }, "Fehler") : null,
          ),
          h("div", { class: "repo-path mono", title: repo.path }, repo.path),
          repo.error ? h("div", { class: "hint sev-error" }, repo.error) : null,
        ),
        h(
          "button",
          {
            class: "mini",
            "data-focus": `settings:remove:${repo.path}`,
            disabled: locked || state.busy > 0,
            title: locked
              ? "Liste ist fest"
              : `${repo.name} aus der Liste entfernen (Dateien bleiben unberührt)`,
            onclick: () => askRemoveRepo(repo.path),
          },
          "Entfernen",
        ),
      ),
    );
  }
  if (settings.repos.length === 0) {
    list.append(h("div", { class: "empty" }, "keine Repositories"));
  }
  return h(
    "div",
    { class: "panel settings-repos" },
    h("h2", {}, "Repositories"),
    locked
      ? h("div", { class: "banner warning", role: "status" }, lockedHint)
      : h(
          "div",
          { class: "hint" },
          "Entfernen nimmt nur den Listeneintrag aus der User-Config — die Dateien im Repository bleiben unberührt. Ein neues Repository kommt über den Dialog dazu.",
        ),
    list,
    h(
      "div",
      { class: "row settings-repo-actions" },
      h(
        "button",
        {
          "data-focus": "settings:add-repo",
          disabled: locked,
          title: locked ? "Liste ist fest" : "Repository über den Ordner-Dialog hinzufügen",
          onclick: () => {
            void openPicker();
          },
        },
        "Hinzufügen über Dialog…",
      ),
    ),
  );
}

function identityPanel(settings: SettingsDto, draft: SettingsDraft): HTMLElement {
  return panel(
    "Identität",
    textRow(settings, draft, "author", "Autor-Kürzel", {
      hint: "Kürzel für Branch-Namen, z. B. mmu (a-z, 0-9, Punkt, Bindestrich) · wirkt mit dem Branch-Wizard (R6)",
    }),
    textRow(settings, draft, "user", "Name", { hint: "Voller Name, z. B. für den Co-Autor" }),
    textRow(settings, draft, "prefix", "Präfix", { hint: "Präfix für Commit-Nachrichten" }),
  );
}

function commitsPanel(settings: SettingsDto, draft: SettingsDraft): HTMLElement {
  return panel(
    "Commits",
    textRow(settings, draft, "profile", "profile", {
      datalist: "settings-profiles",
      hint: "Profilname, z. B. conventional, angular, atomic",
    }),
    textRow(settings, draft, "ticket_prefix", "ticket_prefix", { hint: "z. B. TICKET-" }),
    textRow(settings, draft, "reference", "reference", { hint: "z. B. Refs" }),
    textRow(settings, draft, "branch_template", "branch_template", {
      hint: "z. B. {type}/{ticket}/{slug} · wirkt mit dem Branch-Wizard (R6)",
    }),
    scopesRow(settings, draft),
    checkRow(settings, draft, "emoji", "emoji", "Emoji vor dem Typ"),
    checkRow(settings, draft, "co_author", "co_author", "Co-Autor anhängen"),
    textRow(settings, draft, "co_author_name", "co_author_name", {
      hint: "Name des Co-Autors",
    }),
    textRow(settings, draft, "max_subject", "max_subject", { numeric: true, hint: "harte Obergrenze" }),
    textRow(settings, draft, "recommended_subject", "recommended_subject", {
      numeric: true,
      hint: "empfohlene Länge",
    }),
  );
}

function releasePanel(settings: SettingsDto, draft: SettingsDraft): HTMLElement {
  return panel(
    "Release",
    textRow(settings, draft, "release_tag_prefix", "release_tag_prefix", { hint: "z. B. v" }),
    textRow(settings, draft, "release_base_branch", "release_base_branch", {
      hint: "Basis-Branch für Release-Notes, optional",
    }),
  );
}

function historyPanel(settings: SettingsDto, draft: SettingsDraft): HTMLElement {
  return panel(
    "Historie",
    textRow(settings, draft, "history_depth", "history_depth", {
      numeric: true,
      hint: "Anzahl der geladenen Commits",
    }),
  );
}

function configPanel(settings: SettingsDto, draft: SettingsDraft): HTMLElement {
  const dirty = hasEdits(draft);
  const overridden = settings.overridden.length > 0 ? settings.overridden.join(", ") : null;
  return panel(
    "Konfiguration",
    h(
      "div",
      { class: "fact" },
      h("span", { class: "fact-label" }, "User-Config"),
      h("span", { class: "fact-value mono" }, settings.user_config),
    ),
    h(
      "div",
      { class: "fact" },
      h("span", { class: "fact-label" }, "Projektdatei"),
      h("span", { class: "fact-value mono" }, settings.project_file ?? "—"),
    ),
    overridden
      ? h("div", { class: "hint" }, `Von der Projektdatei überschrieben: ${overridden}`)
      : null,
    h(
      "div",
      { class: "hint" },
      settings.project_file
        ? "Die Projektdatei überschreibt markierte Felder und ist schreibgeschützt. Gespeichert wird nur in die User-Config; Kommentare und Reihenfolge bleiben erhalten."
        : "Gespeichert wird nur in die User-Config; Kommentare und Reihenfolge bleiben erhalten.",
    ),
    h(
      "div",
      { class: "row settings-actions" },
      h(
        "span",
        { class: "grow hint" },
        state.busy > 0
          ? "speichere …"
          : dirty
            ? "Änderungen noch nicht gespeichert"
            : state.settingsLoading
              ? "lade …"
              : "",
      ),
      h(
        "button",
        {
          class: "primary",
          "data-focus": "settings:save",
          disabled: state.busy > 0 || !dirty,
          title: dirty ? "geänderte Felder speichern" : "keine Änderungen",
          onclick: () => {
            void saveSettings();
          },
        },
        "Speichern",
      ),
    ),
  );
}

/** The Git identity block: reads the effective values, writes global only. */
function gitPanel(): HTMLElement {
  const config = state.gitConfig;
  const draft = state.gitDraft;
  if (!config || !draft) {
    const loading = state.gitLoading || (!state.gitError && state.gitSeq === 0);
    return panel(
      "Git",
      loading
        ? h("div", { class: "hint" }, "lade …")
        : h("div", { class: "hint" }, "Git-Identität konnte nicht geladen werden."),
      state.gitError
        ? h("div", { class: "banner error settings-banner", role: "alert" }, state.gitError)
        : null,
      h(
        "div",
        { class: "row" },
        h(
          "button",
          {
            "data-focus": "git:reload",
            disabled: state.gitLoading,
            onclick: () => void loadGitConfig(),
          },
          "Erneut versuchen",
        ),
      ),
    );
  }

  const row = (field: "name" | "email", label: string): HTMLElement => {
    const input = h("input", {
      type: "text",
      name: field === "name" ? "git-user-name" : "git-user-email",
      autocomplete: "off",
      spellcheck: "false",
      value: draft[field],
      disabled: state.busy > 0,
      oninput: (event: Event) => {
        setGitField(field, (event.target as HTMLInputElement).value);
      },
    });
    input.id = `git-${field}`;
    input.setAttribute("data-focus", `git:${field}`);
    const source = field === "name" ? config.name_source : config.email_source;
    const local = field === "name" ? config.local_name : config.local_email;
    const hint =
      source === "local"
        ? `lokal: ${local || "—"} — überschreibt die globale Git-Config`
        : source === "unset"
          ? "nicht gesetzt"
          : undefined;
    return fieldRow(label, input, hint);
  };

  const dirty = gitDraftHasEdits();
  const globalPath = config.global_path ? ` (${config.global_path})` : "";
  return panel(
    "Git",
    h("div", { class: "hint" }, "Git-Identität für Commits."),
    row("name", "user.name"),
    row("email", "user.email"),
    h("div", { class: "hint" }, `schreibt in die globale Git-Config${globalPath}.`),
    state.gitError
      ? h("div", { class: "banner error settings-banner", role: "alert" }, state.gitError)
      : null,
    state.gitNotice
      ? h("div", { class: "banner settings-notice", role: "status" }, state.gitNotice)
      : null,
    h(
      "div",
      { class: "row settings-actions" },
      h(
        "span",
        { class: "grow hint" },
        state.busy > 0 ? "speichere …" : dirty ? "Änderungen noch nicht gespeichert" : "",
      ),
      h(
        "button",
        {
          class: "primary",
          "data-focus": "git:save",
          disabled: state.busy > 0 || !dirty,
          title: dirty ? "geänderte Werte in die globale Git-Config schreiben" : "keine Änderungen",
          onclick: () => {
            void saveGitConfig();
          },
        },
        "Speichern",
      ),
    ),
  );
}

function settingsHead(): HTMLElement {
  return h(
    "div",
    { class: "settings-head" },
    h("h1", {}, "Einstellungen"),
    state.version
      ? h(
          "span",
          { class: "badge version-badge", title: `Version ${versionLabel(state.version)}` },
          versionLabel(state.version),
        )
      : null,
  );
}

function banners(): (HTMLElement | null)[] {
  return [
    state.settingsError
      ? h("div", { class: "banner error settings-banner", role: "alert" }, state.settingsError)
      : null,
    state.settingsNotice
      ? h("div", { class: "banner settings-notice", role: "status" }, state.settingsNotice)
      : null,
  ];
}

export function settingsView(): HTMLElement {
  const settings = state.settings;
  const draft = state.settingsDraft;
  if (!settings || !draft) {
    return h(
      "div",
      { class: "settings-view" },
      settingsHead(),
      ...banners(),
      panel(
        "Konfiguration",
        state.settingsLoading
          ? h("div", { class: "hint" }, "lade …")
          : h("div", { class: "empty" }, "Einstellungen konnten nicht geladen werden."),
        state.settingsError
          ? h(
              "div",
              { class: "row" },
              h(
                "button",
                { "data-focus": "settings:reload", onclick: () => void loadSettings() },
                "Erneut versuchen",
              ),
            )
          : null,
      ),
      gitPanel(),
    );
  }
  return h(
    "div",
    { class: "settings-view" },
    settingsHead(),
    ...banners(),
    reposPanel(settings),
    h(
      "div",
      { class: "settings-grid" },
      h("div", { class: "settings-col" }, identityPanel(settings, draft), releasePanel(settings, draft), historyPanel(settings, draft)),
      h("div", { class: "settings-col" }, commitsPanel(settings, draft)),
    ),
    gitPanel(),
    configPanel(settings, draft),
    h(
      "datalist",
      { id: "settings-profiles" },
      ...["conventional", "angular", "atomic"].map((profile) => h("option", { value: profile })),
    ),
  );
}
