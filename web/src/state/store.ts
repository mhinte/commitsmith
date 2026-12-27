// The application state and the serialized action queue. Views read `state`,
// change it, and ask for a redraw through `requestRender()` — the renderer
// registers itself via `setRerender`, so this module never imports the view layer.

import { ApiError, api, messageOf, type Action, type RepoEntryDto, type Snapshot } from "../api";
import type { PickerState } from "../features/browser/pickerState";
import { loadRaw, saveRaw, type StoredKey } from "./persist";

export type View = "commit" | "branches" | "history";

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
}

export const state: State = {
  repos: null,
  reposMessage: null,
  snapshot: null,
  view: "commit",
  error: null,
  chosenRepo: null,
  picker: null,
  pickerSeq: 0,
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

export function act(action: Action): Promise<void> {
  return enqueue(async () => {
    try {
      state.snapshot = await api.action(action);
      state.error = null;
    } catch (error) {
      state.error = messageOf(error);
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
  } catch (error) {
    state.error = messageOf(error);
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
