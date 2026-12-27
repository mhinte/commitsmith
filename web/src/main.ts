import "./style.css";
import {
  ApiError,
  api,
  messageOf,
  setToken,
  tokenValue,
  type BrowseDto,
  type Action,
  type Basis,
  type BranchDto,
  type FieldName,
  type FileDto,
  type FormDto,
  type HistoryEntryDto,
  type IssueDto,
  type RepoEntryDto,
  type Snapshot,
} from "./api";
import { clear, h } from "./dom";

type View = "commit" | "branches" | "history";

const LAST_REPO_KEY = "commitsmith.repo";

interface State {
  repos: RepoEntryDto[] | null;
  reposMessage: string | null;
  snapshot: Snapshot | null;
  view: View;
  error: string | null;
  chosenRepo: string | null;
}

const state: State = {
  repos: null,
  reposMessage: null,
  snapshot: null,
  view: "commit",
  error: null,
  chosenRepo: null,
};

const root = document.querySelector<HTMLElement>("#app");
if (!root) {
  throw new Error("#app is missing");
}
const app = root;

// --- state changes ---------------------------------------------------------

// Actions run one after another: a field's change event fires on blur right
// before a button's click, and the button's action must see the field's result.
let chain: Promise<void> = Promise.resolve();

function enqueue(task: () => Promise<void>): Promise<void> {
  chain = chain.then(task, task);
  return chain;
}

function act(action: Action): Promise<void> {
  return enqueue(async () => {
    try {
      state.snapshot = await api.action(action);
      state.error = null;
    } catch (error) {
      state.error = messageOf(error);
    }
    render();
  });
}

async function openRepoNow(path: string): Promise<void> {
  try {
    state.snapshot = await api.open(path);
    localStorage.setItem(LAST_REPO_KEY, path);
    state.chosenRepo = path;
    state.error = null;
  } catch (error) {
    state.error = messageOf(error);
  }
  render();
}

function openRepo(path: string): Promise<void> {
  return enqueue(() => openRepoNow(path));
}

// boot runs inside the same chain as every action: entering a token and
// clicking a button right after must not overlap with a running request.
function boot(): Promise<void> {
  return enqueue(bootNow);
}

async function bootNow(): Promise<void> {
  // A fresh start forgets the last banner (e.g. the 401 before a token was entered).
  state.error = null;
  try {
    const repos = await api.repos();
    state.repos = repos.repos;
    state.reposMessage = repos.message;
  } catch (error) {
    state.error = messageOf(error);
  }
  try {
    state.snapshot = await api.snapshot();
    state.chosenRepo = state.snapshot.repo?.path ?? null;
  } catch (error) {
    state.snapshot = null;
    // "no repository open" is the normal start; anything else is worth a banner.
    if (!(error instanceof ApiError && error.status === 409)) {
      state.error = messageOf(error);
    }
  }
  const last = localStorage.getItem(LAST_REPO_KEY);
  // Only a repo that is on the allowlist may be offered or opened; a remembered
  // path that vanished from it is dropped like any other stale value.
  const valid = (state.repos ?? []).filter((entry) => entry.error === null);
  const listedLast = valid.find((entry) => entry.path === last);
  if (!state.snapshot && listedLast) {
    await openRepoNow(listedLast.path);
    return;
  }
  state.chosenRepo = state.chosenRepo ?? listedLast?.path ?? valid[0]?.path ?? null;
  render();
}

// --- repository dialog -------------------------------------------------------

interface PickerState {
  data: BrowseDto | null;
  error: string | null;
  loading: boolean;
  /** What the path field shows: the typed value until a listing succeeds. */
  input: string;
}

let picker: PickerState | null = null;
/** Guards against an older listing answer overwriting a newer one. */
let browseSeq = 0;

// The dialog lists directories inside the server's browse roots. Listings are
// read-only and go straight to the API; opening a picked repo uses openRepo.
async function openPicker(): Promise<void> {
  picker = { data: null, error: null, loading: true, input: "" };
  render();
  await browseTo(null);
}

async function browseTo(path: string | null): Promise<void> {
  const seq = ++browseSeq;
  const requested = path ?? picker?.input ?? "";
  picker = { data: picker?.data ?? null, error: null, loading: true, input: requested };
  render();
  try {
    const data = await api.browse(path ?? undefined);
    if (seq === browseSeq && picker) {
      picker = { data, error: null, loading: false, input: data.path };
    }
  } catch (error) {
    if (seq === browseSeq && picker) {
      picker = {
        data: picker.data,
        error: messageOf(error),
        loading: false,
        input: requested,
      };
    }
  }
  render();
}

function closePicker(): void {
  picker = null;
  render();
}

function openPicked(path: string): void {
  picker = null;
  render();
  void openRepo(path);
}

function pickerView(): HTMLElement {
  const current = picker?.data ?? null;
  const pathInput = h("input", {
    type: "text",
    class: "grow",
    "data-focus": "picker-path",
    placeholder: "/pfad/zum/repo",
    value: picker?.input || current?.path || "",
    onkeydown: (event: KeyboardEvent) => {
      if (event.key === "Enter") {
        event.preventDefault();
        const value = (event.target as HTMLInputElement).value.trim();
        if (value) {
          void browseTo(value);
        }
      }
    },
  });
  const up = h(
    "button",
    {
      disabled: !current?.parent,
      onclick: () => {
        const parent = picker?.data?.parent;
        if (parent) {
          void browseTo(parent);
        }
      },
    },
    "↑ Übergeordnet",
  );
  const go = h(
    "button",
    {
      onclick: () => {
        const value = pathInput.value.trim();
        if (value) {
          void browseTo(value);
        }
      },
    },
    "Anzeigen",
  );
  const roots = h(
    "div",
    { class: "row roots" },
    ...(current?.roots ?? []).map((root) =>
      h(
        "button",
        { class: "chip", title: `zu ${root} springen`, onclick: () => void browseTo(root) },
        root.split(/[\\/]/).filter(Boolean).pop() ?? root,
      ),
    ),
  );
  const rows = h("div", { class: "list picker-list" });
  for (const entry of current?.entries ?? []) {
    rows.append(
      h(
        "button",
        {
          class: "list-row",
          title: `in ${entry.name} wechseln`,
          onclick: () => void browseTo(entry.path),
        },
        h("span", { class: "grow" }, `📁 ${entry.name}`),
        entry.repo ? h("span", { class: "badge accent" }, "Repo") : null,
      ),
    );
  }
  if (current && current.entries.length === 0) {
    rows.append(h("div", { class: "empty" }, "keine Unterordner"));
  }
  const note = picker?.error
    ? h("div", { class: "banner error" }, picker.error)
    : picker?.loading
      ? h("div", { class: "hint" }, "lade …")
      : null;
  const footer = h(
    "div",
    { class: "row" },
    current?.repo
      ? h("span", { class: "badge accent" }, "Repository")
      : h("span", { class: "muted" }, "kein Repository"),
    h("span", { class: "grow" }),
    h("button", { onclick: closePicker }, "Abbrechen"),
    h(
      "button",
      {
        class: "primary",
        disabled: !current?.repo,
        title: current?.repo ? "diesen Ordner als Repository öffnen" : "hier liegt kein Repository",
        onclick: () => {
          const path = picker?.data?.path;
          if (path) {
            openPicked(path);
          }
        },
      },
      "Öffnen",
    ),
  );
  const backdrop = h(
    "div",
    {
      class: "modal-backdrop",
      onclick: (event: MouseEvent) => {
        if (event.target === event.currentTarget) {
          closePicker();
        }
      },
    },
    h(
      "div",
      { class: "modal", role: "dialog", "aria-modal": "true", "aria-labelledby": "picker-title" },
      h(
        "div",
        { class: "modal-head" },
        h("h2", { id: "picker-title" }, "Repository wählen"),
        h("button", { class: "close", title: "Schließen (Esc)", onclick: closePicker }, "×"),
      ),
      h("div", { class: "row" }, up, pathInput, go),
      roots,
      note,
      rows,
      h(
        "div",
        { class: "hint" },
        "Nur Ordner innerhalb der Suchwurzeln erscheinen; versteckte Ordner (mit Punkt) per Pfad anspringen.",
      ),
      footer,
    ),
  );
  return backdrop;
}

// --- pieces -----------------------------------------------------------------

function panel(title: string, ...children: (Node | string | null)[]): HTMLElement {
  return h("div", { class: "panel" }, h("h2", {}, title), ...children);
}

function fieldRow(label: string, input: HTMLElement, hint?: string): HTMLElement {
  return h(
    "div",
    { class: "field" },
    h("label", { for: input.id || undefined }, label),
    h("div", {}, input, hint ? h("div", { class: "hint" }, hint) : null),
  );
}

function textField(field: FieldName, value: string, multiline = false): HTMLElement {
  const onchange = (event: Event) => {
    const value = (event.target as HTMLInputElement | HTMLTextAreaElement).value;
    void act({ action: "set_field", field, value });
  };
  // `id` lets the label point at the field; `data-focus` lets render() put the
  // keyboard back after the whole view was rebuilt from the new snapshot.
  const id = `field-${field}`;
  if (multiline) {
    return h("textarea", {
      id,
      "data-focus": field,
      rows: field === "body" ? 5 : 2,
      value,
      onchange,
    });
  }
  return h("input", { id, "data-focus": field, type: "text", value, onchange });
}

function issueList(issues: IssueDto[]): HTMLElement {
  if (issues.length === 0) {
    return h("ul", { class: "issues" }, h("li", { class: "sev-info" }, "keine Befunde"));
  }
  return h(
    "ul",
    { class: "issues" },
    ...issues.map((issue) =>
      h(
        "li",
        { class: `sev-${issue.severity}` },
        `${issue.severity} · ${issue.field} · ${issue.message}`,
      ),
    ),
  );
}

function previewText(form: FormDto): string {
  const kind = form.kind.trim();
  const scope = form.scope.trim();
  const bang = form.breaking.trim() ? "!" : "";
  const header = `${kind}${scope ? `(${scope})` : ""}${bang}: ${form.subject.trim()}`;
  const parts = [header];
  if (form.body.trim()) {
    parts.push(form.body.trim());
  }
  if (form.breaking.trim()) {
    parts.push(`BREAKING CHANGE: ${form.breaking.trim()}`);
  }
  if (form.footer.trim()) {
    parts.push(form.footer.trim());
  }
  return parts.join("\n\n");
}

// --- header + nav -----------------------------------------------------------

function header(): HTMLElement {
  const repos = state.repos ?? [];
  const select = h("select", {
    "data-focus": "repo",
    onchange: (event: Event) => {
      state.chosenRepo = (event.target as HTMLSelectElement).value;
    },
  });
  for (const repo of repos) {
    const label = repo.error
      ? `${repo.name} — ${repo.error}`
      : `${repo.name}${repo.branch ? ` (${repo.branch})` : ""}${repo.open ? " · offen" : ""}`;
    select.append(
      h(
        "option",
        { value: repo.path, disabled: repo.error !== null },
        label,
      ),
    );
  }
  if (repos.length === 0) {
    select.append(h("option", { value: "" }, "keine Repositories"));
  }
  // A repo picked in the dialog need not be on the allowlist; show it anyway.
  // A repo picked in the dialog need not be on the allowlist; show it anyway.
  // The server compares paths canonically for `open`, so a differently spelled
  // allowlist entry of the same repo is not listed twice.
  const openRepoInfo = state.snapshot?.repo ?? null;
  if (openRepoInfo && !repos.some((repo) => repo.open)) {
    select.append(
      h(
        "option",
        { value: openRepoInfo.path },
        `${openRepoInfo.name} (${openRepoInfo.branch}) · offen`,
      ),
    );
  }
  if (
    state.chosenRepo &&
    (repos.some((repo) => repo.path === state.chosenRepo) ||
      openRepoInfo?.path === state.chosenRepo)
  ) {
    select.value = state.chosenRepo;
  }
  const openButton = h(
    "button",
    {
      class: "primary",
      disabled: !state.chosenRepo,
      onclick: () => {
        if (state.chosenRepo) {
          void openRepo(state.chosenRepo);
        }
      },
    },
    "Öffnen",
  );
  const pickButton = h(
    "button",
    {
      onclick: () => {
        void openPicker();
      },
    },
    "Repo wählen…",
  );
  const refresh = h(
    "button",
    {
      disabled: !state.snapshot,
      onclick: () => {
        void act({ action: "refresh" });
      },
    },
    "Aktualisieren",
  );
  // Optional bearer token: only a server bound beyond loopback asks for it.
  // Saving it reloads the repos and snapshot, so a 401 banner clears at once.
  const tokenInput = h("input", {
    type: "password",
    class: "token",
    "data-focus": "token",
    placeholder: "Token",
    title: "Bearer-Token für den LAN-Betrieb; bleibt in diesem Browser gespeichert",
    value: tokenValue(),
    onchange: (event: Event) => {
      const raw = (event.target as HTMLInputElement).value.trim();
      if (raw && !/^[\x21-\x7e]+$/.test(raw)) {
        state.error = "Token: nur sichtbares ASCII (Buchstaben, Ziffern, - . _ ~ + / =)";
        render();
        return;
      }
      setToken(raw);
      void boot();
    },
  });
  const info = state.snapshot?.repo
    ? `${state.snapshot.repo.name} · ${state.snapshot.repo.branch} · rev ${state.snapshot.revision}`
    : "kein Repo offen";
  return h(
    "header",
    {},
    h("h1", {}, "commitsmith"),
    select,
    openButton,
    pickButton,
    refresh,
    tokenInput,
    h("span", { class: "repo-info" }, info),
  );
}

function nav(): HTMLElement {
  const views: [View, string][] = [
    ["commit", "Commit"],
    ["branches", "Branches"],
    ["history", "History"],
  ];
  return h(
    "nav",
    {},
    ...views.map(([view, label]) =>
      h(
        "button",
        {
          class: state.view === view ? "active" : "",
          disabled: !state.snapshot,
          onclick: () => {
            state.view = view;
            render();
          },
        },
        label,
      ),
    ),
  );
}

// --- commit view ------------------------------------------------------------

function commitView(snapshot: Snapshot): HTMLElement {
  const form = snapshot.form;
  const config = snapshot.config;

  const typeSelect = h(
    "select",
    {
      id: "field-type",
      "data-focus": "type",
      onchange: (event: Event) => {
        void act({ action: "pick_type", kind: (event.target as HTMLSelectElement).value });
      },
    },
    ...config.types.map((type) => h("option", { value: type.name, title: type.description }, type.name)),
  );
  typeSelect.value = form.kind;

  const scopes = h("datalist", { id: "scopes" }, ...config.scopes.map((scope) => h("option", { value: scope })));
  const scopeInput = textField("scope", form.scope);
  scopeInput.setAttribute("list", "scopes");

  const formPanel = panel(
    "Nachricht",
    fieldRow("type", typeSelect, config.types.find((type) => type.name === form.kind)?.description ?? ""),
    fieldRow("scope", scopeInput, config.scopes.length > 0 ? "Vorschläge aus der Konfiguration" : "optional"),
    scopes,
    fieldRow("subject", textField("subject", form.subject), `max ${config.max_subject}, empfohlen ${config.recommended_subject}`),
    fieldRow("body", textField("body", form.body, true)),
    fieldRow("breaking", textField("breaking", form.breaking, true), "optional"),
    fieldRow("footer", textField("footer", form.footer), `z. B. ${config.reference} ABC-12`),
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

  const actionsPanel = panel(
    "Prüfen und abschließen",
    issueList(snapshot.issues),
    snapshot.fixed.length > 0
      ? h("div", { class: "hint" }, `Repariert: ${snapshot.fixed.join(", ")}`)
      : null,
    h(
      "div",
      { class: "row" },
      h(
        "button",
        {
          onclick: () => {
            void act({ action: "repair" });
          },
        },
        "Reparieren",
      ),
      h(
        "button",
        {
          onclick: () => {
            void act({ action: "write" });
          },
        },
        "Nur schreiben",
      ),
      h(
        "button",
        {
          class: "primary",
          onclick: () => {
            void act({ action: "commit" });
          },
        },
        "Commit",
      ),
    ),
    h("div", { class: "row" }, reuseSelect),
    h("h2", { class: "subhead" }, "Vorschau"),
    h("pre", {}, previewText(form)),
  );

  return h("div", { class: "split" }, formPanel, actionsPanel);
}

// --- branches view ----------------------------------------------------------

function syncBadge(branch: BranchDto): string | null {
  if (branch.ahead === null || branch.behind === null) {
    return null;
  }
  if (branch.ahead === 0 && branch.behind === 0) {
    return "✓";
  }
  return `↑${branch.ahead}↓${branch.behind}`;
}

function branchesView(snapshot: Snapshot): HTMLElement {
  const branches = h(
    "div",
    { class: "list" },
    ...snapshot.branches.map((branch) => {
      const sync = syncBadge(branch);
      return h(
        "button",
        {
          class: "list-row",
          disabled: branch.head,
          title: branch.head ? "aktueller Branch" : `zu ${branch.name} wechseln`,
          onclick: () => {
            void act({ action: "checkout", name: branch.name });
          },
        },
        h("span", { class: branch.head ? "badge accent" : "badge" }, branch.head ? "●" : " "),
        h("span", { class: "grow" }, branch.name),
        branch.remote ? h("span", { class: "badge" }, "remote") : null,
        sync ? h("span", { class: "badge" }, sync) : null,
      );
    }),
  );
  if (snapshot.branches.length === 0) {
    branches.append(h("div", { class: "empty" }, "keine Branches"));
  }

  const createInput = h("input", {
    type: "text",
    "data-focus": "create-branch",
    placeholder: "neuer Branch, z. B. feat/TICKET-1/add-a-thing",
  });
  const createRow = h(
    "div",
    { class: "row" },
    createInput,
    h(
      "button",
      {
        onclick: () => {
          const name = createInput.value.trim();
          if (name) {
            void act({ action: "create_branch", name });
          }
        },
      },
      "Anlegen",
    ),
  );

  const files = h(
    "div",
    { class: "list" },
    ...snapshot.files.map((file: FileDto) => {
      const paths = file.origin ? [file.origin, file.path] : [file.path];
      const label = file.origin ? `${file.origin} → ${file.path}` : file.path;
      const badgeClass = file.staged === "staged" ? "badge staged" : file.staged === "partial" ? "badge partial" : "badge";
      const loadDiff = () => {
        void act({ action: "diff", path: file.path, staged: file.index !== null });
      };
      return h(
        "div",
        { class: "row" },
        h("span", { class: badgeClass }, file.staged),
        h(
          "button",
          { class: "list-row", onclick: loadDiff, title: "Diff laden" },
          h("span", { class: "grow" }, label),
        ),
        file.staged !== "staged"
          ? h(
              "button",
              {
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
                onclick: () => {
                  void act({ action: "unstage", paths });
                },
              },
              "Unstage",
            )
          : null,
      );
    }),
  );
  if (snapshot.files.length === 0) {
    files.append(h("div", { class: "empty" }, "keine Änderungen"));
  }

  const diffPanel = snapshot.diff
    ? panel(
        `Diff · ${snapshot.diff.path} (${snapshot.diff.staged ? "index" : "worktree"})`,
        snapshot.diff.text.trim()
          ? h("pre", {}, snapshot.diff.text)
          : h("div", { class: "empty" }, "kein Unterschied (z. B. neue, noch ungetrackte Datei)"),
      )
    : panel("Diff", h("div", { class: "empty" }, "Datei anklicken, um den Diff zu laden"));

  return h(
    "div",
    {},
    h("div", { class: "split" }, panel("Branches", branches, createRow), panel("Dateien", files)),
    diffPanel,
  );
}

// --- history view -----------------------------------------------------------

function entryLabel(entry: HistoryEntryDto): string {
  const kind = entry.kind ? (entry.scope ? `${entry.kind}(${entry.scope})` : entry.kind) : "plain";
  return `${entry.short_id}  ${kind}  ${entry.summary}`;
}

function historyView(snapshot: Snapshot): HTMLElement {
  const bases: [Basis, string][] = [
    ["auto", "auto"],
    ["tag", "seit Tag"],
    ["branch", "Branch"],
    ["recent", "letzte 20"],
    ["next", "weiter"],
  ];
  const active = snapshot.plan?.basis?.kind ?? null;
  const basisRow = h(
    "div",
    { class: "row" },
    ...bases.map(([basis, label]) =>
      h(
        "button",
        {
          class: basis === active ? "primary" : "",
          onclick: () => {
            void act({ action: "history_basis", basis });
          },
        },
        label,
      ),
    ),
    h(
      "button",
      {
        onclick: () => {
          void act({ action: "export" });
        },
      },
      "Notiz exportieren",
    ),
  );

  const list = h(
    "div",
    { class: "list" },
    ...snapshot.history.entries.map((entry) => {
      const mark = entry.mark ? entry.mark.severity : "—";
      const severity = entry.mark ? entry.mark.severity : "info";
      return h(
        "button",
        {
          class: `list-row${snapshot.history.selected === entry.id ? " selected" : ""}`,
          onclick: () => {
            void act({ action: "history_select", id: entry.id });
          },
        },
        h("span", { class: `badge sev-${severity}` }, mark),
        h("span", { class: "grow" }, entryLabel(entry)),
        h("span", { class: "muted" }, entry.date),
      );
    }),
  );
  if (snapshot.history.entries.length === 0) {
    list.append(h("div", { class: "empty" }, "keine Commits"));
  }

  const plan = snapshot.plan
    ? panel(
        `Release-Plan${snapshot.plan.label ? ` · ${snapshot.plan.label}` : ""}`,
        h("div", { class: "hint" }, snapshot.plan.headline),
        h("pre", {}, snapshot.plan.lines.join("\n")),
      )
    : panel("Release-Plan", h("div", { class: "empty" }, "kein Plan"));

  return h(
    "div",
    {},
    h("div", { class: "panel" }, basisRow),
    h("div", { class: "split" }, panel(`History (${snapshot.history.total})`, list), plan),
  );
}

// --- render -----------------------------------------------------------------

function render(): void {
  // Rebuilding the view replaces every input; remember which one had the
  // keyboard and where its caret was, and put both back afterwards.
  const active = document.activeElement;
  const focusKey = active instanceof HTMLElement ? active.dataset.focus : undefined;
  const caret = (element: Element | null) =>
    element instanceof HTMLInputElement || element instanceof HTMLTextAreaElement
      ? [element.selectionStart, element.selectionEnd]
      : null;
  const selection = caret(active);
  clear(app);
  // While the dialog is open the page behind it is inert: no Tab stops, no clicks.
  const page = h("div", { class: "page" }, header(), nav());
  if (state.error) {
    page.append(h("div", { class: "banner error" }, state.error));
  }
  const main = h("main");
  if (!state.snapshot) {
    const message =
      state.repos !== null && state.repos.length === 0
        ? `${state.reposMessage ?? "no repositories configured"} — wähle eins über „Repo wählen…“.`
        : "Wähle oben ein Repository und drücke Öffnen.";
    main.append(
      panel(
        "Repository",
        h("div", {}, message),
        h(
          "div",
          { class: "hint" },
          "Repos kommen aus repos = [...] in der User-Config, aus --repos / --repo oder über den Dialog „Repo wählen…“.",
        ),
      ),
    );
  } else {
    const snapshot = state.snapshot;
    if (snapshot.message) {
      main.append(panel("Meldung", h("pre", {}, snapshot.message)));
    }
    if (state.view === "commit") {
      main.append(commitView(snapshot));
    } else if (state.view === "branches") {
      main.append(branchesView(snapshot));
    } else {
      main.append(historyView(snapshot));
    }
  }
  page.append(main);
  if (picker) {
    page.setAttribute("inert", "");
  }
  app.append(page);
  if (focusKey) {
    const again = app.querySelector<HTMLElement>(`[data-focus="${focusKey}"]`);
    if (again) {
      again.focus({ preventScroll: true });
      const restored = caret(again);
      if (again instanceof HTMLInputElement || again instanceof HTMLTextAreaElement) {
        const start = selection?.[0] ?? restored?.[0] ?? null;
        const end = selection?.[1] ?? start;
        if (start !== null && end !== null) {
          try {
            again.setSelectionRange(start, end);
          } catch {
            // Selects and number inputs have no text selection; focus is enough.
          }
        }
      }
    }
  }
  if (picker) {
    app.append(pickerView());
    // The dialog takes the keyboard: its path field unless focus already sits
    // on a control inside the modal (after a listing, the old node is gone).
    const field = app.querySelector<HTMLElement>('[data-focus="picker-path"]');
    const inside = app.querySelector(".modal")?.contains(document.activeElement) ?? false;
    if (field && !inside) {
      field.focus({ preventScroll: true });
    }
  }
}

document.addEventListener("keydown", (event) => {
  if (event.key === "Escape" && picker) {
    event.preventDefault();
    closePicker();
  }
});

if ("serviceWorker" in navigator) {
  window.addEventListener("load", () => {
    navigator.serviceWorker.register("/sw.js").catch(() => {
      // The app works without the shell cache; localhost is a secure context.
    });
  });
}

void boot();
