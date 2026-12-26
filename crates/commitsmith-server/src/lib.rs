//! The commitsmith server: the action protocol over the same core the TUI uses.
//!
//! Routes live in [`routes`], the repository allowlist in [`repos`], one open
//! repository in [`session`]. The binary binds loopback only — the first
//! version has no token and no TLS.

pub mod api;
pub mod repos;
pub mod routes;
pub mod session;

pub use routes::{Shared, router, shared};
