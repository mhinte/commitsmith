//! The HTTP surface: the action protocol, open on loopback and behind a bearer
//! token and Host check beyond it (see [`crate::guard`]).

use std::convert::Infallible;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Bytes;
use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::extract::{OriginalUri, Query, Request, State};
use axum::http::header::{
    AUTHORIZATION, CACHE_CONTROL, CONTENT_SECURITY_POLICY, HOST, REFERRER_POLICY, WWW_AUTHENTICATE,
};
use axum::http::{Method, StatusCode, Uri};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get, post};
use axum::{Json, Router};
use commitsmith_core::domain::errors::GitError;
use commitsmith_core::infrastructure::git;
use commitsmith_core::infrastructure::git_config;
use futures_util::stream::{self, Stream};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::broadcast;

use crate::api::{
    Action, BrowseDto, ErrorBody, FetchRequest, GitConfigDto, GitConfigRequest, GitConfigResponse,
    RemoteResponse, ReposDto, SettingsDto, SettingsRequest, SettingsResponse, Snapshot,
};
use crate::guard::Access;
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
/// client-side routes. This is the open loopback mode (no token, no Host check).
pub fn router_with_web(manager: Shared, web: Option<std::path::PathBuf>) -> Router {
    router_with_access(manager, web, &Access::open())
}

/// The router with the checks of `access`: a configured token guards every
/// `/api/*` route except `/api/health` (unknown API paths answer 401 like the
/// others — no route list leaks), and beyond loopback the `Host` header must be
/// allowed. The PWA shell and its assets stay readable: they hold no repo data.
pub fn router_with_access(
    manager: Shared,
    web: Option<std::path::PathBuf>,
    access: &Access,
) -> Router {
    let (events, _) = broadcast::channel::<u64>(32);
    let api: Router = Router::new()
        .route("/health", get(health))
        .route("/repos", get(repos))
        .route("/repos/remove", post(remove_repo))
        .route("/settings", get(settings).post(save_settings))
        .route("/git-config", get(git_config).post(save_git_config))
        .route("/remote/fetch", post(remote_fetch))
        .route("/remote/pull", post(remote_pull))
        .route("/remote/push", post(remote_push))
        .route("/browse", get(browse))
        .route("/snapshot", get(snapshot))
        .route("/open", post(open))
        .route("/close", post(close))
        .route("/action", post(action))
        .fallback(not_found)
        .method_not_allowed_fallback(method_not_allowed)
        .with_state(manager.clone())
        .merge(
            Router::new()
                .route("/events", get(events_stream))
                .with_state(events.clone()),
        )
        .layer(middleware::from_fn_with_state(
            access.clone(),
            require_token,
        ));
    let pages: Router = Router::new().fallback(web_fallback).with_state(web);
    // The bare prefix is not handed to the nested router; it must be the JSON
    // 404 too, never the SPA entry — and behind the same token check.
    let bare: Router = Router::new()
        .route("/api", any(not_found))
        .route("/api/", any(not_found))
        .layer(middleware::from_fn_with_state(
            access.clone(),
            require_token,
        ));
    // Watcher: while a session is open, read git state about once a second and
    // publish a new revision when the fingerprint changed. Polling instead of
    // inotify keeps this dependency-free and works on every filesystem; an
    // open SSE stream gets the change, polling clients see it via /api/snapshot.
    if tokio::runtime::Handle::try_current().is_ok() {
        let watcher_manager = manager.clone();
        let watcher_events = events.clone();
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(Duration::from_millis(1500));
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            let mut last_root: Option<String> = None;
            loop {
                ticker.tick().await;
                // git runs on the blocking pool: the async runtime must not be
                // stalled by a status scan while holding the session lock.
                let manager_task = watcher_manager.clone();
                let changed = tokio::task::spawn_blocking(move || {
                    let Ok(mut guard) = manager_task.lock() else {
                        return false;
                    };
                    guard.session_mut().is_some_and(|session| session.reload())
                })
                .await
                .unwrap_or(false);
                let (root, revision) = {
                    let Ok(guard) = watcher_manager.lock() else {
                        continue;
                    };
                    match guard.session() {
                        Some(session) => (
                            Some(session.root().display().to_string()),
                            Some(session.revision()),
                        ),
                        None => (None, None),
                    }
                };
                // A new or closed session also counts as a change for the
                // clients, even when its revision starts at 0 again.
                if changed || root != last_root {
                    last_root = root;
                    let _ = watcher_events.send(revision.unwrap_or(0));
                }
            }
        });
    }
    Router::new()
        .merge(bare)
        .nest("/api", api)
        .fallback_service(pages)
        .layer(middleware::from_fn_with_state(access.clone(), require_host))
}

/// `GET /api/events`: `event: changed` with `{"revision": n}` whenever the
/// watcher saw a change; a comment ping every 20 s keeps proxies from closing it.
async fn events_stream(
    State(events): State<broadcast::Sender<u64>>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let rx = events.subscribe();
    let stream = stream::unfold(rx, |mut rx| async move {
        match rx.recv().await {
            Ok(revision) => Some((
                Ok(Event::default()
                    .event("changed")
                    .data(format!("{{\"revision\":{revision}}}"))),
                rx,
            )),
            Err(broadcast::error::RecvError::Lagged(_)) => {
                Some((Ok(Event::default().comment("lagged")), rx))
            }
            Err(broadcast::error::RecvError::Closed) => None,
        }
    });
    Sse::new(stream).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(20))
            .text("ping"),
    )
}

/// `Authorization: Bearer <token>` on everything under `/api` except health.
async fn require_token(State(access): State<Access>, request: Request, next: Next) -> Response {
    if !access.has_token() {
        return next.run(request).await;
    }
    // The layer sits inside the `/api` nest: the original URI tells the exact
    // `/api/health` from look-alikes such as `/api//health` (which axum strips
    // to the same inner path and which must stay behind the token).
    let health = match request.extensions().get::<OriginalUri>() {
        Some(original) => original.0.path() == "/api/health",
        None => request.uri().path() == "/health",
    };
    if health {
        return next.run(request).await;
    }
    let header = request
        .headers()
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok());
    if access.token_ok(header) {
        return next.run(request).await;
    }
    (
        StatusCode::UNAUTHORIZED,
        [(WWW_AUTHENTICATE, "Bearer"), (CACHE_CONTROL, "no-store")],
        Json(ErrorBody::new("unauthorized: a bearer token is required")),
    )
        .into_response()
}

/// DNS rebinding: beyond loopback only `localhost`, IP literals and
/// `--allowed-host` names pass.
async fn require_host(State(access): State<Access>, request: Request, next: Next) -> Response {
    let host = request
        .headers()
        .get(HOST)
        .and_then(|value| value.to_str().ok());
    if access.host_ok(host) {
        return next.run(request).await;
    }
    (
        StatusCode::FORBIDDEN,
        [(CACHE_CONTROL, "no-store")],
        Json(ErrorBody::new("host not allowed")),
    )
        .into_response()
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
                // The shell holds no inline script or style. A strict policy bounds
                // what an injected string could ever do; the token lives in this
                // origin's localStorage.
                (
                    CONTENT_SECURITY_POLICY,
                    "default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; connect-src 'self'; manifest-src 'self'; worker-src 'self'; base-uri 'none'; frame-ancestors 'none'",
                ),
                (REFERRER_POLICY, "no-referrer"),
                (
                    axum::http::header::HeaderName::from_static("x-content-type-options"),
                    "nosniff",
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
            version: env!("CARGO_PKG_VERSION").to_string(),
        })
    })
    .await
    .map_err(join_failure)??;
    Ok(Json(answer))
}

/// `GET /api/browse[?path=…]`: the repository dialog's listing of one
/// directory inside the browse roots (default: the first root).
async fn browse(
    State(manager): State<Shared>,
    query: Result<Query<BrowseQuery>, QueryRejection>,
) -> Result<Json<BrowseDto>, Refusal> {
    let Query(query) =
        query.map_err(|error| Refusal(Failure::bad_request(format!("bad query: {error}"))))?;
    // Copy the roots out of the lock first: a listing must not wait behind a
    // long-running action (a commit hook, say).
    let roots = tokio::task::spawn_blocking(move || {
        let guard = manager
            .lock()
            .map_err(|_| Failure::internal("session lock poisoned"))?;
        Ok::<_, Failure>(guard.roots().clone())
    })
    .await
    .map_err(join_failure)??;
    let listing = tokio::task::spawn_blocking(move || roots.listing(query.path.as_deref()))
        .await
        .map_err(join_failure)??;
    Ok(Json(listing))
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

#[derive(Debug, Deserialize)]
struct BrowseQuery {
    path: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RemoveRepoRequest {
    path: String,
}

/// `GET /api/settings`: works with or without an open session.
async fn settings(State(manager): State<Shared>) -> Result<Json<SettingsDto>, Refusal> {
    let settings = tokio::task::spawn_blocking(move || {
        let guard = manager
            .lock()
            .map_err(|_| Failure::internal("session lock poisoned"))?;
        Ok::<_, Failure>(guard.settings())
    })
    .await
    .map_err(join_failure)??;
    Ok(Json(settings))
}

/// `POST /api/settings`: applies only the keys present in the patch, then
/// returns the fresh settings and the open snapshot when there is one.
async fn save_settings(
    State(manager): State<Shared>,
    body: Result<Json<SettingsRequest>, JsonRejection>,
) -> Result<Json<SettingsResponse>, Refusal> {
    let Json(request) = body.map_err(bad_body)?;
    let response = tokio::task::spawn_blocking(move || {
        let mut guard = manager
            .lock()
            .map_err(|_| Failure::internal("session lock poisoned"))?;
        guard.apply_settings(request.patch)?;
        Ok::<_, Failure>(SettingsResponse {
            settings: guard.settings(),
            snapshot: guard.session().map(|session| session.snapshot()),
        })
    })
    .await
    .map_err(join_failure)??;
    Ok(Json(response))
}

/// `POST /api/repos/remove`: removes one repository from the list and the
/// user config; removing the open one closes the session.
async fn remove_repo(
    State(manager): State<Shared>,
    body: Result<Json<RemoveRepoRequest>, JsonRejection>,
) -> Result<Json<SettingsResponse>, Refusal> {
    let Json(request) = body.map_err(bad_body)?;
    let response = tokio::task::spawn_blocking(move || {
        let mut guard = manager
            .lock()
            .map_err(|_| Failure::internal("session lock poisoned"))?;
        guard.remove_repo(&request.path)?;
        Ok::<_, Failure>(SettingsResponse {
            settings: guard.settings(),
            snapshot: guard.session().map(|session| session.snapshot()),
        })
    })
    .await
    .map_err(join_failure)??;
    Ok(Json(response))
}

/// `GET /api/git-config`: works with or without an open session; an open
/// session's root supplies the local override.
async fn git_config(State(manager): State<Shared>) -> Result<Json<GitConfigDto>, Refusal> {
    let dto = tokio::task::spawn_blocking(move || {
        let (root, global) = {
            let guard = manager
                .lock()
                .map_err(|_| Failure::internal("session lock poisoned"))?;
            (
                guard.open_root().map(Path::to_path_buf),
                guard.git_global_config().map(Path::to_path_buf),
            )
        };
        Ok::<_, Failure>(GitConfigDto::from(&git_config::git_config_read_with(
            root.as_deref(),
            global.as_deref(),
        )))
    })
    .await
    .map_err(join_failure)??;
    Ok(Json(dto))
}

/// `POST /api/git-config`: writes only the global Git config, then returns the
/// fresh identity and the open snapshot when there is a session.
async fn save_git_config(
    State(manager): State<Shared>,
    body: Result<Json<GitConfigRequest>, JsonRejection>,
) -> Result<Json<GitConfigResponse>, Refusal> {
    let Json(request) = body.map_err(bad_body)?;
    let response = tokio::task::spawn_blocking(move || {
        let (root, global, snapshot) = {
            let guard = manager
                .lock()
                .map_err(|_| Failure::internal("session lock poisoned"))?;
            (
                guard.open_root().map(Path::to_path_buf),
                guard.git_global_config().map(Path::to_path_buf),
                guard.session().map(|session| session.snapshot()),
            )
        };
        git_config::git_config_write_global_with(
            request.patch.name.as_deref(),
            request.patch.email.as_deref(),
            global.as_deref(),
        )
        .map_err(|error| Failure::bad_request(error.reason()))?;
        let config = git_config::git_config_read_with(root.as_deref(), global.as_deref());
        Ok::<_, Failure>(GitConfigResponse {
            git_config: GitConfigDto::from(&config),
            snapshot,
        })
    })
    .await
    .map_err(join_failure)??;
    Ok(Json(response))
}

/// Runs one remote operation under the manager lock: the core does the git
/// work, the session is refreshed afterwards so the snapshot shows the new
/// branches and ahead/behind counts.
fn run_remote<F>(manager: Shared, operation: F) -> Result<RemoteResponse, Failure>
where
    F: FnOnce(&Path) -> Result<String, GitError>,
{
    let mut guard = manager
        .lock()
        .map_err(|_| Failure::internal("session lock poisoned"))?;
    let session = guard
        .session_mut()
        .ok_or_else(|| Failure::conflict("no repository open"))?;
    let root = session.root().to_path_buf();
    let message = operation(&root).map_err(remote_failure)?;
    session.refresh_after_remote();
    Ok(RemoteResponse {
        snapshot: session.snapshot(),
        message,
    })
}

/// State refusals from git are 409; network/auth/rejected answers are 502.
fn remote_failure(error: GitError) -> Failure {
    match error {
        GitError::InvalidState { .. } | GitError::Conflict { .. } | GitError::NotFound { .. } => {
            Failure::conflict(error.reason())
        }
        GitError::Remote { .. } => Failure::bad_gateway(error.reason()),
        GitError::Io { .. } => Failure::internal(error.reason()),
    }
}

/// `POST /api/remote/fetch[ { "remote": "origin" } ]`.
async fn remote_fetch(
    State(manager): State<Shared>,
    body: Bytes,
) -> Result<Json<RemoteResponse>, Refusal> {
    let request: FetchRequest = if body.is_empty() {
        FetchRequest::default()
    } else {
        serde_json::from_slice(&body)
            .map_err(|error| Refusal(Failure::bad_request(format!("bad request body: {error}"))))?
    };
    let remote = request.remote;
    let response = tokio::task::spawn_blocking(move || {
        run_remote(manager, move |root| git::fetch(root, remote.as_deref()))
    })
    .await
    .map_err(join_failure)??;
    Ok(Json(response))
}

/// `POST /api/remote/pull`.
async fn remote_pull(State(manager): State<Shared>) -> Result<Json<RemoteResponse>, Refusal> {
    let response = tokio::task::spawn_blocking(move || run_remote(manager, git::pull))
        .await
        .map_err(join_failure)??;
    Ok(Json(response))
}

/// `POST /api/remote/push`.
async fn remote_push(State(manager): State<Shared>) -> Result<Json<RemoteResponse>, Refusal> {
    let response = tokio::task::spawn_blocking(move || run_remote(manager, git::push))
        .await
        .map_err(join_failure)??;
    Ok(Json(response))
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
