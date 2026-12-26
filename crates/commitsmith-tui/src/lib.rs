//! commitsmith-tui — the terminal interface: the key grammar (`app`), drawing
//! (`ui`) and the binary.

pub mod app;
pub mod ui;

pub use commitsmith_core::{application, domain, infrastructure};
