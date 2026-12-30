//! The JSON contract of the server.
//!
//! Domain types stay serde-free; these DTOs are the wire format: snake_case,
//! stable field names, only ever grown by adding fields.

use commitsmith_core::application::Field;
use commitsmith_core::application::history::LogMark;
use commitsmith_core::domain::commit::Commit;
use commitsmith_core::domain::history::PastCommit;
use commitsmith_core::domain::validate::{Issue, Severity};
use commitsmith_core::domain::workspace::{BranchOverview, ChangedFile, FileState};
use commitsmith_core::infrastructure::git_config::GitConfig;
use serde::{Deserialize, Serialize};

/// What every error answer carries: `{"error": "..."}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorBody {
    pub error: String,
}

impl ErrorBody {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            error: message.into(),
        }
    }
}

/// The three severities the linter knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeverityDto {
    Error,
    Warning,
    Info,
}

impl From<Severity> for SeverityDto {
    fn from(severity: Severity) -> Self {
        match severity {
            Severity::Error => Self::Error,
            Severity::Warning => Self::Warning,
            Severity::Info => Self::Info,
        }
    }
}

/// One lint finding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IssueDto {
    pub severity: SeverityDto,
    pub field: String,
    pub message: String,
}

impl From<&Issue> for IssueDto {
    fn from(issue: &Issue) -> Self {
        Self {
            severity: issue.severity.into(),
            field: issue.field.to_string(),
            message: issue.message.clone(),
        }
    }
}

/// The verdict on one past commit: worst severity and the findings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarkDto {
    pub severity: SeverityDto,
    pub issues: Vec<IssueDto>,
}

impl From<&LogMark> for MarkDto {
    fn from(mark: &LogMark) -> Self {
        Self {
            severity: mark.severity.into(),
            issues: mark.issues.iter().map(IssueDto::from).collect(),
        }
    }
}

/// The six fields of a message, as the request names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldDto {
    Kind,
    Scope,
    Subject,
    Body,
    Footer,
    Breaking,
}

impl From<FieldDto> for Field {
    fn from(field: FieldDto) -> Self {
        match field {
            FieldDto::Kind => Self::Type,
            FieldDto::Scope => Self::Scope,
            FieldDto::Subject => Self::Subject,
            FieldDto::Body => Self::Body,
            FieldDto::Footer => Self::Footer,
            FieldDto::Breaking => Self::Breaking,
        }
    }
}

impl From<Field> for FieldDto {
    fn from(field: Field) -> Self {
        match field {
            Field::Type => Self::Kind,
            Field::Scope => Self::Scope,
            Field::Subject => Self::Subject,
            Field::Body => Self::Body,
            Field::Footer => Self::Footer,
            Field::Breaking => Self::Breaking,
        }
    }
}

/// Which commits the release plan counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BasisDto {
    Auto,
    Tag,
    Branch,
    Recent,
    /// Walk to the next basis, as the TUI's `b` does.
    Next,
}

/// One action: the request body is `{"action": "...", ...}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Action {
    /// Set one field to the given text, as typing would.
    SetField { field: FieldDto, value: String },
    /// Set the commit type, when the profile offers it.
    PickType { kind: String },
    /// Set the scope.
    PickScope { scope: String },
    /// Take a past commit as a template.
    Reuse { id: String },
    /// Fix what is unambiguous in the message.
    Repair,
    /// Create the commit.
    Commit,
    /// Only return the message, create nothing.
    Write,
    /// Choose what the release plan counts.
    HistoryBasis { basis: BasisDto },
    /// Select one commit in the history.
    HistorySelect { id: String },
    /// Write the release note into the repository root.
    Export,
    /// Check out a branch by name (remote rows by their short name).
    Checkout { name: String },
    /// Create a branch and check it out.
    CreateBranch { name: String },
    /// Create an annotated tag on HEAD. `Some(name)` is the manual button;
    /// `None` is the automatic tag after a commit (default branch only).
    TagCreate { name: Option<String> },
    /// Stage the given paths.
    Stage { paths: Vec<String> },
    /// Take the given paths back out of the index.
    Unstage { paths: Vec<String> },
    /// Stage the selected changed lines of one hunk (empty `lines` = whole hunk).
    StageSelection {
        path: String,
        hunk: usize,
        #[serde(default)]
        lines: Vec<usize>,
        #[serde(default)]
        context: Option<u32>,
    },
    /// Unstage the selected changed lines of one hunk (empty `lines` = whole hunk).
    UnstageSelection {
        path: String,
        hunk: usize,
        #[serde(default)]
        lines: Vec<usize>,
        #[serde(default)]
        context: Option<u32>,
    },
    /// Discard the work-tree changes of the given files; the index stays.
    Revert { paths: Vec<String> },
    /// Build a branch name from the wizard's fields without changing anything.
    SuggestBranch {
        kind: String,
        #[serde(default)]
        ticket: Option<String>,
        description: String,
    },
    /// Load the diff of a changed file into the snapshot.
    Diff {
        path: String,
        staged: bool,
        #[serde(default)]
        context: Option<u32>,
        #[serde(default)]
        ignore_whitespace: bool,
    },
    /// Load the diff of one file of the selected commit.
    HistoryDiff {
        id: String,
        path: String,
        #[serde(default)]
        context: Option<u32>,
        #[serde(default)]
        ignore_whitespace: bool,
    },
    /// Read branch, files, history and plan again (something changed outside).
    Refresh,
    /// Stash the working tree, optionally including untracked files.
    StashPush {
        #[serde(default)]
        message: Option<String>,
        #[serde(default)]
        untracked: bool,
    },
    /// Pop `stash@{index}`, dropping it when the pop is clean.
    StashPop { index: usize },
    /// Apply `stash@{index}` and keep the entry.
    StashApply { index: usize },
    /// Drop `stash@{index}`.
    StashDrop { index: usize },
    /// Compare two commits: their file list and, when `path` is given, the
    /// diff of that path.
    Compare {
        base: String,
        target: String,
        #[serde(default)]
        path: Option<String>,
        #[serde(default)]
        context: Option<u32>,
        #[serde(default)]
        ignore_whitespace: bool,
    },
    /// Show the files of `stash@{index}` and, when `path` is given, its diff.
    StashShow {
        index: usize,
        #[serde(default)]
        path: Option<String>,
        #[serde(default)]
        context: Option<u32>,
        #[serde(default)]
        ignore_whitespace: bool,
    },
    /// Apply `id` on top of HEAD.
    CherryPick { id: String },
    /// Finish a conflicted cherry-pick after staging the resolution.
    CherryPickContinue,
    /// Abort a conflicted cherry-pick.
    CherryPickAbort,
    /// Declare a stash-pop conflict resolved; the stash entry stays.
    StashPopContinue,
    /// Roll back a conflicted stash pop; the stash entry stays.
    StashPopAbort,
    /// Load HEAD's message into the composer for amending.
    AmendLoad {
        #[serde(default)]
        replace: bool,
    },
    /// Leave amend mode and empty the draft.
    AmendCancel,
    /// Move HEAD back one commit, keeping its changes staged (`reset --soft`).
    UndoLast,
    /// Reset HEAD to a commit; `mode` is `soft`, `mixed` or `hard`.
    ResetTo { id: String, mode: String },
    /// Start a bisect between a known good and a known bad commit (ids are
    /// resolved hex; `bad` defaults to HEAD when omitted).
    BisectStart {
        good: String,
        #[serde(default)]
        bad: Option<String>,
    },
    /// Mark the checked-out bisect commit `good` or `bad`.
    BisectMark { verdict: String },
    /// Skip the checked-out bisect commit.
    BisectSkip,
    /// End the bisect and return to where it started.
    BisectReset,
    /// Preview a merge or rebase in a temporary worktree; no mutation.
    BranchPreview { kind: String, source: String },
    /// Merge `source` (peeled `source_id`) into HEAD after a matching preview.
    BranchMerge {
        source: String,
        head: String,
        source_id: String,
    },
    /// Rebase HEAD onto `source` (peeled `source_id`) after a matching preview.
    BranchRebase {
        source: String,
        head: String,
        source_id: String,
    },
    /// Build the interactive-rebase commit list for rebasing onto `onto`.
    RebasePlan { onto: String },
    /// Start an interactive rebase with one instruction per listed commit.
    RebaseInteractive {
        onto: String,
        head: String,
        onto_id: String,
        steps: Vec<RebaseStepDto>,
    },
    /// Continue the open merge or rebase after staging all resolutions.
    OperationContinue,
    /// Abort the open merge or rebase.
    OperationAbort,
    /// Load one unmerged path's three sides into `conflict_file` for the modal.
    ConflictOpen { path: String },
    /// Stage one side of an unmerged path: `ours`, `theirs` or `both`.
    ConflictResolve { path: String, choice: String },
    /// Ask the conflict magic wand for a safe three-way merge preview.
    ConflictMagicPreview { path: String },
    /// Apply the safe magic-wand merge, stage it, and stop there (no commit).
    ConflictMagicApply { path: String },
    /// Write the edited text to the work tree of an unmerged path (no staging).
    ConflictSave { path: String, text: String },
}

/// One entry of the repository allowlist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoEntryDto {
    pub name: String,
    pub path: String,
    pub branch: Option<String>,
    pub open: bool,
    pub error: Option<String>,
}

/// The repository a session is working in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoDto {
    pub name: String,
    pub path: String,
    pub branch: String,
}

/// One commit type of the active profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypeDto {
    pub name: String,
    pub description: String,
    pub emoji: Option<String>,
}

/// The parts of the configuration a client needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigDto {
    pub types: Vec<TypeDto>,
    pub scopes: Vec<String>,
    pub max_subject: usize,
    pub recommended_subject: usize,
    pub reference: String,
    pub co_author: bool,
    pub emoji: bool,
    pub ticket_prefix: String,
    /// Author shortcut for branch names; empty when unset.
    pub author: String,
    /// Branch name template, e.g. `{type}/{author}/{ticket}/{slug}`.
    pub branch_template: String,
}

/// The live branch-name preview of the wizard: a name or the reason there is
/// none.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BranchPreviewDto {
    pub name: Option<String>,
    pub error: Option<String>,
    /// The author slug used by the preview, so the wizard can show where the
    /// name comes from instead of only the result.
    pub author: String,
}

/// The six fields of the message being written.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormDto {
    pub kind: String,
    pub scope: String,
    pub subject: String,
    pub body: String,
    pub footer: String,
    pub breaking: String,
}

impl From<&Commit> for FormDto {
    fn from(commit: &Commit) -> Self {
        Self {
            kind: commit.kind.clone(),
            scope: commit.scope.clone(),
            subject: commit.subject.clone(),
            body: commit.body.clone(),
            footer: commit.footer.clone(),
            breaking: commit.breaking.clone(),
        }
    }
}

/// One row of the history list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntryDto {
    pub id: String,
    pub short_id: String,
    pub summary: String,
    pub kind: Option<String>,
    pub scope: Option<String>,
    pub date: String,
    pub author: String,
    #[serde(default)]
    pub parents: Vec<String>,
    #[serde(default)]
    pub refs: Vec<String>,
    pub mark: Option<MarkDto>,
}

impl HistoryEntryDto {
    pub fn from_commit(commit: &PastCommit, mark: Option<&LogMark>) -> Self {
        Self {
            id: commit.id.clone(),
            short_id: commit.short_id.clone(),
            summary: commit.summary.clone(),
            kind: commit.kind.clone(),
            scope: commit.scope.clone(),
            date: commit.date.clone(),
            author: commit.author.clone(),
            parents: commit.parents.clone(),
            refs: commit.refs.clone(),
            mark: mark.map(MarkDto::from),
        }
    }
}

/// The history list and where the selection sits.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryDto {
    pub total: usize,
    /// The selected commit id, when the list is not empty.
    pub selected: Option<String>,
    pub entries: Vec<HistoryEntryDto>,
}

/// The resolved basis of a plan, as data rather than a display label.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BasisState {
    Tag,
    Branch,
    Recent { count: usize },
}

/// The release plan as lines a client can print.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanDto {
    /// The resolved window; `None` only while nothing was resolved.
    pub basis: Option<BasisState>,
    /// The human label of the window ("last 20 commits"), for display.
    pub label: Option<String>,
    pub last_tag: Option<String>,
    pub headline: String,
    pub lines: Vec<String>,
    /// Where the export writes (fixed name `Release-Notes.md` in the root).
    pub file_name: String,
    /// The target file already exists: an export overwrites it.
    pub exists: bool,
    /// False when the window has no commits: the export would refuse with 409,
    /// so the client hides the write button.
    pub can_export: bool,
}

/// The suggested next release tag, from the commits since the last version tag.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TagSuggestionDto {
    /// The current highest version tag, if any.
    pub current: Option<String>,
    pub next: String,
    /// `major`, `minor`, `patch` or `none`.
    pub bump: String,
    /// A local tag with this version exists already.
    pub exists: bool,
    /// Automatic tagging (name `None`) is allowed on the current branch.
    pub on_default_branch: bool,
    /// Configured tag prefix (release_tag_prefix); tags are `<prefix>vX.Y.Z`.
    pub prefix: String,
}

/// The answer of `GET /api/repos`: the entries and, for an empty allowlist,
/// the reason it is empty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReposDto {
    pub repos: Vec<RepoEntryDto>,
    pub message: Option<String>,
    pub version: String,
}

/// The effective configuration as the settings page edits it. Optional values
/// are empty strings here, never null.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsValuesDto {
    pub author: String,
    pub user: String,
    pub prefix: String,
    pub profile: String,
    pub scopes: Vec<String>,
    pub ticket_prefix: String,
    pub reference: String,
    pub branch_template: String,
    pub emoji: bool,
    pub co_author: bool,
    pub co_author_name: String,
    pub max_subject: usize,
    pub recommended_subject: usize,
    pub release_tag_prefix: String,
    pub release_base_branch: String,
    pub history_depth: usize,
}

/// Which fields the user may change: false when the project file sets one,
/// and for `repos` when the repository list is fixed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsEditableDto {
    pub author: bool,
    pub user: bool,
    pub prefix: bool,
    pub profile: bool,
    pub scopes: bool,
    pub ticket_prefix: bool,
    pub reference: bool,
    pub branch_template: bool,
    pub emoji: bool,
    pub co_author: bool,
    pub co_author_name: bool,
    pub max_subject: bool,
    pub recommended_subject: bool,
    pub release_tag_prefix: bool,
    pub release_base_branch: bool,
    pub history_depth: bool,
    pub repos: bool,
}

/// The answer of `GET /api/settings` and the save/remove endpoints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsDto {
    pub values: SettingsValuesDto,
    pub editable: SettingsEditableDto,
    pub overridden: Vec<String>,
    pub project_file: Option<String>,
    pub user_config: String,
    pub repos: Vec<RepoEntryDto>,
    pub repos_locked: bool,
    pub repos_lock_reason: Option<String>,
    pub version: String,
}

/// The patch body of `POST /api/settings`: only present keys are applied.
/// `repos` is not a patch key and is refused like any unknown field.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SettingsPatchDto {
    pub author: Option<String>,
    pub user: Option<String>,
    pub prefix: Option<String>,
    pub profile: Option<String>,
    pub scopes: Option<Vec<String>>,
    pub ticket_prefix: Option<String>,
    pub reference: Option<String>,
    pub branch_template: Option<String>,
    pub emoji: Option<bool>,
    pub co_author: Option<bool>,
    pub co_author_name: Option<String>,
    pub max_subject: Option<usize>,
    pub recommended_subject: Option<usize>,
    pub release_tag_prefix: Option<String>,
    pub release_base_branch: Option<String>,
    pub history_depth: Option<usize>,
}

/// The body of `POST /api/settings`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsRequest {
    pub patch: SettingsPatchDto,
}

/// The answer of `POST /api/settings` and `POST /api/repos/remove`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsResponse {
    pub settings: SettingsDto,
    pub snapshot: Option<Snapshot>,
}

/// Effective Git identity and where each half comes from. `*_source` is
/// `local`, `global` or `unset`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitConfigDto {
    pub name: String,
    pub email: String,
    pub name_source: String,
    pub email_source: String,
    pub local_name: String,
    pub local_email: String,
    pub global_path: String,
}

impl From<&GitConfig> for GitConfigDto {
    fn from(config: &GitConfig) -> Self {
        Self {
            name: config.name.clone(),
            email: config.email.clone(),
            name_source: config.name_source.clone(),
            email_source: config.email_source.clone(),
            local_name: config.local_name.clone(),
            local_email: config.local_email.clone(),
            global_path: config.global_path.clone(),
        }
    }
}

/// The keys `POST /api/git-config` may change; only present keys are written.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GitConfigPatchDto {
    pub name: Option<String>,
    pub email: Option<String>,
}

/// The body of `POST /api/git-config`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GitConfigRequest {
    pub patch: GitConfigPatchDto,
}

/// The answer of `POST /api/git-config`: the fresh identity and the open
/// snapshot, when there is a session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitConfigResponse {
    pub git_config: GitConfigDto,
    pub snapshot: Option<Snapshot>,
}

/// The body of `POST /api/remote/fetch`: an optional configured remote name.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FetchRequest {
    pub remote: Option<String>,
}

/// The answer of a successful remote action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteResponse {
    pub snapshot: Snapshot,
    pub message: String,
}

/// One directory in the repository dialog's listing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowseEntryDto {
    pub name: String,
    pub path: String,
    /// A `.git` entry marks it as a repository (badge; opening validates).
    pub repo: bool,
}

/// The repository dialog's view of one directory: `GET /api/browse`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowseDto {
    pub path: String,
    /// The parent directory when it is still inside the browse roots.
    pub parent: Option<String>,
    /// True when `path` itself is a repository.
    pub repo: bool,
    /// The directories the dialog may walk into (`--browse-root`, default home).
    pub roots: Vec<String>,
    pub entries: Vec<BrowseEntryDto>,
}

/// A branch as the list shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BranchDto {
    pub name: String,
    /// True for the branch `HEAD` points at.
    pub head: bool,
    /// True for a remote-tracking branch.
    pub remote: bool,
    pub upstream: Option<String>,
    /// Ahead of / behind the upstream; both `None` without an upstream.
    pub ahead: Option<usize>,
    pub behind: Option<usize>,
}

/// What happened to a file, in git's vocabulary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileStateDto {
    Added,
    Modified,
    Deleted,
    Renamed,
    Copied,
    Untracked,
    Conflicted,
}

impl From<FileState> for FileStateDto {
    fn from(state: FileState) -> Self {
        match state {
            FileState::Added => Self::Added,
            FileState::Modified => Self::Modified,
            FileState::Deleted => Self::Deleted,
            FileState::Renamed => Self::Renamed,
            FileState::Copied => Self::Copied,
            FileState::Untracked => Self::Untracked,
            FileState::Conflicted => Self::Conflicted,
        }
    }
}

/// How much of a file's change sits in the index — the rule the TUI colours by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StagedStateDto {
    /// Everything is staged.
    Staged,
    /// Something is staged and something is still in the work tree.
    Partial,
    /// Nothing is staged.
    Unstaged,
}

/// One changed file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileDto {
    pub path: String,
    /// The path a rename or copy came from.
    pub origin: Option<String>,
    pub index: Option<FileStateDto>,
    pub worktree: Option<FileStateDto>,
    pub staged: StagedStateDto,
    /// Lines added against HEAD (untracked: lines counted; binary: 0).
    #[serde(default)]
    pub add: u32,
    /// Lines deleted against HEAD.
    #[serde(default)]
    pub del: u32,
}

/// A loaded diff.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffDto {
    pub path: String,
    pub staged: bool,
    /// The raw `git diff` output.
    pub text: String,
    /// True when the text was cut at 512 KiB or 20 000 lines.
    #[serde(default)]
    pub truncated: bool,
}

/// One file of a past commit with its line counts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitFileDto {
    pub path: String,
    pub origin: Option<String>,
    pub add: u32,
    pub del: u32,
}

/// The selected commit: header, file list and the diff last asked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitDetailDto {
    pub id: String,
    pub short_id: String,
    pub summary: String,
    pub kind: Option<String>,
    pub scope: Option<String>,
    pub date: String,
    pub author: String,
    pub body: String,
    pub breaking: bool,
    /// More than one parent: no single diff, a notice instead.
    pub merge: bool,
    pub files: Vec<CommitFileDto>,
    /// The diff `history_diff` loaded for one file of this commit.
    pub diff: Option<DiffDto>,
}

/// The comparison of two commits, with the diff last asked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompareDto {
    pub base_id: String,
    pub base_short: String,
    pub target_id: String,
    pub target_short: String,
    pub files: Vec<CommitFileDto>,
    #[serde(default)]
    pub diff: Option<DiffDto>,
}

/// One entry of the stash stack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StashDto {
    pub index: usize,
    pub id: String,
    pub message: String,
}

/// The stash selected in the stash view, with its files and the diff last asked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StashDetailDto {
    pub index: usize,
    pub id: String,
    pub message: String,
    pub files: Vec<CommitFileDto>,
    #[serde(default)]
    pub diff: Option<DiffDto>,
}

/// One line of HEAD's reflog, newest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReflogEntryDto {
    pub id: String,
    pub short_id: String,
    /// First word of git's reflog subject, e.g. `commit`.
    pub action: String,
    /// The rest of the reflog subject.
    pub summary: String,
}

/// A conflict that blocks the writing actions until it is continued or
/// aborted: `kind` is `cherry_pick` or `stash_pop`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConflictDto {
    pub kind: String,
    pub summary: String,
    /// The unmerged paths with their three sides, one row per path.
    #[serde(default)]
    pub files: Vec<ConflictFileDto>,
}

/// One unmerged path as the conflict view shows it: the three index stages
/// (missing when the path is absent on that side) and how readable the file
/// is in a browser.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConflictFileDto {
    pub path: String,
    pub base: Option<String>,
    pub ours: Option<String>,
    pub theirs: Option<String>,
    /// A NUL byte anywhere in the work-tree text: no browser resolution.
    pub binary: bool,
    /// Above the 2 MiB limit: no browser resolution.
    pub too_large: bool,
}

/// A safe three-way merge preview from the conflict magic wand.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConflictMagicDto {
    pub path: String,
    /// `clean`, `conflicts` or `blocked`.
    pub status: String,
    pub can_apply: bool,
    /// Merged text (with conflict markers when `status == "conflicts"`).
    pub text: Option<String>,
    /// Number of overlapping/conflicting regions left for a human.
    #[serde(default)]
    pub conflicts: u32,
    /// Why the wand cannot be used (binary, symlink, deletion, …).
    pub reason: Option<String>,
}

/// The open conflict modal: one unmerged path with its sides and the raw
/// work-tree text (markers included). `text` is `None` for a deleted side or
/// when the file cannot be shown (binary, too large).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConflictFileViewDto {
    pub path: String,
    pub base: Option<String>,
    pub ours: Option<String>,
    pub theirs: Option<String>,
    pub binary: bool,
    pub too_large: bool,
    pub text: Option<String>,
}

/// A merge or rebase that git holds open, derived from its markers so it
/// survives a restart or an external merge in a terminal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperationDto {
    /// `merge` or `rebase`.
    pub kind: String,
    /// Best-effort source: branch name for a merge, short `onto` for a rebase.
    pub source: Option<String>,
    pub conflicts: Vec<String>,
    pub can_continue: bool,
    /// The unmerged paths with their three sides.
    #[serde(default)]
    pub files: Vec<ConflictFileDto>,
}

/// A commit as the bisect state names it: full id, the short form and the
/// subject.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BisectCommitDto {
    pub id: String,
    pub short_id: String,
    pub summary: String,
}

/// The running bisect — or the settled one still waiting for its reset.
/// Derived from git's own markers (`BISECT_START`/`BISECT_LOG`), so it survives
/// a restart and a bisect started in a terminal. The field is absent (`None`)
/// when no bisect exists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BisectDto {
    /// True while git still asks for tests; false once it settled on
    /// `first_bad` — the markers stay until `bisect_reset`.
    pub running: bool,
    /// The branch/commit `git bisect reset` returns to (from `BISECT_START`).
    pub original: Option<String>,
    /// The commit checked out right now (the one to test), while it exists.
    pub current: Option<BisectCommitDto>,
    /// The `roughly N steps` of the last bisect command; `None` after a
    /// restart (git does not store it) — the banner then says "läuft".
    pub steps_left: Option<u32>,
    /// The culprit once git settled, from `BISECT_LOG`; `None` while running.
    pub first_bad: Option<BisectCommitDto>,
}

/// One commit of a merge/rebase preview.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreviewCommitDto {
    pub id: String,
    pub short_id: String,
    pub summary: String,
}

/// One instruction in an interactive rebase plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RebaseStepDto {
    pub id: String,
    /// `pick`, `reword`, `squash` or `drop`.
    pub action: String,
    #[serde(default)]
    pub message: Option<String>,
}

/// The commits an interactive rebase onto a branch would rewrite, oldest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RebasePlanDto {
    pub onto: String,
    pub onto_id: String,
    pub head: String,
    pub commits: Vec<PreviewCommitDto>,
}

/// What a merge or rebase would do, computed in a throwaway worktree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergePreviewDto {
    pub kind: String,
    pub source: String,
    pub head: String,
    pub source_id: String,
    pub commits: Vec<PreviewCommitDto>,
    pub fast_forward: bool,
    pub conflicts: Vec<String>,
    pub can_execute: bool,
}

/// The whole state after an action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    pub revision: u64,
    pub version: String,
    pub repo: Option<RepoDto>,
    pub config: ConfigDto,
    pub form: FormDto,
    pub issues: Vec<IssueDto>,
    /// The fixes the last repair made, in words.
    pub fixed: Vec<String>,
    pub history: HistoryDto,
    pub plan: Option<PlanDto>,
    pub branches: Vec<BranchDto>,
    pub files: Vec<FileDto>,
    /// The diff the last `diff` action loaded; closed by any write.
    pub diff: Option<DiffDto>,
    /// The commit selected in the history with its files and diff.
    pub commit: Option<CommitDetailDto>,
    /// The comparison of two history commits, until another is opened.
    #[serde(default)]
    pub compare: Option<CompareDto>,
    /// The last message, if any.
    pub message: Option<String>,
    /// Counts messages within a session; 0 when there has been none. The web
    /// UI toasts a message only when this number is new.
    pub message_id: u64,
    /// Config problems found at open. Kept apart from `message`: a later
    /// action's note must not hide them, and the UI shows them as a banner.
    pub warnings: Vec<String>,
    /// Suggested next tag; `None` only before the first history load.
    pub tag_suggestion: Option<TagSuggestionDto>,
    /// The tag created in this session, for the "publish it" hint in the UI.
    pub created_tag: Option<String>,
    /// The branch name the wizard would create; `None` until suggested.
    #[serde(default)]
    pub branch_preview: Option<BranchPreviewDto>,
    /// True when HEAD sits on an upstream branch and is not ahead of it.
    #[serde(default)]
    pub head_pushed: bool,
    /// The stash stack, newest first.
    #[serde(default)]
    pub stashes: Vec<StashDto>,
    /// The stash opened in the stash view, with its files and selected diff.
    #[serde(default)]
    pub stash_detail: Option<StashDetailDto>,
    /// HEAD's reflog, newest first.
    #[serde(default)]
    pub reflog: Vec<ReflogEntryDto>,
    /// Set while a cherry-pick or stash pop left conflicts to resolve.
    #[serde(default)]
    pub conflict: Option<ConflictDto>,
    /// True while the composer drafts a replacement for HEAD.
    #[serde(default)]
    pub amending: bool,
    /// True while the draft has no user-written content (seeded footer aside).
    #[serde(default)]
    pub draft_empty: bool,
    /// The open merge or rebase, derived from git markers.
    #[serde(default)]
    pub operation: Option<OperationDto>,
    /// The running bisect, or the settled one waiting for its reset; derived
    /// from git markers, `None` when none exists.
    #[serde(default)]
    pub bisect: Option<BisectDto>,
    /// The last merge/rebase preview; cleared by any mutating action.
    #[serde(default)]
    pub preview: Option<MergePreviewDto>,
    /// The interactive-rebase plan while the user is editing it.
    #[serde(default)]
    pub rebase_plan: Option<RebasePlanDto>,
    /// The magic-wand preview for the open conflict path, if asked for.
    #[serde(default)]
    pub conflict_magic: Option<ConflictMagicDto>,
    /// The unmerged path `conflict_open` loaded for the conflict modal: its
    /// three sides plus the work-tree text as edited by `conflict_save`.
    #[serde(default)]
    pub conflict_file: Option<ConflictFileViewDto>,
}

/// The branch list as the snapshot shows it. With an upstream the counts are
/// numbers — `0`/`0` when in sync, because git prints no track line then;
/// without one they are absent.
pub fn branch_dtos(overview: &BranchOverview) -> Vec<BranchDto> {
    overview
        .branches
        .iter()
        .map(|branch| {
            let (ahead, behind) = match branch.upstream {
                Some(_) => {
                    let (ahead, behind) = overview.sync_of(&branch.name).unwrap_or((0, 0));
                    (Some(ahead), Some(behind))
                }
                None => (None, None),
            };
            BranchDto {
                name: branch.name.clone(),
                head: branch.is_head,
                remote: branch.is_remote,
                upstream: branch.upstream.clone(),
                ahead,
                behind,
            }
        })
        .collect()
}

/// The changed files as the snapshot shows them, with the TUI's staged rule:
/// both sides present is `partial`, only the index is `staged`, the rest is
/// `unstaged`.
pub fn file_dtos(files: &[ChangedFile]) -> Vec<FileDto> {
    files
        .iter()
        .map(|file| FileDto {
            path: file.path.clone(),
            origin: file.origin.clone(),
            index: file.index.map(FileStateDto::from),
            worktree: file.worktree.map(FileStateDto::from),
            staged: match (file.index.is_some(), file.worktree.is_some()) {
                (true, true) => StagedStateDto::Partial,
                (true, false) => StagedStateDto::Staged,
                _ => StagedStateDto::Unstaged,
            },
            add: file.add,
            del: file.del,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use commitsmith_core::domain::validate::Rules;

    fn parse(text: &str) -> Result<Action, serde_json::Error> {
        serde_json::from_str(text)
    }

    #[test]
    fn every_action_parses_from_its_snake_case_form() {
        let cases = [
            (
                r#"{"action":"set_field","field":"subject","value":"add a thing"}"#,
                Action::SetField {
                    field: FieldDto::Subject,
                    value: "add a thing".to_string(),
                },
            ),
            (
                r#"{"action":"pick_type","kind":"fix"}"#,
                Action::PickType {
                    kind: "fix".to_string(),
                },
            ),
            (
                r#"{"action":"pick_scope","scope":"api"}"#,
                Action::PickScope {
                    scope: "api".to_string(),
                },
            ),
            (
                r#"{"action":"reuse","id":"abc1234"}"#,
                Action::Reuse {
                    id: "abc1234".to_string(),
                },
            ),
            (r#"{"action":"repair"}"#, Action::Repair),
            (r#"{"action":"commit"}"#, Action::Commit),
            (r#"{"action":"write"}"#, Action::Write),
            (
                r#"{"action":"history_basis","basis":"branch"}"#,
                Action::HistoryBasis {
                    basis: BasisDto::Branch,
                },
            ),
            (
                r#"{"action":"history_select","id":"abc1234"}"#,
                Action::HistorySelect {
                    id: "abc1234".to_string(),
                },
            ),
            (r#"{"action":"export"}"#, Action::Export),
            (
                r#"{"action":"checkout","name":"feature/x"}"#,
                Action::Checkout {
                    name: "feature/x".to_string(),
                },
            ),
            (
                r#"{"action":"create_branch","name":"feat/TICKET-1/add-a-thing"}"#,
                Action::CreateBranch {
                    name: "feat/TICKET-1/add-a-thing".to_string(),
                },
            ),
            (
                r#"{"action":"stage","paths":["a.txt","b.txt"]}"#,
                Action::Stage {
                    paths: vec!["a.txt".to_string(), "b.txt".to_string()],
                },
            ),
            (
                r#"{"action":"unstage","paths":["a.txt"]}"#,
                Action::Unstage {
                    paths: vec!["a.txt".to_string()],
                },
            ),
            (
                r#"{"action":"revert","paths":["a.txt","b.txt"]}"#,
                Action::Revert {
                    paths: vec!["a.txt".to_string(), "b.txt".to_string()],
                },
            ),
            (
                r#"{"action":"suggest_branch","kind":"feat","ticket":"TICKET-7","description":"add a thing"}"#,
                Action::SuggestBranch {
                    kind: "feat".to_string(),
                    ticket: Some("TICKET-7".to_string()),
                    description: "add a thing".to_string(),
                },
            ),
            (
                r#"{"action":"suggest_branch","kind":"chore","description":"deps"}"#,
                Action::SuggestBranch {
                    kind: "chore".to_string(),
                    ticket: None,
                    description: "deps".to_string(),
                },
            ),
            (
                r#"{"action":"diff","path":"a.txt","staged":true}"#,
                Action::Diff {
                    path: "a.txt".to_string(),
                    staged: true,
                    context: None,
                    ignore_whitespace: false,
                },
            ),
            (
                r#"{"action":"diff","path":"a.txt","staged":false,"context":23,"ignore_whitespace":true}"#,
                Action::Diff {
                    path: "a.txt".to_string(),
                    staged: false,
                    context: Some(23),
                    ignore_whitespace: true,
                },
            ),
            (
                r#"{"action":"history_diff","id":"abc1234","path":"a.txt"}"#,
                Action::HistoryDiff {
                    id: "abc1234".to_string(),
                    path: "a.txt".to_string(),
                    context: None,
                    ignore_whitespace: false,
                },
            ),
            (r#"{"action":"refresh"}"#, Action::Refresh),
            (
                r#"{"action":"conflict_open","path":"a.txt"}"#,
                Action::ConflictOpen {
                    path: "a.txt".to_string(),
                },
            ),
            (
                r#"{"action":"conflict_resolve","path":"a.txt","choice":"both"}"#,
                Action::ConflictResolve {
                    path: "a.txt".to_string(),
                    choice: "both".to_string(),
                },
            ),
            (
                r#"{"action":"conflict_save","path":"a.txt","text":"resolved\n"}"#,
                Action::ConflictSave {
                    path: "a.txt".to_string(),
                    text: "resolved\n".to_string(),
                },
            ),
            (
                r#"{"action":"bisect_start","good":"abc1234","bad":"def5678"}"#,
                Action::BisectStart {
                    good: "abc1234".to_string(),
                    bad: Some("def5678".to_string()),
                },
            ),
            (
                r#"{"action":"bisect_start","good":"abc1234"}"#,
                Action::BisectStart {
                    good: "abc1234".to_string(),
                    bad: None,
                },
            ),
            (
                r#"{"action":"bisect_mark","verdict":"good"}"#,
                Action::BisectMark {
                    verdict: "good".to_string(),
                },
            ),
            (
                r#"{"action":"bisect_mark","verdict":"bad"}"#,
                Action::BisectMark {
                    verdict: "bad".to_string(),
                },
            ),
            (r#"{"action":"bisect_skip"}"#, Action::BisectSkip),
            (r#"{"action":"bisect_reset"}"#, Action::BisectReset),
        ];
        for (text, expected) in cases {
            assert_eq!(parse(text).unwrap(), expected, "{text}");
        }
    }

    #[test]
    fn an_unknown_action_or_field_is_refused() {
        let error = parse(r#"{"action":"push"}"#).unwrap_err();
        assert!(
            error.to_string().contains("unknown variant `push`"),
            "{error}"
        );
        let error = parse(r#"{"action":"set_field","field":"title","value":"x"}"#).unwrap_err();
        assert!(
            error.to_string().contains("unknown variant `title`"),
            "{error}"
        );
        assert!(parse(r#"{"action":"set_field","field":"subject"}"#).is_err());
        assert!(parse(r#"{"action":"history_basis","basis":"everything"}"#).is_err());
    }

    #[test]
    fn the_fields_map_to_the_core_enum() {
        for (dto, field) in [
            (FieldDto::Kind, Field::Type),
            (FieldDto::Scope, Field::Scope),
            (FieldDto::Subject, Field::Subject),
            (FieldDto::Body, Field::Body),
            (FieldDto::Footer, Field::Footer),
            (FieldDto::Breaking, Field::Breaking),
        ] {
            assert_eq!(Field::from(dto), field);
            assert_eq!(FieldDto::from(field), dto);
        }
        assert_eq!(serde_json::to_string(&FieldDto::Kind).unwrap(), "\"kind\"");
    }

    #[test]
    fn the_error_body_is_exactly_one_field_named_error() {
        let text = serde_json::to_string(&ErrorBody::new("no repository open")).unwrap();
        assert_eq!(text, r#"{"error":"no repository open"}"#);
    }

    #[test]
    fn a_snapshot_round_trips_and_uses_snake_case_keys() {
        let snapshot = Snapshot {
            revision: 3,
            version: env!("CARGO_PKG_VERSION").to_string(),
            repo: Some(RepoDto {
                name: "demo".to_string(),
                path: "/tmp/demo".to_string(),
                branch: "main".to_string(),
            }),
            config: ConfigDto {
                types: vec![TypeDto {
                    name: "feat".to_string(),
                    description: "new functionality".to_string(),
                    emoji: Some("✨".to_string()),
                }],
                scopes: vec!["api".to_string()],
                max_subject: 72,
                recommended_subject: 50,
                reference: "Refs".to_string(),
                co_author: false,
                emoji: true,
                ticket_prefix: "TICKET".to_string(),
                author: "mmu".to_string(),
                branch_template: "{type}/{author}/{ticket}/{slug}".to_string(),
            },
            form: FormDto {
                kind: "feat".to_string(),
                subject: "add a thing".to_string(),
                ..FormDto::default()
            },
            issues: vec![IssueDto::from(&Issue::error("header", "bad header"))],
            fixed: vec!["type: `Feat` -> `feat`".to_string()],
            history: HistoryDto {
                total: 1,
                selected: Some("abc1234".to_string()),
                entries: vec![HistoryEntryDto {
                    id: "abc1234".to_string(),
                    short_id: "abc1234".to_string(),
                    summary: "feat: add a thing".to_string(),
                    kind: Some("feat".to_string()),
                    scope: None,
                    date: "2026-12-26".to_string(),
                    author: "Marc Hinte".to_string(),
                    parents: vec![],
                    refs: vec![],
                    mark: Some(MarkDto {
                        severity: SeverityDto::Warning,
                        issues: vec![],
                    }),
                }],
            },
            plan: Some(PlanDto {
                basis: Some(BasisState::Recent { count: 20 }),
                label: Some("last 20 commits".to_string()),
                last_tag: None,
                headline: "0.3.0".to_string(),
                lines: vec!["## 0.3.0 - 2026-12-26".to_string()],
                file_name: "Release-Notes.md".to_string(),
                exists: false,
                can_export: true,
            }),
            branches: vec![BranchDto {
                name: "main".to_string(),
                head: true,
                remote: false,
                upstream: Some("origin/main".to_string()),
                ahead: Some(0),
                behind: Some(0),
            }],
            files: vec![FileDto {
                path: "a.txt".to_string(),
                origin: None,
                index: Some(FileStateDto::Modified),
                worktree: Some(FileStateDto::Modified),
                staged: StagedStateDto::Partial,
                add: 4,
                del: 2,
            }],
            diff: Some(DiffDto {
                path: "a.txt".to_string(),
                staged: false,
                text: "diff --git a/a.txt b/a.txt\n".to_string(),
                truncated: true,
            }),
            commit: Some(CommitDetailDto {
                id: "abc1234".to_string(),
                short_id: "abc1234".to_string(),
                summary: "add a thing".to_string(),
                kind: Some("feat".to_string()),
                scope: None,
                date: "2026-12-27".to_string(),
                author: "Marc Hinte".to_string(),
                body: String::new(),
                breaking: false,
                merge: false,
                files: vec![CommitFileDto {
                    path: "a.txt".to_string(),
                    origin: None,
                    add: 1,
                    del: 0,
                }],
                diff: None,
            }),
            compare: None,
            message: Some("written".to_string()),
            message_id: 1,
            warnings: Vec::new(),
            tag_suggestion: Some(TagSuggestionDto {
                current: Some("0.5.0".to_string()),
                next: "0.6.0".to_string(),
                bump: "minor".to_string(),
                exists: false,
                on_default_branch: true,
                prefix: String::new(),
            }),
            created_tag: None,
            branch_preview: Some(BranchPreviewDto {
                name: Some("feat/mmu/TICKET-7/add-a-thing".to_string()),
                error: None,
                author: "mmu".to_string(),
            }),
            head_pushed: true,
            stashes: vec![StashDto {
                index: 0,
                id: "abc1234".to_string(),
                message: "WIP on main: 1 feat: x".to_string(),
            }],
            stash_detail: None,
            reflog: vec![ReflogEntryDto {
                id: "abc1234".to_string(),
                short_id: "abc1234".to_string(),
                action: "commit:".to_string(),
                summary: "feat: add a thing".to_string(),
            }],
            conflict: Some(ConflictDto {
                kind: "cherry_pick".to_string(),
                summary: "cherry-pick has conflicts".to_string(),
                files: vec![ConflictFileDto {
                    path: "a.txt".to_string(),
                    base: Some("base\n".to_string()),
                    ours: Some("main\n".to_string()),
                    theirs: Some("side\n".to_string()),
                    binary: false,
                    too_large: false,
                }],
            }),
            amending: true,
            draft_empty: false,
            operation: Some(OperationDto {
                kind: "merge".to_string(),
                source: Some("feature/x".to_string()),
                conflicts: vec!["a.txt".to_string()],
                can_continue: false,
                files: vec![ConflictFileDto {
                    path: "a.txt".to_string(),
                    base: Some("base\n".to_string()),
                    ours: Some("main\n".to_string()),
                    theirs: Some("side\n".to_string()),
                    binary: false,
                    too_large: false,
                }],
            }),
            preview: Some(MergePreviewDto {
                kind: "merge".to_string(),
                source: "feature/x".to_string(),
                head: "abc1234".to_string(),
                source_id: "def5678".to_string(),
                commits: vec![PreviewCommitDto {
                    id: "def5678".to_string(),
                    short_id: "def5678".to_string(),
                    summary: "feat: x".to_string(),
                }],
                fast_forward: false,
                conflicts: vec!["a.txt".to_string()],
                can_execute: false,
            }),
            rebase_plan: None,
            conflict_magic: None,
            conflict_file: Some(ConflictFileViewDto {
                path: "a.txt".to_string(),
                base: Some("base\n".to_string()),
                ours: Some("main\n".to_string()),
                theirs: Some("side\n".to_string()),
                binary: false,
                too_large: false,
                text: Some("<<<<<<< HEAD\nmain\n=======\nside\n>>>>>>> side\n".to_string()),
            }),
            bisect: Some(BisectDto {
                running: true,
                original: Some("main".to_string()),
                current: Some(BisectCommitDto {
                    id: "59aad8fc4f8a5093e67a9e4312fe95ab7a8f5dd4".to_string(),
                    short_id: "59aad8f".to_string(),
                    summary: "c4".to_string(),
                }),
                steps_left: Some(2),
                first_bad: None,
            }),
        };
        let value = serde_json::to_value(&snapshot).unwrap();
        for key in [
            "revision",
            "version",
            "repo",
            "config",
            "form",
            "issues",
            "fixed",
            "history",
            "plan",
            "branches",
            "files",
            "diff",
            "commit",
            "message",
            "message_id",
            "warnings",
            "tag_suggestion",
            "created_tag",
            "branch_preview",
            "head_pushed",
            "stashes",
            "reflog",
            "conflict",
            "amending",
            "operation",
            "bisect",
            "preview",
            "conflict_file",
        ] {
            assert!(value.get(key).is_some(), "missing {key}: {value}");
        }
        assert_eq!(value["conflict"]["files"][0]["path"], "a.txt");
        assert_eq!(value["conflict"]["files"][0]["ours"], "main\n");
        assert_eq!(value["conflict"]["files"][0]["binary"], false);
        assert_eq!(value["operation"]["files"][0]["path"], "a.txt");
        assert_eq!(value["conflict_file"]["path"], "a.txt");
        assert_eq!(value["conflict_file"]["theirs"], "side\n");
        assert_eq!(value["conflict_file"]["too_large"], false);
        assert!(
            value["conflict_file"]["text"]
                .as_str()
                .is_some_and(|text| text.contains("<<<<<<<"))
        );
        assert_eq!(value["head_pushed"], true);
        assert_eq!(value["stashes"][0]["index"], 0);
        assert_eq!(value["reflog"][0]["action"], "commit:");
        assert_eq!(value["conflict"]["kind"], "cherry_pick");
        assert_eq!(value["amending"], true);
        assert_eq!(value["message_id"], 1);
        assert_eq!(value["version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(value["config"]["emoji"], true);
        assert_eq!(value["config"]["ticket_prefix"], "TICKET");
        assert_eq!(value["config"]["author"], "mmu");
        assert_eq!(
            value["config"]["branch_template"],
            "{type}/{author}/{ticket}/{slug}"
        );
        assert_eq!(
            value["branch_preview"]["name"],
            "feat/mmu/TICKET-7/add-a-thing"
        );
        assert!(value["branch_preview"]["error"].is_null());
        assert_eq!(value["config"]["types"][0]["emoji"], "✨");
        assert_eq!(value["warnings"], serde_json::json!([]));
        assert_eq!(value["tag_suggestion"]["next"], "0.6.0");
        assert_eq!(value["tag_suggestion"]["bump"], "minor");
        assert_eq!(value["tag_suggestion"]["prefix"], "");
        assert!(value["created_tag"].is_null());
        assert_eq!(value["config"]["max_subject"], 72);
        assert_eq!(value["config"]["recommended_subject"], 50);
        assert_eq!(value["history"]["entries"][0]["short_id"], "abc1234");
        assert_eq!(value["issues"][0]["severity"], "error");
        assert_eq!(value["plan"]["basis"]["kind"], "recent");
        assert_eq!(value["plan"]["basis"]["count"], 20);
        assert_eq!(value["plan"]["label"], "last 20 commits");
        assert_eq!(value["plan"]["file_name"], "Release-Notes.md");
        assert_eq!(value["plan"]["exists"], false);
        assert_eq!(value["plan"]["can_export"], true);
        assert_eq!(value["branches"][0]["head"], true);
        assert_eq!(value["branches"][0]["ahead"], 0);
        assert_eq!(value["files"][0]["staged"], "partial");
        assert_eq!(value["files"][0]["index"], "modified");
        assert_eq!(value["files"][0]["add"], 4);
        assert_eq!(value["files"][0]["del"], 2);
        assert_eq!(value["diff"]["path"], "a.txt");
        assert_eq!(value["diff"]["truncated"], true);
        assert_eq!(value["commit"]["files"][0]["add"], 1);
        assert!(value["commit"]["diff"].is_null());
        let back: Snapshot = serde_json::from_value(value).unwrap();
        assert_eq!(back, snapshot);
    }

    #[test]
    fn issues_and_marks_keep_their_severity_in_words() {
        let rules = Rules::default();
        let issues = commitsmith_core::domain::validate::validate_with(
            &Commit {
                kind: "feat".to_string(),
                scope: "API".to_string(),
                subject: "Add a thing.".to_string(),
                ..Commit::default()
            },
            &rules,
        );
        let dtos: Vec<IssueDto> = issues.iter().map(IssueDto::from).collect();
        assert!(!dtos.is_empty());
        for dto in &dtos {
            let text = serde_json::to_string(dto).unwrap();
            assert!(
                text.contains("\"severity\":\"warning\"")
                    || text.contains("\"severity\":\"error\"")
                    || text.contains("\"severity\":\"info\""),
                "{text}"
            );
        }
        let mark = LogMark {
            severity: Severity::Error,
            issues: issues.clone(),
        };
        let dto = MarkDto::from(&mark);
        assert_eq!(dto.severity, SeverityDto::Error);
        assert_eq!(dto.issues.len(), issues.len());
    }
    #[test]
    fn file_dtos_follow_the_staged_rule_and_keep_the_origin() {
        use commitsmith_core::domain::workspace::{ChangedFile, FileState};
        let mut moved = ChangedFile::new("d.txt", Some(FileState::Renamed), None);
        moved.origin = Some("c.txt".to_string());
        let files = vec![
            ChangedFile::new("a.txt", None, Some(FileState::Untracked)),
            ChangedFile::new("b.txt", Some(FileState::Modified), None),
            ChangedFile::new(
                "c.txt",
                Some(FileState::Modified),
                Some(FileState::Modified),
            ),
            moved,
        ];
        let dtos = file_dtos(&files);
        let staged: Vec<_> = dtos.iter().map(|dto| dto.staged).collect();
        assert_eq!(
            staged,
            vec![
                StagedStateDto::Unstaged,
                StagedStateDto::Staged,
                StagedStateDto::Partial,
                StagedStateDto::Staged
            ]
        );
        assert_eq!(dtos[3].origin.as_deref(), Some("c.txt"));
        assert_eq!(dtos[0].worktree, Some(FileStateDto::Untracked));
        assert_eq!(dtos[1].worktree, None);
    }

    #[test]
    fn branch_dtos_carry_sync_only_for_branches_with_an_upstream() {
        use commitsmith_core::domain::workspace::{BranchInfo, BranchOverview};
        let overview = BranchOverview {
            branches: vec![
                BranchInfo {
                    name: "main".into(),
                    is_head: true,
                    is_remote: false,
                    upstream: Some("origin/main".into()),
                },
                BranchInfo {
                    name: "feature/x".into(),
                    is_head: false,
                    is_remote: false,
                    upstream: None,
                },
                BranchInfo {
                    name: "without-sync".into(),
                    is_head: false,
                    is_remote: false,
                    upstream: Some("origin/gone".into()),
                },
                BranchInfo {
                    name: "origin/main".into(),
                    is_head: false,
                    is_remote: true,
                    upstream: None,
                },
            ],
            sync: vec![("main".into(), 2, 1)],
        };
        let dtos = branch_dtos(&overview);
        assert_eq!((dtos[0].ahead, dtos[0].behind), (Some(2), Some(1)));
        assert!(dtos[0].head);
        assert_eq!((dtos[1].ahead, dtos[1].behind), (None, None));
        assert_eq!(
            (dtos[2].ahead, dtos[2].behind),
            (Some(0), Some(0)),
            "an upstream without a track line counts as in sync"
        );
        assert!(dtos[3].remote);
    }
}
