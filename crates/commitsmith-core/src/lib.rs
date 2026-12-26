//! commitsmith-core — the rules, the git adapter and the state the interfaces
//! share.
//!
//! Nothing here knows a terminal: the TUI crate adds keys and drawing, a
//! server would add its own transport.

pub mod application;
pub mod domain;
pub mod infrastructure;
