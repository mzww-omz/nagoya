//! Integration tests for the SignalR metadata hub (v0.4.0).
//!
//! A synthetic SignalR client speaks the actual wire protocol —
//! negotiate, WebSocket transport, JSON handshake, VarInt-framed
//! MessagePack hub messages — against a live server, per the primary
//! evidence (ppy/osu @ `88a1332` `HubClientConnector.cs`;
//! ppy/osu-server-spectator @ `69129dd` `MetadataHub.cs`). Evidence
//! level: integration-tested with a synthetic client implementing the
//! same wire protocol as the actual lazer client; actual-client
//! verification lives in docs/verification/actual-client-report.md.

use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use nagoya_core::{AccountService, AuthRateLimit, PresenceService, SessionService};
use nagoya_domain::CredentialKind;
use nagoya_lazer_gateway::signalr::{MetadataRegistry, SignalrState};
use nagoya_lazer_gateway::{router, LazerGatewayState};
use nagoya_signalr::framing;
use nagoya_signalr::msgpack::{DecodeLimits, Value};
use nagoya_signalr::protocol::{CompletionResult, HubMessage};
use nagoya_storage::MemoryStorage;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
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
        let signalr = SignalrState::new(Arc::new(MetadataRegistry::new()));
        let multiplayer = Arc::new(nagoya_multiplayer::MultiplayerService::new(
            storage.clone(),
            storage.clone(),
            Arc::new(nagoya_multiplayer::MultiplayerRouter::new()),
            nagoya_multiplayer::MultiplayerConfig::default(),
        ));
        let state = Arc::new(
            LazerGatewayState::new(accounts, sessions, presence, Duration::from_secs(3600))
                .with_signalr(Arc::new(signalr))
                .with_multiplayer(multiplayer),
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

    async fn register(&self, username: &str, password: &str) {
        self.state
            .accounts
            .register(username, password, CredentialKind::RawPassword)
            .await
            .unwrap();
    }

    async fn login(&self, username: &str, password: &str) -> String {
        let response = http_request(
            self.addr,
            "POST",
            "/oauth/token",
            &[("Content-Type", "application/x-www-form-urlencoded")],
            format!("grant_type=password&client_id=5&client_secret=x&username={username}&password={password}").as_bytes(),
        )
        .await;
        assert_eq!(response.status, 200, "login failed");
        response.json()["access_token"].as_str().unwrap().to_owned()
    }

    /// The negotiate flow: POST /signalr/metadata/negotiate with the
    /// bearer token, returning the connection token.
    async fn negotiate(&self, access: &str) -> String {
        let response = http_request(
            self.addr,
            "POST",
            "/signalr/metadata/negotiate?negotiateVersion=1",
            &[("Authorization", &format!("Bearer {access}"))],
            &[],
        )
        .await;
        assert_eq!(
            response.status, 200,
            "negotiate failed: {:?}",
            response.body
        );
        let body = response.json();
        assert_eq!(
            body["availableTransports"][0]["transport"].as_str(),
            Some("WebSockets")
        );
        body["connectionToken"].as_str().unwrap().to_owned()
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

async fn http_request(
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

/// A synthetic SignalR client speaking the MessagePack hub protocol.
struct HubClient {
    ws: tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<TcpStream>>,
    next_id: u64,
}

impl HubClient {
    /// Connect: negotiate token + access token, WebSocket upgrade,
    /// JSON handshake.
    async fn connect(server: &TestServer, access: &str) -> Self {
        let token = server.negotiate(access).await;
        let url = format!(
            "ws://{}/signalr/metadata?id={token}&access_token={access}",
            server.addr
        );
        let (ws, response) = tokio_tungstenite::connect_async(&url).await.unwrap();
        assert_eq!(response.status(), 101);
        let mut client = Self { ws, next_id: 1 };
        client.handshake().await;
        client
    }

    async fn handshake(&mut self) {
        self.send_raw(b"{\"protocol\":\"messagepack\",\"version\":1}\x1e")
            .await;
        let response = self.recv_raw().await;
        assert_eq!(response, b"{}\x1e", "handshake must succeed");
    }

    async fn send_raw(&mut self, bytes: &[u8]) {
        self.ws
            .send(Message::Binary(bytes.to_vec().into()))
            .await
            .unwrap();
    }

    async fn recv_raw(&mut self) -> Vec<u8> {
        loop {
            match self.ws.next().await.unwrap().unwrap() {
                Message::Binary(bytes) => return bytes.to_vec(),
                Message::Ping(_) | Message::Pong(_) => continue,
                Message::Close(_) => panic!("unexpected close frame"),
                other => panic!("unexpected frame: {other:?}"),
            }
        }
    }

    /// Send one hub message (VarInt-framed MessagePack).
    async fn send_message(&mut self, message: &HubMessage) {
        let payload = message.encode(4096).unwrap();
        let mut frame = Vec::new();
        framing::frame(&payload, &mut frame);
        self.send_raw(&frame).await;
    }

    /// Receive the next hub message (skipping transport noise).
    async fn recv_message(&mut self) -> HubMessage {
        let frame = self.recv_raw().await;
        let (len, prefix) = framing::decode_len(&frame).unwrap();
        assert_eq!(len as usize, frame.len() - prefix);
        HubMessage::parse(&frame[prefix..], &DecodeLimits::default()).unwrap()
    }

    /// Invoke a hub method and await its completion, returning any
    /// event messages received in between.
    async fn invoke(
        &mut self,
        target: &str,
        arguments: Vec<Value>,
    ) -> (CompletionResult, Vec<HubMessage>) {
        let id = self.next_id.to_string();
        self.next_id += 1;
        self.send_message(&HubMessage::Invocation {
            invocation_id: Some(id.clone()),
            target: target.to_owned(),
            arguments,
        })
        .await;
        let mut events = Vec::new();
        loop {
            match self.recv_message().await {
                HubMessage::Completion {
                    invocation_id,
                    result,
                } if invocation_id == id => return (result, events),
                HubMessage::Ping => continue,
                other => events.push(other),
            }
        }
    }
}

#[tokio::test]
async fn negotiate_requires_auth_and_issues_single_use_tokens() {
    let server = TestServer::start().await;
    server.register("alice", "hunter2").await;

    // Unauthenticated negotiate is refused.
    let response = http_request(
        server.addr,
        "POST",
        "/signalr/metadata/negotiate?negotiateVersion=1",
        &[],
        &[],
    )
    .await;
    assert_eq!(response.status, 401);

    // Implemented hubs negotiate successfully (metadata, spectator since
    // v0.4.3, multiplayer since v0.7.0); only the referee hub remains
    // an honest 404.
    let access = server.login("alice", "hunter2").await;
    let response = http_request(
        server.addr,
        "POST",
        "/signalr/multiplayer/negotiate?negotiateVersion=1",
        &[("Authorization", &format!("Bearer {access}"))],
        &[],
    )
    .await;
    assert_eq!(response.status, 200);
    let response = http_request(
        server.addr,
        "POST",
        "/signalr/referee/negotiate?negotiateVersion=1",
        &[("Authorization", &format!("Bearer {access}"))],
        &[],
    )
    .await;
    assert_eq!(response.status, 404);

    // Tokens are single-use.
    let token = server.negotiate(&access).await;
    let url = format!(
        "ws://{}/signalr/metadata?id={token}&access_token={access}",
        server.addr
    );
    let (ws, _) = tokio_tungstenite::connect_async(&url).await.unwrap();
    drop(ws);
    // Reusing the consumed token fails.
    let result = tokio_tungstenite::connect_async(&url).await;
    assert!(result.is_err(), "consumed tokens must not reconnect");
}

#[tokio::test]
async fn handshake_invocation_completion_and_events() {
    let server = TestServer::start().await;
    server.register("alice", "hunter2").await;
    let access = server.login("alice", "hunter2").await;
    let mut client = HubClient::connect(&server, &access).await;

    // On connect the server sends DailyChallengeUpdated (nil — no
    // daily challenge exists).
    let first = client.recv_message().await;
    match first {
        HubMessage::Invocation {
            target, arguments, ..
        } => {
            assert_eq!(target, "DailyChallengeUpdated");
            assert_eq!(arguments, vec![Value::Nil]);
        }
        other => panic!("expected DailyChallengeUpdated, got {other:?}"),
    }

    // GetChangesSince returns an empty update set echoing the queue id.
    let (result, _) = client.invoke("GetChangesSince", vec![Value::Int(7)]).await;
    assert_eq!(
        result,
        CompletionResult::Value(Value::Array(vec![Value::Array(vec![]), Value::Int(7)]))
    );

    // UpdateStatus completes void; unknown methods error honestly.
    let (result, _) = client.invoke("UpdateStatus", vec![Value::Int(2)]).await;
    assert_eq!(result, CompletionResult::Void);
    let (result, _) = client.invoke("NotAMethod", vec![]).await;
    assert!(matches!(result, CompletionResult::Error(_)));

    // Invalid status values are rejected.
    let (result, _) = client.invoke("UpdateStatus", vec![Value::Int(9)]).await;
    assert!(matches!(result, CompletionResult::Error(_)));

    // Multiplayer room stats are an honest empty array.
    let (result, _) = client
        .invoke("BeginWatchingMultiplayerRoom", vec![Value::Int(1)])
        .await;
    assert_eq!(result, CompletionResult::Value(Value::Array(vec![])));
}

#[tokio::test]
async fn presence_broadcasts_between_two_clients() {
    let server = TestServer::start().await;
    server.register("alice", "hunter2").await;
    server.register("bob", "hunter2").await;
    let alice = server.login("alice", "hunter2").await;
    let bob = server.login("bob", "hunter2").await;

    let mut client_a = HubClient::connect(&server, &alice).await;
    let mut client_b = HubClient::connect(&server, &bob).await;
    // Drain the connect-time DailyChallengeUpdated events.
    let _ = client_a.recv_message().await;
    let _ = client_b.recv_message().await;

    // Bob watches user presence.
    let (result, _) = client_b.invoke("BeginWatchingUserPresence", vec![]).await;
    assert_eq!(result, CompletionResult::Void);

    // Alice goes online with a ChoosingBeatmap activity (union key 11).
    let activity = Value::Array(vec![Value::Int(11), Value::Array(vec![])]);
    let (result, _) = client_a
        .invoke("UpdateActivity", vec![activity.clone()])
        .await;
    assert_eq!(result, CompletionResult::Void);
    let (result, _) = client_a.invoke("UpdateStatus", vec![Value::Int(2)]).await;
    assert_eq!(result, CompletionResult::Void);

    // Bob receives UserPresenceUpdated for Alice with activity+status.
    let mut saw_presence = false;
    for _ in 0..8 {
        match client_b.recv_message().await {
            HubMessage::Invocation {
                target, arguments, ..
            } if target == "UserPresenceUpdated" => {
                // Alice is user 3 (bob is 4; user 1 is the bot).
                if arguments[0].as_i64() == Some(3) {
                    assert_eq!(
                        arguments[1],
                        Value::Array(vec![activity.clone(), Value::Int(2)])
                    );
                    saw_presence = true;
                    break;
                }
            }
            HubMessage::Ping => continue,
            _ => continue,
        }
    }
    assert!(saw_presence, "bob must see alice's presence update");

    // Alice appears offline: bob must learn about it (nil presence).
    let (result, _) = client_a.invoke("UpdateStatus", vec![Value::Int(0)]).await;
    assert_eq!(result, CompletionResult::Void);
    let mut saw_offline = false;
    for _ in 0..8 {
        match client_b.recv_message().await {
            HubMessage::Invocation {
                target, arguments, ..
            } if target == "UserPresenceUpdated" => {
                if arguments[0].as_i64() == Some(3) && arguments[1].is_nil() {
                    saw_offline = true;
                    break;
                }
            }
            HubMessage::Ping => continue,
            _ => continue,
        }
    }
    assert!(
        saw_offline,
        "offline transitions must broadcast nil presence"
    );
}

#[tokio::test]
async fn malformed_messages_close_the_connection() {
    let server = TestServer::start().await;
    server.register("alice", "hunter2").await;
    let access = server.login("alice", "hunter2").await;
    let mut client = HubClient::connect(&server, &access).await;
    let _ = client.recv_message().await; // DailyChallengeUpdated

    // A framed payload that is not a valid hub message (nil).
    let mut frame = Vec::new();
    framing::frame(&[0xc0], &mut frame);
    client.send_raw(&frame).await;

    // The server sends a Close message then ends the transport.
    let message = client.recv_message().await;
    assert!(
        matches!(message, HubMessage::Close { .. }),
        "expected a close message, got {message:?}"
    );
}

#[tokio::test]
async fn unsupported_handshake_protocol_is_rejected() {
    let server = TestServer::start().await;
    server.register("alice", "hunter2").await;
    let access = server.login("alice", "hunter2").await;
    let token = server.negotiate(&access).await;
    let url = format!(
        "ws://{}/signalr/metadata?id={token}&access_token={access}",
        server.addr
    );
    let (mut ws, _) = tokio_tungstenite::connect_async(&url).await.unwrap();
    ws.send(Message::Binary(
        b"{\"protocol\":\"json\",\"version\":1}\x1e".to_vec().into(),
    ))
    .await
    .unwrap();
    let response = match ws.next().await.unwrap().unwrap() {
        Message::Binary(bytes) => bytes.to_vec(),
        other => panic!("unexpected frame: {other:?}"),
    };
    let text = String::from_utf8_lossy(&response);
    assert!(text.contains("error"), "expected a handshake error: {text}");
}
