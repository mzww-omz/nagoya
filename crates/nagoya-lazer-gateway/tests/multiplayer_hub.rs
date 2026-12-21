//! Integration tests for the lazer multiplayer SignalR hub (v0.7.0).
//!
//! Exercises the hub over real HTTP + WebSocket with synthetic clients
//! speaking the MessagePack hub protocol: negotiate, handshake,
//! CreateRoom/JoinRoom/LeaveRoom, ready + match start lifecycle,
//! host transfer, kick, rolls, unsupported-method errors, malformed
//! input and reconnect/rejoin.
//!
//! Contracts: docs/research/multiplayer/lazer/signalr-contracts.md
//! (ppy/osu-server-spectator @ `69129dd` MultiplayerHub;
//! ppy/osu @ `88a1332` IMultiplayerServer/IMultiplayerClient).
//!
//! Evidence level: integration-tested with synthetic clients over real
//! transports (ADR-0006); actual-client verification is tracked in
//! `docs/verification/actual-client-report.md`.

use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use nagoya_core::{AccountService, AuthRateLimit, PresenceService, SessionService};
use nagoya_domain::CredentialKind;
use nagoya_lazer_gateway::signalr::{MetadataRegistry, SignalrState};
use nagoya_lazer_gateway::{router, LazerGatewayState};
use nagoya_multiplayer::{MultiplayerConfig, MultiplayerRouter, MultiplayerService};
use nagoya_signalr::framing;
use nagoya_signalr::msgpack::{DecodeLimits, Value};
use nagoya_signalr::protocol::{CompletionResult, HubMessage};
use nagoya_storage::MemoryStorage;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;

const PASSWORD: &str = "hub-password";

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
        // A short countdown keeps the lifecycle test fast; the play
        // timer (and the maintenance fallback) drive begin_play.
        let multiplayer = Arc::new(MultiplayerService::new(
            storage.clone(),
            storage.clone(),
            Arc::new(MultiplayerRouter::new()),
            MultiplayerConfig {
                countdown_seconds: 1,
                ..MultiplayerConfig::default()
            },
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

    async fn register(&self, username: &str) {
        self.state
            .accounts
            .register(username, PASSWORD, CredentialKind::RawPassword)
            .await
            .unwrap();
    }

    async fn login(&self, username: &str) -> String {
        let response = http_request(
            self.addr,
            "POST",
            "/oauth/token",
            &[("Content-Type", "application/x-www-form-urlencoded")],
            format!("grant_type=password&client_id=5&client_secret=x&username={username}&password={PASSWORD}").as_bytes(),
        )
        .await;
        assert_eq!(response.status, 200, "login failed");
        response.json()["access_token"].as_str().unwrap().to_owned()
    }

    async fn negotiate(&self, access: &str) -> String {
        let response = http_request(
            self.addr,
            "POST",
            "/signalr/multiplayer/negotiate?negotiateVersion=1",
            &[("Authorization", &format!("Bearer {access}"))],
            &[],
        )
        .await;
        assert_eq!(
            response.status, 200,
            "negotiate failed: {:?}",
            response.body
        );
        response.json()["connectionToken"]
            .as_str()
            .unwrap()
            .to_owned()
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

/// A synthetic SignalR client for the multiplayer hub.
struct HubClient {
    ws: tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<TcpStream>>,
    next_id: u64,
    /// Every server event invocation received so far (including those
    /// consumed while awaiting completions).
    log: Vec<(String, Vec<Value>)>,
}

impl HubClient {
    async fn connect(server: &TestServer, access: &str) -> Self {
        let token = server.negotiate(access).await;
        let url = format!(
            "ws://{}/signalr/multiplayer?id={token}&access_token={access}",
            server.addr
        );
        let (ws, response) = tokio_tungstenite::connect_async(&url).await.unwrap();
        assert_eq!(response.status(), 101);
        let mut client = Self {
            ws,
            next_id: 1,
            log: Vec::new(),
        };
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

    async fn send_message(&mut self, message: &HubMessage) {
        let payload = message.encode(65536).unwrap();
        let mut frame = Vec::new();
        framing::frame(&payload, &mut frame);
        self.send_raw(&frame).await;
    }

    async fn recv_message(&mut self) -> HubMessage {
        let frame = self.recv_raw().await;
        let (len, prefix) = framing::decode_len(&frame).unwrap();
        assert_eq!(len as usize, frame.len() - prefix);
        let message = HubMessage::parse(&frame[prefix..], &DecodeLimits::default()).unwrap();
        if let HubMessage::Invocation {
            invocation_id: None,
            target,
            arguments,
        } = &message
        {
            self.log.push((target.clone(), arguments.clone()));
        }
        message
    }

    /// Read messages for a duration, recording events into the log.
    async fn collect(&mut self, duration: Duration) {
        let deadline = tokio::time::Instant::now() + duration;
        loop {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                break;
            }
            match tokio::time::timeout(remaining, self.recv_message()).await {
                Ok(_) => {}
                Err(_) => break,
            }
        }
    }

    /// Whether the log contains an event matching the predicate.
    fn log_has(&self, target: &str, predicate: impl Fn(&[Value]) -> bool) -> bool {
        self.log
            .iter()
            .any(|(t, args)| t == target && predicate(args))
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
        for _ in 0..64 {
            match self.recv_message().await {
                HubMessage::Completion {
                    invocation_id,
                    result,
                } if invocation_id == id => return (result, events),
                HubMessage::Ping => continue,
                other => events.push(other),
            }
        }
        panic!("no completion for {target}");
    }

    /// Wait until the log contains an event invocation with the given
    /// target, returning its arguments (events consumed while awaiting
    /// completions count too).
    async fn wait_event(&mut self, target: &str) -> Vec<Value> {
        for _ in 0..128 {
            if let Some((_, args)) = self.log.iter().find(|(t, _)| t == target) {
                return args.clone();
            }
            match tokio::time::timeout(Duration::from_secs(10), self.recv_message()).await {
                Ok(_) => continue,
                Err(_) => panic!("timed out waiting for event {target}; log: {:?}", self.log),
            }
        }
        panic!("event {target} not received");
    }
}

/// The settings positional array for a head-to-head room.
fn settings_value(name: &str) -> Value {
    Value::Array(vec![
        Value::Str(name.to_owned()),
        Value::Int(0),             // PlaylistItemId (server-owned)
        Value::Str(String::new()), // Password
        Value::Int(1),             // MatchType HeadToHead
        Value::Int(0),             // QueueMode HostOnly
        Value::Int(0),             // AutoStartDuration
        Value::Bool(false),        // AutoSkip
        Value::Nil,                // MaxParticipants
    ])
}

/// A room creation payload with one playlist item.
fn create_room_value(name: &str, beatmap_id: i64) -> Value {
    let item = Value::Array(vec![
        Value::Int(0),             // ID (server-owned)
        Value::Int(0),             // OwnerID (server-owned)
        Value::Int(beatmap_id),    // BeatmapID
        Value::Str(String::new()), // BeatmapChecksum
        Value::Int(0),             // RulesetID
        Value::Array(vec![]),      // RequiredMods
        Value::Array(vec![]),      // AllowedMods
        Value::Bool(false),        // Expired
        Value::Int(0),             // PlaylistOrder
        Value::Nil,                // PlayedAt
        Value::F64(0.0),           // StarRating
        Value::Bool(false),        // Freestyle
    ]);
    Value::Array(vec![
        Value::Int(0),            // RoomID (server-owned)
        Value::Int(0),            // State
        settings_value(name),     // Settings
        Value::Array(vec![]),     // Users
        Value::Nil,               // Host
        Value::Nil,               // MatchState
        Value::Array(vec![item]), // Playlist
        Value::Array(vec![]),     // ActiveCountdowns
        Value::Int(0),            // ChannelID
    ])
}

fn availability_locally_available() -> Value {
    Value::Array(vec![Value::Int(4), Value::Nil])
}

fn snapshot_room_id(result: &CompletionResult) -> i64 {
    let CompletionResult::Value(value) = result else {
        panic!("expected a value completion, got {result:?}");
    };
    value.as_array().unwrap()[0].as_i64().unwrap()
}

/// Regression (actual-client crash, 2026-12-21): creation-time playlist
/// items must reach the creator ONLY in the CreateRoom response
/// snapshot, never as `PlaylistItemAdded` pushes. Upstream clients
/// queue pushes that arrive while the create invocation is in flight
/// and apply them on top of the response snapshot once the join
/// completes; delivering both duplicated the items client-side and
/// crashed the actual lazer client (`MultiplayerRoom.CurrentPlaylistItem`'s
/// `Single(...)` over duplicate IDs: "Sequence contains more than one
/// matching element").
#[tokio::test]
async fn create_room_playlist_items_are_not_pushed_to_the_creator() {
    let server = TestServer::start().await;
    server.register("alice").await;
    let access = server.login("alice").await;
    let mut alice = HubClient::connect(&server, &access).await;

    let (result, _) = alice
        .invoke("CreateRoom", vec![create_room_value("playlist room", 9001)])
        .await;
    let CompletionResult::Value(room) = result else {
        panic!("expected a value completion, got {result:?}");
    };
    let array = room.as_array().unwrap();
    // Response snapshot invariant (the client's CurrentPlaylistItem
    // Single(...) contract): exactly one playlist item, and the
    // settings PlaylistItemId references exactly that item.
    let playlist = array[6].as_array().unwrap();
    assert_eq!(playlist.len(), 1, "snapshot playlist: {playlist:?}");
    let item_id = playlist[0].as_array().unwrap()[0].as_i64().unwrap();
    assert_ne!(item_id, 0, "server-assigned item ids start at 1");
    let settings = array[2].as_array().unwrap();
    assert_eq!(
        settings[1].as_i64().unwrap(),
        item_id,
        "settings PlaylistItemId must reference the snapshot item"
    );

    // No PlaylistItemAdded push may reach the creator for the
    // creation-time item — it is already in the response snapshot.
    alice.collect(Duration::from_millis(500)).await;
    assert!(
        !alice.log_has("PlaylistItemAdded", |_| true),
        "creation-time items must not be pushed to the creator; log: {:?}",
        alice.log
    );
}

#[tokio::test]
async fn create_join_leave_flow_with_callbacks() {
    let server = TestServer::start().await;
    server.register("alice").await;
    server.register("bob").await;
    let alice_access = server.login("alice").await;
    let bob_access = server.login("bob").await;
    let mut alice = HubClient::connect(&server, &alice_access).await;
    let mut bob = HubClient::connect(&server, &bob_access).await;

    // CreateRoom returns a snapshot completion.
    let (result, _) = alice
        .invoke("CreateRoom", vec![create_room_value("alice room", 9001)])
        .await;
    let room_id = snapshot_room_id(&result);
    assert!(room_id > 0);

    // Bob joins; his completion carries the snapshot and alice
    // receives the UserJoined callback.
    let (result, _) = bob.invoke("JoinRoom", vec![Value::Int(room_id)]).await;
    assert!(matches!(result, CompletionResult::Value(_)));
    let args = alice.wait_event("UserJoined").await;
    let user = args[0].as_array().unwrap();
    assert!(user[0].as_i64().is_some());

    // Bob leaves; alice receives UserLeft.
    let (result, _) = bob.invoke("LeaveRoom", vec![]).await;
    assert_eq!(result, CompletionResult::Void);
    let args = alice.wait_event("UserLeft").await;
    assert!(args[0].as_array().is_some());
}

#[tokio::test]
async fn ready_start_finish_lifecycle() {
    let server = TestServer::start().await;
    server.register("alice").await;
    server.register("bob").await;
    let alice_access = server.login("alice").await;
    let bob_access = server.login("bob").await;
    let mut alice = HubClient::connect(&server, &alice_access).await;
    let mut bob = HubClient::connect(&server, &bob_access).await;

    let (result, _) = alice
        .invoke("CreateRoom", vec![create_room_value("match room", 9001)])
        .await;
    let room_id = snapshot_room_id(&result);
    let (result, _) = bob.invoke("JoinRoom", vec![Value::Int(room_id)]).await;
    assert!(matches!(result, CompletionResult::Value(_)));

    // Both players report the beatmap and ready up.
    for client in [&mut alice, &mut bob] {
        let (result, _) = client
            .invoke(
                "ChangeBeatmapAvailability",
                vec![availability_locally_available()],
            )
            .await;
        assert_eq!(result, CompletionResult::Void);
        let (result, _) = client.invoke("ChangeState", vec![Value::Int(1)]).await;
        assert_eq!(result, CompletionResult::Void);
    }

    // The host starts the match; the countdown (1 s) elapses and the
    // play timer begins play. Collect everything both clients receive.
    let (result, _) = alice.invoke("StartMatch", vec![]).await;
    assert_eq!(result, CompletionResult::Void);
    alice.collect(Duration::from_secs(4)).await;
    bob.collect(Duration::from_secs(1)).await;

    for (name, client) in [("alice", &alice), ("bob", &bob)] {
        assert!(
            client.log_has("RoomStateChanged", |args| args[0].as_i64() == Some(1)),
            "{name} missed RoomStateChanged(WaitingForLoad); log: {:?}",
            client.log
        );
        assert!(
            client.log_has("LoadRequested", |_| true),
            "{name} missed LoadRequested; log: {:?}",
            client.log
        );
        assert!(
            client.log_has("MatchEvent", |args| args[0].as_array().unwrap()[0].as_i64()
                == Some(0)),
            "{name} missed the countdown MatchEvent; log: {:?}",
            client.log
        );
        assert!(
            client.log_has("RoomStateChanged", |args| args[0].as_i64() == Some(2)),
            "{name} missed RoomStateChanged(Playing); log: {:?}",
            client.log
        );
        assert!(
            client.log_has("UserStateChanged", |args| args[1].as_i64() == Some(5)),
            "{name} missed UserStateChanged(Playing); log: {:?}",
            client.log
        );
    }
    assert!(
        alice.log_has("GameplayStarted", |_| true),
        "alice missed GameplayStarted; log: {:?}",
        alice.log
    );

    // Both players finish; the match completes with ResultsReady and
    // the room returns to Open.
    for client in [&mut alice, &mut bob] {
        let (result, _) = client.invoke("ChangeState", vec![Value::Int(6)]).await;
        assert_eq!(result, CompletionResult::Void);
    }
    alice.collect(Duration::from_secs(3)).await;
    bob.collect(Duration::from_secs(1)).await;
    for (name, client) in [("alice", &alice), ("bob", &bob)] {
        assert!(
            client.log_has("ResultsReady", |_| true),
            "{name} missed ResultsReady; log: {:?}",
            client.log
        );
        assert!(
            client.log_has("RoomStateChanged", |args| args[0].as_i64() == Some(0)),
            "{name} missed RoomStateChanged(Open); log: {:?}",
            client.log
        );
        assert!(
            client.log_has("UserStateChanged", |args| args[1].as_i64() == Some(7)),
            "{name} missed UserStateChanged(Results); log: {:?}",
            client.log
        );
    }
}

#[tokio::test]
async fn host_transfer_and_kick_callbacks() {
    let server = TestServer::start().await;
    server.register("alice").await;
    server.register("bob").await;
    let alice_access = server.login("alice").await;
    let bob_access = server.login("bob").await;
    let mut alice = HubClient::connect(&server, &alice_access).await;
    let mut bob = HubClient::connect(&server, &bob_access).await;

    let (result, _) = alice
        .invoke("CreateRoom", vec![create_room_value("host room", 9001)])
        .await;
    let room_id = snapshot_room_id(&result);
    // Resolve user ids from the join snapshot: the users array is in
    // slot order, so slot 0 is alice (the host) and slot 1 is bob.
    let (result, _) = bob.invoke("JoinRoom", vec![Value::Int(room_id)]).await;
    let CompletionResult::Value(snapshot) = result else {
        panic!("expected snapshot");
    };
    let users = snapshot.as_array().unwrap()[3].as_array().unwrap();
    assert_eq!(users.len(), 2);
    let alice_id = users[0].as_array().unwrap()[0].as_i64().unwrap();
    let bob_id = users[1].as_array().unwrap()[0].as_i64().unwrap();
    assert_ne!(alice_id, bob_id);
    let _ = alice.wait_event("UserJoined").await;

    // Non-host transfer is refused with the researched error framing.
    let (result, _) = bob.invoke("TransferHost", vec![Value::Int(bob_id)]).await;
    let CompletionResult::Error(message) = result else {
        panic!("expected an error completion");
    };
    assert!(message.starts_with("NotHostException:"), "{message}");

    // The host transfers ownership; both clients see HostChanged.
    let (result, _) = alice.invoke("TransferHost", vec![Value::Int(bob_id)]).await;
    assert_eq!(result, CompletionResult::Void);
    for client in [&mut alice, &mut bob] {
        let args = client.wait_event("HostChanged").await;
        assert_eq!(args[0].as_i64(), Some(bob_id));
    }

    // The new host kicks alice; alice gets UserKicked, bob UserLeft.
    let (result, _) = bob.invoke("KickUser", vec![Value::Int(alice_id)]).await;
    assert_eq!(result, CompletionResult::Void);
    let _ = alice.wait_event("UserKicked").await;
    let _ = bob.wait_event("UserLeft").await;
}

#[tokio::test]
async fn roll_request_broadcasts_match_event() {
    let server = TestServer::start().await;
    server.register("alice").await;
    server.register("bob").await;
    let alice_access = server.login("alice").await;
    let bob_access = server.login("bob").await;
    let mut alice = HubClient::connect(&server, &alice_access).await;
    let mut bob = HubClient::connect(&server, &bob_access).await;

    let (result, _) = alice
        .invoke("CreateRoom", vec![create_room_value("roll room", 9001)])
        .await;
    let room_id = snapshot_room_id(&result);
    let _ = bob.invoke("JoinRoom", vec![Value::Int(room_id)]).await;
    let _ = alice.wait_event("UserJoined").await;

    // RollRequest union: [6, [max]].
    let roll = Value::Array(vec![Value::Int(6), Value::Array(vec![Value::Int(6)])]);
    let (result, _) = bob.invoke("SendMatchRequest", vec![roll]).await;
    assert_eq!(result, CompletionResult::Void);
    for client in [&mut alice, &mut bob] {
        let args = client.wait_event("MatchEvent").await;
        let union = args[0].as_array().unwrap();
        assert_eq!(union[0].as_i64(), Some(4)); // RollEvent
        let payload = union[1].as_array().unwrap();
        let result = payload[2].as_i64().unwrap();
        assert!((1..=6).contains(&result), "roll result {result}");
    }

    // Out-of-range rolls are refused.
    let bad_roll = Value::Array(vec![Value::Int(6), Value::Array(vec![Value::Int(1)])]);
    let (result, _) = bob.invoke("SendMatchRequest", vec![bad_roll]).await;
    assert!(matches!(result, CompletionResult::Error(_)));
}

#[tokio::test]
async fn unsupported_methods_and_malformed_input_error_honestly() {
    let server = TestServer::start().await;
    server.register("alice").await;
    let access = server.login("alice").await;
    let mut alice = HubClient::connect(&server, &access).await;

    let (result, _) = alice
        .invoke("CreateRoom", vec![create_room_value("err room", 9001)])
        .await;
    assert!(matches!(result, CompletionResult::Value(_)));

    // Unsupported methods fail with explicit errors, never fake success.
    for target in [
        "VoteToSkipIntro",
        "ChangeUserStyle",
        "MatchmakingJoinQueue",
        "DiscardCards",
    ] {
        let (result, _) = alice.invoke(target, vec![]).await;
        let CompletionResult::Error(message) = result else {
            panic!("{target} must error, got {result:?}");
        };
        assert!(
            message.contains("NotSupportedException") || message.contains("InvalidStateException"),
            "{target}: {message}"
        );
    }
    let (result, _) = alice.invoke("NoSuchMethod", vec![]).await;
    assert!(matches!(result, CompletionResult::Error(_)));

    // Malformed arguments error without killing the connection.
    let (result, _) = alice.invoke("CreateRoom", vec![Value::Int(42)]).await;
    assert!(matches!(result, CompletionResult::Error(_)));
    let (result, _) = alice
        .invoke("JoinRoom", vec![Value::Str("not a number".to_owned())])
        .await;
    assert!(matches!(result, CompletionResult::Error(_)));

    // The connection still works afterwards.
    let (result, _) = alice.invoke("LeaveRoom", vec![]).await;
    assert_eq!(result, CompletionResult::Void);
}

#[tokio::test]
async fn reconnect_rejoin_returns_fresh_snapshot() {
    let server = TestServer::start().await;
    server.register("alice").await;
    let access = server.login("alice").await;
    let mut alice = HubClient::connect(&server, &access).await;

    let (result, _) = alice
        .invoke(
            "CreateRoom",
            vec![create_room_value("reconnect room", 9001)],
        )
        .await;
    let room_id = snapshot_room_id(&result);

    // Drop the connection (simulated network loss) and reconnect with
    // a fresh negotiate token.
    drop(alice);
    tokio::time::sleep(Duration::from_millis(300)).await;
    let mut alice = HubClient::connect(&server, &access).await;

    // Joining the room the user already occupies is an idempotent
    // rejoin returning a fresh snapshot (documented deviation; the
    // shared grace policy kept the slot).
    let (result, _) = alice.invoke("JoinRoom", vec![Value::Int(room_id)]).await;
    let CompletionResult::Value(snapshot) = result else {
        panic!("expected a rejoin snapshot, got {result:?}");
    };
    assert_eq!(snapshot.as_array().unwrap()[0].as_i64(), Some(room_id));
    let users = snapshot.as_array().unwrap()[3].as_array().unwrap();
    assert_eq!(users.len(), 1, "the kept slot is restored");
}

#[tokio::test]
async fn wrong_password_and_unknown_room_error() {
    let server = TestServer::start().await;
    server.register("alice").await;
    server.register("bob").await;
    let alice_access = server.login("alice").await;
    let bob_access = server.login("bob").await;
    let mut alice = HubClient::connect(&server, &alice_access).await;
    let mut bob = HubClient::connect(&server, &bob_access).await;

    // A password-protected room.
    let mut room = create_room_value("private room", 9001);
    {
        let array = room.as_array().unwrap();
        let mut settings = array[2].as_array().unwrap().to_vec();
        settings[2] = Value::Str("secret".to_owned());
        let mut room_array = array.to_vec();
        room_array[2] = Value::Array(settings);
        room = Value::Array(room_array);
    }
    let (result, _) = alice.invoke("CreateRoom", vec![room]).await;
    let room_id = snapshot_room_id(&result);

    // Wrong password fails with the researched framing.
    let (result, _) = bob
        .invoke(
            "JoinRoomWithPassword",
            vec![Value::Int(room_id), Value::Str("wrong".to_owned())],
        )
        .await;
    let CompletionResult::Error(message) = result else {
        panic!("expected an error");
    };
    assert!(
        message.starts_with("InvalidPasswordException:"),
        "{message}"
    );

    // The correct password joins.
    let (result, _) = bob
        .invoke(
            "JoinRoomWithPassword",
            vec![Value::Int(room_id), Value::Str("secret".to_owned())],
        )
        .await;
    assert!(matches!(result, CompletionResult::Value(_)));

    // Unknown rooms error honestly.
    let (result, _) = bob.invoke("JoinRoom", vec![Value::Int(999_999)]).await;
    assert!(matches!(result, CompletionResult::Error(_)));
}
