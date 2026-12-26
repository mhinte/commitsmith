//! What the application knows about the repository it was started in.

use std::path::PathBuf;

/// The repository around the working directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoInfo {
    /// The top level of the work tree.
    pub root: PathBuf,
    /// The branch `HEAD` points at, or `detached at <short id>`.
    pub branch: String,
}
