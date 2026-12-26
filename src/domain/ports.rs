//! Ports: what the application needs from the outside world.
//!
//! The traits speak in domain types only. Files and child processes
//! stay behind the implementations in `infrastructure`, which keeps the use
//! cases testable against an in-memory fake.

use std::path::{Path, PathBuf};

use crate::domain::errors::ConfigError;

/// A config file as text plus where it came from.
///
/// The store does not parse: reading and writing a document is infrastructure,
/// deciding what the keys mean belongs to the layer that owns the config model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigDocument {
    pub path: PathBuf,
    pub text: String,
}

pub trait ConfigStore {
    /// `None` when the file does not exist yet.
    fn user_document(&self) -> Result<Option<ConfigDocument>, ConfigError>;
    /// Searches upwards from `start`, like git does for `.git`.
    fn project_document(&self, start: &Path) -> Result<Option<ConfigDocument>, ConfigError>;
    /// Writes the user file atomically and returns where it landed.
    fn write_user(&self, text: &str) -> Result<PathBuf, ConfigError>;
}
