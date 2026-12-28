//! The commitsmith server: the action protocol over the same core the TUI uses.
//!
//! Routes live in [`routes`], the repository allowlist in [`repos`], one open
//! repository in [`session`], the bearer token and Host allowlist in [`guard`].
//! The default binding is loopback; beyond it the binary insists on a token.

pub mod api;
pub mod browse;
pub mod guard;
pub mod repos;
pub mod routes;
pub mod session;
pub mod web;

pub use routes::{Shared, router, router_with_access, router_with_web, shared};
