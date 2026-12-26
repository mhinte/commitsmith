//! The one git question the skeleton asks: where are we, and on which branch?

use std::path::{Path, PathBuf};

use crate::application::repo::RepoInfo;
use crate::infrastructure::process;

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

    use super::open;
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
}
