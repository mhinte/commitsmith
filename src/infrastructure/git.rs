//! What the skeleton and the composer ask git: where are we, on which branch,
//! and what did the last commits look like?

use std::path::{Path, PathBuf};

use crate::application::repo::RepoInfo;
use crate::domain::commit;
use crate::domain::history::{PastCommit, clean_body};
use crate::infrastructure::process;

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

    use super::{open, recent_commits};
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
}
