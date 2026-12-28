//! The HTTP contract: health, repository list, open/close, snapshot, actions.

use std::net::{IpAddr, Ipv4Addr};
use std::path::PathBuf;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use commitsmith_core::infrastructure::config::Config;
use commitsmith_core::infrastructure::process::git;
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

fn app(allow: &[String]) -> axum::Router {
    commitsmith_server::router(shared(
        SessionManager::new(AllowList::new(allow)).with_config(Config::conventional()),
    ))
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

    let manager = SessionManager::new(AllowList::new(&[]))
        .with_config(Config::conventional())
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
