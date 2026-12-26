//! What the skeleton and the composer ask git: where are we, on which branch,
//! and what did the last commits look like?

use std::path::{Path, PathBuf};

use crate::application::repo::RepoInfo;
use crate::domain::commit;
use crate::domain::errors::GitError;
use crate::domain::history::{PastCommit, clean_body};
use crate::domain::workspace::{BranchOverview, ChangedFile, parse_branch_overview, parse_status};
use crate::infrastructure::process;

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

/// What `git status` reports, as the files list shows it.
pub fn changes(root: &Path) -> Vec<ChangedFile> {
    let text = process::git(
        root,
        &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
    )
    .unwrap_or_default();
    parse_status(&text)
}

/// The diff of one file, staged or unstaged; empty when git has nothing to say.
pub fn diff_for(root: &Path, path: &str, staged: bool) -> String {
    let args: Vec<&str> = if staged {
        vec![
            "diff",
            "--cached",
            "--no-color",
            "--no-ext-diff",
            "--",
            path,
        ]
    } else {
        vec!["diff", "--no-color", "--no-ext-diff", "--", path]
    };
    process::git(root, &args).unwrap_or_default()
}

/// Checks out `name`; a remote row is handed over by its short name, so git
/// creates the tracking branch itself.
pub fn checkout(root: &Path, name: &str) -> Result<(), GitError> {
    process::git(root, &["checkout", name]).map(|_| ())
}

/// Creates `name` at `HEAD` and switches to it.
pub fn create_branch(root: &Path, name: &str) -> Result<(), GitError> {
    process::git(root, &["checkout", "-b", name]).map(|_| ())
}

/// True when the repository has a commit to reset to.
pub fn has_head(root: &Path) -> bool {
    process::succeeds(root, &["rev-parse", "--verify", "--quiet", "HEAD"])
}

/// Stages the given paths (`add -A`: both sides of a move, deletions too).
pub fn stage(root: &Path, paths: &[String]) -> Result<(), GitError> {
    let mut args = vec!["add", "-A", "--"];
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
        vec!["reset", "-q"]
    } else {
        vec!["rm", "--cached", "-r", "-q"]
    };
    args.push("--");
    args.extend(paths.iter().map(String::as_str));
    process::git(root, &args).map(|_| ())
}

/// The last `limit` commits of `HEAD`, newest first; empty without a `HEAD`.
pub fn recent_commits(root: &Path, limit: usize) -> Vec<PastCommit> {
    if limit == 0 {
        return Vec::new();
    }
    let count = limit.to_string();
    let text = process::git(
        root,
        &[
            "log",
            "--no-color",
            "--no-show-signature",
            "--date=short",
            "-n",
            count.as_str(),
            "--format=%H%x1f%h%x1f%an%x1f%ad%x1f%s%x1f%P%x1f%b%x1e",
        ],
    )
    .unwrap_or_default();
    parse_log(&text)
}

/// Splits what `git log` printed into the commits the reuse list shows.
pub fn parse_log(text: &str) -> Vec<PastCommit> {
    let mut commits = Vec::new();
    for record in text.split('\u{1e}') {
        let record = record.trim_start_matches('\n');
        if record.trim().is_empty() {
            continue;
        }
        let fields: Vec<&str> = record.splitn(7, '\u{1f}').collect();
        if fields.len() != 7 {
            continue;
        }
        let (id, short, author, date, raw, parents, body) = (
            fields[0], fields[1], fields[2], fields[3], fields[4], fields[5], fields[6],
        );
        let parsed = commit::parse(raw);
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
            files: Vec::new(),
            merge: parents.split_whitespace().count() > 1,
        });
    }
    commits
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

    use super::{
        branches, changes, checkout, create_branch, diff_for, open, recent_commits, stage, unstage,
    };
    use crate::domain::workspace::FileState;
    use crate::infrastructure::process::git;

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
    fn a_fresh_repository_reports_its_branch() {
        let dir = repository("branch");
        let info = open(&dir).expect("a repository is found");
        assert_eq!(info.branch, "main");
        assert_eq!(info.root, dir.canonicalize().unwrap());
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
}
