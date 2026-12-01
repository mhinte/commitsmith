//! Library root.
//!
//! The crate is split into layers that may only depend downwards:
//!
//! - `domain`: value objects and aggregates. No UI, no git, no file system.
//! - `infrastructure`: adapters (gix, the git CLI, TOML files).
//! - `application`: orchestration and state, no rendering.
//! - `ui`: `ratatui` views.

pub mod application;
pub mod domain;
pub mod infrastructure;
