//! Integration tests for the v0.8.0 first-party web platform
//! endpoints: `GET /api/v2/status` and `POST /api/v2/users`
//! (registration). Nagoya-defined contracts (docs/protocol/lazer.md);
//! evidence level: integration-tested with a synthetic client over
//! real HTTP.

use std::sync::Arc;
use std::time::Duration;

use nagoya_core::{AccountService, AuthRateLimit, PresenceService, SessionService};
use nagoya_lazer_gateway::{router, LazerGatewayState};
use nagoya_storage::MemoryStorage;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

struct TestServer {
    addr: std::net::SocketAddr,
    shutdown: tokio::sync::oneshot::Sender<()>,
}

struct RawResponse {
    status: u16,
    body: Vec<u8>,
}

impl RawResponse {
    fn json(&self) -> serde_json::Value {
        serde_json::from_slice(&self.body).expect("response is JSON")
    }
}

impl TestServer {
    async fn start(configure: impl FnOnce(LazerGatewayState) -> LazerGatewayState) -> Self {
        let storage = Arc::new(MemoryStorage::new());
        let accounts = Arc::new(AccountService::new(
            storage.clone(),
            AuthRateLimit {
                capacity: 1000,
                refill_per_sec: 100.0,
            },
        ));
        let sessions = Arc::new(SessionService::new(
            storage.clone(),
            Duration::from_secs(3600),
        ));
        let presence = Arc::new(PresenceService::new());
        let state = configure(LazerGatewayState::new(
            accounts,
            sessions,
            presence,
            Duration::from_secs(3600),
        ));

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let app = router(Arc::new(state));
        tokio::spawn(async move {
            axum::serve(
                listener,
                app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
            )
            .with_graceful_shutdown(async move {
                let _ = rx.await;
            })
            .await
            .unwrap();
        });
        Self { addr, shutdown: tx }
    }

    async fn get(&self, path: &str) -> RawResponse {
        request(self.addr, "GET", path, &[], &[]).await
    }

    async fn post_json(&self, path: &str, body: &str) -> RawResponse {
        request(
            self.addr,
            "POST",
            path,
            &[("Content-Type", "application/json")],
            body.as_bytes(),
        )
        .await
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let shutdown = std::mem::replace(&mut self.shutdown, tx);
        let _ = shutdown.send(());
        drop(rx);
    }
}

async fn request(
    addr: std::net::SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> RawResponse {
    let mut stream = TcpStream::connect(addr).await.unwrap();
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nContent-Length: {}\r\n",
        body.len()
    );
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).await.unwrap();
    stream.write_all(body).await.unwrap();

    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await.unwrap();
    let text = String::from_utf8_lossy(&raw);
    let mut parts = text.splitn(2, "\r\n\r\n");
    let head = parts.next().unwrap_or("");
    let body = parts.next().unwrap_or("").as_bytes().to_vec();
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .unwrap_or(0);
    RawResponse { status, body }
}

#[tokio::test]
async fn status_reports_version_presence_and_uptime() {
    let server = TestServer::start(|s| s.with_storage_kind("memory")).await;
    let response = server.get("/api/v2/status").await;
    assert_eq!(response.status, 200);
    let json = response.json();
    assert!(json["version"].as_str().is_some_and(|v| !v.is_empty()));
    assert_eq!(json["online_users"].as_u64(), Some(0));
    assert!(json["uptime_seconds"].as_u64().is_some());
    assert!(json["time"].as_str().is_some_and(|t| t.ends_with('Z')));
    assert_eq!(json["storage"].as_str(), Some("memory"));
}

#[tokio::test]
async fn status_omits_storage_label_when_unconfigured() {
    let server = TestServer::start(|s| s).await;
    let response = server.get("/api/v2/status").await;
    assert_eq!(response.status, 200);
    assert!(response.json().get("storage").is_none());
}

#[tokio::test]
async fn registration_creates_a_raw_password_account_that_can_log_in() {
    let server = TestServer::start(|s| s).await;
    let response = server
        .post_json(
            "/api/v2/users",
            r#"{"username": "newplayer", "password": "correct-horse-9"}"#,
        )
        .await;
    assert_eq!(response.status, 201, "body: {:?}", response.json());
    let json = response.json();
    assert_eq!(json["username"].as_str(), Some("newplayer"));
    assert!(json["id"].as_i64().is_some_and(|id| id > 0));

    // The new account authenticates through the OAuth password grant
    // (raw-password credential kind, ADR-0005).
    let login = request(
        server.addr,
        "POST",
        "/oauth/token",
        &[("Content-Type", "application/x-www-form-urlencoded")],
        b"grant_type=password&client_id=5&client_secret=secret&username=newplayer&password=correct-horse-9",
    )
    .await;
    assert_eq!(login.status, 200, "body: {:?}", login.json());
    assert!(login.json()["access_token"].as_str().is_some());
}

#[tokio::test]
async fn registration_rejects_duplicates_and_invalid_input() {
    let server = TestServer::start(|s| s).await;
    let first = server
        .post_json(
            "/api/v2/users",
            r#"{"username": "someone", "password": "correct-horse-9"}"#,
        )
        .await;
    assert_eq!(first.status, 201);

    // Duplicate username (case-insensitive domain validation).
    let duplicate = server
        .post_json(
            "/api/v2/users",
            r#"{"username": "Someone", "password": "correct-horse-9"}"#,
        )
        .await;
    assert_eq!(duplicate.status, 409);

    // Too-short password.
    let short = server
        .post_json(
            "/api/v2/users",
            r#"{"username": "other1", "password": "short"}"#,
        )
        .await;
    assert_eq!(short.status, 422);

    // Invalid username charset.
    let bad_name = server
        .post_json(
            "/api/v2/users",
            r#"{"username": "bad name!", "password": "correct-horse-9"}"#,
        )
        .await;
    assert_eq!(bad_name.status, 422);
}

#[tokio::test]
async fn registration_rejects_malformed_bodies() {
    // Fresh server: the per-IP registration burst (5) is shared across
    // requests, so body-shape checks get their own server.
    let server = TestServer::start(|s| s).await;
    let missing = server
        .post_json("/api/v2/users", r#"{"username": "x"}"#)
        .await;
    assert_eq!(missing.status, 400);
    let malformed = server.post_json("/api/v2/users", "not json").await;
    assert_eq!(malformed.status, 400);
}

#[tokio::test]
async fn registration_is_rate_limited_per_client_ip() {
    let server = TestServer::start(|s| s).await;
    // Default burst is 5 per IP; the 6th rapid attempt is rejected.
    let mut statuses = Vec::new();
    for i in 0..6 {
        let response = server
            .post_json(
                "/api/v2/users",
                &format!(r#"{{"username": "user{i}", "password": "correct-horse-9"}}"#),
            )
            .await;
        statuses.push(response.status);
    }
    assert_eq!(
        statuses,
        vec![201, 201, 201, 201, 201, 429],
        "statuses: {statuses:?}"
    );
}

#[tokio::test]
async fn registration_can_be_disabled_by_the_operator() {
    let server = TestServer::start(|s| s.with_registration_enabled(false)).await;
    let response = server
        .post_json(
            "/api/v2/users",
            r#"{"username": "newplayer", "password": "correct-horse-9"}"#,
        )
        .await;
    assert_eq!(response.status, 403);
}

#[tokio::test]
async fn get_users_lookup_still_works_on_the_shared_path() {
    let server = TestServer::start(|s| s).await;
    // `GET /api/v2/users` keeps its batch-lookup meaning (disjoint
    // method on the registration path).
    let response = server.get("/api/v2/users?ids[]=3").await;
    // Lookup requires authentication; unauthenticated requests are
    // rejected honestly rather than treated as registration.
    assert_eq!(response.status, 401);
}

#[tokio::test]
async fn openapi_document_serves_the_web_platform_surface() {
    let server = TestServer::start(|s| s).await;
    let response = server.get("/api/v2/openapi.json").await;
    assert_eq!(response.status, 200);
    let json = response.json();
    assert_eq!(json["openapi"].as_str(), Some("3.0.3"));
    assert_eq!(json["info"]["title"].as_str(), Some("Nagoya API"));
    assert!(json["info"]["version"].as_str().is_some());

    // The core web platform endpoints are documented.
    let paths = json["paths"].as_object().expect("paths object");
    for path in [
        "/api/v2/status",
        "/api/v2/users",
        "/api/v2/users/{user}",
        "/api/v2/users/{user}/scores/{type}",
        "/api/v2/search",
        "/api/v2/rankings/{mode}/{type}",
        "/api/v2/beatmapsets/search",
        "/api/v2/rooms",
        "/api/v2/news",
        "/api/v2/news/{id}",
        "/api/v2/reports",
        "/api/v2/users/{user}/rank-history/{mode}",
        "/api/v2/rooms/{id}/matches",
        "/api/v2/friends",
        "/api/v2/blocks",
        "/api/v2/mutes",
        "/api/v2/notifications",
        "/api/v2/notifications/mark-read",
        "/api/v2/media/{id}/{variant}",
        "/api/v2/auth/avatar",
        "/api/v2/auth/profile-cover",
        "/api/v2/mod/beatmapsets/{set_id}/cover",
        "/api/v2/mod/news",
        "/api/v2/mod/news/{id}",
        "/api/v2/mod/news/{id}/artwork",
        "/oauth/token",
    ] {
        assert!(paths.contains_key(path), "missing documented path {path}");
    }
    // Registration is documented on the shared users path.
    assert!(paths["/api/v2/users"].get("post").is_some());
    assert!(paths["/api/v2/users"].get("get").is_some());

    // Every $ref resolves to a defined schema.
    let schemas = json["components"]["schemas"].as_object().expect("schemas");
    let mut refs = Vec::new();
    collect_refs(&json, &mut refs);
    for reference in refs {
        let name = reference
            .strip_prefix("#/components/schemas/")
            .expect("local schema ref");
        assert!(schemas.contains_key(name), "unresolved ref {reference}");
    }
}

fn collect_refs(value: &serde_json::Value, out: &mut Vec<String>) {
    match value {
        serde_json::Value::Object(map) => {
            for (k, v) in map {
                if k == "$ref" {
                    if let Some(r) = v.as_str() {
                        out.push(r.to_owned());
                    }
                } else {
                    collect_refs(v, out);
                }
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                collect_refs(item, out);
            }
        }
        _ => {}
    }
}
