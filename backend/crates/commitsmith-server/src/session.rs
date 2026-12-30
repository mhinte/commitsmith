//! One open repository: the composer, the history and the actions of the server.
//!
//! The composer rules (seeding, repair, the finishing check) are the TUI's:
//! both hold a [`Composer`]. What is left here is what only a session with a
//! repository has — history, plan, branches, workspace — turned into DTOs.
//! Nothing here knows a terminal or an HTTP request.

use std::path::{Path, PathBuf};

use commitsmith_core::application::Field;
use commitsmith_core::application::composer::Composer;
use commitsmith_core::application::form::Form;
use commitsmith_core::application::history::{self, Basis, HistoryView, build_plan};
use commitsmith_core::application::repo::RepoInfo;
use commitsmith_core::domain::author::AuthorSlug;
use commitsmith_core::domain::bisect::Verdict;
use commitsmith_core::domain::branch::{self, BranchKind, BranchTemplate};
use commitsmith_core::domain::conflict::{
    BINARY_MESSAGE, Choice, ContentView, MAX_CONFLICT_BYTES, classify_content, resolution,
};
use commitsmith_core::domain::errors::{ConfigError, GitError};
use commitsmith_core::domain::history::PastCommit;
use commitsmith_core::domain::release;
use commitsmith_core::domain::setup::Reference;
use commitsmith_core::domain::workspace::{BranchOverview, ChangedFile, ReflogEntry, StashEntry};
use commitsmith_core::infrastructure::clock;
use commitsmith_core::infrastructure::config::{
    Config, TomlConfigStore, UserConfigEdit, UserSettingsPatch, update_user_config,
};
use commitsmith_core::infrastructure::git::{self, CommitFailure};

use crate::api::{
    self, Action, BasisDto, BasisState, BisectCommitDto, BisectDto, BranchPreviewDto,
    CommitDetailDto, CommitFileDto, CompareDto, ConfigDto, ConflictDto, ConflictFileDto,
    ConflictFileViewDto, ConflictMagicDto, DiffDto, FormDto, HistoryDto, HistoryEntryDto, IssueDto,
    MergePreviewDto, OperationDto, PlanDto, PreviewCommitDto, RebasePlanDto, RebaseStepDto,
    ReflogEntryDto, RepoDto, SettingsDto, SettingsEditableDto, SettingsPatchDto, SettingsValuesDto,
    Snapshot, StashDetailDto, StashDto, TypeDto,
};
use crate::browse::BrowseRoots;
use crate::repos::{AllowList, root_at};

/// Why an action was refused or failed: a message and the HTTP status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    status: u16,
    message: String,
}

impl Failure {
    /// 400: the request is wrong (unknown type, bad id, not a repository).
    pub fn bad_request(message: impl Into<String>) -> Self {
        Self {
            status: 400,
            message: message.into(),
        }
    }

    /// 409: the repository or the message is not in a state that allows it.
    pub fn conflict(message: impl Into<String>) -> Self {
        Self {
            status: 409,
            message: message.into(),
        }
    }

    /// 404: the thing named in the request is not there.
    pub fn not_found(message: impl Into<String>) -> Self {
        Self {
            status: 404,
            message: message.into(),
        }
    }

    /// 502: a remote did not answer or refused the credentials.
    pub fn bad_gateway(message: impl Into<String>) -> Self {
        Self {
            status: 502,
            message: message.into(),
        }
    }

    /// 500: the server could not do its part (git missing, internal default).
    pub fn internal(message: impl Into<String>) -> Self {
        Self {
            status: 500,
            message: message.into(),
        }
    }

    pub fn status(&self) -> u16 {
        self.status
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

/// One repository, open for the composer: the message being written and
/// everything the rules need.
#[derive(Debug, Clone)]
pub struct Session {
    root: PathBuf,
    name: String,
    composer: Composer,
    revision: u64,
    message: Option<String>,
    message_id: u64,
    warnings: Vec<String>,
    tag_suggestion: Option<release::TagSuggestion>,
    /// Cached with the suggestion; freshly computed on reload, not per snapshot.
    on_default_branch: bool,
    created_tag: Option<String>,
    /// Last branch seen in git, for the repo row; the composer keeps the draft's
    /// branch (a reload must not reseed the draft).
    observed_branch: String,
    /// HEAD id last seen by the session; an external commit/amend moves it and
    /// ends the amend draft that belonged to the old HEAD.
    observed_head: String,
    fingerprint: String,
    history: Vec<PastCommit>,
    view: HistoryView,
    branches: BranchOverview,
    files: Vec<ChangedFile>,
    diff: Option<DiffDto>,
    commit: Option<CommitDetailDto>,
    compare: Option<CompareDto>,
    branch_preview: Option<BranchPreviewDto>,
    head_pushed: bool,
    stashes: Vec<StashEntry>,
    stash_detail: Option<StashDetailDto>,
    reflog: Vec<ReflogEntry>,
    /// Set when a stash pop/apply left conflicts; git knows nothing about a
    /// stash pop conflict, so the session keeps the flag until it is resolved
    /// or aborted.
    stash_conflict: bool,
    /// The open merge or rebase, read from git markers on every workspace
    /// refresh; survives restarts and external merges.
    operation: Option<git::OperationState>,
    /// The bisect as git's markers describe it (running or settled on a
    /// culprit, until reset); `None` when there is none.
    bisect: Option<git::BisectState>,
    /// The parsed output of the last bisect command the session ran: its
    /// `roughly N steps` (git stores nothing for it) and the verdict; cleared
    /// when the bisect ends (`bisect_reset`), because a later bisect started
    /// outside the session must not inherit it.
    bisect_output: Option<git::BisectOutput>,
    /// The last merge/rebase preview; cleared by any mutating action.
    preview: Option<git::Preview>,
    /// The unmerged path `conflict_open` loaded for the conflict modal, and
    /// the work-tree text it had or that `conflict_save` wrote. Cleared as
    /// soon as the path is no longer unmerged.
    conflict_open: Option<String>,
    conflict_text: Option<String>,
    /// The latest magic-wand preview, tied to the open conflict path.
    conflict_magic: Option<ConflictMagicDto>,
    /// The interactive-rebase plan while the user adjusts it.
    rebase_plan: Option<RebasePlanDto>,
    /// Cached history rows for the snapshot; rebuilt when history/config changes.
    history_entries: Vec<HistoryEntryDto>,
}

impl Session {
    /// Opens the repository around `path`. Fails with 400 when there is none.
    ///
    /// The form starts the way the TUI starts it: the type the branch implies
    /// (else the first of the profile) and the footer the branch suggests.
    pub fn open(path: &Path) -> Result<Self, Failure> {
        let info = open_root(path)?;
        let root = info.root;
        let (config, warnings) = Config::load_with_user_file(&root, None);
        Ok(Self::start(root, info.branch, config, warnings))
    }

    /// Opens with an explicit user config file (the server's isolated config
    /// directory in tests) instead of the machine's candidates.
    pub(crate) fn open_with_user_file(
        path: &Path,
        user_file: Option<&Path>,
    ) -> Result<Self, Failure> {
        let info = open_root(path)?;
        let root = info.root;
        let (config, warnings) = Config::load_with_user_file(&root, user_file);
        Ok(Self::start(root, info.branch, config, warnings))
    }

    /// The same start with a config the caller controls instead of whatever the
    /// machine's user config file says: the manager's override and the tests'.
    pub(crate) fn open_with(path: &Path, config: Config) -> Result<Self, Failure> {
        let info = open_root(path)?;
        Ok(Self::start(info.root, info.branch, config, Vec::new()))
    }

    /// Applies a new effective configuration to the open session without
    /// reopening it: the composer keeps the draft, history and plan follow
    /// the new limits, and the revision moves once.
    pub fn update_config(&mut self, config: Config, warnings: Vec<String>) {
        self.warnings = warnings;
        self.composer.update_config(config);
        self.reload_history();
        self.rebuild_plan(self.view.basis, false);
        self.refresh_workspace();
        self.revision += 1;
    }

    fn start(root: PathBuf, branch: String, config: Config, warnings: Vec<String>) -> Self {
        let name = root
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| root.display().to_string());
        let observed_head = git::resolve_commit(&root, "HEAD").unwrap_or_default();
        let composer = Composer::new(config, &branch);
        let mut session = Self {
            root,
            name,
            composer,
            revision: 0,
            message: None,
            message_id: 0,
            warnings,
            tag_suggestion: None,
            on_default_branch: false,
            created_tag: None,
            observed_branch: branch.clone(),
            observed_head,
            fingerprint: String::new(),
            history: Vec::new(),
            view: HistoryView::default(),
            branches: BranchOverview::default(),
            files: Vec::new(),
            diff: None,
            commit: None,
            compare: None,
            branch_preview: None,
            head_pushed: false,
            stashes: Vec::new(),
            stash_detail: None,
            reflog: Vec::new(),
            stash_conflict: false,
            operation: None,
            bisect: None,
            bisect_output: None,
            preview: None,
            conflict_open: None,
            conflict_text: None,
            conflict_magic: None,
            rebase_plan: None,
            history_entries: Vec::new(),
        };
        session.reload_history();
        session.rebuild_plan(Basis::Auto, false);
        session.refresh_workspace();
        session.fingerprint = git::fingerprint(&session.root);
        session
    }

    /// Reads git state again without touching the composer draft: files,
    /// branches, history, plan and the repo row. Raises `revision` only when
    /// the fingerprint (HEAD, status, branch heads) changed.
    pub fn reload(&mut self) -> bool {
        let fingerprint = git::fingerprint(&self.root);
        if fingerprint == self.fingerprint {
            return false;
        }
        self.fingerprint = fingerprint;
        self.sync_git_state();
        true
    }

    /// Reads branch, history, plan and workspace unconditionally. Used after a
    /// remote action, whose success must show up even when the fingerprint
    /// (for example a newly set upstream) would otherwise look unchanged.
    pub fn refresh_after_remote(&mut self) {
        self.fingerprint = git::fingerprint(&self.root);
        self.sync_git_state();
    }

    fn sync_git_state(&mut self) {
        let head = git::resolve_commit(&self.root, "HEAD").unwrap_or_default();
        if !self.observed_head.is_empty() && head != self.observed_head {
            // HEAD moved outside the app's actions: the amend draft pointed at
            // the old commit and must not amend the new one.
            self.composer.set_amending(false);
        }
        self.observed_head = head;
        if let Some(info) = git::open(&self.root) {
            self.observed_branch = info.branch.clone();
            // Keeps the draft; only the branch (and its derived default-branch
            // and checkout checks) follows git.
            self.composer.note_branch(&info.branch);
        }
        self.reload_history();
        self.rebuild_plan(self.view.basis, false);
        self.refresh_workspace();
        self.revision += 1;
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn branch(&self) -> &str {
        self.composer.branch()
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn form(&self) -> &Form {
        self.composer.form()
    }

    pub fn config(&self) -> &Config {
        self.composer.config()
    }

    /// The state a client renders.
    pub fn snapshot(&self) -> Snapshot {
        let entries = self.history_entries.clone();
        let history = HistoryDto {
            total: self.history.len(),
            selected: self.history.get(self.view.selected).map(|c| c.id.clone()),
            entries,
        };
        let basis = match self.view.basis {
            Basis::Tag => Some(BasisState::Tag),
            Basis::Branch => Some(BasisState::Branch),
            Basis::Recent(count) => Some(BasisState::Recent { count }),
            Basis::Auto => None,
        };
        let plan = self.view.plan.as_ref().map(|plan| PlanDto {
            basis,
            label: plan.basis.clone(),
            last_tag: plan.last_tag.clone(),
            headline: plan.headline(),
            lines: release::render_section(plan, Some(&clock::today()))
                .lines()
                .map(str::to_string)
                .collect(),
            file_name: release::note_name().to_string(),
            exists: self.root.join(release::note_name()).is_file(),
            can_export: !plan.commits.is_empty(),
        });
        let unmerged = self.unmerged();
        let conflict = self.conflict_with(&unmerged);
        Snapshot {
            revision: self.revision,
            version: env!("CARGO_PKG_VERSION").to_string(),
            repo: Some(RepoDto {
                name: self.name.clone(),
                path: self.root.display().to_string(),
                branch: self.observed_branch.clone(),
            }),
            config: ConfigDto {
                types: self
                    .composer
                    .config()
                    .types()
                    .iter()
                    .map(|kind| TypeDto {
                        name: kind.name.clone(),
                        description: kind.description.clone(),
                        emoji: kind.emoji.clone(),
                    })
                    .collect(),
                scopes: self.composer.config().scopes.clone(),
                max_subject: self.composer.config().max_subject,
                recommended_subject: self.composer.config().recommended_subject,
                reference: self.composer.config().reference.clone(),
                co_author: self.composer.config().co_author,
                emoji: self.composer.config().emoji,
                ticket_prefix: self.composer.config().ticket_prefix.clone(),
                author: self.composer.config().author.clone().unwrap_or_default(),
                branch_template: self.composer.config().branch_template.clone(),
            },
            form: FormDto::from(&self.composer.form().commit),
            issues: self.composer.issues().iter().map(IssueDto::from).collect(),
            fixed: self.composer.fixes().to_vec(),
            history,
            plan,
            branches: api::branch_dtos(&self.branches),
            files: api::file_dtos(&self.files),
            diff: self.diff.clone(),
            commit: self.commit.clone(),
            compare: self.compare.clone(),
            message: self.message.clone(),
            message_id: self.message_id,
            warnings: self.warnings.clone(),
            tag_suggestion: self
                .tag_suggestion
                .as_ref()
                .map(|suggestion| api::TagSuggestionDto {
                    current: suggestion.current.map(|version| version.to_string()),
                    next: suggestion.next.to_string(),
                    bump: suggestion.bump.as_str().to_string(),
                    exists: suggestion.exists,
                    on_default_branch: self.on_default_branch,
                    prefix: self.config().release_tag_prefix.clone(),
                }),
            created_tag: self.created_tag.clone(),
            branch_preview: self.branch_preview.clone(),
            head_pushed: self.head_pushed,
            stashes: self
                .stashes
                .iter()
                .map(|stash| StashDto {
                    index: stash.index,
                    id: stash.id.clone(),
                    message: stash.message.clone(),
                })
                .collect(),
            stash_detail: self.stash_detail.clone(),
            reflog: self
                .reflog
                .iter()
                .map(|entry| ReflogEntryDto {
                    id: entry.id.clone(),
                    short_id: entry.short_id.clone(),
                    action: entry.action.clone(),
                    summary: entry.summary.clone(),
                })
                .collect(),
            conflict: conflict.clone(),
            amending: self.composer.amending(),
            draft_empty: self.composer.draft_empty(),
            operation: self.operation.as_ref().map(|state| OperationDto {
                kind: state.kind.clone(),
                source: state.source.clone(),
                conflicts: state.conflicts.clone(),
                can_continue: state.can_continue,
                files: if conflict.as_ref().is_some_and(|conflict| {
                    conflict
                        .files
                        .iter()
                        .map(|f| &f.path)
                        .eq(state.conflicts.iter())
                }) {
                    conflict
                        .as_ref()
                        .map(|conflict| conflict.files.clone())
                        .unwrap_or_default()
                } else {
                    self.conflict_files(&state.conflicts)
                },
            }),
            bisect: self.bisect.as_ref().map(|state| BisectDto {
                running: state.running,
                original: state.original.clone(),
                current: state.current.as_ref().map(bisect_commit_dto),
                steps_left: state.steps_left,
                first_bad: state.first_bad.as_ref().map(bisect_commit_dto),
            }),
            rebase_plan: self.rebase_plan.clone(),
            conflict_magic: self.conflict_magic.clone(),
            conflict_file: self.conflict_file_view(),
            preview: self.preview.as_ref().map(|preview| MergePreviewDto {
                kind: preview.kind.clone(),
                source: preview.source.clone(),
                head: preview.head.clone(),
                source_id: preview.source_id.clone(),
                commits: preview
                    .commits
                    .iter()
                    .map(|commit| PreviewCommitDto {
                        id: commit.id.clone(),
                        short_id: commit.short_id.clone(),
                        summary: commit.summary.clone(),
                    })
                    .collect(),
                fast_forward: preview.fast_forward,
                conflicts: preview.conflicts.clone(),
                can_execute: preview.can_execute,
            }),
        }
    }

    /// The conflict that currently blocks the writing actions: a stash pop
    /// flag the session carries, otherwise git's cherry-pick state.
    fn conflict(&self) -> Option<ConflictDto> {
        self.conflict_with(&self.unmerged())
    }

    /// Same as [`Self::conflict`] with a precomputed unmerged-path list, so a
    /// snapshot runs `ls-files -u` once instead of once per conflict check.
    fn conflict_with(&self, unmerged: &[String]) -> Option<ConflictDto> {
        let (kind, summary) = if self.stash_conflict {
            (
                "stash_pop",
                "stash pop has conflicts · resolve, stage, then continue or abort",
            )
        } else if git::operation_in_progress(&self.root) == Some("cherry-pick") {
            (
                "cherry_pick",
                "cherry-pick has conflicts · resolve, stage, then continue or abort",
            )
        } else if matches!(
            // A merge or rebase has its own banner (`operation`); the generic
            // conflict banner stays out of its way.
            git::operation_in_progress(&self.root),
            Some("merge" | "rebase")
        ) {
            return None;
        } else if !unmerged.is_empty() {
            (
                "other",
                "unresolved conflicts · resolve them outside this view or finish the running operation first",
            )
        } else {
            return None;
        };
        Some(ConflictDto {
            kind: kind.to_string(),
            summary: summary.to_string(),
            files: self.conflict_files(unmerged),
        })
    }

    /// The unmerged paths of the index, sorted.
    fn unmerged(&self) -> Vec<String> {
        git::unmerged_file_list(&self.root)
    }

    /// Reads a blob of the index (stage side) as display content; `None`
    /// where the side is too large or binary, with the flags in the DTO.
    fn side_content(&self, sha: Option<&str>) -> Option<ContentView> {
        sha.and_then(|sha| git::blob_view(&self.root, sha, MAX_CONFLICT_BYTES))
    }

    fn side_text(&self, sha: Option<&str>) -> Option<String> {
        match self.side_content(sha)? {
            ContentView::Text { text, .. } => Some(text),
            _ => None,
        }
    }

    /// The sides of the work-tree file: a missing file is absent (a deleted
    /// side), a binary or oversized file only counts as such.
    fn worktree_flags(&self, path: &str) -> (bool, bool, Option<String>) {
        let target = self.root.join(path);
        let Ok(meta) = std::fs::symlink_metadata(&target) else {
            return (false, false, None);
        };
        // A symlink or directory is never read or written through: it cannot
        // be resolved as text in the browser.
        if !meta.is_file() {
            return (true, false, None);
        }
        let (binary, too_large) = git::worktree_unresolvable(&self.root, path, MAX_CONFLICT_BYTES);
        if binary || too_large {
            return (binary, too_large, None);
        }
        match std::fs::read(&target)
            .ok()
            .map(|bytes| classify_content(&bytes, MAX_CONFLICT_BYTES))
        {
            Some(ContentView::Text { text, .. }) => (false, false, Some(text)),
            Some(ContentView::Binary) => (true, false, None),
            Some(ContentView::TooLarge) => (false, true, None),
            None => (false, false, None),
        }
    }

    /// The conflict rows for `paths`: the three index stages as text, plus
    /// whether the work-tree file is binary or too large for the browser.
    fn conflict_files(&self, paths: &[String]) -> Vec<ConflictFileDto> {
        paths
            .iter()
            .map(|path| {
                let stages = git::conflict_stages(&self.root, path);
                let (binary, too_large, _) = self.worktree_flags(path);
                ConflictFileDto {
                    path: path.clone(),
                    base: self.side_text(stages.base.as_deref()),
                    ours: self.side_text(stages.ours.as_deref()),
                    theirs: self.side_text(stages.theirs.as_deref()),
                    binary,
                    too_large,
                }
            })
            .collect()
    }

    /// The modal's view of the path `conflict_open` loaded, while it is still
    /// unmerged: stages as text plus the work-tree text (or the text
    /// `conflict_save` last wrote).
    fn conflict_file_view(&self) -> Option<ConflictFileViewDto> {
        let path = self.conflict_open.as_deref()?;
        if !self.unmerged().iter().any(|candidate| candidate == path) {
            return None;
        }
        let stages = git::conflict_stages(&self.root, path);
        let (binary, too_large, worktree) = self.worktree_flags(path);
        let text = if binary || too_large {
            None
        } else {
            self.conflict_text.clone().or(worktree)
        };
        Some(ConflictFileViewDto {
            path: path.to_string(),
            base: self.side_text(stages.base.as_deref()),
            ours: self.side_text(stages.ours.as_deref()),
            theirs: self.side_text(stages.theirs.as_deref()),
            binary,
            too_large,
            text,
        })
    }

    /// True when `path` is currently unmerged in the index.
    fn is_unmerged(&self, path: &str) -> bool {
        self.unmerged().iter().any(|candidate| candidate == path)
    }

    /// Refuses a writing action while a conflict or another git operation is
    /// running. The conflict actions and stage/unstage/diff do not call this.
    fn refuse_busy(&self, what: &str) -> Result<(), Failure> {
        if self.conflict().is_some() {
            return Err(Failure::conflict(format!(
                "cannot {what} during a conflict · resolve or abort it first"
            )));
        }
        if git::operation_in_progress(&self.root) == Some("bisect") {
            return Err(Failure::conflict(format!(
                "cannot {what} while a bisect runs · end the bisect first"
            )));
        }
        if let Some(kind) = git::operation_in_progress(&self.root) {
            return Err(Failure::conflict(format!(
                "cannot {what} during a {kind} · finish or abort it first"
            )));
        }
        Ok(())
    }

    /// True while git reports a bisect marker of any kind (running or settled,
    /// markers stay until `bisect_reset`).
    fn bisect_markers(&self) -> bool {
        git::operation_in_progress(&self.root) == Some("bisect")
    }

    /// Reads the bisect state from git's markers; the session's last output
    /// parse supplies the `roughly N steps` (and a verdict git has not logged
    /// yet). When no bisect exists any more (reset, or ended outside), the
    /// remembered output is dropped so a later bisect cannot inherit it.
    fn refresh_bisect(&mut self) {
        let state = git::bisect_state(&self.root, self.bisect_output.as_ref());
        if state.is_none() {
            self.bisect_output = None;
        }
        self.bisect = state;
    }

    /// After a bisect command: remember its parse, refresh history, plan and
    /// workspace (HEAD moved), close open details and end an amend draft (the
    /// HEAD it pointed at is gone).
    fn after_bisect(&mut self, output: git::BisectOutput) {
        self.bisect_output = Some(output);
        self.composer.set_amending(false);
        self.reload_history();
        self.rebuild_plan(self.view.basis, false);
        self.refresh_workspace();
        self.diff = None;
        self.commit = None;
    }

    /// Reads the stash list, the reflog and the pushed state of HEAD.
    fn refresh_git_tools(&mut self) {
        self.stashes = git::stashes(&self.root);
        if let Some(detail) = &mut self.stash_detail {
            if let Some(position) = self.stashes.iter().position(|stash| stash.id == detail.id) {
                detail.index = position;
            } else {
                self.stash_detail = None;
            }
        }
        self.reflog = git::reflog(&self.root);
        self.head_pushed = git::head_pushed(&self.root);
    }

    /// Records a report of an action: the next `message_id` makes the web UI
    /// show it once as a toast. Config warnings stay in `warnings`.
    fn note(&mut self, text: String) {
        self.message_id += 1;
        self.message = Some(text);
    }

    /// Applies one action. A writing action raises `revision` exactly once; an
    /// action that fails leaves the form exactly as it was.
    pub fn apply(&mut self, action: Action) -> Result<Snapshot, Failure> {
        let composer = self.composer.clone();
        // A preview survives only its own action and the pure read actions.
        let keeps_preview = matches!(
            &action,
            Action::BranchPreview { .. }
                | Action::Diff { .. }
                | Action::HistorySelect { .. }
                | Action::HistoryDiff { .. }
                | Action::HistoryBasis { .. }
                | Action::StashShow { .. }
                | Action::Compare { .. }
                | Action::ConflictMagicPreview { .. }
                | Action::RebasePlan { .. }
        );
        let keeps_compare = keeps_preview || matches!(&action, Action::Refresh);
        match self.run(action) {
            Ok(()) => {
                if !keeps_preview {
                    self.preview = None;
                    self.rebase_plan = None;
                }
                if !keeps_compare {
                    self.compare = None;
                }
                self.revision += 1;
                Ok(self.snapshot())
            }
            Err(failure) => {
                self.composer = composer;
                Err(failure)
            }
        }
    }

    fn run(&mut self, action: Action) -> Result<(), Failure> {
        match action {
            Action::SetField { field, value } => {
                self.composer.set_field(Field::from(field), value);
                Ok(())
            }
            Action::PickType { kind } => {
                if self.composer.pick_type(&kind) {
                    Ok(())
                } else {
                    Err(Failure::bad_request(format!(
                        "`{kind}` is not a type of the active profile"
                    )))
                }
            }
            Action::PickScope { scope } => {
                self.composer.pick_scope(scope);
                Ok(())
            }
            Action::Reuse { id } => {
                // The same list the snapshot shows — not a shorter one, or ids
                // the client just received would be refused.
                let past = self
                    .history
                    .iter()
                    .find(|commit| commit.id == id || commit.short_id == id)
                    .ok_or_else(|| {
                        Failure::bad_request(format!("no commit `{id}` in the history"))
                    })?;
                self.composer.apply_reuse(past.reused());
                Ok(())
            }
            Action::Repair => {
                self.composer.repair();
                self.composer.revalidate();
                Ok(())
            }
            Action::Write => {
                let message = self.finish_message()?;
                self.note(message);
                Ok(())
            }
            Action::Commit => {
                self.refuse_busy("commit")?;
                let message = self.finish_message()?;
                let amending = self.composer.amending();
                let result = if amending {
                    git::commit_amend(&self.root, &message)
                } else {
                    git::commit(&self.root, &message)
                };
                match result {
                    Ok(said) => {
                        if amending {
                            self.composer.set_amending(false);
                        }
                        self.note(said.combined().trim().to_string());
                        if let Some(info) = git::open(&self.root) {
                            // A commit does not reseed the draft; the next
                            // refresh does it if HEAD really moved.
                            self.observed_branch = info.branch.clone();
                            self.composer.note_branch(&info.branch);
                        }
                        self.reload_history();
                        self.rebuild_plan(self.view.basis, false);
                        self.refresh_workspace();
                        self.diff = None;
                        self.commit = None;
                        Ok(())
                    }
                    Err(CommitFailure::Refused(said)) => {
                        let said = said.trim();
                        Err(Failure::conflict(if said.is_empty() {
                            "git refused the commit".to_string()
                        } else {
                            format!("git refused the commit: {said}")
                        }))
                    }
                    Err(CommitFailure::Spawn(error)) => {
                        Err(Failure::internal(format!("cannot run git: {error}")))
                    }
                }
            }
            Action::HistoryBasis { basis } => {
                let mapped = match basis {
                    BasisDto::Auto => Basis::Auto,
                    BasisDto::Tag => Basis::Tag,
                    BasisDto::Branch => Basis::Branch,
                    BasisDto::Recent => Basis::Recent(20),
                    BasisDto::Next => self.view.basis.next(),
                };
                self.view.basis = mapped;
                self.commit = None;
                self.rebuild_plan(mapped, false);
                Ok(())
            }
            Action::HistorySelect { id } => {
                let index = self
                    .history
                    .iter()
                    .position(|commit| commit.id == id || commit.short_id == id)
                    .ok_or_else(|| {
                        Failure::bad_request(format!("no commit `{id}` in the history"))
                    })?;
                self.view.selected = index;
                let detail = self.commit_detail(index);
                self.commit = Some(detail);
                Ok(())
            }
            Action::HistoryDiff {
                id,
                path,
                context,
                ignore_whitespace,
            } => {
                let index = self
                    .history
                    .iter()
                    .position(|commit| commit.id == id || commit.short_id == id)
                    .ok_or_else(|| {
                        Failure::bad_request(format!("no commit `{id}` in the history"))
                    })?;
                if self
                    .commit
                    .as_ref()
                    .is_none_or(|commit| commit.id != self.history[index].id)
                {
                    self.commit = Some(self.commit_detail(index));
                }
                let commit = self.commit.as_mut().expect("just loaded");
                if !commit.files.iter().any(|file| file.path == path) {
                    return Err(Failure::bad_request(format!(
                        "`{path}` is not part of commit `{id}`"
                    )));
                }
                let merge = commit.merge;
                let full_id = self.history[index].id.clone();
                let diff = git::commit_diff(
                    &self.root,
                    &full_id,
                    &path,
                    merge,
                    git::DiffOptions {
                        context,
                        ignore_whitespace,
                    },
                );
                commit.diff = Some(DiffDto {
                    path,
                    staged: false,
                    text: diff.text,
                    truncated: diff.truncated,
                });
                Ok(())
            }
            Action::Compare {
                base,
                target,
                path,
                context,
                ignore_whitespace,
            } => {
                let base_id = git::resolve_commit(&self.root, &base)
                    .ok_or_else(|| Failure::bad_request(format!("no commit `{base}`")))?;
                let target_id = git::resolve_commit(&self.root, &target)
                    .ok_or_else(|| Failure::bad_request(format!("no commit `{target}`")))?;
                if base_id == target_id {
                    return Err(Failure::bad_request("choose two different commits"));
                }
                let files: Vec<CommitFileDto> =
                    git::compare_files(&self.root, &base_id, &target_id)
                        .into_iter()
                        .map(|file| CommitFileDto {
                            path: file.path,
                            origin: file.origin,
                            add: file.add,
                            del: file.del,
                        })
                        .collect();
                let diff = if let Some(path) = path {
                    if !files.iter().any(|file| file.path == path) {
                        return Err(Failure::bad_request(format!(
                            "`{path}` is not changed between these commits"
                        )));
                    }
                    let text = git::compare_diff(
                        &self.root,
                        &base_id,
                        &target_id,
                        &path,
                        git::DiffOptions {
                            context,
                            ignore_whitespace,
                        },
                    );
                    Some(DiffDto {
                        path,
                        staged: false,
                        text: text.text,
                        truncated: text.truncated,
                    })
                } else {
                    None
                };
                let short_for = |id: &str| {
                    self.history
                        .iter()
                        .find(|commit| commit.id == id)
                        .map_or_else(
                            || short_id(id).to_string(),
                            |commit| commit.short_id.clone(),
                        )
                };
                self.compare = Some(CompareDto {
                    base_id: base_id.clone(),
                    base_short: short_for(&base_id),
                    target_id: target_id.clone(),
                    target_short: short_for(&target_id),
                    files,
                    diff,
                });
                Ok(())
            }
            Action::Export => {
                let Some(plan) = self.view.plan.clone() else {
                    return Err(Failure::conflict("nothing to export yet"));
                };
                if plan.commits.is_empty() {
                    return Err(Failure::conflict(
                        "nothing to export · nothing new in this window",
                    ));
                }
                let name = release::note_name();
                let text = release::render_section(&plan, Some(&clock::today()));
                match std::fs::write(self.root.join(name), text) {
                    Ok(()) => {
                        self.note(format!("wrote {name}"));
                        Ok(())
                    }
                    Err(error) => Err(Failure::internal(format!("cannot write {name}: {error}"))),
                }
            }
            Action::Checkout { name } => {
                self.refuse_busy("check out a branch")?;
                let branch = self
                    .branches
                    .branches
                    .iter()
                    .find(|branch| branch.name == name || branch.checkout_name() == name)
                    .ok_or_else(|| Failure::bad_request(format!("no branch `{name}`")))?;
                let target = branch.checkout_name();
                // A remote row (`origin/main`) resolves to its local branch; when
                // that is HEAD, git would exit 0 with "Already on ..." and the
                // server would report a change that did not happen.
                if branch.is_head || target == self.branch() {
                    return Err(Failure::conflict(format!(
                        "`{}` is already checked out",
                        branch.name
                    )));
                }
                git::checkout(&self.root, &target).map_err(git_failure)?;
                self.composer.set_amending(false);
                self.after_branch_change();
                self.commit = None;
                self.note(format!("checked out `{target}`"));
                Ok(())
            }
            Action::CreateBranch { name } => {
                self.refuse_busy("create a branch")?;
                let name = name.trim();
                if name.is_empty() {
                    return Err(Failure::bad_request("branch name is empty"));
                }
                git::create_branch(&self.root, name).map_err(git_failure)?;
                self.composer.set_amending(false);
                self.after_branch_change();
                self.commit = None;
                self.note(format!("created and checked out `{name}`"));
                Ok(())
            }
            Action::TagCreate { name } => {
                if let Some(conflict) = self.conflict() {
                    return Err(Failure::conflict(format!(
                        "cannot tag during a {} conflict · finish or abort it first",
                        conflict.kind
                    )));
                }
                if self.bisect_markers() {
                    return Err(Failure::conflict(
                        "cannot tag during a bisect · end the bisect first",
                    ));
                }
                if let Some(kind) = git::operation_in_progress(&self.root) {
                    return Err(Failure::conflict(format!(
                        "cannot tag during a {kind} · finish or abort it first"
                    )));
                }
                let version = match name {
                    Some(raw) => release::SemVer::parse(&raw).ok_or_else(|| {
                        Failure::bad_request(format!("`{raw}` is not a version · expected vX.Y.Z"))
                    })?,
                    None => {
                        let suggestion = self
                            .tag_suggestion
                            .clone()
                            .ok_or_else(|| Failure::conflict("no tag suggestion yet"))?;
                        if suggestion.bump == release::Bump::None {
                            return Err(Failure::conflict(
                                "nothing to tag · no release-worthy commit since the last tag",
                            ));
                        }
                        if suggestion.exists {
                            return Err(Failure::conflict(format!(
                                "tag v{} already exists",
                                suggestion.next
                            )));
                        }
                        if !self.on_default_branch {
                            return Err(Failure::conflict(
                                "automatic tags are only set on the default branch",
                            ));
                        }
                        suggestion.next
                    }
                };
                // Semantic duplicate check: `0.6.0` and `v0.6.0` are the same
                // version, and so are prefixed tags of the configured family.
                if git::tags(&self.root)
                    .iter()
                    .any(|existing| release::version_of_tag(existing) == Some(version))
                {
                    return Err(Failure::conflict(format!(
                        "a tag for version {version} already exists"
                    )));
                }
                let prefix = self.config().release_tag_prefix.clone();
                let tag = format!("{prefix}v{version}");
                git::create_tag(&self.root, &tag, &format!("commitsmith {version}"))
                    .map_err(git_failure)?;
                self.created_tag = Some(tag.clone());
                self.reload_history();
                self.rebuild_plan(self.view.basis, false);
                self.note(format!("tagged {tag} locally"));
                Ok(())
            }
            Action::StashPush { message, untracked } => {
                self.refuse_busy("stash")?;
                if git::working_tree_clean(&self.root) {
                    return Err(Failure::conflict(
                        "nothing to stash · the working tree is clean",
                    ));
                }
                let message = message
                    .map(|text| text.trim().to_string())
                    .filter(|text| !text.is_empty());
                if let Some(message) = &message {
                    if message.contains('\n') || message.contains('\r') {
                        return Err(Failure::bad_request("stash message must be a single line"));
                    }
                }
                git::stash_push(&self.root, message.as_deref(), untracked).map_err(git_failure)?;
                self.refresh_workspace();
                self.diff = None;
                self.note("stashed".to_string());
                Ok(())
            }
            Action::StashPop { index } => self.restore_stash(index, false),
            Action::StashApply { index } => self.restore_stash(index, true),
            Action::StashDrop { index } => {
                if self.stash_conflict {
                    return Err(Failure::conflict(
                        "cannot drop a stash during its pop conflict · continue or abort first",
                    ));
                }
                if index >= self.stashes.len() {
                    return Err(Failure::not_found(format!("no stash `stash@{{{index}}}`")));
                }
                git::stash_drop(&self.root, index).map_err(git_failure)?;
                self.refresh_workspace();
                self.note(format!("dropped stash@{{{index}}}"));
                Ok(())
            }
            Action::StashShow {
                index,
                path,
                context,
                ignore_whitespace,
            } => {
                let entry =
                    self.stashes.get(index).cloned().ok_or_else(|| {
                        Failure::not_found(format!("no stash `stash@{{{index}}}`"))
                    })?;
                let files: Vec<CommitFileDto> = git::stash_files(&self.root, index)
                    .into_iter()
                    .map(|file| CommitFileDto {
                        path: file.path,
                        origin: file.origin,
                        add: file.add,
                        del: file.del,
                    })
                    .collect();
                let diff = if let Some(path) = path {
                    if !files.iter().any(|file| file.path == path) {
                        return Err(Failure::bad_request(format!(
                            "`{path}` is not part of stash@{index}"
                        )));
                    }
                    let text = git::stash_diff(
                        &self.root,
                        index,
                        &path,
                        git::DiffOptions {
                            context,
                            ignore_whitespace,
                        },
                    );
                    Some(DiffDto {
                        path,
                        staged: false,
                        text: text.text,
                        truncated: text.truncated,
                    })
                } else {
                    None
                };
                self.stash_detail = Some(StashDetailDto {
                    index,
                    id: entry.id,
                    message: entry.message,
                    files,
                    diff,
                });
                Ok(())
            }
            Action::CherryPick { id } => {
                self.refuse_busy("cherry-pick")?;
                if !git::valid_commit_id(&id) {
                    return Err(Failure::bad_request(format!("`{id}` is not a commit id")));
                }
                if !git::working_tree_clean(&self.root) {
                    return Err(Failure::conflict("cherry-pick needs a clean working tree"));
                }
                let Some(target) = git::resolve_commit(&self.root, &id) else {
                    return Err(Failure::bad_request(format!("no commit `{id}`")));
                };
                let result = git::cherry_pick(&self.root, &target);
                if git::operation_in_progress(&self.root) == Some("cherry-pick")
                    || git::unmerged_paths(&self.root)
                {
                    self.reload_history();
                    self.rebuild_plan(self.view.basis, false);
                    self.refresh_workspace();
                    self.diff = None;
                    self.commit = None;
                    self.note(
                        "cherry-pick has conflicts · resolve, stage, then continue or abort"
                            .to_string(),
                    );
                    return Ok(());
                }
                if let Err(error) = result {
                    return Err(git_failure(error));
                }
                self.reload_history();
                self.rebuild_plan(self.view.basis, false);
                self.refresh_workspace();
                self.diff = None;
                self.commit = None;
                self.composer.set_amending(false);
                self.note(format!("cherry-picked {}", short_id(&target)));
                Ok(())
            }
            Action::CherryPickContinue => {
                if self.conflict_kind() != Some("cherry_pick") {
                    return Err(Failure::conflict("no cherry-pick conflict to continue"));
                }
                if git::unmerged_paths(&self.root) {
                    return Err(Failure::conflict("resolve and stage all conflicts first"));
                }
                git::cherry_pick_continue(&self.root).map_err(git_failure)?;
                self.reload_history();
                self.rebuild_plan(self.view.basis, false);
                self.refresh_workspace();
                self.diff = None;
                self.commit = None;
                self.composer.set_amending(false);
                self.note("cherry-pick continued".to_string());
                Ok(())
            }
            Action::CherryPickAbort => {
                if self.conflict_kind() != Some("cherry_pick") {
                    return Err(Failure::conflict("no cherry-pick conflict to abort"));
                }
                git::cherry_pick_abort(&self.root).map_err(git_failure)?;
                self.reload_history();
                self.rebuild_plan(self.view.basis, false);
                self.refresh_workspace();
                self.diff = None;
                self.commit = None;
                self.note("cherry-pick aborted".to_string());
                Ok(())
            }
            Action::StashPopContinue => {
                if !self.stash_conflict {
                    return Err(Failure::conflict("no stash pop conflict to continue"));
                }
                if git::unmerged_paths(&self.root) {
                    return Err(Failure::conflict("resolve and stage all conflicts first"));
                }
                self.stash_conflict = false;
                self.refresh_workspace();
                self.note("conflict resolved; stash entry kept".to_string());
                Ok(())
            }
            Action::StashPopAbort => {
                if !self.stash_conflict {
                    return Err(Failure::conflict("no stash pop conflict to abort"));
                }
                git::stash_pop_abort(&self.root).map_err(git_failure)?;
                self.stash_conflict = false;
                self.refresh_workspace();
                self.diff = None;
                self.note("stash pop aborted; stash entry kept".to_string());
                Ok(())
            }
            Action::AmendLoad { replace } => {
                self.refuse_busy("amend")?;
                if !replace && !self.composer.draft_empty() {
                    return Err(Failure::conflict("draft is not empty"));
                }
                let message = git::head_message(&self.root)
                    .map_err(|_| Failure::conflict("nothing to amend · no commit yet"))?;
                let parsed = commitsmith_core::domain::commit::parse(&message);
                if parsed.header_ok {
                    self.composer.apply_amend(parsed.commit);
                } else {
                    let Some(head) = git::recent_commits(&self.root, 1).into_iter().next() else {
                        return Err(Failure::conflict("nothing to amend · no commit yet"));
                    };
                    self.composer.apply_reuse(head.reused());
                    self.composer.set_amending(true);
                }
                Ok(())
            }
            Action::AmendCancel => {
                self.composer.cancel_amend();
                Ok(())
            }
            Action::UndoLast => {
                self.refuse_busy("undo")?;
                let parents = git::head_parent_count(&self.root);
                if parents == 0 {
                    return Err(Failure::conflict("cannot undo the first commit"));
                }
                if parents > 1 {
                    return Err(Failure::conflict("cannot undo a merge commit"));
                }
                git::undo_last(&self.root).map_err(git_failure)?;
                self.composer.set_amending(false);
                self.reload_history();
                self.rebuild_plan(self.view.basis, false);
                self.refresh_workspace();
                self.diff = None;
                self.commit = None;
                self.note("undid last commit (soft)".to_string());
                Ok(())
            }
            Action::ResetTo { id, mode } => {
                self.refuse_busy("reset")?;
                let mode = match mode.as_str() {
                    "soft" | "mixed" | "hard" => mode,
                    other => {
                        return Err(Failure::bad_request(format!(
                            "unknown reset mode `{other}` · expected soft, mixed or hard"
                        )));
                    }
                };
                if !git::valid_commit_id(&id) {
                    return Err(Failure::bad_request(format!("`{id}` is not a commit id")));
                }
                let Some(target) = git::resolve_commit(&self.root, &id) else {
                    return Err(Failure::bad_request(format!("no commit `{id}`")));
                };
                if !git::is_ancestor(&self.root, &target, "HEAD") {
                    return Err(Failure::conflict(format!(
                        "`{}` is not an ancestor of HEAD",
                        short_id(&target)
                    )));
                }
                if mode == "hard" && !git::working_tree_clean(&self.root) {
                    return Err(Failure::conflict("hard reset needs a clean working tree"));
                }
                git::reset_to(&self.root, &target, &mode).map_err(git_failure)?;
                self.composer.set_amending(false);
                self.reload_history();
                self.rebuild_plan(self.view.basis, false);
                self.refresh_workspace();
                self.diff = None;
                self.commit = None;
                self.note(format!("reset to {} ({mode})", short_id(&target)));
                Ok(())
            }
            Action::BisectStart { good, bad } => self.bisect_start(&good, bad.as_deref()),
            Action::BisectMark { verdict } => self.bisect_mark(&verdict),
            Action::BisectSkip => self.bisect_skip(),
            Action::BisectReset => self.bisect_reset(),
            Action::BranchPreview { kind, source } => self.preview_merge(&kind, &source),
            Action::BranchMerge {
                source,
                head,
                source_id,
            } => self.run_branch_operation("merge", &source, &head, &source_id),
            Action::BranchRebase {
                source,
                head,
                source_id,
            } => self.run_branch_operation("rebase", &source, &head, &source_id),
            Action::RebasePlan { onto } => self.interactive_plan(&onto),
            Action::RebaseInteractive {
                onto,
                head,
                onto_id,
                steps,
            } => self.interactive_rebase(&onto, &head, &onto_id, &steps),
            Action::OperationContinue => self.continue_operation(),
            Action::OperationAbort => self.abort_operation(),
            Action::ConflictOpen { path } => self.conflict_open(&path),
            Action::ConflictResolve { path, choice } => self.conflict_resolve(&path, &choice),
            Action::ConflictMagicPreview { path } => self.conflict_magic_preview(&path),
            Action::ConflictMagicApply { path } => self.conflict_magic_apply(&path),
            Action::ConflictSave { path, text } => self.conflict_save(&path, text),
            Action::Stage { paths } => self.change_index(&paths, true),
            Action::Unstage { paths } => self.change_index(&paths, false),
            Action::StageSelection {
                path,
                hunk,
                lines,
                context,
            } => self.change_selection(&path, false, hunk, &lines, context),
            Action::UnstageSelection {
                path,
                hunk,
                lines,
                context,
            } => self.change_selection(&path, true, hunk, &lines, context),
            Action::Revert { paths } => self.discard(&paths),
            Action::SuggestBranch {
                kind,
                ticket,
                description,
            } => {
                self.branch_preview = self.preview_branch(&kind, ticket.as_deref(), &description);
                Ok(())
            }
            Action::Refresh => {
                self.after_branch_change();
                Ok(())
            }
            Action::Diff {
                path,
                staged,
                context,
                ignore_whitespace,
            } => {
                // An unmerged path has no staged/worktree split to choose
                // from: the diff is the work-tree file as it is (markers and
                // all), the raw source for the conflict view, in both modes.
                if self.is_unmerged(&path) {
                    let (binary, too_large, text) = self.worktree_flags(&path);
                    self.diff = Some(DiffDto {
                        path,
                        staged,
                        text: text.unwrap_or_default(),
                        truncated: binary || too_large,
                    });
                    return Ok(());
                }
                let file = self
                    .files
                    .iter()
                    .find(|file| file.path == path)
                    .ok_or_else(|| Failure::bad_request(format!("no changed file `{path}`")))?;
                if staged && !file.is_staged() {
                    return Err(Failure::bad_request(format!(
                        "`{path}` has no staged change"
                    )));
                }
                if !staged && !file.is_unstaged() {
                    return Err(Failure::bad_request(format!(
                        "`{path}` has no unstaged change"
                    )));
                }
                let untracked = file.worktree
                    == Some(commitsmith_core::domain::workspace::FileState::Untracked);
                let diff = if untracked {
                    git::untracked_diff(&self.root, &path)
                } else {
                    git::diff_limited(
                        &self.root,
                        &path,
                        staged,
                        git::DiffOptions {
                            context,
                            ignore_whitespace,
                        },
                    )
                };
                self.diff = Some(DiffDto {
                    path,
                    staged,
                    text: diff.text,
                    truncated: diff.truncated,
                });
                Ok(())
            }
        }
    }

    /// The kind of the active conflict, when there is one.
    fn conflict_kind(&self) -> Option<&'static str> {
        match self.conflict()?.kind.as_str() {
            "cherry_pick" => Some("cherry_pick"),
            "stash_pop" => Some("stash_pop"),
            _ => None,
        }
    }

    /// `stash_pop` / `stash_apply`: a conflicted restore is not an error — the
    /// entry stays and the session shows the conflict banner until resolved.
    fn restore_stash(&mut self, index: usize, apply_only: bool) -> Result<(), Failure> {
        self.refuse_busy(if apply_only {
            "apply a stash"
        } else {
            "pop a stash"
        })?;
        if index >= self.stashes.len() {
            return Err(Failure::not_found(format!("no stash `stash@{{{index}}}`")));
        }
        let result = if apply_only {
            git::stash_apply(&self.root, index)
        } else {
            git::stash_pop(&self.root, index)
        };
        let verb = if apply_only { "apply" } else { "pop" };
        if git::unmerged_paths(&self.root) {
            self.stash_conflict = true;
            self.refresh_workspace();
            self.diff = None;
            self.note(format!(
                "stash {verb} has conflicts · resolve, stage, then continue or abort"
            ));
            return Ok(());
        }
        if let Err(error) = result {
            return Err(git_failure(error));
        }
        self.refresh_workspace();
        self.diff = None;
        let done = if apply_only { "applied" } else { "popped" };
        self.note(format!("{done} stash@{{{index}}}"));
        Ok(())
    }

    /// `stage`/`unstage`: git does it, then the file list is read again and the
    /// diff closes — a reload must not leave a stale diff open.
    fn change_index(&mut self, paths: &[String], stage: bool) -> Result<(), Failure> {
        if paths.is_empty() {
            return Err(Failure::bad_request("no paths given"));
        }
        let result = if stage {
            git::stage(&self.root, paths)
        } else {
            git::unstage(&self.root, paths)
        };
        result.map_err(git_failure)?;
        self.refresh_workspace();
        self.diff = None;
        Ok(())
    }

    /// Stage or unstage selected lines of one diff hunk. Untracked files and
    /// conflicts have no line-level index, so they are refused with a hint.
    fn change_selection(
        &mut self,
        path: &str,
        unstage: bool,
        hunk: usize,
        lines: &[usize],
        context: Option<u32>,
    ) -> Result<(), Failure> {
        if !git::safe_change_path(path) {
            return Err(Failure::bad_request(format!(
                "`{path}` is not a relative path inside the repository"
            )));
        }
        if self.is_unmerged(path) {
            return Err(Failure::conflict(
                "a conflicted file must be resolved as a whole",
            ));
        }
        let file = self
            .files
            .iter()
            .find(|file| file.path == path)
            .ok_or_else(|| Failure::bad_request(format!("no changed file `{path}`")))?;
        if unstage {
            if !file.is_staged() {
                return Err(Failure::bad_request(format!(
                    "`{path}` has no staged change"
                )));
            }
        } else {
            if file.worktree == Some(commitsmith_core::domain::workspace::FileState::Untracked) {
                return Err(Failure::bad_request(
                    "an untracked file can only be staged as a whole",
                ));
            }
            if !file.is_unstaged() {
                return Err(Failure::bad_request(format!(
                    "`{path}` has no unstaged change"
                )));
            }
        }
        git::apply_selection(&self.root, path, unstage, hunk, lines, context)
            .map_err(git_failure)?;
        self.refresh_workspace();
        if let Some(current) = self.diff.clone() {
            if current.path == path {
                let file = self.files.iter().find(|file| file.path == path);
                let mut reload_staged = unstage;
                let mut still = file.is_some_and(|file| {
                    if unstage {
                        file.is_staged()
                    } else {
                        file.is_unstaged()
                    }
                });
                // When the selected side became empty, show the other side
                // instead of dropping the diff the user was looking at.
                if !still {
                    if let Some(file) = file {
                        let other_available = if unstage {
                            file.is_unstaged()
                                && file.worktree
                                    != Some(
                                        commitsmith_core::domain::workspace::FileState::Untracked,
                                    )
                        } else {
                            file.is_staged()
                        };
                        if other_available {
                            reload_staged = !unstage;
                            still = true;
                        }
                    }
                }
                if still {
                    let loaded = git::diff_limited(
                        &self.root,
                        path,
                        reload_staged,
                        git::DiffOptions {
                            context,
                            ignore_whitespace: false,
                        },
                    );
                    self.diff = Some(DiffDto {
                        path: path.to_string(),
                        staged: reload_staged,
                        text: loaded.text,
                        truncated: loaded.truncated,
                    });
                } else {
                    self.diff = None;
                }
            }
        }
        Ok(())
    }

    /// `revert`: throws away what the work tree holds for `paths`; the index
    /// is never touched. In a batch an unknown path or an index-only change is
    /// skipped; a single one is refused.
    fn discard(&mut self, paths: &[String]) -> Result<(), Failure> {
        if paths.is_empty() {
            return Err(Failure::bad_request("no paths given"));
        }
        if let Some(kind) = git::operation_in_progress(&self.root) {
            return Err(Failure::conflict(format!(
                "cannot discard during a {kind} · finish or abort it first"
            )));
        }
        for path in paths {
            if !git::safe_change_path(path) {
                return Err(Failure::bad_request(format!(
                    "`{path}` is not a relative path inside the repository"
                )));
            }
        }
        let changes = git::changes(&self.root);
        let single = paths.len() == 1;
        let mut seen: Vec<&str> = Vec::new();
        let mut discarded = 0usize;
        let mut skipped = 0usize;
        for path in paths {
            if seen.contains(&path.as_str()) {
                continue;
            }
            seen.push(path.as_str());
            // A staged-deleted and recreated file has two rows with the same
            // path; the worktree row is the one this action belongs to.
            let file = changes
                .iter()
                .find(|file| file.path == *path && file.worktree.is_some())
                .or_else(|| changes.iter().find(|file| file.path == *path));
            let Some(file) = file else {
                if single {
                    return Err(Failure::not_found(format!("no changed file `{path}`")));
                }
                skipped += 1;
                continue;
            };
            if file.worktree.is_none() {
                if single {
                    return Err(Failure::conflict(
                        "nothing in the working tree to discard — unstage first",
                    ));
                }
                skipped += 1;
                continue;
            }
            match git::discard(&self.root, file) {
                Ok(true) => discarded += 1,
                Ok(false) => skipped += 1,
                Err(error) => {
                    // Earlier files may already be gone: let the view follow.
                    self.refresh_workspace();
                    self.diff = None;
                    return Err(git_failure(error));
                }
            }
        }
        if discarded == 0 {
            return Err(Failure::conflict(format!(
                "nothing to discard · {skipped} übersprungen"
            )));
        }
        self.refresh_workspace();
        self.diff = None;
        self.note(discard_note(discarded, skipped));
        Ok(())
    }

    /// Resolves a requested commit id for a bisect: hex only (400), then a
    /// real commit (400). `None` when the string is meant as "HEAD".
    fn bisect_commit(&self, id: &str, what: &str) -> Result<String, Failure> {
        if !git::valid_commit_id(id) {
            return Err(Failure::bad_request(format!(
                "`{id}` is not a commit id for the {what} end"
            )));
        }
        git::resolve_commit(&self.root, id)
            .ok_or_else(|| Failure::bad_request(format!("no commit `{id}` for the {what} end")))
    }

    /// `bisect_start { good, bad }`: `bad` defaults to HEAD, `good` is a hex
    /// commit id. Needs a clean tree (untracked count), no conflict, no open
    /// merge/rebase and no bisect yet. Git checks out the middle commit.
    fn bisect_start(&mut self, good: &str, bad: Option<&str>) -> Result<(), Failure> {
        if self.conflict().is_some() {
            return Err(Failure::conflict(
                "cannot start a bisect during a conflict · resolve or abort it first",
            ));
        }
        if let Some(kind) = git::operation_in_progress(&self.root) {
            let message = if kind == "bisect" {
                "a bisect is already running · end it first".to_string()
            } else {
                format!("cannot start a bisect during a {kind} · finish or abort it first")
            };
            return Err(Failure::conflict(message));
        }
        let Some(head) = git::head_commit(&self.root) else {
            return Err(Failure::conflict("nothing to bisect · no commit yet"));
        };
        let good = good.trim();
        let good_id = self.bisect_commit(good, "good")?;
        let bad_id = match bad.map(str::trim).filter(|bad| !bad.is_empty()) {
            Some(bad) => self.bisect_commit(bad, "bad")?,
            None => head,
        };
        if good_id == bad_id {
            return Err(Failure::conflict(
                "good and bad are the same commit · nothing to bisect",
            ));
        }
        let dirty = git::working_tree_changes(&self.root);
        if !dirty.is_empty() {
            return Err(Failure::conflict(format!(
                "bisect needs a clean working tree · {}",
                dirty.join(", ")
            )));
        }
        let output = git::bisect_start(&self.root, &good_id, &bad_id).map_err(git_failure)?;
        let said = bisect_note_started(&output);
        self.after_bisect(output);
        self.note(said);
        Ok(())
    }

    /// `bisect_mark { verdict }`: only while git still asks (running); clean
    /// tree needed. Git checks out the next candidate or settles on first bad.
    fn bisect_mark(&mut self, verdict: &str) -> Result<(), Failure> {
        let verdict = Verdict::parse(verdict).ok_or_else(|| {
            Failure::bad_request(format!(
                "unknown bisect verdict `{verdict}` · expected good or bad"
            ))
        })?;
        self.require_bisect_running()?;
        self.require_bisect_clean()?;
        let marked = self.bisect.as_ref().and_then(|state| state.current.clone());
        let output = git::bisect_mark(&self.root, verdict).map_err(git_failure)?;
        self.after_bisect(output);
        let said = self.bisect_note_mark(verdict, marked.as_ref());
        self.note(said);
        Ok(())
    }

    /// `bisect_skip`: skips the checked-out candidate while a bisect runs.
    fn bisect_skip(&mut self) -> Result<(), Failure> {
        self.require_bisect_running()?;
        self.require_bisect_clean()?;
        let skipped = self.bisect.as_ref().and_then(|state| state.current.clone());
        let output = git::bisect_skip(&self.root).map_err(git_failure)?;
        self.after_bisect(output);
        let said = self.bisect_note_skip(skipped.as_ref());
        self.note(said);
        Ok(())
    }

    /// `bisect_reset`: back to where the bisect started; clears the markers
    /// and the session's remembered output. Refused when no bisect exists.
    fn bisect_reset(&mut self) -> Result<(), Failure> {
        self.refresh_bisect();
        if self.bisect.is_none() {
            return Err(Failure::conflict("no bisect to end"));
        }
        git::bisect_reset(&self.root).map_err(git_failure)?;
        self.bisect_output = None;
        self.composer.set_amending(false);
        if let Some(info) = git::open(&self.root) {
            self.observed_branch = info.branch.clone();
            // Keeps the draft; the branch follows git back to where it was.
            self.composer.note_branch(&info.branch);
        }
        self.reload_history();
        self.rebuild_plan(self.view.basis, false);
        self.refresh_workspace();
        self.diff = None;
        self.commit = None;
        self.note("bisect beendet".to_string());
        Ok(())
    }

    /// A bisect must exist and still ask for tests; a settled one has the
    /// markers (so the reset is still offered) but no current candidate.
    fn require_bisect_running(&mut self) -> Result<(), Failure> {
        self.refresh_bisect();
        match &self.bisect {
            Some(state) if state.running => Ok(()),
            Some(_) => Err(Failure::conflict(
                "the bisect is settled · end it first (the first bad commit is known)",
            )),
            None => Err(Failure::conflict("no bisect running")),
        }
    }

    /// The bisect checkout fails on dirt with git's own message; refusing here
    /// names the paths first.
    fn require_bisect_clean(&self) -> Result<(), Failure> {
        let dirty = git::working_tree_changes(&self.root);
        if !dirty.is_empty() {
            return Err(Failure::conflict(format!(
                "bisect needs a clean working tree · {}",
                dirty.join(", ")
            )));
        }
        Ok(())
    }

    /// The note after `bisect_mark`: the culprit once the state settled,
    /// otherwise the marked commit and the remaining steps.
    fn bisect_note_mark(
        &self,
        verdict: Verdict,
        marked: Option<&commitsmith_core::domain::bisect::BisectCommit>,
    ) -> String {
        let state = self.bisect.as_ref();
        if let Some(first_bad) = state.and_then(|state| state.first_bad.as_ref()) {
            return bisect_note_first_bad(first_bad);
        }
        let word = match verdict {
            Verdict::Good => "gut",
            Verdict::Bad => "schlecht",
        };
        let short = marked.map_or("", |commit| commit.short_id.as_str());
        let steps = state.and_then(|state| state.steps_left);
        format!("{word}: {short}{}", bisect_steps(steps))
    }

    /// The note after `bisect_skip`; a skip can also settle the bisect.
    fn bisect_note_skip(
        &self,
        skipped: Option<&commitsmith_core::domain::bisect::BisectCommit>,
    ) -> String {
        let state = self.bisect.as_ref();
        if let Some(first_bad) = state.and_then(|state| state.first_bad.as_ref()) {
            return bisect_note_first_bad(first_bad);
        }
        let short = skipped.map_or("", |commit| commit.short_id.as_str());
        let steps = state.and_then(|state| state.steps_left);
        format!("übersprungen: {short}{}", bisect_steps(steps))
    }

    /// Refreshes history, plan and workspace after a merge/rebase step and
    /// closes any open diff or commit detail.
    fn after_operation_refresh(&mut self) {
        self.reload_history();
        self.rebuild_plan(self.view.basis, false);
        self.refresh_workspace();
        self.diff = None;
        self.commit = None;
    }

    /// `branch_preview`: validates the request and computes the dry-run in a
    /// throwaway worktree; stores the result in the snapshot.
    fn preview_merge(&mut self, kind: &str, source: &str) -> Result<(), Failure> {
        self.preview = None;
        if kind != "merge" && kind != "rebase" {
            return Err(Failure::bad_request(format!(
                "unknown preview kind `{kind}` · expected merge or rebase"
            )));
        }
        self.refuse_busy("preview a merge or rebase")?;
        let source = source.trim();
        let current = git::open(&self.root)
            .map(|info| info.branch)
            .unwrap_or_default();
        let head = git::head_commit(&self.root).unwrap_or_default();
        let id = match git::resolve_branch(&self.root, source) {
            Err(_) => {
                return Err(Failure::bad_request(format!(
                    "unsafe branch name `{source}`"
                )));
            }
            Ok(None) => {
                return Err(Failure::bad_request(format!("no branch `{source}`")));
            }
            Ok(Some(id)) => id,
        };
        if source == current || id == head {
            return Err(Failure::conflict(format!("`{source}` is already HEAD")));
        }
        let preview =
            git::branch_preview(&self.root, kind, source).map_err(|error| match error {
                GitError::Io { .. } => Failure::internal(error.reason()),
                other => Failure::bad_request(other.reason()),
            })?;
        self.preview = Some(preview);
        Ok(())
    }

    /// `rebase_plan`: lists the commits an interactive rebase onto `onto`
    /// would rewrite (oldest first). Merge commits are refused for now.
    fn interactive_plan(&mut self, onto: &str) -> Result<(), Failure> {
        self.refuse_busy("plan an interactive rebase")?;
        let onto = onto.trim();
        let onto_id = match git::resolve_branch(&self.root, onto) {
            Err(_) => {
                return Err(Failure::bad_request(format!("unsafe branch name `{onto}`")));
            }
            Ok(None) => {
                return Err(Failure::bad_request(format!("no branch `{onto}`")));
            }
            Ok(Some(id)) => id,
        };
        let Some(head) = git::head_commit(&self.root) else {
            return Err(Failure::conflict("nothing to do · no commit yet"));
        };
        if onto_id == head {
            return Err(Failure::conflict(format!("`{onto}` is already HEAD")));
        }
        let commits = git::commits_to_rebase(&self.root, &onto_id);
        if commits.is_empty() {
            return Err(Failure::conflict(format!(
                "no commits between {onto} and HEAD to rebase"
            )));
        }
        if commits.iter().any(|commit| commit.merge) {
            return Err(Failure::conflict(
                "interactive rebase does not support merge commits in this range",
            ));
        }
        self.rebase_plan = Some(RebasePlanDto {
            onto: onto.to_string(),
            onto_id,
            head,
            commits: commits
                .iter()
                .map(|commit| PreviewCommitDto {
                    id: commit.id.clone(),
                    short_id: commit.short_id.clone(),
                    summary: commit.summary.clone(),
                })
                .collect(),
        });
        Ok(())
    }

    /// `rebase_interactive`: validates the plan against the current HEAD and
    /// onto id, then runs `git rebase -i` with a generated todo. Conflicts use
    /// the existing operation/conflict flow; nothing continues automatically.
    fn interactive_rebase(
        &mut self,
        onto: &str,
        head: &str,
        onto_id: &str,
        steps: &[RebaseStepDto],
    ) -> Result<(), Failure> {
        self.refuse_busy("rebase")?;
        let dirty = git::working_tree_changes(&self.root);
        if !dirty.is_empty() {
            return Err(Failure::conflict(format!(
                "rebase needs a clean working tree · {}",
                dirty.join(", ")
            )));
        }
        let onto = onto.trim();
        let actual_onto = match git::resolve_branch(&self.root, onto) {
            Err(_) => {
                return Err(Failure::bad_request(format!("unsafe branch name `{onto}`")));
            }
            Ok(None) => {
                return Err(Failure::bad_request(format!("no branch `{onto}`")));
            }
            Ok(Some(id)) => id,
        };
        let Some(actual_head) = git::head_commit(&self.root) else {
            return Err(Failure::conflict("nothing to do · no commit yet"));
        };
        if actual_head != head || actual_onto != onto_id {
            self.rebase_plan = None;
            return Err(Failure::conflict("rebase plan is stale — open it again"));
        }
        let commits = git::commits_to_rebase(&self.root, &actual_onto);
        if commits.iter().any(|commit| commit.merge) {
            return Err(Failure::conflict(
                "interactive rebase does not support merge commits in this range",
            ));
        }
        if steps.len() != commits.len() {
            return Err(Failure::bad_request(
                "the interactive rebase plan must cover every listed commit",
            ));
        }
        let by_id: std::collections::HashMap<&str, &RebaseStepDto> =
            steps.iter().map(|step| (step.id.as_str(), step)).collect();
        let mut instructions = Vec::with_capacity(commits.len());
        let mut kept_before = false;
        for commit in &commits {
            let Some(step) = by_id.get(commit.id.as_str()) else {
                return Err(Failure::bad_request(format!(
                    "missing instruction for commit `{}`",
                    commit.short_id
                )));
            };
            let action = step.action.as_str();
            if !matches!(action, "pick" | "reword" | "squash" | "drop") {
                return Err(Failure::bad_request(format!(
                    "unknown rebase action `{action}` · expected pick, reword, squash or drop"
                )));
            }
            let message = step
                .message
                .as_deref()
                .map(str::trim)
                .filter(|message| !message.is_empty())
                .map(str::to_string);
            if action == "reword" && message.is_none() {
                return Err(Failure::bad_request(format!(
                    "commit `{}` needs a message for reword",
                    commit.short_id
                )));
            }
            if action == "squash" && !kept_before {
                return Err(Failure::bad_request(format!(
                    "commit `{}` cannot be squashed without an earlier kept commit",
                    commit.short_id
                )));
            }
            instructions.push(git::RebaseInstruction {
                id: commit.id.clone(),
                action: action.to_string(),
                message,
            });
            if action != "drop" {
                kept_before = true;
            }
        }
        let result = git::interactive_rebase(&self.root, &actual_onto, &instructions);
        if let Some(state) = git::operation_state(&self.root) {
            self.rebase_plan = None;
            self.after_operation_refresh();
            self.note(if state.conflicts.is_empty() {
                format!("{} stopped · continue or abort", state.kind)
            } else {
                format!(
                    "{} has conflicts · resolve, stage, then continue or abort",
                    state.kind
                )
            });
            return Ok(());
        }
        if let Err(error) = result {
            return Err(git_failure(error));
        }
        self.rebase_plan = None;
        self.after_operation_refresh();
        self.composer.set_amending(false);
        self.note(format!("interactive rebase onto {onto} finished"));
        Ok(())
    }

    /// `branch_merge` / `branch_rebase`: checks the working tree and the
    /// preview ids, runs git and turns conflict markers into the operation
    /// banner instead of an error.
    fn run_branch_operation(
        &mut self,
        kind: &str,
        source: &str,
        head: &str,
        source_id: &str,
    ) -> Result<(), Failure> {
        self.refuse_busy(kind)?;
        let dirty = git::working_tree_changes(&self.root);
        if !dirty.is_empty() {
            return Err(Failure::conflict(format!(
                "{kind} needs a clean working tree · {}",
                dirty.join(", ")
            )));
        }
        let source = source.trim();
        let actual_source = match git::resolve_branch(&self.root, source) {
            Err(_) => {
                return Err(Failure::bad_request(format!(
                    "unsafe branch name `{source}`"
                )));
            }
            Ok(None) => {
                return Err(Failure::bad_request(format!("no branch `{source}`")));
            }
            Ok(Some(id)) => id,
        };
        let Some(actual_head) = git::head_commit(&self.root) else {
            return Err(Failure::conflict("nothing to do · no commit yet"));
        };
        if actual_head != head || actual_source != source_id {
            self.preview = None;
            return Err(Failure::conflict("preview is stale — run it again"));
        }
        let current = git::open(&self.root)
            .map(|info| info.branch)
            .unwrap_or_default();
        if source == current || actual_source == actual_head {
            return Err(Failure::conflict(format!("`{source}` is already HEAD")));
        }
        let result = if kind == "merge" {
            git::merge_branch(&self.root, &actual_source)
        } else {
            git::rebase_branch(&self.root, &actual_source)
        };
        // A conflict is git's markers, never the exit code.
        if let Some(state) = git::operation_state(&self.root) {
            self.after_operation_refresh();
            self.note(if state.conflicts.is_empty() {
                format!("{} stopped · continue or abort", state.kind)
            } else {
                format!(
                    "{} has conflicts · resolve, stage, then continue or abort",
                    state.kind
                )
            });
            return Ok(());
        }
        if let Err(error) = result {
            return Err(git_failure(error));
        }
        self.after_operation_refresh();
        self.composer.set_amending(false);
        if kind == "merge" {
            self.note(format!("merged {source}"));
        } else {
            self.note(format!("rebased onto {source}"));
        }
        Ok(())
    }

    /// `operation_continue`: only with an open merge/rebase and no unmerged
    /// paths left; a rebase may stop on the next conflict.
    fn continue_operation(&mut self) -> Result<(), Failure> {
        let Some(state) = git::operation_state(&self.root) else {
            return Err(Failure::conflict("no merge or rebase to continue"));
        };
        if state.kind != "merge" && state.kind != "rebase" {
            return Err(Failure::conflict(format!(
                "cannot continue a {}",
                state.kind
            )));
        }
        if !state.conflicts.is_empty() {
            return Err(Failure::conflict("resolve and stage all conflicts first"));
        }
        let result = git::operation_continue(&self.root);
        if let Some(after) = git::operation_state(&self.root) {
            self.after_operation_refresh();
            if !after.conflicts.is_empty() {
                self.note(format!(
                    "{} has conflicts · resolve, stage, then continue or abort",
                    after.kind
                ));
                return Ok(());
            }
            if let Err(error) = result {
                return Err(git_failure(error));
            }
            self.composer.set_amending(false);
            self.note(format!("{} continued", after.kind));
            return Ok(());
        }
        if let Err(error) = result {
            return Err(git_failure(error));
        }
        self.after_operation_refresh();
        self.composer.set_amending(false);
        self.note(format!("{} continued", state.kind));
        Ok(())
    }

    /// `conflict_open`: loads one unmerged path for the modal. Refuses a path
    /// that is not unmerged right now (400).
    fn conflict_open(&mut self, path: &str) -> Result<(), Failure> {
        if !self.is_unmerged(path) {
            return Err(Failure::bad_request(format!(
                "`{path}` is not a conflicted path"
            )));
        }
        self.conflict_open = Some(path.to_string());
        self.conflict_text = None;
        self.conflict_magic = None;
        Ok(())
    }

    /// Builds the magic-wand preview for one unmerged path. Only a clean
    /// three-way merge is applicable; overlapping regions stay manual.
    fn conflict_magic_dto(&self, path: &str) -> Result<ConflictMagicDto, Failure> {
        if !git::safe_change_path(path) {
            return Err(Failure::bad_request(format!(
                "`{path}` is not a relative path inside the repository"
            )));
        }
        if !self.is_unmerged(path) {
            return Err(Failure::bad_request(format!(
                "`{path}` is not a conflicted path"
            )));
        }
        let blocked = |reason: &str| ConflictMagicDto {
            path: path.to_string(),
            status: "blocked".to_string(),
            can_apply: false,
            text: None,
            conflicts: 0,
            reason: Some(reason.to_string()),
        };
        let (binary, too_large, _) = self.worktree_flags(path);
        if binary {
            return Ok(blocked(BINARY_MESSAGE));
        }
        if too_large {
            return Ok(blocked(
                "file is larger than 2 MiB and cannot be merged in the browser",
            ));
        }
        let stages = git::conflict_stages(&self.root, path);
        if stages.mode == "120000" {
            return Ok(blocked(
                "symlink conflicts must be resolved outside the browser",
            ));
        }
        let (Some(base), Some(ours), Some(theirs)) = (
            stages.base.as_deref(),
            stages.ours.as_deref(),
            stages.theirs.as_deref(),
        ) else {
            return Ok(blocked(
                "add/delete or delete/modify conflicts need a manual decision",
            ));
        };
        for sha in [base, ours, theirs] {
            match self.side_content(Some(sha)) {
                Some(ContentView::Text { .. }) => {}
                Some(ContentView::Binary) => return Ok(blocked(BINARY_MESSAGE)),
                Some(ContentView::TooLarge) => {
                    return Ok(blocked(
                        "file is larger than 2 MiB and cannot be merged in the browser",
                    ));
                }
                None => return Ok(blocked("a conflict side could not be read")),
            }
        }
        let merged = match git::merge_file(&self.root, base, ours, theirs) {
            Ok(merged) => merged,
            Err(error) => return Ok(blocked(&error.reason())),
        };
        Ok(ConflictMagicDto {
            path: path.to_string(),
            status: if merged.conflicts == 0 {
                "clean".to_string()
            } else {
                "conflicts".to_string()
            },
            // Even with remaining conflicts the safe regions can be applied
            // to the work tree; the file stays unmerged until a human stages it.
            can_apply: true,
            text: Some(merged.text),
            conflicts: merged.conflicts,
            reason: None,
        })
    }

    fn conflict_magic_preview(&mut self, path: &str) -> Result<(), Failure> {
        self.conflict_magic = Some(self.conflict_magic_dto(path)?);
        Ok(())
    }

    /// Applies a clean magic-wand merge and stages it. Never commits and never
    /// forces overlapping conflict regions; leaves continue/abort to the user.
    fn conflict_magic_apply(&mut self, path: &str) -> Result<(), Failure> {
        let dto = self.conflict_magic_dto(path)?;
        if !dto.can_apply {
            return Err(Failure::conflict(dto.reason.unwrap_or_else(|| {
                "the conflict is not fully resolvable by the magic wand".to_string()
            })));
        }
        let text = dto
            .text
            .clone()
            .ok_or_else(|| Failure::conflict("the magic wand produced no text"))?;
        if dto.conflicts > 0 {
            // Safe regions go into the work tree, leftover markers stay. The
            // index is deliberately untouched, so the file is still unmerged.
            self.conflict_save(path, text)?;
            self.conflict_magic = Some(dto.clone());
            self.note(format!(
                "{path}: sichere Teile übernommen — {} Konflikt(e) bleiben",
                dto.conflicts
            ));
            return Ok(());
        }
        git::stage_content(&self.root, path, Some(&text)).map_err(git_failure)?;
        self.conflict_open = None;
        self.conflict_text = None;
        self.conflict_magic = None;
        self.after_conflict_change();
        self.note(format!("{path}: vom Zauberstab gelöst und gestaged"));
        Ok(())
    }

    /// `conflict_resolve`: stages one side (or both) of an unmerged path,
    /// writes the work tree to match and leaves continuing or aborting to the
    /// user. Allowed only while the path is unmerged and the file is text
    /// within the limit.
    fn conflict_resolve(&mut self, path: &str, choice: &str) -> Result<(), Failure> {
        let choice = Choice::parse(choice).ok_or_else(|| {
            Failure::bad_request(format!(
                "unknown choice `{choice}` · expected ours, theirs or both"
            ))
        })?;
        if !self.is_unmerged(path) {
            return Err(Failure::bad_request(format!(
                "`{path}` is not a conflicted path"
            )));
        }
        let (binary, too_large, _) = self.worktree_flags(path);
        if binary {
            return Err(Failure::conflict(BINARY_MESSAGE));
        }
        if too_large {
            return Err(Failure::conflict(
                "file is larger than 2 MiB and cannot be resolved in the browser",
            ));
        }
        let stages = git::conflict_stages(&self.root, path);
        let ours = readable_side(self.side_content(stages.ours.as_deref()))?;
        let theirs = readable_side(self.side_content(stages.theirs.as_deref()))?;
        let base = self.side_text(stages.base.as_deref());
        let resolved = resolution(ours.as_deref(), theirs.as_deref(), choice, base.as_deref());
        git::stage_content(&self.root, path, resolved.as_deref()).map_err(git_failure)?;
        if self.conflict_open.as_deref() == Some(path) {
            self.conflict_open = None;
            self.conflict_text = None;
        }
        self.after_conflict_change();
        self.note(format!(
            "{path}: {} übernommen und gestaged",
            choice.as_str()
        ));
        Ok(())
    }

    /// `conflict_save`: writes the manually edited text to the work tree only
    /// (a later `stage` or `conflict_resolve` decides what enters the index).
    fn conflict_save(&mut self, path: &str, text: String) -> Result<(), Failure> {
        if !git::safe_change_path(path) {
            return Err(Failure::bad_request(format!(
                "`{path}` is not a relative path inside the repository"
            )));
        }
        if !self.is_unmerged(path) {
            return Err(Failure::bad_request(format!(
                "`{path}` is not a conflicted path"
            )));
        }
        if text.len() > MAX_CONFLICT_BYTES {
            return Err(Failure::conflict(
                "file is larger than 2 MiB and cannot be resolved in the browser",
            ));
        }
        let (binary, too_large, _) = self.worktree_flags(path);
        if binary {
            return Err(Failure::conflict(BINARY_MESSAGE));
        }
        if too_large {
            return Err(Failure::conflict(
                "file is larger than 2 MiB and cannot be resolved in the browser",
            ));
        }
        let target = self.root.join(path);
        if let Ok(meta) = std::fs::symlink_metadata(&target) {
            if !meta.is_file() {
                return Err(Failure::conflict(
                    "refusing to overwrite a non-regular file · resolve it outside the browser",
                ));
            }
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| Failure::internal(format!("cannot write {path}: {error}")))?;
        }
        std::fs::write(&target, &text)
            .map_err(|error| Failure::internal(format!("cannot write {path}: {error}")))?;
        self.conflict_open = Some(path.to_string());
        self.conflict_text = Some(text);
        self.conflict_magic = None;
        self.refresh_workspace();
        Ok(())
    }

    /// After a resolution: the file list and the open operation follow git,
    /// but a stash-pop flag stays until the user continues or aborts.
    fn after_conflict_change(&mut self) {
        self.refresh_workspace();
        self.diff = None;
        self.conflict_magic = None;
    }

    /// `operation_abort`: aborts the open merge or rebase.
    fn abort_operation(&mut self) -> Result<(), Failure> {
        let Some(state) = git::operation_state(&self.root) else {
            return Err(Failure::conflict("no merge or rebase to abort"));
        };
        if state.kind != "merge" && state.kind != "rebase" {
            return Err(Failure::conflict(format!("cannot abort a {}", state.kind)));
        }
        git::operation_abort(&self.root).map_err(git_failure)?;
        self.after_operation_refresh();
        self.composer.set_amending(false);
        self.note(format!("{} aborted", state.kind));
        Ok(())
    }

    /// The wizard's live preview: an empty description clears it, otherwise
    /// the core composes the name or says what is missing.
    fn resolve_author_slug(configured: &str, git_name: Option<&str>) -> String {
        let configured = configured.trim();
        if !configured.is_empty() {
            return configured.to_string();
        }
        git_name
            .and_then(AuthorSlug::suggest)
            .map(|slug| slug.to_string())
            .unwrap_or_default()
    }

    /// The author slug for a branch: configured wins, otherwise the Git
    /// identity is used (initials + surname), so `{author}` works out of the
    /// box when only `user.name` is set.
    fn author_slug(&self) -> String {
        let name = git::config_string(&self.root, "user.name", 256);
        Self::resolve_author_slug(
            self.config().author.as_deref().unwrap_or(""),
            name.as_deref(),
        )
    }

    /// The wizard's live preview: an empty description keeps the author but
    /// has no name yet, otherwise the core composes it or says what is missing.
    fn preview_branch(
        &self,
        kind: &str,
        ticket: Option<&str>,
        description: &str,
    ) -> Option<BranchPreviewDto> {
        let author = self.author_slug();
        let empty = BranchPreviewDto {
            name: None,
            error: None,
            author: author.clone(),
        };
        if description.trim().is_empty() {
            return Some(empty);
        }
        let config = self.config();
        let preview = match BranchKind::parse(kind).and_then(|kind| {
            let template = BranchTemplate::parse(&config.branch_template)?;
            branch::compose(
                kind,
                &author,
                ticket,
                description,
                &config.ticket_prefix,
                &template,
            )
        }) {
            Ok(name) => BranchPreviewDto {
                name: Some(name),
                error: None,
                author,
            },
            Err(error) => BranchPreviewDto {
                name: None,
                error: Some(error.to_string()),
                author,
            },
        };
        Some(preview)
    }

    /// After HEAD moved: branch, type, footer, history, plan and workspace
    /// follow, as the TUI's `set_branch` and reload do after a checkout.
    fn after_branch_change(&mut self) {
        if let Some(info) = git::open(&self.root) {
            self.observed_branch = info.branch.clone();
            self.composer.note_branch(&info.branch);
        }
        let branch = self.branch().to_string();
        self.composer.set_branch(&branch);
        self.composer.clear_fixes();
        self.reload_history();
        self.rebuild_plan(self.view.basis, false);
        self.refresh_workspace();
        self.diff = None;
    }

    /// The finishing path of the TUI: repair first, then refuse while an error
    /// is left, otherwise hand back the rendered message.
    fn finish_message(&mut self) -> Result<String, Failure> {
        self.composer.finish().map_err(|issue| {
            Failure::conflict(format!(
                "cannot finish: [{}] {}",
                issue.field, issue.message
            ))
        })
    }

    /// Reads the branch list and the changed files.
    fn refresh_workspace(&mut self) {
        self.branches = git::branches(&self.root);
        self.files = git::changes(&self.root);
        self.operation = git::operation_state(&self.root);
        self.refresh_bisect();
        if !self.is_unmerged(&self.conflict_open.clone().unwrap_or_default()) {
            self.conflict_open = None;
            self.conflict_text = None;
        }
        let gone = self
            .diff
            .as_ref()
            .is_some_and(|diff| !self.files.iter().any(|file| file.path == diff.path));
        if gone {
            self.diff = None;
        }
        self.refresh_git_tools();
    }

    /// Reads the history list the plan and the reuse picker work from; a
    /// selected commit detail stays only while its id is still listed.
    fn reload_history(&mut self) {
        self.history = git::recent_commits(&self.root, self.config().history_depth.max(1));
        let rules = self.composer.rules();
        self.history_entries = self
            .history
            .iter()
            .map(|commit| {
                HistoryEntryDto::from_commit(commit, Some(&history::judge(commit, rules)))
            })
            .collect();
        if self.view.selected >= self.history.len() {
            self.view.selected = self.history.len().saturating_sub(1);
        }
        let kept = self.commit.as_ref().is_some_and(|commit| {
            self.history
                .iter()
                .any(|past| past.id == commit.id || past.short_id == commit.id)
        });
        if !kept {
            self.commit = None;
        }
        self.refresh_git_tools();
        self.reload_tag_suggestion();
    }

    /// Recomputes the next-tag suggestion from the commits since the highest
    /// version tag on HEAD (independent of the release basis in the view).
    fn reload_tag_suggestion(&mut self) {
        let merged = git::version_tags(&self.root, &self.config().release_tag_prefix);
        let latest = release::ReleasePlan::latest_tag(&merged);
        let commits = git::commits_since(&self.root, latest.as_deref(), None);
        let mut suggestion = release::next_tag(&merged, &commits);
        // `exists` looks at every local tag, also one on another branch.
        suggestion.exists = git::tags(&self.root)
            .iter()
            .any(|tag| release::version_of_tag(tag) == Some(suggestion.next));
        self.tag_suggestion = Some(suggestion);
        self.on_default_branch = match git::default_branch(&self.root) {
            git::DefaultBranch::Any => true,
            git::DefaultBranch::Named(default) => default == self.branch(),
            git::DefaultBranch::Unknown => false,
        };
    }

    /// Header and file list of `history[index]`; the diff starts empty.
    fn commit_detail(&self, index: usize) -> CommitDetailDto {
        let past = &self.history[index];
        let files = git::commit_files(&self.root, &past.id, past.merge)
            .into_iter()
            .map(|file| CommitFileDto {
                path: file.path,
                origin: file.origin,
                add: file.add,
                del: file.del,
            })
            .collect();
        CommitDetailDto {
            id: past.id.clone(),
            short_id: past.short_id.clone(),
            summary: past.summary.clone(),
            kind: past.kind.clone(),
            scope: past.scope.clone(),
            date: past.date.clone(),
            author: past.author.clone(),
            body: past.body.clone(),
            breaking: past.breaking,
            merge: past.merge,
            files,
            diff: None,
        }
    }

    /// The branch this one was forked from: `release_base_branch` from the
    /// config when set, else `main`, `master` or their remote counterparts —
    /// the first that exists here.
    fn base_branch(&self) -> Option<String> {
        if let Some(configured) = self.config().release_base_branch.clone() {
            return Some(configured);
        }
        let overview = git::branches(&self.root);
        ["main", "master", "origin/main", "origin/master"]
            .into_iter()
            .find(|candidate| {
                overview
                    .branches
                    .iter()
                    .any(|branch| branch.name == *candidate)
            })
            .map(str::to_string)
    }

    /// Rebuilds the release plan for `basis`. `Auto` is resolved by the core
    /// function and then kept as the basis, as the TUI does.
    fn rebuild_plan(&mut self, basis: Basis, note: bool) {
        let base = self.base_branch();
        let (plan, resolved) = build_plan(
            &self.root,
            basis,
            base.as_deref(),
            &self.config().release_tag_prefix,
        );
        if let Some(resolved) = resolved {
            if self.view.basis == Basis::Auto {
                self.view.basis = resolved;
            }
        }
        if note {
            self.note(plan.headline());
        }
        self.view.plan = Some(plan);
    }
}

/// The first seven characters of a resolved commit id, for notes and messages.
fn short_id(id: &str) -> &str {
    id.get(..7).unwrap_or(id)
}

/// A core bisect commit as the snapshot carries it.
fn bisect_commit_dto(commit: &commitsmith_core::domain::bisect::BisectCommit) -> BisectCommitDto {
    BisectCommitDto {
        id: commit.id.clone(),
        short_id: commit.short_id.clone(),
        summary: commit.summary.clone(),
    }
}

/// `· noch ~N Schritte` when git gave a count, nothing after a restart.
fn bisect_steps(steps_left: Option<u32>) -> String {
    match steps_left {
        Some(steps) => format!(" · noch ~{steps} Schritte"),
        None => String::new(),
    }
}

/// The note after `bisect_start`: `bisect gestartet · noch ~N Schritte`.
fn bisect_note_started(output: &git::BisectOutput) -> String {
    format!("bisect gestartet{}", bisect_steps(output.steps_left))
}

/// `erster schlechter Commit: <short> <summary>` — the settled verdict; the
/// subject comes from `BISECT_LOG` when the output line has none.
fn bisect_note_first_bad(first_bad: &commitsmith_core::domain::bisect::BisectCommit) -> String {
    let summary = first_bad.summary.trim();
    if summary.is_empty() {
        format!("erster schlechter Commit: {}", first_bad.short_id)
    } else {
        format!("erster schlechter Commit: {} {summary}", first_bad.short_id)
    }
}

/// The note a discard leaves: `1 Datei verworfen, 0 übersprungen`.
fn discard_note(discarded: usize, skipped: usize) -> String {
    let files = if discarded == 1 {
        "1 Datei".to_string()
    } else {
        format!("{discarded} Dateien")
    };
    let skipped = if skipped == 1 {
        "1 übersprungen".to_string()
    } else {
        format!("{skipped} übersprungen")
    };
    format!("{files} verworfen, {skipped}")
}

/// A chosen side that exists but cannot be read as text (binary, too large)
/// must never be mistaken for an absent side: absent means deletion, an
/// unreadable side must refuse the resolution instead of dropping content.
fn readable_side(view: Option<ContentView>) -> Result<Option<String>, Failure> {
    match view {
        None => Ok(None),
        Some(ContentView::Text { text, .. }) => Ok(Some(text)),
        Some(ContentView::Binary) => Err(Failure::conflict(BINARY_MESSAGE)),
        Some(ContentView::TooLarge) => Err(Failure::conflict(
            "file is larger than 2 MiB and cannot be resolved in the browser",
        )),
    }
}

/// git that could not even be started is a server problem (500); everything
/// git refused is a state conflict (409) with git's own reason.
fn git_failure(error: GitError) -> Failure {
    match error {
        GitError::Io { .. } => Failure::internal(error.reason()),
        other => Failure::conflict(other.reason()),
    }
}

/// Opens the repository at `path`, but only when `path` is its root: git walks
/// up to the enclosing repository otherwise, and an allowlist entry naming a
/// subdirectory would have opened the unlisted parent.
fn open_root(path: &Path) -> Result<RepoInfo, Failure> {
    root_at(path).ok_or_else(|| {
        let message = match git::open(path) {
            Some(_) => format!("`{}` is inside a repository, not its root", path.display()),
            None => format!("`{}` is not a git repository", path.display()),
        };
        Failure::bad_request(message)
    })
}

/// One session per process: opening another repository closes the old one.
#[derive(Debug)]
pub struct SessionManager {
    allow: AllowList,
    /// Directories the repository dialog may browse and open from; empty =
    /// allowlist only (the behaviour before the dialog existed).
    roots: BrowseRoots,
    open: Option<Session>,
    /// A config forced on every session (the tests use it so they do not
    /// depend on the machine's user config).
    config: Option<Config>,
    /// Why the repository list cannot be edited, when it is fixed.
    repos_lock: Option<String>,
    /// Root of the user config directory (tests isolate it); `None` is the
    /// platform config directory.
    user_root: Option<PathBuf>,
    /// Explicit global Git config file (tests isolate it instead of the
    /// machine's `~/.gitconfig`).
    git_global: Option<PathBuf>,
    /// Directory used for the project file when no session is open.
    cwd: PathBuf,
}

impl Default for SessionManager {
    fn default() -> Self {
        Self::new(AllowList::default())
    }
}

/// The setting keys in the order the settings surface lists them.
const SETTINGS_FIELDS: [&str; 16] = [
    "author",
    "user",
    "prefix",
    "profile",
    "scopes",
    "ticket_prefix",
    "reference",
    "branch_template",
    "emoji",
    "co_author",
    "co_author_name",
    "max_subject",
    "recommended_subject",
    "release_tag_prefix",
    "release_base_branch",
    "history_depth",
];

impl SessionManager {
    pub fn new(allow: AllowList) -> Self {
        Self {
            allow,
            roots: BrowseRoots::default(),
            open: None,
            config: None,
            repos_lock: None,
            user_root: None,
            git_global: None,
            cwd: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
        }
    }

    /// Every session opened by this manager uses `config` instead of the
    /// machine's config files.
    pub fn with_config(mut self, config: Config) -> Self {
        self.config = Some(config);
        self
    }

    /// Uses `root` as the config directory (`<root>/commitsmith/config.toml`)
    /// instead of the platform one.
    pub fn with_user_config_root(mut self, root: impl Into<PathBuf>) -> Self {
        self.user_root = Some(root.into());
        self
    }

    /// The directory whose project file applies while no session is open.
    pub fn with_working_dir(mut self, cwd: impl Into<PathBuf>) -> Self {
        self.cwd = cwd.into();
        self
    }

    /// Uses `path` as the global Git config file instead of the machine's
    /// `~/.gitconfig` (tests isolate the identity they read and write).
    pub fn with_git_global_config(mut self, path: impl Into<PathBuf>) -> Self {
        self.git_global = Some(path.into());
        self
    }

    /// The explicit global Git config file, when one was configured.
    pub fn git_global_config(&self) -> Option<&Path> {
        self.git_global.as_deref()
    }

    /// Marks the repository list as fixed for this run.
    pub fn with_repos_lock(mut self, reason: impl Into<String>) -> Self {
        self.repos_lock = Some(reason.into());
        self
    }

    pub fn repos_lock_reason(&self) -> Option<&str> {
        self.repos_lock.as_deref()
    }

    /// The directories the picker may walk and open from.
    pub fn with_roots(mut self, roots: BrowseRoots) -> Self {
        self.roots = roots;
        self
    }

    pub fn roots(&self) -> &BrowseRoots {
        &self.roots
    }

    pub fn allow(&self) -> &AllowList {
        &self.allow
    }

    pub fn session(&self) -> Option<&Session> {
        self.open.as_ref()
    }

    pub fn session_mut(&mut self) -> Option<&mut Session> {
        self.open.as_mut()
    }

    pub fn open_root(&self) -> Option<&Path> {
        self.open.as_ref().map(Session::root)
    }

    /// The user config path this manager reads and writes.
    pub fn user_config_path(&self) -> Option<PathBuf> {
        match &self.user_root {
            Some(root) => Some(root.join("commitsmith").join("config.toml")),
            None => Config::user_config_path(),
        }
    }

    fn user_file(&self) -> Option<PathBuf> {
        self.user_root
            .as_ref()
            .map(|root| root.join("commitsmith").join("config.toml"))
    }

    fn config_store(&self) -> TomlConfigStore {
        match &self.user_root {
            Some(root) => TomlConfigStore::at(root),
            None => TomlConfigStore::new(),
        }
    }

    /// The effective config (defaults + user + project) for the open repo, or
    /// for the working directory when no session is open.
    fn effective(&self) -> (Config, Vec<String>) {
        if let Some(config) = &self.config {
            return (config.clone(), Vec::new());
        }
        let cwd = self.open.as_ref().map(Session::root).unwrap_or(&self.cwd);
        let user_file = self.user_file();
        Config::load_with_user_file(cwd, user_file.as_deref())
    }

    /// Loads the effective config again and hands it to the open session.
    fn reload_open_config(&mut self) {
        let Some(root) = self.open_root().map(Path::to_path_buf) else {
            return;
        };
        let user_file = self.user_file();
        let (config, warnings) = match &self.config {
            Some(config) => (config.clone(), Vec::new()),
            None => Config::load_with_user_file(&root, user_file.as_deref()),
        };
        if let Some(session) = self.open.as_mut() {
            session.update_config(config, warnings);
        }
    }

    /// The settings page view: effective values, what is editable, which
    /// fields the project file overrides, and the repository list.
    pub fn settings(&self) -> SettingsDto {
        let (config, _warnings) = self.effective();
        let overridden: Vec<String> = SETTINGS_FIELDS
            .iter()
            .filter(|key| config.project_sets(key))
            .map(|key| (*key).to_string())
            .collect();
        let editable = SettingsEditableDto {
            author: !config.project_sets("author"),
            user: !config.project_sets("user"),
            prefix: !config.project_sets("prefix"),
            profile: !config.project_sets("profile"),
            scopes: !config.project_sets("scopes"),
            ticket_prefix: !config.project_sets("ticket_prefix"),
            reference: !config.project_sets("reference"),
            branch_template: !config.project_sets("branch_template"),
            emoji: !config.project_sets("emoji"),
            co_author: !config.project_sets("co_author"),
            co_author_name: !config.project_sets("co_author_name"),
            max_subject: !config.project_sets("max_subject"),
            recommended_subject: !config.project_sets("recommended_subject"),
            release_tag_prefix: !config.project_sets("release_tag_prefix"),
            release_base_branch: !config.project_sets("release_base_branch"),
            history_depth: !config.project_sets("history_depth"),
            repos: self.repos_lock.is_none(),
        };
        SettingsDto {
            values: SettingsValuesDto {
                author: config.author.clone().unwrap_or_default(),
                user: config.user.clone().unwrap_or_default(),
                prefix: config.prefix.clone().unwrap_or_default(),
                profile: config.profile.clone(),
                scopes: config.scopes.clone(),
                ticket_prefix: config.ticket_prefix.clone(),
                reference: config.reference.clone(),
                branch_template: config.branch_template.clone(),
                emoji: config.emoji,
                co_author: config.co_author,
                co_author_name: config.co_author_name.clone().unwrap_or_default(),
                max_subject: config.max_subject,
                recommended_subject: config.recommended_subject,
                release_tag_prefix: config.release_tag_prefix.clone(),
                release_base_branch: config.release_base_branch.clone().unwrap_or_default(),
                history_depth: config.history_depth,
            },
            editable,
            overridden,
            project_file: config
                .project_file()
                .and_then(Path::file_name)
                .map(|name| name.to_string_lossy().into_owned()),
            user_config: self
                .user_config_path()
                .map(|path| path.display().to_string())
                .unwrap_or_default(),
            repos: self.allow.describe(self.open_root()),
            repos_locked: self.repos_lock.is_some(),
            repos_lock_reason: self.repos_lock.clone(),
            version: env!("CARGO_PKG_VERSION").to_string(),
        }
    }

    /// Applies a settings patch to the user config, then updates the runtime
    /// config and the open session without reopening it.
    pub fn apply_settings(&mut self, patch: SettingsPatchDto) -> Result<(), Failure> {
        if patch == SettingsPatchDto::default() {
            return Ok(());
        }
        let (effective, _warnings) = self.effective();
        for key in patch_keys(&patch) {
            if effective.project_sets(key) {
                return Err(Failure::bad_request(format!(
                    "`{key}` is set by the project config"
                )));
            }
        }
        let mut edit = UserSettingsPatch::default();

        if let Some(author) = &patch.author {
            let text = author.trim();
            edit.author = Some(if text.is_empty() {
                String::new()
            } else {
                AuthorSlug::parse(text)
                    .map_err(|error| Failure::bad_request(format!("author: {error}")))?
                    .as_str()
                    .to_string()
            });
        }
        if let Some(user) = &patch.user {
            edit.user = Some(user.trim().to_string());
        }
        if let Some(prefix) = &patch.prefix {
            let text = prefix.trim();
            edit.prefix = Some(if text.is_empty() {
                String::new()
            } else {
                AuthorSlug::parse(text)
                    .map_err(|error| Failure::bad_request(format!("prefix: {error}")))?
                    .as_str()
                    .to_string()
            });
        }
        if let Some(profile) = &patch.profile {
            let text = profile.trim();
            if text.is_empty() {
                return Err(Failure::bad_request("profile: pick a profile"));
            }
            if !effective.profiles.contains_key(text) {
                return Err(Failure::bad_request(format!(
                    "profile: `{text}` is not a known profile"
                )));
            }
            edit.profile = Some(text.to_string());
        }
        if let Some(scopes) = &patch.scopes {
            let mut cleaned: Vec<String> = Vec::new();
            for scope in scopes {
                let text = scope.trim();
                if !text.is_empty() && !cleaned.iter().any(|seen| seen == text) {
                    cleaned.push(text.to_string());
                }
            }
            edit.scopes = Some(cleaned);
        }
        if let Some(prefix) = &patch.ticket_prefix {
            let text = prefix.trim().to_uppercase();
            if text.is_empty() || !commitsmith_core::domain::ticket::valid_prefix(&text) {
                return Err(Failure::bad_request(format!(
                    "ticket_prefix: `{text}` is not a ticket prefix"
                )));
            }
            edit.ticket_prefix = Some(text);
        }
        if let Some(reference) = &patch.reference {
            let parsed = Reference::parse(reference)
                .map_err(|error| Failure::bad_request(format!("reference: {error}")))?;
            edit.reference = Some(parsed.as_str().to_string());
        }
        if let Some(template) = &patch.branch_template {
            let parsed = BranchTemplate::parse(template)
                .map_err(|error| Failure::bad_request(format!("branch_template: {error}")))?;
            edit.branch_template = Some(parsed.as_str().to_string());
        }
        if let Some(emoji) = patch.emoji {
            edit.emoji = Some(emoji);
        }
        if let Some(co_author) = patch.co_author {
            edit.co_author = Some(co_author);
        }
        if let Some(name) = &patch.co_author_name {
            edit.co_author_name = Some(name.trim().to_string());
        }
        if let Some(max) = patch.max_subject {
            if max == 0 {
                return Err(Failure::bad_request("max_subject: must be at least 1"));
            }
            let recommended = edit
                .recommended_subject
                .unwrap_or(effective.recommended_subject);
            if recommended > max {
                return Err(Failure::bad_request(
                    "max_subject: must not be smaller than recommended_subject",
                ));
            }
            edit.max_subject = Some(max);
        }
        if let Some(recommended) = patch.recommended_subject {
            if recommended == 0 {
                return Err(Failure::bad_request(
                    "recommended_subject: must be at least 1",
                ));
            }
            let max = edit.max_subject.unwrap_or(effective.max_subject);
            if recommended > max {
                return Err(Failure::bad_request(
                    "recommended_subject: must not exceed max_subject",
                ));
            }
            edit.recommended_subject = Some(recommended);
        }
        if let Some(prefix) = &patch.release_tag_prefix {
            edit.release_tag_prefix = Some(prefix.trim().to_string());
        }
        if let Some(branch) = &patch.release_base_branch {
            let text = branch.trim();
            if text.chars().any(char::is_whitespace) {
                return Err(Failure::bad_request(
                    "release_base_branch: must not contain spaces",
                ));
            }
            edit.release_base_branch = Some(text.to_string());
        }
        if let Some(depth) = patch.history_depth {
            if depth == 0 {
                return Err(Failure::bad_request("history_depth: must be at least 1"));
            }
            edit.history_depth = Some(depth);
        }

        update_user_config(
            &self.config_store(),
            &UserConfigEdit::Settings(Box::new(edit)),
        )
        .map_err(config_failure)?;
        self.reload_open_config();
        Ok(())
    }

    /// Removes one repository from the runtime list and the user config. The
    /// files stay untouched; removing the open repository closes the session.
    pub fn remove_repo(&mut self, path: &str) -> Result<(), Failure> {
        if let Some(reason) = &self.repos_lock {
            return Err(Failure::conflict(format!(
                "repository list is fixed: {reason}"
            )));
        }
        let expanded = crate::repos::expand(path.trim());
        if !self.allow.contains(&expanded) {
            return Err(Failure::not_found(format!(
                "`{path}` is not in the repository list"
            )));
        }
        update_user_config(
            &self.config_store(),
            &UserConfigEdit::RemoveRepo(expanded.clone()),
        )
        .map_err(config_failure)?;
        self.allow.remove(&expanded);
        if let Some(root) = self.open_root() {
            let open = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
            let target = std::fs::canonicalize(&expanded).unwrap_or_else(|_| expanded.clone());
            if open == target {
                self.close();
            }
        }
        Ok(())
    }

    /// Opens a repository from the allowlist, or one inside the browse roots
    /// (picked in the dialog). Anything else is refused before a single git
    /// command runs; a repository that cannot be opened leaves the previous
    /// session untouched. A picked repository is added to the allowlist and
    /// the user config in the same step, unless the list is fixed.
    pub fn open(&mut self, path: &Path) -> Result<(), Failure> {
        // The allow check canonicalizes the path; git then opens the spelling it
        // was given. A writer inside a root could swap a directory for a symlink
        // in between — the same trust as using the tool locally.
        let allowed = self.allow.allows(path);
        if !allowed && !self.roots.contains(path) {
            return Err(Failure::bad_request("not a configured repository"));
        }
        let user_file = self.user_file();
        let session = match &self.config {
            Some(config) => Session::open_with(path, config.clone())?,
            None => Session::open_with_user_file(path, user_file.as_deref())?,
        };
        if !allowed {
            if let Some(reason) = &self.repos_lock {
                return Err(Failure::conflict(format!(
                    "repository list is fixed: {reason}"
                )));
            }
            let root = std::fs::canonicalize(session.root())
                .unwrap_or_else(|_| session.root().to_path_buf());
            update_user_config(&self.config_store(), &UserConfigEdit::AddRepo(root.clone()))
                .map_err(config_failure)?;
            self.allow.insert(&root);
        }
        self.open = Some(session);
        Ok(())
    }

    /// Closes the session; true when one was open.
    pub fn close(&mut self) -> bool {
        self.open.take().is_some()
    }
}

/// The setting keys a patch actually carries.
fn patch_keys(patch: &SettingsPatchDto) -> Vec<&'static str> {
    let mut keys = Vec::new();
    if patch.author.is_some() {
        keys.push("author");
    }
    if patch.user.is_some() {
        keys.push("user");
    }
    if patch.prefix.is_some() {
        keys.push("prefix");
    }
    if patch.profile.is_some() {
        keys.push("profile");
    }
    if patch.scopes.is_some() {
        keys.push("scopes");
    }
    if patch.ticket_prefix.is_some() {
        keys.push("ticket_prefix");
    }
    if patch.reference.is_some() {
        keys.push("reference");
    }
    if patch.branch_template.is_some() {
        keys.push("branch_template");
    }
    if patch.emoji.is_some() {
        keys.push("emoji");
    }
    if patch.co_author.is_some() {
        keys.push("co_author");
    }
    if patch.co_author_name.is_some() {
        keys.push("co_author_name");
    }
    if patch.max_subject.is_some() {
        keys.push("max_subject");
    }
    if patch.recommended_subject.is_some() {
        keys.push("recommended_subject");
    }
    if patch.release_tag_prefix.is_some() {
        keys.push("release_tag_prefix");
    }
    if patch.release_base_branch.is_some() {
        keys.push("release_base_branch");
    }
    if patch.history_depth.is_some() {
        keys.push("history_depth");
    }
    keys
}

/// A config error while saving: a broken file is the request's fault (400,
/// with the path); an io failure is the server's (500).
fn config_failure(error: ConfigError) -> Failure {
    match error {
        ConfigError::Parse { .. } | ConfigError::NotFound { .. } => {
            Failure::bad_request(error.to_string())
        }
        ConfigError::Io { .. } => Failure::internal(error.to_string()),
    }
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;
