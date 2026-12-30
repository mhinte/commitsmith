//! The HTTP contract: health, repository list, open/close, snapshot, actions.

use std::net::{IpAddr, Ipv4Addr};
use std::path::{Path, PathBuf};

use axum::body::Body;
use axum::http::{Request, StatusCode};
use commitsmith_core::infrastructure::config::Config;
use commitsmith_core::infrastructure::process::{self, git};
use commitsmith_server::browse::BrowseRoots;
use commitsmith_server::guard::Access;
use commitsmith_server::repos::AllowList;
use commitsmith_server::router_with_access;
use commitsmith_server::session::SessionManager;
use commitsmith_server::shared;
use http_body_util::BodyExt;
use tower::ServiceExt;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "commitsmith-http-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos())
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn repository(name: &str) -> PathBuf {
    let dir = scratch(name);
    git(&dir, &["init", "-q", "-b", "main"]).unwrap();
    git(&dir, &["config", "user.email", "p@example.com"]).unwrap();
    git(&dir, &["config", "user.name", "P"]).unwrap();
    std::fs::write(dir.join("a.txt"), "x").unwrap();
    git(&dir, &["add", "a.txt"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "chore: init"]).unwrap();
    dir
}

fn user_config(root: &Path, text: &str) -> PathBuf {
    let dir = root.join("commitsmith");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("config.toml");
    std::fs::write(&path, text).unwrap();
    path
}

fn repository_in(parent: &Path, name: &str) -> PathBuf {
    let dir = parent.join(name);
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]).unwrap();
    git(&dir, &["config", "user.email", "p@example.com"]).unwrap();
    git(&dir, &["config", "user.name", "P"]).unwrap();
    std::fs::write(dir.join("a.txt"), "x").unwrap();
    git(&dir, &["add", "a.txt"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "chore: init"]).unwrap();
    dir
}

fn app(allow: &[String]) -> axum::Router {
    commitsmith_server::router(shared(
        SessionManager::new(AllowList::new(allow)).with_config(Config::conventional()),
    ))
}

fn bare_remote(name: &str) -> PathBuf {
    let bare = scratch(name);
    git(&bare, &["init", "-q", "--bare"]).unwrap();
    git(&bare, &["symbolic-ref", "HEAD", "refs/heads/main"]).unwrap();
    bare
}

fn clone_remote(bare: &Path, name: &str) -> PathBuf {
    let dir = scratch(name);
    let output = process::run(
        None,
        &["clone", "-q", bare.to_str().unwrap(), dir.to_str().unwrap()],
        &[],
    )
    .unwrap();
    assert!(
        output.status.success(),
        "clone failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    git(&dir, &["config", "user.email", "c@example.com"]).unwrap();
    git(&dir, &["config", "user.name", "C"]).unwrap();
    dir
}

fn extra_commit(dir: &Path, file: &str, subject: &str) {
    // Windows sometimes leaves a stale index.lock behind when a pull finishes;
    // this test owns the repo, so clear it rather than failing on a lock that
    // belongs to no live process.
    let _ = std::fs::remove_file(dir.join(".git/index.lock"));
    std::fs::write(dir.join(file), "x\n").unwrap();
    // Windows can still be releasing the lock of a just-finished git process;
    // retry briefly instead of failing on a transient index.lock.
    let mut added = git(dir, &["add", file]);
    for _ in 0..10 {
        if added.is_ok() {
            break;
        }
        let _ = std::fs::remove_file(dir.join(".git/index.lock"));
        std::thread::sleep(std::time::Duration::from_millis(100));
        added = git(dir, &["add", file]);
    }
    added.unwrap();
    git(dir, &["commit", "-q", "-m", subject]).unwrap();
}

async fn call(
    router: &axum::Router,
    method: &str,
    uri: &str,
    body: Option<&str>,
) -> (StatusCode, serde_json::Value) {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(match body {
            Some(text) => Body::from(text.to_string()),
            None => Body::empty(),
        })
        .unwrap();
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let json = if bytes.is_empty() {
        serde_json::Value::Null
    } else {
        serde_json::from_slice(&bytes)
            .unwrap_or_else(|_| serde_json::Value::String(String::from_utf8_lossy(&bytes).into()))
    };
    (status, json)
}

async fn call_raw(router: &axum::Router, method: &str, uri: &str) -> (StatusCode, String, String) {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .body(Body::empty())
        .unwrap();
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_string();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        content_type,
        String::from_utf8_lossy(&bytes).into_owned(),
    )
}

#[tokio::test]
async fn the_built_pwa_is_served_with_spa_fallback_but_the_api_stays_json() {
    let web = scratch("web");
    std::fs::write(
        web.join("index.html"),
        "<!doctype html><title>commitsmith</title>",
    )
    .unwrap();
    std::fs::create_dir_all(web.join("assets")).unwrap();
    std::fs::write(web.join("assets/app-abc.js"), "console.log(1)").unwrap();
    std::fs::write(web.join("manifest.webmanifest"), "{}").unwrap();
    let router = commitsmith_server::router_with_web(
        shared(SessionManager::new(AllowList::default())),
        Some(web.clone()),
    );

    let (status, content_type, body) = call_raw(&router, "GET", "/").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(content_type, "text/html; charset=utf-8");
    assert!(body.contains("<title>commitsmith</title>"));

    let (status, content_type, body) = call_raw(&router, "GET", "/assets/app-abc.js").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(content_type, "text/javascript; charset=utf-8");
    assert_eq!(body, "console.log(1)");

    // Hashed assets are immutable, everything else is revalidated.
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/assets/app-abc.js")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        response.headers().get("cache-control").unwrap(),
        "public, max-age=31536000, immutable"
    );
    let response = router
        .clone()
        .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.headers().get("cache-control").unwrap(), "no-cache");

    let (status, _, body) = call_raw(&router, "HEAD", "/").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.is_empty() || body.contains("commitsmith"));

    let (status, content_type, _) = call_raw(&router, "GET", "/manifest.webmanifest").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(content_type, "application/manifest+json");

    let (status, content_type, body) = call_raw(&router, "GET", "/history/yes").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(content_type, "text/html; charset=utf-8");
    assert!(body.contains("<title>commitsmith</title>"));

    // A missing asset or a path leaving the directory is the JSON 404.
    for uri in [
        "/assets/missing.js",
        "/../Cargo.toml",
        "/%2e%2e/Cargo.toml",
        "/C:/Windows/win.ini",
        "/api/nope",
        "/api/",
        "/api",
    ] {
        let (status, content_type, body) = call_raw(&router, "GET", uri).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
        assert_eq!(content_type, "application/json", "{uri}");
        assert_eq!(body, r#"{"error":"not found"}"#, "{uri}");
    }
    let (status, _, body) = call_raw(&router, "POST", "/nope").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body, r#"{"error":"not found"}"#);
    let _ = std::fs::remove_dir_all(web);
}

#[tokio::test]
async fn health_answers_with_status_and_version() {
    let (status, json) = call(&app(&[]), "GET", "/api/health", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["status"], "ok");
    assert_eq!(json["version"], env!("CARGO_PKG_VERSION"));
}

#[tokio::test]
async fn unknown_routes_and_wrong_methods_answer_in_the_error_shape() {
    let (status, json) = call(&app(&[]), "GET", "/nope", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(json, serde_json::json!({"error": "not found"}));

    let (status, json) = call(&app(&[]), "GET", "/api/action", None).await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(json, serde_json::json!({"error": "method not allowed"}));
}

#[tokio::test]
async fn an_empty_allowlist_says_so() {
    let (status, json) = call(&app(&[]), "GET", "/api/repos", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["repos"], serde_json::json!([]));
    assert_eq!(json["message"], "no repositories configured");
}

#[tokio::test]
async fn without_an_open_repository_snapshot_is_a_409_and_repos_lists_the_allowlist() {
    let good = repository("list");
    let bad = scratch("list-bad");
    let allow = vec![good.display().to_string(), bad.display().to_string()];
    let router = app(&allow);

    let (status, json) = call(&router, "GET", "/api/snapshot", None).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(json["error"], "no repository open");

    let (status, json) = call(&router, "GET", "/api/repos", None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(json["message"].is_null());
    let rows = json["repos"].as_array().expect("an array of entries");
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["branch"], "main");
    assert_eq!(rows[0]["open"], false);
    assert!(rows[0]["error"].is_null());
    assert!(
        rows[1]["error"]
            .as_str()
            .is_some_and(|e| e.contains("not a git"))
    );

    // A path outside the allowlist is refused.
    let elsewhere = repository("elsewhere");
    let body = serde_json::json!({"repo": elsewhere.display().to_string()}).to_string();
    let (status, json) = call(&router, "POST", "/api/open", Some(&body)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        json,
        serde_json::json!({"error": "not a configured repository"})
    );

    // Opening the listed one works and marks it in the list.
    let body = serde_json::json!({"repo": good.display().to_string()}).to_string();
    let (status, json) = call(&router, "POST", "/api/open", Some(&body)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["revision"], 0);
    assert_eq!(json["form"]["kind"], "feat");
    let (_, json) = call(&router, "GET", "/api/repos", None).await;
    assert_eq!(json["repos"][0]["open"], true);

    let _ = std::fs::remove_dir_all(good);
    let _ = std::fs::remove_dir_all(bad);
    let _ = std::fs::remove_dir_all(elsewhere);
}

#[tokio::test]
async fn the_action_flow_changes_the_snapshot_and_answers_with_errors_as_json() {
    let dir = repository("actions");
    let router = app(&[dir.display().to_string()]);
    let open = serde_json::json!({"repo": dir.display().to_string()}).to_string();
    let (status, _) = call(&router, "POST", "/api/open", Some(&open)).await;
    assert_eq!(status, StatusCode::OK);

    let (status, json) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"set_field","field":"subject","value":"add a thing"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["revision"], 1);
    assert_eq!(json["form"]["subject"], "add a thing");

    let (status, json) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"write"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["revision"], 2);
    assert!(
        json["message"]
            .as_str()
            .is_some_and(|message| message.starts_with("feat: add a thing"))
    );

    // A lint error is a 409 in the error shape; nothing moved.
    let (status, _) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"set_field","field":"subject","value":""}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, json) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"write"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(
        json["error"]
            .as_str()
            .is_some_and(|e| e.contains("cannot finish"))
    );
    assert_eq!(
        json.as_object().unwrap().len(),
        1,
        "the error body is one key"
    );

    // Unknown action, unknown field, broken JSON: all 400 with the error shape.
    for body in [
        r#"{"action":"push"}"#,
        r#"{"action":"set_field","field":"title","value":"x"}"#,
        r#"{"action":"set_field""#,
    ] {
        let (status, json) = call(&router, "POST", "/api/action", Some(body)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert!(json["error"].is_string(), "{body}: {json}");
    }

    // Closing clears the session.
    let (status, json) = call(&router, "POST", "/api/close", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["closed"], true);
    let (status, json) = call(&router, "GET", "/api/snapshot", None).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(json["error"], "no repository open");
    let (status, json) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"write"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(json["error"], "no repository open");

    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn branches_staging_and_diff_work_over_http() {
    let dir = repository("workspace");
    git(&dir, &["branch", "feature/ABC-12"]).unwrap();
    std::fs::write(dir.join("new.txt"), "hello\n").unwrap();
    let router = app(&[dir.display().to_string()]);
    let open = serde_json::json!({"repo": dir.display().to_string()}).to_string();
    let (status, json) = call(&router, "POST", "/api/open", Some(&open)).await;
    assert_eq!(status, StatusCode::OK);
    let branches = json["branches"].as_array().expect("branches are listed");
    assert!(
        branches
            .iter()
            .any(|b| b["name"] == "main" && b["head"] == true)
    );
    let files = json["files"].as_array().expect("files are listed");
    assert!(
        files
            .iter()
            .any(|f| f["path"] == "new.txt" && f["staged"] == "unstaged")
    );
    assert!(json["diff"].is_null());

    let (status, json) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"stage","paths":["new.txt"]}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        json["files"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["path"] == "new.txt" && f["staged"] == "staged")
    );

    let (status, json) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"diff","path":"new.txt","staged":true}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        json["diff"]["text"]
            .as_str()
            .is_some_and(|text| text.contains("+hello"))
    );
    assert_eq!(json["diff"]["staged"], true);

    let (status, json) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"checkout","name":"feature/ABC-12"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["repo"]["branch"], "feature/ABC-12");
    assert_eq!(json["form"]["footer"], "Refs ABC-12");
    assert!(json["diff"].is_null(), "a write closes the diff");

    let (status, json) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"create_branch","name":"feat/TICKET-5/add-a-thing"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["repo"]["branch"], "feat/TICKET-5/add-a-thing");
    assert_eq!(json["form"]["footer"], "Refs TICKET-5");

    let (status, json) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"checkout","name":"feat/TICKET-5/add-a-thing"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(
        json["error"]
            .as_str()
            .is_some_and(|e| e.contains("already checked out"))
    );

    let (status, json) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"unstage","paths":["new.txt"]}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        json["files"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["path"] == "new.txt" && f["staged"] == "unstaged")
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn revert_and_branch_preview_work_over_http() {
    let dir = repository("revert-http");
    std::fs::write(dir.join("a.txt"), "changed\n").unwrap();
    std::fs::write(dir.join("u.txt"), "new\n").unwrap();
    let mut config = Config::conventional();
    config.author = Some("mmu".to_string());
    let router = commitsmith_server::router(shared(
        SessionManager::new(AllowList::new(&[dir.display().to_string()])).with_config(config),
    ));
    let open = serde_json::json!({"repo": dir.display().to_string()}).to_string();
    let (status, json) = call(&router, "POST", "/api/open", Some(&open)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["files"].as_array().unwrap().len(), 2);

    // Discarding several files reports the count and refreshes the list.
    let (status, json) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"revert","paths":["a.txt","u.txt"]}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["message"], "2 Dateien verworfen, 0 übersprungen");
    assert_eq!(json["files"].as_array().unwrap().len(), 0);
    assert!(json["diff"].is_null());
    assert!(!dir.join("u.txt").exists());
    assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "x");

    // One unknown path is a 404; an empty list is a 400.
    let (status, json) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"revert","paths":["gone.txt"]}"#),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(json["error"].is_string());
    let (status, _) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"revert","paths":[]}"#),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // The preview comes back in the snapshot: a name or an error.
    let (status, json) = call(
        &router,
        "POST",
        "/api/action",
        Some(
            r#"{"action":"suggest_branch","kind":"feat","ticket":"7","description":"Add a thing"}"#,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        json["branch_preview"]["name"],
        "feat/mmu/TICKET-7/add-a-thing"
    );
    assert!(json["branch_preview"]["error"].is_null());
    let (status, json) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"suggest_branch","kind":"feature","description":"x"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(json["branch_preview"]["name"].is_null());
    assert!(
        json["branch_preview"]["error"]
            .as_str()
            .is_some_and(|error| error.contains("not a branch kind"))
    );

    // An unsafe branch name is still refused by the creation path.
    let (status, _) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"create_branch","name":"bad..name"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn opening_a_second_repository_closes_the_first() {
    let first = repository("first");
    let second = repository("second");
    let router = app(&[first.display().to_string(), second.display().to_string()]);
    for dir in [&first, &second] {
        let body = serde_json::json!({"repo": dir.display().to_string()}).to_string();
        let (status, json) = call(&router, "POST", "/api/open", Some(&body)).await;
        assert_eq!(status, StatusCode::OK);
        assert!(
            json["repo"]["path"]
                .as_str()
                .is_some_and(|path| path.ends_with(dir.file_name().unwrap().to_str().unwrap()))
        );
    }
    let (_, json) = call(&router, "GET", "/api/snapshot", None).await;
    assert!(
        json["repo"]["path"]
            .as_str()
            .is_some_and(|path| path.ends_with(second.file_name().unwrap().to_str().unwrap()))
    );
    let (_, json) = call(&router, "GET", "/api/repos", None).await;
    assert_eq!(json["repos"][0]["open"], false, "the first was closed");
    assert_eq!(json["repos"][1]["open"], true);
    let _ = std::fs::remove_dir_all(first);
    let _ = std::fs::remove_dir_all(second);
}

/// Sends a request with extra headers and returns status, the
/// `WWW-Authenticate` header (when present) and the JSON (or text) body.
async fn send(
    router: &axum::Router,
    method: &str,
    uri: &str,
    headers: &[(&str, &str)],
    body: Option<&str>,
) -> (StatusCode, Option<String>, serde_json::Value) {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let request = request
        .body(match body {
            Some(text) => Body::from(text.to_string()),
            None => Body::empty(),
        })
        .unwrap();
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let challenge = response
        .headers()
        .get("www-authenticate")
        .map(|value| value.to_str().unwrap().to_string());
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let json = if bytes.is_empty() {
        serde_json::Value::Null
    } else {
        serde_json::from_slice(&bytes)
            .unwrap_or_else(|_| serde_json::Value::String(String::from_utf8_lossy(&bytes).into()))
    };
    (status, challenge, json)
}

/// Status and all response headers of a plain GET without a body.
async fn headers_of(
    router: &axum::Router,
    uri: &str,
    headers: &[(&str, &str)],
) -> (StatusCode, Vec<(String, String)>) {
    let mut request = Request::builder().uri(uri);
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let response = router
        .clone()
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let headers = response
        .headers()
        .iter()
        .map(|(name, value)| {
            (
                name.as_str().to_string(),
                value.to_str().unwrap_or_default().to_string(),
            )
        })
        .collect();
    (status, headers)
}

fn find<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

#[tokio::test]
async fn the_api_asks_for_the_bearer_token_but_health_and_shell_stay_open() {
    let web_dir = scratch("auth-web");
    std::fs::write(web_dir.join("index.html"), "<title>commitsmith</title>").unwrap();
    let access = Access::new(
        Some("s3cret".to_string()),
        Vec::new(),
        IpAddr::V4(Ipv4Addr::LOCALHOST),
    );
    let router = router_with_access(
        shared(SessionManager::new(AllowList::new(&[])).with_config(Config::conventional())),
        Some(web_dir.clone()),
        &access,
    );

    // No token: 401 with the JSON error shape and the bearer challenge.
    let (status, challenge, json) = send(&router, "GET", "/api/repos", &[], None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(challenge.as_deref(), Some("Bearer"));
    assert!(
        json["error"].as_str().unwrap().contains("unauthorized"),
        "{json}"
    );
    // A wrong token is refused the same way; a write without a token changes nothing.
    let (status, _, _) = send(
        &router,
        "GET",
        "/api/repos",
        &[("authorization", "Bearer wrong")],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, _) = send(&router, "POST", "/api/open", &[], Some("{}")).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, _) = send(&router, "GET", "/api/snapshot", &[], None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // No Cache-Control caching of a refused answer.
    let (status, headers) = headers_of(&router, "/api/repos", &[]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(find(&headers, "cache-control"), Some("no-store"));
    assert_eq!(find(&headers, "www-authenticate"), Some("Bearer"));

    // Unknown API paths answer 401 too, not 404: no route list leaks; look-alike
    // health spellings and wrong methods stay behind the token as well.
    for uri in [
        "/api/nope",
        "/api",
        "/api/",
        "/api//health",
        "/api/health/",
        "/api/browse",
    ] {
        let (status, _, _) = send(&router, "GET", uri, &[], None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{uri}");
    }
    for method in ["POST", "OPTIONS"] {
        let (status, _, _) = send(&router, method, "/api/repos", &[], None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method}");
    }

    // The right token passes; after that an unknown API path is the usual JSON 404.
    let (status, _, json) = send(
        &router,
        "GET",
        "/api/repos",
        &[("authorization", "Bearer s3cret")],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(json["repos"].is_array(), "{json}");
    let (status, _, json) = send(
        &router,
        "GET",
        "/api/nope",
        &[("authorization", "Bearer s3cret")],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(json["error"], "not found");
    let (status, _, json) = send(
        &router,
        "POST",
        "/api/repos",
        &[("authorization", "Bearer s3cret")],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(json["error"], "method not allowed");

    // Health and the PWA shell stay readable without a token.
    let (status, _, json) = send(&router, "GET", "/api/health", &[], None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["status"], "ok");
    let (status, _, _) = send(&router, "GET", "/", &[], None).await;
    assert_eq!(status, StatusCode::OK);
    // The shell carries a strict policy and is not cached.
    let (status, headers) = headers_of(&router, "/", &[]).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        find(&headers, "content-security-policy")
            .is_some_and(|value| value.starts_with("default-src 'self'")),
        "{headers:?}"
    );
    assert_eq!(find(&headers, "referrer-policy"), Some("no-referrer"));
    assert_eq!(find(&headers, "x-content-type-options"), Some("nosniff"));
    assert_eq!(find(&headers, "cache-control"), Some("no-cache"));
    let _ = std::fs::remove_dir_all(&web_dir);
}

#[tokio::test]
async fn beyond_loopback_only_allowed_hosts_reach_the_server() {
    let web_dir = scratch("host-web");
    std::fs::write(web_dir.join("index.html"), "<title>commitsmith</title>").unwrap();
    std::fs::create_dir_all(web_dir.join("assets")).unwrap();
    std::fs::write(web_dir.join("assets/app.js"), "console.log(1)").unwrap();
    let access = Access::new(
        Some("s3cret".to_string()),
        vec!["nas.lan".to_string()],
        IpAddr::V4(Ipv4Addr::UNSPECIFIED),
    );
    let router = router_with_access(
        shared(SessionManager::new(AllowList::new(&[])).with_config(Config::conventional())),
        Some(web_dir.clone()),
        &access,
    );
    let token = [("authorization", "Bearer s3cret")];

    // A foreign name is refused even with the right token (DNS rebinding).
    for headers in [
        vec![("host", "evil.example")],
        vec![("host", "evil.example:8787"), token[0]],
    ] {
        let (status, _, json) = send(&router, "GET", "/api/health", &headers, None).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{headers:?}");
        assert_eq!(json["error"], "host not allowed");
    }
    // Without a Host header there is nothing to check and nothing is served.
    let (status, _, _) = send(&router, "GET", "/api/health", &[], None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    for host in [
        "nas.lan:8787",
        "192.168.1.20:8787",
        "[::1]:8787",
        "localhost:8787",
    ] {
        let (status, _, _) = send(&router, "GET", "/api/health", &[("host", host)], None).await;
        assert_eq!(status, StatusCode::OK, "{host}");
    }
    // The host check comes before the token: allowed host, no token → 401.
    let (status, _, _) = send(
        &router,
        "GET",
        "/api/repos",
        &[("host", "nas.lan:8787")],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, _) = send(
        &router,
        "GET",
        "/api/repos",
        &[("host", "nas.lan:8787"), token[0]],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // The host check also guards the static shell and its assets; a refused
    // answer is not cached.
    let (status, _, _) = send(&router, "GET", "/", &[("host", "evil.example")], None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, headers) =
        headers_of(&router, "/assets/app.js", &[("host", "evil.example")]).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(find(&headers, "cache-control"), Some("no-store"));
    let (status, _, _) = send(
        &router,
        "GET",
        "/assets/app.js",
        &[("host", "nas.lan:8787")],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let _ = std::fs::remove_dir_all(&web_dir);
}

#[tokio::test]
async fn the_repository_dialog_browses_inside_its_roots_and_opens_a_picked_repo() {
    // A root with one repository (not on the allowlist) and a subdirectory;
    // another repository outside the root.
    let root = scratch("picker-root");
    let demo = root.join("repos/demo");
    std::fs::create_dir_all(&demo).unwrap();
    git(&demo, &["init", "-q", "-b", "main"]).unwrap();
    git(&demo, &["config", "user.email", "p@example.com"]).unwrap();
    git(&demo, &["config", "user.name", "P"]).unwrap();
    std::fs::write(demo.join("a.txt"), "x").unwrap();
    git(&demo, &["add", "a.txt"]).unwrap();
    git(&demo, &["commit", "-q", "-m", "chore: init"]).unwrap();
    std::fs::create_dir(demo.join("sub")).unwrap();
    let outside = repository("picker-outside");
    let canonical_root = std::fs::canonicalize(&root).unwrap();
    let canonical_demo = std::fs::canonicalize(&demo).unwrap();

    let picker_config = scratch("picker-config");
    let manager = SessionManager::new(AllowList::new(&[]))
        .with_config(Config::conventional())
        .with_user_config_root(&picker_config)
        .with_roots(BrowseRoots::new(std::slice::from_ref(&root)));
    let router = commitsmith_server::router_with_web(shared(manager), None);

    // Without a path the first root is listed: only directories, no dot files.
    let (status, listing) = call(&router, "GET", "/api/browse", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listing["path"], canonical_root.display().to_string());
    assert_eq!(listing["parent"], serde_json::Value::Null);
    assert_eq!(listing["repo"], false);
    assert_eq!(
        listing["roots"],
        serde_json::json!([canonical_root.display().to_string()])
    );
    let names: Vec<&str> = listing["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, vec!["repos"]);
    assert_eq!(listing["entries"][0]["repo"], false);

    // Walking down: the repo is marked, its parent leads back inside the root.
    let (status, listing) = call(
        &router,
        "GET",
        &format!("/api/browse?path={}", root.join("repos").display()),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listing["entries"][0]["name"], "demo");
    assert_eq!(listing["entries"][0]["repo"], true);
    assert_eq!(listing["parent"], canonical_root.display().to_string());

    let (status, listing) = call(
        &router,
        "GET",
        &format!("/api/browse?path={}", demo.display()),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listing["repo"], true);
    let entries = listing["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 1, "only the subdirectory, not .git or a.txt");
    assert_eq!(entries[0]["name"], "sub");

    // Outside the roots and missing directories are 400 with the JSON error.
    let (status, json) = call(
        &router,
        "GET",
        &format!("/api/browse?path={}", outside.display()),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(json["error"], "outside the browse roots");
    let (status, json) = call(
        &router,
        "GET",
        "/api/browse?path=/definitely/not/here",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(
        json["error"]
            .as_str()
            .unwrap()
            .starts_with("no such directory")
    );
    // A dot-dot walk out of the root is refused at HTTP level too.
    let (status, json) = call(
        &router,
        "GET",
        &format!("/api/browse?path={}/../..", root.join("repos").display()),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(json["error"], "outside the browse roots");
    // A broken query string is the JSON error shape like everything else.
    let (status, json) = call(&router, "GET", "/api/browse?path=a&path=b", None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(
        json["error"].as_str().unwrap().starts_with("bad query"),
        "{json}"
    );

    // A symlink inside the root pointing outside is not offered at all.
    #[cfg(unix)]
    {
        let escape = root.join("escape");
        std::os::unix::fs::symlink(&outside, &escape).unwrap();
        let (status, listing) = call(&router, "GET", "/api/browse", None).await;
        assert_eq!(status, StatusCode::OK);
        let names: Vec<&str> = listing["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| entry["name"].as_str().unwrap())
            .collect();
        assert!(!names.contains(&"escape"), "{names:?}");
    }

    // A picked repository opens without being on the allowlist …
    let body = serde_json::json!({"repo": demo.display().to_string()}).to_string();
    let (status, snapshot) = call(&router, "POST", "/api/open", Some(&body)).await;
    assert_eq!(status, StatusCode::OK, "{snapshot}");
    // git reports `C:/…` on Windows while canonicalize adds the `\\?\` prefix:
    // compare the canonical forms, not the spellings.
    assert_eq!(
        std::fs::canonicalize(snapshot["repo"]["path"].as_str().unwrap()).unwrap(),
        canonical_demo
    );

    // … but only as a repository root: a subdirectory of it is refused as before.
    let sub = demo.join("sub");
    let body = serde_json::json!({"repo": sub.display().to_string()}).to_string();
    let (status, json) = call(&router, "POST", "/api/open", Some(&body)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(
        json["error"].as_str().unwrap().contains("not its root"),
        "{json}"
    );

    // A repository outside the roots is still refused as not configured.
    let body = serde_json::json!({"repo": outside.display().to_string()}).to_string();
    let (status, json) = call(&router, "POST", "/api/open", Some(&body)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(json["error"], "not a configured repository");

    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&outside);
    let _ = std::fs::remove_dir_all(&picker_config);
}

#[tokio::test]
async fn diff_options_stats_and_history_diff_work_over_http() {
    let dir = repository("diff-http");
    let base: String = (1..=10).map(|n| format!("line {n}\n")).collect();
    std::fs::write(dir.join("a.txt"), &base).unwrap();
    git(&dir, &["add", "a.txt"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "chore: lines"]).unwrap();
    std::fs::write(dir.join("a.txt"), base.replace("line 5\n", "line five\n")).unwrap();
    std::fs::write(dir.join("new.txt"), "hello\n").unwrap();
    let router = app(&[dir.display().to_string()]);
    let open = serde_json::json!({"repo": dir.display().to_string()}).to_string();
    let (status, json) = call(&router, "POST", "/api/open", Some(&open)).await;
    assert_eq!(status, StatusCode::OK, "{json}");
    let files = json["files"].as_array().unwrap();
    let a = files.iter().find(|f| f["path"] == "a.txt").unwrap();
    assert_eq!(
        (a["add"].as_u64(), a["del"].as_u64()),
        (Some(1), Some(1)),
        "{json}"
    );
    let new = files.iter().find(|f| f["path"] == "new.txt").unwrap();
    assert_eq!(new["add"].as_u64(), Some(1));

    let (status, json) = call(
        &router,
        "POST",
        "/api/action",
        Some(
            r#"{"action":"diff","path":"a.txt","staged":false,"context":1,"ignore_whitespace":false}"#,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(json["diff"]["path"], "a.txt");
    assert_eq!(json["diff"]["truncated"], false);
    let text = json["diff"]["text"].as_str().unwrap();
    assert!(
        text.contains("-line 5") && text.contains("+line five"),
        "{text}"
    );

    // The untracked file arrives as a new-file diff.
    let (status, json) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"diff","path":"new.txt","staged":false}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert!(json["diff"]["text"].as_str().unwrap().contains("+hello"));

    // History detail: select loads the files, history_diff loads one file.
    let id = json["history"]["entries"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let body = serde_json::json!({"action": "history_select", "id": id}).to_string();
    let (status, json) = call(&router, "POST", "/api/action", Some(&body)).await;
    assert_eq!(status, StatusCode::OK, "{json}");
    let commit = &json["commit"];
    assert_eq!(commit["id"].as_str(), Some(id.as_str()));
    assert!(commit["diff"].is_null());
    assert!(
        commit["files"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["path"] == "a.txt" && f["add"] == 10 && f["del"] == 1),
        "{json}"
    );
    let body = serde_json::json!({"action": "history_diff", "id": id, "path": "a.txt"}).to_string();
    let (status, json) = call(&router, "POST", "/api/action", Some(&body)).await;
    assert_eq!(status, StatusCode::OK, "{json}");
    let text = json["commit"]["diff"]["text"].as_str().unwrap();
    assert!(text.contains("+line 5"), "{text}");

    // A file over the line limit comes back cut and flagged.
    std::fs::write(dir.join("big.txt"), "x\n".repeat(20_005)).unwrap();
    let (status, json) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"refresh"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{json}");
    let (status, json) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"diff","path":"big.txt","staged":false}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(json["diff"]["truncated"], true);
    assert!(
        json["diff"]["text"].as_str().unwrap().lines().count() <= 20_000,
        "cut to the limit"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn settings_work_without_a_session_and_report_project_overrides() {
    let work = scratch("settings-work");
    let config_root = scratch("settings-config");
    let user_file = user_config(
        &config_root,
        "# my config\nauthor = \"mhi\"\n# keep this note\nreference = \"Refs\"\n",
    );
    std::fs::write(
        work.join(".commitsmith.toml"),
        "reference = \"Closes\"\nmax_subject = 64\n",
    )
    .unwrap();
    let manager = SessionManager::new(AllowList::new(&[]))
        .with_user_config_root(&config_root)
        .with_working_dir(&work);
    let router = commitsmith_server::router(shared(manager));

    let (status, json) = call(&router, "GET", "/api/settings", None).await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(json["values"]["author"], "mhi");
    assert_eq!(json["values"]["reference"], "Closes");
    assert_eq!(json["values"]["max_subject"], 64);
    assert_eq!(json["values"]["profile"], "conventional");
    assert_eq!(json["values"]["scopes"], serde_json::json!([]));
    assert_eq!(json["values"]["co_author_name"], "");
    assert_eq!(json["values"]["release_base_branch"], "");
    assert_eq!(json["editable"]["author"], true);
    assert_eq!(json["editable"]["reference"], false);
    assert_eq!(json["editable"]["max_subject"], false);
    assert_eq!(json["editable"]["repos"], true);
    let overridden: Vec<&str> = json["overridden"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|value| value.as_str())
        .collect();
    assert!(overridden.contains(&"reference"), "{overridden:?}");
    assert!(overridden.contains(&"max_subject"), "{overridden:?}");
    assert!(!overridden.contains(&"author"), "{overridden:?}");
    assert_eq!(json["project_file"], ".commitsmith.toml");
    assert_eq!(
        json["user_config"].as_str().unwrap(),
        user_file.display().to_string()
    );
    assert_eq!(json["repos"], serde_json::json!([]));
    assert_eq!(json["repos_locked"], false);
    assert!(json["repos_lock_reason"].is_null());

    // A project-owned key is refused, not silently ignored.
    let (status, json) = call(
        &router,
        "POST",
        "/api/settings",
        Some(r#"{"patch":{"reference":"Refs"}}"#),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(
        json["error"]
            .as_str()
            .is_some_and(|message| message.contains("reference")),
        "{json}"
    );

    // A user-owned key saves, keeps comments, and returns no snapshot.
    let (status, json) = call(
        &router,
        "POST",
        "/api/settings",
        Some(r#"{"patch":{"emoji":false,"ticket_prefix":"ops"}}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(json["settings"]["values"]["emoji"], false);
    assert_eq!(json["settings"]["values"]["ticket_prefix"], "OPS");
    assert!(json["snapshot"].is_null());
    let text = std::fs::read_to_string(&user_file).unwrap();
    assert!(text.contains("# my config"), "{text}");
    assert!(text.contains("# keep this note"), "{text}");
    assert!(text.contains("emoji = false"), "{text}");
    assert!(text.contains("ticket_prefix = \"OPS\""), "{text}");
    assert!(text.contains("reference = \"Refs\""), "{text}");

    let _ = std::fs::remove_dir_all(&work);
    let _ = std::fs::remove_dir_all(&config_root);
}

#[tokio::test]
async fn settings_save_updates_the_open_session_and_keeps_the_draft() {
    let repo = repository("settings-session");
    let config_root = scratch("settings-session-config");
    let user_file = user_config(&config_root, "# mine\nreference = \"Refs\"\n");
    let manager = SessionManager::new(AllowList::new(&[repo.display().to_string()]))
        .with_user_config_root(&config_root)
        .with_working_dir(&repo);
    let router = commitsmith_server::router(shared(manager));
    let open = serde_json::json!({"repo": repo.display().to_string()}).to_string();
    let (status, _) = call(&router, "POST", "/api/open", Some(&open)).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"set_field","field":"subject","value":"keep this draft"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, json) = call(
        &router,
        "POST",
        "/api/settings",
        Some(
            r#"{"patch":{"reference":"closes","max_subject":60,"recommended_subject":40,
                "emoji":false,"scopes":["api","ui","api"],"release_tag_prefix":"app-",
                "release_base_branch":"develop","history_depth":20,"ticket_prefix":"abc",
                "author":"mhi","user":"Marc Hinte","prefix":"himar","co_author":false,
                "co_author_name":"Marc Hinte"}}"#,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{json}");
    let settings = &json["settings"]["values"];
    assert_eq!(settings["reference"], "Closes");
    assert_eq!(settings["max_subject"], 60);
    assert_eq!(settings["recommended_subject"], 40);
    assert_eq!(settings["emoji"], false);
    assert_eq!(settings["scopes"], serde_json::json!(["api", "ui"]));
    assert_eq!(settings["release_tag_prefix"], "app-");
    assert_eq!(settings["release_base_branch"], "develop");
    assert_eq!(settings["history_depth"], 20);
    assert_eq!(settings["ticket_prefix"], "ABC");
    assert_eq!(settings["author"], "mhi");
    assert_eq!(settings["user"], "Marc Hinte");
    assert_eq!(settings["prefix"], "himar");
    assert_eq!(settings["co_author"], false);
    assert_eq!(settings["co_author_name"], "Marc Hinte");
    let snapshot = &json["snapshot"];
    assert_eq!(snapshot["form"]["subject"], "keep this draft");
    assert_eq!(
        snapshot["repo"]["name"],
        repo.file_name().unwrap().to_str().unwrap()
    );
    assert_eq!(snapshot["config"]["reference"], "Closes");
    assert_eq!(snapshot["config"]["max_subject"], 60);
    assert_eq!(snapshot["config"]["recommended_subject"], 40);
    let text = std::fs::read_to_string(&user_file).unwrap();
    assert!(text.contains("# mine"), "{text}");
    assert!(text.contains("reference = \"Closes\""), "{text}");
    assert!(text.contains("max_subject = 60"), "{text}");
    assert!(text.contains("author = \"mhi\""), "{text}");
    let _ = std::fs::remove_dir_all(config_root);
    let _ = std::fs::remove_dir_all(repo);
}

#[tokio::test]
async fn picked_repositories_are_added_once_and_removed_from_the_user_config() {
    let root = scratch("manage-root");
    let demo = repository_in(&root, "demo");
    let canonical_demo = std::fs::canonicalize(&demo).unwrap();
    let config_root = scratch("manage-config");
    let user_file = config_root.join("commitsmith/config.toml");
    let manager = SessionManager::new(AllowList::new(&[]))
        .with_user_config_root(&config_root)
        .with_working_dir(&config_root)
        .with_roots(BrowseRoots::new(std::slice::from_ref(&root)));
    let router = commitsmith_server::router(shared(manager));
    let body = serde_json::json!({"repo": demo.display().to_string()}).to_string();

    let (status, snapshot) = call(&router, "POST", "/api/open", Some(&body)).await;
    assert_eq!(status, StatusCode::OK, "{snapshot}");
    // Opening the same picked repo again is idempotent.
    let (status, _) = call(&router, "POST", "/api/open", Some(&body)).await;
    assert_eq!(status, StatusCode::OK);
    let text = std::fs::read_to_string(&user_file).unwrap();
    assert_eq!(
        text.matches(&canonical_demo.display().to_string()).count(),
        1,
        "{text}"
    );

    // A fresh manager built from the saved config opens the repo after restart.
    let (loaded, _) = commitsmith_core::infrastructure::config::Config::load_with_user_file(
        &config_root,
        Some(&user_file),
    );
    assert!(
        loaded
            .repos
            .iter()
            .any(|raw| std::fs::canonicalize(raw).unwrap() == canonical_demo),
        "{:?}",
        loaded.repos
    );
    let restarted = SessionManager::new(AllowList::new(&loaded.repos))
        .with_user_config_root(&config_root)
        .with_working_dir(&config_root);
    let restarted_router = commitsmith_server::router(shared(restarted));
    let (status, snapshot) = call(&restarted_router, "POST", "/api/open", Some(&body)).await;
    assert_eq!(status, StatusCode::OK, "{snapshot}");

    let (status, json) = call(&router, "GET", "/api/settings", None).await;
    assert_eq!(status, StatusCode::OK);
    let rows = json["repos"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "{json}");
    assert_eq!(rows[0]["name"], "demo");
    assert_eq!(rows[0]["branch"], "main");
    assert_eq!(rows[0]["open"], true);
    assert_eq!(
        std::fs::canonicalize(rows[0]["path"].as_str().unwrap()).unwrap(),
        canonical_demo
    );

    let remove = serde_json::json!({"path": demo.display().to_string()}).to_string();
    let (status, json) = call(&router, "POST", "/api/repos/remove", Some(&remove)).await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(json["settings"]["repos"], serde_json::json!([]));
    assert!(
        json["snapshot"].is_null(),
        "removing the open repo closes it"
    );
    let (status, _) = call(&router, "GET", "/api/snapshot", None).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(demo.join(".git").is_dir(), "files stay untouched");
    let text = std::fs::read_to_string(&user_file).unwrap();
    assert!(
        !text.contains(&canonical_demo.display().to_string()),
        "{text}"
    );

    let (status, json) = call(&router, "POST", "/api/repos/remove", Some(&remove)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(
        json["error"]
            .as_str()
            .is_some_and(|message| message.contains("not in the repository list")),
        "{json}"
    );
    let _ = std::fs::remove_dir_all(config_root);
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn a_fixed_repository_list_refuses_adds_and_removes_with_a_reason() {
    let root = scratch("locked-root");
    let picked = repository_in(&root, "picked");
    let listed = repository("locked-listed");
    for (flag, project, expected) in [
        (true, false, "started with --repos"),
        (false, true, "project config lists repositories"),
    ] {
        let reason =
            commitsmith_server::repos::startup_repos_lock(flag, project).expect("a lock reason");
        assert_eq!(reason, expected);
        let config_root = scratch("locked-config");
        let manager = SessionManager::new(AllowList::new(&[listed.display().to_string()]))
            .with_user_config_root(&config_root)
            .with_working_dir(&config_root)
            .with_roots(BrowseRoots::new(std::slice::from_ref(&root)))
            .with_repos_lock(reason);
        let router = commitsmith_server::router(shared(manager));
        let (status, json) = call(&router, "GET", "/api/settings", None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(json["repos_locked"], true);
        assert_eq!(json["editable"]["repos"], false);
        assert_eq!(json["repos_lock_reason"], expected);

        let body = serde_json::json!({"repo": picked.display().to_string()}).to_string();
        let (status, json) = call(&router, "POST", "/api/open", Some(&body)).await;
        assert_eq!(status, StatusCode::CONFLICT, "{json}");
        assert!(
            json["error"]
                .as_str()
                .is_some_and(|message| message.contains(expected)),
            "{json}"
        );
        let remove = serde_json::json!({"path": listed.display().to_string()}).to_string();
        let (status, json) = call(&router, "POST", "/api/repos/remove", Some(&remove)).await;
        assert_eq!(status, StatusCode::CONFLICT, "{json}");
        assert!(
            json["error"]
                .as_str()
                .is_some_and(|message| message.contains(expected)),
            "{json}"
        );

        // Already-listed repositories still open normally.
        let open = serde_json::json!({"repo": listed.display().to_string()}).to_string();
        let (status, _) = call(&router, "POST", "/api/open", Some(&open)).await;
        assert_eq!(status, StatusCode::OK);
        let _ = std::fs::remove_dir_all(config_root);
    }
    let _ = std::fs::remove_dir_all(root);
    let _ = std::fs::remove_dir_all(listed);
}

#[tokio::test]
async fn an_unparseable_user_config_is_not_overwritten_by_settings_or_open() {
    let root = scratch("broken-root");
    let demo = repository_in(&root, "demo");
    let config_root = scratch("broken-config");
    let user_file = user_config(&config_root, "broken = [\n");
    let manager = SessionManager::new(AllowList::new(&[]))
        .with_user_config_root(&config_root)
        .with_working_dir(&config_root)
        .with_roots(BrowseRoots::new(std::slice::from_ref(&root)));
    let router = commitsmith_server::router(shared(manager));

    let (status, json) = call(
        &router,
        "POST",
        "/api/settings",
        Some(r#"{"patch":{"emoji":false}}"#),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{json}");
    assert!(
        json["error"].as_str().is_some_and(
            |message| message.contains("cannot parse") && message.contains("config.toml")
        ),
        "{json}"
    );
    assert_eq!(std::fs::read_to_string(&user_file).unwrap(), "broken = [\n");

    let body = serde_json::json!({"repo": demo.display().to_string()}).to_string();
    let (status, json) = call(&router, "POST", "/api/open", Some(&body)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{json}");
    assert!(
        json["error"]
            .as_str()
            .is_some_and(|message| message.contains("cannot parse")),
        "{json}"
    );
    assert_eq!(std::fs::read_to_string(&user_file).unwrap(), "broken = [\n");
    let (_, json) = call(&router, "GET", "/api/settings", None).await;
    assert_eq!(json["repos"], serde_json::json!([]));
    let _ = std::fs::remove_dir_all(config_root);
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn settings_validation_returns_400_with_the_field_name() {
    let config_root = scratch("validation-config");
    let manager = SessionManager::new(AllowList::new(&[]))
        .with_user_config_root(&config_root)
        .with_working_dir(&config_root);
    let router = commitsmith_server::router(shared(manager));
    for (body, field) in [
        (r#"{"patch":{"reference":"Mentions"}}"#, "reference"),
        (
            r#"{"patch":{"branch_template":"{type}/{owner}/{slug}"}}"#,
            "branch_template",
        ),
        (r#"{"patch":{"author":"MHI"}}"#, "author"),
        (r#"{"patch":{"prefix":"MHI"}}"#, "prefix"),
        (r#"{"patch":{"ticket_prefix":"1BAD"}}"#, "ticket_prefix"),
        (r#"{"patch":{"profile":"nope"}}"#, "profile"),
        (r#"{"patch":{"max_subject":0}}"#, "max_subject"),
        (
            r#"{"patch":{"recommended_subject":0}}"#,
            "recommended_subject",
        ),
        (r#"{"patch":{"history_depth":0}}"#, "history_depth"),
    ] {
        let (status, json) = call(&router, "POST", "/api/settings", Some(body)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}: {json}");
        assert!(
            json["error"]
                .as_str()
                .is_some_and(|message| message.contains(field)),
            "{body}: {json}"
        );
    }
    // Unknown patch keys (including repos) are refused as a bad body.
    let (status, json) = call(
        &router,
        "POST",
        "/api/settings",
        Some(r#"{"patch":{"repos":[]}}"#),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{json}");
    // Nothing was written by any refused request.
    assert!(!config_root.join("commitsmith/config.toml").exists());
    let _ = std::fs::remove_dir_all(config_root);
}

#[tokio::test]
async fn version_is_served_in_repos_settings_and_snapshot() {
    let repo = repository("version-api");
    let router = app(&[repo.display().to_string()]);
    let version = env!("CARGO_PKG_VERSION");

    let (status, json) = call(&router, "GET", "/api/repos", None).await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(json["version"], version);

    let (status, json) = call(&router, "GET", "/api/settings", None).await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(json["version"], version);

    let open = serde_json::json!({ "repo": repo.display().to_string() }).to_string();
    let (status, json) = call(&router, "POST", "/api/open", Some(&open)).await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(json["version"], version);
    assert_eq!(json["config"]["emoji"], true);
    assert_eq!(json["config"]["ticket_prefix"], "TICKET");
    let _ = std::fs::remove_dir_all(repo);
}

#[tokio::test]
async fn git_config_reads_effective_values_and_writes_only_the_global_file() {
    let repo = repository("git-config");
    let config_root = scratch("git-config-global");
    let global = config_root.join("global.gitconfig");
    let manager = SessionManager::new(AllowList::new(&[repo.display().to_string()]))
        .with_config(Config::conventional())
        .with_working_dir(&repo)
        .with_git_global_config(&global);
    let router = commitsmith_server::router(shared(manager));

    // Works without a session; nothing is set yet.
    let (status, json) = call(&router, "GET", "/api/git-config", None).await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(json["name"], "");
    assert_eq!(json["email"], "");
    assert_eq!(json["name_source"], "unset");
    assert_eq!(json["email_source"], "unset");
    assert_eq!(json["local_name"], "");
    assert_eq!(json["local_email"], "");

    // Writes both keys globally; no session means no snapshot.
    let (status, json) = call(
        &router,
        "POST",
        "/api/git-config",
        Some(r#"{"patch":{"name":"Marc Hinte","email":"marc@example.com"}}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(json["git_config"]["name"], "Marc Hinte");
    assert_eq!(json["git_config"]["email"], "marc@example.com");
    assert_eq!(json["git_config"]["name_source"], "global");
    assert_eq!(json["git_config"]["email_source"], "global");
    assert!(
        json["git_config"]["global_path"]
            .as_str()
            .is_some_and(|path| path.ends_with("global.gitconfig")),
        "{json}"
    );
    assert!(json["snapshot"].is_null());
    assert!(global.exists(), "the global file was created");

    // A local override wins and is reported as local; the global values stay.
    let _ = git(&repo, &["config", "--local", "--unset", "user.email"]);
    git(&repo, &["config", "--local", "user.name", "Local Name"]).unwrap();
    let open = serde_json::json!({ "repo": repo.display().to_string() }).to_string();
    let (status, _) = call(&router, "POST", "/api/open", Some(&open)).await;
    assert_eq!(status, StatusCode::OK);
    let (status, json) = call(&router, "GET", "/api/git-config", None).await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(json["name"], "Local Name");
    assert_eq!(json["name_source"], "local");
    assert_eq!(json["local_name"], "Local Name");
    assert_eq!(json["email"], "marc@example.com");
    assert_eq!(json["email_source"], "global");
    assert_eq!(json["local_email"], "");

    // Writing only the email leaves the local override alone and returns the
    // fresh identity plus the open snapshot.
    let (status, json) = call(
        &router,
        "POST",
        "/api/git-config",
        Some(r#"{"patch":{"email":"new@example.com"}}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(json["git_config"]["name"], "Local Name");
    assert_eq!(json["git_config"]["name_source"], "local");
    assert_eq!(json["git_config"]["email"], "new@example.com");
    assert_eq!(json["git_config"]["email_source"], "global");
    assert!(json["snapshot"].is_object(), "{json}");
    let text = std::fs::read_to_string(&global).unwrap();
    assert!(text.contains("new@example.com"), "{text}");
    assert!(text.contains("Marc Hinte"), "{text}");
    assert!(!text.contains("Local Name"), "{text}");

    // Empty, whitespace and line breaks are refused; the file stays as it was.
    for body in [
        r#"{"patch":{"name":""}}"#,
        r#"{"patch":{"name":"   "}}"#,
        r#"{"patch":{"email":"a\nb"}}"#,
    ] {
        let (status, json) = call(&router, "POST", "/api/git-config", Some(body)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}: {json}");
        assert!(!json["error"].as_str().unwrap().is_empty(), "{json}");
    }
    assert_eq!(std::fs::read_to_string(&global).unwrap(), text);
    // Unknown patch keys are a bad body.
    let (status, _) = call(
        &router,
        "POST",
        "/api/git-config",
        Some(r#"{"patch":{"user":"nope"}}"#),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let _ = std::fs::remove_dir_all(config_root);
    let _ = std::fs::remove_dir_all(repo);
}

#[tokio::test]
async fn bisect_actions_work_over_http_and_survive_a_snapshot() {
    let dir = repository("bisect-http");
    extra_commit(&dir, "b.txt", "chore: c2");
    extra_commit(&dir, "c.txt", "chore: c3");
    let good = git(&dir, &["rev-parse", "HEAD~2"]).unwrap();
    let bad = git(&dir, &["rev-parse", "HEAD"]).unwrap();
    let router = app(&[dir.display().to_string()]);
    let open = serde_json::json!({ "repo": dir.display().to_string() }).to_string();
    let (status, _) = call(&router, "POST", "/api/open", Some(&open)).await;
    assert_eq!(status, StatusCode::OK);

    let start =
        serde_json::json!({ "action": "bisect_start", "good": good.trim(), "bad": bad.trim() })
            .to_string();
    let (status, json) = call(&router, "POST", "/api/action", Some(&start)).await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(json["bisect"]["running"], true);
    assert_eq!(json["bisect"]["original"], "main");

    // The next candidate is marked good over the same route and settles.
    let mark = r#"{"action":"bisect_mark","verdict":"good"}"#.to_string();
    let (status, json) = call(&router, "POST", "/api/action", Some(&mark)).await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(json["bisect"]["running"], false);
    assert_eq!(json["bisect"]["first_bad"]["id"], bad.trim());

    let (status, json) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"bisect_reset"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert!(json["bisect"].is_null());
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn remote_actions_require_a_session_refresh_the_snapshot_and_map_errors() {
    let bare = bare_remote("remote-http-bare");
    let repo = repository("remote-http-a");
    git(&repo, &["remote", "add", "origin", bare.to_str().unwrap()]).unwrap();
    git(&repo, &["push", "-q", "-u", "origin", "main"]).unwrap();
    let other = clone_remote(&bare, "remote-http-b");
    let manager = SessionManager::new(AllowList::new(&[repo.display().to_string()]))
        .with_config(Config::conventional())
        .with_working_dir(&repo);
    let router = commitsmith_server::router(shared(manager));

    // No session: every remote route is a 409.
    for uri in ["/api/remote/fetch", "/api/remote/pull", "/api/remote/push"] {
        let (status, json) = call(&router, "POST", uri, None).await;
        assert_eq!(status, StatusCode::CONFLICT, "{uri}: {json}");
        assert!(
            json["error"]
                .as_str()
                .unwrap()
                .contains("no repository open")
        );
    }

    let open = serde_json::json!({ "repo": repo.display().to_string() }).to_string();
    let (status, _) = call(&router, "POST", "/api/open", Some(&open)).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"set_field","field":"subject","value":"keep this draft"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // The other clone pushes a commit; fetch makes it visible in the snapshot.
    extra_commit(&other, "b.txt", "feat: from b");
    git(&other, &["push", "-q"]).unwrap();
    let (status, json) = call(&router, "POST", "/api/remote/fetch", None).await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert!(
        json["message"]
            .as_str()
            .is_some_and(|text| !text.is_empty()),
        "{json}"
    );
    let main = json["snapshot"]["branches"]
        .as_array()
        .unwrap()
        .iter()
        .find(|branch| branch["name"] == "main")
        .expect("main is listed");
    assert_eq!(main["behind"], 1, "{json}");
    assert_eq!(main["ahead"], 0, "{json}");

    // Pull fast-forwards, refreshes the branch counts and keeps the draft.
    let (status, json) = call(&router, "POST", "/api/remote/pull", None).await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert!(
        json["message"]
            .as_str()
            .is_some_and(|text| !text.is_empty()),
        "{json}"
    );
    let main = json["snapshot"]["branches"]
        .as_array()
        .unwrap()
        .iter()
        .find(|branch| branch["name"] == "main")
        .expect("main is listed");
    assert_eq!(main["behind"], 0, "{json}");
    assert_eq!(main["ahead"], 0, "{json}");
    assert_eq!(json["snapshot"]["form"]["subject"], "keep this draft");
    assert_eq!(
        git(&repo, &["rev-parse", "HEAD"]).unwrap().trim(),
        git(&bare, &["rev-parse", "main"]).unwrap().trim()
    );

    // Push updates the bare remote; the draft is still untouched.
    extra_commit(&repo, "a.txt", "feat: from a");
    let (status, json) = call(&router, "POST", "/api/remote/push", None).await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(
        git(&bare, &["rev-parse", "main"]).unwrap().trim(),
        git(&repo, &["rev-parse", "HEAD"]).unwrap().trim()
    );

    // A dirty tree is a 409 with git's reason.
    std::fs::write(repo.join("a.txt"), "dirty\n").unwrap();
    let (status, json) = call(&router, "POST", "/api/remote/pull", None).await;
    assert_eq!(status, StatusCode::CONFLICT, "{json}");
    assert!(
        json["error"]
            .as_str()
            .is_some_and(|message| message.contains("working tree")),
        "{json}"
    );
    git(&repo, &["checkout", "--", "a.txt"]).unwrap();

    // An unknown remote is a 409 state refusal.
    let (status, json) = call(
        &router,
        "POST",
        "/api/remote/fetch",
        Some(r#"{"remote":"nope"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{json}");
    assert!(
        json["error"]
            .as_str()
            .is_some_and(|message| message.contains("not configured")),
        "{json}"
    );

    // A remote that does not answer is a 502 with git's message.
    git(
        &repo,
        &["remote", "set-url", "origin", "/nonexistent/repo.git"],
    )
    .unwrap();
    let (status, json) = call(&router, "POST", "/api/remote/fetch", None).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{json}");
    assert!(
        json["error"]
            .as_str()
            .is_some_and(|message| !message.is_empty()),
        "{json}"
    );
    let _ = std::fs::remove_dir_all(repo);
    let _ = std::fs::remove_dir_all(other);
    let _ = std::fs::remove_dir_all(bare);
}

#[tokio::test]
async fn remote_routes_stay_behind_the_bearer_token() {
    let access = Access::new(
        Some("s3cret".to_string()),
        Vec::new(),
        IpAddr::V4(Ipv4Addr::LOCALHOST),
    );
    let router = router_with_access(
        shared(SessionManager::new(AllowList::new(&[])).with_config(Config::conventional())),
        None,
        &access,
    );
    for uri in ["/api/remote/fetch", "/api/remote/pull", "/api/remote/push"] {
        let (status, _, json) = send(&router, "POST", uri, &[], None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{uri}: {json}");
    }
}

#[tokio::test]
async fn amend_on_a_pushed_head_runs_over_http_and_the_snapshot_carries_the_warning() {
    let bare = bare_remote("r7-http-pushed-bare");
    let repo = repository("r7-http-pushed");
    git(&repo, &["remote", "add", "origin", bare.to_str().unwrap()]).unwrap();
    git(&repo, &["push", "-q", "-u", "origin", "main"]).unwrap();
    let router = app(&[repo.display().to_string()]);
    let open = serde_json::json!({ "repo": repo.display().to_string() }).to_string();
    let (status, _) = call(&router, "POST", "/api/open", Some(&open)).await;
    assert_eq!(status, StatusCode::OK);
    let before = git(&repo, &["rev-parse", "HEAD"])
        .unwrap()
        .trim()
        .to_string();

    // The snapshot warns: HEAD is on an upstream and not ahead.
    let (status, json) = call(&router, "GET", "/api/snapshot", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["head_pushed"], true, "{json}");
    assert_eq!(json["amending"], false, "{json}");

    let (status, json) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"amend_load","replace":true}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(json["amending"], true, "{json}");
    assert_eq!(
        json["head_pushed"], true,
        "the warn banner stays on: {json}"
    );
    assert_eq!(json["form"]["subject"], "init", "{json}");

    let (status, json) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"set_field","field":"subject","value":"amended over http"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{json}");
    let (status, json) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"commit"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(json["amending"], false, "{json}");
    assert_eq!(
        json["head_pushed"], false,
        "now one ahead of the old upstream: {json}"
    );
    assert_ne!(
        git(&repo, &["rev-parse", "HEAD"]).unwrap().trim(),
        before,
        "HEAD was rewritten"
    );
    assert_eq!(
        git(&repo, &["log", "-1", "--format=%s"]).unwrap().trim(),
        "chore: amended over http",
        "the amended message keeps the old type"
    );
    assert_eq!(
        git(&repo, &["rev-list", "--count", "HEAD"]).unwrap().trim(),
        "1",
        "amend replaced the commit instead of adding one"
    );
    let _ = std::fs::remove_dir_all(repo);
    let _ = std::fs::remove_dir_all(bare);
}

#[tokio::test]
async fn stash_and_cherry_pick_conflict_work_over_http() {
    let dir = repository("r7-http-tools");
    let router = app(&[dir.display().to_string()]);
    let open = serde_json::json!({ "repo": dir.display().to_string() }).to_string();
    let (status, _) = call(&router, "POST", "/api/open", Some(&open)).await;
    assert_eq!(status, StatusCode::OK);

    std::fs::write(dir.join("a.txt"), "changed\n").unwrap();
    let (status, json) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"stash_push","message":"wip http","untracked":false}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(json["message"], "stashed");
    assert_eq!(json["stashes"].as_array().unwrap().len(), 1, "{json}");
    assert!(
        !json["files"]
            .as_array()
            .unwrap()
            .iter()
            .any(|file| file["path"] == "a.txt"),
        "{json}"
    );
    let index = json["stashes"][0]["index"].as_u64().unwrap();
    let apply = serde_json::json!({ "action": "stash_apply", "index": index }).to_string();
    let (status, json) = call(&router, "POST", "/api/action", Some(&apply)).await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(
        json["stashes"].as_array().unwrap().len(),
        1,
        "apply keeps the entry"
    );
    let drop = serde_json::json!({ "action": "stash_drop", "index": index }).to_string();
    let (status, json) = call(&router, "POST", "/api/action", Some(&drop)).await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert!(json["stashes"].as_array().unwrap().is_empty(), "{json}");
    git(&dir, &["checkout", "--", "a.txt"]).unwrap();

    // A conflicting cherry-pick answers 200 with the conflict banner.
    git(&dir, &["checkout", "-q", "-b", "side"]).unwrap();
    std::fs::write(dir.join("a.txt"), "side\n").unwrap();
    git(&dir, &["add", "a.txt"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "feat: side change"]).unwrap();
    let side = git(&dir, &["rev-parse", "HEAD"])
        .unwrap()
        .trim()
        .to_string();
    git(&dir, &["checkout", "-q", "main"]).unwrap();
    std::fs::write(dir.join("a.txt"), "main\n").unwrap();
    git(&dir, &["add", "a.txt"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "feat: main change"]).unwrap();
    let target = serde_json::json!({ "action": "cherry_pick", "id": side }).to_string();
    let (status, json) = call(&router, "POST", "/api/action", Some(&target)).await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(json["conflict"]["kind"], "cherry_pick", "{json}");
    assert!(
        json["message"]
            .as_str()
            .is_some_and(|text| text.starts_with("cherry-pick has conflicts")),
        "{json}"
    );

    // While the conflict is set, commit is a 409.
    let (status, json) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"commit"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{json}");
    assert!(
        json["error"]
            .as_str()
            .is_some_and(|text| text.contains("conflict")),
        "{json}"
    );

    std::fs::write(dir.join("a.txt"), "resolved\n").unwrap();
    let (status, json) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"stage","paths":["a.txt"]}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(json["conflict"]["kind"], "cherry_pick", "{json}");
    let (status, json) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"cherry_pick_continue"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert!(json["conflict"].is_null(), "{json}");
    assert_eq!(
        git(&dir, &["log", "-1", "--format=%s"]).unwrap().trim(),
        "feat: side change"
    );

    // Undo and a soft reset back to the first commit run over HTTP too.
    let (status, json) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"undo_last"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(json["message"], "undid last commit (soft)");
    let root = git(&dir, &["rev-list", "--max-parents=0", "HEAD"])
        .unwrap()
        .trim()
        .to_string();
    let reset = serde_json::json!({ "action": "reset_to", "id": root, "mode": "soft" }).to_string();
    let (status, json) = call(&router, "POST", "/api/action", Some(&reset)).await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert!(
        json["message"]
            .as_str()
            .is_some_and(|text| text.starts_with("reset to ") && text.ends_with("(soft)")),
        "{json}"
    );
    assert!(
        json["reflog"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["action"]
                .as_str()
                .is_some_and(|action| action.starts_with("reset"))),
        "{json}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn merge_preview_conflict_and_continue_work_over_http() {
    let dir = repository("r8-http-merge");
    git(&dir, &["checkout", "-q", "-b", "side"]).unwrap();
    std::fs::write(dir.join("a.txt"), "side\n").unwrap();
    git(&dir, &["add", "a.txt"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "feat: side change"]).unwrap();
    let side_id = git(&dir, &["rev-parse", "HEAD"])
        .unwrap()
        .trim()
        .to_string();
    git(&dir, &["checkout", "-q", "main"]).unwrap();
    std::fs::write(dir.join("a.txt"), "main\n").unwrap();
    git(&dir, &["add", "a.txt"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "feat: main change"]).unwrap();
    let head = git(&dir, &["rev-parse", "HEAD"])
        .unwrap()
        .trim()
        .to_string();

    // Open only after the fixture is built: the session watcher reads git in
    // the background and can briefly hold the index lock.
    let router = app(&[dir.display().to_string()]);
    let open = serde_json::json!({ "repo": dir.display().to_string() }).to_string();
    let (status, _) = call(&router, "POST", "/api/open", Some(&open)).await;
    assert_eq!(status, StatusCode::OK);

    let preview =
        serde_json::json!({ "action": "branch_preview", "kind": "merge", "source": "side" })
            .to_string();
    let (status, json) = call(&router, "POST", "/api/action", Some(&preview)).await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(json["preview"]["kind"], "merge", "{json}");
    assert_eq!(json["preview"]["source"], "side", "{json}");
    assert_eq!(json["preview"]["head"], head, "{json}");
    assert_eq!(json["preview"]["source_id"], side_id, "{json}");
    assert_eq!(json["preview"]["conflicts"][0], "a.txt", "{json}");
    assert_eq!(json["preview"]["can_execute"], false, "{json}");
    assert_eq!(
        json["preview"]["commits"][0]["summary"],
        "feat: side change"
    );
    assert!(json["operation"].is_null(), "{json}");

    let merge = serde_json::json!({
        "action": "branch_merge",
        "source": "side",
        "head": head,
        "source_id": side_id,
    })
    .to_string();
    let (status, json) = call(&router, "POST", "/api/action", Some(&merge)).await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(json["operation"]["kind"], "merge", "{json}");
    assert_eq!(json["operation"]["conflicts"][0], "a.txt", "{json}");
    assert_eq!(json["operation"]["can_continue"], false, "{json}");
    assert!(
        json["conflict"].is_null(),
        "the operation banner wins: {json}"
    );
    assert!(
        json["message"]
            .as_str()
            .is_some_and(|text| text.starts_with("merge has conflicts")),
        "{json}"
    );

    let (status, json) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"commit"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{json}");

    std::fs::write(dir.join("a.txt"), "resolved\n").unwrap();
    let (status, json) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"stage","paths":["a.txt"]}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(json["operation"]["can_continue"], true, "{json}");
    assert_eq!(json["conflict"], serde_json::Value::Null, "{json}");

    let (status, json) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"operation_continue"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert!(json["operation"].is_null(), "{json}");
    assert_eq!(json["message"], "merge continued", "{json}");
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn conflict_files_resolve_and_open_work_over_http() {
    let dir = repository("r8b-http-conflict");
    git(&dir, &["checkout", "-q", "-b", "side"]).unwrap();
    std::fs::write(dir.join("a.txt"), "side\n").unwrap();
    git(&dir, &["add", "a.txt"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "feat: side change"]).unwrap();
    let side_id = git(&dir, &["rev-parse", "HEAD"])
        .unwrap()
        .trim()
        .to_string();
    git(&dir, &["checkout", "-q", "main"]).unwrap();
    std::fs::write(dir.join("a.txt"), "main\n").unwrap();
    git(&dir, &["add", "a.txt"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "feat: main change"]).unwrap();
    let head = git(&dir, &["rev-parse", "HEAD"])
        .unwrap()
        .trim()
        .to_string();

    let router = app(&[dir.display().to_string()]);
    let open = serde_json::json!({ "repo": dir.display().to_string() }).to_string();
    let (status, _) = call(&router, "POST", "/api/open", Some(&open)).await;
    assert_eq!(status, StatusCode::OK);

    let merge = serde_json::json!({
        "action": "branch_merge",
        "source": "side",
        "head": head,
        "source_id": side_id,
    })
    .to_string();
    let (status, json) = call(&router, "POST", "/api/action", Some(&merge)).await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(json["operation"]["files"][0]["path"], "a.txt", "{json}");
    assert_eq!(json["operation"]["files"][0]["ours"], "main\n", "{json}");
    assert_eq!(json["operation"]["files"][0]["theirs"], "side\n", "{json}");
    assert_eq!(json["operation"]["files"][0]["base"], "x", "{json}");
    assert_eq!(json["operation"]["files"][0]["binary"], false, "{json}");
    assert_eq!(json["operation"]["files"][0]["too_large"], false, "{json}");
    assert!(json["conflict_file"].is_null(), "{json}");

    // The diff of an unmerged file is the raw work-tree text with markers.
    let (status, json) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"diff","path":"a.txt","staged":false}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert!(
        json["diff"]["text"]
            .as_str()
            .is_some_and(|text| text.contains("<<<<<<<")),
        "{json}"
    );

    // Open the modal: sides and the work-tree text come back.
    let (status, json) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"conflict_open","path":"a.txt"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(json["conflict_file"]["path"], "a.txt", "{json}");
    assert_eq!(json["conflict_file"]["ours"], "main\n", "{json}");
    assert_eq!(json["conflict_file"]["theirs"], "side\n", "{json}");
    assert!(
        json["conflict_file"]["text"]
            .as_str()
            .is_some_and(|text| text.contains("=======")),
        "{json}"
    );

    // A write action is still refused while the conflict is open.
    let (status, json) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"commit"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{json}");

    // An unknown choice is a 400.
    let (status, json) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"conflict_resolve","path":"a.txt","choice":"union"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{json}");
    assert!(
        json["error"]
            .as_str()
            .is_some_and(|text| text.contains("unknown choice")),
        "{json}"
    );

    // Saving writes the work tree only and keeps the modal open.
    let save = serde_json::json!({
        "action": "conflict_save",
        "path": "a.txt",
        "text": "hand edited\n",
    })
    .to_string();
    let (status, json) = call(&router, "POST", "/api/action", Some(&save)).await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(json["conflict_file"]["text"], "hand edited\n", "{json}");
    assert_eq!(
        std::fs::read_to_string(dir.join("a.txt")).unwrap(),
        "hand edited\n"
    );
    assert!(
        git(&dir, &["diff", "--name-only", "--diff-filter=U"])
            .unwrap()
            .contains("a.txt"),
        "saving stages nothing"
    );

    // Resolving with "both" stages ours, a newline, theirs and closes the modal.
    let (status, json) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"conflict_resolve","path":"a.txt","choice":"both"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(
        json["message"], "a.txt: both übernommen und gestaged",
        "{json}"
    );
    assert!(json["conflict_file"].is_null(), "{json}");
    assert_eq!(json["operation"]["can_continue"], true, "{json}");
    assert_eq!(
        json["operation"]["conflicts"],
        serde_json::json!([]),
        "{json}"
    );
    assert_eq!(json["operation"]["files"], serde_json::json!([]), "{json}");
    assert_eq!(
        std::fs::read_to_string(dir.join("a.txt")).unwrap(),
        "main\n\nside\n"
    );
    assert_eq!(git(&dir, &["show", ":a.txt"]).unwrap(), "main\n\nside\n");

    // Opening a path that is no longer conflicted is a 400.
    let (status, json) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"conflict_open","path":"a.txt"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{json}");

    let (status, json) = call(
        &router,
        "POST",
        "/api/action",
        Some(r#"{"action":"operation_continue"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert!(json["operation"].is_null(), "{json}");
    let _ = std::fs::remove_dir_all(dir);
}
