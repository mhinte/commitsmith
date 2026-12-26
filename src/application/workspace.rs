//! The state of the branches section: the branch list, the staging list and the
//! diff pane.

use crate::domain::workspace::{BranchInfo, BranchOverview, ChangedFile};

use super::window;

/// The branches the list shows, with the selection.
#[derive(Debug, Default, Clone)]
pub struct BranchList {
    pub branches: Vec<BranchInfo>,
    /// `(name, ahead, behind)` per branch with an upstream that exists.
    pub sync: Vec<(String, usize, usize)>,
    pub selected: usize,
    /// The first row the pane shows; the selection drags it when it leaves.
    pub offset: usize,
}

impl BranchList {
    pub fn new(overview: BranchOverview) -> Self {
        let mut list = Self::default();
        list.set(overview);
        list
    }

    /// Replaces the list, sorted locals first with the head on top, and keeps
    /// the selection on the same branch name when it is still there; a fresh
    /// list starts on the head branch.
    pub fn set(&mut self, overview: BranchOverview) {
        let current = self.branches.get(self.selected).map(|b| b.name.clone());
        let mut branches = overview.branches;
        branches.sort_by(|a, b| {
            (a.is_remote, !a.is_head, a.name.as_str()).cmp(&(
                b.is_remote,
                !b.is_head,
                b.name.as_str(),
            ))
        });
        self.branches = branches;
        self.sync = overview.sync;
        let head = self
            .branches
            .iter()
            .position(|branch| branch.is_head)
            .unwrap_or(0);
        self.selected = current
            .and_then(|name| self.branches.iter().position(|branch| branch.name == name))
            .unwrap_or(head);
    }

    /// Moves the selection by `delta`, stopping at both ends.
    pub fn step(&mut self, delta: isize) {
        let last = self.last_index() as isize;
        self.selected = (self.selected as isize + delta).clamp(0, last) as usize;
    }

    /// Brings the window along so the selection stays in view, and never past
    /// the end of the list.
    pub fn settle(&mut self, height: usize) {
        self.offset = window::follow(self.offset, self.selected, height)
            .min(window::max_offset(self.branches.len(), height));
    }

    pub fn selected(&self) -> Option<&BranchInfo> {
        self.branches.get(self.selected)
    }

    fn last_index(&self) -> usize {
        self.branches.len().saturating_sub(1)
    }

    /// How far `name` is from its upstream, when it has one.
    pub fn sync_of(&self, name: &str) -> Option<(usize, usize)> {
        self.sync
            .iter()
            .find(|(branch, _, _)| branch == name)
            .map(|(_, ahead, behind)| (*ahead, *behind))
    }
}

/// The changed files the files list shows, with the selection.
#[derive(Debug, Default, Clone)]
pub struct Staging {
    pub files: Vec<ChangedFile>,
    pub selected: usize,
    /// The first row the pane shows; the selection drags it when it leaves.
    pub offset: usize,
}

impl Staging {
    /// Replaces the list and keeps the selection on the same path when it is
    /// still there.
    pub fn set(&mut self, files: Vec<ChangedFile>) {
        let current = self.selected().map(|file| file.path.clone());
        self.files = files;
        self.selected = current
            .and_then(|path| self.files.iter().position(|file| file.path == path))
            .unwrap_or(self.selected.min(self.last_index()));
    }

    /// Moves the selection by `delta`, stopping at both ends.
    pub fn step(&mut self, delta: isize) {
        let last = self.last_index() as isize;
        self.selected = (self.selected as isize + delta).clamp(0, last) as usize;
    }

    /// Brings the window along so the selection stays in view, and never past
    /// the end of the list.
    pub fn settle(&mut self, height: usize) {
        self.offset = window::follow(self.offset, self.selected, height)
            .min(window::max_offset(self.files.len(), height));
    }

    pub fn selected(&self) -> Option<&ChangedFile> {
        self.files.get(self.selected)
    }

    /// How many files have something staged.
    pub fn staged_count(&self) -> usize {
        self.files.iter().filter(|file| file.is_staged()).count()
    }

    fn last_index(&self) -> usize {
        self.files.len().saturating_sub(1)
    }
}

/// The open diff of one file, with the first visible line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffPane {
    pub path: String,
    pub staged: bool,
    pub lines: Vec<String>,
    pub offset: usize,
}

impl DiffPane {
    pub fn new(path: &str, staged: bool, text: &str) -> Self {
        Self {
            path: path.to_string(),
            staged,
            lines: text.lines().map(str::to_string).collect(),
            offset: 0,
        }
    }
}
