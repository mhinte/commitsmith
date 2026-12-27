//! The directory browser behind the PWA's repository dialog.
//!
//! The dialog may only walk inside the configured browse roots (`--browse-root`,
//! default: the home directory). A path outside them is refused both for
//! listings and for opening; the allowlist keeps its own entries as before, so
//! a server started without browse roots behaves exactly like before.

use std::path::{Path, PathBuf};

use crate::api::{BrowseDto, BrowseEntryDto};
use crate::repos;
use crate::session::Failure;

/// The canonical directories a picker may enter. Entries that do not exist or
/// are not directories are dropped at start.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BrowseRoots {
    roots: Vec<PathBuf>,
}

impl BrowseRoots {
    pub fn new(raw: &[PathBuf]) -> Self {
        let mut roots: Vec<PathBuf> = Vec::new();
        for entry in raw {
            let expanded = match entry.to_str() {
                Some(raw) => repos::expand(raw),
                None => entry.clone(),
            };
            if let Some(canonical) = canonical_dir(&expanded) {
                if !roots.contains(&canonical) {
                    roots.push(canonical);
                }
            }
        }
        Self { roots }
    }

    pub fn is_empty(&self) -> bool {
        self.roots.is_empty()
    }

    pub fn roots(&self) -> &[PathBuf] {
        &self.roots
    }

    /// True when `path` is a root or lives inside one (component-wise, after
    /// resolving `..` and symlinks).
    pub fn contains(&self, path: &Path) -> bool {
        let Some(target) = canonical_dir(path) else {
            return false;
        };
        self.roots.iter().any(|root| target.starts_with(root))
    }

    /// Lists the directory `requested` names (default: the first root). Only
    /// subdirectories are shown; names starting with a dot stay hidden unless
    /// typed explicitly. `repo` marks a directory with a `.git` entry — a badge
    /// for the dialog, the open itself still validates with git.
    pub fn listing(&self, requested: Option<&str>) -> Result<BrowseDto, Failure> {
        let Some(first) = self.roots.first() else {
            return Err(Failure::bad_request("no browse roots configured"));
        };
        let target = match requested.map(str::trim).filter(|path| !path.is_empty()) {
            Some(raw) => repos::expand(raw),
            None => first.clone(),
        };
        let Some(dir) = canonical_dir(&target) else {
            return Err(Failure::bad_request(format!(
                "no such directory: {}",
                target.display()
            )));
        };
        if !self.contains(&dir) {
            return Err(Failure::bad_request("outside the browse roots"));
        }
        let reader = std::fs::read_dir(&dir).map_err(|error| {
            Failure::bad_request(format!("cannot read {}: {error}", dir.display()))
        })?;
        let mut entries: Vec<BrowseEntryDto> = reader
            .filter_map(Result::ok)
            .filter(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
            // Names that are not UTF-8 could not be sent back as a path.
            .filter(|entry| entry.file_name().to_str().is_some())
            // A symlink pointing outside the roots is no entry of this tree: it
            // would show a repo badge and then refuse to open. `contains`
            // resolves the link before comparing.
            .filter(|entry| self.contains(&entry.path()))
            .map(|entry| {
                let path = entry.path();
                BrowseEntryDto {
                    name: entry.file_name().to_string_lossy().into_owned(),
                    repo: is_repo(&path),
                    path: path.display().to_string(),
                }
            })
            .collect();
        entries.sort_by(|a, b| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then_with(|| a.name.cmp(&b.name))
        });
        let parent = dir
            .parent()
            .filter(|parent| self.contains(parent))
            .map(|parent| parent.display().to_string());
        Ok(BrowseDto {
            path: dir.display().to_string(),
            parent,
            repo: is_repo(&dir),
            roots: self
                .roots
                .iter()
                .map(|root| root.display().to_string())
                .collect(),
            entries,
        })
    }
}

/// The canonical form of a directory; `None` for files, missing paths and
/// anything unreadable.
fn canonical_dir(path: &Path) -> Option<PathBuf> {
    let canonical = std::fs::canonicalize(path).ok()?;
    canonical.is_dir().then_some(canonical)
}

/// A badge for the dialog: a `.git` entry (directory or worktree file).
fn is_repo(path: &Path) -> bool {
    path.join(".git").exists()
}

#[cfg(test)]
mod tests {
    use super::BrowseRoots;
    use std::path::PathBuf;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "commitsmith-browse-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_nanos())
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn tree(name: &str) -> PathBuf {
        let root = scratch(name);
        std::fs::create_dir(root.join("Alpine")).unwrap();
        std::fs::create_dir(root.join("beta")).unwrap();
        std::fs::create_dir(root.join(".hidden")).unwrap();
        std::fs::write(root.join("file.txt"), "x").unwrap();
        std::fs::create_dir_all(root.join("beta/.git")).unwrap();
        std::fs::create_dir(root.join("beta/sub")).unwrap();
        std::fs::create_dir(root.join("outside")).unwrap();
        std::fs::create_dir_all(root.join("outside/inner/.git")).unwrap();
        root
    }

    #[test]
    fn listings_show_directories_sorted_hidden_excluded_and_repos_marked() {
        let root = tree("list");
        let roots = BrowseRoots::new(std::slice::from_ref(&root));
        let dto = roots.listing(None).unwrap();
        assert_eq!(dto.path, root.canonicalize().unwrap().display().to_string());
        assert!(!dto.repo);
        assert!(dto.parent.is_none(), "a root has no parent to walk to");
        assert_eq!(dto.roots, vec![dto.path.clone()]);
        let names: Vec<&str> = dto.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["Alpine", "beta", "outside"]);
        assert!(!dto.entries.iter().any(|e| e.name == ".hidden"));
        assert!(!dto.entries.iter().any(|e| e.name == "file.txt"));
        let beta = dto.entries.iter().find(|e| e.name == "beta").unwrap();
        assert!(beta.repo, "a .git directory marks a repo");
        assert!(
            !dto.entries
                .iter()
                .find(|e| e.name == "Alpine")
                .unwrap()
                .repo
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn walking_into_a_subdirectory_marks_it_and_stops_at_the_root() {
        let root = tree("walk");
        let roots = BrowseRoots::new(std::slice::from_ref(&root));
        let beta = roots
            .listing(Some(&format!("{}/beta", root.display())))
            .unwrap();
        assert!(beta.repo);
        assert_eq!(
            beta.parent.as_deref(),
            Some(root.canonicalize().unwrap().display().to_string().as_str())
        );
        assert_eq!(beta.entries.len(), 1);
        assert_eq!(beta.entries[0].name, "sub");
        assert!(!beta.entries[0].repo);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn paths_outside_the_roots_and_broken_paths_are_refused() {
        let root = tree("guard");
        let roots = BrowseRoots::new(&[root.join("beta")]);
        assert!(roots.contains(&root.join("beta")));
        assert!(!roots.contains(&root));
        assert!(!roots.contains(&root.join("beta/sub/../..")));
        let refused = roots
            .listing(Some(&root.display().to_string()))
            .unwrap_err();
        assert_eq!(refused.message(), "outside the browse roots");
        let escaped = roots
            .listing(Some(&format!("{}/../..", root.join("beta").display())))
            .unwrap_err();
        assert_eq!(escaped.message(), "outside the browse roots");
        let missing = roots.listing(Some("/definitely/not/here")).unwrap_err();
        assert!(
            missing.message().starts_with("no such directory"),
            "{}",
            missing.message()
        );
        let file = roots
            .listing(Some(&root.join("beta/sub").display().to_string()))
            .unwrap(); // a real dir inside the root is fine
        assert_eq!(file.entries.len(), 0);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_and_non_directory_roots_are_dropped_and_no_roots_is_an_error() {
        let root = tree("drop");
        let file = root.join("file.txt");
        let roots = BrowseRoots::new(&[file.clone(), root.join("missing"), root.join("beta")]);
        assert_eq!(roots.roots().len(), 1);
        assert_eq!(roots.roots()[0], root.join("beta").canonicalize().unwrap());
        let empty = BrowseRoots::default();
        assert!(empty.is_empty());
        assert_eq!(
            empty.listing(None).unwrap_err().message(),
            "no browse roots configured"
        );
        assert!(!empty.contains(&root));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn duplicate_roots_with_a_trailing_separator_collapse_and_a_dot_dir_is_reachable_by_path() {
        let root = tree("dupe");
        let with_slash = PathBuf::from(format!("{}/", root.display()));
        let roots = BrowseRoots::new(&[root.clone(), with_slash, root.clone()]);
        assert_eq!(roots.roots().len(), 1);
        let hidden = roots
            .listing(Some(&root.join(".hidden").display().to_string()))
            .expect("a dot directory is hidden from listings but can be typed");
        assert_eq!(
            hidden.path,
            root.join(".hidden")
                .canonicalize()
                .unwrap()
                .display()
                .to_string()
        );
        assert!(!hidden.repo);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_leaving_the_root_are_not_listed_and_inner_ones_stay_usable() {
        let outer = tree("link-outer");
        let inside = tree("link-inner");
        let outside_repo = outer.join("beta");
        let escape = inside.join("escape");
        std::os::unix::fs::symlink(&outside_repo, &escape).unwrap();
        let inner = inside.join("inner-link");
        std::os::unix::fs::symlink(inside.join("Alpine"), &inner).unwrap();
        let roots = BrowseRoots::new(std::slice::from_ref(&inside));

        let listing = roots.listing(None).unwrap();
        let names: Vec<&str> = listing.entries.iter().map(|e| e.name.as_str()).collect();
        assert!(
            !names.contains(&"escape"),
            "a link leaving the root must not be offered: {names:?}"
        );
        assert!(
            names.contains(&"inner-link"),
            "an inner link stays: {names:?}"
        );
        assert!(roots.listing(Some(&escape.display().to_string())).is_err());
        let walked = roots.listing(Some(&inner.display().to_string())).unwrap();
        assert!(
            walked.path.ends_with(
                inside
                    .canonicalize()
                    .unwrap()
                    .join("Alpine")
                    .display()
                    .to_string()
                    .as_str()
            ) || walked.path.contains("Alpine")
        );
        let _ = std::fs::remove_dir_all(&outer);
        let _ = std::fs::remove_dir_all(&inside);
    }

    #[test]
    fn a_tilde_path_is_expanded_and_a_file_path_is_refused() {
        let root = tree("expand");
        let roots = BrowseRoots::new(std::slice::from_ref(&root));
        let as_file = roots
            .listing(Some(&root.join("file.txt").display().to_string()))
            .unwrap_err();
        assert!(as_file.message().starts_with("no such directory"));
        assert_eq!(
            roots.listing(Some("~")).unwrap_err().message(),
            "outside the browse roots",
            "~ expands to the home directory, which is not this root"
        );
        let Some(home) = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(std::path::PathBuf::from)
        else {
            let _ = std::fs::remove_dir_all(&root);
            return;
        };
        let with_home = BrowseRoots::new(&[root.clone(), home.clone()]);
        let dto = with_home.listing(Some("~")).expect("~ is a root now");
        assert_eq!(
            dto.path,
            std::fs::canonicalize(&home).unwrap().display().to_string()
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
