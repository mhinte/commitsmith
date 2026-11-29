//! Test doubles and the fixtures both test files were building for themselves.
//!
//! `ui/tests.rs` and `application/tests.rs` each had a `press`, and each built its
//! own `PastCommit`. The shape of a key press and of a log entry is the same in
//! both places, so it lives here once; what differs (a date, a file list) stays
//! a thin local wrapper.

use std::cell::RefCell;
use std::rc::Rc;

use crate::application::App;
use crate::application::input::{Code as KeyCode, Key as KeyEvent, Modifiers as KeyModifiers};

use commitsmith::domain::errors::GitError;
use commitsmith::domain::history::{PastCommit, ScopeInfo};
use std::path::{Path, PathBuf};

use commitsmith::domain::errors::ConfigError;
use commitsmith::domain::ports::{
    BranchInfo, ChangedFile, ConfigDocument, ConfigStore, FileState, GitBranch, GitRead, GitRemote,
    GitWrite,
};

/// A repository that records what the surface asked it to do.
///
/// The log has two lanes, because two different questions are asked of it:
/// `actions()` is what the surface *did* — stage, commit, check out — and must
/// be exact; `reads()` is what it *looked at* with a `git` process behind it,
/// which is about cost, not intent. Keeping them apart stops a read from
/// slipping past an `actions()` assertion, and stops a test from sieving the
/// log by hand.
pub struct RecordingGit {
    pub branches: RefCell<Vec<BranchInfo>>,
    calls: Rc<RefCell<Vec<String>>>,
    reads: Rc<RefCell<Vec<String>>>,
    pub merge_fails: bool,
    pub create_fails: bool,
    /// What `ahead_behind` answers; `None` means "no upstream".
    pub sync: Option<(usize, usize)>,
    /// When set, pull and push fail with this message.
    pub sync_error: Option<String>,
    /// Per-branch ahead/behind, as `branch_sync` reports it.
    pub sync_map: std::collections::HashMap<String, (usize, usize)>,
    /// When set, `create_tag` fails with this message.
    pub tag_error: Option<String>,
    /// What `commits_since` hands out.
    pub commits: RefCell<Vec<PastCommit>>,
    /// Files the fake reports, with their real index/worktree state.
    pub files: RefCell<Vec<ChangedFile>>,
    /// What `commit_files` answers per commit id; a miss yields `M <id>.rs`.
    pub file_lists: std::collections::HashMap<String, Vec<String>>,
    /// What `head_message` answers: the raw message of `HEAD`, if any.
    pub head: RefCell<Option<String>>,
    /// Which commits `local_commits` reports as unpublished.
    pub local: Vec<String>,
}

impl RecordingGit {
    pub fn new(names: &[&str], head: &str) -> Self {
        Self {
            branches: RefCell::new(
                names
                    .iter()
                    .map(|name| BranchInfo::local(*name, *name == head))
                    .collect(),
            ),
            calls: Rc::new(RefCell::new(Vec::new())),
            reads: Rc::new(RefCell::new(Vec::new())),
            merge_fails: false,
            create_fails: false,
            sync: Some((0, 0)),
            sync_error: None,
            tag_error: None,
            sync_map: std::collections::HashMap::new(),
            commits: RefCell::new(Vec::new()),
            files: RefCell::new(Vec::new()),
            file_lists: std::collections::HashMap::new(),
            head: RefCell::new(None),
            local: Vec::new(),
        }
    }

    /// What the surface did: stage, commit, check out, push. Never a read, so
    /// an assertion here cannot be satisfied by something that only looked.
    pub fn calls(&self) -> Rc<RefCell<Vec<String>>> {
        Rc::clone(&self.calls)
    }

    /// What the surface looked at, when a `git` process would have run for it.
    /// A test that counts these is measuring cost, not intent.
    pub fn reads(&self) -> Rc<RefCell<Vec<String>>> {
        Rc::clone(&self.reads)
    }

    /// One entry in the read lane.
    fn note_read(&self, entry: String) {
        self.reads.borrow_mut().push(entry);
    }

    pub fn set_head(&self, name: &str) {
        for branch in self.branches.borrow_mut().iter_mut() {
            branch.is_head = branch.name == name;
        }
    }
}

impl GitRead for RecordingGit {
    fn current_branch(&self) -> Result<Option<BranchInfo>, GitError> {
        Ok(self.branches.borrow().iter().find(|b| b.is_head).cloned())
    }
    fn branches(&self) -> Result<Vec<BranchInfo>, GitError> {
        Ok(self.branches.borrow().clone())
    }
    fn local_commits(&self) -> Result<Vec<String>, GitError> {
        self.note_read("local_commits".to_string());
        Ok(self.local.clone())
    }
    fn head_message(&self) -> Result<Option<String>, GitError> {
        self.note_read("head_message".to_string());
        Ok(self.head.borrow().clone())
    }
    fn commit_files(&self, id: &str) -> Result<Vec<String>, GitError> {
        self.note_read(format!("commit_files {id}"));
        Ok(match self.file_lists.get(id) {
            Some(files) => files.clone(),
            None => vec![format!("M {id}.rs")],
        })
    }
    fn diff(&self, path: &str, staged: bool) -> Result<String, GitError> {
        self.note_read(format!("diff {path} staged={staged}"));
        Ok(format!("diff --git a/{path} b/{path}\n+added\n-removed\n"))
    }
    fn changes(&self) -> Result<Vec<ChangedFile>, GitError> {
        Ok(self.files.borrow().clone())
    }
    /// Not modelled: the history tab reads `commits_since`, which is. Counted
    /// anyway, so a caller that starts asking for a page of the log shows up.
    fn recent_commits(&self, limit: usize) -> Result<Vec<PastCommit>, GitError> {
        self.note_read(format!("recent_commits {limit}"));
        Ok(Vec::new())
    }
    /// Not modelled: no test needs tags yet. Counted, so the day one does, the
    /// fake says so instead of answering empty in silence.
    fn tags(&self) -> Result<Vec<String>, GitError> {
        self.note_read("tags".to_string());
        Ok(Vec::new())
    }
    /// Not modelled: the scope picker is fed by `ScopeInfo::default()` here.
    fn scopes(&self, configured: &[String], depth: usize) -> Result<ScopeInfo, GitError> {
        self.note_read(format!("scopes {} {depth}", configured.len()));
        Ok(ScopeInfo::default())
    }
    fn commits_since(
        &self,
        _since: Option<&str>,
        limit: usize,
    ) -> Result<Vec<PastCommit>, GitError> {
        Ok(self.commits.borrow().iter().take(limit).cloned().collect())
    }
    fn branch_overview(&self) -> Result<commitsmith::domain::ports::BranchOverview, GitError> {
        self.note_read("branch_overview".to_string());
        Ok(commitsmith::domain::ports::BranchOverview {
            branches: self.branches.borrow().clone(),
            sync: self.branch_sync()?,
        })
    }
    fn branch_sync(&self) -> Result<Vec<(String, usize, usize)>, GitError> {
        Ok(self
            .sync_map
            .iter()
            .map(|(name, (ahead, behind))| (name.clone(), *ahead, *behind))
            .collect())
    }
    fn commits_not_on(
        &self,
        base: &str,
        _limit: usize,
    ) -> Result<Vec<commitsmith::domain::history::PastCommit>, GitError> {
        // A read, but not a counted one: the fake answers from memory and no
        // test measures this. Switch to `note_read` the moment one does.
        let _ = base;
        Ok(self.commits.borrow().clone())
    }
    fn ahead_behind(&self) -> Result<Option<(usize, usize)>, GitError> {
        // A read, not counted: no test measures how often the header asks for
        // the upstream distance. `note_read` if one ever does.
        Ok(self.sync)
    }
}
impl GitWrite for RecordingGit {
    fn reword_header(&self, target: &str, header: &str) -> Result<(), GitError> {
        self.calls
            .borrow_mut()
            .push(format!("reword {target} {header}"));
        Ok(())
    }
    fn amend(&self, message: &str) -> Result<String, GitError> {
        self.calls.borrow_mut().push(format!("amend {message}"));
        Ok("abc1234".to_string())
    }
    fn stage(&self, path: &str) -> Result<(), GitError> {
        self.calls.borrow_mut().push(format!("stage {path}"));
        let mut files = self.files.borrow_mut();
        match files.iter_mut().find(|file| file.path == path) {
            Some(file) => {
                file.index = Some(FileState::Modified);
                file.worktree = None;
            }
            None => files.push(ChangedFile::new(path, Some(FileState::Added), None)),
        }
        Ok(())
    }
    fn unstage_move(&self, origin: &str, path: &str) -> Result<(), GitError> {
        self.calls
            .borrow_mut()
            .push(format!("unstage_move {origin} {path}"));
        let mut files = self.files.borrow_mut();
        if let Some(file) = files.iter_mut().find(|file| file.path == path) {
            file.index = None;
            file.worktree = Some(FileState::Renamed);
        }
        Ok(())
    }
    fn stage_move(&self, origin: &str, path: &str) -> Result<(), GitError> {
        self.calls
            .borrow_mut()
            .push(format!("stage_move {origin} {path}"));
        let mut files = self.files.borrow_mut();
        if let Some(file) = files.iter_mut().find(|file| file.path == path) {
            file.index = Some(FileState::Renamed);
            file.worktree = None;
        }
        Ok(())
    }
    fn discard(&self, path: &str) -> Result<(), GitError> {
        self.calls.borrow_mut().push(format!("discard {path}"));
        let mut files = self.files.borrow_mut();
        if let Some(file) = files.iter_mut().find(|file| file.path == path) {
            file.worktree = None;
            file.index = None;
        }
        Ok(())
    }
    fn stash(&self, message: &str) -> Result<(), GitError> {
        self.calls.borrow_mut().push(format!("stash {message}"));
        Ok(())
    }
    fn stash_pop(&self) -> Result<(), GitError> {
        self.calls.borrow_mut().push("stash pop".to_string());
        Ok(())
    }
    fn unstage(&self, path: &str) -> Result<(), GitError> {
        self.calls.borrow_mut().push(format!("unstage {path}"));
        let mut files = self.files.borrow_mut();
        if let Some(file) = files.iter_mut().find(|file| file.path == path) {
            file.index = None;
            file.worktree = Some(FileState::Modified);
        }
        Ok(())
    }
    fn commit(&self, message: &str) -> Result<String, GitError> {
        self.calls.borrow_mut().push(format!("commit {message}"));
        Ok("abc1234".to_string())
    }
    fn create_tag(&self, tag: &str, _message: &str) -> Result<(), GitError> {
        self.calls.borrow_mut().push(format!("tag {tag}"));
        match &self.tag_error {
            Some(message) => Err(GitError::remote("tag", message.clone())),
            None => Ok(()),
        }
    }
}
impl GitBranch for RecordingGit {
    fn checkout(&self, branch: &str) -> Result<(), GitError> {
        self.calls.borrow_mut().push(format!("checkout {branch}"));
        self.set_head(branch);
        Ok(())
    }
    fn create_branch(&self, name: &str) -> Result<(), GitError> {
        self.calls.borrow_mut().push(format!("create {name}"));
        if self.create_fails {
            return Err(GitError::invalid_state(format!(
                "a branch called `{name}` already exists"
            )));
        }
        self.branches
            .borrow_mut()
            .push(BranchInfo::local(name, false));
        Ok(())
    }
    fn merge(&self, branch: &str) -> Result<(), GitError> {
        self.calls.borrow_mut().push(format!("merge {branch}"));
        if self.merge_fails {
            return Err(GitError::conflict(vec!["src/ui.rs".to_string()]));
        }
        Ok(())
    }
    fn delete_branch(&self, branch: &str) -> Result<(), GitError> {
        self.calls.borrow_mut().push(format!("delete {branch}"));
        let mut branches = self.branches.borrow_mut();
        if branches.iter().any(|b| b.name == branch && b.is_head) {
            return Err(GitError::invalid_state(
                "cannot delete the branch that is checked out".to_string(),
            ));
        }
        branches.retain(|b| b.name != branch);
        Ok(())
    }
}
impl GitRemote for RecordingGit {
    fn pull(&self) -> Result<(), GitError> {
        self.calls.borrow_mut().push("pull".to_string());
        match &self.sync_error {
            Some(message) => Err(GitError::remote("pull", message.clone())),
            None => Ok(()),
        }
    }
    fn push(&self) -> Result<(), GitError> {
        self.calls.borrow_mut().push("push".to_string());
        match &self.sync_error {
            Some(message) => Err(GitError::remote("push", message.clone())),
            None => Ok(()),
        }
    }
    fn fetch(&self) -> Result<(), GitError> {
        self.calls.borrow_mut().push("fetch".to_string());
        Ok(())
    }
}

/// One key press, the way every test drives the app.
pub fn press(app: &mut App, code: KeyCode) {
    app.handle_key(KeyEvent::new(code, KeyModifiers::NONE));
}

/// One key press with modifiers held.
pub fn press_mod(app: &mut App, code: KeyCode, modifiers: KeyModifiers) {
    app.handle_key(KeyEvent::new(code, modifiers));
}

/// Type a string, one key at a time — the same path a user takes.
pub fn type_text(app: &mut App, text: &str) {
    for c in text.chars() {
        press(app, KeyCode::Char(c));
    }
}

/// A commit for the log and the picker, with the values the tests compare
/// against. Callers that need another date or file list adjust the result.
pub fn past(id: &str, kind: &str, scope: Option<&str>, summary: &str, body: &str) -> PastCommit {
    PastCommit {
        short_id: id.chars().take(7).collect(),
        id: id.to_string(),
        author: "Marc".to_string(),
        date: "2026-11-24".to_string(),
        summary: summary.to_string(),
        body: body.to_string(),
        kind: Some(kind.to_string()),
        scope: scope.map(str::to_string),
        files: vec!["M src/app.rs".to_string()],
        merge: false,
    }
}

/// A config store that keeps what was written, so tests can read the file text
/// without touching the disk.
#[derive(Default)]
pub struct RecordingConfig {
    pub written: Rc<RefCell<String>>,
}

impl ConfigStore for RecordingConfig {
    fn user_document(&self) -> Result<Option<ConfigDocument>, ConfigError> {
        Ok(None)
    }

    fn project_document(&self, _start: &Path) -> Result<Option<ConfigDocument>, ConfigError> {
        Ok(None)
    }

    fn write_user(&self, text: &str) -> Result<PathBuf, ConfigError> {
        *self.written.borrow_mut() = text.to_string();
        Ok(PathBuf::from("/tmp/commitsmith-test-config.toml"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The guard for the two lanes: a read must never satisfy an `actions()`
    /// assertion, and a read that a test counts must be visible in `reads()`.
    #[test]
    fn a_read_stays_out_of_the_actions_lane() {
        let git = RecordingGit::new(&["main"], "main");
        git.diff("a.txt", false).expect("the fake always answers");
        git.tags().expect("the fake always answers");
        assert!(
            git.calls().borrow().is_empty(),
            "reads are not actions: {:?}",
            git.calls().borrow()
        );
        assert_eq!(*git.reads().borrow(), ["diff a.txt staged=false", "tags"]);
    }

    /// A write is in the actions lane, and only there.
    #[test]
    fn a_write_is_an_action() {
        let git = RecordingGit::new(&["main"], "main");
        git.commit("feat: x").expect("the fake always answers");
        assert_eq!(*git.calls().borrow(), ["commit feat: x"]);
        assert!(git.reads().borrow().is_empty());
    }
}
