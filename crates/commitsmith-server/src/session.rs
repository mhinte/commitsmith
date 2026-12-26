//! One open repository: the form, the rules and the actions of the server.
//!
//! This is the server's half of the composer, built on the same core the TUI
//! uses: [`Form`] holds the message, `validate_with` the findings, `repair` the
//! fixes. Nothing here knows a terminal or an HTTP request.

use std::path::{Path, PathBuf};

use commitsmith_core::application::Field;
use commitsmith_core::application::form::Form;
use commitsmith_core::application::history::{self, Basis, HistoryView, build_plan};
use commitsmith_core::domain::commit as commit_domain;
use commitsmith_core::domain::history::PastCommit;
use commitsmith_core::domain::prefill;
use commitsmith_core::domain::release;
use commitsmith_core::domain::repair;
use commitsmith_core::domain::validate::{self, Issue, Severity};
use commitsmith_core::infrastructure::clock;
use commitsmith_core::infrastructure::config::Config;
use commitsmith_core::infrastructure::git::{self, CommitFailure};

use crate::api::{
    Action, BasisDto, ConfigDto, FormDto, HistoryDto, HistoryEntryDto, IssueDto, PlanDto, RepoDto,
    Snapshot, TypeDto,
};
use crate::repos::AllowList;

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
    branch: String,
    config: Config,
    form: Form,
    issues: Vec<Issue>,
    fixed: Vec<String>,
    revision: u64,
    message: Option<String>,
    history: Vec<PastCommit>,
    view: HistoryView,
}

impl Session {
    /// Opens the repository around `path`. Fails with 400 when there is none.
    ///
    /// The form starts the way the TUI starts it: the type the branch implies
    /// (else the first of the profile) and the footer the branch suggests.
    pub fn open(path: &Path) -> Result<Self, Failure> {
        let info = git::open(path).ok_or_else(|| {
            Failure::bad_request(format!("`{}` is not a git repository", path.display()))
        })?;
        let root = info.root;
        let (config, warnings) = Config::load(&root);
        Ok(Self::start(root, info.branch, config, warnings))
    }

    /// The tests' way in: the same start, with a config they control instead of
    /// whatever the machine's user config file happens to say.
    #[cfg(test)]
    fn open_with(path: &Path, config: Config) -> Result<Self, Failure> {
        let info = git::open(path).ok_or_else(|| {
            Failure::bad_request(format!("`{}` is not a git repository", path.display()))
        })?;
        Ok(Self::start(info.root, info.branch, config, Vec::new()))
    }

    fn start(root: PathBuf, branch: String, config: Config, warnings: Vec<String>) -> Self {
        let name = root
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| root.display().to_string());
        let mut session = Self {
            root,
            name,
            branch,
            config,
            form: Form::with_kind(String::new()),
            issues: Vec::new(),
            fixed: Vec::new(),
            revision: 0,
            message: warnings.first().cloned(),
            history: Vec::new(),
            view: HistoryView::default(),
        };
        session.seed_type();
        session.seed_footer();
        session.revalidate();
        session.reload_history();
        session.rebuild_plan(Basis::Auto, false);
        session
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn branch(&self) -> &str {
        &self.branch
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn form(&self) -> &Form {
        &self.form
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    /// The state a client renders.
    pub fn snapshot(&self) -> Snapshot {
        let rules = self.config.rules();
        let entries = self
            .history
            .iter()
            .map(|commit| {
                HistoryEntryDto::from_commit(commit, Some(&history::judge(commit, &rules)))
            })
            .collect();
        let history = HistoryDto {
            total: self.history.len(),
            selected: self.history.get(self.view.selected).map(|c| c.id.clone()),
            entries,
        };
        let plan = self.view.plan.as_ref().map(|plan| PlanDto {
            basis: plan.basis.clone(),
            last_tag: plan.last_tag.clone(),
            headline: plan.headline(),
            lines: release::render_section(plan, Some(&clock::today()))
                .lines()
                .map(str::to_string)
                .collect(),
        });
        Snapshot {
            revision: self.revision,
            repo: Some(RepoDto {
                name: self.name.clone(),
                path: self.root.display().to_string(),
                branch: self.branch.clone(),
            }),
            config: ConfigDto {
                types: self
                    .config
                    .types()
                    .iter()
                    .map(|kind| TypeDto {
                        name: kind.name.clone(),
                        description: kind.description.clone(),
                    })
                    .collect(),
                scopes: self.config.scopes.clone(),
                max_subject: self.config.max_subject,
                recommended_subject: self.config.recommended_subject,
                reference: self.config.reference.clone(),
                co_author: self.config.co_author,
            },
            form: FormDto::from(&self.form.commit),
            issues: self.issues.iter().map(IssueDto::from).collect(),
            fixed: self.fixed.clone(),
            history,
            plan,
            message: self.message.clone(),
        }
    }

    /// Applies one action. A writing action raises `revision` exactly once; an
    /// action that fails leaves the form exactly as it was.
    pub fn apply(&mut self, action: Action) -> Result<Snapshot, Failure> {
        let form = self.form.clone();
        let fixed = self.fixed.clone();
        let issues = self.issues.clone();
        match self.run(action) {
            Ok(()) => {
                self.revision += 1;
                Ok(self.snapshot())
            }
            Err(failure) => {
                self.form = form;
                self.fixed = fixed;
                self.issues = issues;
                Err(failure)
            }
        }
    }

    fn run(&mut self, action: Action) -> Result<(), Failure> {
        match action {
            Action::SetField { field, value } => {
                let field = Field::from(field);
                self.form.set(field, value);
                if field == Field::Type {
                    self.form.type_touched = true;
                }
                self.fixed.clear();
                self.revalidate();
                Ok(())
            }
            Action::PickType { kind } => {
                if !self.config.type_names().iter().any(|name| name == &kind) {
                    return Err(Failure::bad_request(format!(
                        "`{kind}` is not a type of the active profile"
                    )));
                }
                self.form.set(Field::Type, kind);
                self.form.type_touched = true;
                self.fixed.clear();
                self.revalidate();
                Ok(())
            }
            Action::PickScope { scope } => {
                self.form.set(Field::Scope, scope);
                self.fixed.clear();
                self.revalidate();
                Ok(())
            }
            Action::Reuse { id } => {
                let commits = git::recent_commits(&self.root, 50);
                let past = commits
                    .iter()
                    .find(|commit| commit.id == id || commit.short_id == id)
                    .ok_or_else(|| {
                        Failure::bad_request(format!("no commit `{id}` in the recent history"))
                    })?;
                let template = past.reused();
                self.form.load(template);
                self.form.footer_seed = None;
                self.form.set(Field::Footer, String::new());
                self.seed_footer();
                self.form.type_touched = true;
                self.seed_type();
                self.fixed.clear();
                self.revalidate();
                Ok(())
            }
            Action::Repair => {
                self.fixed.clear();
                self.repair();
                self.revalidate();
                Ok(())
            }
            Action::Write => {
                let message = self.finish_message()?;
                self.message = Some(message);
                Ok(())
            }
            Action::Commit => {
                let message = self.finish_message()?;
                match git::commit(&self.root, &message) {
                    Ok(said) => {
                        self.message = Some(said.trim().to_string());
                        if let Some(info) = git::open(&self.root) {
                            self.branch = info.branch;
                        }
                        self.reload_history();
                        self.rebuild_plan(self.view.basis, false);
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
                Ok(())
            }
            Action::Export => {
                let Some(plan) = self.view.plan.clone() else {
                    return Err(Failure::conflict("nothing to export yet"));
                };
                let base = self.base_branch();
                let window = self
                    .view
                    .basis
                    .window(base.as_deref(), plan.last_tag.as_deref());
                let name = release::note_name(&window);
                let text = release::render_section(&plan, Some(&clock::today()));
                match std::fs::write(self.root.join(&name), text) {
                    Ok(()) => {
                        self.message = Some(format!("wrote {name}"));
                        Ok(())
                    }
                    Err(error) => Err(Failure::internal(format!("cannot write {name}: {error}"))),
                }
            }
        }
    }

    /// The finishing path of the TUI: repair first, then refuse while an error
    /// is left, otherwise hand back the rendered message.
    fn finish_message(&mut self) -> Result<String, Failure> {
        self.fixed.clear();
        self.repair();
        self.revalidate();
        if let Some(issue) = self
            .issues
            .iter()
            .find(|issue| issue.severity == Severity::Error)
        {
            return Err(Failure::conflict(format!(
                "cannot finish: [{}] {}",
                issue.field, issue.message
            )));
        }
        Ok(self.form.commit.render())
    }

    /// Runs the repair over the rendered message and loads the result back. A
    /// message that does not parse stays as it was written.
    fn repair(&mut self) {
        let rendered = self.form.commit.render();
        let repaired = repair::repair(&rendered);
        if repaired.fixes.is_empty() {
            return;
        }
        let parsed = commit_domain::parse(&repaired.text);
        if parsed.header_ok {
            self.form.load(parsed.commit);
            self.fixed = repaired.fixes.into_iter().map(|fix| fix.what).collect();
        }
    }

    /// The type the branch implies, while it is known to the profile; an
    /// unknown current type falls back to the first item, as in the TUI.
    fn seed_type(&mut self) {
        let names = self.config.type_names();
        let current = self.form.commit.kind.clone();
        if !names.contains(&current) {
            if let Some(first) = names.first() {
                self.form.commit.kind.clone_from(first);
            }
        }
        if self.form.type_touched {
            return;
        }
        let Some(kind) = prefill::context(&self.branch).kind else {
            return;
        };
        if !names.iter().any(|name| name == kind) {
            return;
        }
        self.form.commit.kind = kind.to_string();
    }

    /// Who the co-author line names: the configured text, else the handle.
    fn co_author_name(&self) -> Option<String> {
        self.config
            .co_author_name
            .clone()
            .or_else(|| self.config.prefix.clone())
            .filter(|name| !name.trim().is_empty())
    }

    /// The footer the branch implies: its ticket as the reference and, unless
    /// switched off, the co-author line.
    fn suggested_footer(&self) -> Option<String> {
        let co_author = self
            .config
            .co_author
            .then(|| self.co_author_name())
            .flatten();
        let lines =
            prefill::footer_lines(&self.branch, &self.config.reference, co_author.as_deref());
        (!lines.is_empty()).then(|| lines.join("\n"))
    }

    /// Seeds the footer while it is empty or still holds the earlier
    /// suggestion; typed text is never overwritten.
    fn seed_footer(&mut self) {
        let untouched = self.form.commit.footer.trim().is_empty()
            || self.form.footer_seed.as_deref() == Some(self.form.commit.footer.as_str());
        if !untouched {
            return;
        }
        match self.suggested_footer() {
            Some(footer) => {
                self.form.set(Field::Footer, footer.clone());
                self.form.footer_seed = Some(footer);
            }
            None => {
                if self.form.footer_seed.is_some() {
                    self.form.set(Field::Footer, String::new());
                    self.form.footer_seed = None;
                }
            }
        }
        self.revalidate();
    }

    fn revalidate(&mut self) {
        self.issues = validate::validate_with(&self.form.commit, &self.config.rules());
    }

    /// Reads the history list the plan and the reuse picker work from.
    fn reload_history(&mut self) {
        self.history = git::recent_commits(&self.root, self.config.history_depth.max(1));
        if self.view.selected >= self.history.len() {
            self.view.selected = self.history.len().saturating_sub(1);
        }
    }

    /// The branch this one was forked from: `release_base_branch` from the
    /// config when set, else `main`, `master` or their remote counterparts —
    /// the first that exists here.
    fn base_branch(&self) -> Option<String> {
        if let Some(configured) = self.config.release_base_branch.clone() {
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
            &self.config.release_tag_prefix,
        );
        if let Some(resolved) = resolved {
            if self.view.basis == Basis::Auto {
                self.view.basis = resolved;
            }
        }
        if note {
            self.message = Some(plan.headline());
        }
        self.view.plan = Some(plan);
    }
}

/// One session per process: opening another repository closes the old one.
#[derive(Debug, Default)]
pub struct SessionManager {
    allow: AllowList,
    open: Option<Session>,
}

impl SessionManager {
    pub fn new(allow: AllowList) -> Self {
        Self { allow, open: None }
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

    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    pub fn open_root(&self) -> Option<&Path> {
        self.open.as_ref().map(Session::root)
    }

    /// Opens a repository from the allowlist. Anything else is refused before
    /// a single git command runs; a repository that cannot be opened leaves the
    /// previous session untouched.
    pub fn open(&mut self, path: &Path) -> Result<(), Failure> {
        if !self.allow.allows(path) {
            return Err(Failure::bad_request("not a configured repository"));
        }
        let session = Session::open(path)?;
        self.open = Some(session);
        Ok(())
    }

    /// Closes the session; true when one was open.
    pub fn close(&mut self) -> bool {
        self.open.take().is_some()
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use commitsmith_core::infrastructure::config::Config;
    use commitsmith_core::infrastructure::process::git;

    use super::{Failure, Session};
    use crate::api::{Action, BasisDto, FieldDto};

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "commitsmith-server-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_nanos())
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A repository with one commit on `main` and the branch checked out.
    fn repository(name: &str, branch: &str) -> PathBuf {
        let dir = scratch(name);
        git(&dir, &["init", "-q", "-b", "main"]).unwrap();
        git(&dir, &["config", "user.email", "p@example.com"]).unwrap();
        git(&dir, &["config", "user.name", "P"]).unwrap();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        git(&dir, &["add", "a.txt"]).unwrap();
        git(&dir, &["commit", "-q", "-m", "chore: init"]).unwrap();
        if branch != "main" {
            git(&dir, &["checkout", "-q", "-b", branch]).unwrap();
        }
        dir
    }

    fn subject(session: &mut Session, text: &str) -> crate::api::Snapshot {
        session
            .apply(Action::SetField {
                field: FieldDto::Subject,
                value: text.to_string(),
            })
            .unwrap()
    }

    fn failure(result: Result<crate::api::Snapshot, Failure>) -> Failure {
        match result {
            Ok(_) => panic!("expected a refusal"),
            Err(failure) => failure,
        }
    }

    #[test]
    fn a_fresh_session_prefills_the_type_from_the_branch_and_the_ticket_footer() {
        let dir = repository("fresh", "feat/TICKET-7/add-things");
        let session = Session::open_with(&dir, Config::conventional()).unwrap();
        assert_eq!(session.name(), dir.file_name().unwrap().to_str().unwrap());
        assert_eq!(session.branch(), "feat/TICKET-7/add-things");
        assert_eq!(session.revision(), 0);
        let snapshot = session.snapshot();
        assert_eq!(snapshot.form.kind, "feat", "the branch implies the type");
        assert_eq!(snapshot.form.footer, "Refs TICKET-7");
        assert_eq!(snapshot.config.reference, "Refs");
        assert!(snapshot.repo.is_some());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_plain_branch_gets_the_first_type_and_no_footer() {
        let dir = repository("plain", "main");
        let snapshot = Session::open_with(&dir, Config::conventional())
            .unwrap()
            .snapshot();
        assert_eq!(snapshot.form.kind, "feat");
        assert_eq!(snapshot.form.footer, "");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn opening_something_that_is_not_a_repository_is_a_bad_request() {
        let dir = scratch("not-a-repo");
        let failure = match Session::open_with(&dir, Config::conventional()) {
            Ok(_) => panic!("no repository"),
            Err(failure) => failure,
        };
        assert_eq!(failure.status(), 400);
        assert!(failure.message().contains("not a git repository"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn set_field_raises_the_revision_once_and_revalidates() {
        let dir = repository("set-field", "main");
        let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
        let snapshot = subject(&mut session, "add a thing");
        assert_eq!(snapshot.revision, 1);
        assert_eq!(snapshot.form.subject, "add a thing");
        assert!(
            snapshot
                .issues
                .iter()
                .all(|issue| issue.severity != crate::api::SeverityDto::Error)
        );
        let snapshot = subject(&mut session, "");
        assert_eq!(snapshot.revision, 2);
        assert!(
            snapshot
                .issues
                .iter()
                .any(|issue| issue.severity == crate::api::SeverityDto::Error),
            "an empty subject is an error: {:?}",
            snapshot.issues
        );
        // Reading does not move the revision.
        assert_eq!(session.snapshot().revision, 2);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn pick_type_refuses_what_the_profile_does_not_offer_and_keeps_the_form() {
        let dir = repository("pick-type", "main");
        let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
        let before = session.snapshot();
        let refused = failure(session.apply(Action::PickType {
            kind: "wobble".to_string(),
        }));
        assert_eq!(refused.status(), 400);
        assert!(refused.message().contains("`wobble` is not a type"));
        assert_eq!(session.snapshot(), before, "nothing changed");
        let snapshot = session
            .apply(Action::PickType {
                kind: "fix".to_string(),
            })
            .unwrap();
        assert_eq!(snapshot.form.kind, "fix");
        assert_eq!(snapshot.revision, 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn pick_scope_sets_the_scope() {
        let dir = repository("pick-scope", "main");
        let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
        let snapshot = session
            .apply(Action::PickScope {
                scope: "api".to_string(),
            })
            .unwrap();
        assert_eq!(snapshot.form.scope, "api");
        assert_eq!(snapshot.revision, 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn repair_fixes_the_header_and_reports_what_it_changed() {
        let dir = repository("repair", "main");
        let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
        subject(&mut session, "add a thing.");
        let snapshot = session.apply(Action::Repair).unwrap();
        assert_eq!(snapshot.form.subject, "add a thing");
        assert!(
            snapshot
                .fixed
                .iter()
                .any(|fix| fix.contains("trailing period")),
            "the report names the fix: {:?}",
            snapshot.fixed
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn reuse_loads_a_past_commit_and_reseeds_the_ticket_footer() {
        let dir = repository("reuse", "feat/TICKET-7/add-things");
        let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
        let history = super::git::recent_commits(&dir, 50);
        let past = history.first().expect("history has the init commit");
        assert!(past.summary.contains("init"), "{past:?}");
        let snapshot = session
            .apply(Action::Reuse {
                id: past.short_id.clone(),
            })
            .unwrap();
        assert_eq!(snapshot.form.kind, "chore");
        assert_eq!(snapshot.form.subject, "init");
        assert_eq!(
            snapshot.form.footer, "Refs TICKET-7",
            "the footer is seeded again"
        );
        let refused = failure(session.apply(Action::Reuse {
            id: "deadbeef".to_string(),
        }));
        assert_eq!(refused.status(), 400);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn write_returns_the_message_and_refuses_an_error_without_changing_anything() {
        let dir = repository("write", "main");
        let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
        subject(&mut session, "add a thing");
        let snapshot = session.apply(Action::Write).unwrap();
        assert_eq!(
            snapshot.revision, 2,
            "the subject set one step, write the next"
        );
        assert_eq!(snapshot.message.as_deref(), Some("feat: add a thing"));
        assert!(git(&dir, &["log", "--oneline"]).is_ok());
        assert_eq!(
            git(&dir, &["log", "-1", "--format=%s"]).unwrap().trim(),
            "chore: init",
            "write creates nothing"
        );

        let before = session.snapshot();
        subject(&mut session, "");
        let before_write = session.snapshot();
        let refused = failure(session.apply(Action::Write));
        assert_eq!(refused.status(), 409);
        assert!(
            refused.message().contains("cannot finish"),
            "{}",
            refused.message()
        );
        let after = session.snapshot();
        assert_eq!(after.revision, before_write.revision, "no revision bump");
        assert_eq!(after.form, before_write.form);
        assert_ne!(before.revision, after.revision);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn commit_creates_the_commit_and_a_second_one_is_refused_with_git_words() {
        let dir = repository("commit", "main");
        std::fs::write(dir.join("b.txt"), "y").unwrap();
        git(&dir, &["add", "b.txt"]).unwrap();
        let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
        subject(&mut session, "add a thing");
        let snapshot = session.apply(Action::Commit).unwrap();
        assert_eq!(snapshot.revision, 2);
        assert!(
            snapshot
                .message
                .as_deref()
                .is_some_and(|m| !m.trim().is_empty()),
            "git's output comes back: {:?}",
            snapshot.message
        );
        assert_eq!(
            git(&dir, &["log", "-1", "--format=%s"]).unwrap().trim(),
            "feat: add a thing"
        );
        let refused = failure(session.apply(Action::Commit));
        assert_eq!(refused.status(), 409);
        assert!(
            refused.message().contains("git refused the commit"),
            "{}",
            refused.message()
        );
        assert!(refused.message().len() > "git refused the commit".len());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_plan_resolves_on_open_and_the_history_is_listed() {
        let dir = repository("plan-auto", "main");
        let session = Session::open_with(&dir, Config::conventional()).unwrap();
        let snapshot = session.snapshot();
        assert_eq!(snapshot.revision, 0, "reading is not a change");
        assert_eq!(snapshot.history.total, 1);
        assert!(snapshot.history.selected.is_some());
        assert_eq!(snapshot.history.entries.len(), 1);
        assert!(snapshot.history.entries[0].mark.is_some());
        let plan = snapshot.plan.expect("a plan is built on open");
        assert_eq!(plan.basis.as_deref(), Some("last 20 commits"));
        assert!(
            plan.lines.iter().any(|line| line.starts_with("## 0.1.0")),
            "{:?}",
            plan.lines
        );
        assert_eq!(
            session.snapshot().plan.unwrap().basis.as_deref(),
            Some("last 20 commits"),
            "Auto stays resolved"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn history_select_basis_and_export_work() {
        let dir = repository("history", "main");
        // A tag and a feature after it: Auto resolves to the tag window.
        git(&dir, &["tag", "v0.1.0"]).unwrap();
        std::fs::write(dir.join("b.txt"), "y").unwrap();
        git(&dir, &["add", "b.txt"]).unwrap();
        git(&dir, &["commit", "-q", "-m", "feat(api): add a thing"]).unwrap();
        let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
        let snapshot = session.snapshot();
        let plan = snapshot.plan.clone().unwrap();
        assert_eq!(plan.last_tag.as_deref(), Some("v0.1.0"));
        assert!(plan.headline.contains("→ 0.2.0"), "{}", plan.headline);
        assert_eq!(snapshot.history.total, 2);

        let older = snapshot.history.entries[1].id.clone();
        let snapshot = session
            .apply(Action::HistorySelect { id: older.clone() })
            .unwrap();
        assert_eq!(snapshot.history.selected.as_deref(), Some(older.as_str()));
        let refused = failure(session.apply(Action::HistorySelect {
            id: "nope".to_string(),
        }));
        assert_eq!(refused.status(), 400);

        let snapshot = session
            .apply(Action::HistoryBasis {
                basis: BasisDto::Recent,
            })
            .unwrap();
        assert_eq!(
            snapshot.plan.as_ref().unwrap().basis.as_deref(),
            Some("last 20 commits")
        );
        let snapshot = session
            .apply(Action::HistoryBasis {
                basis: BasisDto::Next,
            })
            .unwrap();
        assert_eq!(
            snapshot.plan.as_ref().unwrap().basis.as_deref(),
            Some("last 50 commits")
        );
        let snapshot = session
            .apply(Action::HistoryBasis {
                basis: BasisDto::Tag,
            })
            .unwrap();
        assert_eq!(
            snapshot.plan.as_ref().unwrap().last_tag.as_deref(),
            Some("v0.1.0")
        );

        let snapshot = session.apply(Action::Export).unwrap();
        let message = snapshot.message.clone().unwrap();
        assert!(message.starts_with("wrote RELEASE-NOTES-"), "{message}");
        assert_eq!(snapshot.revision, 5, "four writes and the export");
        let name = message.trim_start_matches("wrote ");
        let text = std::fs::read_to_string(dir.join(name)).unwrap();
        assert!(text.starts_with("## 0.2.0 - "), "{text}");
        assert!(text.contains("add a thing"), "{text}");
        let _ = std::fs::remove_dir_all(dir);
    }
}
