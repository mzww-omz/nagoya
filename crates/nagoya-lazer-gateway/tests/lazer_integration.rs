//! End-to-end integration tests for the lazer gateway foundation.
//!
//! A synthetic client exercises the OAuth2 token endpoint and the
//! `/api/v2/me` subset over real HTTP against a live server.
//! Evidence level: integration-tested with a synthetic client; no real
//! osu!lazer client was used (docs/compatibility.md).

use std::sync::Arc;
use std::time::Duration;

use nagoya_core::{AccountService, AuthRateLimit, PresenceService, SessionService};
use nagoya_domain::CredentialKind;
use nagoya_lazer_gateway::{router, LazerGatewayState};
use nagoya_storage::MemoryStorage;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

struct TestServer {
    addr: std::net::SocketAddr,
    state: Arc<LazerGatewayState>,
    shutdown: tokio::sync::oneshot::Sender<()>,
}

impl TestServer {
    async fn start() -> Self {
        let storage = Arc::new(MemoryStorage::new());
        let accounts = Arc::new(AccountService::new(
            storage.clone(),
            AuthRateLimit {
                capacity: 100,
                refill_per_sec: 10.0,
            },
        ));
        let sessions = Arc::new(SessionService::new(
            storage.clone(),
            Duration::from_secs(3600),
        ));
        let presence = Arc::new(PresenceService::new());
        let state = Arc::new(LazerGatewayState::new(
            accounts,
            sessions,
            presence,
            Duration::from_secs(3600),
        ));

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let app = router(state.clone());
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
        Self {
            addr,
            state,
            shutdown: tx,
        }
    }

    async fn register_raw_password_user(&self, username: &str, password: &str) {
        self.state
            .accounts
            .register(username, password, CredentialKind::RawPassword)
            .await
            .unwrap();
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

struct RawResponse {
    status: u16,
    body: Vec<u8>,
}

impl RawResponse {
    fn json(&self) -> serde_json::Value {
        serde_json::from_slice(&self.body).expect("response is JSON")
    }
}

async fn request(
    addr: std::net::SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &[u8],
    content_type: Option<&str>,
) -> RawResponse {
    let mut stream = TcpStream::connect(addr).await.unwrap();
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nContent-Length: {}\r\n",
        body.len()
    );
    if let Some(ct) = content_type {
        req.push_str(&format!("Content-Type: {ct}\r\n"));
    }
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
    let status: u16 = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    RawResponse {
        status,
        body: raw[(head.len() + 4).min(raw.len())..].to_vec(),
    }
}

async fn post_form(addr: std::net::SocketAddr, path: &str, form: &str) -> RawResponse {
    request(
        addr,
        "POST",
        path,
        &[],
        form.as_bytes(),
        Some("application/x-www-form-urlencoded"),
    )
    .await
}

#[tokio::test]
async fn password_grant_issues_working_token_pair() {
    let server = TestServer::start().await;
    server.register_raw_password_user("alice", "hunter2").await;

    // Contract shape per ppy/osu OAuth.cs: grant_type, client_id,
    // client_secret, scope, username, password.
    let response = post_form(
        server.addr,
        "/oauth/token",
        "grant_type=password&client_id=5&client_secret=nagoya&scope=*&username=alice&password=hunter2",
    )
    .await;
    assert_eq!(response.status, 200);
    let json = response.json();
    let access = json["access_token"].as_str().unwrap().to_owned();
    let refresh = json["refresh_token"].as_str().unwrap().to_owned();
    assert_eq!(json["token_type"].as_str(), Some("Bearer"));
    assert_eq!(json["expires_in"].as_u64(), Some(3600));
    assert_eq!(access.len(), 43);
    assert_eq!(refresh.len(), 43);

    // The access token authenticates /api/v2/me.
    let me = request(
        server.addr,
        "GET",
        "/api/v2/me",
        &[("Authorization", &format!("Bearer {access}"))],
        &[],
        None,
    )
    .await;
    assert_eq!(me.status, 200);
    let me_json = me.json();
    assert_eq!(me_json["username"].as_str(), Some("alice"));
    assert_eq!(me_json["id"].as_i64(), Some(3));
    assert_eq!(me_json["is_online"].as_bool(), Some(true));
    assert_eq!(me_json["is_bot"].as_bool(), Some(false));

    // Ruleset-suffixed variant also works (GetMeRequest target shape).
    let me_osu = request(
        server.addr,
        "GET",
        "/api/v2/me/osu",
        &[("Authorization", &format!("Bearer {access}"))],
        &[],
        None,
    )
    .await;
    assert_eq!(me_osu.status, 200);

    // Unknown ruleset is a 404.
    let me_bad = request(
        server.addr,
        "GET",
        "/api/v2/me/notamode",
        &[("Authorization", &format!("Bearer {access}"))],
        &[],
        None,
    )
    .await;
    assert_eq!(me_bad.status, 404);

    // The refresh token rotates the pair; the old access token stops
    // resolving and the old refresh token cannot be reused.
    let refreshed = post_form(
        server.addr,
        "/oauth/token",
        &format!("grant_type=refresh_token&client_id=5&client_secret=nagoya&scope=*&refresh_token={refresh}"),
    )
    .await;
    assert_eq!(refreshed.status, 200);
    let new_json = refreshed.json();
    let new_access = new_json["access_token"].as_str().unwrap();
    let new_refresh = new_json["refresh_token"].as_str().unwrap();
    assert_ne!(new_access, access);
    assert_ne!(new_refresh, refresh);

    let old_me = request(
        server.addr,
        "GET",
        "/api/v2/me",
        &[("Authorization", &format!("Bearer {access}"))],
        &[],
        None,
    )
    .await;
    assert_eq!(old_me.status, 401, "old access token must be revoked");

    let reuse = post_form(
        server.addr,
        "/oauth/token",
        &format!("grant_type=refresh_token&client_id=5&client_secret=nagoya&scope=*&refresh_token={refresh}"),
    )
    .await;
    assert_eq!(reuse.status, 400, "old refresh token must not be reusable");
    assert_eq!(reuse.json()["error"].as_str(), Some("invalid_grant"));

    // The new pair works.
    let new_me = request(
        server.addr,
        "GET",
        "/api/v2/me",
        &[("Authorization", &format!("Bearer {new_access}"))],
        &[],
        None,
    )
    .await;
    assert_eq!(new_me.status, 200);
}

#[tokio::test]
async fn password_grant_rejects_bad_credentials() {
    let server = TestServer::start().await;
    server.register_raw_password_user("alice", "hunter2").await;

    let response = post_form(
        server.addr,
        "/oauth/token",
        "grant_type=password&client_id=5&client_secret=x&scope=*&username=alice&password=wrong",
    )
    .await;
    assert_eq!(response.status, 400);
    assert_eq!(response.json()["error"].as_str(), Some("invalid_grant"));

    let unknown = post_form(
        server.addr,
        "/oauth/token",
        "grant_type=password&client_id=5&client_secret=x&scope=*&username=mallory&password=wrong",
    )
    .await;
    assert_eq!(unknown.status, 400);
    assert_eq!(unknown.json()["error"].as_str(), Some("invalid_grant"));
}

#[tokio::test]
async fn stable_md5_accounts_cannot_use_password_grant() {
    let server = TestServer::start().await;
    // A stable-credential account (ADR-0005 kind enforcement).
    server
        .state
        .accounts
        .register(
            "stableuser",
            "5f4dcc3b5aa765d61d8327deb882cf99",
            CredentialKind::StableMd5Hex,
        )
        .await
        .unwrap();

    let response = post_form(
        server.addr,
        "/oauth/token",
        "grant_type=password&client_id=5&client_secret=x&scope=*&username=stableuser&password=5f4dcc3b5aa765d61d8327deb882cf99",
    )
    .await;
    assert_eq!(response.status, 400);
    assert_eq!(response.json()["error"].as_str(), Some("invalid_grant"));
}

#[tokio::test]
async fn unsupported_grant_types_are_rejected() {
    let server = TestServer::start().await;
    let response = post_form(
        server.addr,
        "/oauth/token",
        "grant_type=client_credentials&client_id=5&client_secret=x&scope=*",
    )
    .await;
    assert_eq!(response.status, 400);
    assert_eq!(
        response.json()["error"].as_str(),
        Some("unsupported_grant_type")
    );
}

#[tokio::test]
async fn me_requires_a_bearer_token() {
    let server = TestServer::start().await;
    let response = request(server.addr, "GET", "/api/v2/me", &[], &[], None).await;
    assert_eq!(response.status, 401);

    let garbage = request(
        server.addr,
        "GET",
        "/api/v2/me",
        &[("Authorization", "Bearer not-a-token")],
        &[],
        None,
    )
    .await;
    assert_eq!(garbage.status, 401);
}
