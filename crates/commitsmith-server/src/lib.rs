//! The commitsmith server: the action protocol over the same core the TUI uses.
//!
//! It starts with the health route; the action and repository routes land in
//! the following steps of slice 10. The binary binds loopback only — the first
//! version has no token and no TLS.

use axum::routing::get;
use axum::{Json, Router};
use serde_json::{Value, json};

pub mod api;
pub mod session;

/// The router the binary serves.
pub fn router() -> Router {
    Router::new().route("/api/health", get(health))
}

async fn health() -> Json<Value> {
    Json(json!({
        "status": "ok",
        "version": env!("CARGO_PKG_VERSION"),
    }))
}
