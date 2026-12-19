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
use nagoya_lazer_gateway::{router, ClientRegistry, LazerGatewayState};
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
        Self::start_with_state(LazerGatewayState::new(
            accounts,
            sessions,
            presence,
            Duration::from_secs(3600),
        ))
        .await
    }

    async fn start_enforcing(registry_json: &str) -> Self {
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
        let registry = ClientRegistry::from_json(registry_json).unwrap();
        let state = LazerGatewayState::new(accounts, sessions, presence, Duration::from_secs(3600))
            .with_client_registry(registry);
        Self::start_with_state(state).await
    }

    async fn start_with_state(state: LazerGatewayState) -> Self {
        let state = Arc::new(state);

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
async fn password_grant_accepts_multipart_form_data() {
    // The ACTUAL osu!lazer client (pinned ppy/osu @ 88a1332 debug build)
    // sends the token request as multipart/form-data (observed
    // 2026-12-19 via the lab TLS proxy; see
    // docs/verification/actual-client-report.md). Nagoya must accept it
    // the same way it accepts urlencoded forms.
    let server = TestServer::start().await;
    server.register_raw_password_user("alice", "hunter2").await;

    let boundary = "-----------------------------28947758029299";
    let mut body = String::new();
    for (name, value) in [
        ("grant_type", "password"),
        ("client_id", "5"),
        ("client_secret", "nagoya"),
        ("scope", "*"),
        ("username", "alice"),
        ("password", "hunter2"),
    ] {
        body.push_str(&format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
        ));
    }
    body.push_str(&format!("--{boundary}--\r\n"));

    let response = request(
        server.addr,
        "POST",
        "/oauth/token",
        &[],
        body.as_bytes(),
        Some(&format!("multipart/form-data; boundary={boundary}")),
    )
    .await;
    assert_eq!(response.status, 200);
    let json = response.json();
    assert!(json["access_token"].as_str().is_some());
    assert!(json["refresh_token"].as_str().is_some());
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

    // Trailing-slash variant: the actual client requests "me/" when no
    // ruleset is given (GetMeRequest `Target => $"me/{Ruleset?.ShortName}"`,
    // observed 2026-12-19: GET /api/v2/me/ -> 404 before the route existed).
    let me_slash = request(
        server.addr,
        "GET",
        "/api/v2/me/",
        &[("Authorization", &format!("Bearer {access}"))],
        &[],
        None,
    )
    .await;
    assert_eq!(me_slash.status, 200);
    assert_eq!(me_slash.json()["username"].as_str(), Some("alice"));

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

/// Registry JSON with one confidential client (secret "s3cret") and one
/// public client allowed only the refresh grant.
fn enforcing_registry_json() -> String {
    let phc = nagoya_auth::PasswordHasher.hash("s3cret").unwrap();
    format!(
        r#"{{"clients":[
            {{"client_id":"confidential-app","confidential":true,"secret_phc":"{phc}","grants":["password","refresh_token"]}},
            {{"client_id":"public-app","confidential":false,"grants":["refresh_token"]}}
        ]}}"#
    )
}

#[tokio::test]
async fn enforcing_registry_rejects_unknown_clients() {
    let server = TestServer::start_enforcing(&enforcing_registry_json()).await;
    server.register_raw_password_user("alice", "hunter2").await;

    let response = post_form(
        server.addr,
        "/oauth/token",
        "grant_type=password&client_id=unknown&client_secret=x&username=alice&password=hunter2",
    )
    .await;
    assert_eq!(response.status, 401);
    assert_eq!(response.json()["error"].as_str(), Some("invalid_client"));

    // Missing client_id entirely.
    let response = post_form(
        server.addr,
        "/oauth/token",
        "grant_type=password&username=alice&password=hunter2",
    )
    .await;
    assert_eq!(response.status, 401);
    assert_eq!(response.json()["error"].as_str(), Some("invalid_client"));
}

#[tokio::test]
async fn enforcing_registry_validates_confidential_secrets() {
    let server = TestServer::start_enforcing(&enforcing_registry_json()).await;
    server.register_raw_password_user("alice", "hunter2").await;

    // Wrong secret.
    let response = post_form(
        server.addr,
        "/oauth/token",
        "grant_type=password&client_id=confidential-app&client_secret=wrong&username=alice&password=hunter2",
    )
    .await;
    assert_eq!(response.status, 401);
    assert_eq!(response.json()["error"].as_str(), Some("invalid_client"));

    // Missing secret.
    let response = post_form(
        server.addr,
        "/oauth/token",
        "grant_type=password&client_id=confidential-app&username=alice&password=hunter2",
    )
    .await;
    assert_eq!(response.status, 401);

    // Correct secret succeeds.
    let response = post_form(
        server.addr,
        "/oauth/token",
        "grant_type=password&client_id=confidential-app&client_secret=s3cret&username=alice&password=hunter2",
    )
    .await;
    assert_eq!(response.status, 200);
    assert!(response.json()["access_token"].is_string());
}

#[tokio::test]
async fn enforcing_registry_allowlists_grants_per_client() {
    let server = TestServer::start_enforcing(&enforcing_registry_json()).await;
    server.register_raw_password_user("alice", "hunter2").await;

    // The public client may not use the password grant.
    let response = post_form(
        server.addr,
        "/oauth/token",
        "grant_type=password&client_id=public-app&username=alice&password=hunter2",
    )
    .await;
    assert_eq!(response.status, 400);
    assert_eq!(
        response.json()["error"].as_str(),
        Some("unauthorized_client")
    );
}

#[tokio::test]
async fn concurrent_refresh_token_use_never_mints_two_pairs() {
    let server = TestServer::start().await;
    server.register_raw_password_user("alice", "hunter2").await;

    let login = post_form(
        server.addr,
        "/oauth/token",
        "grant_type=password&client_id=5&client_secret=nagoya&scope=*&username=alice&password=hunter2",
    )
    .await;
    assert_eq!(login.status, 200);
    let refresh = login.json()["refresh_token"].as_str().unwrap().to_owned();

    // Fire several concurrent refresh attempts with the same token.
    // Regardless of interleaving, at most one may succeed: the rotation
    // is compare-and-swap on the presented digest.
    let body = format!(
        "grant_type=refresh_token&client_id=5&client_secret=nagoya&scope=*&refresh_token={refresh}"
    );
    let mut handles = Vec::new();
    for _ in 0..4 {
        let addr = server.addr;
        let body = body.clone();
        handles.push(tokio::spawn(async move {
            post_form(addr, "/oauth/token", &body).await
        }));
    }
    let mut successes = 0;
    for handle in handles {
        let response = handle.await.unwrap();
        if response.status == 200 {
            successes += 1;
        } else {
            assert_eq!(response.status, 400);
            assert_eq!(response.json()["error"].as_str(), Some("invalid_grant"));
        }
    }
    assert!(
        successes <= 1,
        "at most one concurrent refresh may succeed, got {successes}"
    );

    // The presented token is dead either way.
    let reuse = post_form(server.addr, "/oauth/token", &body).await;
    assert_eq!(reuse.status, 400);
}

/// Log in with the password grant and return the access token.
async fn login_access_token(server: &TestServer, username: &str, password: &str) -> String {
    let response = post_form(
        server.addr,
        "/oauth/token",
        &format!(
            "grant_type=password&client_id=5&client_secret=nagoya&scope=*&username={username}&password={password}"
        ),
    )
    .await;
    assert_eq!(response.status, 200, "login failed: {:?}", response.json());
    response.json()["access_token"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn notifications_require_auth_and_return_the_client_bundle() {
    // Contract per ppy/osu @ 88a1332 GetNotificationsRequest /
    // APINotificationsBundle and ppy/osu-web @ 110e9d0
    // NotificationsController@index; observed against the actual lazer
    // client 2026-12-19 (docs/verification/actual-client-report.md).
    let server = TestServer::start().await;
    server.register_raw_password_user("alice", "hunter2").await;

    // Authentication is required (osu-web auth middleware).
    let anonymous = request(server.addr, "GET", "/api/v2/notifications", &[], &[], None).await;
    assert_eq!(anonymous.status, 401);

    // Without a configured socket URL the endpoint field is omitted.
    let access = login_access_token(&server, "alice", "hunter2").await;
    let response = request(
        server.addr,
        "GET",
        "/api/v2/notifications",
        &[("Authorization", &format!("Bearer {access}"))],
        &[],
        None,
    )
    .await;
    assert_eq!(response.status, 200);
    let json = response.json();
    assert_eq!(json["has_more"].as_bool(), Some(false));
    assert_eq!(json["notifications"].as_array().map(Vec::len), Some(0));
    assert_eq!(json["unread_count"].as_u64(), Some(0));
    assert!(json["notification_endpoint"].is_null());

    // With a configured URL the client can connect its realtime socket.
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
    let state = LazerGatewayState::new(
        accounts,
        sessions,
        Arc::new(PresenceService::new()),
        Duration::from_secs(3600),
    )
    .with_notifications_ws_url("wss://osu.localhost/api/v2/notifications/ws".to_owned());
    let configured = TestServer::start_with_state(state).await;
    configured
        .register_raw_password_user("alice", "hunter2")
        .await;
    let access = login_access_token(&configured, "alice", "hunter2").await;
    let response = request(
        configured.addr,
        "GET",
        "/api/v2/notifications",
        &[("Authorization", &format!("Bearer {access}"))],
        &[],
        None,
    )
    .await;
    assert_eq!(response.status, 200);
    assert_eq!(
        response.json()["notification_endpoint"].as_str(),
        Some("wss://osu.localhost/api/v2/notifications/ws")
    );
}

#[tokio::test]
async fn chat_ack_returns_silences_and_keeps_presence_online() {
    // Contract per ppy/osu @ 88a1332 ChatAckRequest/ChatAckResponse
    // (ChannelManager.SendAck heartbeat); observed against the actual
    // lazer client 2026-12-19.
    let server = TestServer::start().await;
    server.register_raw_password_user("alice", "hunter2").await;

    let anonymous = request(server.addr, "POST", "/api/v2/chat/ack", &[], &[], None).await;
    assert_eq!(anonymous.status, 401);

    let access = login_access_token(&server, "alice", "hunter2").await;
    let auth_header = format!("Bearer {access}");
    let auth = [("Authorization", auth_header.as_str())];

    // The client sends the ack with no parameters on first invocation,
    // then with multipart `since`/`history_since` fields; both must be
    // accepted (parameters are ignored: silences are not implemented).
    let first = request(server.addr, "POST", "/api/v2/chat/ack", &auth, &[], None).await;
    assert_eq!(first.status, 200);
    assert_eq!(first.json()["silences"].as_array().map(Vec::len), Some(0));

    let boundary = "-----------------------------28947758029299";
    let multipart = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"since\"\r\n\r\n7\r\n--{boundary}--\r\n"
    );
    let with_params = request(
        server.addr,
        "POST",
        "/api/v2/chat/ack",
        &auth,
        multipart.as_bytes(),
        Some(&format!("multipart/form-data; boundary={boundary}")),
    )
    .await;
    assert_eq!(with_params.status, 200);
    assert_eq!(
        with_params.json()["silences"].as_array().map(Vec::len),
        Some(0)
    );

    // The ack re-affirms the shared presence record (the same
    // PresenceService the stable gateway consumes): sign the session
    // out, verify the user is offline, then ack and verify the user is
    // online again.
    let token = nagoya_auth::SessionToken::parse(&access).expect("parseable token");
    let session = server
        .state
        .sessions
        .resolve(&token)
        .await
        .expect("resolve")
        .expect("session exists");
    let user_id = session.user_id;
    assert!(server.state.presence.get(user_id).is_some());
    server.state.presence.sign_out(session.id, user_id);
    assert!(server.state.presence.get(user_id).is_none());

    let reaffirmed = request(server.addr, "POST", "/api/v2/chat/ack", &auth, &[], None).await;
    assert_eq!(reaffirmed.status, 200);
    assert!(server.state.presence.get(user_id).is_some());
}
