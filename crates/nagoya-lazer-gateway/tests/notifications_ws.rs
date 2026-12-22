//! Integration tests for the lazer notifications WebSocket
//! (`GET /api/v2/notifications/ws`).
//!
//! Contract evidence: ppy/osu @ `88a1332`
//! `WebSocketNotificationsClientConnector` / `WebSocketNotificationsClient`
//! / `WebSocketChatClient` / `NewChatMessageData`; observed against the
//! actual lazer client 2026-12-19 (docs/verification/actual-client-report.md).
//! These tests use a synthetic WebSocket client; actual-client
//! verification status is tracked in the report.

use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use nagoya_core::{AccountService, AuthRateLimit, PresenceService, SessionService};
use nagoya_domain::{CredentialKind, User};
use nagoya_lazer_gateway::{router, LazerGatewayState};
use nagoya_social::{ChannelKind, MessageRouter, SocialConfig, SocialService};
use nagoya_storage::MemoryStorage;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;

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
        let social = Arc::new(SocialService::new(
            storage.clone(),
            storage.clone(),
            Arc::new(MessageRouter::new()),
            SocialConfig::default(),
        ));
        social
            .create_channel(
                "#osu",
                "The default channel.",
                ChannelKind::Public,
                false,
                true,
            )
            .await
            .unwrap();
        let state = Arc::new(
            LazerGatewayState::new(accounts, sessions, presence, Duration::from_secs(3600))
                .with_social(social)
                .with_notifications_ws_url("ws://test/api/v2/notifications/ws".to_owned()),
        );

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

    async fn register(&self, username: &str, password: &str) -> User {
        self.state
            .accounts
            .register(username, password, CredentialKind::RawPassword)
            .await
            .unwrap()
    }

    /// Raw HTTP request; returns (status, body).
    async fn http(
        &self,
        method: &str,
        path: &str,
        token: Option<&str>,
        body: &str,
    ) -> (u16, String) {
        let mut stream = TcpStream::connect(self.addr).await.unwrap();
        let auth = token
            .map(|t| format!("Authorization: Bearer {t}\r\n"))
            .unwrap_or_default();
        let request = format!(
            "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n{auth}Content-Length: {}\r\nContent-Type: application/x-www-form-urlencoded\r\n\r\n{body}",
            body.len(),
            addr = self.addr,
        );
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut raw = Vec::new();
        stream.read_to_end(&mut raw).await.unwrap();
        let text = String::from_utf8_lossy(&raw);
        let mut parts = text.splitn(2, "\r\n\r\n");
        let head = parts.next().unwrap_or("");
        let status = head
            .lines()
            .next()
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        (status, parts.next().unwrap_or("").to_owned())
    }

    /// Raw HTTP request with a multipart/form-data body.
    async fn http_multipart(
        &self,
        method: &str,
        path: &str,
        token: &str,
        body: &str,
        boundary: &str,
    ) -> (u16, String) {
        let mut stream = TcpStream::connect(self.addr).await.unwrap();
        let request = format!(
            "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\nContent-Type: multipart/form-data; boundary={boundary}\r\n\r\n{body}",
            body.len(),
            addr = self.addr,
        );
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut raw = Vec::new();
        stream.read_to_end(&mut raw).await.unwrap();
        let text = String::from_utf8_lossy(&raw);
        let mut parts = text.splitn(2, "\r\n\r\n");
        let head = parts.next().unwrap_or("");
        let status = head
            .lines()
            .next()
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        (status, parts.next().unwrap_or("").to_owned())
    }

    /// Password-grant login; returns the access token.
    async fn login(&self, username: &str, password: &str) -> String {
        let body = format!(
            "grant_type=password&client_id=5&client_secret=nagoya&scope=*&username={username}&password={password}"
        );
        let (status, text) = self.http("POST", "/oauth/token", None, &body).await;
        assert_eq!(status, 200, "login failed: {text}");
        serde_json::from_str::<serde_json::Value>(&text).unwrap()["access_token"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    /// The public channel's ID, listed the way the client lists them.
    async fn public_channel_id(&self, token: &str) -> u64 {
        let (status, text) = self
            .http("GET", "/api/v2/chat/channels", Some(token), "")
            .await;
        assert_eq!(status, 200, "channel listing failed: {text}");
        serde_json::from_str::<serde_json::Value>(&text).unwrap()[0]["channel_id"]
            .as_u64()
            .unwrap()
    }

    async fn join(&self, token: &str, channel_id: u64, user: &User) {
        let (status, text) = self
            .http(
                "PUT",
                &format!("/api/v2/chat/channels/{channel_id}/users/{}", user.id.get()),
                Some(token),
                "",
            )
            .await;
        assert!(
            status == 200 || status == 204,
            "join failed: {status} {text}"
        );
    }

    async fn post_message(&self, token: &str, channel_id: u64, content: &str) {
        let (status, text) = self
            .http(
                "POST",
                &format!("/api/v2/chat/channels/{channel_id}/messages"),
                Some(token),
                &format!("message={}", content.replace(' ', "+")),
            )
            .await;
        assert_eq!(status, 200, "post failed: {text}");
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

/// Connect the notifications socket with a bearer token, mirroring
/// `WebSocketNotificationsClientConnector` (Authorization header on
/// the upgrade request).
async fn connect_ws(
    addr: std::net::SocketAddr,
    token: Option<&str>,
) -> Result<WsStream, tokio_tungstenite::tungstenite::Error> {
    let url = format!("ws://{addr}/api/v2/notifications/ws");
    let mut request = url.into_client_request().unwrap();
    if let Some(token) = token {
        request
            .headers_mut()
            .insert("Authorization", format!("Bearer {token}").parse().unwrap());
    }
    let (socket, _) = tokio_tungstenite::connect_async(request).await?;
    Ok(socket)
}

async fn next_text(socket: &mut WsStream) -> String {
    loop {
        match socket.next().await {
            Some(Ok(Message::Text(text))) => return text.to_string(),
            Some(Ok(_)) => continue,
            other => panic!("unexpected frame: {other:?}"),
        }
    }
}

#[tokio::test]
async fn socket_rejects_unauthenticated_upgrades() {
    let server = TestServer::start().await;
    let result = connect_ws(server.addr, None).await;
    match result {
        Err(tokio_tungstenite::tungstenite::Error::Http(response)) => {
            assert_eq!(response.status(), 401);
        }
        other => panic!("expected HTTP 401 rejection, got {other:?}"),
    }
}

#[tokio::test]
async fn chat_start_receives_realtime_messages_with_sender_users() {
    let server = TestServer::start().await;
    let alice = server.register("alice", "hunter2").await;
    let bob = server.register("bob", "hunter2").await;
    let alice_token = server.login("alice", "hunter2").await;
    let bob_token = server.login("bob", "hunter2").await;

    let channel_id = server.public_channel_id(&alice_token).await;
    server.join(&alice_token, channel_id, &alice).await;
    server.join(&bob_token, channel_id, &bob).await;

    // Alice connects the socket and starts chat (StartChatRequest).
    let mut socket = connect_ws(server.addr, Some(&alice_token))
        .await
        .expect("ws connect");
    socket
        .send(Message::Text(
            serde_json::json!({ "event": "chat.start" })
                .to_string()
                .into(),
        ))
        .await
        .unwrap();

    // Bob posts a channel message over REST (PostMessageRequest).
    server
        .post_message(&bob_token, channel_id, "hello from bob")
        .await;

    // Alice receives chat.message.new with the message and a users
    // array resolving the sender (NewChatMessageData contract). A
    // chat.channel.join pushed for Alice's own earlier REST join may
    // precede it in the same batch (the socket starts draining only
    // after chat.start), so read events in order until the message.
    let payload = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let frame = next_text(&mut socket).await;
            let payload: serde_json::Value = serde_json::from_str(&frame).unwrap();
            if payload["event"].as_str() == Some("chat.channel.join") {
                continue;
            }
            return payload;
        }
    })
    .await
    .expect("timed out waiting for chat.message.new");
    assert_eq!(payload["event"].as_str(), Some("chat.message.new"));
    let messages = payload["data"]["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0]["content"].as_str(), Some("hello from bob"));
    assert_eq!(messages[0]["channel_id"].as_u64(), Some(channel_id));
    assert_eq!(messages[0]["sender_id"].as_i64(), Some(bob.id.get() as i64));
    let users = payload["data"]["users"].as_array().unwrap();
    assert!(
        users.iter().any(|u| u["username"].as_str() == Some("bob")),
        "sender must appear in users: {users:?}"
    );
}

#[tokio::test]
async fn messages_are_not_pushed_before_chat_start() {
    let server = TestServer::start().await;
    let alice = server.register("alice", "hunter2").await;
    let bob = server.register("bob", "hunter2").await;
    let alice_token = server.login("alice", "hunter2").await;
    let bob_token = server.login("bob", "hunter2").await;

    let channel_id = server.public_channel_id(&alice_token).await;
    server.join(&alice_token, channel_id, &alice).await;
    server.join(&bob_token, channel_id, &bob).await;

    // Alice connects but never sends chat.start.
    let mut socket = connect_ws(server.addr, Some(&alice_token))
        .await
        .expect("ws connect");

    server
        .post_message(&bob_token, channel_id, "early message")
        .await;

    // No frame within 500 ms.
    let early = tokio::time::timeout(Duration::from_millis(500), socket.next()).await;
    assert!(early.is_err(), "no frame expected before chat.start");

    // After chat.start the queued event is delivered.
    socket
        .send(Message::Text(
            serde_json::json!({ "event": "chat.start" })
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    let frame = tokio::time::timeout(Duration::from_secs(5), next_text(&mut socket))
        .await
        .expect("queued event should flush after chat.start");
    let payload: serde_json::Value = serde_json::from_str(&frame).unwrap();
    assert_eq!(payload["event"].as_str(), Some("chat.message.new"));
}

#[tokio::test]
async fn channel_show_returns_wrapped_response_and_rejects_non_members() {
    // Regression test for the actual-client crash observed 2026-12-19:
    // GET /api/v2/chat/channels/{id} returned the bare channel object,
    // so the client's GetChannelResponse.Channel was null and
    // WebSocketChatClient.joinChannel threw a NullReferenceException.
    // Contract: ppy/osu @ 88a1332 GetChannelResponse
    // ({ "channel": …, "users": […] }) + osu-web @ 110e9d0
    // ChannelsController@show (404 for non-members).
    let server = TestServer::start().await;
    let alice = server.register("alice", "hunter2").await;
    let _bob = server.register("bob", "hunter2").await;
    let alice_token = server.login("alice", "hunter2").await;
    let bob_token = server.login("bob", "hunter2").await;

    let channel_id = server.public_channel_id(&alice_token).await;

    // Non-member: 404 (osu-web hasUser check).
    let (status, _) = server
        .http(
            "GET",
            &format!("/api/v2/chat/channels/{channel_id}"),
            Some(&bob_token),
            "",
        )
        .await;
    assert_eq!(status, 404, "non-member must receive 404");

    // Member: wrapped response shape.
    server.join(&alice_token, channel_id, &alice).await;
    let (status, text) = server
        .http(
            "GET",
            &format!("/api/v2/chat/channels/{channel_id}"),
            Some(&alice_token),
            "",
        )
        .await;
    assert_eq!(status, 200, "member fetch failed: {text}");
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert!(
        json["channel"]["channel_id"].as_u64() == Some(channel_id),
        "channel must be nested under \"channel\": {json}"
    );
    assert!(json["users"].is_array(), "users array missing: {json}");
}

#[tokio::test]
async fn rest_join_pushes_chat_channel_join_over_the_socket() {
    // Regression test for the second half of the 2026-12-19 crash:
    // the client's socket-side channel map (WebSocketChatClient)
    // is only populated by `chat.channel.join` socket events or
    // presence; a REST join must therefore push the event, otherwise
    // the first channel message triggers the GetChannelRequest
    // fallback path.
    let server = TestServer::start().await;
    let alice = server.register("alice", "hunter2").await;
    let alice_token = server.login("alice", "hunter2").await;
    let channel_id = server.public_channel_id(&alice_token).await;

    let mut socket = connect_ws(server.addr, Some(&alice_token))
        .await
        .expect("ws connect");
    socket
        .send(Message::Text(
            serde_json::json!({ "event": "chat.start" })
                .to_string()
                .into(),
        ))
        .await
        .unwrap();

    // Join over REST while the socket is active.
    server.join(&alice_token, channel_id, &alice).await;

    let frame = tokio::time::timeout(Duration::from_secs(5), next_text(&mut socket))
        .await
        .expect("timed out waiting for chat.channel.join");
    let payload: serde_json::Value = serde_json::from_str(&frame).unwrap();
    assert_eq!(payload["event"].as_str(), Some("chat.channel.join"));
    assert_eq!(
        payload["data"]["channel_id"].as_u64(),
        Some(channel_id),
        "join event must carry the channel: {payload}"
    );
}

#[tokio::test]
async fn post_message_accepts_multipart_form_data() {
    // Regression test: the ACTUAL client sends PostMessageRequest
    // parameters as multipart/form-data (observed 2026-12-19:
    // POST /api/v2/chat/channels/1/messages with
    // content-type multipart/form-data returned 422 "missing message
    // parameter" before merged_params learned to parse multipart).
    let server = TestServer::start().await;
    let alice = server.register("alice", "hunter2").await;
    let alice_token = server.login("alice", "hunter2").await;
    let channel_id = server.public_channel_id(&alice_token).await;
    server.join(&alice_token, channel_id, &alice).await;

    let boundary = "-----------------------------28947758029299";
    let mut body = String::new();
    for (name, value) in [
        ("is_action", "false"),
        ("message", "multipart hello"),
        ("uuid", "12345678-1234-1234-1234-123456789012"),
    ] {
        body.push_str(&format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
        ));
    }
    body.push_str(&format!("--{boundary}--\r\n"));

    let (status, text) = server
        .http_multipart(
            "POST",
            &format!("/api/v2/chat/channels/{channel_id}/messages"),
            &alice_token,
            &body,
            boundary,
        )
        .await;
    assert_eq!(status, 200, "multipart post failed: {text}");
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(json["content"].as_str(), Some("multipart hello"));
}

#[tokio::test]
async fn users_lookup_reports_profile_and_online_presence() {
    // Contract evidence: ppy/osu @ 88a1332 LookupUsersRequest
    // (`users/lookup/?ids[]=…`) and osu-web @ 110e9d0
    // UsersController@index (`users?ids[]=…`), observed from the actual
    // Lazer dashboard "Currently online" presence display (v0.4.3).
    let server = TestServer::start().await;
    let alice = server.register("alice", "hunter2").await;
    let bob = server.register("bob", "hunter2").await;
    let alice_token = server.login("alice", "hunter2").await;
    let _bob_token = server.login("bob", "hunter2").await;

    let path = format!(
        "/api/v2/users/lookup/?ids[]={}&ids[]={}&ids[]=999999",
        alice.id.get(),
        bob.id.get()
    );
    let (status, text) = server.http("GET", &path, Some(&alice_token), "").await;
    assert_eq!(status, 200, "lookup failed: {text}");
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    let users = json["users"].as_array().expect("users array missing");
    assert_eq!(users.len(), 2, "unknown ids must be omitted: {json}");
    assert_eq!(users[0]["id"], alice.id.get());
    assert_eq!(users[0]["username"], "alice");
    assert_eq!(users[0]["is_online"], true);
    assert_eq!(users[0]["is_active"], true);
    assert_eq!(users[0]["is_bot"], false);
    assert_eq!(users[0]["support_level"], 0);
    assert_eq!(
        users[0]["session_verification_method"],
        serde_json::Value::Null
    );
    let join_date = users[0]["join_date"].as_str().unwrap();
    assert!(
        join_date.ends_with("+00:00"),
        "join_date shape: {join_date}"
    );
    assert_eq!(
        users[0]["avatar_url"],
        format!("https://a.ppy.sh/{}", alice.id.get())
    );

    // The plain osu-web-style route accepts comma-separated ids too.
    let (status, text) = server
        .http(
            "GET",
            &format!("/api/v2/users?ids={},{}", bob.id.get(), alice.id.get()),
            Some(&alice_token),
            "",
        )
        .await;
    assert_eq!(status, 200, "users route failed: {text}");
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(json["users"].as_array().unwrap().len(), 2);

    // Authentication and parameter validation.
    let (status, _) = server.http("GET", &path, None, "").await;
    assert_eq!(status, 401, "unauthenticated lookup must be rejected");
    let (status, _) = server
        .http(
            "GET",
            "/api/v2/users/lookup/?ids[]=0",
            Some(&alice_token),
            "",
        )
        .await;
    assert_eq!(status, 400, "non-positive ids must be rejected");
    let (status, _) = server
        .http(
            "GET",
            "/api/v2/users/lookup/?ids[]=nope",
            Some(&alice_token),
            "",
        )
        .await;
    assert_eq!(status, 400, "malformed ids must be rejected");
    let too_many = (1..=51)
        .map(|id| format!("ids[]={id}"))
        .collect::<Vec<_>>()
        .join("&");
    let (status, _) = server
        .http(
            "GET",
            &format!("/api/v2/users/lookup/?{too_many}"),
            Some(&alice_token),
            "",
        )
        .await;
    assert_eq!(status, 400, "excess ids must be rejected");
}

#[tokio::test]
async fn notification_new_event_is_pushed_without_chat_start_and_matches_bundle() {
    let server = TestServer::start().await;
    let alice = server.register("alice", "hunter2").await;
    let bob = server.register("bob", "hunter2").await;
    let alice_token = server.login("alice", "hunter2").await;
    let bob_token = server.login("bob", "hunter2").await;

    // Bob may PM Alice only after Alice friends Bob (default policy).
    server
        .state
        .social
        .as_ref()
        .unwrap()
        .add_friend(alice.id, bob.id)
        .await
        .unwrap();

    let mut socket = connect_ws(server.addr, Some(&alice_token))
        .await
        .expect("ws connect");

    // Bob sends a PM via the shared social service (the same call the
    // REST/stable paths use). No chat.start is sent on Alice's socket.
    let outcome = server
        .state
        .social
        .as_ref()
        .unwrap()
        .send_private_message(bob.id, "alice", "hello alice", false, Some("ws-notify-1"))
        .await
        .unwrap();
    let frame = tokio::time::timeout(Duration::from_secs(5), next_text(&mut socket))
        .await
        .expect("timed out waiting for new notification event");
    let payload: serde_json::Value = serde_json::from_str(&frame).unwrap();
    assert_eq!(payload["event"].as_str(), Some("new"));
    let data = &payload["data"];
    assert_eq!(data["name"].as_str(), Some("channel_message"));
    assert_eq!(data["object_type"].as_str(), Some("channel"));
    assert_eq!(data["object_id"].as_u64(), Some(outcome.channel.id.0));
    assert_eq!(data["source_user_id"].as_i64(), Some(bob.id.get() as i64));
    assert_eq!(data["is_read"].as_bool(), Some(false));
    assert_eq!(data["details"]["type"].as_str(), Some("pm"));
    assert_eq!(data["details"]["username"].as_str(), Some("bob"));
    assert_eq!(data["details"]["title"].as_str(), Some("hello alice"));
    assert!(data["id"].as_u64().is_some());
    assert!(data["created_at"].as_str().unwrap_or("").contains('T'));

    // The persisted REST bundle exposes the same notification and
    // unread count (reconnect/catch-up source of truth).
    let (status, text) = server
        .http("GET", "/api/v2/notifications", Some(&alice_token), "")
        .await;
    assert_eq!(status, 200, "{text}");
    let bundle: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(bundle["unread_count"].as_u64(), Some(1));
    let listed = &bundle["notifications"][0];
    assert_eq!(listed["id"].as_u64(), Some(data["id"].as_u64().unwrap()));
    assert_eq!(listed["name"].as_str(), Some("channel_message"));
    assert_eq!(
        listed["object_id"].as_str(),
        Some(outcome.channel.id.0.to_string().as_str())
    );

    // An idempotent retry with the same client UUID creates no second
    // row and pushes no duplicate WebSocket event.
    server
        .state
        .social
        .as_ref()
        .unwrap()
        .send_private_message(bob.id, "alice", "hello alice", false, Some("ws-notify-1"))
        .await
        .unwrap();
    let duplicate = tokio::time::timeout(Duration::from_millis(300), socket.next()).await;
    assert!(duplicate.is_err(), "idempotent retry must not push twice");
    let (_, text) = server
        .http("GET", "/api/v2/notifications", Some(&alice_token), "")
        .await;
    let bundle: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(bundle["unread_count"].as_u64(), Some(1));

    // Public-channel mentions also generate the verified
    // `channel_mention` notification and push it live.
    let channel_id = server.public_channel_id(&alice_token).await;
    server.join(&alice_token, channel_id, &alice).await;
    server.join(&bob_token, channel_id, &bob).await;
    let mentioned = server
        .state
        .social
        .as_ref()
        .unwrap()
        .send_channel_message(
            bob.id,
            nagoya_social::ChannelId(channel_id),
            "@alice look",
            false,
            None,
        )
        .await
        .unwrap();
    let frame = tokio::time::timeout(Duration::from_secs(5), next_text(&mut socket))
        .await
        .expect("timed out waiting for mention notification");
    let payload: serde_json::Value = serde_json::from_str(&frame).unwrap();
    assert_eq!(payload["event"].as_str(), Some("new"));
    let data = &payload["data"];
    assert_eq!(data["name"].as_str(), Some("channel_mention"));
    assert_eq!(data["object_type"].as_str(), Some("channel"));
    assert_eq!(data["object_id"].as_u64(), Some(channel_id));
    assert_eq!(data["source_user_id"].as_i64(), Some(bob.id.get() as i64));
    assert_eq!(data["details"]["name"].as_str(), Some("#osu"));
    assert_eq!(data["details"]["type"].as_str(), Some("public"));
    assert_eq!(
        data["details"]["message_id"].as_u64(),
        Some(mentioned.message.id.0)
    );

    // Mark-read via REST clears the unread count; the rows persist.
    server
        .http(
            "POST",
            "/api/v2/notifications/mark-read",
            Some(&alice_token),
            "",
        )
        .await;
    let (_, text) = server
        .http("GET", "/api/v2/notifications", Some(&alice_token), "")
        .await;
    let bundle: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(bundle["unread_count"].as_u64(), Some(0));
    assert_eq!(bundle["notifications"].as_array().unwrap().len(), 2);
}
