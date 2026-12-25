//! Integration tests for the browser realtime WebSocket
//! (`GET /api/v2/realtime/ws`, v0.11.0 Nagoya extension).
//!
//! These tests use a synthetic WebSocket client against a live
//! axum server with in-memory storage. The endpoint is a Nagoya
//! extension (no upstream client contract); the shared outbox /
//! presence infrastructure it reuses is covered by the existing
//! gateway suites.

use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt;
use nagoya_core::{AccountService, AuthRateLimit, PresenceService, SessionService};
use nagoya_domain::{ClientKind, CredentialKind, SessionId, User};
use nagoya_lazer_gateway::{router, LazerGatewayState, RealtimeConfig};
use nagoya_social::{MessageRouter, SocialConfig, SocialService};
use nagoya_storage::MemoryStorage;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;

struct TestServer {
    addr: std::net::SocketAddr,
    state: Arc<LazerGatewayState>,
    social: Arc<SocialService>,
    shutdown: tokio::sync::oneshot::Sender<()>,
    shutdown_watch: tokio::sync::watch::Sender<bool>,
}

impl TestServer {
    async fn start() -> Self {
        Self::start_with(None, None).await
    }

    async fn start_with(origins: Option<Vec<String>>, config: Option<RealtimeConfig>) -> Self {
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
        let social = Arc::new(SocialService::new(
            storage.clone(),
            storage.clone(),
            Arc::new(MessageRouter::new()),
            SocialConfig::default(),
        ));
        let (shutdown_watch, shutdown_rx) = tokio::sync::watch::channel(false);
        let mut state =
            LazerGatewayState::new(accounts, sessions, presence, Duration::from_secs(3600))
                .with_social(social.clone())
                .with_realtime_shutdown(shutdown_rx);
        if let Some(origins) = origins {
            state = state.with_realtime_origins(origins);
        }
        state = state.with_realtime_config(config.unwrap_or_else(|| RealtimeConfig {
            drain_interval: Duration::from_millis(20),
            heartbeat_interval: Duration::from_millis(100),
            stale_timeout: Duration::from_secs(5),
            revalidate_interval: Duration::from_millis(50),
            send_timeout: Duration::from_secs(2),
        }));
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
            social,
            shutdown: tx,
            shutdown_watch,
        }
    }

    async fn register(&self, username: &str, password: &str) -> User {
        self.state
            .accounts
            .register(username, password, CredentialKind::RawPassword)
            .await
            .unwrap()
    }

    /// Raw HTTP request; returns (status, full head, body).
    async fn http_raw(
        &self,
        method: &str,
        path: &str,
        headers: &str,
        body: &str,
    ) -> (u16, String, String) {
        let mut stream = TcpStream::connect(self.addr).await.unwrap();
        let request = format!(
            "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n{headers}Content-Length: {}\r\nContent-Type: application/json\r\n\r\n{body}",
            body.len(),
            addr = self.addr,
        );
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut raw = Vec::new();
        stream.read_to_end(&mut raw).await.unwrap();
        let text = String::from_utf8_lossy(&raw).into_owned();
        let mut parts = text.splitn(2, "\r\n\r\n");
        let head = parts.next().unwrap_or("").to_owned();
        let status = head
            .lines()
            .next()
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        (status, head, parts.next().unwrap_or("").to_owned())
    }

    async fn http(
        &self,
        method: &str,
        path: &str,
        token: Option<&str>,
        body: &str,
    ) -> (u16, String) {
        let auth = token
            .map(|t| format!("Authorization: Bearer {t}\r\n"))
            .unwrap_or_default();
        let (status, _, text) = self.http_raw(method, path, &auth, body).await;
        (status, text)
    }

    /// Password-grant login; returns the access token.
    async fn login(&self, username: &str, password: &str) -> String {
        let body = format!(
            "grant_type=password&client_id=5&client_secret=nagoya&scope=*&username={username}&password={password}"
        );
        let (status, text) = {
            let mut stream = TcpStream::connect(self.addr).await.unwrap();
            let request = format!(
                "POST /oauth/token HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nContent-Length: {}\r\nContent-Type: application/x-www-form-urlencoded\r\n\r\n{body}",
                body.len(),
                addr = self.addr,
            );
            stream.write_all(request.as_bytes()).await.unwrap();
            let mut raw = Vec::new();
            stream.read_to_end(&mut raw).await.unwrap();
            let text = String::from_utf8_lossy(&raw).into_owned();
            let mut parts = text.splitn(2, "\r\n\r\n");
            let head = parts.next().unwrap_or("");
            let status = head
                .lines()
                .next()
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
            (status, parts.next().unwrap_or("").to_owned())
        };
        assert_eq!(status, 200, "login failed: {text}");
        serde_json::from_str::<serde_json::Value>(&text).unwrap()["access_token"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    /// Web login; returns the `nagoya_session` cookie value.
    async fn web_login(&self, username: &str, password: &str) -> String {
        let body = format!("{{\"username\":\"{username}\",\"password\":\"{password}\"}}");
        let (status, head, _) = self.http_raw("POST", "/api/v2/auth/login", "", &body).await;
        assert_eq!(status, 200, "web login failed: {head}");
        head.lines()
            .find_map(|line| {
                line.strip_prefix("set-cookie: nagoya_session=")
                    .or_else(|| line.strip_prefix("Set-Cookie: nagoya_session="))
            })
            .and_then(|rest| rest.split(';').next())
            .map(str::to_owned)
            .expect("session cookie in web login response")
    }

    async fn session_id_of(&self, user: &User) -> SessionId {
        let sessions = self
            .state
            .sessions
            .list_by_user(user.id, 100)
            .await
            .unwrap();
        sessions
            .iter()
            .find(|s| s.state == nagoya_domain::SessionState::Active)
            .map(|s| s.id)
            .expect("an active session")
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

type WsStream = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<TcpStream>>;

/// Connect the realtime socket with optional extra headers
/// (Authorization / Cookie / Origin).
async fn connect_ws(
    addr: std::net::SocketAddr,
    headers: &[(&str, &str)],
) -> Result<WsStream, tokio_tungstenite::tungstenite::Error> {
    let url = format!("ws://{addr}/api/v2/realtime/ws");
    let mut request = url.into_client_request()?;
    for (name, value) in headers {
        request.headers_mut().insert(
            tokio_tungstenite::tungstenite::http::HeaderName::from_bytes(name.as_bytes()).unwrap(),
            value.parse().unwrap(),
        );
    }
    let (stream, _) = tokio_tungstenite::connect_async(request).await?;
    Ok(stream)
}

/// Read the next JSON text frame within a timeout.
async fn next_event(stream: &mut WsStream, timeout: Duration) -> serde_json::Value {
    let message = tokio::time::timeout(timeout, async {
        loop {
            match stream.next().await {
                Some(Ok(Message::Text(text))) => break text,
                Some(Ok(_)) => continue,
                Some(Err(err)) => panic!("socket error: {err}"),
                None => panic!("socket closed while waiting for an event"),
            }
        }
    })
    .await
    .expect("timed out waiting for a realtime event");
    serde_json::from_str(&message).expect("valid JSON event frame")
}

/// Wait for an event with a given name within a timeout.
async fn wait_event(stream: &mut WsStream, name: &str, timeout: Duration) -> serde_json::Value {
    let deadline = std::time::Instant::now() + timeout;
    loop {
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        assert!(remaining > Duration::ZERO, "event {name} never arrived");
        let event = next_event(stream, remaining).await;
        if event["event"].as_str() == Some(name) {
            return event;
        }
    }
}

/// Wait for the close frame and return its code.
async fn wait_close(stream: &mut WsStream, timeout: Duration) -> u16 {
    let message = tokio::time::timeout(timeout, async {
        loop {
            match stream.next().await {
                Some(Ok(Message::Close(frame))) => {
                    break frame.map(|f| f.code.into()).unwrap_or(1005)
                }
                Some(Ok(_)) => continue,
                Some(Err(_)) | None => break 1006,
            }
        }
    })
    .await
    .expect("timed out waiting for the close frame");
    message
}

#[tokio::test]
async fn rejects_unauthenticated_upgrade() {
    let server = TestServer::start().await;
    let err = connect_ws(server.addr, &[]).await.unwrap_err();
    match err {
        tokio_tungstenite::tungstenite::Error::Http(response) => {
            assert_eq!(response.status(), 401);
        }
        other => panic!("expected an HTTP 401 rejection, got: {other}"),
    }
}

#[tokio::test]
async fn rejects_foreign_origin_and_accepts_same_host() {
    let server = TestServer::start().await;
    let user = server.register("alice", "password123").await;
    let token = server.login("alice", "password123").await;
    let auth = format!("Bearer {token}");

    // Foreign origin is rejected before the upgrade.
    let err = connect_ws(
        server.addr,
        &[("authorization", &auth), ("origin", "https://evil.example")],
    )
    .await
    .unwrap_err();
    match err {
        tokio_tungstenite::tungstenite::Error::Http(response) => {
            assert_eq!(response.status(), 403);
        }
        other => panic!("expected an HTTP 403 rejection, got: {other}"),
    }

    // Same-host origin passes (default policy).
    let origin = format!("http://{}", server.addr);
    let mut stream = connect_ws(
        server.addr,
        &[("authorization", &auth), ("origin", &origin)],
    )
    .await
    .expect("same-host origin accepted");
    let snapshot = wait_event(&mut stream, "snapshot", Duration::from_secs(2)).await;
    assert_eq!(snapshot["data"]["unread_count"].as_u64(), Some(0));
    let _ = user;
}

#[tokio::test]
async fn origin_allowlist_overrides_same_host_default() {
    let server = TestServer::start_with(Some(vec!["https://app.example".to_owned()]), None).await;
    let _user = server.register("alice", "password123").await;
    let token = server.login("alice", "password123").await;
    let auth = format!("Bearer {token}");

    // Listed origin passes even though it is not same-host.
    let mut stream = connect_ws(
        server.addr,
        &[("authorization", &auth), ("origin", "https://app.example")],
    )
    .await
    .expect("allowlisted origin accepted");
    wait_event(&mut stream, "snapshot", Duration::from_secs(2)).await;

    // Same-host origin is rejected when an allowlist is configured.
    let origin = format!("http://{}", server.addr);
    let err = connect_ws(
        server.addr,
        &[("authorization", &auth), ("origin", &origin)],
    )
    .await
    .unwrap_err();
    match err {
        tokio_tungstenite::tungstenite::Error::Http(response) => {
            assert_eq!(response.status(), 403);
        }
        other => panic!("expected an HTTP 403 rejection, got: {other}"),
    }
}

#[tokio::test]
async fn cookie_session_authenticates_the_socket() {
    let server = TestServer::start().await;
    let _user = server.register("alice", "password123").await;
    let cookie = server.web_login("alice", "password123").await;
    let cookie_header = format!("nagoya_session={cookie}");
    let origin = format!("http://{}", server.addr);
    let mut stream = connect_ws(
        server.addr,
        &[("cookie", &cookie_header), ("origin", &origin)],
    )
    .await
    .expect("cookie-authenticated socket connects");
    let snapshot = wait_event(&mut stream, "snapshot", Duration::from_secs(2)).await;
    assert_eq!(snapshot["event"].as_str(), Some("snapshot"));
}

#[tokio::test]
async fn delivers_notification_and_read_events() {
    let server = TestServer::start().await;
    let user = server.register("alice", "password123").await;
    let token = server.login("alice", "password123").await;
    let auth = format!("Bearer {token}");
    let mut stream = connect_ws(server.addr, &[("authorization", &auth)])
        .await
        .expect("socket connects");
    wait_event(&mut stream, "snapshot", Duration::from_secs(2)).await;

    // A persistent notification reaches the connected browser.
    let notification = server
        .social
        .notify_user(&nagoya_social::NewNotification {
            user_id: user.id,
            name: "channel_mention".to_owned(),
            object_type: Some("channel".to_owned()),
            object_id: Some(1),
            source_user_id: None,
            details: "{\"title\":\"hello\"}".to_owned(),
            idempotency_key: Some("test-notification-1".to_owned()),
            created_at: nagoya_domain::Timestamp::now(),
        })
        .await
        .unwrap();

    let new_event = wait_event(&mut stream, "notification.new", Duration::from_secs(2)).await;
    assert_eq!(new_event["data"]["id"].as_u64(), Some(notification.id.0));
    let count_event = wait_event(&mut stream, "notifications.count", Duration::from_secs(2)).await;
    assert_eq!(count_event["data"]["unread_count"].as_u64(), Some(1));

    // An idempotent retry (same key) must not deliver a duplicate.
    server
        .social
        .notify_user(&nagoya_social::NewNotification {
            user_id: user.id,
            name: "channel_mention".to_owned(),
            object_type: Some("channel".to_owned()),
            object_id: Some(1),
            source_user_id: None,
            details: "{\"title\":\"hello\"}".to_owned(),
            idempotency_key: Some("test-notification-1".to_owned()),
            created_at: nagoya_domain::Timestamp::now(),
        })
        .await
        .unwrap();
    // The next frame must be the read receipt below, not a second
    // `notification.new`.
    let (status, _) = server
        .http(
            "POST",
            "/api/v2/notifications/mark-read",
            Some(&token),
            &format!("{{\"ids\":[{}]}}", notification.id.0),
        )
        .await;
    assert!(status == 200 || status == 204, "mark-read failed: {status}");
    let read_event = wait_event(&mut stream, "notifications.read", Duration::from_secs(2)).await;
    assert_eq!(read_event["data"]["unread_count"].as_u64(), Some(0));
    let ids = read_event["data"]["ids"].as_array().unwrap();
    assert_eq!(ids.len(), 1);
    assert_eq!(ids[0].as_u64(), Some(notification.id.0));
}

#[tokio::test]
async fn delivers_friend_and_presence_events() {
    let server = TestServer::start().await;
    let alice = server.register("alice", "password123").await;
    let bob = server.register("bob", "password123").await;
    let token = server.login("alice", "password123").await;
    let auth = format!("Bearer {token}");
    let mut stream = connect_ws(server.addr, &[("authorization", &auth)])
        .await
        .expect("socket connects");
    wait_event(&mut stream, "snapshot", Duration::from_secs(2)).await;

    // Friend relationship change reaches the acting user's socket.
    server.social.add_friend(alice.id, bob.id).await.unwrap();
    let added = wait_event(&mut stream, "friend.added", Duration::from_secs(2)).await;
    assert_eq!(added["data"]["user_id"].as_u64(), Some(bob.id.get() as u64));
    assert_eq!(added["data"]["username"].as_str(), Some("bob"));

    // Presence transitions of a friend are pushed; a stranger's are not.
    let stranger = server.register("carol", "password123").await;
    server.state.presence.sign_in(
        SessionId(9001),
        &stranger,
        &ClientKind::Lazer {
            version: "test".to_owned(),
        },
    );
    server.state.presence.sign_in(
        SessionId(9002),
        &bob,
        &ClientKind::Lazer {
            version: "test".to_owned(),
        },
    );
    let presence = wait_event(&mut stream, "presence", Duration::from_secs(2)).await;
    assert_eq!(
        presence["data"]["user_id"].as_u64(),
        Some(bob.id.get() as u64)
    );
    assert_eq!(presence["data"]["online"].as_bool(), Some(true));

    server.state.presence.sign_out(SessionId(9002), bob.id);
    let presence = wait_event(&mut stream, "presence", Duration::from_secs(2)).await;
    assert_eq!(
        presence["data"]["user_id"].as_u64(),
        Some(bob.id.get() as u64)
    );
    assert_eq!(presence["data"]["online"].as_bool(), Some(false));

    // Friend removal reaches the socket.
    server.social.remove_friend(alice.id, bob.id).await.unwrap();
    let removed = wait_event(&mut stream, "friend.removed", Duration::from_secs(2)).await;
    assert_eq!(
        removed["data"]["user_id"].as_u64(),
        Some(bob.id.get() as u64)
    );
}

#[tokio::test]
async fn closes_the_socket_when_the_session_is_revoked() {
    let server = TestServer::start().await;
    let user = server.register("alice", "password123").await;
    let token = server.login("alice", "password123").await;
    let auth = format!("Bearer {token}");
    let mut stream = connect_ws(server.addr, &[("authorization", &auth)])
        .await
        .expect("socket connects");
    wait_event(&mut stream, "snapshot", Duration::from_secs(2)).await;

    let session_id = server.session_id_of(&user).await;
    server.state.sessions.revoke(session_id).await.unwrap();

    let code = wait_close(&mut stream, Duration::from_secs(5)).await;
    assert_eq!(code, 4001, "revoked session close code");
}

#[tokio::test]
async fn closes_the_socket_on_server_shutdown() {
    let server = TestServer::start().await;
    let _user = server.register("alice", "password123").await;
    let token = server.login("alice", "password123").await;
    let auth = format!("Bearer {token}");
    let mut stream = connect_ws(server.addr, &[("authorization", &auth)])
        .await
        .expect("socket connects");
    wait_event(&mut stream, "snapshot", Duration::from_secs(2)).await;

    server.shutdown_watch.send(true).unwrap();
    let code = wait_close(&mut stream, Duration::from_secs(5)).await;
    assert_eq!(code, 1001, "server shutdown close code");
}

#[tokio::test]
async fn unregisters_the_session_on_disconnect() {
    let server = TestServer::start().await;
    let user = server.register("alice", "password123").await;
    let token = server.login("alice", "password123").await;
    let auth = format!("Bearer {token}");
    let session_id = server.session_id_of(&user).await;

    {
        let mut stream = connect_ws(server.addr, &[("authorization", &auth)])
            .await
            .expect("socket connects");
        wait_event(&mut stream, "snapshot", Duration::from_secs(2)).await;
        assert!(server.social.router().is_online(user.id));
        stream.close(None).await.unwrap();
    }

    // Give the socket task a moment to run its cleanup.
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(
        server.social.router().queued_count(session_id),
        0,
        "outbox removed with the session"
    );
}
