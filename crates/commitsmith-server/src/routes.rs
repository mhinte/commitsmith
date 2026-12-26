//! The HTTP surface: the action protocol on loopback.

use std::path::Path;
use std::sync::{Arc, Mutex};

use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::api::{Action, ErrorBody, RepoEntryDto, Snapshot};
use crate::session::{Failure, SessionManager};

/// The state the handlers share. git runs on the blocking pool, so the lock is
/// never held across an `.await`.
pub type Shared = Arc<Mutex<SessionManager>>;

pub fn shared(manager: SessionManager) -> Shared {
    Arc::new(Mutex::new(manager))
}

/// A handler failure: the JSON body is exactly `{"error": "..."}`.
struct Refusal(Failure);

impl From<Failure> for Refusal {
    fn from(failure: Failure) -> Self {
        Self(failure)
    }
}

impl IntoResponse for Refusal {
    fn into_response(self) -> Response {
        let status =
            StatusCode::from_u16(self.0.status()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        (status, Json(ErrorBody::new(self.0.message()))).into_response()
    }
}

fn join_failure(error: tokio::task::JoinError) -> Refusal {
    Refusal(Failure::internal(format!("worker failed: {error}")))
}

fn bad_body(error: JsonRejection) -> Refusal {
    Refusal(Failure::bad_request(format!("bad request body: {error}")))
}

/// The router of the server.
pub fn router(manager: Shared) -> Router {
    Router::new()
        .route("/api/health", get(health))
        .route("/api/repos", get(repos))
        .route("/api/snapshot", get(snapshot))
        .route("/api/open", post(open))
        .route("/api/close", post(close))
        .route("/api/action", post(action))
        .with_state(manager)
}

async fn health() -> Json<Value> {
    Json(json!({
        "status": "ok",
        "version": env!("CARGO_PKG_VERSION"),
    }))
}

async fn repos(State(manager): State<Shared>) -> Result<Json<Vec<RepoEntryDto>>, Refusal> {
    let entries = tokio::task::spawn_blocking(move || {
        let guard = manager
            .lock()
            .map_err(|_| Failure::internal("session lock poisoned"))?;
        Ok::<_, Failure>(guard.allow().describe(guard.open_root()))
    })
    .await
    .map_err(join_failure)??;
    Ok(Json(entries))
}

async fn snapshot(State(manager): State<Shared>) -> Result<Json<Snapshot>, Refusal> {
    let snapshot = tokio::task::spawn_blocking(move || {
        let guard = manager
            .lock()
            .map_err(|_| Failure::internal("session lock poisoned"))?;
        guard
            .session()
            .map(|session| session.snapshot())
            .ok_or_else(|| Failure::conflict("no repository open"))
    })
    .await
    .map_err(join_failure)??;
    Ok(Json(snapshot))
}

#[derive(Debug, Deserialize)]
struct OpenRequest {
    repo: String,
}

async fn open(
    State(manager): State<Shared>,
    body: Result<Json<OpenRequest>, JsonRejection>,
) -> Result<Json<Snapshot>, Refusal> {
    let Json(request) = body.map_err(bad_body)?;
    let snapshot = tokio::task::spawn_blocking(move || {
        let mut guard = manager
            .lock()
            .map_err(|_| Failure::internal("session lock poisoned"))?;
        guard.open(Path::new(&request.repo))?;
        guard
            .session()
            .map(|session| session.snapshot())
            .ok_or_else(|| Failure::internal("session missing after open"))
    })
    .await
    .map_err(join_failure)??;
    Ok(Json(snapshot))
}

async fn close(State(manager): State<Shared>) -> Result<Json<Value>, Refusal> {
    let closed = tokio::task::spawn_blocking(move || {
        let mut guard = manager
            .lock()
            .map_err(|_| Failure::internal("session lock poisoned"))?;
        Ok::<bool, Failure>(guard.close())
    })
    .await
    .map_err(join_failure)??;
    Ok(Json(json!({ "closed": closed })))
}

async fn action(
    State(manager): State<Shared>,
    body: Result<Json<Action>, JsonRejection>,
) -> Result<Json<Snapshot>, Refusal> {
    let Json(action) = body.map_err(bad_body)?;
    let snapshot = tokio::task::spawn_blocking(move || {
        let mut guard = manager
            .lock()
            .map_err(|_| Failure::internal("session lock poisoned"))?;
        match guard.session_mut() {
            Some(session) => session.apply(action),
            None => Err(Failure::conflict("no repository open")),
        }
    })
    .await
    .map_err(join_failure)??;
    Ok(Json(snapshot))
}
