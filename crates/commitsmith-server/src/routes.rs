//! The HTTP surface: the action protocol on loopback.

use std::path::Path;
use std::sync::{Arc, Mutex};

use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::http::{Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::api::{Action, ErrorBody, ReposDto, Snapshot};
use crate::session::{Failure, SessionManager};
use crate::web;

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

/// The router without a web directory: API only, everything else JSON 404.
pub fn router(manager: Shared) -> Router {
    router_with_web(manager, None)
}

/// The router with an optional built PWA: `/api/*` stays JSON (also its 404s),
/// every other path is served from `web` with a fallback to `index.html` for
/// client-side routes.
pub fn router_with_web(manager: Shared, web: Option<std::path::PathBuf>) -> Router {
    let api: Router = Router::new()
        .route("/health", get(health))
        .route("/repos", get(repos))
        .route("/snapshot", get(snapshot))
        .route("/open", post(open))
        .route("/close", post(close))
        .route("/action", post(action))
        .fallback(not_found)
        .method_not_allowed_fallback(method_not_allowed)
        .with_state(manager);
    let pages: Router = Router::new().fallback(web_fallback).with_state(web);
    Router::new()
        // The bare prefix is not handed to the nested router; it must be the
        // JSON 404 too, never the SPA entry.
        .route("/api", any(not_found))
        .route("/api/", any(not_found))
        .nest("/api", api)
        .fallback_service(pages)
}

/// Serves a file from the web directory, the SPA entry for client-side routes,
/// and the JSON error for anything else.
async fn web_fallback(
    State(web): State<Option<std::path::PathBuf>>,
    method: Method,
    uri: Uri,
) -> Response {
    if method != Method::GET && method != Method::HEAD {
        return not_found().await.into_response();
    }
    let Some(dir) = web else {
        return not_found().await.into_response();
    };
    let path = uri.path().to_string();
    let immutable = path.starts_with("/assets/");
    let file = tokio::task::spawn_blocking(move || {
        web::file_for(&dir, &path).and_then(|file| {
            let bytes = std::fs::read(&file).ok()?;
            Some((file, bytes))
        })
    })
    .await
    .ok()
    .flatten();
    match file {
        Some((file, bytes)) => (
            [
                (axum::http::header::CONTENT_TYPE, web::content_type(&file)),
                (
                    axum::http::header::CACHE_CONTROL,
                    if immutable {
                        // Hashed file names never change.
                        "public, max-age=31536000, immutable"
                    } else {
                        "no-cache"
                    },
                ),
            ],
            bytes,
        )
            .into_response(),
        None => not_found().await.into_response(),
    }
}

async fn not_found() -> (StatusCode, Json<ErrorBody>) {
    (StatusCode::NOT_FOUND, Json(ErrorBody::new("not found")))
}

async fn method_not_allowed() -> (StatusCode, Json<ErrorBody>) {
    (
        StatusCode::METHOD_NOT_ALLOWED,
        Json(ErrorBody::new("method not allowed")),
    )
}

async fn health() -> Json<Value> {
    Json(json!({
        "status": "ok",
        "version": env!("CARGO_PKG_VERSION"),
    }))
}

async fn repos(State(manager): State<Shared>) -> Result<Json<ReposDto>, Refusal> {
    let answer = tokio::task::spawn_blocking(move || {
        let guard = manager
            .lock()
            .map_err(|_| Failure::internal("session lock poisoned"))?;
        let allow = guard.allow();
        let entries = allow.describe(guard.open_root());
        let message = allow
            .is_empty()
            .then(|| "no repositories configured".to_string());
        Ok::<_, Failure>(ReposDto {
            repos: entries,
            message,
        })
    })
    .await
    .map_err(join_failure)??;
    Ok(Json(answer))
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
