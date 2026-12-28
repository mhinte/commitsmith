//! Which repositories the server may open: an allowlist, never a free path.

use std::path::{Path, PathBuf};

use commitsmith_core::application::repo::RepoInfo;
use commitsmith_core::infrastructure::git;

use crate::api::RepoEntryDto;

/// The repository list is fixed for the run: the flag named it.
pub const LOCK_FLAG: &str = "started with --repos";
/// The repository list is fixed for the run: the project file named it.
pub const LOCK_PROJECT: &str = "project config lists repositories";

/// Why the repository list cannot be edited, if it cannot.
pub fn startup_repos_lock(flag_given: bool, project_lists_repos: bool) -> Option<&'static str> {
    if flag_given {
        Some(LOCK_FLAG)
    } else if project_lists_repos {
        Some(LOCK_PROJECT)
    } else {
        None
    }
}

/// The repository at `path` — but only when `path` is its root. A listed
/// subdirectory of a repository must never open the enclosing repository:
/// git would walk up and the allowlist would have been checked against the
/// wrong directory.
pub fn root_at(path: &Path) -> Option<RepoInfo> {
    let target = canonical(path)?;
    let info = git::open(path)?;
    (canonical(&info.root)? == target).then_some(info)
}

/// A fixed list of allowed repositories. Paths are compared canonically, so
/// `..`, symlinks and Windows spellings cannot leave the list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AllowList {
    entries: Vec<PathBuf>,
}

impl AllowList {
    /// Builds the list; a leading `~` is expanded with the home directory.
    pub fn new(raw: &[String]) -> Self {
        Self {
            entries: raw.iter().map(|path| expand(path)).collect(),
        }
    }

    pub fn entries(&self) -> &[PathBuf] {
        &self.entries
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// True when `path` resolves to the same directory as an entry.
    pub fn allows(&self, path: &Path) -> bool {
        let Some(target) = canonical(path) else {
            return false;
        };
        self.entries
            .iter()
            .filter_map(|entry| canonical(entry))
            .any(|entry| entry == target)
    }

    /// Adds a repository root unless an equivalent entry is already listed.
    /// Returns true when the list changed.
    pub fn insert(&mut self, path: &Path) -> bool {
        if self.allows(path) {
            return false;
        }
        let entry = canonical(path).unwrap_or_else(|| path.to_path_buf());
        self.entries.push(entry);
        true
    }

    /// True when `path` names an entry, also a missing one that cannot be
    /// canonicalized (so a broken entry stays removable).
    pub fn contains(&self, path: &Path) -> bool {
        if self.allows(path) {
            return true;
        }
        let target = canonical(path);
        self.entries
            .iter()
            .any(|entry| match (&target, canonical(entry)) {
                (Some(target), Some(entry)) => target == &entry,
                _ => entry == path,
            })
    }

    /// Removes the entry that resolves to `path`; true when one was removed.
    pub fn remove(&mut self, path: &Path) -> bool {
        let target = canonical(path);
        let before = self.entries.len();
        self.entries
            .retain(|entry| match (&target, canonical(entry)) {
                (Some(target), Some(entry)) => target != &entry,
                _ => entry != path,
            });
        self.entries.len() != before
    }

    /// What `GET /api/repos` shows: every entry checked with `git::open`; a
    /// non-repository is listed with its error instead of disappearing.
    pub fn describe(&self, open_root: Option<&Path>) -> Vec<RepoEntryDto> {
        let open = open_root.and_then(canonical);
        self.entries
            .iter()
            .map(|entry| {
                let name = entry
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| entry.display().to_string());
                match root_at(entry) {
                    Some(info) => RepoEntryDto {
                        name,
                        path: entry.display().to_string(),
                        branch: Some(info.branch),
                        open: open.is_some() && canonical(&info.root) == open,
                        error: None,
                    },
                    None => RepoEntryDto {
                        name,
                        path: entry.display().to_string(),
                        branch: None,
                        open: false,
                        error: Some(
                            if !entry.exists() {
                                "path does not exist"
                            } else if git::open(entry).is_some() {
                                "not a git repository root"
                            } else {
                                "not a git repository"
                            }
                            .to_string(),
                        ),
                    },
                }
            })
            .collect()
    }
}

/// Expands a leading `~` with the user's home directory.
pub(crate) fn expand(raw: &str) -> PathBuf {
    if raw == "~" {
        if let Some(home) = home() {
            return home;
        }
    }
    for prefix in ["~/", "~\\"] {
        if let Some(rest) = raw.strip_prefix(prefix) {
            if let Some(home) = home() {
                return home.join(rest);
            }
        }
    }
    PathBuf::from(raw)
}

/// The home directory the config and the browse defaults use (`HOME`, else
/// `USERPROFILE`).
pub fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

/// `canonicalize` on both sides is what makes the comparison safe: `..` and
/// symlinks are resolved before anything is compared.
fn canonical(path: &Path) -> Option<PathBuf> {
    std::fs::canonicalize(path).ok()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use commitsmith_core::infrastructure::process::git;

    use super::{AllowList, expand};

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "commitsmith-repos-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_nanos())
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn repo(name: &str) -> PathBuf {
        let dir = scratch(name);
        git(&dir, &["init", "-q", "-b", "main"]).unwrap();
        dir
    }

    #[test]
    fn only_listed_paths_are_allowed_however_they_are_written() {
        let dir = repo("allow");
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let raw = vec![dir.display().to_string()];
        let list = AllowList::new(&raw);
        assert!(list.allows(&dir));
        assert!(list.allows(&dir.join(".")));
        assert!(list.allows(&dir.join("sub").join("..")));
        assert!(!list.allows(&dir.join("..")), "the parent is not the entry");
        assert!(!list.allows(&scratch("elsewhere")));
        assert!(
            !AllowList::default().allows(&dir),
            "empty list, nothing open"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_symlink_does_not_leave_the_list() {
        let dir = repo("link-target");
        let link_parent = scratch("link-parent");
        let link = link_parent.join("alias");
        let made = {
            #[cfg(unix)]
            {
                std::os::unix::fs::symlink(&dir, &link).is_ok()
            }
            #[cfg(not(unix))]
            {
                false
            }
        };
        if made {
            let list = AllowList::new(&[link.display().to_string()]);
            assert!(
                list.allows(&dir),
                "a symlink to a listed repository opens the repository"
            );
            let only_dir = AllowList::new(&[dir.display().to_string()]);
            assert!(only_dir.allows(&link), "and the other way round");
        }
        let _ = std::fs::remove_dir_all(dir);
        let _ = std::fs::remove_dir_all(link_parent);
    }

    #[test]
    fn a_tilde_expands_with_the_home_directory() {
        let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))
        else {
            return;
        };
        let home = PathBuf::from(home);
        assert_eq!(expand("~"), home);
        assert_eq!(expand("~/repos/a"), home.join("repos/a"));
        assert_eq!(expand("/abs/path"), PathBuf::from("/abs/path"));
    }

    #[test]
    fn broken_entries_are_contained_and_removable_by_their_own_path() {
        let missing = scratch("missing-entry").join("gone");
        let mut list = AllowList::new(&[missing.display().to_string()]);
        assert!(list.contains(&missing));
        assert!(list.remove(&missing));
        assert!(list.is_empty());
        assert!(!list.remove(&missing));
    }

    #[test]
    fn the_list_shows_non_repositories_with_an_error_and_marks_the_open_one() {
        let good = repo("good");
        let bad = scratch("bad");
        let list = AllowList::new(&[good.display().to_string(), bad.display().to_string()]);
        let rows = list.describe(Some(&good));
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].name, good.file_name().unwrap().to_str().unwrap());
        assert_eq!(rows[0].branch.as_deref(), Some("main"));
        assert!(rows[0].open, "the open repository is marked");
        assert!(rows[0].error.is_none());
        assert!(
            rows[1]
                .error
                .as_deref()
                .is_some_and(|e| e.contains("not a git"))
        );
        assert!(!rows[1].open);

        // A subdirectory of a repository is not a repository root.
        let sub = good.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        let nested = AllowList::new(&[sub.display().to_string()]);
        let rows = nested.describe(None);
        assert_eq!(rows[0].error.as_deref(), Some("not a git repository root"));
        assert!(rows[0].branch.is_none());

        // A path that does not exist says so.
        let missing = scratch("missing").join("nope");
        let rows = AllowList::new(&[missing.display().to_string()]).describe(None);
        assert_eq!(rows[0].error.as_deref(), Some("path does not exist"));
        let _ = std::fs::remove_dir_all(good);
        let _ = std::fs::remove_dir_all(bad);
    }
}
