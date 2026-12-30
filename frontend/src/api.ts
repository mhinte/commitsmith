// The JSON contract of the server (spiegel of crates/commitsmith-server/src/api.rs).

import { loadRaw, saveRaw } from "./state/persist";

export type Severity = "error" | "warning" | "info";
export type FieldName = "kind" | "scope" | "subject" | "body" | "footer" | "breaking";
export type Basis = "auto" | "tag" | "branch" | "recent" | "next";

export interface IssueDto {
  severity: Severity;
  field: string;
  message: string;
}

export interface TypeDto {
  name: string;
  description: string;
  emoji: string | null;
}

export interface ConfigDto {
  types: TypeDto[];
  scopes: string[];
  max_subject: number;
  recommended_subject: number;
  reference: string;
  ticket_prefix: string;
  emoji: boolean;
  co_author: boolean;
  author: string;
  branch_template: string;
}

export interface FormDto {
  kind: string;
  scope: string;
  subject: string;
  body: string;
  footer: string;
  breaking: string;
}

export interface MarkDto {
  severity: Severity;
  issues: IssueDto[];
}

export interface HistoryEntryDto {
  id: string;
  short_id: string;
  summary: string;
  kind: string | null;
  scope: string | null;
  date: string;
  author: string;
  parents?: string[];
  refs?: string[];
  mark: MarkDto | null;
}

export interface HistoryDto {
  total: number;
  selected: string | null;
  entries: HistoryEntryDto[];
}

export type BasisState =
  | { kind: "tag" }
  | { kind: "branch" }
  | { kind: "recent"; count: number };

export interface PlanDto {
  basis: BasisState | null;
  label: string | null;
  last_tag: string | null;
  headline: string;
  lines: string[];
  file_name: string;
  exists: boolean;
  can_export: boolean;
}

export interface TagSuggestionDto {
  current: string | null;
  next: string;
  bump: "major" | "minor" | "patch" | "none";
  exists: boolean;
  on_default_branch: boolean;
  prefix: string;
}

export interface BranchDto {
  name: string;
  head: boolean;
  remote: boolean;
  upstream: string | null;
  ahead: number | null;
  behind: number | null;
}

/** The live name preview of the branch wizard, built server-side. */
export interface BranchPreviewDto {
  name: string | null;
  error: string | null;
  author: string;
}

export type FileState =
  | "added"
  | "modified"
  | "deleted"
  | "renamed"
  | "copied"
  | "untracked"
  | "conflicted";

export type StagedState = "staged" | "partial" | "unstaged";

export interface FileDto {
  path: string;
  origin: string | null;
  index: FileState | null;
  worktree: FileState | null;
  staged: StagedState;
  add: number;
  del: number;
}

export interface DiffDto {
  path: string;
  staged: boolean;
  text: string;
  truncated: boolean;
}

export interface CommitFileDto {
  path: string;
  origin: string | null;
  add: number;
  del: number;
}

export interface CommitDetailDto {
  id: string;
  short_id: string;
  summary: string;
  kind: string | null;
  scope: string | null;
  date: string;
  author: string;
  body: string;
  breaking: boolean;
  merge: boolean;
  files: CommitFileDto[];
  diff: DiffDto | null;
}

export interface RepoDto {
  name: string;
  path: string;
  branch: string;
}

export interface RepoEntryDto {
  name: string;
  path: string;
  branch: string | null;
  open: boolean;
  error: string | null;
}

export interface ReposDto {
  repos: RepoEntryDto[];
  message: string | null;
  version: string;
}

/** The effective settings (defaults + user config + project config). */
export interface SettingsValues {
  author: string;
  user: string;
  prefix: string;
  profile: string;
  scopes: string[];
  ticket_prefix: string;
  reference: string;
  branch_template: string;
  emoji: boolean;
  co_author: boolean;
  co_author_name: string;
  max_subject: number;
  recommended_subject: number;
  release_tag_prefix: string;
  release_base_branch: string;
  history_depth: number;
}

export type SettingsField = keyof SettingsValues;

export type SettingsEditable = Record<SettingsField, boolean> & { repos: boolean };

export interface SettingsDto {
  values: SettingsValues;
  editable: SettingsEditable;
  overridden: string[];
  project_file: string | null;
  user_config: string;
  repos: RepoEntryDto[];
  repos_locked: boolean;
  repos_lock_reason: string | null;
  version: string;
}

export type GitConfigSource = "local" | "global" | "unset";

/** Effective git identity: local wins over global when a repo is open. */
export interface GitConfigDto {
  name: string | null;
  email: string | null;
  name_source: GitConfigSource;
  email_source: GitConfigSource;
  local_name: string;
  local_email: string;
  global_path: string;
}

/** Answer of POST /api/git-config. */
export interface GitConfigResponse {
  git_config: GitConfigDto;
  snapshot: Snapshot | null;
}

export interface GitConfigPatch {
  name?: string;
  email?: string;
}

/** Answer of POST /api/remote/fetch|pull|push. */
export interface RemoteResponse {
  snapshot: Snapshot;
  message: string;
}

/** Answer of POST /api/settings and POST /api/repos/remove. */
export interface SettingsResponse {
  settings: SettingsDto;
  snapshot: Snapshot | null;
}

export interface BrowseEntryDto {
  name: string;
  path: string;
  repo: boolean;
}

export interface BrowseDto {
  path: string;
  parent: string | null;
  repo: boolean;
  roots: string[];
  entries: BrowseEntryDto[];
}

export interface CompareDto {
  base_id: string;
  base_short: string;
  target_id: string;
  target_short: string;
  files: CommitFileDto[];
  diff?: DiffDto | null;
}

export interface StashDto {
  index: number;
  id: string;
  message: string;
}

export interface StashDetailDto {
  index: number;
  id: string;
  message: string;
  files: CommitFileDto[];
  diff?: DiffDto | null;
}

export interface ReflogEntryDto {
  id: string;
  short_id: string;
  action: string;
  summary: string;
}

export type ConflictKind = "cherry_pick" | "stash_pop" | "other";

/**
 * One unmerged file with its three stages (R8b). A side is null when the file
 * is absent there (add/add or delete/modify conflict); `binary` and `too_large`
 * block the in-browser resolution.
 */
export interface ConflictFileDto {
  path: string;
  base: string | null;
  ours: string | null;
  theirs: string | null;
  binary: boolean;
  too_large: boolean;
  /** Work-tree text (markers or last saved text) when the modal opened it. */
  text?: string | null;
}

export interface RebaseStepDto {
  id: string;
  action: "pick" | "reword" | "squash" | "drop";
  message?: string | null;
}

export interface RebasePlanDto {
  onto: string;
  onto_id: string;
  head: string;
  commits: PreviewCommitDto[];
}

export interface ConflictMagicDto {
  path: string;
  status: "clean" | "conflicts" | "blocked";
  can_apply: boolean;
  text: string | null;
  conflicts: number;
  reason: string | null;
}

export interface ConflictDto {
  kind: ConflictKind;
  summary: string;
  /** Unmerged files with their stages (server sends [] when nothing is unmerged). */
  files?: ConflictFileDto[];
}

export type OperationKind = "merge" | "rebase";

/** A merge or rebase in progress, derived from git markers on every refresh. */
export interface OperationDto {
  kind: OperationKind;
  source: string | null;
  conflicts: string[];
  can_continue: boolean;
  /** Unmerged files with their stages; same shape as ConflictDto.files. */
  files?: ConflictFileDto[];
}

/** What the conflict resolution modal may be given for resolving. */
export type ConflictChoice = "ours" | "theirs" | "both";

export interface PreviewCommitDto {
  id: string;
  short_id: string;
  summary: string;
}

/** Dry-run result of a merge or rebase, computed in a temporary worktree. */
export interface MergePreviewDto {
  kind: string;
  source: string;
  head: string;
  source_id: string;
  commits: PreviewCommitDto[];
  fast_forward: boolean;
  conflicts: string[];
  can_execute: boolean;
}

export type ResetMode = "soft" | "mixed" | "hard";

/** The commit git bisect is at right now (checked out while bisecting). */
export interface CurrentCommitDto {
  id: string;
  short_id: string;
  summary: string;
}

/** Short facts of the first bad commit, the result of a finished bisect. */
export interface ShortCommitDto {
  id: string;
  short_id: string;
  summary: string;
}

/**
 * A bisect in progress, or its result waiting for `bisect_reset`. Present
 * while git's BISECT_* markers exist; derived from them, not from a session
 * flag, so a bisect started outside the session is seen too.
 */
export interface BisectDto {
  running: boolean;
  /** The branch/commit the bisect started on (from BISECT_START). */
  original: string | null;
  current: CurrentCommitDto | null;
  /** "noch ~N Schritte" when git said so; null after a restart. */
  steps_left: number | null;
  first_bad: ShortCommitDto | null;
}

export type BisectVerdict = "good" | "bad";

export interface Snapshot {
  revision: number;
  version: string;
  repo: RepoDto | null;
  config: ConfigDto;
  form: FormDto;
  issues: IssueDto[];
  fixed: string[];
  history: HistoryDto;
  plan: PlanDto | null;
  branches: BranchDto[];
  files: FileDto[];
  diff: DiffDto | null;
  commit: CommitDetailDto | null;
  compare?: CompareDto | null;
  message: string | null;
  message_id: number;
  warnings: string[];
  tag_suggestion: TagSuggestionDto | null;
  created_tag: string | null;
  branch_preview: BranchPreviewDto | null;
  head_pushed: boolean;
  stashes: StashDto[];
  stash_detail?: StashDetailDto | null;
  reflog: ReflogEntryDto[];
  conflict: ConflictDto | null;
  /** Running merge or rebase; the operation banner replaces the conflict one. */
  operation?: OperationDto | null;
  /** The conflict file opened by conflict_open for the modal; null when closed. */
  conflict_file?: ConflictFileDto | null;
  /** The magic-wand preview for the open conflict path. */
  conflict_magic?: ConflictMagicDto | null;
  /** Last dry-run preview sent by branch_preview, cleared by other actions. */
  preview?: MergePreviewDto | null;
  /** Interactive rebase commit list while the user edits it. */
  rebase_plan?: RebasePlanDto | null;
  /** Bisect running or waiting for reset; absent/None when no bisect runs. */
  bisect?: BisectDto | null;
  amending: boolean;
  /** True while the draft has no user-written content (seeded footer aside). */
  draft_empty?: boolean;
}

export type Action =
  | { action: "set_field"; field: FieldName; value: string }
  | { action: "pick_type"; kind: string }
  | { action: "pick_scope"; scope: string }
  | { action: "reuse"; id: string }
  | { action: "repair" }
  | { action: "commit" }
  | { action: "write" }
  | { action: "history_basis"; basis: Basis }
  | { action: "history_select"; id: string }
  | {
      action: "history_diff";
      id: string;
      path: string;
      context?: number | null;
      ignore_whitespace?: boolean;
    }
  | { action: "export" }
  | { action: "checkout"; name: string }
  | { action: "create_branch"; name: string }
  | {
      action: "suggest_branch";
      kind: string;
      ticket: string | null;
      description: string;
    }
  | { action: "tag_create"; name: string | null }
  | { action: "stage"; paths: string[] }
  | { action: "unstage"; paths: string[] }
  | {
      action: "stage_selection";
      path: string;
      hunk: number;
      lines: number[];
      context?: number | null;
    }
  | {
      action: "unstage_selection";
      path: string;
      hunk: number;
      lines: number[];
      context?: number | null;
    }
  | { action: "revert"; paths: string[] }
  | {
      action: "diff";
      path: string;
      staged: boolean;
      context?: number | null;
      ignore_whitespace?: boolean;
    }
  | { action: "stash_push"; message: string | null; untracked: boolean }
  | { action: "stash_pop"; index: number }
  | { action: "stash_apply"; index: number }
  | { action: "stash_drop"; index: number }
  | {
      action: "compare";
      base: string;
      target: string;
      path?: string | null;
      context?: number | null;
      ignore_whitespace?: boolean;
    }
  | {
      action: "stash_show";
      index: number;
      path?: string | null;
      context?: number | null;
      ignore_whitespace?: boolean;
    }
  | { action: "cherry_pick"; id: string }
  | { action: "cherry_pick_continue" }
  | { action: "cherry_pick_abort" }
  | { action: "stash_pop_continue" }
  | { action: "stash_pop_abort" }
  | { action: "branch_preview"; kind: OperationKind; source: string }
  | { action: "branch_merge"; source: string; head: string; source_id: string }
  | { action: "branch_rebase"; source: string; head: string; source_id: string }
  | { action: "rebase_plan"; onto: string }
  | {
      action: "rebase_interactive";
      onto: string;
      head: string;
      onto_id: string;
      steps: RebaseStepDto[];
    }
  | { action: "operation_continue" }
  | { action: "operation_abort" }
  | { action: "conflict_open"; path: string }
  | { action: "conflict_resolve"; path: string; choice: ConflictChoice }
  | { action: "conflict_magic_preview"; path: string }
  | { action: "conflict_magic_apply"; path: string }
  | { action: "conflict_save"; path: string; text: string }
  | { action: "amend_load"; replace: boolean }
  | { action: "amend_cancel" }
  | { action: "undo_last" }
  | { action: "reset_to"; id: string; mode: ResetMode }
  | { action: "bisect_start"; good: string; bad: string }
  | { action: "bisect_mark"; verdict: BisectVerdict }
  | { action: "bisect_skip" }
  | { action: "bisect_reset" }
  | { action: "refresh" };

const TOKEN_KEY = "commitsmith.token" as const;
let token = loadRaw(TOKEN_KEY) ?? "";

/** The bearer token kept in this browser (empty in loopback mode). */
export function tokenValue(): string {
  return token;
}

let tokenListener: (() => void) | null = null;

/** Called after setToken, so the event stream can reconnect with/without auth. */
export function onTokenChanged(listener: () => void): void {
  tokenListener = listener;
}

/** Stores or clears the token; the server asks for it when bound beyond loopback. */
export function setToken(value: string): void {
  token = value.trim();
  saveRaw(TOKEN_KEY, token || null);
  tokenListener?.();
}

export class ApiError extends Error {
  readonly status: number;

  constructor(message: string, status: number) {
    super(message);
    this.name = "ApiError";
    this.status = status;
  }
}

async function request<T>(method: string, path: string, body?: unknown): Promise<T> {
  const headers: Record<string, string> = {};
  if (token) {
    headers.authorization = `Bearer ${token}`;
  }
  if (body !== undefined) {
    headers["content-type"] = "application/json";
  }
  const response = await fetch(path, {
    method,
    headers,
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const text = await response.text();
  let data: unknown = null;
  try {
    data = text ? JSON.parse(text) : null;
  } catch {
    data = null;
  }
  if (!response.ok) {
    const message =
      data && typeof data === "object" && "error" in data && typeof (data as { error: unknown }).error === "string"
        ? (data as { error: string }).error
        : `HTTP ${response.status}`;
    throw new ApiError(message, response.status);
  }
  return data as T;
}

export const api = {
  repos: () => request<ReposDto>("GET", "/api/repos"),
  browse: (path?: string) =>
    request<BrowseDto>(
      "GET",
      path ? `/api/browse?path=${encodeURIComponent(path)}` : "/api/browse",
    ),
  snapshot: () => request<Snapshot>("GET", "/api/snapshot"),
  open: (repo: string) => request<Snapshot>("POST", "/api/open", { repo }),
  action: (action: Action) => request<Snapshot>("POST", "/api/action", action),
  settings: () => request<SettingsDto>("GET", "/api/settings"),
  saveSettings: (patch: Partial<SettingsValues>) =>
    request<SettingsResponse>("POST", "/api/settings", { patch }),
  removeRepo: (path: string) =>
    request<SettingsResponse>("POST", "/api/repos/remove", { path }),
  gitConfig: () => request<GitConfigDto>("GET", "/api/git-config"),
  saveGitConfig: (patch: GitConfigPatch) =>
    request<GitConfigResponse>("POST", "/api/git-config", { patch }),
  remoteFetch: (remote?: string) =>
    request<RemoteResponse>(
      "POST",
      "/api/remote/fetch",
      remote ? { remote } : {},
    ),
  remotePull: () => request<RemoteResponse>("POST", "/api/remote/pull", {}),
  remotePush: () => request<RemoteResponse>("POST", "/api/remote/push", {}),
};

export function messageOf(error: unknown): string {
  if (error instanceof ApiError) {
    return error.message;
  }
  if (error instanceof Error) {
    return error.message;
  }
  return String(error);
}
