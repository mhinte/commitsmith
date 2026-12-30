//! What the skeleton and the composer ask git: where are we, on which branch,
//! and what did the last commits look like?

use std::path::{Path, PathBuf};

use crate::application::repo::RepoInfo;
pub use crate::domain::bisect::{BisectCommit, BisectOutput};
use crate::domain::bisect::{Verdict, parse_log_first_bad, parse_output};
use crate::domain::commit;
use crate::domain::conflict::{ConflictStages, ContentView, classify_content};
use crate::domain::errors::GitError;
use crate::domain::history::{PastCommit, clean_body};
use crate::domain::patch::{reverse_selection, selection_patch};
use crate::domain::workspace::{
    BranchOverview, ChangedFile, FileState, ReflogEntry, StashEntry, parse_branch_overview,
    parse_reflog, parse_stashes, parse_status,
};
use crate::infrastructure::process;

/// Why `git commit` produced no commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommitFailure {
    /// git ran and refused — a hook, signing, nothing staged. Its output is
    /// here, stdout then stderr, so the report survives.
    Refused(String),
    /// git could not be started at all.
    Spawn(String),
}

/// What git printed while committing, kept on the stream it printed to so a
/// terminal keeps stdout and stderr apart; an API can join them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitOutput {
    pub stdout: String,
    pub stderr: String,
}

impl CommitOutput {
    /// stdout then stderr, for callers with a single message field.
    pub fn combined(&self) -> String {
        format!("{}{}", self.stdout, self.stderr)
    }
}

/// A merge or rebase that git is still holding open, read from its markers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationState {
    /// `merge` or `rebase`.
    pub kind: String,
    /// Best-effort branch name: MERGE_MSG for a merge, the short `onto` for a
    /// rebase.
    pub source: Option<String>,
    /// Paths still unmerged in the index.
    pub conflicts: Vec<String>,
    /// True when nothing is left unmerged and `--continue` may run.
    pub can_continue: bool,
}

/// One commit in a preview's list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewCommit {
    pub id: String,
    pub short_id: String,
    pub summary: String,
}

/// What a merge or rebase would do, computed in a throwaway worktree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    pub kind: String,
    pub source: String,
    pub head: String,
    pub source_id: String,
    pub commits: Vec<PreviewCommit>,
    pub fast_forward: bool,
    pub conflicts: Vec<String>,
    pub can_execute: bool,
}

/// Creates a commit with `message`. On success the return value is what git
/// printed — a hook may have said something worth keeping.
pub fn commit(root: &Path, message: &str) -> Result<CommitOutput, CommitFailure> {
    commit_with(root, message, false)
}

/// Replaces the HEAD commit with a new message (and whatever is staged), as
/// `git commit --amend` does. The same output contract as [`commit`].
pub fn commit_amend(root: &Path, message: &str) -> Result<CommitOutput, CommitFailure> {
    commit_with(root, message, true)
}

fn commit_with(root: &Path, message: &str, amend: bool) -> Result<CommitOutput, CommitFailure> {
    let mut args = vec!["commit"];
    if amend {
        args.push("--amend");
    }
    args.extend(["-m", message]);
    let output = process::run(Some(root), &args, &[])
        .map_err(|error| CommitFailure::Spawn(error.to_string()))?;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    if output.status.success() {
        Ok(CommitOutput { stdout, stderr })
    } else {
        Err(CommitFailure::Refused(format!("{stdout}{stderr}")))
    }
}

/// True when `git status --porcelain` says nothing — untracked files count.
pub fn working_tree_clean(root: &Path) -> bool {
    process::git(root, &["status", "--porcelain=v1"])
        .map(|text| text.trim().is_empty())
        .unwrap_or(false)
}

/// True when the checked-out branch has an upstream and is not ahead of it.
/// Behind is fine (no fetch happens here); without an upstream the answer is
/// `false` because it is unknown.
pub fn head_pushed(root: &Path) -> bool {
    // `@{upstream}` only resolves when the current branch has one that exists;
    // a deleted upstream counts as none.
    if !process::succeeds(root, &["rev-parse", "--verify", "--quiet", "@{upstream}"]) {
        return false;
    }
    let Ok(count) = process::git(root, &["rev-list", "--count", "@{upstream}..HEAD"]) else {
        return false;
    };
    count.trim().parse::<usize>() == Ok(0)
}

/// The stash entries, newest first.
pub fn stashes(root: &Path) -> Vec<StashEntry> {
    let text =
        process::git(root, &["stash", "list", "--format=%gd%x00%H%x00%gs"]).unwrap_or_default();
    parse_stashes(&text)
}

/// The last 20 reflog entries of HEAD, newest first.
pub fn reflog(root: &Path) -> Vec<ReflogEntry> {
    let text =
        process::git(root, &["reflog", "-n", "20", "--format=%H%x00%h%x00%gs"]).unwrap_or_default();
    parse_reflog(&text)
}

/// True while git has unmerged paths in the index (a conflict to resolve).
pub fn unmerged_paths(root: &Path) -> bool {
    process::git(root, &["diff", "--name-only", "--diff-filter=U"])
        .map(|text| !text.trim().is_empty())
        .unwrap_or(false)
}

/// The unmerged paths of the index, sorted and without duplicates.
pub fn unmerged_file_list(root: &Path) -> Vec<String> {
    let text = process::git(root, &["diff", "--name-only", "--diff-filter=U"]).unwrap_or_default();
    let mut files: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect();
    files.sort();
    files.dedup();
    files
}

/// The three index stages of an unmerged path: base (`Some` unless add/add),
/// ours and theirs (`None` on the deleting end of a delete/modify conflict).
///
/// `git ls-files -u -z` prints `mode SP sha SP stage TAB path NUL` per stage;
/// the parse is [`crate::domain::conflict::parse_stages`]. A path that is not
/// relative, or names nothing unmerged, answers with empty stages rather than
/// an error — the caller decides what a missing conflict means.
pub fn conflict_stages(root: &Path, path: &str) -> ConflictStages {
    if !safe_change_path(path) {
        return ConflictStages::default();
    }
    let output = process::git(
        root,
        &["--literal-pathspecs", "ls-files", "-u", "-z", "--", path],
    )
    .unwrap_or_default();
    crate::domain::conflict::parse_stages(&output, path)
}

/// The clean output of `git merge-file`: merged text and the number of
/// conflict regions left (0 means the whole file is safe to apply).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreeWayMerge {
    pub text: String,
    pub conflicts: u32,
}

/// Three-way merge of the index blobs of one conflicted path. git's own
/// merge engine handles the safe parts; overlapping changes stay as conflict
/// markers and are counted, never forced.
pub fn merge_file(
    root: &Path,
    base: &str,
    ours: &str,
    theirs: &str,
) -> Result<ThreeWayMerge, GitError> {
    let output = process::run(
        Some(root),
        &[
            "merge-file",
            "-p",
            "--object-id",
            "--marker-size=7",
            ours,
            base,
            theirs,
        ],
        &[],
    )?;
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    match output.status.code() {
        Some(code) if code >= 0 => Ok(ThreeWayMerge {
            text,
            conflicts: code as u32,
        }),
        _ => Err(GitError::invalid_state(format!(
            "git merge-file failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ))),
    }
}

/// A guard for every helper that writes to the index or the work tree: only a
/// relative path of plain names is ever handed to git or joined to a root.
fn stage_path(path: &str) -> Result<(), GitError> {
    if !safe_change_path(path) {
        return Err(GitError::invalid_state(format!("unsafe path `{path}`")));
    }
    Ok(())
}

/// `(binary, too_large)` for the work-tree file at `root.join(path)`: a NUL
/// byte is binary, more than `limit` bytes is too large. A missing file counts
/// as plain text (`(false, false)`).
pub fn worktree_unresolvable(root: &Path, path: &str, limit: usize) -> (bool, bool) {
    use std::io::Read;

    let Ok(file) = std::fs::File::open(root.join(path)) else {
        return (false, false);
    };
    let mut bytes = Vec::new();
    if std::io::BufReader::new(file)
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .is_err()
    {
        return (false, false);
    }
    if bytes.len() > limit {
        return (false, true);
    }
    (bytes.contains(&0), false)
}

/// Writes `content` to the index without trusting the work-tree copy: the
/// text goes to `git hash-object -w --stdin` (stdin, no shell, no argument),
/// then `git update-index --cacheinfo <mode>,<sha>,<path>` with the mode of
/// stage 2, else stage 3, else `100644`. `None` stages a deletion with
/// `git update-index --force-remove`.
///
/// The work-tree file follows the index: written (parent directories created
/// as needed) or removed. Any git failure is handed back as an error.
pub fn stage_content(root: &Path, path: &str, content: Option<&str>) -> Result<(), GitError> {
    stage_path(path)?;
    match content {
        Some(text) => {
            let stages = conflict_stages(root, path);
            let mode = if stages.ours.is_some() || stages.theirs.is_some() {
                stages.mode
            } else {
                crate::domain::conflict::DEFAULT_MODE.to_string()
            };
            let sha =
                process::git_with_input(root, &["hash-object", "-w", "--stdin"], text.as_bytes())?;
            let sha = sha.trim();
            if sha.is_empty() {
                return Err(GitError::invalid_state(
                    "git hash-object printed no object id",
                ));
            }
            let cacheinfo = format!("{mode},{sha},{path}");
            process::git(root, &["update-index", "--cacheinfo", &cacheinfo])?;
            let target = root.join(path);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).map_err(|error| {
                    GitError::io(format!("creating {}", parent.display()), error)
                })?;
            }
            // Write beside the target and rename: rename replaces a symlink
            // itself, std::fs::write would follow it outside the repository.
            let tmp = target.with_file_name(format!(
                ".commitsmith-resolve-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |elapsed| elapsed.as_nanos())
            ));
            std::fs::write(&tmp, text)
                .map_err(|error| GitError::io(format!("writing {path}"), error))?;
            if let Err(error) = std::fs::rename(&tmp, &target) {
                let _ = std::fs::remove_file(&tmp);
                return Err(GitError::io(format!("writing {path}"), error));
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let permissions = if mode == "100755" { 0o755 } else { 0o644 };
                if let Err(error) =
                    std::fs::set_permissions(&target, std::fs::Permissions::from_mode(permissions))
                {
                    let _ = std::fs::remove_file(&tmp);
                    return Err(GitError::io(format!("chmod {path}"), error));
                }
            }
        }
        None => {
            process::git(
                root,
                &[
                    "--literal-pathspecs",
                    "update-index",
                    "--force-remove",
                    "--",
                    path,
                ],
            )?;
            let target = root.join(path);
            match std::fs::remove_file(&target) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => {
                    return Err(GitError::io(format!("removing {path}"), error));
                }
            }
        }
    }
    Ok(())
}

/// Stages one side of a conflict as the work-tree file: `git checkout
/// --ours|--theirs -- <path>` for the side that has the file (merge and
/// rebase conflicts are ordinary merges), `git update-index --force-remove`
/// and removing the work-tree file for a side that deletes it. The result is
/// then in the index as that side (`git add -A`, literal pathspecs).
pub fn stage_side(root: &Path, path: &str, side: &str) -> Result<(), GitError> {
    stage_path(path)?;
    let flag = match side {
        "ours" => "--ours",
        "theirs" => "--theirs",
        other => {
            return Err(GitError::invalid_state(format!(
                "unknown side `{other}` · expected ours or theirs"
            )));
        }
    };
    let stages = conflict_stages(root, path);
    let present = if side == "ours" {
        stages.ours.is_some()
    } else {
        stages.theirs.is_some()
    };
    if !present {
        // The side really deletes the file (not a failed checkout).
        stage_content(root, path, None)?;
        return Ok(());
    }
    let output = process::run(
        Some(root),
        &["--literal-pathspecs", "checkout", flag, "--", path],
        &[],
    )?;
    if !output.status.success() {
        return Err(GitError::invalid_state(format!(
            "git checkout {flag} failed for `{path}`: {}",
            combined_output(&output)
        )));
    }
    process::git(root, &["--literal-pathspecs", "add", "-A", "--", path])?;
    Ok(())
}

/// A commit id is only handed to git when it is plain hex of 4..64 digits;
/// short ids resolve, full ids work directly, nothing else reaches git.
pub fn valid_commit_id(id: &str) -> bool {
    (4..=64).contains(&id.len()) && id.chars().all(|ch| ch.is_ascii_hexdigit())
}

/// Resolves `id` to a full commit id; `None` when it is not a hex id or names
/// no commit.
pub fn resolve_commit(root: &Path, id: &str) -> Option<String> {
    if !valid_commit_id(id) {
        return None;
    }
    let spec = format!("{id}^{{commit}}");
    let text = process::git(root, &["rev-parse", "--verify", "--quiet", &spec]).ok()?;
    let full = text.trim();
    (!full.is_empty()).then(|| full.to_string())
}

/// Number of parents of HEAD (0 on an unborn or root commit, >1 on a merge).
pub fn head_parent_count(root: &Path) -> usize {
    let Ok(text) = process::git(root, &["rev-list", "--parents", "-n", "1", "HEAD"]) else {
        return 0;
    };
    text.split_whitespace().count().saturating_sub(1)
}

/// True when `ancestor` is reachable from `descendant` (both are resolved ids).
pub fn is_ancestor(root: &Path, ancestor: &str, descendant: &str) -> bool {
    process::succeeds(root, &["merge-base", "--is-ancestor", ancestor, descendant])
}

/// The peeled commit id of HEAD, or `None` when there is no commit yet.
pub fn head_commit(root: &Path) -> Option<String> {
    let text = process::git(root, &["rev-parse", "--verify", "--quiet", "HEAD^{commit}"]).ok()?;
    let id = text.trim();
    (!id.is_empty()).then(|| id.to_string())
}

/// `git stash push`, optionally including untracked files and with a message.
/// A push that saved nothing (for example only untracked files without the
/// untracked flag) is a refusal, not a silent success.
pub fn stash_push(root: &Path, message: Option<&str>, untracked: bool) -> Result<(), GitError> {
    let before = stashes(root).len();
    let mut args = vec!["stash", "push"];
    if untracked {
        args.push("--include-untracked");
    }
    if let Some(message) = message.filter(|message| !message.is_empty()) {
        args.push("-m");
        args.push(message);
    }
    let output = process::run(Some(root), &args, &[])?;
    let said = combined_output(&output);
    if output.status.success() && stashes(root).len() == before {
        return Err(GitError::invalid_state(
            "nothing to stash · untracked files need „unversionierte einschließen“",
        ));
    }
    if output.status.success() {
        return Ok(());
    }
    Err(remote_error("stash push", &said))
}

/// The message of `HEAD` as git stores it: header, body, every footer and the
/// BREAKING CHANGE section, for amending without losing any of them.
pub fn head_message(root: &Path) -> Result<String, GitError> {
    process::git(root, &["log", "-1", "--format=%B", "HEAD"])
}

/// The stash ref for a stack position; `index` comes from the stash list.
fn stash_ref(index: usize) -> String {
    format!("stash@{{{index}}}")
}

pub fn stash_pop(root: &Path, index: usize) -> Result<(), GitError> {
    let reference = stash_ref(index);
    process::git(root, &["stash", "pop", &reference]).map(|_| ())
}

pub fn stash_apply(root: &Path, index: usize) -> Result<(), GitError> {
    let reference = stash_ref(index);
    process::git(root, &["stash", "apply", &reference]).map(|_| ())
}

pub fn stash_drop(root: &Path, index: usize) -> Result<(), GitError> {
    let reference = stash_ref(index);
    process::git(root, &["stash", "drop", &reference]).map(|_| ())
}

/// The changed files of `stash@{index}`, untracked entries included.
pub fn stash_files(root: &Path, index: usize) -> Vec<Numstat> {
    let reference = stash_ref(index);
    let text = process::git(
        root,
        &[
            "stash",
            "show",
            "--numstat",
            "-z",
            "--include-untracked",
            &reference,
        ],
    )
    .unwrap_or_default();
    parse_numstat(&text)
}

fn stash_range_diff(
    root: &Path,
    left: &str,
    right: &str,
    path: &str,
    options: DiffOptions,
) -> DiffText {
    let mut args: Vec<String> = vec!["diff".into(), "--no-color".into(), "--no-ext-diff".into()];
    if options.ignore_whitespace {
        args.push("-w".into());
    }
    if let Some(flag) = context_flag(options.context) {
        args.push(flag);
    }
    args.push(left.into());
    args.push(right.into());
    args.push("--".into());
    args.push(path.into());
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    finish_capped(process::git_capped(root, &refs, DIFF_MAX_BYTES))
}

/// The diff of one file in `stash@{index}`. Tracked changes live in the stash
/// commit; `--include-untracked` puts them into a third parent, so a path
/// with no tracked diff falls back to that parent.
pub fn stash_diff(root: &Path, index: usize, path: &str, options: DiffOptions) -> DiffText {
    let reference = stash_ref(index);
    let base = format!("{reference}^1");
    let diff = stash_range_diff(root, &base, &reference, path, options);
    if !diff.text.trim().is_empty() {
        return diff;
    }
    let untracked = format!("{reference}^3");
    if process::succeeds(root, &["rev-parse", "--verify", "--quiet", &untracked]) {
        let from_untracked = stash_range_diff(root, &base, &untracked, path, options);
        if !from_untracked.text.trim().is_empty() {
            return from_untracked;
        }
    }
    diff
}

/// `git -c core.editor=true cherry-pick <commit>`: a conflicted pick exits
/// non-zero (the caller looks for `CHERRY_PICK_HEAD` and unmerged paths), a
/// clean one leaves a new commit.
pub fn cherry_pick(root: &Path, id: &str) -> Result<(), GitError> {
    process::git(root, &["-c", "core.editor=true", "cherry-pick", id]).map(|_| ())
}

pub fn cherry_pick_continue(root: &Path) -> Result<(), GitError> {
    process::git(
        root,
        &["-c", "core.editor=true", "cherry-pick", "--continue"],
    )
    .map(|_| ())
}

pub fn cherry_pick_abort(root: &Path) -> Result<(), GitError> {
    process::git(root, &["cherry-pick", "--abort"]).map(|_| ())
}

/// Undoes the last commit softly: HEAD moves back one, its changes stay
/// staged and in the work tree.
pub fn undo_last(root: &Path) -> Result<(), GitError> {
    process::git(root, &["reset", "--soft", "HEAD~1"]).map(|_| ())
}

/// `git reset --<mode> <commit>`; `mode` is one of `soft`, `mixed`, `hard`.
pub fn reset_to(root: &Path, id: &str, mode: &str) -> Result<(), GitError> {
    let flag = format!("--{mode}");
    process::git(root, &["reset", &flag, id]).map(|_| ())
}

/// Aborts a conflicted stash pop without touching the work tree: the stash
/// entry stays in the list.
pub fn stash_pop_abort(root: &Path) -> Result<(), GitError> {
    process::git(root, &["reset", "--merge"]).map(|_| ())
}

/// How long a single merge/rebase/preview step may take.
const OPERATION_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(60);

/// Resolves a local or remote branch name to its peeled commit id. Unsafe
/// names are refused before git sees them; an unknown branch is `None`.
pub fn resolve_branch(root: &Path, name: &str) -> Result<Option<String>, GitError> {
    check_branch_name(root, name)?;
    for prefix in ["refs/heads/", "refs/remotes/"] {
        let full = format!("{prefix}{name}");
        if !process::succeeds(root, &["show-ref", "--verify", "--quiet", &full]) {
            continue;
        }
        let spec = format!("{full}^{{commit}}");
        let text = process::git(root, &["rev-parse", "--verify", "--quiet", &spec])?;
        let id = text.trim();
        if !id.is_empty() {
            return Ok(Some(id.to_string()));
        }
    }
    Ok(None)
}

/// The paths that make the working tree dirty, untracked files included.
pub fn working_tree_changes(root: &Path) -> Vec<String> {
    let text = process::git(root, &["status", "--porcelain=v1", "-z"]).unwrap_or_default();
    let mut names = Vec::new();
    let mut entries = text.split('\0');
    while let Some(entry) = entries.next() {
        let bytes = entry.as_bytes();
        if bytes.len() < 4 {
            continue;
        }
        let status = &entry[..2];
        let path = &entry[3..];
        if !path.is_empty() {
            names.push(path.to_string());
        }
        // `-z` puts the source of a rename/copy in the next entry.
        if status.contains('R') || status.contains('C') {
            let _ = entries.next();
        }
    }
    names.sort();
    names.dedup();
    names
}

/// Resolves a git path marker the way `git rev-parse --git-path` does, so a
/// linked worktree or a separate git dir is read correctly.
fn marker_path(root: &Path, marker: &str) -> Option<PathBuf> {
    let dir = process::git(root, &["rev-parse", "--git-path", marker]).ok()?;
    let mut path = PathBuf::from(dir.trim());
    if path.is_relative() {
        path = root.join(path);
    }
    Some(path)
}

fn short_commit_id(id: &str) -> &str {
    id.get(..7).unwrap_or(id)
}

/// The branch named by a merge message (`Merge branch 'X'` …), if git wrote
/// one; a tag or anything else falls back to the commit id.
fn merge_branch_from_message(message: &str) -> Option<String> {
    for line in message.lines() {
        let line = line.trim();
        let Some(rest) = line
            .strip_prefix("Merge branch '")
            .or_else(|| line.strip_prefix("Merge remote-tracking branch '"))
        else {
            continue;
        };
        let Some(end) = rest.find('\'') else {
            continue;
        };
        return Some(rest[..end].to_string());
    }
    None
}

/// The open merge or rebase, read from git's own markers; `None` otherwise.
pub fn operation_state(root: &Path) -> Option<OperationState> {
    let conflicts = unmerged_file_list(root);
    let can_continue = conflicts.is_empty();
    if let Some(merge_head) = marker_path(root, "MERGE_HEAD") {
        if merge_head.exists() {
            let message = merge_head
                .parent()
                .and_then(|dir| std::fs::read_to_string(dir.join("MERGE_MSG")).ok())
                .unwrap_or_default();
            let source = merge_branch_from_message(&message).or_else(|| {
                let id = std::fs::read_to_string(&merge_head).ok()?;
                let id = id.trim();
                (!id.is_empty()).then(|| short_commit_id(id).to_string())
            });
            return Some(OperationState {
                kind: "merge".to_string(),
                source,
                conflicts,
                can_continue,
            });
        }
    }
    for marker in ["rebase-merge", "rebase-apply"] {
        if let Some(dir) = marker_path(root, marker) {
            if dir.exists() {
                let source = std::fs::read_to_string(dir.join("onto"))
                    .ok()
                    .map(|text| text.trim().to_string())
                    .filter(|text| !text.is_empty())
                    .map(|text| short_commit_id(&text).to_string());
                return Some(OperationState {
                    kind: "rebase".to_string(),
                    source,
                    conflicts,
                    can_continue,
                });
            }
        }
    }
    None
}

/// What `git bisect` is doing, read from git's own markers plus the last
/// output the session parsed (`steps_left`, its `roughly N steps`). The same
/// after a restart and for a bisect started in a terminal: no session flag.
///
/// Git's real files (verified against git 2.47): while it asks, `BISECT_START`
/// (the branch, or the commit id on a detached HEAD), `BISECT_LOG` and
/// `BISECT_NAMES`/`BISECT_TERMS` exist. When git settles on the culprit,
/// `BISECT_LOG` gains a final `# first bad commit: [<id>] <subject>` note and
/// the markers **stay** — HEAD is detached at the last tested commit and
/// `git bisect reset` is required. Only `git bisect reset` removes them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BisectState {
    /// The branch (or detached commit id) from `BISECT_START`: where reset goes.
    pub original: Option<String>,
    /// True while git still asks for tests: `BISECT_START` exists and
    /// `BISECT_LOG` has no `# first bad commit:` note yet.
    pub running: bool,
    /// The `roughly N steps` of the last bisect command the session ran;
    /// `None` after a restart (git does not store it) or when git never said.
    pub steps_left: Option<u32>,
    /// The commit checked out now: HEAD's id, short id and subject.
    pub current: Option<BisectCommit>,
    /// The culprit once git settled, from the last `# first bad commit:` note
    /// of `BISECT_LOG`; `None` while the bisect still asks.
    pub first_bad: Option<BisectCommit>,
}

/// Reads the content of `BISECT_START`: the original branch (or, when the
/// bisect started on a detached HEAD, its commit id), trimmed; `None` when the
/// file is missing or empty.
fn bisect_original(root: &Path) -> Option<String> {
    let path = marker_path(root, "BISECT_START")?;
    let text = std::fs::read_to_string(path).ok()?;
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// HEAD as a bisect names it: full id, short id and subject.
fn head_bisect_commit(root: &Path) -> Option<BisectCommit> {
    let id = head_commit(root)?;
    let summary = process::git(root, &["log", "-1", "--format=%s", "HEAD"])
        .unwrap_or_default()
        .trim()
        .to_string();
    Some(BisectCommit {
        short_id: short_commit_id(&id).to_string(),
        id,
        summary,
    })
}

/// `git bisect` state from git's markers, with `steps_left` from the parsed
/// output of the session's last bisect command (or its `first_bad` when that
/// output already settled the bisect). `None` when no bisect markers exist.
///
/// The markers stay after git settles (until `git bisect reset`), so the state
/// has `running: false` and `first_bad: Some` then. After a restart `output`
/// is `None`: `steps_left` is `None` and `first_bad` still comes from
/// `BISECT_LOG`, so a settled bisect is shown correctly.
pub fn bisect_state(root: &Path, output: Option<&BisectOutput>) -> Option<BisectState> {
    let log_path = marker_path(root, "BISECT_LOG")?;
    let log = std::fs::read_to_string(&log_path).unwrap_or_default();
    let start = marker_path(root, "BISECT_START");
    let has_start = start.as_ref().is_some_and(|path| path.exists());
    if !has_start && log.trim().is_empty() {
        return None;
    }
    // Git keeps BISECT_START (and the detached HEAD) after it settles; the
    // `# first bad commit:` note in BISECT_LOG is what says it is over, and
    // a reset removes all markers. No marker and no log is no bisect at all.
    let first_bad = parse_log_first_bad(&log)
        .or_else(|| output.and_then(|output| output.first_bad.clone()))
        .map(|commit| {
            // Some git versions leave the subject out of the log note; the
            // verdict line also has no subject. Fill it from the commit itself.
            if commit.summary.is_empty() {
                let summary = process::git(root, &["log", "-1", "--format=%s", &commit.id])
                    .unwrap_or_default();
                BisectCommit {
                    summary: summary.trim().to_string(),
                    ..commit
                }
            } else {
                commit
            }
        });
    let running = first_bad.is_none();
    let steps_left = if running {
        output.and_then(|output| output.steps_left)
    } else {
        None
    };
    Some(BisectState {
        original: bisect_original(root),
        running,
        steps_left,
        current: head_bisect_commit(root),
        first_bad,
    })
}

fn preview_commit_list(root: &Path, range: &str) -> Vec<PreviewCommit> {
    let text = process::git(
        root,
        &["log", "--no-color", "--format=%H%x1f%h%x1f%s", range],
    )
    .unwrap_or_default();
    text.lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, '\x1f');
            let id = parts.next()?.to_string();
            let short_id = parts.next()?.to_string();
            let summary = parts.next().unwrap_or_default().to_string();
            (!id.is_empty()).then_some(PreviewCommit {
                id,
                short_id,
                summary,
            })
        })
        .collect()
}

fn run_operation(root: &Path, args: &[&str]) -> Result<String, GitError> {
    let output = process::run_timeout(Some(root), args, &[], OPERATION_TIMEOUT)?;
    let said = combined_output(&output);
    if output.status.success() {
        Ok(said)
    } else {
        Err(GitError::remote(args.join(" "), said))
    }
}

/// Previews a merge or rebase in a temporary detached worktree and removes
/// it again — also when git fails or times out. The real worktree is never
/// touched.
pub fn branch_preview(root: &Path, kind: &str, source: &str) -> Result<Preview, GitError> {
    if kind != "merge" && kind != "rebase" {
        return Err(GitError::invalid_state(format!(
            "unknown preview kind `{kind}`"
        )));
    }
    let head = process::git(root, &["rev-parse", "--verify", "HEAD^{commit}"])
        .map_err(|_| GitError::invalid_state("no commit yet"))?
        .trim()
        .to_string();
    let source_id = resolve_branch(root, source)?.ok_or_else(|| GitError::not_found(source))?;
    let tmp = std::env::temp_dir().join(format!(
        "commitsmith-preview-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos())
    ));
    let tmp_text = tmp.to_string_lossy().into_owned();
    // Whatever happens after this point — timeout, spawn error, conflict — the
    // temp worktree and its registration are removed before returning.
    let outcome = match process::run_timeout(
        Some(root),
        &["worktree", "add", "--detach", &tmp_text, &head],
        &[],
        OPERATION_TIMEOUT,
    ) {
        Ok(added) if added.status.success() => preview_in(&tmp, kind, &head, &source_id),
        Ok(added) => {
            let said = combined_output(&added);
            Err(GitError::invalid_state(format!(
                "cannot create a preview worktree: {said}"
            )))
        }
        Err(error) => Err(error),
    };
    // Cleanup always runs, whatever the preview did.
    let removed = process::run_timeout(
        Some(root),
        &["worktree", "remove", "--force", &tmp_text],
        &[],
        std::time::Duration::from_secs(30),
    );
    let removed_ok = matches!(&removed, Ok(output) if output.status.success());
    if !removed_ok {
        let _ = process::run(Some(root), &["worktree", "prune"], &[]);
    }
    if tmp.exists() {
        let _ = std::fs::remove_dir_all(&tmp);
        let _ = process::run(Some(root), &["worktree", "prune"], &[]);
    }
    let (commits, conflicts) = outcome?;
    let fast_forward = is_ancestor(root, &head, &source_id);
    let can_execute = conflicts.is_empty();
    Ok(Preview {
        kind: kind.to_string(),
        source: source.to_string(),
        head,
        source_id,
        commits,
        fast_forward,
        conflicts,
        can_execute,
    })
}

/// Runs the preview inside `tmp`; answers the commits the action would
/// bring in and the paths that conflict.
fn preview_in(
    tmp: &Path,
    kind: &str,
    head: &str,
    source_id: &str,
) -> Result<(Vec<PreviewCommit>, Vec<String>), GitError> {
    // Read the commit list before running: a fast-forward moves HEAD, and a
    // rebase rewrites it, so the range must name the original ids.
    let range = if kind == "merge" {
        format!("{head}..{source_id}")
    } else {
        format!("{source_id}..{head}")
    };
    let commits = preview_commit_list(tmp, &range);
    let args: &[&str] = if kind == "merge" {
        &["-c", "core.editor=true", "merge", "--no-commit", source_id]
    } else {
        &[
            "-c",
            "core.editor=true",
            "-c",
            "sequence.editor=true",
            "rebase",
            source_id,
        ]
    };
    let output = process::run_timeout(Some(tmp), args, &[], OPERATION_TIMEOUT)?;
    let conflicts = unmerged_file_list(tmp);
    if !output.status.success() && conflicts.is_empty() {
        let said = combined_output(&output);
        return Err(GitError::invalid_state(format!(
            "{kind} preview failed: {said}"
        )));
    }
    Ok((commits, conflicts))
}

/// Runs `git merge --no-edit <source_id>`. A conflict exits non-zero; the
/// caller checks git's markers and unmerged paths, not this error.
pub fn merge_branch(root: &Path, source_id: &str) -> Result<String, GitError> {
    run_operation(
        root,
        &["-c", "core.editor=true", "merge", "--no-edit", source_id],
    )
}

/// One instruction the interactive rebase UI sends for a commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RebaseInstruction {
    pub id: String,
    /// `pick`, `reword`, `squash` or `drop`.
    pub action: String,
    /// New message for reword (required) and squash (optional).
    pub message: Option<String>,
}

fn shell_quote(path: &str) -> String {
    format!("'{}'", path.replace('\'', "'\\''"))
}

/// Commits from `onto` to HEAD in the order an interactive rebase todo lists
/// them (oldest first).
pub fn commits_to_rebase(root: &Path, onto: &str) -> Vec<PastCommit> {
    let range = format!("{onto}..HEAD");
    let text = process::git(
        root,
        &[
            "log",
            "--reverse",
            "--no-color",
            "--no-show-signature",
            "--date=short",
            "--format=%H%x1f%h%x1f%an%x1f%ad%x1f%s%x1f%P%x1f%D%x1f%b%x1e",
            &range,
        ],
    )
    .unwrap_or_default();
    parse_log(&text)
}

/// Starts an interactive rebase onto `onto` with a generated todo. Rewords and
/// squashes use `exec git commit --amend -F <file>` so no editor is needed;
/// conflicts leave the usual rebase markers for the existing continue/abort
/// surface.
pub fn interactive_rebase(
    root: &Path,
    onto: &str,
    steps: &[RebaseInstruction],
) -> Result<String, GitError> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let dir =
        std::env::temp_dir().join(format!("commitsmith-rebase-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&dir)
        .map_err(|error| GitError::io(format!("creating {}", dir.display()), error))?;
    let mut todo = String::new();
    for (index, step) in steps.iter().enumerate() {
        match step.action.as_str() {
            "drop" => todo.push_str(&format!("drop {}\n", step.id)),
            "pick" => todo.push_str(&format!("pick {}\n", step.id)),
            "reword" => {
                todo.push_str(&format!("pick {}\n", step.id));
                if let Some(message) = step.message.as_deref() {
                    let file = dir.join(format!("msg-{index}.txt"));
                    std::fs::write(&file, message).map_err(|error| {
                        GitError::io(format!("writing {}", file.display()), error)
                    })?;
                    todo.push_str(&format!(
                        "exec git commit --amend -F {} --cleanup=strip\n",
                        shell_quote(&file.to_string_lossy())
                    ));
                }
            }
            "squash" => {
                todo.push_str(&format!("fixup {}\n", step.id));
                if let Some(message) = step.message.as_deref() {
                    if !message.trim().is_empty() {
                        let file = dir.join(format!("msg-{index}.txt"));
                        std::fs::write(&file, message).map_err(|error| {
                            GitError::io(format!("writing {}", file.display()), error)
                        })?;
                        todo.push_str(&format!(
                            "exec git commit --amend -F {} --cleanup=strip\n",
                            shell_quote(&file.to_string_lossy())
                        ));
                    }
                }
            }
            other => {
                return Err(GitError::invalid_state(format!(
                    "unknown rebase action `{other}`"
                )));
            }
        }
    }
    let todo_path = dir.join("todo");
    std::fs::write(&todo_path, todo)
        .map_err(|error| GitError::io(format!("writing {}", todo_path.display()), error))?;
    let seq_env = format!("cp {}", shell_quote(&todo_path.to_string_lossy()));
    let outcome = process::run_timeout(
        Some(root),
        &["rebase", "-i", onto],
        &[
            ("GIT_SEQUENCE_EDITOR", seq_env.as_str()),
            ("GIT_EDITOR", "true"),
        ],
        OPERATION_TIMEOUT,
    );
    let result = match outcome {
        Ok(output) => {
            let said = combined_output(&output);
            if output.status.success() {
                Ok(said)
            } else {
                Err(GitError::remote("rebase -i", said))
            }
        }
        Err(error) => Err(error),
    };
    let _ = std::fs::remove_dir_all(&dir);
    result
}

/// Runs `git rebase <source_id>`, rewriting HEAD onto it.
pub fn rebase_branch(root: &Path, source_id: &str) -> Result<String, GitError> {
    run_operation(
        root,
        &[
            "-c",
            "core.editor=true",
            "-c",
            "sequence.editor=true",
            "rebase",
            source_id,
        ],
    )
}

/// Continues the open merge or rebase; refuses while paths are unmerged.
pub fn operation_continue(root: &Path) -> Result<String, GitError> {
    let state = operation_state(root)
        .ok_or_else(|| GitError::invalid_state("no merge or rebase running"))?;
    if !state.conflicts.is_empty() {
        return Err(GitError::invalid_state(
            "resolve and stage all conflicts first",
        ));
    }
    match state.kind.as_str() {
        "merge" => run_operation(root, &["-c", "core.editor=true", "merge", "--continue"]),
        "rebase" => run_operation(
            root,
            &[
                "-c",
                "core.editor=true",
                "-c",
                "sequence.editor=true",
                "rebase",
                "--continue",
            ],
        ),
        other => Err(GitError::invalid_state(format!(
            "cannot continue a {other}"
        ))),
    }
}

/// Aborts the open merge or rebase.
pub fn operation_abort(root: &Path) -> Result<String, GitError> {
    let state = operation_state(root)
        .ok_or_else(|| GitError::invalid_state("no merge or rebase running"))?;
    match state.kind.as_str() {
        "merge" => run_operation(root, &["merge", "--abort"]),
        "rebase" => run_operation(root, &["rebase", "--abort"]),
        other => Err(GitError::invalid_state(format!("cannot abort a {other}"))),
    }
}

/// Every local and remote branch, with how far the tracked ones are from their
/// upstream; one `for-each-ref` answers both.
pub fn branches(root: &Path) -> BranchOverview {
    let text = process::git(
        root,
        &[
            "for-each-ref",
            "--format=%(refname)%00%(refname:short)%00%(HEAD)%00%(upstream:short)%00%(upstream:track)",
            "refs/heads",
            "refs/remotes",
        ],
    )
    .unwrap_or_default();
    parse_branch_overview(&text)
}

/// What `git status` reports, as the files list shows it, with the line
/// statistics from `git diff HEAD --numstat` (untracked files: their lines are
/// counted, binary ones stay 0/0).
pub fn changes(root: &Path) -> Vec<ChangedFile> {
    let text = process::git(
        root,
        &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
    )
    .unwrap_or_default();
    let mut files = parse_status(&text);
    let stats = numstat(root);
    for file in &mut files {
        if file.worktree == Some(FileState::Untracked) && file.index.is_none() {
            let (add, del) = untracked_stats(root, &file.path);
            file.add = add;
            file.del = del;
        } else {
            // A staged rename can show up as two numstat rows (new path and
            // old path); both belong to this one file.
            let origin = file.origin.as_deref();
            let (mut add, mut del) = (0, 0);
            for stat in &stats {
                let belongs = stat.path == file.path
                    || stat.origin.as_deref() == Some(file.path.as_str())
                    || origin.is_some_and(|origin| stat.path == origin);
                if belongs {
                    add += stat.add;
                    del += stat.del;
                }
            }
            file.add = add;
            file.del = del;
        }
    }
    files
}

/// Lines of an untracked file, read in chunks; a NUL byte means binary (0/0)
/// and stops the read. Constant memory, whatever the file size.
fn untracked_stats(root: &Path, path: &str) -> (u32, u32) {
    use std::io::Read;

    let Ok(file) = std::fs::File::open(root.join(path)) else {
        return (0, 0);
    };
    let mut reader = std::io::BufReader::new(file);
    let mut buffer = [0u8; 64 * 1024];
    let mut lines: u32 = 0;
    let mut last = 0u8;
    let mut any = false;
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => {
                let chunk = &buffer[..read];
                if chunk.contains(&0) {
                    return (0, 0);
                }
                lines = lines.saturating_add(chunk.iter().filter(|&&b| b == b'\n').count() as u32);
                last = chunk[read - 1];
                any = true;
            }
            Err(_) => return (0, 0),
        }
    }
    if any && last != b'\n' {
        lines = lines.saturating_add(1);
    }
    (lines, 0)
}

/// How a diff is read: more context lines and whether whitespace changes count.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DiffOptions {
    /// `-U<n>`; `None` is git's default of three lines.
    pub context: Option<u32>,
    /// `-w`: ignore all whitespace.
    pub ignore_whitespace: bool,
}

/// A diff as read, with the flag that says the text was cut.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiffText {
    pub text: String,
    pub truncated: bool,
}

/// The diff is cut above these limits and marked `truncated`.
pub const DIFF_MAX_BYTES: usize = 512 * 1024;
pub const DIFF_MAX_LINES: usize = 20_000;
/// More context than this is clamped, whatever the client asks for.
pub const MAX_CONTEXT: u32 = 100_000;

/// The diff of one file, staged or unstaged; empty when git has nothing to say.
pub fn diff_for(root: &Path, path: &str, staged: bool) -> String {
    let args = diff_args(path, staged, DiffOptions::default());
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    process::git(root, &refs).unwrap_or_default()
}

/// The same diff with options, cut at [`DIFF_MAX_BYTES`] / [`DIFF_MAX_LINES`].
/// git's stdout is capped while reading; the child is killed past the limit.
pub fn diff_limited(root: &Path, path: &str, staged: bool, options: DiffOptions) -> DiffText {
    let args = diff_args(path, staged, options);
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    finish_capped(process::git_capped(root, &refs, DIFF_MAX_BYTES))
}

fn finish_capped(result: Result<(String, bool), crate::domain::errors::GitError>) -> DiffText {
    match result {
        Ok((text, capped)) => {
            let mut diff = truncate_diff(&text);
            diff.truncated |= capped;
            diff
        }
        Err(_) => DiffText::default(),
    }
}

fn context_flag(context: Option<u32>) -> Option<String> {
    context.map(|lines| format!("-U{}", lines.min(MAX_CONTEXT)))
}

fn diff_args(path: &str, staged: bool, options: DiffOptions) -> Vec<String> {
    let mut args: Vec<String> = vec!["diff".into(), "--no-color".into(), "--no-ext-diff".into()];
    if staged {
        args.push("--cached".into());
    }
    if options.ignore_whitespace {
        args.push("-w".into());
    }
    if let Some(flag) = context_flag(options.context) {
        args.push(flag);
    }
    args.push("--".into());
    args.push(path.to_string());
    args
}

/// The untracked file as a new-file diff: every line added, binary files say so.
/// Only the first [`DIFF_MAX_BYTES`] of the file are read; more marks it cut.
pub fn untracked_diff(root: &Path, path: &str) -> DiffText {
    use std::io::Read;

    let Ok(file) = std::fs::File::open(root.join(path)) else {
        return DiffText::default();
    };
    let mut bytes = Vec::new();
    if std::io::BufReader::new(file)
        .take(DIFF_MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .is_err()
    {
        return DiffText::default();
    }
    let capped = bytes.len() > DIFF_MAX_BYTES;
    if capped {
        bytes.truncate(DIFF_MAX_BYTES);
        if let Some(cut) = bytes.iter().rposition(|&b| b == b'\n') {
            bytes.truncate(cut + 1);
        }
    }
    if bytes.contains(&0) {
        return DiffText {
            text: format!(
                "diff --git a/{path} b/{path}\nBinary files a/{path} and b/{path} differ\n"
            ),
            truncated: false,
        };
    }
    let content = String::from_utf8_lossy(&bytes);
    if content.is_empty() {
        return DiffText {
            text: String::new(),
            truncated: capped,
        };
    }
    let lines: Vec<&str> = content.lines().collect();
    let mut text = format!(
        "diff --git a/{path} b/{path}\nnew file mode 100644\n--- /dev/null\n+++ b/{path}\n@@ -0,0 +1,{} @@\n",
        lines.len()
    );
    for line in &lines {
        text.push('+');
        text.push_str(line);
        text.push('\n');
    }
    if !content.ends_with('\n') && !capped {
        text.push_str("\\ No newline at end of file\n");
    }
    let mut diff = truncate_diff(&text);
    diff.truncated |= capped;
    diff
}

/// Cuts `text` at the line and byte limits; pure, so the rule is testable.
pub fn truncate_diff(text: &str) -> DiffText {
    let mut truncated = false;
    let mut body = text.to_string();
    let count = body.lines().count();
    if count > DIFF_MAX_LINES {
        let kept: Vec<&str> = body.lines().take(DIFF_MAX_LINES).collect();
        body = format!("{}\n", kept.join("\n"));
        truncated = true;
    }
    if body.len() > DIFF_MAX_BYTES {
        let mut cut = DIFF_MAX_BYTES;
        while cut > 0 && !body.is_char_boundary(cut) {
            cut -= 1;
        }
        body.truncate(cut);
        truncated = true;
    }
    DiffText {
        text: body,
        truncated,
    }
}

/// One `--numstat` row: path, the path a rename came from, and the counts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Numstat {
    pub path: String,
    pub origin: Option<String>,
    pub add: u32,
    pub del: u32,
}

/// `git diff HEAD --numstat -z`: line counts of the work tree against HEAD.
pub fn numstat(root: &Path) -> Vec<Numstat> {
    if !has_head(root) {
        return Vec::new();
    }
    let text = process::git(root, &["diff", "HEAD", "--numstat", "-z"]).unwrap_or_default();
    parse_numstat(&text)
}

/// Splits NUL-separated numstat records; a rename is `add\tdel\t\0alt\0neu\0`.
pub fn parse_numstat(text: &str) -> Vec<Numstat> {
    let mut out = Vec::new();
    let mut records = text.split('\0').peekable();
    while let Some(record) = records.next() {
        if record.is_empty() {
            continue;
        }
        let mut parts = record.splitn(3, '\t');
        let (Some(add), Some(del), Some(path)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        let add = add.parse().unwrap_or(0);
        let del = del.parse().unwrap_or(0);
        if path.is_empty() {
            let origin = records.next().unwrap_or_default().to_string();
            let path = records.next().unwrap_or_default().to_string();
            out.push(Numstat {
                path,
                origin: Some(origin),
                add,
                del,
            });
        } else {
            out.push(Numstat {
                path: path.to_string(),
                origin: None,
                add,
                del,
            });
        }
    }
    out
}

/// The files of one commit with counts; merges count against their first
/// parent (`--first-parent`), a root commit adds the whole tree.
pub fn commit_files(root: &Path, id: &str, merge: bool) -> Vec<Numstat> {
    let mut args: Vec<&str> = vec!["show", "--numstat", "-z", "--format="];
    if merge {
        args.push("--first-parent");
    }
    args.push(id);
    let text = process::git(root, &args).unwrap_or_default();
    parse_numstat(&text)
}

/// The diff of one file in commit `id`. A merge commit has no single diff —
/// like `git` itself (`--cc`) it answers the combined marker, which the view
/// reads as "merge commit — no diff".
pub fn commit_diff(
    root: &Path,
    id: &str,
    path: &str,
    merge: bool,
    options: DiffOptions,
) -> DiffText {
    if merge {
        return DiffText {
            text: format!("diff --cc {path}\n"),
            truncated: false,
        };
    }
    let mut args: Vec<String> = vec![
        "show".into(),
        "--no-color".into(),
        "--no-ext-diff".into(),
        "--format=".into(),
    ];
    if options.ignore_whitespace {
        args.push("-w".into());
    }
    if let Some(flag) = context_flag(options.context) {
        args.push(flag);
    }
    args.push(id.to_string());
    args.push("--".into());
    args.push(path.to_string());
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    finish_capped(process::git_capped(root, &refs, DIFF_MAX_BYTES))
}

/// Files changed between two commits with line counts.
pub fn compare_files(root: &Path, base: &str, target: &str) -> Vec<Numstat> {
    let text =
        process::git(root, &["diff", "--numstat", "-z", base, target, "--"]).unwrap_or_default();
    parse_numstat(&text)
}

/// The diff of one path between two commits.
pub fn compare_diff(
    root: &Path,
    base: &str,
    target: &str,
    path: &str,
    options: DiffOptions,
) -> DiffText {
    let mut args: Vec<String> = vec!["diff".into(), "--no-color".into(), "--no-ext-diff".into()];
    if options.ignore_whitespace {
        args.push("-w".into());
    }
    if let Some(flag) = context_flag(options.context) {
        args.push(flag);
    }
    args.push(base.into());
    args.push(target.into());
    args.push("--".into());
    args.push(path.into());
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    finish_capped(process::git_capped(root, &refs, DIFF_MAX_BYTES))
}

/// Stage selected lines (or a whole hunk) of an unstaged diff, or unstage
/// selected lines of the index diff. `lines` holds indexes inside the hunk as
/// the UI parser numbers them; empty selects every changed line of the hunk.
pub fn apply_selection(
    root: &Path,
    path: &str,
    unstage: bool,
    hunk: usize,
    lines: &[usize],
    context: Option<u32>,
) -> Result<(), GitError> {
    let mut args: Vec<String> = vec!["diff".into(), "--no-color".into(), "--no-ext-diff".into()];
    if unstage {
        args.push("--cached".into());
    }
    if let Some(flag) = context_flag(context) {
        args.push(flag);
    }
    args.push("--".into());
    args.push(path.to_string());
    let forward_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let patch = if unstage {
        // The UI shows the forward index diff; map its selected lines onto the
        // reverse diff (index as the old side) before building the patch.
        let mut reverse = args.clone();
        let cached_at = reverse
            .iter()
            .position(|arg| arg == "--cached")
            .expect("cached present");
        reverse.insert(cached_at + 1, "-R".into());
        let reverse_refs: Vec<&str> = reverse.iter().map(String::as_str).collect();
        let forward_diff = process::git(root, &forward_refs)?;
        let reverse_diff = process::git(root, &reverse_refs)?;
        let mapped = reverse_selection(&forward_diff, &reverse_diff, hunk, lines)
            .map_err(|error| GitError::invalid_state(error.to_string()))?;
        selection_patch(&reverse_diff, hunk, &mapped)
            .map_err(|error| GitError::invalid_state(error.to_string()))?
    } else {
        let diff = process::git(root, &forward_refs)?;
        selection_patch(&diff, hunk, lines)
            .map_err(|error| GitError::invalid_state(error.to_string()))?
    };
    process::git_with_input(
        root,
        &["apply", "--cached", "--whitespace=nowarn", "-"],
        patch.as_bytes(),
    )?;
    Ok(())
}

/// Checks out `name`; a remote row is handed over by its short name, so git
/// creates the tracking branch itself.
pub fn checkout(root: &Path, name: &str) -> Result<(), GitError> {
    process::git(root, &["checkout", name]).map(|_| ())
}

/// Creates `name` at `HEAD` and switches to it.
///
/// The name passes the same safety check as every branch handed to git: no
/// leading dash, no whitespace or control characters, no `..`, and a valid ref.
pub fn create_branch(root: &Path, name: &str) -> Result<(), GitError> {
    check_branch_name(root, name)?;
    if process::succeeds(
        root,
        &[
            "show-ref",
            "--verify",
            "--quiet",
            &format!("refs/heads/{name}"),
        ],
    ) {
        return Err(GitError::invalid_state(format!(
            "branch `{name}` already exists"
        )));
    }
    process::git(root, &["checkout", "-b", name]).map(|_| ())
}

/// True when the repository has a commit to reset to.
pub fn has_head(root: &Path) -> bool {
    process::succeeds(root, &["rev-parse", "--verify", "--quiet", "HEAD"])
}

/// True when `path` is a relative path a discard may touch: non-empty, not
/// absolute, no `..` and no `.` or root components. Paths come from
/// `git status`, so a valid one is always a run of plain names.
pub fn safe_change_path(path: &str) -> bool {
    use std::path::Component;

    if path.is_empty() || path.ends_with('/') || path.ends_with('\\') {
        return false;
    }
    let mut any = false;
    for component in Path::new(path).components() {
        if !matches!(component, Component::Normal(_)) {
            return false;
        }
        any = true;
    }
    any
}

/// Discards the work-tree change of one file from the status list.
///
/// Untracked files are removed without recursion: a symlink removes only the
/// link and a directory is not a file, so `remove_file` refuses it. Tracked
/// files are restored from the index (`git restore --`) so whatever is staged
/// stays staged; the origin of a rename is never passed. Returns `false` when
/// there is nothing in the work tree to discard (an index-only change).
pub fn discard(root: &Path, file: &ChangedFile) -> Result<bool, GitError> {
    if !safe_change_path(&file.path) {
        return Err(GitError::invalid_state(format!(
            "unsafe path `{}`",
            file.path
        )));
    }
    if file.worktree.is_none() {
        return Ok(false);
    }
    if file.index.is_none() && file.worktree == Some(FileState::Untracked) {
        std::fs::remove_file(root.join(&file.path))
            .map_err(|error| GitError::io(format!("removing {}", file.path), error))?;
        return Ok(true);
    }
    process::git(root, &["--literal-pathspecs", "restore", "--", &file.path])?;
    Ok(true)
}

/// Stages the given paths (`add -A`: both sides of a move, deletions too).
pub fn stage(root: &Path, paths: &[String]) -> Result<(), GitError> {
    let mut args = vec!["--literal-pathspecs", "add", "-A", "--"];
    args.extend(paths.iter().map(String::as_str));
    process::git(root, &args).map(|_| ())
}

/// Takes the given paths out of the index again.
///
/// `reset --` puts the index back to HEAD and also handles a staged deletion,
/// which `restore --staged` refuses; a repository without HEAD has nothing to
/// reset to (`restore --staged` fails with "could not resolve HEAD" there), so
/// `rm --cached` takes the path out of the index.
pub fn unstage(root: &Path, paths: &[String]) -> Result<(), GitError> {
    let mut args: Vec<&str> = if has_head(root) {
        vec!["--literal-pathspecs", "reset", "-q"]
    } else {
        vec!["--literal-pathspecs", "rm", "--cached", "-r", "-q"]
    };
    args.push("--");
    args.extend(paths.iter().map(String::as_str));
    process::git(root, &args).map(|_| ())
}

/// Reads one index side as a browser view: binary or over the limit yields the
/// matching view instead of a second error path, so callers can tell an
/// absent side from an unreadable one.
pub fn blob_view(root: &Path, sha: &str, limit: usize) -> Option<ContentView> {
    let args = ["cat-file", "blob", sha];
    let (bytes, capped) = process::git_capped(root, &args, limit).ok()?;
    let mut view = classify_content(bytes.as_bytes(), limit);
    if capped {
        view = ContentView::TooLarge;
    }
    Some(view)
}

/// Reads a single git config value (`user.name`, …) or `None` when it is
/// unset, missing or too long. Same one-call rule as every other git access.
pub fn config_string(root: &Path, key: &str, limit: usize) -> Option<String> {
    let args = ["config", "--get", key];
    let (value, capped) = process::git_capped(root, &args, limit).ok()?;
    if capped {
        return None;
    }
    let value = value.trim();
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

/// The last `limit` commits of `HEAD`, newest first; empty without a `HEAD`.
pub fn recent_commits(root: &Path, limit: usize) -> Vec<PastCommit> {
    if limit == 0 {
        return Vec::new();
    }
    log(root, &[], Some(limit))
}

/// One `git log` call; `range` holds the revision arguments (empty = `HEAD`),
/// `limit` the `-n` cap (`None` reads the whole window).
fn log(root: &Path, range: &[&str], limit: Option<usize>) -> Vec<PastCommit> {
    let count = limit.map(|limit| limit.to_string());
    let mut args: Vec<&str> = vec!["log", "--no-color", "--no-show-signature", "--date=short"];
    if let Some(count) = &count {
        args.push("-n");
        args.push(count.as_str());
    }
    args.push("--format=%H%x1f%h%x1f%an%x1f%ad%x1f%s%x1f%P%x1f%D%x1f%b%x1e");
    args.extend_from_slice(range);
    let text = process::git(root, &args).unwrap_or_default();
    parse_log(&text)
}

/// A cheap snapshot of what the working tree and branches look like: HEAD id,
/// porcelain status and all branch heads. `Session::reload` compares it to
/// decide whether anything changed outside the app.
pub fn fingerprint(root: &Path) -> String {
    let head = process::git(root, &["rev-parse", "HEAD"]).unwrap_or_default();
    // HEAD id alone misses a checkout between two branches at the same commit.
    let head_ref = process::git(root, &["symbolic-ref", "--quiet", "--short", "HEAD"])
        .unwrap_or_else(|_| "detached".to_string());
    let status = process::git(root, &["status", "--porcelain=v1"]).unwrap_or_default();
    // All refs: branch heads (also for other branches), tags and remote refs,
    // because the snapshot renders the branch list, plan and ahead/behind.
    let refs = process::git(
        root,
        &["for-each-ref", "--format=%(refname) %(objectname)", "refs"],
    )
    .unwrap_or_default();
    // Porcelain status does not change when an already modified file is edited
    // again. Its size and modification time do, so a content change is seen.
    // `-z` keeps paths raw (no quoting of umlauts/quotes).
    let mut names: Vec<String> = Vec::new();
    let listings: [&[&str]; 3] = [
        &["diff", "--name-only", "-z"],
        &["diff", "--cached", "--name-only", "-z"],
        &["ls-files", "--others", "--exclude-standard", "-z"],
    ];
    for args in listings {
        let listing = process::git(root, args).unwrap_or_default();
        for name in listing
            .split('\0')
            .map(str::trim)
            .filter(|name| !name.is_empty())
        {
            names.push(name.to_string());
        }
    }
    names.sort();
    names.dedup();
    let mut files = String::new();
    for name in names {
        if let Ok(meta) = std::fs::metadata(root.join(&name)) {
            let modified = meta
                .modified()
                .ok()
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |elapsed| elapsed.as_nanos());
            files.push_str(&format!("{name}:{}:{modified}\n", meta.len()));
        }
    }
    format!("{head}\n{head_ref}\n{status}\n{refs}\n{files}")
}

/// Every tag, sorted by name — the semver order is `ReleasePlan::latest_tag`'s
/// job, not git's.
pub fn tags(root: &Path) -> Vec<String> {
    let text = process::git(root, &["tag", "--list"]).unwrap_or_default();
    let mut tags: Vec<String> = text
        .lines()
        .map(|line| line.trim().to_string())
        .filter(|tag| !tag.is_empty())
        .collect();
    tags.sort();
    tags
}

/// Creates an annotated tag on HEAD. A duplicate tag is refused by git and
/// comes back as `GitError::NonZeroExit`; callers check `tags` first for a
/// friendly conflict.
pub fn create_tag(root: &Path, name: &str, message: &str) -> Result<(), GitError> {
    process::git(root, &["tag", "-a", name, "-m", message]).map(|_| ())
}

/// What the repository's default branch is for automatic tags.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DefaultBranch {
    /// No remote configured: every branch may carry an automatic tag.
    Any,
    /// A default branch was determined; only it may carry an automatic tag.
    Named(String),
    /// A remote exists but the default cannot be determined: auto-tagging is
    /// refused rather than guessed.
    Unknown,
}

/// Determines the default branch for automatic tags: no remote means `Any`;
/// otherwise `origin/HEAD`, else a local `main`, else a remote `main`, else
/// the only local branch, else `Unknown`.
pub fn default_branch(root: &Path) -> DefaultBranch {
    let remotes = process::git(root, &["remote"]).unwrap_or_default();
    if remotes.trim().is_empty() {
        return DefaultBranch::Any;
    }
    if let Ok(head) = process::git(
        root,
        &[
            "symbolic-ref",
            "--quiet",
            "--short",
            "refs/remotes/origin/HEAD",
        ],
    ) {
        let head = head.trim();
        if let Some(name) = head.strip_prefix("origin/").filter(|name| !name.is_empty()) {
            return DefaultBranch::Named(name.to_string());
        }
    }
    let local = process::git(
        root,
        &["for-each-ref", "--format=%(refname:short)", "refs/heads"],
    )
    .unwrap_or_default();
    let names: Vec<&str> = local
        .lines()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .collect();
    if names.contains(&"main") {
        return DefaultBranch::Named("main".to_string());
    }
    if process::succeeds(
        root,
        &[
            "show-ref",
            "--verify",
            "--quiet",
            "refs/remotes/origin/main",
        ],
    ) {
        return DefaultBranch::Named("main".to_string());
    }
    if names.len() == 1 {
        return DefaultBranch::Named(names[0].to_string());
    }
    DefaultBranch::Unknown
}

/// Whether a merge, rebase, cherry-pick, revert or bisect is in progress — a
/// tag must not be set in the middle of one. Read through
/// `git rev-parse --git-path`, so linked worktrees and separate git dirs resolve correctly.
pub fn operation_in_progress(root: &Path) -> Option<&'static str> {
    for (kind, marker) in [
        ("merge", "MERGE_HEAD"),
        ("rebase", "rebase-merge"),
        ("rebase", "rebase-apply"),
        ("cherry-pick", "CHERRY_PICK_HEAD"),
        ("revert", "REVERT_HEAD"),
        ("bisect", "BISECT_LOG"),
    ] {
        let Ok(dir) = process::git(root, &["rev-parse", "--git-path", marker]) else {
            continue;
        };
        let mut path = PathBuf::from(dir.trim());
        if path.is_relative() {
            path = root.join(path);
        }
        if path.exists() {
            return Some(kind);
        }
    }
    None
}

/// `bisect start <bad> <good>`: `bad` and `good` are resolved commit ids (the
/// session validates them). Git checks out the middle commit itself; its
/// output (`Bisecting: … (roughly N steps)`, or the verdict) is returned.
///
/// A dirty tree makes git refuse at its own checkout; the session checks
/// cleanliness first so the refusal names the working tree.
pub fn bisect_start(root: &Path, good: &str, bad: &str) -> Result<BisectOutput, GitError> {
    bisect_run(root, &["bisect", "start", bad, good])
}

/// `git bisect good|bad`: marks the checked-out commit. A clean tree is
/// required (the bisect checkout fails on dirt with git's own message); the
/// output either asks the next commit or names the first bad commit.
pub fn bisect_mark(root: &Path, verdict: Verdict) -> Result<BisectOutput, GitError> {
    bisect_run(root, &["bisect", verdict.command()])
}

/// `git bisect skip`: skips the checked-out commit.
pub fn bisect_skip(root: &Path) -> Result<BisectOutput, GitError> {
    bisect_run(root, &["bisect", "skip"])
}

/// `git bisect reset`: back to the branch/commit the bisect started on and
/// the `BISECT_*` markers are removed.
pub fn bisect_reset(root: &Path) -> Result<BisectOutput, GitError> {
    bisect_run(root, &["bisect", "reset"])
}

/// Runs one `git bisect` command with `LC_ALL=C` (git's messages are parsed,
/// and its progress goes to both streams depending on the command) and hands
/// back the combined output, parsed. A non-zero exit is git's refusal: its
/// message is the error the surfaces render.
fn bisect_run(root: &Path, args: &[&str]) -> Result<BisectOutput, GitError> {
    let output = process::run(Some(root), args, &[("LC_ALL", "C")])?;
    let said = combined_output(&output);
    if !output.status.success() {
        return Err(GitError::invalid_state(if said.is_empty() {
            format!("git {} failed", args.join(" "))
        } else {
            said
        }));
    }
    Ok(parse_output(&said))
}

/// The current branch of `root`; a detached head is a state refusal.
fn current_branch(root: &Path) -> Result<String, GitError> {
    let branch = process::git(root, &["symbolic-ref", "--quiet", "--short", "HEAD"])
        .map_err(|_| GitError::invalid_state("HEAD is detached; check out a branch first"))?;
    let branch = branch.trim().to_string();
    if branch.is_empty() {
        return Err(GitError::invalid_state(
            "HEAD is detached; check out a branch first",
        ));
    }
    check_branch_name(root, &branch)?;
    Ok(branch)
}

/// A branch name is passed to git as an argument: refuse leading dashes,
/// whitespace/control characters and invalid ref names instead of letting
/// git parse them as options.
fn check_branch_name(root: &Path, branch: &str) -> Result<(), GitError> {
    let unsafe_name = branch.is_empty()
        || branch.starts_with('-')
        || branch
            .chars()
            .any(|ch| ch.is_whitespace() || ch.is_control())
        || branch.contains("..")
        || !process::succeeds(root, &["check-ref-format", "--branch", branch]);
    if unsafe_name {
        return Err(GitError::invalid_state(format!(
            "unsafe branch name `{branch}`"
        )));
    }
    Ok(())
}

fn check_remote_name(remote: &str) -> Result<(), GitError> {
    let valid = !remote.is_empty()
        && !remote.starts_with('-')
        && remote
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-' | '/'));
    if !valid {
        return Err(GitError::invalid_state(format!(
            "unsafe remote name `{remote}`"
        )));
    }
    Ok(())
}

/// The configured upstream of `branch` (`branch.<name>.remote` and `.merge`),
/// independent of whether the remote-tracking ref has been fetched yet.
fn upstream_tracking(root: &Path, branch: &str) -> Result<Option<(String, String)>, GitError> {
    let remote_key = format!("branch.{branch}.remote");
    let merge_key = format!("branch.{branch}.merge");
    let remote = process::git(root, &["config", "--get", &remote_key]).unwrap_or_default();
    let merge = process::git(root, &["config", "--get", &merge_key]).unwrap_or_default();
    let remote = remote.trim();
    let merge = merge.trim();
    if remote.is_empty() || merge.is_empty() || remote == "." {
        return Ok(None);
    }
    check_remote_name(remote)?;
    let branch_name = merge
        .strip_prefix("refs/heads/")
        .ok_or_else(|| GitError::invalid_state(format!("unsupported upstream ref `{merge}`")))?;
    let valid_ref = !branch_name.starts_with('-')
        && !branch_name
            .chars()
            .any(|ch| ch.is_whitespace() || ch.is_control())
        && process::succeeds(root, &["check-ref-format", merge]);
    if !valid_ref {
        return Err(GitError::invalid_state(format!(
            "unsafe upstream branch `{branch_name}`"
        )));
    }
    Ok(Some((remote.to_string(), branch_name.to_string())))
}

/// The remote the current branch tracks, when it has one.
fn upstream_remote(root: &Path) -> Option<String> {
    let branch = process::git(root, &["symbolic-ref", "--quiet", "--short", "HEAD"]).ok()?;
    let branch = branch.trim();
    if branch.is_empty() {
        return None;
    }
    upstream_tracking(root, branch)
        .ok()
        .flatten()
        .map(|(remote, _)| remote)
        .filter(|remote| check_remote_name(remote).is_ok())
}

fn remote_exists(root: &Path, remote: &str) -> bool {
    check_remote_name(remote).is_ok()
        && process::git(root, &["remote"])
            .map(|text| text.lines().any(|line| line.trim() == remote))
            .unwrap_or(false)
}

/// Environment for remote commands: no interactive prompts, no askpass
/// helper, English messages for the state/network classification below.
fn remote_env() -> Vec<(&'static str, &'static str)> {
    vec![
        ("GIT_TERMINAL_PROMPT", "0"),
        ("LC_ALL", "C"),
        ("GIT_ASKPASS", "commitsmith-no-askpass"),
        ("SSH_ASKPASS", "commitsmith-no-askpass"),
    ]
}

fn run_remote(root: &Path, args: &[&str]) -> Result<std::process::Output, GitError> {
    process::run_timeout(
        Some(root),
        args,
        &remote_env(),
        std::time::Duration::from_secs(60),
    )
}

fn refuse_operation(root: &Path, operation: &str) -> Result<(), GitError> {
    if let Some(kind) = operation_in_progress(root) {
        return Err(GitError::invalid_state(format!(
            "cannot {operation} during a {kind} · finish or abort it first"
        )));
    }
    Ok(())
}

fn combined_output(output: &std::process::Output) -> String {
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    let err = String::from_utf8_lossy(&output.stderr);
    if !text.trim().is_empty() && !err.trim().is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&err);
    text.trim().to_string()
}

/// Git's own words for a failed remote operation, splitting state refusals
/// (diverged, non-fast-forward, no upstream) from network/auth/rejection.
fn remote_error(operation: &str, said: &str) -> GitError {
    let lower = said.to_lowercase();
    let network_or_auth = [
        "authentication failed",
        "could not read username",
        "could not read password",
        "could not read from remote repository",
        "could not resolve host",
        "network is unreachable",
        "connection timed out",
        "connection refused",
        "permission denied (publickey)",
        "repository not found",
        "does not appear to be a git repository",
    ]
    .iter()
    .any(|needle| lower.contains(needle));
    if network_or_auth {
        return GitError::remote(
            operation,
            if said.is_empty() {
                "git gave no message".to_string()
            } else {
                said.to_string()
            },
        );
    }
    let state = [
        "not possible to fast-forward",
        "fast-forward",
        "diverging",
        "diverged",
        "non-fast-forward",
        "fetch first",
        "rejected",
        "failed to push some refs",
        "no tracking information",
        "no upstream",
        "no configured push destination",
        "local changes",
        "would be overwritten",
        "not currently on a branch",
    ]
    .iter()
    .any(|needle| lower.contains(needle));
    if state {
        GitError::invalid_state(if said.is_empty() {
            format!("`{operation}` was refused by git")
        } else {
            said.to_string()
        })
    } else {
        GitError::remote(
            operation,
            if said.is_empty() {
                "git gave no message".to_string()
            } else {
                said.to_string()
            },
        )
    }
}

/// Fetches from `remote`, or the current branch's upstream remote, or
/// `origin` — pruning deleted remote branches. Never fetches from a remote
/// that is not configured.
pub fn fetch(root: &Path, remote: Option<&str>) -> Result<String, GitError> {
    let remote = match remote.map(str::trim).filter(|name| !name.is_empty()) {
        Some(name) => name.to_string(),
        None => upstream_remote(root).unwrap_or_else(|| "origin".to_string()),
    };
    check_remote_name(&remote)?;
    if !remote_exists(root, &remote) {
        return Err(GitError::invalid_state(format!(
            "remote `{remote}` is not configured"
        )));
    }
    let output = run_remote(root, &["fetch", "--prune", "--", &remote])?;
    let said = combined_output(&output);
    if output.status.success() {
        Ok(if said.is_empty() {
            "already up to date".to_string()
        } else {
            said
        })
    } else {
        Err(remote_error("fetch", &said))
    }
}

/// Fast-forwards the current branch from its configured upstream. Refuses a
/// dirty working tree, a running git operation and a diverged branch (no merge,
/// no rebase). The remote and branch are passed explicitly, so config defaults
/// such as `pull.rebase` or a matching refspec cannot change the operation.
pub fn pull(root: &Path) -> Result<String, GitError> {
    refuse_operation(root, "pull")?;
    let branch = current_branch(root)?;
    let Some((remote, remote_branch)) = upstream_tracking(root, &branch)? else {
        return Err(GitError::invalid_state(format!(
            "no upstream configured for `{branch}`"
        )));
    };
    if !remote_exists(root, &remote) {
        return Err(GitError::invalid_state(format!(
            "remote `{remote}` is not configured"
        )));
    }
    let dirty = process::git(root, &["status", "--porcelain"])
        .map(|text| !text.trim().is_empty())
        .unwrap_or(false);
    if dirty {
        return Err(GitError::invalid_state(
            "the working tree has uncommitted changes; commit or stash them first",
        ));
    }
    let output = run_remote(
        root,
        &[
            "pull",
            "--ff-only",
            "--no-edit",
            "--",
            &remote,
            &remote_branch,
        ],
    )?;
    let said = combined_output(&output);
    if output.status.success() {
        Ok(if said.is_empty() {
            "already up to date".to_string()
        } else {
            said
        })
    } else {
        Err(remote_error("pull", &said))
    }
}

/// Pushes the current branch to its configured upstream with an explicit
/// non-force refspec. Without an upstream it pushes to `origin` and sets it
/// with `-u`. Config refspecs (`remote.<name>.push`, `push.default`) cannot
/// widen or force the push because the refspec is given on the command line.
pub fn push(root: &Path) -> Result<String, GitError> {
    refuse_operation(root, "push")?;
    let branch = current_branch(root)?;
    let (remote, remote_branch, set_upstream) = match upstream_tracking(root, &branch)? {
        Some((remote, remote_branch)) => (remote, remote_branch, false),
        None => {
            if !remote_exists(root, "origin") {
                return Err(GitError::invalid_state(
                    "no upstream and no `origin` remote to push to",
                ));
            }
            ("origin".to_string(), branch.clone(), true)
        }
    };
    if !remote_exists(root, &remote) {
        return Err(GitError::invalid_state(format!(
            "remote `{remote}` is not configured"
        )));
    }
    let refspec = format!("refs/heads/{branch}:refs/heads/{remote_branch}");
    let mut args: Vec<&str> = vec!["push"];
    if set_upstream {
        args.push("-u");
    }
    args.push("--no-follow-tags");
    args.extend(["--", &remote, &refspec]);
    let output = run_remote(root, &args)?;
    let said = combined_output(&output);
    if output.status.success() {
        Ok(if said.is_empty() {
            format!("pushed `{branch}`")
        } else {
            said
        })
    } else {
        Err(remote_error("push", &said))
    }
}

/// Version tags that are ancestors of `HEAD`, optionally limited to one tag
/// family: only what follows `prefix` has to parse as `v?MAJOR.MINOR.PATCH`,
/// so `tool-a-v1.2.0` counts with `prefix = "tool-a-"` and `v1.2.0` with an
/// empty prefix. Tags on other branches and non-version tags (like `nightly`)
/// never count.
pub fn version_tags(root: &Path, prefix: &str) -> Vec<String> {
    let text = process::git(root, &["tag", "--merged", "HEAD", "--list"]).unwrap_or_default();
    text.lines()
        .map(str::trim)
        .filter(|tag| !tag.is_empty())
        .filter_map(|tag| tag.strip_prefix(prefix))
        .filter(|rest| crate::domain::release::version_of_tag(rest).is_some())
        .map(|rest| format!("{prefix}{rest}"))
        .collect()
}

/// Commits from `HEAD` back to (not including) `since`, when `since` names a
/// commit; an unknown tag or none reads the whole window instead of nothing.
pub fn commits_since(root: &Path, since: Option<&str>, limit: Option<usize>) -> Vec<PastCommit> {
    let resolved = since.is_some_and(|tag| {
        process::succeeds(
            root,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("{tag}^{{commit}}"),
            ],
        )
    });
    match since {
        Some(tag) if resolved => {
            let range = format!("{tag}..HEAD");
            log(root, &[range.as_str()], limit)
        }
        _ => log(root, &[], limit),
    }
}

/// Only this branch's own work: everything after the merge base with `base`,
/// handed to the walk as a hidden tip so a deep base still fits the window.
pub fn commits_not_on(root: &Path, base: &str, limit: Option<usize>) -> Vec<PastCommit> {
    let Ok(merge_base) = process::git(root, &["merge-base", base, "HEAD"]) else {
        return Vec::new();
    };
    let sha = merge_base.trim();
    if sha.is_empty() {
        return Vec::new();
    }
    let hidden = format!("^{sha}");
    log(root, &["HEAD", hidden.as_str()], limit)
}

/// True when `base` names a ref whose merge base with `HEAD` is an ancestor
/// behind `HEAD` — the condition for `Branch` to have work of its own. A base
/// that is `HEAD` (also a remote-qualified one like `origin/main` while on
/// `main`) or that does not exist yields false, so a wrong config cannot turn
/// the window into an empty one.
pub fn branch_window_exists(root: &Path, base: &str) -> bool {
    let (Ok(merge_base), Ok(head)) = (
        process::git(root, &["merge-base", base, "HEAD"]),
        process::git(root, &["rev-parse", "HEAD"]),
    ) else {
        return false;
    };
    let merge_base = merge_base.trim();
    !merge_base.is_empty() && merge_base != head.trim()
}

/// Splits what `git log` printed into the commits the reuse list shows.
pub fn parse_log(text: &str) -> Vec<PastCommit> {
    let mut commits = Vec::new();
    for record in text.split('\u{1e}') {
        let record = record.trim_start_matches('\n');
        if record.trim().is_empty() {
            continue;
        }
        let fields: Vec<&str> = record.splitn(8, '\u{1f}').collect();
        if fields.len() != 8 {
            continue;
        }
        let (id, short, author, date, raw, parents, refs, body) = (
            fields[0], fields[1], fields[2], fields[3], fields[4], fields[5], fields[6], fields[7],
        );
        // The whole message goes to the parser: the leading line alone cannot
        // tell a `BREAKING CHANGE:` footer, and the footer is stripped from the
        // body right after.
        let full = if body.trim().is_empty() {
            raw.to_string()
        } else {
            format!("{raw}\n\n{body}")
        };
        let parsed = commit::parse(&full);
        let bang = raw
            .split_once(':')
            .is_some_and(|(prefix, _)| prefix.contains('!'));
        let breaking = bang || parsed.commit.is_breaking();
        let (kind, scope, summary) = if parsed.header_ok && !parsed.commit.kind.is_empty() {
            let scope = parsed.commit.scope.trim().to_string();
            (
                Some(parsed.commit.kind),
                (!scope.is_empty()).then_some(scope),
                parsed.commit.subject,
            )
        } else {
            (None, None, raw.trim().to_string())
        };
        commits.push(PastCommit {
            short_id: short.to_string(),
            id: id.to_string(),
            author: author.to_string(),
            date: date.to_string(),
            summary,
            body: clean_body(body),
            kind,
            scope,
            breaking,
            files: Vec::new(),
            merge: parents.split_whitespace().count() > 1,
            parents: parents.split_whitespace().map(str::to_string).collect(),
            refs: refs
                .split(',')
                .map(str::trim)
                .filter(|ref_name| !ref_name.is_empty())
                .map(str::to_string)
                .collect(),
        });
    }
    commits
}

/// Point a git alias at this binary: `git smith` then starts it.
///
/// `!` makes git run the command through a shell, so the path needs forward
/// slashes and quotes: a shell reads `C:\Users\marc` as `C:Usersmarc`, which
/// was a reported broken alias in V1.
pub fn set_alias(name: &str, binary: &str) -> Result<(), GitError> {
    set_alias_in(name, binary, None)
}

/// Same, but with an explicit global config file (used by tests).
pub fn set_alias_in(
    name: &str,
    binary: &str,
    global_config: Option<&Path>,
) -> Result<(), GitError> {
    let key = format!("alias.{name}");
    let value = shell_command(binary);
    let config_path = global_config.map(|path| path.display().to_string());
    let env: Vec<(&str, &str)> = match config_path.as_deref() {
        Some(path) => vec![("GIT_CONFIG_GLOBAL", path)],
        None => Vec::new(),
    };
    let output = process::run(None, &["config", "--global", &key, &value], &env)?;
    if output.status.success() {
        Ok(())
    } else {
        Err(GitError::remote(
            "git config",
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ))
    }
}

/// Remove the alias again. A name that was never set is not an error.
pub fn remove_alias_in(name: &str, global_config: Option<&Path>) -> Result<(), GitError> {
    let key = format!("alias.{name}");
    let config_path = global_config.map(|path| path.display().to_string());
    let env: Vec<(&str, &str)> = match config_path.as_deref() {
        Some(path) => vec![("GIT_CONFIG_GLOBAL", path)],
        None => Vec::new(),
    };
    let output = process::run(None, &["config", "--global", "--unset-all", &key], &env)?;
    // git answers 5 when the key is not there; removing twice is fine.
    if output.status.success() || output.status.code() == Some(5) {
        Ok(())
    } else {
        Err(GitError::remote(
            "git config",
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ))
    }
}

/// Quote a binary path for git's `!` aliases.
///
/// Single quotes keep every shell character the alias could meet away from the
/// shell — spaces, `&`, `;`, `$`, backticks — on Linux and in the sh that Git
/// for Windows runs `!` aliases with. A quote inside the path is written the
/// shell way (`'\''`), and backslashes become forward slashes because a
/// Windows path in double quotes would still let the shell read `\U` as an
/// escape.
fn shell_command(binary: &str) -> String {
    let path = binary.replace('\\', "/");
    format!("!'{}'", path.replace('\'', "'\\''"))
}

/// The repository containing `cwd`, or `None` when there is none.
pub fn open(cwd: &Path) -> Option<RepoInfo> {
    let root = process::git(cwd, &["rev-parse", "--show-toplevel"]).ok()?;
    let branch = match process::git(cwd, &["symbolic-ref", "--short", "HEAD"]) {
        Ok(name) => name.trim().to_string(),
        Err(_) => {
            let short = process::git(cwd, &["rev-parse", "--short", "HEAD"]).ok()?;
            format!("detached at {}", short.trim())
        }
    };
    Some(RepoInfo {
        root: PathBuf::from(root.trim()),
        branch,
    })
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{CommitFailure, commit as git_commit};
    use super::{
        DefaultBranch, bisect_mark, bisect_reset, bisect_skip, bisect_start, bisect_state,
        branch_preview, branch_window_exists, branches, changes, checkout, cherry_pick,
        cherry_pick_abort, cherry_pick_continue, commit_amend, commits_not_on, commits_since,
        conflict_stages, create_branch, create_tag, default_branch, diff_for, fetch, fingerprint,
        head_parent_count, head_pushed, is_ancestor, merge_branch, open, operation_abort,
        operation_continue, operation_in_progress, operation_state, pull, push, rebase_branch,
        recent_commits, reflog, remove_alias_in, reset_to, resolve_branch, resolve_commit,
        set_alias_in, stage, stage_content, stage_side, stash_apply, stash_drop, stash_pop,
        stash_pop_abort, stash_push, stashes, tags, undo_last, unmerged_file_list, unmerged_paths,
        unstage, valid_commit_id, version_tags, working_tree_changes, working_tree_clean,
        worktree_unresolvable,
    };
    use crate::domain::bisect::Verdict;
    use crate::domain::workspace::FileState;
    use crate::infrastructure::process::{self, git};

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "commitsmith-git-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_nanos())
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn repository(name: &str) -> PathBuf {
        let dir = scratch(name);
        git(&dir, &["init", "-q", "-b", "main"]).unwrap();
        git(&dir, &["config", "user.email", "p@example.com"]).unwrap();
        git(&dir, &["config", "user.name", "P"]).unwrap();
        dir
    }

    fn commit(dir: &Path) {
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        git(dir, &["add", "a.txt"]).unwrap();
        git(dir, &["commit", "-q", "-m", "feat: add a file"]).unwrap();
    }

    #[test]
    fn create_tag_is_annotated_and_refuses_a_duplicate() {
        let dir = repository("create-tag");
        commit(&dir);
        create_tag(&dir, "v0.1.0", "commitsmith 0.1.0").unwrap();
        assert_eq!(
            git(&dir, &["cat-file", "-t", "v0.1.0"]).unwrap().trim(),
            "tag"
        );
        assert_eq!(
            git(
                &dir,
                &[
                    "for-each-ref",
                    "--format=%(contents:subject)",
                    "refs/tags/v0.1.0"
                ]
            )
            .unwrap()
            .trim(),
            "commitsmith 0.1.0"
        );
        assert!(
            create_tag(&dir, "v0.1.0", "again").is_err(),
            "a duplicate tag is refused"
        );
    }

    #[test]
    fn default_branch_is_any_without_a_remote_and_unknown_when_it_cannot_decide() {
        let dir = repository("default-branch");
        commit(&dir);
        assert_eq!(default_branch(&dir), DefaultBranch::Any);

        git(
            &dir,
            &["remote", "add", "origin", "https://example.invalid/x.git"],
        )
        .unwrap();
        assert_eq!(
            default_branch(&dir),
            DefaultBranch::Named("main".to_string()),
            "local main wins without origin/HEAD"
        );

        git(&dir, &["checkout", "-q", "-b", "feat/x"]).unwrap();
        assert_eq!(
            default_branch(&dir),
            DefaultBranch::Named("main".to_string()),
            "a feature branch does not become the default"
        );

        // origin/HEAD names the default explicitly.
        git(&dir, &["update-ref", "refs/remotes/origin/trunk", "HEAD"]).unwrap();
        git(
            &dir,
            &[
                "symbolic-ref",
                "refs/remotes/origin/HEAD",
                "refs/remotes/origin/trunk",
            ],
        )
        .unwrap();
        assert_eq!(
            default_branch(&dir),
            DefaultBranch::Named("trunk".to_string())
        );

        // A remote, no origin/HEAD, no main, several branches: do not guess.
        let unknown = repository("default-unknown");
        commit(&unknown);
        git(&unknown, &["branch", "-m", "main", "trunk"]).unwrap();
        git(&unknown, &["branch", "feat/a"]).unwrap();
        git(&unknown, &["branch", "feat/b"]).unwrap();
        git(
            &unknown,
            &["remote", "add", "origin", "https://example.invalid/x.git"],
        )
        .unwrap();
        assert_eq!(default_branch(&unknown), DefaultBranch::Unknown);

        // A sole local branch is the default.
        let sole = repository("default-sole");
        commit(&sole);
        git(&sole, &["branch", "-m", "main", "trunk"]).unwrap();
        git(
            &sole,
            &["remote", "add", "origin", "https://example.invalid/x.git"],
        )
        .unwrap();
        assert_eq!(
            default_branch(&sole),
            DefaultBranch::Named("trunk".to_string())
        );
    }

    #[test]
    fn fingerprint_sees_branch_switches_tags_and_unicode_paths() {
        let dir = repository("fingerprint");
        commit(&dir);
        let start = fingerprint(&dir);

        git(&dir, &["branch", "other"]).unwrap();
        git(&dir, &["checkout", "-q", "other"]).unwrap();
        let on_other = fingerprint(&dir);
        assert_ne!(start, on_other, "HEAD ref changed at the same commit");

        git(&dir, &["tag", "v9.9.9"]).unwrap();
        let tagged = fingerprint(&dir);
        assert_ne!(on_other, tagged, "a new tag is a change");

        std::fs::write(dir.join("ä.txt"), "aa").unwrap();
        let first = fingerprint(&dir);
        std::thread::sleep(std::time::Duration::from_millis(10));
        std::fs::write(dir.join("ä.txt"), "bb").unwrap();
        let second = fingerprint(&dir);
        assert_ne!(first, second, "a same-size edit of an umlaut path counts");
    }

    #[test]
    fn operation_in_progress_knows_cherry_pick_and_merge_markers() {
        let dir = repository("operation");
        commit(&dir);
        assert_eq!(operation_in_progress(&dir), None);
        std::fs::write(dir.join(".git/CHERRY_PICK_HEAD"), "deadbeef\n").unwrap();
        assert_eq!(operation_in_progress(&dir), Some("cherry-pick"));
        std::fs::remove_file(dir.join(".git/CHERRY_PICK_HEAD")).unwrap();
        std::fs::write(dir.join(".git/MERGE_HEAD"), "deadbeef\n").unwrap();
        assert_eq!(operation_in_progress(&dir), Some("merge"));
    }

    #[test]
    fn commit_creates_a_commit_and_passes_git_output_through() {
        let dir = repository("commit-ok");
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        git(&dir, &["add", "a.txt"]).unwrap();
        let said = git_commit(&dir, "feat: add a file").expect("git commits");
        assert!(
            !said.combined().trim().is_empty(),
            "git's own output comes back"
        );
        assert_eq!(
            git(&dir, &["log", "-1", "--format=%s"]).unwrap().trim(),
            "feat: add a file"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn commit_refusal_carries_the_words_of_git() {
        let dir = repository("commit-refused");
        let failure = git_commit(&dir, "feat: add a file").expect_err("nothing is staged");
        match failure {
            CommitFailure::Refused(said) => {
                assert!(!said.trim().is_empty(), "git explains why it refused");
            }
            other => panic!("expected Refused, got {other:?}"),
        }
        assert!(
            git(&dir, &["log", "--oneline"]).is_err(),
            "no commit was made"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_fresh_repository_reports_its_branch() {
        let dir = repository("branch");
        let info = open(&dir).expect("a repository is found");
        assert_eq!(info.branch, "main");
        // git prints `C:/…` on Windows, `canonicalize` yields `\\?\C:\…`; both
        // name the same directory, so compare canonically.
        assert_eq!(
            info.root.canonicalize().unwrap(),
            dir.canonicalize().unwrap()
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_repository_without_commits_still_names_its_branch() {
        let dir = repository("unborn");
        let info = open(&dir).expect("an unborn repository is still a repository");
        assert_eq!(info.branch, "main");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_detached_head_reads_detached_at_the_short_id() {
        let dir = repository("detached");
        commit(&dir);
        git(&dir, &["checkout", "-q", "--detach"]).unwrap();
        let info = open(&dir).expect("a detached head is still a repository");
        let short = info.branch.strip_prefix("detached at ").unwrap_or("");
        assert!(
            !short.is_empty() && short.len() <= 40,
            "branch was {:?}",
            info.branch
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_plain_directory_is_not_a_repository() {
        let dir = scratch("plain");
        assert!(open(&dir).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    fn commit_named(dir: &Path, file: &str, subject: &str, body: &str) {
        std::fs::write(dir.join(file), file).unwrap();
        git(dir, &["add", file]).unwrap();
        if body.is_empty() {
            git(dir, &["commit", "-q", "-m", subject]).unwrap();
        } else {
            git(dir, &["commit", "-q", "-m", subject, "-m", body]).unwrap();
        }
    }

    #[test]
    fn recent_commits_reads_kind_scope_body_and_merge() {
        let dir = repository("log");
        commit_named(
            &dir,
            "a.txt",
            "feat(api): speed up the diff walk",
            "walk once\n\nRefs: ABC-12",
        );
        commit_named(&dir, "b.txt", "wip half done", "");
        git(&dir, &["checkout", "-q", "-b", "side"]).unwrap();
        commit_named(&dir, "c.txt", "fix: side", "");
        git(&dir, &["checkout", "-q", "main"]).unwrap();
        commit_named(&dir, "d.txt", "docs: main", "");
        git(
            &dir,
            &[
                "merge",
                "-q",
                "--no-ff",
                "side",
                "-m",
                "Merge branch 'side'",
            ],
        )
        .unwrap();

        let log = recent_commits(&dir, 10);
        assert_eq!(log.len(), 5);
        assert!(log[0].merge, "the merge commit is marked");
        assert_eq!(log[0].parents.len(), 2, "both parents are kept");
        assert!(
            log[0]
                .refs
                .iter()
                .any(|ref_name| ref_name.starts_with("HEAD")),
            "the decoration names HEAD: {:?}",
            log[0].refs
        );
        let feat = log
            .iter()
            .find(|c| c.summary == "speed up the diff walk")
            .expect("the conventional commit is in the list");
        assert_eq!(feat.kind.as_deref(), Some("feat"));
        assert_eq!(feat.scope.as_deref(), Some("api"));
        assert_eq!(feat.body, "walk once", "the footer line is not body");
        let wip = log.iter().find(|c| c.summary.starts_with("wip")).unwrap();
        assert_eq!(wip.kind, None);
        assert!(
            log.iter()
                .all(|c| c.short_id.len() == 7 && c.id.starts_with(&c.short_id))
        );
        assert!(recent_commits(&dir, 2).len() == 2, "the limit is honoured");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn tags_lists_them_sorted() {
        let dir = repository("tags");
        commit_named(&dir, "a.txt", "feat: base", "");
        git(&dir, &["tag", "v0.2.0"]).unwrap();
        git(&dir, &["tag", "v0.1.0"]).unwrap();
        assert_eq!(tags(&dir), ["v0.1.0", "v0.2.0"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn version_tags_only_count_what_merged_into_head() {
        let dir = repository("version-tags");
        commit_named(&dir, "a.txt", "feat: base", "");
        git(&dir, &["tag", "v0.1.0"]).unwrap();
        git(&dir, &["tag", "nightly"]).unwrap();
        git(&dir, &["tag", "tool-a-v2.0.0"]).unwrap();
        git(&dir, &["checkout", "-q", "-b", "side"]).unwrap();
        commit_named(&dir, "b.txt", "feat: side", "");
        git(&dir, &["tag", "v0.2.0"]).unwrap();
        git(&dir, &["tag", "tool-b-v3.0.0"]).unwrap();
        // On the side branch all four count…
        let mut on_side = version_tags(&dir, "");
        on_side.sort();
        assert_eq!(
            on_side,
            ["tool-a-v2.0.0", "tool-b-v3.0.0", "v0.1.0", "v0.2.0"],
            "nightly names no version"
        );
        // …the prefix picks one family…
        assert_eq!(version_tags(&dir, "tool-a-"), ["tool-a-v2.0.0"]);
        // …and main does not see the side branch's tags.
        git(&dir, &["checkout", "-q", "main"]).unwrap();
        let mut on_main = version_tags(&dir, "");
        on_main.sort();
        assert_eq!(on_main, ["tool-a-v2.0.0", "v0.1.0"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn commits_since_a_tag_stops_before_it() {
        let dir = repository("since");
        commit_named(&dir, "a.txt", "feat: one", "");
        git(&dir, &["tag", "v0.1.0"]).unwrap();
        commit_named(&dir, "b.txt", "feat: two", "");
        let commits = commits_since(&dir, Some("v0.1.0"), Some(10));
        assert_eq!(commits.len(), 1);
        assert_eq!(commits[0].summary, "two");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn commits_since_an_unknown_tag_reads_the_window() {
        let dir = repository("since-unknown");
        commit_named(&dir, "a.txt", "feat: one", "");
        commit_named(&dir, "b.txt", "feat: two", "");
        assert_eq!(commits_since(&dir, Some("v9.9.9"), Some(10)).len(), 2);
        assert_eq!(commits_since(&dir, None, Some(1)).len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn commits_not_on_a_branch_lists_only_its_own_work() {
        let dir = repository("not-on");
        commit_named(&dir, "a.txt", "feat: base", "");
        git(&dir, &["checkout", "-q", "-b", "side"]).unwrap();
        commit_named(&dir, "b.txt", "feat: side one", "");
        commit_named(&dir, "c.txt", "feat: side two", "");
        git(&dir, &["checkout", "-q", "main"]).unwrap();
        commit_named(&dir, "d.txt", "feat: main one", "");
        git(&dir, &["checkout", "-q", "side"]).unwrap();
        let commits = commits_not_on(&dir, "main", Some(10));
        let summaries: Vec<&str> = commits.iter().map(|c| c.summary.as_str()).collect();
        assert_eq!(summaries, ["side two", "side one"]);
        assert!(commits_not_on(&dir, "nope", Some(10)).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn parse_log_keeps_the_breaking_flag_from_bang_and_footer() {
        let dir = repository("breaking");
        commit_named(
            &dir,
            "a.txt",
            "feat!: drop old api",
            "BREAKING CHANGE: the api is gone",
        );
        commit_named(&dir, "b.txt", "feat!: bang only", "");
        commit_named(&dir, "c.txt", "feat: plain", "");
        let commits = recent_commits(&dir, 10);
        let footer = commits
            .iter()
            .find(|c| c.summary == "drop old api")
            .unwrap();
        assert!(footer.breaking, "{footer:?}");
        assert_eq!(footer.kind.as_deref(), Some("feat"));
        assert!(
            !footer.body.to_lowercase().contains("breaking change"),
            "the footer stays out of the displayed body: {:?}",
            footer.body
        );
        assert_eq!(footer.header(), "feat!: drop old api");
        let bang = commits.iter().find(|c| c.summary == "bang only").unwrap();
        assert!(bang.breaking, "a bare `!` marks it too");
        let plain = commits.iter().find(|c| c.summary == "plain").unwrap();
        assert!(!plain.breaking);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn branch_window_exists_needs_a_base_behind_head() {
        let dir = repository("branch-window");
        commit_named(&dir, "a.txt", "feat: base", "");
        git(&dir, &["update-ref", "refs/remotes/origin/main", "HEAD"]).unwrap();
        assert!(!branch_window_exists(&dir, "main"), "HEAD is the base");
        assert!(
            !branch_window_exists(&dir, "origin/main"),
            "the same commit under a remote name is no window either"
        );
        assert!(!branch_window_exists(&dir, "nope"));
        git(&dir, &["checkout", "-q", "-b", "side"]).unwrap();
        commit_named(&dir, "b.txt", "feat: side", "");
        assert!(branch_window_exists(&dir, "main"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn recent_commits_is_empty_without_a_head() {
        let dir = repository("log-empty");
        assert!(recent_commits(&dir, 10).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn branches_lists_local_and_remote() {
        let dir = repository("branches");
        commit_named(&dir, "a.txt", "feat: base", "");
        git(&dir, &["branch", "side"]).unwrap();
        // A remote-tracking ref, as a fetch would leave it behind.
        git(&dir, &["update-ref", "refs/remotes/origin/main", "HEAD"]).unwrap();
        let overview = branches(&dir);
        let names: Vec<&str> = overview
            .branches
            .iter()
            .map(|branch| branch.name.as_str())
            .collect();
        for wanted in ["main", "side", "origin/main"] {
            assert!(names.contains(&wanted), "{names:?}");
        }
        let main = overview
            .branches
            .iter()
            .find(|branch| branch.name == "main")
            .unwrap();
        assert!(main.is_head);
        let remote = overview
            .branches
            .iter()
            .find(|branch| branch.name == "origin/main")
            .unwrap();
        assert!(remote.is_remote);
        assert_eq!(remote.checkout_name(), "main");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn branches_reports_ahead_of_its_upstream() {
        let dir = repository("branches-sync");
        let remote = scratch("branches-sync-remote");
        git(&remote, &["init", "-q", "--bare"]).unwrap();
        commit_named(&dir, "a.txt", "feat: base", "");
        git(&dir, &["remote", "add", "origin", remote.to_str().unwrap()]).unwrap();
        git(&dir, &["push", "-q", "-u", "origin", "main"]).unwrap();
        commit_named(&dir, "b.txt", "feat: second", "");
        let overview = branches(&dir);
        assert_eq!(overview.sync_of("main"), Some((1, 0)), "{overview:?}");
        let _ = std::fs::remove_dir_all(dir);
        let _ = std::fs::remove_dir_all(remote);
    }

    #[test]
    fn changes_sees_modified_untracked_and_renamed() {
        let dir = repository("changes");
        commit_named(&dir, "a.txt", "feat: base", "");
        commit_named(&dir, "x.txt", "feat: second", "");
        std::fs::write(dir.join("a.txt"), "changed").unwrap();
        std::fs::write(dir.join("new.txt"), "new").unwrap();
        git(&dir, &["mv", "x.txt", "y.txt"]).unwrap();
        let files = changes(&dir);
        let names: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
        assert_eq!(names, ["a.txt", "new.txt", "y.txt"]);
        assert_eq!(files[0].worktree, Some(FileState::Modified));
        assert_eq!(files[1].worktree, Some(FileState::Untracked));
        assert!(files[2].is_staged());
        assert_eq!(files[2].origin.as_deref(), Some("x.txt"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn stage_and_unstage_round_trip_for_a_rename() {
        let dir = repository("stage");
        commit_named(&dir, "x.txt", "feat: base", "");
        git(&dir, &["mv", "x.txt", "y.txt"]).unwrap();
        let renamed = changes(&dir)
            .into_iter()
            .find(|file| file.path == "y.txt")
            .unwrap();
        let paths: Vec<String> = renamed
            .paths()
            .iter()
            .map(|path| path.to_string())
            .collect();
        unstage(&dir, &paths).unwrap();
        let after = changes(&dir);
        assert!(
            after
                .iter()
                .any(|file| file.path == "x.txt" && file.worktree == Some(FileState::Deleted)),
            "{after:?}"
        );
        assert!(
            after
                .iter()
                .any(|file| file.path == "y.txt" && !file.is_staged()),
            "{after:?}"
        );
        stage(&dir, &paths).unwrap();
        let staged = changes(&dir);
        assert!(
            staged
                .iter()
                .any(|file| file.path == "y.txt" && file.is_staged()),
            "{staged:?}"
        );
        assert!(
            !staged.iter().any(|file| file.path == "x.txt"),
            "the old path is gone from the index: {staged:?}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn unstage_works_without_a_head() {
        let dir = repository("nohead");
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        git(&dir, &["add", "a.txt"]).unwrap();
        assert!(changes(&dir)[0].is_staged());
        unstage(&dir, &["a.txt".to_string()]).unwrap();
        assert!(!changes(&dir)[0].is_staged());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn diff_for_shows_the_change_staged_and_unstaged() {
        let dir = repository("diff");
        commit_named(&dir, "a.txt", "feat: base", "");
        std::fs::write(dir.join("a.txt"), "changed line\n").unwrap();
        let unstaged = diff_for(&dir, "a.txt", false);
        assert!(unstaged.contains("+changed line"), "{unstaged}");
        assert!(diff_for(&dir, "a.txt", true).is_empty());
        git(&dir, &["add", "a.txt"]).unwrap();
        let staged = diff_for(&dir, "a.txt", true);
        assert!(staged.contains("+changed line"), "{staged}");
        assert!(diff_for(&dir, "a.txt", false).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn checkout_and_create_branch_switch_the_head() {
        let dir = repository("checkout");
        commit_named(&dir, "a.txt", "feat: base", "");
        create_branch(&dir, "feat/x").unwrap();
        assert_eq!(open(&dir).unwrap().branch, "feat/x");
        checkout(&dir, "main").unwrap();
        assert_eq!(open(&dir).unwrap().branch, "main");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_alias_is_stored_in_the_form_a_shell_can_run() {
        let dir = scratch("alias");
        let config = dir.join("gitconfig");
        set_alias_in("smith", r"C:\Users\marc\commitsmith.exe", Some(&config)).unwrap();
        let stored = std::fs::read_to_string(&config).unwrap();
        assert!(stored.contains("[alias]"), "{stored}");
        assert!(
            stored.contains("smith = !'C:/Users/marc/commitsmith.exe'"),
            "{stored}"
        );
        // A path with a space stays one word for the shell.
        set_alias_in("smith", r"C:\Program Files\commitsmith.exe", Some(&config)).unwrap();
        let stored = std::fs::read_to_string(&config).unwrap();
        assert!(
            stored.contains("!'C:/Program Files/commitsmith.exe'")
                || stored.contains("!\\'C:/Program Files/commitsmith.exe\\'"),
            "{stored}"
        );
        // Shell metacharacters in the path are quoted, never interpreted.
        set_alias_in("smith", r"C:\bin\a&b\commitsmith.exe", Some(&config)).unwrap();
        let stored = std::fs::read_to_string(&config).unwrap();
        assert!(stored.contains("!'C:/bin/a&b/commitsmith.exe'"), "{stored}");
        // Removing takes the key out again and is fine to repeat.
        remove_alias_in("smith", Some(&config)).unwrap();
        remove_alias_in("smith", Some(&config)).unwrap();
        let gone = std::fs::read_to_string(&config).unwrap_or_default();
        assert!(!gone.contains("smith = !"), "{gone}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn parse_numstat_reads_counts_paths_and_renames() {
        let text = "2\t1\ta.txt\0-\t-\timg.png\0 0\t0\t\0old.txt\0new.txt\0";
        let rows = super::parse_numstat(text);
        assert_eq!(rows.len(), 3);
        assert_eq!(
            (rows[0].path.as_str(), rows[0].add, rows[0].del),
            ("a.txt", 2, 1)
        );
        assert_eq!((rows[1].add, rows[1].del), (0, 0), "binary counts 0/0");
        assert_eq!(rows[2].path, "new.txt");
        assert_eq!(rows[2].origin.as_deref(), Some("old.txt"));
    }

    #[test]
    fn changes_carry_line_stats_and_count_untracked_lines() {
        let dir = repository("stats");
        std::fs::write(dir.join("a.txt"), "one\ntwo\n").unwrap();
        git(&dir, &["add", "a.txt"]).unwrap();
        git(&dir, &["commit", "-q", "-m", "feat: base"]).unwrap();
        std::fs::write(dir.join("a.txt"), "one\ntwo\nthree\nfour\n").unwrap();
        std::fs::write(dir.join("u.txt"), "x\ny\n").unwrap();
        let files = changes(&dir);
        let a = files.iter().find(|file| file.path == "a.txt").unwrap();
        assert_eq!((a.add, a.del), (2, 0));
        let u = files.iter().find(|file| file.path == "u.txt").unwrap();
        assert_eq!((u.add, u.del), (2, 0));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn diff_limited_takes_context_and_whitespace_switches() {
        use super::{DiffOptions, diff_limited};
        let dir = repository("options");
        let base: String = (1..=12).map(|n| format!("line {n}\n")).collect();
        std::fs::write(dir.join("a.txt"), &base).unwrap();
        git(&dir, &["add", "a.txt"]).unwrap();
        git(&dir, &["commit", "-q", "-m", "feat: base"]).unwrap();
        std::fs::write(
            dir.join("a.txt"),
            (1..=12)
                .map(|n| {
                    if n == 6 {
                        "line six\n".to_string()
                    } else {
                        format!("line {n}\n")
                    }
                })
                .collect::<String>(),
        )
        .unwrap();
        let small = diff_limited(
            &dir,
            "a.txt",
            false,
            DiffOptions {
                context: Some(1),
                ignore_whitespace: false,
            },
        );
        let big = diff_limited(
            &dir,
            "a.txt",
            false,
            DiffOptions {
                context: Some(5),
                ignore_whitespace: false,
            },
        );
        assert!(
            small.text.lines().count() < big.text.lines().count(),
            "{}",
            small.text
        );
        assert!(small.text.contains("-line 6"), "{}", small.text);

        // A whitespace-only change disappears under -w.
        std::fs::write(dir.join("a.txt"), base.replace("line 3\n", "line 3 \n")).unwrap();
        let plain = diff_limited(&dir, "a.txt", false, DiffOptions::default());
        let ignored = diff_limited(
            &dir,
            "a.txt",
            false,
            DiffOptions {
                context: None,
                ignore_whitespace: true,
            },
        );
        assert!(plain.text.contains("line 3"), "{}", plain.text);
        assert!(ignored.text.trim().is_empty(), "{}", ignored.text);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn truncate_diff_marks_the_cut_at_lines_and_bytes() {
        use super::{DIFF_MAX_BYTES, DIFF_MAX_LINES, truncate_diff};
        let many: String = (0..DIFF_MAX_LINES + 5).map(|n| format!("+{n}\n")).collect();
        let cut = truncate_diff(&many);
        assert!(cut.truncated);
        assert_eq!(cut.text.lines().count(), DIFF_MAX_LINES);
        let long = format!("+{}\n", "ä".repeat(DIFF_MAX_BYTES));
        let cut = truncate_diff(&long);
        assert!(cut.truncated);
        assert!(cut.text.len() <= DIFF_MAX_BYTES);
        assert!(std::str::from_utf8(cut.text.as_bytes()).is_ok());
        let small = truncate_diff("+a\n+b\n");
        assert!(!small.truncated);
        assert_eq!(small.text, "+a\n+b\n");
    }

    #[test]
    fn untracked_diff_is_a_new_file_diff_and_binary_says_so() {
        use super::untracked_diff;
        let dir = scratch("untracked");
        std::fs::write(dir.join("new.txt"), "hello\nworld\n").unwrap();
        let text = untracked_diff(&dir, "new.txt");
        assert!(!text.truncated);
        assert!(text.text.contains("--- /dev/null"), "{}", text.text);
        assert!(text.text.contains("@@ -0,0 +1,2 @@"), "{}", text.text);
        assert!(text.text.contains("+hello"), "{}", text.text);
        std::fs::write(dir.join("bin.dat"), [0u8, 1, 2]).unwrap();
        let binary = untracked_diff(&dir, "bin.dat");
        assert!(binary.text.contains("Binary files"), "{}", binary.text);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn commit_files_and_commit_diff_read_one_commit() {
        use super::{DiffOptions, commit_diff, commit_files};
        let dir = repository("commit-detail");
        commit_named(&dir, "a.txt", "feat: base", "");
        std::fs::write(dir.join("a.txt"), "changed\n").unwrap();
        git(&dir, &["add", "a.txt"]).unwrap();
        git(&dir, &["commit", "-q", "-m", "feat: again"]).unwrap();
        let log = recent_commits(&dir, 1);
        let id = &log[0].id;
        let files = commit_files(&dir, id, false);
        assert_eq!(files.len(), 1, "{files:?}");
        assert_eq!(files[0].path, "a.txt");
        assert_eq!((files[0].add, files[0].del), (1, 1));
        let diff = commit_diff(&dir, id, "a.txt", false, DiffOptions::default());
        assert!(diff.text.contains("+changed"), "{}", diff.text);
        assert!(diff.text.contains("-a.txt"), "{}", diff.text);
        let merge = commit_diff(&dir, id, "a.txt", true, DiffOptions::default());
        assert_eq!(merge.text, "diff --cc a.txt\n");
        let _ = std::fs::remove_dir_all(dir);
    }

    fn bare_remote(name: &str) -> PathBuf {
        let bare = scratch(name);
        git(&bare, &["init", "-q", "--bare"]).unwrap();
        git(&bare, &["symbolic-ref", "HEAD", "refs/heads/main"]).unwrap();
        bare
    }

    /// A repository with one commit, `origin` pointing at `bare`, `main` pushed.
    fn seeded_clone(bare: &Path, name: &str) -> PathBuf {
        let dir = repository(name);
        commit_named(&dir, "a.txt", "chore: init", "");
        git(&dir, &["remote", "add", "origin", bare.to_str().unwrap()]).unwrap();
        git(&dir, &["push", "-q", "-u", "origin", "main"]).unwrap();
        dir
    }

    fn clone_remote(bare: &Path, name: &str) -> PathBuf {
        let dir = scratch(name);
        let output = process::run(
            None,
            &["clone", "-q", bare.to_str().unwrap(), dir.to_str().unwrap()],
            &[],
        )
        .unwrap();
        assert!(
            output.status.success(),
            "clone failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        git(&dir, &["config", "user.email", "c@example.com"]).unwrap();
        git(&dir, &["config", "user.name", "C"]).unwrap();
        dir
    }

    #[test]
    fn fetch_sees_a_new_commit_and_refuses_an_unknown_remote() {
        let bare = bare_remote("fetch-bare");
        let a = seeded_clone(&bare, "fetch-a");
        let b = clone_remote(&bare, "fetch-b");
        commit_named(&b, "b.txt", "feat: from b", "");
        git(&b, &["push", "-q"]).unwrap();

        let said = fetch(&a, None).expect("fetch from the upstream remote");
        assert!(!said.is_empty(), "git output or a short text comes back");
        let remote_head = git(&bare, &["rev-parse", "main"]).unwrap();
        let seen = git(&a, &["rev-parse", "origin/main"]).unwrap();
        assert_eq!(seen.trim(), remote_head.trim(), "the new commit arrived");

        fetch(&a, Some("origin")).expect("an explicit configured remote works");
        let error = fetch(&a, Some("nope")).expect_err("an unknown remote is refused");
        assert!(
            matches!(error, crate::domain::errors::GitError::InvalidState { .. }),
            "{error:?}"
        );
        assert!(
            error.reason().contains("not configured"),
            "{}",
            error.reason()
        );
        let _ = std::fs::remove_dir_all(a);
        let _ = std::fs::remove_dir_all(b);
        let _ = std::fs::remove_dir_all(bare);
    }

    #[test]
    fn pull_fast_forwards_a_clean_branch_behind_its_upstream() {
        let bare = bare_remote("pull-bare");
        let a = seeded_clone(&bare, "pull-a");
        let b = clone_remote(&bare, "pull-b");
        commit_named(&a, "a2.txt", "feat: from a", "");
        git(&a, &["push", "-q"]).unwrap();
        let target = git(&a, &["rev-parse", "HEAD"]).unwrap();

        pull(&b).expect("fast-forward pull");
        assert_eq!(
            git(&b, &["rev-parse", "HEAD"]).unwrap().trim(),
            target.trim()
        );
        let _ = std::fs::remove_dir_all(a);
        let _ = std::fs::remove_dir_all(b);
        let _ = std::fs::remove_dir_all(bare);
    }

    #[test]
    fn pull_refuses_diverged_dirty_and_in_progress_states() {
        use crate::domain::errors::GitError;
        let bare = bare_remote("pull-refuse-bare");
        let a = seeded_clone(&bare, "pull-refuse-a");
        let b = clone_remote(&bare, "pull-refuse-b");

        // Diverged: both sides commit, no merge may be created.
        commit_named(&a, "a2.txt", "feat: from a", "");
        git(&a, &["push", "-q"]).unwrap();
        commit_named(&b, "b2.txt", "feat: local b", "");
        let before = git(&b, &["rev-parse", "HEAD"]).unwrap();
        let error = pull(&b).expect_err("diverged pull is refused");
        assert!(matches!(error, GitError::InvalidState { .. }), "{error:?}");
        assert!(
            error.reason().to_lowercase().contains("fast-forward")
                || error.reason().to_lowercase().contains("diverg"),
            "{}",
            error.reason()
        );
        assert_eq!(
            git(&b, &["rev-parse", "HEAD"]).unwrap(),
            before,
            "no merge commit was made"
        );

        // Dirty working tree.
        std::fs::write(b.join("a.txt"), "dirty").unwrap();
        let error = pull(&b).expect_err("dirty pull is refused");
        assert!(matches!(error, GitError::InvalidState { .. }), "{error:?}");
        assert!(
            error.reason().to_lowercase().contains("working tree")
                || error.reason().to_lowercase().contains("local changes"),
            "{}",
            error.reason()
        );
        git(&b, &["checkout", "--", "a.txt"]).unwrap();

        // A merge in progress.
        std::fs::write(b.join(".git/MERGE_HEAD"), "deadbeef\n").unwrap();
        let error = pull(&b).expect_err("pull during a merge is refused");
        assert!(matches!(error, GitError::InvalidState { .. }), "{error:?}");
        assert!(error.reason().contains("merge"), "{}", error.reason());
        std::fs::remove_file(b.join(".git/MERGE_HEAD")).unwrap();

        // A branch without an upstream.
        let loner = repository("pull-no-upstream");
        commit_named(&loner, "a.txt", "chore: init", "");
        let error = pull(&loner).expect_err("pull without upstream is refused");
        assert!(matches!(error, GitError::InvalidState { .. }), "{error:?}");
        let _ = std::fs::remove_dir_all(loner);
        let _ = std::fs::remove_dir_all(a);
        let _ = std::fs::remove_dir_all(b);
        let _ = std::fs::remove_dir_all(bare);
    }

    #[test]
    fn fetch_refuses_unsafe_remote_names_before_git_sees_them() {
        let bare = bare_remote("unsafe-remote-bare");
        let a = seeded_clone(&bare, "unsafe-remote-a");
        for name in ["--upload-pack=echo", "-o", "bad name", "remote:evil"] {
            let error = fetch(&a, Some(name)).unwrap_err();
            let said = format!("{error:?}");
            assert!(said.contains("unsafe remote"), "{name}: {said}");
        }
        let _ = std::fs::remove_dir_all(bare);
    }

    #[test]
    fn push_updates_the_remote_sets_upstream_and_never_forces() {
        use crate::domain::errors::GitError;
        let bare = bare_remote("push-bare");
        let a = seeded_clone(&bare, "push-a");
        let b = clone_remote(&bare, "push-b");

        // With an upstream (from the clone) a plain push updates the remote.
        commit_named(&b, "b2.txt", "feat: from b", "");
        push(&b).expect("push with upstream");
        assert_eq!(
            git(&bare, &["rev-parse", "main"]).unwrap().trim(),
            git(&b, &["rev-parse", "HEAD"]).unwrap().trim()
        );
        pull(&a).expect("a catches up before its own commit");

        // Without an upstream the new branch is pushed and tracked.
        create_branch(&b, "feat/x").unwrap();
        commit_named(&b, "x.txt", "feat: on x", "");
        push(&b).expect("push a new branch");
        assert_eq!(
            git(&b, &["config", "--get", "branch.feat/x.remote"])
                .unwrap()
                .trim(),
            "origin"
        );
        assert_eq!(
            git(&bare, &["rev-parse", "feat/x"]).unwrap().trim(),
            git(&b, &["rev-parse", "HEAD"]).unwrap().trim()
        );
        git(&b, &["checkout", "-q", "main"]).unwrap();

        // A diverged push is rejected and leaves the remote alone: no force.
        commit_named(&a, "a2.txt", "feat: from a", "");
        push(&a).expect("push a2");
        let remote_before = git(&bare, &["rev-parse", "main"]).unwrap();
        commit_named(&b, "b3.txt", "feat: local b3", "");
        let local_before = git(&b, &["rev-parse", "HEAD"]).unwrap();
        let error = push(&b).expect_err("a diverged push is rejected");
        assert!(matches!(error, GitError::InvalidState { .. }), "{error:?}");
        let reason = error.reason().to_lowercase();
        assert!(
            reason.contains("rejected")
                || reason.contains("fast-forward")
                || reason.contains("fetch first"),
            "{}",
            error.reason()
        );
        assert_eq!(
            git(&bare, &["rev-parse", "main"]).unwrap(),
            remote_before,
            "the remote was not overwritten"
        );
        assert_eq!(
            git(&b, &["rev-parse", "HEAD"]).unwrap(),
            local_before,
            "the local branch was not rewritten"
        );
        fetch(&b, None).unwrap();
        assert_eq!(
            branches(&b).sync_of("main"),
            Some((1, 1)),
            "after fetching both sides have one commit the other lacks"
        );
        let _ = std::fs::remove_dir_all(a);
        let _ = std::fs::remove_dir_all(b);
        let _ = std::fs::remove_dir_all(bare);
    }

    #[test]
    fn working_tree_clean_counts_untracked_files() {
        let dir = repository("clean");
        commit_named(&dir, "a.txt", "feat: base", "");
        assert!(working_tree_clean(&dir));
        std::fs::write(dir.join("new.txt"), "x").unwrap();
        assert!(
            !working_tree_clean(&dir),
            "an untracked file makes the tree dirty"
        );
        std::fs::remove_file(dir.join("new.txt")).unwrap();
        std::fs::write(dir.join("a.txt"), "changed").unwrap();
        assert!(!working_tree_clean(&dir));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn head_pushed_needs_an_upstream_and_no_commits_ahead() {
        let dir = repository("pushed");
        let remote = scratch("pushed-remote");
        git(&remote, &["init", "-q", "--bare"]).unwrap();
        commit_named(&dir, "a.txt", "feat: base", "");
        assert!(!head_pushed(&dir), "no upstream means unknown, not pushed");
        git(&dir, &["remote", "add", "origin", remote.to_str().unwrap()]).unwrap();
        git(&dir, &["push", "-q", "-u", "origin", "main"]).unwrap();
        assert!(head_pushed(&dir), "upstream and ahead == 0");
        commit_named(&dir, "b.txt", "feat: local", "");
        assert!(!head_pushed(&dir), "one commit ahead");
        git(&dir, &["push", "-q"]).unwrap();
        // A remote commit behind us still leaves ahead == 0.
        let other = clone_remote(&remote, "pushed-other");
        commit_named(&other, "c.txt", "feat: other", "");
        git(&other, &["push", "-q"]).unwrap();
        let clone = clone_remote(&remote, "pushed-ahead");
        commit_named(&clone, "d.txt", "feat: clone", "");
        assert!(!head_pushed(&clone), "ahead of its upstream");
        let _ = std::fs::remove_dir_all(dir);
        let _ = std::fs::remove_dir_all(other);
        let _ = std::fs::remove_dir_all(clone);
        let _ = std::fs::remove_dir_all(remote);
    }

    #[test]
    fn stash_push_lists_pops_applies_and_drops() {
        let dir = repository("stash");
        commit_named(&dir, "a.txt", "feat: base", "");
        std::fs::write(dir.join("a.txt"), "changed").unwrap();
        std::fs::write(dir.join("new.txt"), "new").unwrap();
        stash_push(&dir, Some("  my wip  "), false).unwrap();
        // `git stash push` has no trim: the server trims; here the message is
        // already what git stores.
        let list = stashes(&dir);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].index, 0);
        assert_eq!(list[0].id.len(), 40);
        assert!(list[0].message.contains("my wip"), "{:?}", list[0].message);
        assert!(
            dir.join("new.txt").exists(),
            "untracked stays without --include-untracked"
        );
        std::fs::remove_file(dir.join("new.txt")).unwrap();
        stash_apply(&dir, 0).unwrap();
        assert_eq!(stashes(&dir).len(), 1, "apply keeps the entry");
        assert_eq!(
            std::fs::read_to_string(dir.join("a.txt")).unwrap(),
            "changed"
        );
        stash_drop(&dir, 0).unwrap();
        assert!(stashes(&dir).is_empty());
        std::fs::write(dir.join("b.txt"), "b").unwrap();
        stash_push(&dir, None, true).unwrap();
        assert_eq!(stashes(&dir).len(), 1);
        assert!(!dir.join("b.txt").exists(), "untracked is in the stash");
        stash_pop(&dir, 0).unwrap();
        assert!(stashes(&dir).is_empty());
        assert_eq!(std::fs::read_to_string(dir.join("b.txt")).unwrap(), "b");
        std::fs::remove_file(dir.join("b.txt")).unwrap();
        git(&dir, &["checkout", "--", "a.txt"]).unwrap();
        std::fs::write(dir.join("c.txt"), "only untracked").unwrap();
        let refused = stash_push(&dir, None, false).unwrap_err();
        assert!(
            format!("{refused:?}").contains("nothing to stash"),
            "{refused:?}"
        );
        assert!(stashes(&dir).is_empty(), "nothing was stashed");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn reflog_is_newest_first_and_carries_the_action() {
        let dir = repository("reflog");
        commit_named(&dir, "a.txt", "feat: base", "");
        commit_named(&dir, "b.txt", "feat: second", "");
        let entries = reflog(&dir);
        assert!(entries.len() >= 2);
        assert_eq!(entries[0].summary, "feat: second", "{:?}", entries[0]);
        assert!(entries[0].action.contains("commit"), "{:?}", entries[0]);
        assert_eq!(entries[0].id.len(), 40);
        assert_eq!(entries[0].short_id.len(), 7);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn ids_are_validated_as_hex_before_git_sees_them() {
        assert!(valid_commit_id("abcd"));
        assert!(valid_commit_id("0123456789abcdef"));
        assert!(!valid_commit_id("abc"));
        assert!(!valid_commit_id("HEAD~1"));
        assert!(!valid_commit_id("--all"));
        assert!(!valid_commit_id("xyz1"));
        let dir = repository("ids");
        commit_named(&dir, "a.txt", "feat: base", "");
        let head = git(&dir, &["rev-parse", "HEAD"])
            .unwrap()
            .trim()
            .to_string();
        assert_eq!(resolve_commit(&dir, &head), Some(head.clone()));
        assert_eq!(
            resolve_commit(&dir, &head[..7]),
            Some(head.clone()),
            "short ids resolve"
        );
        assert_eq!(resolve_commit(&dir, "deadbeef"), None);
        assert_eq!(resolve_commit(&dir, "HEAD~0"), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn undo_reset_and_ancestry_helpers_work_on_a_small_history() {
        let dir = repository("undo");
        commit_named(&dir, "a.txt", "feat: base", "");
        let base = git(&dir, &["rev-parse", "HEAD"])
            .unwrap()
            .trim()
            .to_string();
        commit_named(&dir, "b.txt", "feat: second", "");
        let second = git(&dir, &["rev-parse", "HEAD"])
            .unwrap()
            .trim()
            .to_string();
        assert_eq!(head_parent_count(&dir), 1);
        assert!(is_ancestor(&dir, &base, "HEAD"));
        assert!(!is_ancestor(&dir, &second, &base));
        undo_last(&dir).unwrap();
        assert_eq!(
            git(&dir, &["rev-parse", "HEAD"]).unwrap().trim(),
            base,
            "HEAD moved back one"
        );
        assert!(
            changes(&dir)
                .iter()
                .any(|file| file.path == "b.txt" && file.is_staged()),
            "the undone commit stays staged"
        );
        assert_eq!(head_parent_count(&dir), 0, "base is a root commit");
        reset_to(&dir, &base, "hard").unwrap();
        reset_to(&dir, &base, "mixed").unwrap();
        reset_to(&dir, &base, "soft").unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn amend_replaces_head_and_cherry_pick_picks_a_commit() {
        let dir = repository("amend");
        commit_named(&dir, "a.txt", "feat: base", "");
        std::fs::write(dir.join("a.txt"), "more").unwrap();
        git(&dir, &["add", "a.txt"]).unwrap();
        let before = git(&dir, &["rev-parse", "HEAD"]).unwrap();
        commit_amend(&dir, "feat: base amended").unwrap();
        let after = git(&dir, &["rev-parse", "HEAD"]).unwrap();
        assert_ne!(before, after, "a new commit id");
        assert_eq!(
            git(&dir, &["log", "-1", "--format=%s"]).unwrap().trim(),
            "feat: base amended"
        );
        assert_eq!(
            git(&dir, &["rev-list", "--count", "HEAD"]).unwrap().trim(),
            "1",
            "still one commit"
        );

        git(&dir, &["checkout", "-q", "-b", "side"]).unwrap();
        commit_named(&dir, "side.txt", "feat: side", "");
        let side = git(&dir, &["rev-parse", "HEAD"])
            .unwrap()
            .trim()
            .to_string();
        git(&dir, &["checkout", "-q", "main"]).unwrap();
        cherry_pick(&dir, &side).unwrap();
        assert_eq!(
            git(&dir, &["log", "-1", "--format=%s"]).unwrap().trim(),
            "feat: side"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_conflicted_cherry_pick_sets_the_marker_and_can_be_aborted() {
        let dir = repository("pick-conflict");
        commit_named(&dir, "a.txt", "feat: base", "");
        git(&dir, &["checkout", "-q", "-b", "side"]).unwrap();
        std::fs::write(dir.join("a.txt"), "side\n").unwrap();
        git(&dir, &["add", "a.txt"]).unwrap();
        git(&dir, &["commit", "-q", "-m", "feat: side change"]).unwrap();
        let side = git(&dir, &["rev-parse", "HEAD"])
            .unwrap()
            .trim()
            .to_string();
        git(&dir, &["checkout", "-q", "main"]).unwrap();
        std::fs::write(dir.join("a.txt"), "main\n").unwrap();
        git(&dir, &["add", "a.txt"]).unwrap();
        git(&dir, &["commit", "-q", "-m", "feat: main change"]).unwrap();
        assert!(cherry_pick(&dir, &side).is_err(), "pick conflicts");
        assert_eq!(operation_in_progress(&dir), Some("cherry-pick"));
        assert!(unmerged_paths(&dir));
        std::fs::write(dir.join("a.txt"), "resolved\n").unwrap();
        git(&dir, &["add", "a.txt"]).unwrap();
        assert!(!unmerged_paths(&dir));
        cherry_pick_continue(&dir).unwrap();
        assert_eq!(operation_in_progress(&dir), None);
        assert_eq!(
            git(&dir, &["log", "-1", "--format=%s"]).unwrap().trim(),
            "feat: side change"
        );

        // And an abort path on a fresh conflict.
        git(&dir, &["checkout", "-q", "-b", "second", "HEAD~1"]).unwrap();
        std::fs::write(dir.join("a.txt"), "second\n").unwrap();
        git(&dir, &["add", "a.txt"]).unwrap();
        git(&dir, &["commit", "-q", "-m", "feat: second change"]).unwrap();
        let second = git(&dir, &["rev-parse", "HEAD"])
            .unwrap()
            .trim()
            .to_string();
        git(&dir, &["checkout", "-q", "main"]).unwrap();
        assert!(cherry_pick(&dir, &second).is_err());
        assert_eq!(operation_in_progress(&dir), Some("cherry-pick"));
        cherry_pick_abort(&dir).unwrap();
        assert_eq!(operation_in_progress(&dir), None);
        assert!(!unmerged_paths(&dir));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_conflicted_stash_pop_keeps_the_entry_and_reset_merge_aborts_it() {
        let dir = repository("stash-conflict");
        commit_named(&dir, "a.txt", "feat: base", "");
        std::fs::write(dir.join("a.txt"), "stashed\n").unwrap();
        stash_push(&dir, Some("wip"), false).unwrap();
        std::fs::write(dir.join("a.txt"), "committed\n").unwrap();
        git(&dir, &["add", "a.txt"]).unwrap();
        git(&dir, &["commit", "-q", "-m", "feat: diverge"]).unwrap();
        assert!(stash_pop(&dir, 0).is_err(), "pop conflicts");
        assert!(unmerged_paths(&dir));
        assert_eq!(stashes(&dir).len(), 1, "the entry stays");
        stash_pop_abort(&dir).unwrap();
        assert!(!unmerged_paths(&dir));
        assert_eq!(stashes(&dir).len(), 1, "the entry still stays");
        assert_eq!(
            std::fs::read_to_string(dir.join("a.txt"))
                .unwrap()
                .replace("\r\n", "\n"),
            "committed\n"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    fn committed_repository(name: &str) -> PathBuf {
        let dir = repository(name);
        std::fs::write(dir.join("a.txt"), "base\n").unwrap();
        git(&dir, &["add", "a.txt"]).unwrap();
        git(&dir, &["commit", "-q", "-m", "chore: base"]).unwrap();
        dir
    }

    fn commit_file(dir: &Path, file: &str, content: &str, message: &str) {
        std::fs::write(dir.join(file), content).unwrap();
        git(dir, &["add", file]).unwrap();
        git(dir, &["commit", "-q", "-m", message]).unwrap();
    }

    fn worktree_count(dir: &Path) -> usize {
        git(dir, &["worktree", "list", "--porcelain"])
            .unwrap()
            .lines()
            .filter(|line| line.starts_with("worktree "))
            .count()
    }

    #[test]
    fn branch_preview_merges_cleanly_fast_forwards_and_cleans_up() {
        let dir = committed_repository("preview-merge-clean");
        git(&dir, &["checkout", "-q", "-b", "side"]).unwrap();
        commit_file(&dir, "side.txt", "s\n", "feat: side");
        let side_id = process::git(&dir, &["rev-parse", "HEAD"]).unwrap();
        git(&dir, &["checkout", "-q", "main"]).unwrap();
        let head = process::git(&dir, &["rev-parse", "HEAD"]).unwrap();
        assert_eq!(worktree_count(&dir), 1);

        let preview = branch_preview(&dir, "merge", "side").unwrap();
        assert_eq!(preview.kind, "merge");
        assert_eq!(preview.source, "side");
        assert_eq!(preview.head.trim(), head.trim());
        assert_eq!(preview.source_id, side_id.trim());
        assert_eq!(preview.commits.len(), 1);
        assert_eq!(preview.commits[0].summary, "feat: side");
        assert_eq!(preview.commits[0].short_id, &side_id.trim()[..7]);
        assert!(preview.fast_forward);
        assert!(preview.conflicts.is_empty());
        assert!(preview.can_execute);
        assert_eq!(worktree_count(&dir), 1, "the preview worktree is gone");
        assert_eq!(
            process::git(&dir, &["rev-parse", "HEAD"]).unwrap(),
            head,
            "the real HEAD never moved"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn branch_preview_reports_merge_conflicts_and_still_cleans_up() {
        let dir = committed_repository("preview-merge-conflict");
        git(&dir, &["checkout", "-q", "-b", "side"]).unwrap();
        commit_file(&dir, "a.txt", "side\n", "feat: side change");
        git(&dir, &["checkout", "-q", "main"]).unwrap();
        commit_file(&dir, "a.txt", "main\n", "feat: main change");

        let preview = branch_preview(&dir, "merge", "side").unwrap();
        assert_eq!(preview.conflicts, vec!["a.txt".to_string()]);
        assert!(!preview.can_execute);
        assert!(!preview.fast_forward);
        assert_eq!(preview.commits.len(), 1);
        assert_eq!(worktree_count(&dir), 1, "cleanup on conflict");
        assert_eq!(
            std::fs::read_to_string(dir.join("a.txt")).unwrap(),
            "main\n",
            "the real worktree is untouched"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn branch_preview_rebases_cleanly_and_lists_head_commits() {
        let dir = committed_repository("preview-rebase-clean");
        git(&dir, &["checkout", "-q", "-b", "side"]).unwrap();
        commit_file(&dir, "side.txt", "s\n", "feat: side");
        git(&dir, &["checkout", "-q", "main"]).unwrap();
        commit_file(&dir, "main.txt", "m\n", "feat: main only");

        let preview = branch_preview(&dir, "rebase", "side").unwrap();
        assert_eq!(preview.kind, "rebase");
        assert_eq!(preview.commits.len(), 1);
        assert_eq!(preview.commits[0].summary, "feat: main only");
        assert!(preview.conflicts.is_empty());
        assert!(preview.can_execute);
        assert!(!preview.fast_forward);
        assert_eq!(worktree_count(&dir), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn branch_preview_reports_rebase_conflicts_and_cleans_up() {
        let dir = committed_repository("preview-rebase-conflict");
        git(&dir, &["checkout", "-q", "-b", "side"]).unwrap();
        commit_file(&dir, "a.txt", "side\n", "feat: side change");
        git(&dir, &["checkout", "-q", "main"]).unwrap();
        commit_file(&dir, "a.txt", "main\n", "feat: main change");

        let preview = branch_preview(&dir, "rebase", "side").unwrap();
        assert_eq!(preview.conflicts, vec!["a.txt".to_string()]);
        assert!(!preview.can_execute);
        assert_eq!(worktree_count(&dir), 1, "cleanup on rebase conflict");
        assert!(
            !process::git(&dir, &["status", "--porcelain=v1"])
                .unwrap()
                .contains("a.txt"),
            "the real worktree stays clean"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn operation_state_follows_a_merge_through_continue() {
        let dir = committed_repository("operation-merge");
        git(&dir, &["checkout", "-q", "-b", "side"]).unwrap();
        commit_file(&dir, "a.txt", "side\n", "feat: side change");
        let side_id = process::git(&dir, &["rev-parse", "HEAD"]).unwrap();
        git(&dir, &["checkout", "-q", "main"]).unwrap();
        commit_file(&dir, "a.txt", "main\n", "feat: main change");

        assert!(merge_branch(&dir, side_id.trim()).is_err(), "conflict");
        let state = operation_state(&dir).expect("a merge is open");
        assert_eq!(state.kind, "merge");
        // Merging a peeled id leaves "Merge commit …" in MERGE_MSG, so the
        // best-effort source falls back to the short MERGE_HEAD.
        assert_eq!(state.source.as_deref(), Some(&side_id.trim()[..7]));
        assert_eq!(state.conflicts, vec!["a.txt".to_string()]);
        assert!(!state.can_continue);
        assert_eq!(unmerged_file_list(&dir), vec!["a.txt".to_string()]);
        assert!(operation_continue(&dir).is_err(), "unresolved conflicts");

        std::fs::write(dir.join("a.txt"), "resolved\n").unwrap();
        stage(&dir, &["a.txt".to_string()]).unwrap();
        let state = operation_state(&dir).expect("still open");
        assert!(state.can_continue);
        assert!(state.conflicts.is_empty());
        operation_continue(&dir).unwrap();
        assert!(operation_state(&dir).is_none());
        assert_eq!(head_parent_count(&dir), 2, "the merge commit landed");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn operation_abort_ends_a_merge_and_a_rebase() {
        let dir = committed_repository("operation-abort-merge");
        git(&dir, &["checkout", "-q", "-b", "side"]).unwrap();
        commit_file(&dir, "a.txt", "side\n", "feat: side change");
        let side_id = process::git(&dir, &["rev-parse", "HEAD"]).unwrap();
        git(&dir, &["checkout", "-q", "main"]).unwrap();
        commit_file(&dir, "a.txt", "main\n", "feat: main change");
        let before = process::git(&dir, &["rev-parse", "HEAD"]).unwrap();

        assert!(merge_branch(&dir, side_id.trim()).is_err());
        assert!(operation_state(&dir).is_some());
        operation_abort(&dir).unwrap();
        assert!(operation_state(&dir).is_none());
        assert_eq!(process::git(&dir, &["rev-parse", "HEAD"]).unwrap(), before);
        assert_eq!(
            std::fs::read_to_string(dir.join("a.txt"))
                .unwrap()
                .replace("\r\n", "\n"),
            "main\n"
        );
        let _ = std::fs::remove_dir_all(&dir);

        // Rebase: conflict, then abort restores main.
        let dir = committed_repository("operation-abort-rebase");
        git(&dir, &["checkout", "-q", "-b", "side"]).unwrap();
        commit_file(&dir, "a.txt", "side\n", "feat: side change");
        let side_id = process::git(&dir, &["rev-parse", "HEAD"]).unwrap();
        git(&dir, &["checkout", "-q", "main"]).unwrap();
        commit_file(&dir, "a.txt", "main\n", "feat: main change");
        let before = process::git(&dir, &["rev-parse", "HEAD"]).unwrap();

        assert!(rebase_branch(&dir, side_id.trim()).is_err());
        let state = operation_state(&dir).expect("a rebase is open");
        assert_eq!(state.kind, "rebase");
        assert_eq!(state.source.as_deref(), Some(&side_id.trim()[..7]));
        assert_eq!(state.conflicts, vec!["a.txt".to_string()]);
        operation_abort(&dir).unwrap();
        assert!(operation_state(&dir).is_none());
        assert_eq!(process::git(&dir, &["rev-parse", "HEAD"]).unwrap(), before);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn operation_state_continues_a_rebase_onto_the_source() {
        let dir = committed_repository("operation-rebase");
        git(&dir, &["checkout", "-q", "-b", "side"]).unwrap();
        commit_file(&dir, "a.txt", "side\n", "feat: side change");
        let side_id = process::git(&dir, &["rev-parse", "HEAD"]).unwrap();
        git(&dir, &["checkout", "-q", "main"]).unwrap();
        commit_file(&dir, "a.txt", "main\n", "feat: main change");

        assert!(rebase_branch(&dir, side_id.trim()).is_err());
        assert_eq!(
            operation_state(&dir).map(|state| state.kind),
            Some("rebase".to_string())
        );
        std::fs::write(dir.join("a.txt"), "resolved\n").unwrap();
        stage(&dir, &["a.txt".to_string()]).unwrap();
        operation_continue(&dir).unwrap();
        assert!(operation_state(&dir).is_none());
        assert!(
            is_ancestor(&dir, side_id.trim(), "HEAD"),
            "HEAD now sits on the rebase source"
        );
        assert_eq!(
            process::git(&dir, &["log", "-1", "--format=%s"])
                .unwrap()
                .trim(),
            "feat: main change"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn working_tree_changes_lists_modified_and_untracked_paths() {
        let dir = committed_repository("wt-changes");
        std::fs::write(dir.join("a.txt"), "changed\n").unwrap();
        std::fs::write(dir.join("new.txt"), "new\n").unwrap();
        assert_eq!(
            working_tree_changes(&dir),
            vec!["a.txt".to_string(), "new.txt".to_string()]
        );
        assert!(working_tree_changes(&dir).len() == 2);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// `main` and `side` both changed `a.txt` differently: merging leaves
    /// stages 1..3 for it and nothing else unmerged.
    fn conflict_repository(name: &str) -> PathBuf {
        let dir = committed_repository(name);
        git(&dir, &["checkout", "-q", "-b", "side"]).unwrap();
        commit_file(&dir, "a.txt", "side\n", "feat: side");
        git(&dir, &["checkout", "-q", "main"]).unwrap();
        commit_file(&dir, "a.txt", "main\n", "feat: main");
        let out = process::run(Some(&dir), &["merge", "--no-edit", "side"], &[]).unwrap();
        assert!(!out.status.success(), "the merge must conflict");
        dir
    }

    fn blob_text(dir: &Path, sha: &str) -> String {
        process::git(dir, &["cat-file", "-p", sha]).unwrap()
    }

    #[test]
    fn conflict_stages_reads_base_ours_and_theirs_from_the_index() {
        let dir = conflict_repository("stages");
        let stages = conflict_stages(&dir, "a.txt");
        assert_eq!(blob_text(&dir, stages.base.as_deref().unwrap()), "base\n");
        assert_eq!(blob_text(&dir, stages.ours.as_deref().unwrap()), "main\n");
        assert_eq!(blob_text(&dir, stages.theirs.as_deref().unwrap()), "side\n");
        assert_eq!(stages.mode, "100644");
        let none = conflict_stages(&dir, "b.txt");
        assert_eq!((none.base, none.ours, none.theirs), (None, None, None));
        assert_eq!(none.mode, "100644");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn stage_content_writes_blob_and_worktree_with_the_ours_mode() {
        let dir = committed_repository("stage-content");
        // An executable conflict: the mode of stage 2 travels with the entry.
        git(&dir, &["update-index", "--chmod=+x", "a.txt"]).unwrap();
        git(&dir, &["commit", "-q", "-m", "chore: exec"]).unwrap();
        git(&dir, &["checkout", "-q", "-b", "side"]).unwrap();
        commit_file(&dir, "a.txt", "side\n", "feat: side");
        git(&dir, &["checkout", "-q", "main"]).unwrap();
        commit_file(&dir, "a.txt", "main\n", "feat: main");
        let _ = process::run(Some(&dir), &["merge", "--no-edit", "side"], &[]).unwrap();
        assert!(unmerged_paths(&dir));
        assert_eq!(conflict_stages(&dir, "a.txt").mode, "100755");

        stage_content(&dir, "a.txt", Some("resolved\n")).unwrap();
        assert!(!unmerged_paths(&dir), "the path is no longer unmerged");
        assert_eq!(
            std::fs::read_to_string(dir.join("a.txt")).unwrap(),
            "resolved\n",
            "the work tree follows the index"
        );
        assert_eq!(
            git(&dir, &["ls-files", "-s", "--", "a.txt"])
                .unwrap()
                .trim(),
            format!(
                "100755 {} 0\ta.txt",
                git(&dir, &["rev-parse", ":a.txt"]).unwrap().trim()
            )
        );
        assert_eq!(
            git(&dir, &["show", ":a.txt"]).unwrap(),
            "resolved\n",
            "staged content is the resolution, not the work-tree copy"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn stage_content_without_content_removes_the_entry_and_the_file() {
        let dir = conflict_repository("stage-delete");
        stage_content(&dir, "a.txt", None).unwrap();
        assert!(!dir.join("a.txt").exists(), "the work-tree file is gone");
        assert!(!unmerged_paths(&dir));
        assert!(
            git(&dir, &["ls-files", "--", "a.txt"])
                .unwrap()
                .trim()
                .is_empty(),
            "nothing in the index"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn stage_content_refuses_unsafe_paths() {
        let dir = conflict_repository("stage-unsafe");
        let error = stage_content(&dir, "../escape.txt", Some("x")).unwrap_err();
        assert!(error.to_string().contains("unsafe path"), "{error}");
        assert!(stage_content(&dir, "/abs.txt", None).is_err());
        assert!(stage_side(&dir, "../a.txt", "ours").is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn stage_side_takes_ours_or_theirs_into_worktree_and_index() {
        let dir = conflict_repository("stage-side");
        stage_side(&dir, "a.txt", "theirs").unwrap();
        assert!(!unmerged_paths(&dir));
        assert_eq!(
            std::fs::read_to_string(dir.join("a.txt"))
                .unwrap()
                .replace("\r\n", "\n"),
            "side\n"
        );
        assert_eq!(git(&dir, &["show", ":a.txt"]).unwrap(), "side\n");
        let _ = std::fs::remove_dir_all(dir);

        let dir = conflict_repository("stage-side-ours");
        stage_side(&dir, "a.txt", "ours").unwrap();
        assert!(!unmerged_paths(&dir));
        assert_eq!(
            std::fs::read_to_string(dir.join("a.txt"))
                .unwrap()
                .replace("\r\n", "\n"),
            "main\n"
        );
        assert_eq!(git(&dir, &["show", ":a.txt"]).unwrap(), "main\n");
        assert!(stage_side(&dir, "a.txt", "both").is_err(), "unknown side");
        let _ = std::fs::remove_dir_all(dir);
    }

    fn delete_conflict_repository(name: &str) -> PathBuf {
        // `side` deletes a.txt, `main` changes it: the merge has no stage 3.
        let dir = committed_repository(name);
        git(&dir, &["checkout", "-q", "-b", "side"]).unwrap();
        git(&dir, &["rm", "-q", "a.txt"]).unwrap();
        git(&dir, &["commit", "-q", "-m", "chore: remove a"]).unwrap();
        git(&dir, &["checkout", "-q", "main"]).unwrap();
        commit_file(&dir, "a.txt", "main\n", "feat: main");
        let out = process::run(Some(&dir), &["merge", "--no-edit", "side"], &[]).unwrap();
        assert!(!out.status.success());
        dir
    }

    #[test]
    fn stage_side_of_a_deleted_side_removes_the_file_and_entry() {
        let dir = delete_conflict_repository("stage-side-delete");
        let stages = conflict_stages(&dir, "a.txt");
        assert_eq!(stages.theirs, None, "theirs deleted the file");
        assert!(stages.ours.is_some());
        stage_side(&dir, "a.txt", "theirs").unwrap();
        assert!(!unmerged_paths(&dir));
        assert!(!dir.join("a.txt").exists());
        assert!(
            git(&dir, &["ls-files", "--", "a.txt"])
                .unwrap()
                .trim()
                .is_empty()
        );
        let _ = std::fs::remove_dir_all(dir);

        let dir = delete_conflict_repository("stage-side-delete-content");
        stage_content(&dir, "a.txt", None).unwrap();
        assert!(!dir.join("a.txt").exists());
        assert!(!unmerged_paths(&dir));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn worktree_unresolvable_flags_binary_and_oversize_files() {
        let dir = committed_repository("unresolvable");
        std::fs::write(dir.join("bin.dat"), b"a\0b").unwrap();
        std::fs::write(dir.join("big.txt"), vec![b'x'; 32]).unwrap();
        assert_eq!(worktree_unresolvable(&dir, "bin.dat", 1024), (true, false));
        assert_eq!(worktree_unresolvable(&dir, "big.txt", 16), (false, true));
        assert_eq!(worktree_unresolvable(&dir, "a.txt", 16), (false, false));
        assert_eq!(
            worktree_unresolvable(&dir, "missing.txt", 16),
            (false, false)
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A linear history of `count` commits where commit number `first_bad`
    /// (1-based) flips a file from "good" to "bad" — enough to bisect.
    fn bisect_repository(name: &str) -> (PathBuf, String, String) {
        let dir = repository(name);
        for index in 1..=8 {
            let content = if index >= 4 { "bad" } else { "good" };
            std::fs::write(dir.join("a.txt"), format!("{content} {index}\n")).unwrap();
            git(&dir, &["add", "a.txt"]).unwrap();
            git(&dir, &["commit", "-q", "-m", &format!("c{index}")]).unwrap();
        }
        let good = process::git(&dir, &["rev-parse", "HEAD~7"]).unwrap();
        let bad = process::git(&dir, &["rev-parse", "HEAD"]).unwrap();
        (dir, good.trim().to_string(), bad.trim().to_string())
    }

    #[test]
    fn bisect_start_marks_state_and_walks_to_the_first_bad_commit() {
        let (dir, good, bad) = bisect_repository("bisect-start");
        assert!(bisect_state(&dir, None).is_none(), "no bisect yet");

        let started = bisect_start(&dir, &good, &bad).unwrap();
        assert_eq!(started.steps_left, Some(2), "{started:?}");
        assert!(!started.finished());

        let state = bisect_state(&dir, Some(&started)).expect("bisect runs");
        assert!(state.running);
        assert_eq!(state.original.as_deref(), Some("main"));
        assert_eq!(state.steps_left, Some(2));
        assert!(state.first_bad.is_none());
        let current = state.current.expect("a checked-out commit");
        assert_eq!(current.summary, "c4", "the middle commit is checked out");
        assert_eq!(current.short_id.len(), 7);
        assert_ne!(current.id, good, "not the good end");
        assert_ne!(current.id, bad, "not the bad end");
        // HEAD is detached while git bisects and the markers exist.
        assert!(
            process::git(&dir, &["symbolic-ref", "--short", "HEAD"]).is_err(),
            "detached HEAD while bisecting"
        );
        assert_eq!(operation_in_progress(&dir), Some("bisect"));

        // c4 is bad: the bad half is between c1 (good) and c4, so the next
        // checked-out candidate is c3.
        let marked = bisect_mark(&dir, Verdict::Bad).unwrap();
        assert_eq!(marked.steps_left, Some(1), "{marked:?}");
        let state = bisect_state(&dir, Some(&marked)).expect("still running");
        assert!(state.running);
        assert_eq!(
            state.current.as_ref().map(|commit| commit.summary.as_str()),
            Some("c3"),
            "c3 is tested next"
        );

        // c3 is good, so git settles on c4.
        let marked = bisect_mark(&dir, Verdict::Good).unwrap();
        assert!(marked.finished(), "{marked:?}");
        assert_eq!(
            marked.first_bad.as_ref().map(|c| c.summary.as_str()),
            Some("")
        );
        let state = bisect_state(&dir, Some(&marked)).expect("settled, markers stay");
        assert!(!state.running);
        let first_bad = state.first_bad.expect("the culprit from BISECT_LOG");
        assert_eq!(first_bad.summary, "c4");
        assert_eq!(state.steps_left, None, "no step count once git settled");
        assert_eq!(state.original.as_deref(), Some("main"));
        // Git leaves the markers and the detached HEAD until reset.
        assert!(dir.join(".git/BISECT_START").exists());
        assert!(dir.join(".git/BISECT_LOG").exists());
        assert_eq!(
            operation_in_progress(&dir),
            Some("bisect"),
            "markers stay until reset"
        );
        // The settled state derives from the log alone after a restart.
        let restarted = bisect_state(&dir, None).expect("still known from markers");
        assert!(!restarted.running);
        assert_eq!(
            restarted.first_bad.map(|c| c.summary),
            Some("c4".to_string())
        );

        bisect_reset(&dir).unwrap();
        assert!(
            bisect_state(&dir, None).is_none(),
            "reset removes BISECT_START and BISECT_LOG"
        );
        assert_eq!(operation_in_progress(&dir), None);
        assert_eq!(
            process::git(&dir, &["symbolic-ref", "--short", "HEAD"])
                .unwrap()
                .trim(),
            "main",
            "reset returns to the original branch"
        );
        assert_eq!(
            process::git(&dir, &["rev-parse", "HEAD"]).unwrap().trim(),
            bad,
            "HEAD is back at the commit the bisect started from"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn bisect_skip_moves_off_the_checked_out_commit_and_is_logged() {
        let (dir, good, bad) = bisect_repository("bisect-skip");
        let started = bisect_start(&dir, &good, &bad).unwrap();
        let first = bisect_state(&dir, Some(&started))
            .and_then(|state| state.current)
            .expect("a candidate");
        let skipped = bisect_skip(&dir).unwrap();
        assert!(!skipped.finished(), "a skip still leaves a bisect to run");
        let state = bisect_state(&dir, Some(&skipped)).expect("still running");
        assert!(state.running);
        let next = state.current.expect("a candidate");
        assert_ne!(
            next.id, first.id,
            "skip checks out another candidate: {} vs {}",
            next.summary, first.summary
        );
        let log = std::fs::read_to_string(dir.join(".git/BISECT_LOG")).unwrap();
        assert!(
            log.contains(&format!("# skip: [{}]", first.id)),
            "the skipped commit is logged: {log}"
        );
        bisect_reset(&dir).unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn bisect_state_reads_a_bisect_started_outside_the_session() {
        let (dir, good, bad) = bisect_repository("bisect-external");
        // `git bisect start` run in a terminal: no session parse exists yet.
        let output = process::run(
            Some(&dir),
            &["bisect", "start", &bad, &good],
            &[("LC_ALL", "C")],
        )
        .unwrap();
        assert!(output.status.success());
        let state = bisect_state(&dir, None).expect("markers found");
        assert!(state.running, "external bisect is detected");
        assert_eq!(state.original.as_deref(), Some("main"));
        assert_eq!(
            state.steps_left, None,
            "git does not store the count; unknown after a restart"
        );
        assert!(state.current.is_some());
        assert!(state.first_bad.is_none());
        bisect_reset(&dir).unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn bisect_commands_surface_git_refusals_and_dirty_checkouts() {
        let (dir, good, bad) = bisect_repository("bisect-refusals");
        // Marking without a bisect is git's refusal.
        let error = bisect_mark(&dir, Verdict::Good).unwrap_err();
        assert!(
            error.reason().contains("git bisect start"),
            "{}",
            error.reason()
        );

        bisect_start(&dir, &good, &bad).unwrap();
        // A dirty file on the commit git wants to check out makes marking
        // fail at git's own checkout; the refusal carries git's words.
        std::fs::write(dir.join("a.txt"), "dirty\n").unwrap();
        let error = bisect_mark(&dir, Verdict::Good).unwrap_err();
        assert!(
            error.reason().contains("local changes"),
            "{}",
            error.reason()
        );
        assert_eq!(
            operation_in_progress(&dir),
            Some("bisect"),
            "the bisect stays open after a refused mark"
        );
        git(&dir, &["checkout", "--", "a.txt"]).unwrap();
        bisect_mark(&dir, Verdict::Good).unwrap();
        bisect_reset(&dir).unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn resolve_branch_sees_local_and_remote_refs_and_refuses_unsafe_names() {
        let dir = committed_repository("resolve-branch");
        let head = process::git(&dir, &["rev-parse", "HEAD"]).unwrap();
        assert_eq!(
            resolve_branch(&dir, "main").unwrap().as_deref(),
            Some(head.trim())
        );
        git(&dir, &["update-ref", "refs/remotes/origin/topic", "HEAD"]).unwrap();
        assert_eq!(
            resolve_branch(&dir, "origin/topic").unwrap().as_deref(),
            Some(head.trim())
        );
        assert!(resolve_branch(&dir, "nope").unwrap().is_none());
        assert!(resolve_branch(&dir, "--upload-pack=echo").is_err());
        assert!(resolve_branch(&dir, "HEAD~1").is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
