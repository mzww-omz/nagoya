//! Integration tests for the lazer spectator-hub replay upload transport
//! (v0.4.3).
//!
//! A synthetic lazer-shaped client speaks the real SignalR MessagePack
//! protocol over a live WebSocket (negotiate → handshake → positional
//! invocations), submits a solo score over HTTP, ends the play session,
//! and downloads the resulting `.osr` replay through the public API.
//! Evidence level: integration-tested; actual-client verification is
//! recorded in docs/verification/actual-client-report.md.

use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use md5::Digest as _;
use nagoya_beatmaps::{MockFileProvider, MockProvider};
use nagoya_core::{
    AccountService, AuthRateLimit, PresenceService, RankingService, ReplayService, ScoreService,
    SessionService,
};
use nagoya_domain::{
    BeatmapId, BeatmapMetadata, BeatmapStatus, BeatmapsetId, CredentialKind, RankingPartition,
    Ruleset, ScoreId, Timestamp,
};
use nagoya_lazer_gateway::signalr::{MetadataRegistry, SignalrState};
use nagoya_lazer_gateway::{router, LazerGatewayState, ScoreServices};
use nagoya_performance::PerformanceCalculator;
use nagoya_signalr::framing;
use nagoya_signalr::msgpack::{encode, DecodeLimits, Value};
use nagoya_signalr::protocol::{CompletionResult, HubMessage};
use nagoya_storage::{MemoryReplayBlobStore, MemoryStorage};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;

const BEATMAP_ID: u64 = 75;

fn synthetic_map() -> Vec<u8> {
    let mut text = String::from(
        "osu file format v14\n\
         \n\
         [General]\n\
         AudioFilename: synthetic.mp3\n\
         Mode: 0\n\
         \n\
         [Metadata]\n\
         Title:Nagoya Synthetic\n\
         Artist:Nagoya\n\
         Creator:Nagoya Tests\n\
         Version:Replay\n\
         \n\
         [Difficulty]\n\
         HPDrainRate:5\n\
         CircleSize:4\n\
         OverallDifficulty:6\n\
         ApproachRate:6\n\
         SliderMultiplier:1.4\n\
         SliderTickRate:1\n\
         \n\
         [TimingPoints]\n\
         0,500,4,2,0,100,1,0\n\
         \n\
         [HitObjects]\n",
    );
    for i in 0..40 {
        let time = 1000 + i * 200;
        let x = 64 + (i % 8) * 48;
        let y = 64 + (i % 5) * 64;
        text.push_str(&format!("{x},{y},{time},1,0,0:0:0:0:\n"));
    }
    text.into_bytes()
}

fn md5_hex(bytes: &[u8]) -> String {
    md5::Md5::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

struct TestServer {
    addr: std::net::SocketAddr,
    state: Arc<LazerGatewayState>,
    map_md5: String,
    replays: Arc<ReplayService>,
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

        let map_bytes = synthetic_map();
        let map_md5 = md5_hex(&map_bytes);
        let metadata = BeatmapMetadata {
            beatmap_id: BeatmapId::new_trusted(BEATMAP_ID),
            beatmapset_id: BeatmapsetId::new_trusted(1),
            md5: map_md5.clone(),
            status: BeatmapStatus::Ranked,
            ruleset: Ruleset::Osu,
            mapper: "Nagoya Tests".to_owned(),
            title: "Nagoya Synthetic".to_owned(),
            artist: "Nagoya".to_owned(),
            version: "Replay".to_owned(),
            difficulty_rating: 4.6,
            hp_drain: 5.0,
            circle_size: 4.0,
            overall_difficulty: 6.0,
            approach_rate: 6.0,
            bpm: 120.0,
            hit_length_ms: 58_000,
            total_length_ms: 61_000,
            count_circles: 40,
            count_sliders: 0,
            count_spinners: 0,
            last_updated: Some(Timestamp::from_unix(1_700_000_000)),
            ranked_date: None,
        };
        let beatmaps = Arc::new(MockProvider::new(vec![metadata]));
        let files = Arc::new(MockFileProvider::new(vec![(
            BeatmapId::new_trusted(BEATMAP_ID),
            map_bytes,
        )]));
        let scores = Arc::new(ScoreService::new(
            storage.clone(),
            beatmaps.clone(),
            files,
            PerformanceCalculator::new(),
        ));
        let ranking = Arc::new(RankingService::new(storage.clone()));
        let blobs = Arc::new(MemoryReplayBlobStore::new());
        let replays = Arc::new(ReplayService::new(storage.clone(), blobs));
        let signalr = SignalrState::new(Arc::new(MetadataRegistry::new()));

        let state = LazerGatewayState::new(accounts, sessions, presence, Duration::from_secs(3600))
            .with_signalr(Arc::new(signalr))
            .with_replays(replays.clone())
            .with_ranking(ranking)
            .with_beatmaps(beatmaps.clone())
            .with_score_services(ScoreServices {
                scores,
                beatmaps,
                tokens: storage.clone(),
                token_ttl: Duration::from_secs(3600),
            });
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
            map_md5,
            replays,
            shutdown: tx,
        }
    }

    async fn register_and_login(&self, username: &str, password: &str) -> String {
        self.state
            .accounts
            .register(username, password, CredentialKind::RawPassword)
            .await
            .unwrap();
        let response = http_request(
            self.addr,
            "POST",
            "/oauth/token",
            &[("Content-Type", "application/x-www-form-urlencoded")],
            format!(
                "grant_type=password&client_id=5&client_secret=x&username={username}&password={password}"
            )
            .as_bytes(),
        )
        .await;
        assert_eq!(response.status, 200, "login failed: {:?}", response.body);
        response.json()["access_token"].as_str().unwrap().to_owned()
    }

    async fn create_token(&self, access: &str) -> u64 {
        let body = format!(
            "version_hash=abc&beatmap_hash={}&ruleset_id=0",
            self.map_md5
        );
        let response = http_request(
            self.addr,
            "POST",
            &format!("/api/v2/beatmaps/{BEATMAP_ID}/solo/scores"),
            &[
                ("Authorization", &format!("Bearer {access}")),
                ("Content-Type", "application/x-www-form-urlencoded"),
            ],
            body.as_bytes(),
        )
        .await;
        assert_eq!(response.status, 200, "token failed: {:?}", response.body);
        response.json()["id"].as_u64().unwrap()
    }

    async fn submit_score(&self, access: &str, token: u64) -> u64 {
        let body = serde_json::json!({
            "passed": true,
            "total_score": 1_000_000,
            "accuracy": 1.0,
            "max_combo": 40,
            "rank": "X",
            "mods": [],
            "statistics": {"great": 40},
            "maximum_statistics": {"great": 40},
        })
        .to_string();
        let response = http_request(
            self.addr,
            "PUT",
            &format!("/api/v2/beatmaps/{BEATMAP_ID}/solo/scores/{token}"),
            &[
                ("Authorization", &format!("Bearer {access}")),
                ("Content-Type", "application/json"),
            ],
            body.as_bytes(),
        )
        .await;
        assert_eq!(response.status, 200, "submit failed: {:?}", response.body);
        response.json()["id"].as_u64().unwrap()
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
        serde_json::from_slice(&self.body).expect("json")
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
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .unwrap_or(raw.len());
    let head = String::from_utf8_lossy(&raw[..split]);
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    RawResponse {
        status,
        body: raw[(split + 4).min(raw.len())..].to_vec(),
    }
}

struct HubClient {
    ws: tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<TcpStream>>,
    next_id: u64,
}

impl HubClient {
    async fn connect(server: &TestServer, access: &str) -> Self {
        let negotiate = http_request(
            server.addr,
            "POST",
            "/signalr/spectator/negotiate?negotiateVersion=1",
            &[("Authorization", &format!("Bearer {access}"))],
            &[],
        )
        .await;
        assert_eq!(negotiate.status, 200, "negotiate failed");
        let token = negotiate.json()["connectionToken"]
            .as_str()
            .unwrap()
            .to_owned();
        let url = format!(
            "ws://{}/signalr/spectator?id={token}&access_token={access}",
            server.addr
        );
        let (ws, response) = tokio_tungstenite::connect_async(&url).await.unwrap();
        assert_eq!(response.status(), 101);
        let mut client = Self { ws, next_id: 1 };
        client
            .ws
            .send(Message::Binary(
                b"{\"protocol\":\"messagepack\",\"version\":1}\x1e"
                    .to_vec()
                    .into(),
            ))
            .await
            .unwrap();
        let handshake = client.recv_raw().await;
        assert_eq!(handshake, b"{}\x1e");
        client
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
                Message::Close(_) => panic!("unexpected close"),
                other => panic!("unexpected frame: {other:?}"),
            }
        }
    }

    async fn recv_message(&mut self) -> HubMessage {
        let frame = self.recv_raw().await;
        let (len, prefix) = framing::decode_len(&frame).unwrap();
        assert_eq!(len as usize, frame.len() - prefix);
        HubMessage::parse(&frame[prefix..], &DecodeLimits::default()).unwrap()
    }

    async fn invoke(&mut self, target: &str, arguments: Vec<Value>) -> CompletionResult {
        let id = self.next_id.to_string();
        self.next_id += 1;
        let message = HubMessage::Invocation {
            invocation_id: Some(id.clone()),
            target: target.to_owned(),
            arguments,
        };
        let payload = message.encode(256 * 1024).unwrap();
        let mut frame = Vec::new();
        framing::frame(&payload, &mut frame);
        self.send_raw(&frame).await;
        loop {
            match self.recv_message().await {
                HubMessage::Completion {
                    invocation_id,
                    result,
                } if invocation_id == id => return result,
                _ => continue,
            }
        }
    }

    async fn send_frames(&mut self, token: u64, frames: Vec<Value>) {
        let header = Value::Array(vec![
            Value::Int(1_000_000),
            Value::F64(100.0),
            Value::Int(40),
            Value::Int(40),
            Value::Map(vec![(Value::Int(5), Value::Int(40))]),
            Value::Array(vec![
                Value::F64(12_000.0),
                Value::F64(12_000.0),
                Value::Int(40),
                Value::F64(0.0),
                Value::F64(0.0),
            ]),
            // MessagePack-CSharp DateTimeOffset: [timestamp ext, offset].
            Value::Array(vec![
                Value::Ext(-1, vec![0x3e, 0xec, 0x85, 0x40, 0x6b, 0x27, 0x9b, 0xb5]),
                Value::Int(0),
            ]),
            Value::Array(vec![]),
            Value::Int(1_000_000),
            Value::Array(vec![]),
        ]);
        let bundle = Value::Array(vec![header, Value::Array(frames)]);
        let id = self.next_id.to_string();
        self.next_id += 1;
        let message = HubMessage::Invocation {
            invocation_id: Some(id),
            target: "SendFrameDataV2".to_owned(),
            arguments: vec![Value::Int(token as i64), bundle],
        };
        let payload = message.encode(256 * 1024).unwrap();
        let mut frame = Vec::new();
        framing::frame(&payload, &mut frame);
        self.send_raw(&frame).await;
    }
}

fn playing_state(token_beatmap: u64) -> Value {
    Value::Array(vec![
        Value::Int(token_beatmap as i64),
        Value::Int(0),
        Value::Array(vec![]),
        Value::Int(1), // SpectatedUserState.Playing
        Value::Map(vec![(Value::Int(5), Value::Int(40))]),
    ])
}

#[tokio::test]
async fn lazer_spectator_upload_serializes_and_retrieves_replay() {
    let server = TestServer::start().await;
    let access = server.register_and_login("lablazer", "lab-password").await;
    let token = server.create_token(&access).await;

    let mut hub = HubClient::connect(&server, &access).await;
    let result = hub
        .invoke(
            "BeginPlaySessionV2",
            vec![Value::Int(token as i64), playing_state(BEATMAP_ID)],
        )
        .await;
    assert!(matches!(result, CompletionResult::Void), "{result:?}");

    let frames = vec![
        Value::Array(vec![
            Value::F64(10.0),
            Value::F32(256.0),
            Value::F32(192.0),
            Value::Int(1),
        ]),
        Value::Array(vec![
            Value::F64(20.0),
            Value::F32(256.0),
            Value::F32(192.0),
            Value::Int(0),
        ]),
    ];
    hub.send_frames(token, frames).await;

    // The client awaits score submission before ending the play session.
    let score_id = server.submit_score(&access, token).await;
    let result = hub
        .invoke(
            "EndPlaySessionV2",
            vec![Value::Int(token as i64), Value::Int(3)], // Passed
        )
        .await;
    assert!(matches!(result, CompletionResult::Void), "{result:?}");

    // The replay metadata is persisted through ReplayService.
    let (reference, stored) = server
        .replays
        .get_replay(ScoreId(score_id))
        .await
        .unwrap()
        .expect("replay attached");
    assert_eq!(reference.format, nagoya_domain::ReplayFormat::StableOsr);
    assert!(!stored.is_empty());

    // Public download endpoint returns the `.osr` bytes.
    let response = http_request(
        server.addr,
        "GET",
        &format!("/api/v2/scores/{score_id}/download"),
        &[("Authorization", &format!("Bearer {access}"))],
        &[],
    )
    .await;
    assert_eq!(response.status, 200);
    assert_eq!(response.body, stored);
    assert_eq!(response.body[0], 0);
    assert_eq!(&response.body[1..5], &30_000_019i32.to_le_bytes());

    // Leaderboard metadata reflects the attached replay; the ranking
    // partition remains Lazer-only.
    let page = server
        .state
        .ranking
        .as_ref()
        .unwrap()
        .leaderboard(
            BeatmapId::new_trusted(BEATMAP_ID),
            Ruleset::Osu,
            nagoya_domain::RankingCategory::Vanilla,
            RankingPartition::Lazer,
            nagoya_ranking::PageRequest::new(0, 10).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    assert!(page.items[0].score.replay.is_some());
    let stable_page = server
        .state
        .ranking
        .as_ref()
        .unwrap()
        .leaderboard(
            BeatmapId::new_trusted(BEATMAP_ID),
            Ruleset::Osu,
            nagoya_domain::RankingCategory::Vanilla,
            RankingPartition::Stable,
            nagoya_ranking::PageRequest::new(0, 10).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(stable_page.total, 0);

    // Bounds and honest out-of-scope behavior.
    let result = hub.invoke("StartWatchingUser", vec![Value::Int(4)]).await;
    assert!(matches!(result, CompletionResult::Error(_)));
    let result = hub
        .invoke(
            "BeginPlaySessionV2",
            vec![Value::Int(i64::MAX), playing_state(BEATMAP_ID)],
        )
        .await;
    assert!(matches!(result, CompletionResult::Error(_)));
    let too_many_frames: Vec<Value> = (0..1025)
        .map(|i| {
            Value::Array(vec![
                Value::Int(i),
                Value::Int(0),
                Value::Int(0),
                Value::Int(0),
            ])
        })
        .collect();
    let oversized = Value::Array(vec![
        Value::Array(vec![
            Value::Int(1),
            Value::F64(100.0),
            Value::Int(0),
            Value::Int(0),
            Value::Map(vec![]),
            Value::Nil,
        ]),
        Value::Array(too_many_frames),
    ]);
    let result = hub
        .invoke("SendFrameDataV2", vec![Value::Int(token as i64), oversized])
        .await;
    assert!(matches!(result, CompletionResult::Error(_)));

    let _ = server.state.presence.online_count();
    let _ = encode(&Value::Nil, 16);
}

#[tokio::test]
async fn spectator_rejects_another_users_token() {
    let server = TestServer::start().await;
    let owner = server.register_and_login("lablazer", "lab-password").await;
    let other = server
        .register_and_login("labother", "other-password")
        .await;
    let token = server.create_token(&owner).await;
    let mut hub = HubClient::connect(&server, &other).await;
    let result = hub
        .invoke(
            "BeginPlaySessionV2",
            vec![Value::Int(token as i64), playing_state(BEATMAP_ID)],
        )
        .await;
    assert!(matches!(result, CompletionResult::Error(_)), "{result:?}");
}
