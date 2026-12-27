// The application state and the serialized action queue. Views read `state`,
// change it, and ask for a redraw through `requestRender()` — the renderer
// registers itself via `setRerender`, so this module never imports the view layer.

import { ApiError, api, messageOf, tokenValue, type Action, type RepoEntryDto, type Snapshot } from "../api";
import type { PickerState } from "../features/browser/pickerState";
import type { FileScope } from "../features/files/fileList";
import { loadRaw, saveRaw, type StoredKey } from "./persist";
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

export type View = "commit" | "branches" | "history";
export type MenuId = "theme" | "overflow";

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
  fileFilter: string;
  fileScope: FileScope;
  selectedBranch: string | null;
  historyQuery: string;
  releaseOpen: boolean;
  /** The server answered 401: the optional token is needed before anything works. */
  needsToken: boolean;
  tokenDialog: boolean;
  /** What is typed in the token dialog (kept on a failed validation). */
  tokenDraft: string;
  tokenError: string | null;
  /** Number of queued requests still running (drives the "lade …" bar). */
  busy: number;
}

const initialThemeMode = readThemeMode();

export const state: State = {
  repos: null,
  reposMessage: null,
  snapshot: null,
  view: "commit",
  error: null,
  chosenRepo: null,
  picker: null,
  pickerSeq: 0,
  themeMode: initialThemeMode,
  theme: resolveTheme(initialThemeMode, systemPrefersDark()),
  menu: null,
  pendingFocus: null,
  commitDetails: false,
  fileFilter: "",
  fileScope: "all",
  selectedBranch: null,
  historyQuery: "",
  releaseOpen: true,
  needsToken: false,
  tokenDialog: false,
  tokenDraft: "",
  tokenError: null,
  busy: 0,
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

function recordError(error: unknown): void {
  state.error = messageOf(error);
  if (error instanceof ApiError && error.status === 401) {
    state.needsToken = true;
  }
}

export function act(action: Action): Promise<void> {
  return enqueue(async () => {
    state.busy += 1;
    requestRender();
    try {
      state.snapshot = await api.action(action);
      state.error = null;
      state.needsToken = false;
    } catch (error) {
      recordError(error);
    } finally {
      state.busy -= 1;
    }
    requestRender();
  });
}

async function openRepoNow(path: string): Promise<void> {
  try {
    state.snapshot = await api.open(path);
    saveRaw(LAST_REPO_KEY, path);
    state.chosenRepo = path;
    state.error = null;
    state.needsToken = false;
  } catch (error) {
    recordError(error);
    // The previous session stays open; the selector points back at it.
    state.chosenRepo = state.snapshot?.repo?.path ?? null;
  }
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
    state.needsToken = false;
  } catch (error) {
    recordError(error);
  }
  try {
    state.snapshot = await api.snapshot();
    state.chosenRepo = state.snapshot.repo?.path ?? null;
    state.needsToken = false;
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

// --- UI state: theme, menus, dialogs ---------------------------------------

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
