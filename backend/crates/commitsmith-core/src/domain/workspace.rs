//! What `git status` and `git for-each-ref` say, as plain data.
//!
//! The parsers are the rules of this module: the command-line adapter in
//! `infrastructure::git` only starts git and hands the text over. Ported from
//! V1 (`domain/ports.rs`, `infrastructure/git_cli.rs`, `infrastructure/gix_repo.rs`).

/// What happened to a file, in the vocabulary `git status` uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FileState {
    Added,
    Modified,
    Deleted,
    Renamed,
    Copied,
    Untracked,
    Conflicted,
}

impl FileState {
    pub fn code(self) -> char {
        match self {
            Self::Added => 'A',
            Self::Modified => 'M',
            Self::Deleted => 'D',
            Self::Renamed => 'R',
            Self::Copied => 'C',
            Self::Untracked => '?',
            Self::Conflicted => 'U',
        }
    }
}

/// A changed path, with its index and work-tree state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedFile {
    pub path: String,
    /// For a rename or copy: the path it came from. `None` for every other
    /// state — a path by itself is not enough to stage a move, the index needs
    /// both sides of it.
    pub origin: Option<String>,
    /// State in the index (staged), if any.
    pub index: Option<FileState>,
    /// State in the work tree (unstaged), if any.
    pub worktree: Option<FileState>,
    /// Lines added, from `git diff HEAD --numstat` (untracked: lines counted;
    /// binary: 0/0).
    pub add: u32,
    /// Lines deleted, same source as `add`.
    pub del: u32,
}

impl ChangedFile {
    pub fn new(
        path: impl Into<String>,
        index: Option<FileState>,
        worktree: Option<FileState>,
    ) -> Self {
        Self {
            path: path.into(),
            origin: None,
            index,
            worktree,
            add: 0,
            del: 0,
        }
    }

    /// Mark this entry as a move and hand back itself, for the parser.
    #[must_use]
    pub fn with_origin(mut self, origin: impl Into<String>) -> Self {
        self.origin = Some(origin.into());
        self
    }

    /// Both sides of a move, new path last; just the path when nothing moved.
    pub fn paths(&self) -> Vec<&str> {
        match &self.origin {
            Some(origin) => vec![origin.as_str(), self.path.as_str()],
            None => vec![self.path.as_str()],
        }
    }

    /// What a row says: `old → new` for a move, the path otherwise.
    pub fn label(&self) -> String {
        match &self.origin {
            Some(origin) => format!("{origin} → {}", self.path),
            None => self.path.clone(),
        }
    }

    /// True when the index holds a change for this file.
    pub fn is_staged(&self) -> bool {
        self.index.is_some()
    }

    /// True when something of this file is left in the work tree.
    pub fn is_unstaged(&self) -> bool {
        self.worktree.is_some()
    }
}

/// A branch as the list shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchInfo {
    /// Short name, e.g. `feat/mmu/TICKET-1/x` or `origin/main`.
    pub name: String,
    /// True for the branch `HEAD` points at.
    pub is_head: bool,
    /// True for `refs/remotes/...` entries.
    pub is_remote: bool,
    /// Configured upstream, when one is set.
    pub upstream: Option<String>,
}

impl BranchInfo {
    /// The name to hand to `git checkout`: a remote row checks out by its short
    /// name, because git creates the tracking branch itself.
    pub fn checkout_name(&self) -> String {
        if !self.is_remote {
            return self.name.clone();
        }
        self.name
            .split_once('/')
            .map_or(self.name.clone(), |(_, rest)| rest.to_string())
    }
}

/// Branches and their sync marks, from one `for-each-ref`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct BranchOverview {
    pub branches: Vec<BranchInfo>,
    /// `(name, ahead, behind)` per branch with an upstream that still exists.
    pub sync: Vec<(String, usize, usize)>,
}

impl BranchOverview {
    /// How far `name` is from its upstream, when it has one that exists.
    pub fn sync_of(&self, name: &str) -> Option<(usize, usize)> {
        self.sync
            .iter()
            .find(|(branch, _, _)| branch == name)
            .map(|(_, ahead, behind)| (*ahead, *behind))
    }
}

/// Parse `git status --porcelain=v1 -z` into changed files.
///
/// Records are NUL-terminated as `XY <path>`; a rename or copy is followed by
/// one extra record holding the path it came from. Nothing is quoted here, so a
/// space or an umlaut arrives as itself.
pub fn parse_status(output: &str) -> Vec<ChangedFile> {
    let mut changes: Vec<ChangedFile> = Vec::new();
    let mut records = output.split('\0');
    while let Some(record) = records.next() {
        let bytes = record.as_bytes();
        if bytes.len() < 4 {
            continue;
        }
        let index = bytes[0] as char;
        let worktree = bytes[1] as char;
        let path = &record[3..];
        // Nested repositories and unreadable directories show up with a
        // trailing slash; they are not files a discard can touch.
        if path.is_empty() || path.ends_with('/') {
            continue;
        }
        // `??` is untracked: nothing in the index, and the file is new in the
        // worktree. Treating it as staged made `Space` unstage it, which failed
        // with "pathspec did not match".
        let state = |code: char| match code {
            ' ' | '?' => None,
            other => Some(file_state(other)),
        };
        let untracked = index == '?' && worktree == '?';
        let mut file = ChangedFile::new(
            path,
            state(index),
            if untracked {
                Some(FileState::Untracked)
            } else {
                state(worktree)
            },
        );
        if matches!(index, 'R' | 'C') || matches!(worktree, 'R' | 'C') {
            if let Some(origin) = records.next() {
                file = file.with_origin(origin);
            }
        }
        changes.push(file);
    }
    changes.sort_by(|a, b| a.path.cmp(&b.path));
    changes
}

/// A status letter as a [`FileState`]; anything unknown counts as modified.
pub fn file_state(code: char) -> FileState {
    match code {
        'A' => FileState::Added,
        'D' => FileState::Deleted,
        'R' => FileState::Renamed,
        'C' => FileState::Copied,
        'U' => FileState::Conflicted,
        '?' => FileState::Untracked,
        _ => FileState::Modified,
    }
}

/// `%(upstream:track)` says `[ahead 2, behind 1]`, `[ahead 3]`, `[behind 4]`
/// or nothing at all. The numbers are all that matter here.
pub fn parse_track(track: &str) -> (usize, usize) {
    let body = track.trim_matches(|c| c == '[' || c == ']');
    let mut ahead = 0;
    let mut behind = 0;
    for part in body.split(',') {
        let mut words = part.split_whitespace();
        match (words.next(), words.next()) {
            (Some("ahead"), Some(count)) => ahead = count.parse().unwrap_or(0),
            (Some("behind"), Some(count)) => behind = count.parse().unwrap_or(0),
            _ => {}
        }
    }
    (ahead, behind)
}

/// Parse one `for-each-ref` line per branch into the list and its sync marks.
///
/// The format is `%(refname)%00%(refname:short)%00%(HEAD)%00%(upstream:short)%00%(upstream:track)`.
pub fn parse_branch_overview(output: &str) -> BranchOverview {
    let mut branches: Vec<BranchInfo> = Vec::new();
    let mut sync: Vec<(String, usize, usize)> = Vec::new();
    for line in output.lines() {
        let mut fields = line.split('\0');
        let (Some(reference), Some(short), Some(head), upstream, track) = (
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
        ) else {
            continue;
        };
        // `refs/remotes/origin/HEAD` is a symbolic alias, not a branch.
        if short.ends_with("/HEAD") {
            continue;
        }
        let is_remote = reference.starts_with("refs/remotes/");
        branches.push(BranchInfo {
            name: short.to_string(),
            is_head: head.trim() == "*",
            is_remote,
            upstream: upstream
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty()),
        });
        // Only local branches carry a meaningful ahead/behind here, and `[gone]`
        // says the upstream was deleted: neither number exists then.
        if !is_remote {
            let track = track.unwrap_or_default().trim();
            if !track.is_empty() && track != "[gone]" {
                let (ahead, behind) = parse_track(track);
                sync.push((short.to_string(), ahead, behind));
            }
        }
    }
    BranchOverview { branches, sync }
}

/// One stash entry, as `git stash list` lists it (newest first).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StashEntry {
    /// Position in the stash stack; `stash@{index}` names it.
    pub index: usize,
    /// Full commit id of the stash commit.
    pub id: String,
    /// The stash subject, e.g. `WIP on main: 1234567 feat: x`.
    pub message: String,
}

/// One line of the reflog, for the history view's jump list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReflogEntry {
    /// Full commit id the entry points at.
    pub id: String,
    /// Abbreviated id.
    pub short_id: String,
    /// First word of git's reflog subject, e.g. `commit`.
    pub action: String,
    /// The rest of the reflog subject, e.g. `feat: add a thing`.
    pub summary: String,
}

/// Parse `git stash list --format=%gd%x00%H%x00%gs` (one line per entry).
pub fn parse_stashes(output: &str) -> Vec<StashEntry> {
    let mut stashes = Vec::new();
    for line in output.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let mut parts = line.split('\0');
        let (Some(gd), Some(id), Some(message)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        let index = gd
            .strip_prefix("stash@{")
            .and_then(|rest| rest.strip_suffix('}'))
            .and_then(|digits| digits.parse::<usize>().ok());
        let Some(index) = index else {
            continue;
        };
        if id.is_empty() {
            continue;
        }
        stashes.push(StashEntry {
            index,
            id: id.to_string(),
            message: message.to_string(),
        });
    }
    stashes
}

/// Parse `git reflog -n 20 --format=%H%x00%h%x00%gs` (newest first).
pub fn parse_reflog(output: &str) -> Vec<ReflogEntry> {
    let mut entries = Vec::new();
    for line in output.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let mut parts = line.split('\0');
        let (Some(id), Some(short_id), Some(subject)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        if id.is_empty() {
            continue;
        }
        let (action, summary) = match subject.split_once(' ') {
            Some((action, rest)) => (action, rest.trim()),
            None => (subject, ""),
        };
        entries.push(ReflogEntry {
            id: id.to_string(),
            short_id: short_id.to_string(),
            action: action.to_string(),
            summary: summary.to_string(),
        });
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::{
        BranchOverview, ChangedFile, FileState, parse_branch_overview, parse_reflog, parse_stashes,
        parse_status, parse_track,
    };

    #[test]
    fn status_with_space_and_umlaut_keeps_the_path_unquoted() {
        let files = parse_status(" M mit leer.txt\0?? über.txt\0");
        let names: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
        assert_eq!(names, ["mit leer.txt", "über.txt"]);
        assert_eq!(files[0].worktree, Some(FileState::Modified));
        assert_eq!(files[1].worktree, Some(FileState::Untracked));
    }

    #[test]
    fn a_rename_parses_both_paths() {
        let files = parse_status("R  new.txt\0old.txt\0");
        assert_eq!(files.len(), 1);
        let file = &files[0];
        assert_eq!(file.path, "new.txt");
        assert_eq!(file.origin.as_deref(), Some("old.txt"));
        assert_eq!(file.paths(), ["old.txt", "new.txt"]);
        assert_eq!(file.label(), "old.txt → new.txt");
        assert_eq!(file.index, Some(FileState::Renamed));
        assert_eq!(file.worktree, None);
    }

    #[test]
    fn a_copy_keeps_its_own_state() {
        let files = parse_status("C  copy.txt\0orig.txt\0");
        assert_eq!(files[0].index, Some(FileState::Copied));
        assert_eq!(files[0].origin.as_deref(), Some("orig.txt"));
        assert_eq!(files[0].index.map(FileState::code), Some('C'));
    }

    #[test]
    fn untracked_is_not_staged() {
        let files = parse_status("?? x.txt\0");
        assert!(files[0].index.is_none());
        assert!(!files[0].is_staged());
        assert!(files[0].is_unstaged());
    }

    #[test]
    fn a_staged_deletion_has_no_worktree_state() {
        let files = parse_status("D  gone.txt\0");
        assert_eq!(files[0].index, Some(FileState::Deleted));
        assert_eq!(files[0].worktree, None);
    }

    #[test]
    fn the_list_is_sorted_by_path() {
        let files = parse_status(" M b.txt\0 M a.txt\0?? c.txt\0");
        let names: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
        assert_eq!(names, ["a.txt", "b.txt", "c.txt"]);
    }

    #[test]
    fn status_skips_directory_entries_with_a_trailing_slash() {
        let files = parse_status("?? sub/\0?? real.txt\0");
        let names: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
        assert_eq!(names, vec!["real.txt"]);
    }

    #[test]
    fn branches_carry_head_and_upstream() {
        let overview = parse_branch_overview(
            "refs/heads/main\0main\0*\0origin/main\0[ahead 2, behind 1]\0\nrefs/heads/feature\0feature\0 \0\0\0",
        );
        assert_eq!(overview.branches.len(), 2);
        assert!(overview.branches[0].is_head);
        assert_eq!(
            overview.branches[0].upstream.as_deref(),
            Some("origin/main")
        );
        assert!(!overview.branches[1].is_head);
        assert_eq!(overview.branches[1].upstream, None);
        assert_eq!(overview.sync_of("main"), Some((2, 1)));
        assert_eq!(overview.sync_of("feature"), None);
    }

    #[test]
    fn a_remote_row_checks_out_by_its_short_name() {
        let overview =
            parse_branch_overview("refs/remotes/origin/feature\0origin/feature\0 \0\0\0");
        assert!(overview.branches[0].is_remote);
        assert_eq!(overview.branches[0].checkout_name(), "feature");
        assert_eq!(overview.sync_of("origin/feature"), None);
    }

    #[test]
    fn the_symbolic_head_row_is_skipped() {
        let overview = parse_branch_overview(
            "refs/remotes/origin/HEAD\0origin/HEAD\0 \0\0\0\nrefs/remotes/origin/main\0origin/main\0 \0\0\0",
        );
        assert_eq!(overview.branches.len(), 1);
        assert_eq!(overview.branches[0].name, "origin/main");
    }

    #[test]
    fn track_parses_ahead_behind_and_gone() {
        assert_eq!(parse_track("[ahead 3]"), (3, 0));
        assert_eq!(parse_track("[behind 4]"), (0, 4));
        assert_eq!(parse_track("[ahead 2, behind 1]"), (2, 1));
        assert_eq!(parse_track(""), (0, 0));
        assert_eq!(parse_track("[gone]"), (0, 0));
    }

    #[test]
    fn sync_is_empty_without_an_upstream() {
        let overview = BranchOverview::default();
        assert!(overview.sync_of("main").is_none());
        assert_eq!(ChangedFile::new("a", None, None).paths(), ["a"]);
    }

    #[test]
    fn stashes_take_the_index_from_gd_and_keep_the_message() {
        let stashes = parse_stashes(
            "stash@{0}\0aaaa\0WIP on main: 1 feat: x\nstash@{2}\0bbbb\0On feat: custom\n",
        );
        assert_eq!(stashes.len(), 2);
        assert_eq!((stashes[0].index, stashes[0].id.as_str()), (0, "aaaa"));
        assert_eq!(stashes[0].message, "WIP on main: 1 feat: x");
        assert_eq!((stashes[1].index, stashes[1].id.as_str()), (2, "bbbb"));
        assert!(parse_stashes("").is_empty());
    }

    #[test]
    fn reflog_splits_the_action_from_the_summary() {
        let entries = parse_reflog(
            "aaaa\0aaaa\0commit: feat: add a thing\nbbbb\0bbbb\0reset: moving to HEAD~1\ncccc\0cccc\0checkout\n",
        );
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].action, "commit:");
        assert_eq!(entries[0].summary, "feat: add a thing");
        assert_eq!(entries[1].action, "reset:");
        assert_eq!(entries[1].summary, "moving to HEAD~1");
        assert_eq!(entries[2].action, "checkout");
        assert_eq!(entries[2].summary, "");
    }
}
