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
use commitsmith_core::domain::errors::GitError;
use commitsmith_core::domain::history::PastCommit;
use commitsmith_core::domain::release;
use commitsmith_core::domain::workspace::{BranchOverview, ChangedFile};
use commitsmith_core::infrastructure::clock;
use commitsmith_core::infrastructure::config::Config;
use commitsmith_core::infrastructure::git::{self, CommitFailure};

use crate::api::{
    self, Action, BasisDto, BasisState, CommitDetailDto, CommitFileDto, ConfigDto, DiffDto,
    FormDto, HistoryDto, HistoryEntryDto, IssueDto, PlanDto, RepoDto, Snapshot, TypeDto,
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
    fingerprint: String,
    history: Vec<PastCommit>,
    view: HistoryView,
    branches: BranchOverview,
    files: Vec<ChangedFile>,
    diff: Option<DiffDto>,
    commit: Option<CommitDetailDto>,
}

impl Session {
    /// Opens the repository around `path`. Fails with 400 when there is none.
    ///
    /// The form starts the way the TUI starts it: the type the branch implies
    /// (else the first of the profile) and the footer the branch suggests.
    pub fn open(path: &Path) -> Result<Self, Failure> {
        let info = open_root(path)?;
        let root = info.root;
        let (config, warnings) = Config::load(&root);
        Ok(Self::start(root, info.branch, config, warnings))
    }

    /// The same start with a config the caller controls instead of whatever the
    /// machine's user config file says: the manager's override and the tests'.
    pub(crate) fn open_with(path: &Path, config: Config) -> Result<Self, Failure> {
        let info = open_root(path)?;
        Ok(Self::start(info.root, info.branch, config, Vec::new()))
    }

    fn start(root: PathBuf, branch: String, config: Config, warnings: Vec<String>) -> Self {
        let name = root
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| root.display().to_string());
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
            fingerprint: String::new(),
            history: Vec::new(),
            view: HistoryView::default(),
            branches: BranchOverview::default(),
            files: Vec::new(),
            diff: None,
            commit: None,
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
        true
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
        let rules = self.composer.rules();
        let entries = self
            .history
            .iter()
            .map(|commit| {
                HistoryEntryDto::from_commit(commit, Some(&history::judge(commit, rules)))
            })
            .collect();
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
        Snapshot {
            revision: self.revision,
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
                    })
                    .collect(),
                scopes: self.composer.config().scopes.clone(),
                max_subject: self.composer.config().max_subject,
                recommended_subject: self.composer.config().recommended_subject,
                reference: self.composer.config().reference.clone(),
                co_author: self.composer.config().co_author,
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
        }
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
        match self.run(action) {
            Ok(()) => {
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
                let message = self.finish_message()?;
                match git::commit(&self.root, &message) {
                    Ok(said) => {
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
                self.after_branch_change();
                self.commit = None;
                self.note(format!("checked out `{target}`"));
                Ok(())
            }
            Action::CreateBranch { name } => {
                let name = name.trim();
                if name.is_empty() {
                    return Err(Failure::bad_request("branch name is empty"));
                }
                git::create_branch(&self.root, name).map_err(git_failure)?;
                self.after_branch_change();
                self.commit = None;
                self.note(format!("created and checked out `{name}`"));
                Ok(())
            }
            Action::TagCreate { name } => {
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
            Action::Stage { paths } => self.change_index(&paths, true),
            Action::Unstage { paths } => self.change_index(&paths, false),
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
        let gone = self
            .diff
            .as_ref()
            .is_some_and(|diff| !self.files.iter().any(|file| file.path == diff.path));
        if gone {
            self.diff = None;
        }
    }

    /// Reads the history list the plan and the reuse picker work from; a
    /// selected commit detail stays only while its id is still listed.
    fn reload_history(&mut self) {
        self.history = git::recent_commits(&self.root, self.config().history_depth.max(1));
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
#[derive(Debug, Default)]
pub struct SessionManager {
    allow: AllowList,
    /// Directories the repository dialog may browse and open from; empty =
    /// allowlist only (the behaviour before the dialog existed).
    roots: BrowseRoots,
    open: Option<Session>,
    /// A config forced on every session (the tests use it so they do not
    /// depend on the machine's user config).
    config: Option<Config>,
}

impl SessionManager {
    pub fn new(allow: AllowList) -> Self {
        Self {
            allow,
            roots: BrowseRoots::default(),
            open: None,
            config: None,
        }
    }

    /// Every session opened by this manager uses `config` instead of the
    /// machine's config files.
    pub fn with_config(mut self, config: Config) -> Self {
        self.config = Some(config);
        self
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

    /// Opens a repository from the allowlist, or one inside the browse roots
    /// (picked in the dialog). Anything else is refused before a single git
    /// command runs; a repository that cannot be opened leaves the previous
    /// session untouched.
    pub fn open(&mut self, path: &Path) -> Result<(), Failure> {
        // The allow check canonicalizes the path; git then opens the spelling it
        // was given. A writer inside a root could swap a directory for a symlink
        // in between — the same trust as using the tool locally.
        if !self.allow.allows(path) && !self.roots.contains(path) {
            return Err(Failure::bad_request("not a configured repository"));
        }
        let session = match &self.config {
            Some(config) => Session::open_with(path, config.clone())?,
            None => Session::open(path)?,
        };
        self.open = Some(session);
        Ok(())
    }

    /// Closes the session; true when one was open.
    pub fn close(&mut self) -> bool {
        self.open.take().is_some()
    }
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;
