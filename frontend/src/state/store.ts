// The application state and the serialized action queue. Views read `state`,
// change it, and ask for a redraw through `requestRender()` — the renderer
// registers itself via `setRerender`, so this module never imports the view layer.

import {
  ApiError,
  api,
  messageOf,
  tokenValue,
  type Action,
  type Basis,
  type BisectVerdict,
  type ConflictChoice,
  type ConflictFileDto,
  type HistoryEntryDto,
  type FormDto,
  type GitConfigDto,
  type MergePreviewDto,
  type OperationKind,
  type ReflogEntryDto,
  type RemoteResponse,
  type RepoEntryDto,
  type ResetMode,
  type SettingsDto,
  type Snapshot,
  type StashDto,
} from "../api";
import type { PickerState } from "../features/browser/pickerState";
import {
  emptyBranchWizard,
  suggestBranchAction,
  type BranchWizardField,
  type BranchWizardState,
} from "../features/branches/wizard";
import { buildPatch, newDraft, type SettingsDraft } from "../features/settings/draft";
import {
  buildGitPatch,
  newGitDraft,
  setGitDraftText as editGitDraft,
  type GitDraft,
  type GitIdentityField,
} from "../features/settings/gitConfig";
import {
  DEFAULT_DIFF_PREFS,
  moreContext,
  readDiffPrefs,
  WHOLE_FILE_CONTEXT,
  writeDiffPrefs,
  type DiffPrefs,
} from "../features/diff/prefs";
import type { FileScope } from "../features/files/fileList";
import { conflictActions } from "../features/git/helpers";
import {
  bisectActive,
  bisectMarkAction,
  bisectResetAction,
  bisectSkipAction,
  bisectStartAction,
  bisectStartBlocker,
  bisectStartText,
} from "../features/git/bisect";
import { canResolve, nextConflictPath } from "../features/git/conflict";
import { conflictFileKey, conflictPaths } from "../features/git/paths";
import { toast } from "../features/toasts/toasts";
import { loadRaw, saveRaw, type StoredKey } from "./persist";
import { clearAllDrafts, draftOf } from "./draft";
import {
  amendDraftHasContent,
  resetConfirmEnabled,
  stashMessagePayload,
} from "../features/git/helpers";
import {
  executeAction,
  integrationEnabled,
  operationCanContinue,
  previewExecuteEnabled,
  previewFocusKey,
} from "../features/git/operation";
import {
  applyTheme,
  applyThemeColor,
  readThemeMode,
  resolveTheme,
  systemPrefersDark,
  writeThemeMode,
  type Theme,
  type ThemeMode,
} from "./theme";

export type View = "overview" | "commit" | "branches" | "stashes" | "history" | "compare" | "settings";
export type MenuId = "theme" | "overflow" | "diff";
export type Connection = "offline" | "live" | "polling";

const LAST_REPO_KEY: StoredKey = "commitsmith.repo";

export interface State {
  repos: RepoEntryDto[] | null;
  reposMessage: string | null;
  snapshot: Snapshot | null;
  view: View;
  error: string | null;
  chosenRepo: string | null;
  picker: PickerState | null;
  /** Monotonic across dialog opens, so a reopened dialog ignores old answers. */
  pickerSeq: number;
  themeMode: ThemeMode;
  theme: Theme;
  menu: MenuId | null;
  /** Focus target for after the next render (menu closed, dialog dismissed). */
  pendingFocus: string | null;
  commitDetails: boolean;
  /** The client-side preview dialog of the commit message is open. */
  commitPreview: boolean;
  /** The preview dialog of the release notes (with the write button). */
  releasePreview: boolean;
  /** A config warning that stays as a dismissible banner until closed. */
  warning: string | null;
  /** Tag after a successful commit when the suggestion is tag-worthy. */
  autoTag: boolean;
  /** The manual tag waiting for confirmation: version to send + tag to show. */
  tagConfirm: { name: string; tag: string } | null;
  /** The edited tag name belongs to this suggestion (`vX.Y.Z`). */
  tagDraftFor: string;
  tagDraft: string;
  fileFilter: string;
  fileScope: FileScope;
  selectedBranch: string | null;
  historyQuery: string;
  /** Commit marked as the base of a comparison, from the history view. */
  compareBase: string | null;
  /** Edits of the open interactive-rebase commit list, keyed by commit id. */
  rebaseEdits: Record<string, { action: string; message: string }>;
  /** Local cancel flag while the server plan is still in the snapshot. */
  rebasePlanClosed: boolean;
  releaseOpen: boolean;
  /** Diff view switches, per repository (see features/diff/prefs.ts). */
  diffSideBySide: boolean;
  diffIgnoreWhitespace: boolean;
  diffContext: number | null;
  /** The file header of the open diff is folded away. */
  diffCollapsed: boolean;
  /** The server answered 401: the optional token is needed before anything works. */
  needsToken: boolean;
  tokenDialog: boolean;
  /** What is typed in the token dialog (kept on a failed validation). */
  tokenDraft: string;
  tokenError: string | null;
  /** Number of queued requests still running (drives the "lade …" bar). */
  busy: number;
  /** A repository switch is in flight; shown in the progress strip. */
  repoLoading: boolean;
  /** Human-readable label of the blocking request, if any. */
  busyLabel: string | null;
  /** Live-update connection: SSE stream, polling fallback, or neither. */
  connection: Connection;
  /** A change arrived while busy/hidden/typing; apply it as soon as possible. */
  pendingReload: boolean;
  /** The settings page: last loaded settings, draft edits and banners. */
  settings: SettingsDto | null;
  settingsDraft: SettingsDraft | null;
  settingsLoading: boolean;
  settingsError: string | null;
  settingsNotice: string | null;
  /** Bumped per settings fetch, so an older answer cannot win. */
  settingsSeq: number;
  /** Server version (from snapshot, settings or repo list; snapshot wins). */
  version: string;
  /** The Git identity block of the settings page, independent of the draft. */
  gitConfig: GitConfigDto | null;
  gitDraft: GitDraft | null;
  gitLoading: boolean;
  gitError: string | null;
  gitNotice: string | null;
  /** Bumped per git-config fetch, so an older answer cannot win. */
  gitSeq: number;
  /** A remote operation (fetch/pull/push) is running. */
  remoteBusy: boolean;
  /** The manual push confirmation: branch and upstream captured when asked. */
  remotePush: { branch: string; upstream: string | null } | null;
  /** Path of the repository waiting for the remove confirmation. */
  removeConfirm: string | null;
  /** Working-tree paths waiting for the discard confirmation. */
  discardConfirm: { paths: string[]; batch: boolean } | null;
  /** The branch wizard: open with these fields, null while closed. */
  branchWizard: BranchWizardState | null;
  /** The merge/rebase preview dialog: kind and source of the request. */
  previewDialog: { kind: OperationKind; source: string } | null;
  /** The dry-run answer shown in that dialog (null while loading). */
  preview: MergePreviewDto | null;
  /** Error of the preview or execute request, shown inside the dialog. */
  previewError: string | null;
  /** "Entwurf ersetzen?" before amend_load when the composer is not empty. */
  amendConfirm: boolean;
  /** Stash entry waiting for the drop confirmation. */
  stashConfirm: StashDto | null;
  /** Commit waiting for the cherry-pick confirmation. */
  cherryConfirm: { id: string; shortId: string } | null;
  /** The undo confirmation for the last commit. */
  undoConfirm: boolean;
  /** The reflog reset dialog: target, branch and the typed mode/word. */
  resetDialog: {
    id: string;
    shortId: string;
    branch: string;
    mode: ResetMode;
    hardText: string;
  } | null;
  /** The stash push form (client-side until the button is pressed). */
  stashMessage: string;
  stashUntracked: boolean;
  /** The conflict modal: path requested (open) plus the snapshot's conflict_file. */
  conflictDialog: { path: string; loading: boolean; error: string | null } | null;
  /** Unsaved text in the conflict modal's editor; cleared on close/resolve. */
  conflictDraft: string | null;
  /** Where the conflict modal was opened from, so closing restores the trigger. */
  conflictReturnFocus: string | null;
  /** Which banner asked "Konflikte abbrechen?": the operation or the conflict one. */
  conflictAbort: "operation" | "conflict" | null;
  /** "Bisect beenden?" before bisect_reset (from the banner or the result). */
  bisectResetConfirm: boolean;
  /** "Bisect starten?" for a History commit used as good (bad = HEAD). */
  bisectStartConfirm: { id: string; shortId: string; badShortId: string } | null;
}

const initialThemeMode = readThemeMode();

export const state: State = {
  repos: null,
  reposMessage: null,
  snapshot: null,
  view: "overview",
  error: null,
  chosenRepo: null,
  picker: null,
  pickerSeq: 0,
  themeMode: initialThemeMode,
  theme: resolveTheme(initialThemeMode, systemPrefersDark()),
  menu: null,
  pendingFocus: null,
  commitDetails: false,
  commitPreview: false,
  releasePreview: false,
  warning: null,
  autoTag: loadRaw("commitsmith.autotag") !== "0",
  tagConfirm: null,
  tagDraftFor: "",
  tagDraft: "",
  fileFilter: "",
  fileScope: "all",
  selectedBranch: null,
  historyQuery: "",
  compareBase: null,
  rebaseEdits: {},
  rebasePlanClosed: false,
  releaseOpen: true,
  diffSideBySide: DEFAULT_DIFF_PREFS.sideBySide,
  diffIgnoreWhitespace: DEFAULT_DIFF_PREFS.ignoreWhitespace,
  diffContext: DEFAULT_DIFF_PREFS.context,
  diffCollapsed: false,
  needsToken: false,
  tokenDialog: false,
  tokenDraft: "",
  tokenError: null,
  busy: 0,
  repoLoading: false,
  busyLabel: null,
  connection: "offline",
  pendingReload: false,
  settings: null,
  settingsDraft: null,
  settingsLoading: false,
  settingsError: null,
  settingsNotice: null,
  settingsSeq: 0,
  version: "",
  gitConfig: null,
  gitDraft: null,
  gitLoading: false,
  gitError: null,
  gitNotice: null,
  gitSeq: 0,
  remoteBusy: false,
  remotePush: null,
  removeConfirm: null,
  discardConfirm: null,
  branchWizard: null,
  previewDialog: null,
  preview: null,
  previewError: null,
  amendConfirm: false,
  stashConfirm: null,
  cherryConfirm: null,
  undoConfirm: false,
  resetDialog: null,
  stashMessage: "",
  stashUntracked: false,
  conflictDialog: null,
  conflictDraft: null,
  conflictReturnFocus: null,
  conflictAbort: null,
  bisectResetConfirm: false,
  bisectStartConfirm: null,
};

let rerender: () => void = () => {};

export function setRerender(render: () => void): void {
  rerender = render;
}

export function requestRender(): void {
  rerender();
}

// Actions run one after another: a field's change event fires on blur right
// before a button's click, and the button's action must see the field's result.
let chain: Promise<void> = Promise.resolve();

function enqueue(task: () => Promise<void>): Promise<void> {
  chain = chain.then(task, task);
  return chain;
}

// True while the queued task of `act()` or one of the modal helpers runs. The
// conflict modal uses it to tell "the request this modal started is running"
// from "some other request is running": it must not close (and lose its inline
// error) because an unrelated refresh happens to be in the same queue.
let actionActive = false;

let lastMessageId = 0;

// The version comes with every answer; snapshot > settings > repos.
const VERSION_RANK = { repos: 1, settings: 2, snapshot: 3 } as const;
type VersionSource = keyof typeof VERSION_RANK;
let versionSource: VersionSource | null = null;

function rememberVersion(source: VersionSource, version: string | undefined): void {
  if (!version) {
    return;
  }
  if (versionSource !== null && VERSION_RANK[source] < VERSION_RANK[versionSource]) {
    return;
  }
  versionSource = source;
  state.version = version;
}

/** A fresh session starts its own message numbering (0, then 1, 2, ...). */
function observeSnapshot(snapshot: Snapshot, freshSession: boolean): void {
  rememberVersion("snapshot", snapshot.version);
  if (freshSession) {
    clearAllDrafts();
    // A new repository never inherits the previous one's compare basis.
    state.compareBase = null;
    // Config warnings stay as a banner for the whole session; a reload brings
    // them back because the snapshot still lists them. Actions never hide them.
    const warnings = snapshot.warnings ?? [];
    state.warning = warnings.length > 0 ? warnings.join("\n") : null;
    // A message that was already there when the page opened is not news:
    // it was toasted when it happened, not on every reload.
    lastMessageId = snapshot.message_id;
  }
  if (!snapshot.message) {
    return;
  }
  // A note is toasted once: only a new message_id counts.
  if (snapshot.message_id > lastMessageId) {
    lastMessageId = snapshot.message_id;
    toast(snapshot.message, "note");
  }
}

export function openCommitPreview(): void {
  // Like the other dialogs: an open menu must not stay above the backdrop.
  state.menu = null;
  state.pendingFocus = null;
  state.commitPreview = true;
  requestRender();
}

export function closeCommitPreview(): void {
  state.commitPreview = false;
  state.pendingFocus = "commit:preview";
  requestRender();
}

export function setAutoTag(enabled: boolean): void {
  state.autoTag = enabled;
  saveRaw("commitsmith.autotag", enabled ? "1" : "0");
  requestRender();
}

export function openTagConfirm(name: string, tag: string): void {
  state.menu = null;
  state.tagConfirm = { name, tag };
  requestRender();
}

export function closeTagConfirm(): void {
  state.tagConfirm = null;
  state.pendingFocus = "tag:name";
  requestRender();
}

/** The manual tag button: the dialog is the confirmation, then create. */
export function confirmTag(): void {
  const pending = state.tagConfirm;
  if (!pending) {
    return;
  }
  state.tagConfirm = null;
  state.pendingFocus = "tag:name";
  void act({ action: "tag_create", name: pending.name });
}

/** Opens the release preview after a fresh snapshot, so `exists` is current. */
export function openReleasePreview(): Promise<void> {
  return enqueue(async () => {
    state.busy += 1;
    requestRender();
    try {
      state.snapshot = await api.snapshot();
      state.error = null;
      state.needsToken = false;
      state.menu = null;
      state.pendingFocus = null;
      state.releasePreview = true;
    } catch (error) {
      recordError(error);
    } finally {
      state.busy -= 1;
    }
    requestRender();
  });
}

export function closeReleasePreview(): void {
  state.releasePreview = false;
  state.pendingFocus = "release:preview";
  requestRender();
}

/** Writes the note; the dialog stays open when the server refuses. */
export function exportReleaseNote(): void {
  void enqueue(async () => {
    state.busy += 1;
    requestRender();
    try {
      state.snapshot = await api.action({ action: "export" });
      observeSnapshot(state.snapshot, false);
      state.error = null;
      state.needsToken = false;
      state.releasePreview = false;
      state.pendingFocus = "release:preview";
    } catch (error) {
      recordError(error);
    } finally {
      state.busy -= 1;
    }
    requestRender();
  });
}

function shouldAutoTag(snapshot: Snapshot): boolean {
  const suggestion = snapshot.tag_suggestion;
  return (
    state.autoTag &&
    suggestion !== null &&
    suggestion.bump !== "none" &&
    !suggestion.exists &&
    suggestion.on_default_branch
  );
}

export function observeExternal(snapshot: Snapshot, freshSession: boolean): void {
  observeSnapshot(snapshot, freshSession);
}

/** Runs a reload in the same queue as actions, so it never overlaps them. */
export function enqueueReload(task: () => Promise<void>): Promise<void> {
  return enqueue(task);
}

function recordError(error: unknown): void {
  state.error = messageOf(error);
  toast(state.error, "problem");
  if (error instanceof ApiError && error.status === 401) {
    state.needsToken = true;
  }
}

function actionLabel(action: Action): string {
  switch (action.action) {
    case "commit": return "Commit wird erstellt …";
    case "stage": return "Änderungen werden gestaged …";
    case "unstage": return "Änderungen werden unstaged …";
    case "stage_selection": return "Auswahl wird gestaged …";
    case "unstage_selection": return "Auswahl wird unstaged …";
    case "create_branch": return "Branch wird angelegt …";
    case "stash_push": return "Stash wird angelegt …";
    case "stash_apply": return "Stash wird angewendet …";
    case "stash_pop": return "Stash wird angewendet …";
    case "stash_drop": return "Stash wird verworfen …";
    case "refresh": return "Aktualisiere …";
    default: return "Arbeite …";
  }
}

export function act(action: Action, options?: { quiet?: boolean }): Promise<void> {
  return enqueue(async () => {
    const quiet = options?.quiet === true;
    if (!quiet) {
      actionActive = true;
      state.busy += 1;
      state.busyLabel = actionLabel(action);
      requestRender();
    }
    try {
      const committed = action.action === "commit";
      state.snapshot = await api.action(action);
      if (
        action.action === "commit" ||
        action.action === "reuse" ||
        action.action === "repair" ||
        action.action === "amend_load" ||
        action.action === "amend_cancel" ||
        action.action === "undo_last" ||
        action.action === "reset_to"
      ) {
        // The server replaced or cleared the composer: stale typed drafts
        // must not shadow the new form on the next render.
        clearAllDrafts();
      }
      observeSnapshot(state.snapshot, false);
      state.error = null;
      state.needsToken = false;
      // Automatic tag after a successful commit: only when the commits since
      // the last tag demand a bump, the tag is free and we are on the
      // default branch (the server enforces the same rule for name None).
      if (committed && shouldAutoTag(state.snapshot)) {
        state.snapshot = await api.action({ action: "tag_create", name: null });
        observeSnapshot(state.snapshot, false);
      }
    } catch (error) {
      recordError(error);
    } finally {
      if (!quiet) {
        actionActive = false;
        state.busy -= 1;
        if (state.busy === 0) {
          state.busyLabel = null;
        }
      }
    }
    requestRender();
  });
}

/**
 * Keeps the selector/list in sync after an open that may have auto-added the
 * repository to the user config (GET /api/open is the only add path).
 */
async function refreshRepoList(): Promise<void> {
  try {
    const repos = await api.repos();
    state.repos = repos.repos;
    state.reposMessage = repos.message;
    rememberVersion("repos", repos.version);
    if (state.view === "settings") {
      try {
        // A new repo may bring its own project file: values, editable flags
        // and overrides belong to the newly opened repository.
        adoptSettings(await api.settings(), false);
        // The effective Git identity may change too (local override of the repo).
        void loadGitConfig();
      } catch {
        // The open itself succeeded; keep the old page until it is reloaded.
      }
    }
  } catch {
    // The open itself succeeded; the list is refreshed on the next load.
  }
}

async function openRepoNow(path: string): Promise<void> {
  state.repoLoading = true;
  requestRender();
  try {
    state.snapshot = await api.open(path);
    observeSnapshot(state.snapshot, true);
    saveRaw(LAST_REPO_KEY, path);
    state.chosenRepo = path;
    state.error = null;
    state.needsToken = false;
    // Tool state belongs to the previous repository; never carry a typed stash
    // message, a compare basis or an open confirm dialog into the newly opened one.
    state.compareBase = null;
    state.rebaseEdits = {};
    state.rebasePlanClosed = false;
    state.stashMessage = "";
    state.stashUntracked = false;
    state.amendConfirm = false;
    state.stashConfirm = null;
    state.cherryConfirm = null;
    state.undoConfirm = false;
    state.resetDialog = null;
    state.conflictDialog = null;
    state.conflictDraft = null;
    state.conflictReturnFocus = null;
    state.conflictAbort = null;
    state.bisectResetConfirm = false;
    state.bisectStartConfirm = null;
    previewSeq += 1;
    state.previewDialog = null;
    state.preview = null;
    state.previewError = null;
    loadDiffPrefs(path);
    await refreshRepoList();
  } catch (error) {
    recordError(error);
    // The previous session stays open; the selector points back at it.
    state.chosenRepo = state.snapshot?.repo?.path ?? null;
  }
  state.repoLoading = false;
  requestRender();
}

export function openRepo(path: string): Promise<void> {
  return enqueue(() => openRepoNow(path));
}

// boot runs inside the same chain as every action: entering a token and
// clicking a button right after must not overlap with a running request.
export function boot(): Promise<void> {
  return enqueue(bootNow);
}

async function bootNow(): Promise<void> {
  // A fresh start forgets the last banner (e.g. the 401 before a token was entered).
  state.error = null;
  try {
    const repos = await api.repos();
    state.repos = repos.repos;
    state.reposMessage = repos.message;
    rememberVersion("repos", repos.version);
    state.needsToken = false;
  } catch (error) {
    recordError(error);
  }
  try {
    state.snapshot = await api.snapshot();
    observeSnapshot(state.snapshot, true);
    state.chosenRepo = state.snapshot.repo?.path ?? null;
    state.needsToken = false;
    if (state.snapshot.repo) {
      loadDiffPrefs(state.snapshot.repo.path);
    }
  } catch (error) {
    state.snapshot = null;
    // "no repository open" is the normal start; anything else is worth a banner.
    if (!(error instanceof ApiError && error.status === 409)) {
      recordError(error);
    }
  }
  const last = loadRaw(LAST_REPO_KEY);
  // Only a repo that is on the allowlist may be offered or opened; a remembered
  // path that vanished from it is dropped like any other stale value.
  const valid = (state.repos ?? []).filter((entry) => entry.error === null);
  const listedLast = valid.find((entry) => entry.path === last);
  if (!state.snapshot && listedLast) {
    await openRepoNow(listedLast.path);
    return;
  }
  state.chosenRepo = state.chosenRepo ?? listedLast?.path ?? valid[0]?.path ?? null;
  requestRender();
}

// --- Settings page (repo list + config) -------------------------------------

/** Takes a fresh SettingsDto; the draft is replaced unless unsaved edits stay. */
function adoptSettings(settings: SettingsDto, keepDraft: boolean): void {
  state.settings = settings;
  state.repos = settings.repos;
  rememberVersion("settings", settings.version);
  if (keepDraft && state.settingsDraft) {
    state.settingsDraft = {
      ...state.settingsDraft,
      base: { ...settings.values, scopes: [...settings.values.scopes] },
    };
  } else {
    state.settingsDraft = newDraft(settings.values);
  }
}

/** Opens the settings view (works without a session) and fetches fresh values. */
export function openSettings(): void {
  state.view = "settings";
  state.menu = null;
  state.pendingFocus = null;
  requestRender();
  void loadSettings();
}

export function loadSettings(): Promise<void> {
  return enqueue(async () => {
    // The Git block is independent of the config draft but reloads with the page.
    void loadGitConfig();
    state.settingsSeq += 1;
    const seq = state.settingsSeq;
    state.settingsLoading = true;
    state.settingsError = null;
    state.settingsNotice = null;
    requestRender();
    try {
      const settings = await api.settings();
      if (seq !== state.settingsSeq) {
        return;
      }
      adoptSettings(settings, false);
      state.needsToken = false;
    } catch (error) {
      if (seq !== state.settingsSeq) {
        return;
      }
      state.settingsError = messageOf(error);
      if (error instanceof ApiError && error.status === 401) {
        state.needsToken = true;
      }
    } finally {
      if (seq === state.settingsSeq) {
        state.settingsLoading = false;
      }
      requestRender();
    }
  });
}

/** Sends only the changed fields; applies the returned snapshot like actions do. */
export function saveSettings(): Promise<void> {
  return enqueue(async () => {
    const draft = state.settingsDraft;
    if (!draft) {
      return;
    }
    const { patch, problems } = buildPatch(draft);
    if (problems.length > 0) {
      state.settingsError = problems.map((problem) => problem.message).join("\n");
      state.settingsNotice = null;
      requestRender();
      return;
    }
    if (Object.keys(patch).length === 0) {
      state.settingsError = null;
      state.settingsNotice = "Keine Änderungen.";
      requestRender();
      return;
    }
    state.busy += 1;
    state.settingsError = null;
    state.settingsNotice = null;
    requestRender();
    try {
      const response = await api.saveSettings(patch);
      adoptSettings(response.settings, false);
      state.needsToken = false;
      state.settingsNotice = "Einstellungen gespeichert.";
      if (response.snapshot) {
        state.snapshot = response.snapshot;
        state.chosenRepo = response.snapshot.repo?.path ?? state.chosenRepo;
        // Same observe path as actions: message_id/toast logic stays intact and
        // the composer draft is kept (freshSession = false).
        observeSnapshot(response.snapshot, false);
      }
    } catch (error) {
      state.settingsError = messageOf(error);
      if (error instanceof ApiError && error.status === 401) {
        state.needsToken = true;
      }
    } finally {
      state.busy -= 1;
    }
    requestRender();
  });
}

export function askRemoveRepo(path: string): void {
  state.menu = null;
  state.pendingFocus = null;
  state.removeConfirm = path;
  requestRender();
}

export function cancelRemoveRepo(): void {
  const path = state.removeConfirm;
  state.removeConfirm = null;
  state.pendingFocus = path ? `settings:remove:${path}` : null;
  requestRender();
}

/** Removes the repo from list + user config; the working tree is untouched. */
export function confirmRemoveRepo(): void {
  const path = state.removeConfirm;
  if (!path) {
    return;
  }
  state.removeConfirm = null;
  const removedOpen =
    state.settings?.repos.some((entry) => entry.path === path && entry.open) ?? false;
  void enqueue(async () => {
    state.busy += 1;
    state.settingsError = null;
    state.settingsNotice = null;
    requestRender();
    try {
      const response = await api.removeRepo(path);
      adoptSettings(response.settings, true);
      state.needsToken = false;
      if (response.snapshot) {
        state.snapshot = response.snapshot;
        state.chosenRepo = response.snapshot.repo?.path ?? state.chosenRepo;
        observeSnapshot(response.snapshot, false);
      } else if (removedOpen) {
        // The open session was closed with its repository: show the empty state.
        state.snapshot = null;
        state.chosenRepo = null;
        state.view = "commit";
        clearAllDrafts();
        if (loadRaw(LAST_REPO_KEY) === path) {
          saveRaw(LAST_REPO_KEY, null);
        }
      }
      if (state.chosenRepo === path) {
        state.chosenRepo = response.settings.repos.find((entry) => entry.error === null)?.path ?? null;
      }
      state.settingsNotice = "Repository entfernt.";
      if (!response.snapshot) {
        toast("Repository entfernt", "note");
      }
    } catch (error) {
      state.settingsError = messageOf(error);
      if (error instanceof ApiError && error.status === 401) {
        state.needsToken = true;
      }
    } finally {
      state.busy -= 1;
    }
    requestRender();
  });
}

// --- Git identity block -----------------------------------------------------

function adoptGitConfig(config: GitConfigDto, keepDraft = false): void {
  state.gitConfig = config;
  if (keepDraft && state.gitDraft && gitDraftHasEdits()) {
    state.gitDraft = {
      ...state.gitDraft,
      baseName: config.name ?? "",
      baseEmail: config.email ?? "",
    };
  } else {
    state.gitDraft = newGitDraft(config);
  }
}

/** Loads the effective identity and the local overrides (works without a session). */
export function loadGitConfig(): Promise<void> {
  return enqueue(async () => {
    state.gitSeq += 1;
    const seq = state.gitSeq;
    state.gitLoading = true;
    state.gitError = null;
    requestRender();
    try {
      const config = await api.gitConfig();
      if (seq !== state.gitSeq) {
        return;
      }
      adoptGitConfig(config, true);
      state.needsToken = false;
    } catch (error) {
      if (seq !== state.gitSeq) {
        return;
      }
      state.gitError = messageOf(error);
      if (error instanceof ApiError && error.status === 401) {
        state.needsToken = true;
      }
    } finally {
      if (seq === state.gitSeq) {
        state.gitLoading = false;
      }
      requestRender();
    }
  });
}

export function setGitField(field: GitIdentityField, value: string): void {
  if (!state.gitDraft) {
    return;
  }
  editGitDraft(state.gitDraft, field, value);
  state.gitError = null;
  state.gitNotice = null;
  requestRender();
}

/** Writes only changed keys to the global config; local overrides stay. */
export function saveGitConfig(): Promise<void> {
  return enqueue(async () => {
    const draft = state.gitDraft;
    if (!draft) {
      return;
    }
    const { patch, problems } = buildGitPatch(draft);
    if (problems.length > 0) {
      state.gitError = problems.join("\n");
      state.gitNotice = null;
      requestRender();
      return;
    }
    if (Object.keys(patch).length === 0) {
      state.gitError = null;
      state.gitNotice = "Keine Änderungen.";
      requestRender();
      return;
    }
    state.busy += 1;
    state.gitError = null;
    state.gitNotice = null;
    requestRender();
    try {
      const response = await api.saveGitConfig(patch);
      adoptGitConfig(response.git_config);
      state.needsToken = false;
      const overridden =
        (patch.name !== undefined && response.git_config.name_source === "local") ||
        (patch.email !== undefined && response.git_config.email_source === "local");
      state.gitNotice = overridden
        ? "Global gespeichert — lokal überschrieben, Commits nutzen weiter den lokalen Wert."
        : "Git-Config gespeichert.";
      if (response.snapshot) {
        state.snapshot = response.snapshot;
        state.chosenRepo = response.snapshot.repo?.path ?? state.chosenRepo;
        observeSnapshot(response.snapshot, false);
      }
    } catch (error) {
      state.gitError = messageOf(error);
      if (error instanceof ApiError && error.status === 401) {
        state.needsToken = true;
      }
    } finally {
      state.busy -= 1;
    }
    requestRender();
  });
}

export function gitDraftHasEdits(): boolean {
  if (!state.gitDraft) {
    return false;
  }
  const { patch, problems } = buildGitPatch(state.gitDraft);
  return problems.length > 0 || Object.keys(patch).length > 0;
}

// --- Fetch / Pull / Push (Branches view) ------------------------------------

function remoteOperation(
  run: () => Promise<RemoteResponse>,
  fallback: string,
  label: string,
  background = false,
): Promise<void> {
  return enqueue(async () => {
    state.remoteBusy = true;
    if (!background) {
      state.busy += 1;
    }
    state.busyLabel = label;
    requestRender();
    try {
      const response = await run();
      state.snapshot = response.snapshot;
      state.chosenRepo = response.snapshot.repo?.path ?? state.chosenRepo;
      // Same observe path as actions: message_id/toast logic stays intact and
      // the composer draft is kept (freshSession = false).
      observeSnapshot(response.snapshot, false);
      state.error = null;
      state.needsToken = false;
      toast((response.message ?? "").trim() || fallback, "note");
    } catch (error) {
      recordError(error);
    } finally {
      state.remoteBusy = false;
      if (!background) {
        state.busy -= 1;
      }
      if (state.busy === 0 && !state.remoteBusy) {
        state.busyLabel = null;
      }
    }
    requestRender();
  });
}

export function remoteFetch(): Promise<void> {
  return remoteOperation(
    () => api.remoteFetch(),
    "Fetch abgeschlossen.",
    "Fetch von origin …",
    true,
  );
}

export function remotePull(): Promise<void> {
  return remoteOperation(() => api.remotePull(), "Pull abgeschlossen.", "Pull von origin …");
}

/** The push button only opens the confirmation; branch/upstream are captured. */
export function askRemotePush(): void {
  const snapshot = state.snapshot;
  const head = snapshot?.branches.find((branch) => branch.head) ?? null;
  const branch = snapshot?.repo?.branch ?? head?.name ?? "";
  state.menu = null;
  state.pendingFocus = null;
  state.remotePush = { branch, upstream: head?.upstream ?? null };
  requestRender();
}

export function cancelRemotePush(): void {
  state.remotePush = null;
  state.pendingFocus = "branch:push";
  requestRender();
}

export function confirmRemotePush(): void {
  if (!state.remotePush) {
    return;
  }
  state.remotePush = null;
  state.pendingFocus = "branch:push";
  void remoteOperation(() => api.remotePush(), "Push abgeschlossen.", "Push läuft …");
}

// --- Discard working-tree changes -------------------------------------------

function discardFocus(pending: { paths: string[]; batch: boolean }): string {
  return pending.batch ? "files:discard-all" : `file:discard:${pending.paths[0]}`;
}

/** Opens the confirmation for one file or for a batch of working-tree paths. */
export function askDiscard(paths: string[], batch = paths.length !== 1): void {
  const unique = [...new Set(paths.filter((path) => path.length > 0))];
  if (unique.length === 0) {
    return;
  }
  state.menu = null;
  state.pendingFocus = null;
  state.discardConfirm = { paths: unique, batch: batch || unique.length > 1 };
  requestRender();
}

export function cancelDiscard(): void {
  const pending = state.discardConfirm;
  state.discardConfirm = null;
  state.pendingFocus = pending ? discardFocus(pending) : null;
  requestRender();
}

/**
 * Sends the revert for the captured paths; the snapshot's note becomes the
 * toast through the usual message_id path. The trigger may disappear with the
 * discarded row, so the stable file filter takes the keyboard afterwards.
 */
export function confirmDiscard(): void {
  const pending = state.discardConfirm;
  if (!pending || pending.paths.length === 0) {
    return;
  }
  state.discardConfirm = null;
  void act({ action: "revert", paths: pending.paths }).then(() => {
    state.pendingFocus = "file-filter";
    requestRender();
  });
}

// --- Branch wizard ----------------------------------------------------------

/** Bumped per wizard open/field change; stale preview responses are dropped. */
let wizardSeq = 0;

function clearWizardPreview(): void {
  if (state.snapshot) {
    state.snapshot.branch_preview = null;
  }
}

let previewTimer: number | null = null;

/** Debounced, non-blocking branch preview: never owns the global busy overlay. */
function requestPreview(wizard: BranchWizardState, seq: number): void {
  if (previewTimer !== null) {
    window.clearTimeout(previewTimer);
    previewTimer = null;
  }
  clearWizardPreview();
  requestRender();
  if (!wizard.description.trim()) {
    return;
  }
  previewTimer = window.setTimeout(() => {
    previewTimer = null;
    void act(suggestBranchAction(wizard), { quiet: true }).then(() => {
      if (seq !== wizardSeq || state.error) {
        // A newer input, a failed request or no session: never offer a name
        // that was computed for different fields.
        clearWizardPreview();
        requestRender();
      }
    });
  }, 250);
}

function cancelPreviewTimer(): void {
  if (previewTimer !== null) {
    window.clearTimeout(previewTimer);
    previewTimer = null;
  }
}

export function openBranchWizard(): void {
  if (bisectActive(state.snapshot)) {
    return;
  }
  cancelPreviewTimer();
  state.menu = null;
  state.pendingFocus = null;
  state.branchWizard = emptyBranchWizard();
  wizardSeq += 1;
  // The dialog starts empty; the author comes from the config/snapshot.
  clearWizardPreview();
  requestRender();
}

export function closeBranchWizard(): void {
  cancelPreviewTimer();
  state.branchWizard = null;
  state.pendingFocus = "branch:wizard";
  requestRender();
}

export function setBranchWizardField(field: BranchWizardField, value: string): void {
  const wizard = state.branchWizard;
  if (!wizard) {
    return;
  }
  const updated = { ...wizard, [field]: value };
  state.branchWizard = updated;
  wizardSeq += 1;
  requestPreview(updated, wizardSeq);
}

/** Creates the previewed branch and resets the wizard. */
export function confirmBranchWizard(): void {
  const wizard = state.branchWizard;
  const name = state.snapshot?.branch_preview?.name ?? null;
  if (!wizard || !name || state.error) {
    return;
  }
  state.branchWizard = null;
  state.pendingFocus = "branch:wizard";
  void act({ action: "create_branch", name });
}

// --- Merge/Rebase preview and operation ------------------------------------

/** Bumped per preview open/close; stale answers never fill a closed dialog. */
let previewSeq = 0;

/**
 * Opens the preview modal at once and asks the server for the dry-run in a
 * temporary worktree. Nothing in the real worktree changes.
 */
export function openBranchPreview(kind: OperationKind, source: string): void {
  const snapshot = state.snapshot;
  if (!snapshot || !integrationEnabled(snapshot.operation, snapshot.conflict, state.busy > 0)) {
    return;
  }
  state.menu = null;
  state.pendingFocus = null;
  state.previewDialog = { kind, source };
  state.preview = null;
  state.previewError = null;
  previewSeq += 1;
  const seq = previewSeq;
  requestRender();
  void enqueue(async () => {
    // Closed (or reused) before the request started: nothing to show.
    if (seq !== previewSeq) {
      return;
    }
    state.busy += 1;
    requestRender();
    try {
      const answered = await api.action({ action: "branch_preview", kind, source });
      state.snapshot = answered;
      state.chosenRepo = answered.repo?.path ?? state.chosenRepo;
      observeSnapshot(answered, false);
      state.error = null;
      state.needsToken = false;
      if (seq === previewSeq) {
        state.preview = answered.preview ?? null;
        state.previewError = state.preview ? null : "Keine Vorschau erhalten.";
      }
    } catch (error) {
      if (seq === previewSeq) {
        state.previewError = messageOf(error);
      }
      recordError(error);
    } finally {
      state.busy -= 1;
      requestRender();
    }
  });
}

export function closeBranchPreview(): void {
  const pending = state.previewDialog;
  previewSeq += 1;
  state.previewDialog = null;
  state.preview = null;
  state.previewError = null;
  state.pendingFocus = pending ? previewFocusKey(pending.kind, pending.source) : null;
  requestRender();
}

/**
 * Sends branch_merge/branch_rebase with the head and source ids the preview
 * was computed for; the server answers 409 when either moved meanwhile.
 */
export function executeBranchPreview(): void {
  const pending = state.previewDialog;
  const preview = state.preview;
  if (!pending || !preview || !previewExecuteEnabled(preview, state.busy > 0)) {
    return;
  }
  // Taken before queueing: a second click before the first task runs
  // invalidates the first one, so even a failed request is sent only once.
  const seq = previewSeq + 1;
  previewSeq = seq;
  void enqueue(async () => {
    // A second click or a close before this task ran must not execute twice.
    if (seq !== previewSeq || state.previewDialog !== pending) {
      return;
    }
    state.busy += 1;
    state.previewError = null;
    requestRender();
    try {
      const answered = await api.action({
        action: executeAction(pending.kind),
        source: preview.source,
        head: preview.head,
        source_id: preview.source_id,
      });
      state.snapshot = answered;
      state.chosenRepo = answered.repo?.path ?? state.chosenRepo;
      observeSnapshot(answered, false);
      state.error = null;
      state.needsToken = false;
      if (seq === previewSeq) {
        previewSeq += 1;
        state.previewDialog = null;
        state.preview = null;
        state.previewError = null;
      }
      // A conflict hands over to the operation banner; the disabled Weiter is
      // no focus target, so prefer Abbrechen while conflicts remain.
      state.pendingFocus = answered.operation
        ? answered.operation.can_continue
          ? "operation:continue"
          : "operation:abort"
        : previewFocusKey(pending.kind, pending.source);
    } catch (error) {
      if (seq === previewSeq) {
        const message = messageOf(error);
        state.previewError = message;
        if (error instanceof ApiError && error.status === 409 && message.includes("preview is stale")) {
          // The ids are known stale: force a fresh preview before another try.
          state.preview = null;
        }
      }
      recordError(error);
    } finally {
      state.busy -= 1;
      requestRender();
    }
  });
}

/** Weiter: continue the running merge/rebase once no conflicts are left. */
export function continueOperation(): void {
  const operation = state.snapshot?.operation;
  // The modal may be showing a binary/too-large conflict: Weiter stays
  // disabled until it is closed (the page behind is inert anyway).
  if (!operation || !operationCanContinue(operation, state.busy > 0) || state.conflictDialog !== null) {
    return;
  }
  void act({ action: "operation_continue" }).then(() => {
    state.pendingFocus = state.snapshot?.operation ? "operation:continue" : `nav:${state.view}`;
    requestRender();
  });
}

/**
 * Abbrechen (operation banner): resolve or abort, everything else asks first
 * (R8b). With no conflicts a running merge/rebase is aborted at once — nothing
 * resolved can be lost, the banner text only applies when conflicts exist.
 */
export function abortOperation(): void {
  const operation = state.snapshot?.operation;
  if (!operation || state.busy > 0) {
    return;
  }
  if ((operation.conflicts?.length ?? 0) > 0 || (operation.files?.length ?? 0) > 0) {
    askConflictAbort("operation");
    return;
  }
  abortOperationNow();
}

function abortOperationNow(): void {
  void act({ action: "operation_abort" }).then(() => {
    state.pendingFocus = state.snapshot?.operation ? "operation:abort" : `nav:${state.view}`;
    requestRender();
  });
}

/** Abbrechen of the conflict banner (or the operation banner with conflicts). */
export function askConflictAbort(source: "operation" | "conflict"): void {
  if (state.busy > 0 || state.conflictAbort !== null) {
    return;
  }
  state.menu = null;
  state.pendingFocus = null;
  state.conflictAbort = source;
  requestRender();
}

/** "Abbrechen" of the abort confirmation: nothing happens, focus goes back. */
export function cancelConflictAbort(): void {
  const source = state.conflictAbort;
  state.conflictAbort = null;
  state.pendingFocus =
    source === "conflict" ? "conflict:abort" : source === "operation" ? "operation:abort" : null;
  requestRender();
}

/** "Abbrechen bestätigen": abort the merge/rebase or the cherry-pick/stash. */
export function confirmConflictAbort(): void {
  const source = state.conflictAbort;
  state.conflictAbort = null;
  if (source === "operation") {
    abortOperationNow();
    return;
  }
  if (source !== "conflict") {
    return;
  }
  const actions = state.snapshot?.conflict ? conflictActions(state.snapshot.conflict) : null;
  if (!actions) {
    requestRender();
    return;
  }
  void act({ action: actions.abortAction }).then(() => {
    state.pendingFocus = state.snapshot?.conflict ? "conflict:abort" : `nav:${state.view}`;
    requestRender();
  });
}

// --- Conflict resolution modal (R8b) ---------------------------------------

/** Bumped per modal open/close/resolve/save; answers of an older dialog are dropped. */
let conflictSeq = 0;

/** The conflict_file of the snapshot when it belongs to the open modal. */
export function conflictFileFor(path: string): ConflictFileDto | null {
  const file = state.snapshot?.conflict_file ?? null;
  return file && file.path === path ? file : null;
}

/** Open the modal for a path from a banner or file row (`returnFocus` to restore). */
export function openConflict(path: string, returnFocus: string): void {
  if (!path || state.busy > 0) {
    return;
  }
  conflictSeq += 1;
  const seq = conflictSeq;
  state.menu = null;
  state.pendingFocus = null;
  state.conflictReturnFocus = returnFocus;
  state.conflictDraft = null;
  state.conflictDialog = { path, loading: true, error: null };
  requestRender();
  void enqueue(async () => {
    if (seq !== conflictSeq || state.conflictDialog === null) {
      return;
    }
    actionActive = true;
    state.busy += 1;
    requestRender();
    try {
      const answered = await api.action({ action: "conflict_open", path });
      state.snapshot = answered;
      state.chosenRepo = answered.repo?.path ?? state.chosenRepo;
      observeSnapshot(answered, false);
      state.error = null;
      state.needsToken = false;
      if (seq === conflictSeq && state.conflictDialog !== null) {
        state.conflictDialog = { path, loading: false, error: null };
        state.pendingFocus = conflictFileKey(path);
      }
    } catch (error) {
      if (seq === conflictSeq && state.conflictDialog !== null) {
        state.conflictDialog = { ...state.conflictDialog, loading: false, error: messageOf(error) };
      }
      recordError(error);
    } finally {
      actionActive = false;
      state.busy -= 1;
      requestRender();
    }
  });
}

/** Schließen / Escape: closes the modal and restores focus to the trigger. */
export function closeConflictDialog(): void {
  if (state.conflictDialog === null) {
    return;
  }
  conflictSeq += 1;
  const returnFocus = state.conflictReturnFocus;
  state.conflictDialog = null;
  state.conflictDraft = null;
  state.conflictReturnFocus = null;
  state.pendingFocus = returnFocus;
  requestRender();
}

/** Inline message when the modal has no resolvable content (binary, too large, gone). */
function conflictResolveBlocker(file: ConflictFileDto | null): string {
  if (!file) {
    return "Die Konfliktdatei ist nicht mehr geöffnet — bitte den Konflikt erneut öffnen.";
  }
  if (file.binary) {
    return "Binärdatei — kann nicht im Browser aufgelöst werden.";
  }
  if (file.too_large) {
    return "Datei ist zu groß (über 2 MiB) — bitte im Editor auflösen.";
  }
  if (file.ours === null && file.theirs === null) {
    return "Keine Fassung vorhanden — nichts zu übernehmen.";
  }
  return "Auflösen derzeit nicht möglich.";
}

/** Whether a focus key still has a control in the current (post-answer) state. */
function focusTargetExists(key: string): boolean {
  if (key.startsWith("conflict:open:")) {
    return conflictPaths(state.snapshot).includes(key.slice("conflict:open:".length));
  }
  if (key.startsWith("conflict:resolve:")) {
    const path = key.slice("conflict:resolve:".length);
    return (state.snapshot?.files ?? []).some(
      (file) => file.path === path && (file.index === "conflicted" || file.worktree === "conflicted"),
    );
  }
  return true;
}

/**
 * Send conflict_resolve for the open file. On success the modal moves to the
 * next unresolved path (or closes and focuses the trigger, or the banner's
 * continue button when nothing is left); on failure it stays open with the
 * message inline.
 */
export function resolveConflict(choice: ConflictChoice): void {
  const dialog = state.conflictDialog;
  if (!dialog || state.busy > 0) {
    return;
  }
  const file = conflictFileFor(dialog.path);
  if (!file || !canResolve(file, false)) {
    state.conflictDialog = { ...dialog, error: conflictResolveBlocker(file) };
    requestRender();
    return;
  }
  const path = dialog.path;
  state.conflictDialog = { ...dialog, error: null };
  conflictSeq += 1;
  const mySeq = conflictSeq;
  requestRender();
  void enqueue(async () => {
    if (mySeq !== conflictSeq || state.conflictDialog === null) {
      return;
    }
    actionActive = true;
    state.busy += 1;
    requestRender();
    try {
      const answered = await api.action({ action: "conflict_resolve", path, choice });
      const next = nextConflictPath(conflictPaths(answered), path);
      state.snapshot = answered;
      state.chosenRepo = answered.repo?.path ?? state.chosenRepo;
      observeSnapshot(answered, false);
      state.error = null;
      state.needsToken = false;
      if (mySeq === conflictSeq && state.conflictDialog !== null) {
        if (next) {
          // Open the next file explicitly: the resolve answer carries no
          // conflict_file for a different path.
          const opened = await api.action({ action: "conflict_open", path: next });
          state.snapshot = opened;
          state.chosenRepo = opened.repo?.path ?? state.chosenRepo;
          observeSnapshot(opened, false);
          state.conflictDraft = null;
          state.conflictDialog = { path: next, loading: false, error: null };
          state.pendingFocus = "conflict:ours";
        } else {
          conflictSeq += 1;
          const returnFocus = state.conflictReturnFocus;
          state.conflictDialog = null;
          state.conflictReturnFocus = null;
          // The trigger may be gone with the conflict resolved: fall back to
          // the banner's Weiter, the abort button, or the current nav section.
          const fallback = answered.operation?.can_continue
            ? "operation:continue"
            : answered.operation
              ? "operation:abort"
              : answered.conflict
                ? "conflict:continue"
                : `nav:${state.view}`;
          state.pendingFocus = returnFocus && focusTargetExists(returnFocus) ? returnFocus : fallback;
        }
      }
    } catch (error) {
      if (mySeq === conflictSeq && state.conflictDialog !== null) {
        state.conflictDialog = { ...state.conflictDialog, error: messageOf(error) };
      }
      recordError(error);
    } finally {
      actionActive = false;
      state.busy -= 1;
      requestRender();
    }
  });
}

/**
 * Manuell gespeicherter Text (conflict_save): writes the work tree only and
 * refreshes the open modal; staged is with the Stage button afterwards.
 */
export function saveConflictText(path: string, text: string): void {
  const dialog = state.conflictDialog;
  if (!dialog || dialog.path !== path || state.busy > 0) {
    return;
  }
  state.conflictDialog = { ...dialog, error: null };
  conflictSeq += 1;
  const mySeq = conflictSeq;
  requestRender();
  void enqueue(async () => {
    if (mySeq !== conflictSeq || state.conflictDialog === null) {
      return;
    }
    actionActive = true;
    state.busy += 1;
    requestRender();
    try {
      const answered = await api.action({ action: "conflict_save", path, text });
      state.snapshot = answered;
      state.chosenRepo = answered.repo?.path ?? state.chosenRepo;
      observeSnapshot(answered, false);
      state.error = null;
      state.needsToken = false;
      if (mySeq === conflictSeq && state.conflictDialog !== null) {
        state.conflictDraft = null;
        state.conflictDialog = { path, loading: false, error: null };
      }
    } catch (error) {
      if (mySeq === conflictSeq && state.conflictDialog !== null) {
        state.conflictDialog = { ...state.conflictDialog, error: messageOf(error) };
      }
      recordError(error);
    } finally {
      actionActive = false;
      state.busy -= 1;
      requestRender();
    }
  });
}

/** Ask the conflict magic wand for a three-way preview of the open path. */
export function previewConflictMagic(path: string): void {
  const dialog = state.conflictDialog;
  if (!dialog || dialog.path !== path || state.busy > 0) {
    return;
  }
  conflictSeq += 1;
  const mySeq = conflictSeq;
  state.conflictDialog = { ...dialog, error: null };
  requestRender();
  void enqueue(async () => {
    if (mySeq !== conflictSeq || state.conflictDialog === null) {
      return;
    }
    actionActive = true;
    state.busy += 1;
    requestRender();
    try {
      const answered = await api.action({ action: "conflict_magic_preview", path });
      if (mySeq !== conflictSeq || state.conflictDialog === null) {
        return;
      }
      state.snapshot = answered;
      state.chosenRepo = answered.repo?.path ?? state.chosenRepo;
      observeSnapshot(answered, false);
      state.error = null;
      state.needsToken = false;
      state.conflictDialog = { path, loading: false, error: null };
      state.pendingFocus = "conflict:magic";
    } catch (error) {
      if (mySeq === conflictSeq && state.conflictDialog !== null) {
        state.conflictDialog = { ...state.conflictDialog, error: messageOf(error) };
      }
      recordError(error);
    } finally {
      actionActive = false;
      state.busy -= 1;
      requestRender();
    }
  });
}

/**
 * Apply the magic-wand result. A clean merge is staged and the modal moves to
 * the next conflict; a partial merge writes the work tree only and keeps the
 * modal open so the remaining marker block stays a human decision.
 */
export function applyConflictMagic(path: string): void {
  const dialog = state.conflictDialog;
  if (!dialog || dialog.path !== path || state.busy > 0) {
    return;
  }
  state.conflictDialog = { ...dialog, error: null };
  conflictSeq += 1;
  const mySeq = conflictSeq;
  requestRender();
  void enqueue(async () => {
    if (mySeq !== conflictSeq || state.conflictDialog === null) {
      return;
    }
    actionActive = true;
    state.busy += 1;
    requestRender();
    try {
      const answered = await api.action({ action: "conflict_magic_apply", path });
      if (mySeq !== conflictSeq || state.conflictDialog === null) {
        return;
      }
      const partial = answered.conflict_magic?.status === "conflicts";
      const next = partial ? path : nextConflictPath(conflictPaths(answered), path);
      state.snapshot = answered;
      state.chosenRepo = answered.repo?.path ?? state.chosenRepo;
      observeSnapshot(answered, false);
      state.error = null;
      state.needsToken = false;
      if (next === path) {
        state.conflictDialog = { path, loading: false, error: null };
        state.pendingFocus = "conflict:magic";
      } else if (next) {
        const opened = await api.action({ action: "conflict_open", path: next });
        state.snapshot = opened;
        state.chosenRepo = opened.repo?.path ?? state.chosenRepo;
        observeSnapshot(opened, false);
        state.conflictDraft = null;
        state.conflictDialog = { path: next, loading: false, error: null };
        state.pendingFocus = "conflict:ours";
      } else {
        conflictSeq += 1;
        const returnFocus = state.conflictReturnFocus;
        state.conflictDialog = null;
        state.conflictReturnFocus = null;
        state.conflictDraft = null;
        const fallback = answered.operation?.can_continue
          ? "operation:continue"
          : answered.operation
            ? "operation:abort"
            : answered.conflict
              ? "conflict:continue"
              : `nav:${state.view}`;
        state.pendingFocus = returnFocus && focusTargetExists(returnFocus) ? returnFocus : fallback;
      }
    } catch (error) {
      if (mySeq === conflictSeq && state.conflictDialog !== null) {
        state.conflictDialog = { ...state.conflictDialog, error: messageOf(error) };
      }
      recordError(error);
    } finally {
      actionActive = false;
      state.busy -= 1;
      requestRender();
    }
  });
}

/**
 * True while the store's own queued request runs (`act`, the conflict modal's
 * open/resolve/save). While it runs the controls of the page and the modal are
 * disabled; an external refresh that is merely queued does not count.
 */
export function conflictModalBusy(): boolean {
  return actionActive;
}

/** Same flag under its generic name: the modal disables its buttons with it. */
export function storeActionActive(): boolean {
  return actionActive;
}

// --- Bisect (R9) ------------------------------------------------------------

/** Focus target after a bisect action: the banner's next sensible control
 * (Gut while running, Beenden for a result, the current section otherwise),
 * or the given fallback when the request failed.
 */
function bisectFocusAfterAnswer(fallback: string | null = null): string {
  const bisect = state.snapshot?.bisect ?? null;
  if (bisect) {
    return bisect.running ? "bisect:good" : "bisect:reset";
  }
  if (state.error && fallback) {
    return fallback;
  }
  return `nav:${state.view}`;
}

/**
 * Gut / Schlecht: marks the checked-out commit and lets git pick the next
 * one. The server's note ("gut: <short> · noch ~N Schritte" or "erster
 * schlechter Commit: ...") is toasted through the snapshot's message_id.
 */
export function bisectMark(verdict: BisectVerdict): void {
  const snapshot = state.snapshot;
  if (!snapshot || state.busy > 0 || !snapshot.bisect?.running) {
    return;
  }
  void act(bisectMarkAction(verdict)).then(() => {
    state.pendingFocus = bisectFocusAfterAnswer();
    requestRender();
  });
}

/** Überspringen: "git bisect skip" for a commit that cannot be tested. */
export function bisectSkip(): void {
  const snapshot = state.snapshot;
  if (!snapshot || state.busy > 0 || !snapshot.bisect?.running) {
    return;
  }
  void act(bisectSkipAction()).then(() => {
    state.pendingFocus = bisectFocusAfterAnswer();
    requestRender();
  });
}

/** Beenden of the banner: always asks first ("Bisect beenden?"). */
export function askBisectReset(): void {
  if (!bisectActive(state.snapshot) || state.busy > 0) {
    return;
  }
  state.menu = null;
  state.pendingFocus = null;
  state.bisectResetConfirm = true;
  requestRender();
}

export function cancelBisectReset(): void {
  const wasVisible = bisectActive(state.snapshot);
  state.bisectResetConfirm = false;
  state.pendingFocus = wasVisible ? "bisect:reset" : `nav:${state.view}`;
  requestRender();
}

/** "Bisect beenden" confirm: bisect_reset returns to the original branch. */
export function confirmBisectReset(): void {
  if (!state.bisectResetConfirm) {
    return;
  }
  state.bisectResetConfirm = false;
  state.pendingFocus = "bisect:reset";
  void act(bisectResetAction()).then(() => {
    state.pendingFocus = bisectFocusAfterAnswer();
    requestRender();
  });
}

/** The HEAD short id the start dialog names as bad; HEAD is entries[0]. */
function headShortId(): string {
  const head = state.snapshot?.history.entries[0] ?? null;
  return head?.short_id ?? "HEAD";
}

/**
 * "Diesen Commit als gut testen" (History detail): captures the selected
 * commit and HEAD, then asks in the confirmation modal.
 */
export function askBisectStart(entry: HistoryEntryDto): void {
  const snapshot = state.snapshot;
  if (!snapshot || state.busy > 0 || !entry.id) {
    return;
  }
  const blocker = bisectStartBlocker(snapshot);
  if (blocker) {
    recordError(new Error(blocker));
    return;
  }
  state.menu = null;
  state.pendingFocus = null;
  state.bisectStartConfirm = {
    id: entry.id,
    shortId: entry.short_id || entry.id,
    badShortId: headShortId(),
  };
  requestRender();
}

export function cancelBisectStart(): void {
  const pending = state.bisectStartConfirm;
  state.bisectStartConfirm = null;
  state.pendingFocus = pending ? `history:${pending.id}` : null;
  requestRender();
}

/** "Bisect starten": bisect_start { good: selected, bad: HEAD }. */
export function confirmBisectStart(): void {
  const pending = state.bisectStartConfirm;
  if (!pending) {
    return;
  }
  state.bisectStartConfirm = null;
  const bad = state.snapshot?.history.entries[0]?.id ?? "HEAD";
  state.pendingFocus = `history:${pending.id}`;
  void act(bisectStartAction(pending.id, bad)).then(() => {
    state.pendingFocus = bisectFocusAfterAnswer(state.error ? `history:${pending.id}` : null);
    requestRender();
  });
}

/** The confirmation text of the open start dialog (see bisectStartText). */
export function bisectStartConfirmText(): string {
  const pending = state.bisectStartConfirm;
  return pending ? bisectStartText(pending.shortId, pending.badShortId) : "";
}

// --- Git tools: amend, stash, cherry-pick, undo/reset, conflict -------------

/** The composer draft, with not-yet-sent typed text taking precedence. */
function pendingForm(): FormDto | null {
  const snapshot = state.snapshot;
  if (!snapshot) {
    return null;
  }
  const form = snapshot.form;
  return {
    ...form,
    scope: draftOf("scope") ?? form.scope,
    subject: draftOf("subject") ?? form.subject,
    body: draftOf("body") ?? form.body,
    footer: draftOf("footer") ?? form.footer,
    breaking: draftOf("breaking") ?? form.breaking,
  };
}

/** Amend: direct load on an empty draft, otherwise ask before replacing it. */
export function askAmend(): void {
  const form = pendingForm();
  if (!form || state.snapshot?.conflict) {
    return;
  }
  const hasDraft =
    state.snapshot?.draft_empty === undefined
      ? amendDraftHasContent(form)
      : !state.snapshot.draft_empty;
  if (hasDraft) {
    state.menu = null;
    state.pendingFocus = null;
    state.amendConfirm = true;
    requestRender();
    return;
  }
  void act({ action: "amend_load", replace: false }).then(() => {
    if (!state.error) {
      state.pendingFocus = "subject";
      requestRender();
    }
  });
}

export function cancelAmendReplace(): void {
  state.amendConfirm = false;
  state.pendingFocus = "commit:amend";
  requestRender();
}

export function confirmAmendReplace(): void {
  state.amendConfirm = false;
  state.pendingFocus = null;
  void act({ action: "amend_load", replace: true }).then(() => {
    if (!state.error) {
      state.pendingFocus = "subject";
      requestRender();
    }
  });
}

export function cancelAmend(): void {
  void act({ action: "amend_cancel" }).then(() => {
    state.pendingFocus = "commit:amend";
    requestRender();
  });
}

export function setStashMessage(value: string): void {
  state.stashMessage = value;
}

export function setStashUntracked(value: boolean): void {
  state.stashUntracked = value;
  requestRender();
}

export function pushStash(): void {
  if (!state.snapshot || bisectActive(state.snapshot)) {
    return;
  }
  void act({
    action: "stash_push",
    message: stashMessagePayload(state.stashMessage),
    untracked: state.stashUntracked,
  }).then(() => {
    if (!state.error) {
      state.stashMessage = "";
      state.stashUntracked = false;
      requestRender();
    }
  });
}

export function askStashDrop(stash: StashDto): void {
  state.menu = null;
  state.pendingFocus = null;
  state.stashConfirm = stash;
  requestRender();
}

export function cancelStashDrop(): void {
  const pending = state.stashConfirm;
  state.stashConfirm = null;
  state.pendingFocus = pending ? `stash:drop:${pending.index}` : null;
  requestRender();
}

export function confirmStashDrop(): void {
  const pending = state.stashConfirm;
  if (!pending) {
    return;
  }
  state.stashConfirm = null;
  void act({ action: "stash_drop", index: pending.index }).then(() => {
    state.pendingFocus = "stash:push";
    requestRender();
  });
}

export function askCherryPick(id: string, shortId: string): void {
  if (!id || state.snapshot?.conflict || bisectActive(state.snapshot)) {
    return;
  }
  state.menu = null;
  state.pendingFocus = null;
  state.cherryConfirm = { id, shortId };
  requestRender();
}

export function cancelCherryPick(): void {
  const pending = state.cherryConfirm;
  state.cherryConfirm = null;
  state.pendingFocus = pending ? `history:${pending.id}` : null;
  requestRender();
}

export function confirmCherryPick(): void {
  const pending = state.cherryConfirm;
  if (!pending) {
    return;
  }
  state.cherryConfirm = null;
  void act({ action: "cherry_pick", id: pending.id }).then(() => {
    state.pendingFocus = "commit:cherry-pick";
    requestRender();
  });
}

export function askUndo(): void {
  if (!state.snapshot || state.snapshot.conflict || bisectActive(state.snapshot)) {
    return;
  }
  state.menu = null;
  state.pendingFocus = null;
  state.undoConfirm = true;
  requestRender();
}

export function cancelUndo(): void {
  state.undoConfirm = false;
  state.pendingFocus = "history:undo";
  requestRender();
}

export function confirmUndo(): void {
  state.undoConfirm = false;
  state.pendingFocus = "history:undo";
  void act({ action: "undo_last" });
}

/** Open the interactive rebase plan for rebasing the current branch onto `onto`. */
export function openRebasePlan(onto: string): void {
  if (state.busy > 0) {
    return;
  }
  state.rebasePlanClosed = false;
  void act({ action: "rebase_plan", onto }).then(() => {
    const plan = state.snapshot?.rebase_plan;
    if (!plan) {
      return;
    }
    const edits: Record<string, { action: string; message: string }> = {};
    for (const commit of plan.commits) {
      edits[commit.id] = { action: "pick", message: commit.summary };
    }
    state.rebaseEdits = edits;
    requestRender();
  });
}

export function cancelRebasePlan(): void {
  state.rebasePlanClosed = true;
  state.rebaseEdits = {};
  requestRender();
}

export function setRebaseAction(id: string, action: string): void {
  const current = state.rebaseEdits[id] ?? { action: "pick", message: "" };
  // squash without a message keeps the earlier commit message; don't prefill
  // the squashed commit's own subject as the new message.
  const message = action === "squash" && current.action !== "squash" ? "" : current.message;
  state.rebaseEdits = { ...state.rebaseEdits, [id]: { ...current, action, message } };
  requestRender();
}

export function setRebaseMessage(id: string, message: string): void {
  const current = state.rebaseEdits[id] ?? { action: "pick", message: "" };
  state.rebaseEdits = { ...state.rebaseEdits, [id]: { ...current, message } };
  requestRender();
}

export function startInteractiveRebase(): void {
  const plan = state.snapshot?.rebase_plan;
  if (!plan || state.busy > 0) {
    return;
  }
  const steps = plan.commits.map((commit) => {
    const edit = state.rebaseEdits[commit.id] ?? { action: "pick", message: "" };
    return {
      id: commit.id,
      action: edit.action as "pick" | "reword" | "squash" | "drop",
      message: edit.action === "reword" || edit.action === "squash" ? edit.message : null,
    };
  });
  void act({
    action: "rebase_interactive",
    onto: plan.onto,
    head: plan.head,
    onto_id: plan.onto_id,
    steps,
  }).then(() => {
    if (!state.snapshot?.rebase_plan) {
      state.rebaseEdits = {};
      state.rebasePlanClosed = false;
      requestRender();
    }
  });
}

export function compareCommits(base: string, target: string): void {
  void act({ action: "compare", base, target }, { quiet: true }).then(() => {
    if (state.snapshot?.compare) {
      state.view = "compare";
      requestRender();
    }
  });
}

export function openResetDialog(entry: ReflogEntryDto): void {
  if (!entry.id || state.snapshot?.conflict || bisectActive(state.snapshot)) {
    return;
  }
  state.menu = null;
  state.pendingFocus = null;
  state.resetDialog = {
    id: entry.id,
    shortId: entry.short_id,
    branch: state.snapshot?.repo?.branch ?? "HEAD",
    mode: "soft",
    hardText: "",
  };
  requestRender();
}

export function closeResetDialog(): void {
  const pending = state.resetDialog;
  state.resetDialog = null;
  state.pendingFocus = pending ? `reflog:reset:${pending.id}` : null;
  requestRender();
}

export function setResetMode(mode: ResetMode): void {
  const pending = state.resetDialog;
  if (!pending) {
    return;
  }
  state.resetDialog = { ...pending, mode };
  requestRender();
}

export function setResetHardText(text: string): void {
  const pending = state.resetDialog;
  if (!pending) {
    return;
  }
  state.resetDialog = { ...pending, hardText: text };
  requestRender();
}

export function confirmReset(): void {
  const pending = state.resetDialog;
  if (!pending || !resetConfirmEnabled(pending.mode, pending.hardText)) {
    return;
  }
  state.resetDialog = null;
  state.pendingFocus = "history:undo";
  void act({ action: "reset_to", id: pending.id, mode: pending.mode });
}

export function setTheme(mode: ThemeMode): void {
  state.themeMode = mode;
  writeThemeMode(mode);
  state.theme = applyTheme(mode);
  applyThemeColor(state.theme);
  state.menu = null;
  state.pendingFocus = "menu:theme:trigger";
  requestRender();
}

/** The OS switched light/dark while the mode is `system`. */
export function applySystemTheme(): void {
  if (state.themeMode !== "system") {
    return;
  }
  const theme = applyTheme(state.themeMode);
  applyThemeColor(theme);
  if (theme === state.theme) {
    return;
  }
  state.theme = theme;
  requestRender();
}

export function toggleMenu(id: MenuId): void {
  if (state.menu === id) {
    state.menu = null;
    state.pendingFocus = `menu:${id}:trigger`;
  } else {
    state.menu = id;
    // The renderer moves the keyboard onto the first item of the opened menu.
    state.pendingFocus = null;
  }
  requestRender();
}

export function closeMenu(): void {
  if (!state.menu) {
    return;
  }
  const id = state.menu;
  state.menu = null;
  state.pendingFocus = `menu:${id}:trigger`;
  requestRender();
}

export function openTokenDialog(): void {
  state.menu = null;
  state.pendingFocus = null;
  state.tokenDialog = true;
  state.tokenDraft = tokenValue();
  state.tokenError = null;
  requestRender();
}

export function closeTokenDialog(): void {
  state.tokenDialog = false;
  state.tokenError = null;
  state.tokenDraft = "";
  state.pendingFocus = "menu:overflow:trigger";
  requestRender();
}

// --- Diff view switches (per repository) ------------------------------------

function currentRepoPath(): string | null {
  return state.snapshot?.repo?.path ?? null;
}

export function loadDiffPrefs(repo: string): void {
  const prefs = readDiffPrefs(repo);
  state.diffSideBySide = prefs.sideBySide;
  state.diffIgnoreWhitespace = prefs.ignoreWhitespace;
  state.diffContext = prefs.context;
  state.diffCollapsed = false;
}

function saveDiffPrefs(): void {
  const repo = currentRepoPath();
  if (!repo) {
    return;
  }
  const prefs: DiffPrefs = {
    sideBySide: state.diffSideBySide,
    ignoreWhitespace: state.diffIgnoreWhitespace,
    context: state.diffContext,
  };
  writeDiffPrefs(repo, prefs);
}

export interface DiffRequestOptions {
  context: number | null;
  ignore_whitespace: boolean;
}

/** The options every diff request carries: the switches of this repository. */
export function diffOptions(): DiffRequestOptions {
  return {
    context: state.diffContext,
    ignore_whitespace: state.diffIgnoreWhitespace,
  };
}

/**
 * Asks the server for the diff the visible view is showing again, with the
 * current switches. The target follows `state.view`: the commit detail lives
 * beside the worktree diff in the snapshot, and a hidden one must not be
 * reloaded instead of the visible one.
 */
export function reloadOpenDiff(): void {
  const snapshot = state.snapshot;
  if (!snapshot) {
    return;
  }
  if (state.view === "history") {
    if (snapshot.commit?.diff) {
      void act({
        action: "history_diff",
        id: snapshot.commit.id,
        path: snapshot.commit.diff.path,
        ...diffOptions(),
      });
    }
    return;
  }
  if (snapshot.diff) {
    void act({
      action: "diff",
      path: snapshot.diff.path,
      staged: snapshot.diff.staged,
      ...diffOptions(),
    });
  }
}

function setDiffSwitch(change: () => void, reload: boolean): void {
  change();
  state.diffCollapsed = false;
  saveDiffPrefs();
  requestRender();
  if (reload) {
    reloadOpenDiff();
  }
}

export function toggleDiffSideBySide(): void {
  // Pure layout: no server round trip.
  setDiffSwitch(() => {
    state.diffSideBySide = !state.diffSideBySide;
  }, false);
}

export function toggleDiffIgnoreWhitespace(): void {
  setDiffSwitch(() => {
    state.diffIgnoreWhitespace = !state.diffIgnoreWhitespace;
  }, true);
}

export function addDiffContext(): void {
  setDiffSwitch(() => {
    state.diffContext = moreContext(state.diffContext);
  }, true);
}

export function wholeDiffFile(): void {
  setDiffSwitch(() => {
    state.diffContext = WHOLE_FILE_CONTEXT;
  }, true);
}

/**
 * A basis change clears the selected commit's detail on the server; load it
 * again right away so the row that stays selected still matches its panel.
 */
export function setHistoryBasis(basis: Basis): void {
  void act({ action: "history_basis", basis }).then(() => {
    const id = state.snapshot?.history.selected;
    if (id) {
      return act({ action: "history_select", id });
    }
    return undefined;
  });
}
