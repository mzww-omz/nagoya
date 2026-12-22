//! Integration tests for GET /api/v2/rooms/{room}/events (v0.7.0 follow-up).
//! Synthetic HTTP integration evidence; actual-client NOT TESTED.

use std::sync::Arc;
use std::time::Duration;

use md5::Digest as _;
use nagoya_beatmaps::LocalDirectoryProvider;
use nagoya_core::{
    AccountService, AuthRateLimit, PresenceService, RankingService, ScoreService, SessionService,
};
use nagoya_domain::{CredentialKind, Timestamp};
use nagoya_lazer_gateway::{router, LazerGatewayState, ScoreServices};
use nagoya_multiplayer::{MultiplayerConfig, MultiplayerRouter, MultiplayerService};
use nagoya_performance::PerformanceCalculator;
use nagoya_storage::MemoryStorage;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const SET_ID: u64 = 9001;
const BEATMAP_ID: u64 = 90011;
const PASSWORD: &str = "lazer-password";

fn synthetic_map() -> Vec<u8> {
    let mut text = String::from(
        "osu file format v14\n\n[General]\nAudioFilename: audio.wav\nMode: 0\n\n\
         [Metadata]\nTitle:Events Test\nArtist:Synthetic\nCreator:Mapper\nVersion:Normal\n\n\
         [Difficulty]\nHPDrainRate:5\nCircleSize:4\nOverallDifficulty:8\nApproachRate:9\n\
         SliderMultiplier:1.4\nSliderTickRate:1\n\n\
         [TimingPoints]\n0,500,4,2,0,100,1,0\n\n[HitObjects]\n",
    );
    for i in 0..10 {
        let time = 1000 + i as i64 * 200;
        text.push_str(&format!("64,64,{time},1,0,0:0:0:0:\n"));
    }
    text.into_bytes()
}

fn md5_hex(bytes: &[u8]) -> String {
    md5::Md5::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

static NEXT_TEST_DIR: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

struct TestServer {
    addr: std::net::SocketAddr,
    state: Arc<LazerGatewayState>,
    map_md5: String,
    root: std::path::PathBuf,
    shutdown: tokio::sync::oneshot::Sender<()>,
}

impl TestServer {
    async fn start() -> Self {
        let root = std::env::temp_dir().join(format!(
            "nagoya-events-test-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT_TEST_DIR.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let set_dir = root.join(SET_ID.to_string());
        std::fs::create_dir_all(&set_dir).unwrap();
        let map_bytes = synthetic_map();
        let map_md5 = md5_hex(&map_bytes);
        std::fs::write(set_dir.join(format!("{BEATMAP_ID}.osu")), &map_bytes).unwrap();
        std::fs::write(set_dir.join("audio.wav"), b"RIFF....WAVEfmt ").unwrap();
        let set_json = format!(
            r#"{{"title":"Events Test","artist":"Synthetic","creator":"Mapper","creator_user_id":7,"status":"ranked","bpm":120.0,"tags":["synthetic"],"beatmaps":[{{"id":{BEATMAP_ID},"file":"{BEATMAP_ID}.osu","version":"Normal","ruleset":"osu","difficulty_rating":4.6}}]}}"#
        );
        std::fs::write(set_dir.join("set.json"), set_json).unwrap();
        let local = Arc::new(LocalDirectoryProvider::load(&root).unwrap());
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
        let scores = Arc::new(ScoreService::new(
            storage.clone(),
            local.clone(),
            local.clone(),
            PerformanceCalculator::new(),
        ));
        let ranking = Arc::new(RankingService::new(storage.clone()));
        let multiplayer = Arc::new(MultiplayerService::new(
            storage.clone(),
            storage.clone(),
            Arc::new(MultiplayerRouter::new()),
            MultiplayerConfig {
                require_all_ready: false,
                countdown_seconds: 0,
                ..MultiplayerConfig::default()
            },
        ));
        let state = LazerGatewayState::new(accounts, sessions, presence, Duration::from_secs(3600))
            .with_score_services(ScoreServices {
                scores,
                beatmaps: local.clone(),
                tokens: storage.clone(),
                token_ttl: Duration::from_secs(3600),
            })
            .with_beatmap_sets(local.clone())
            .with_beatmaps(local)
            .with_ranking(ranking)
            .with_multiplayer(multiplayer);
        let state = Arc::new(state);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let app = router(state.clone());
        tokio::spawn(async move {
            axum::serve(listener, app)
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
            root,
            shutdown: tx,
        }
    }

    async fn register_and_login(&self, username: &str) -> (i64, String) {
        let user = self
            .state
            .accounts
            .register(username, PASSWORD, CredentialKind::RawPassword)
            .await
            .unwrap();
        let response = request(
            self.addr,
            "POST",
            "/oauth/token",
            &[],
            format!(
                "grant_type=password&client_id=5&client_secret=x&username={username}&password={PASSWORD}"
            )
            .as_bytes(),
            Some("application/x-www-form-urlencoded"),
        )
        .await;
        assert_eq!(response.status, 200, "{:?}", response.body);
        (
            user.id.get() as i64,
            response.json()["access_token"].as_str().unwrap().to_owned(),
        )
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let shutdown = std::mem::replace(&mut self.shutdown, tx);
        let _ = shutdown.send(());
        drop(rx);
        let _ = std::fs::remove_dir_all(&self.root);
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

async fn create_realtime_room(server: &TestServer, token: &str, password: Option<&str>) -> u64 {
    let password_field = password
        .map(|p| format!(r#","password":"{p}""#))
        .unwrap_or_default();
    let body = format!(
        r#"{{"name":"Events room","type":"head_to_head","category":"realtime"{password_field},"playlist":[{{"beatmap_id":{BEATMAP_ID},"ruleset_id":0,"beatmap_checksum":"{}"}}]}}"#,
        server.map_md5
    );
    let auth = format!("Bearer {token}");
    let created = request(
        server.addr,
        "POST",
        "/api/v2/rooms",
        &[("Authorization", &auth)],
        body.as_bytes(),
        Some("application/json"),
    )
    .await;
    assert_eq!(created.status, 200, "{:?}", created.body);
    created.json()["id"].as_u64().unwrap()
}

#[tokio::test]
async fn room_events_follow_lifecycle_order_and_pagination() {
    let server = TestServer::start().await;
    let (alice_id, alice) = server.register_and_login("alice").await;
    let (bob_id, bob) = server.register_and_login("bob").await;
    let room_id = create_realtime_room(&server, &alice, None).await;
    let bob_auth = format!("Bearer {bob}");

    // Bob joins through REST.
    let join = request(
        server.addr,
        "PUT",
        &format!("/api/v2/rooms/{room_id}/users/{bob_id}"),
        &[("Authorization", &bob_auth)],
        &[],
        None,
    )
    .await;
    assert_eq!(join.status, 200, "{:?}", join.body);

    // Host transfer, start, abort and complete through the shared
    // service (the same calls the hubs make).
    let multiplayer = server.state.multiplayer.as_ref().unwrap();
    let alice_uid = nagoya_domain::UserId::new(alice_id as i32).unwrap();
    let bob_uid = nagoya_domain::UserId::new(bob_id as i32).unwrap();
    let now = Timestamp::now();
    multiplayer
        .transfer_host(alice_uid, nagoya_domain::RoomId(room_id), bob_uid, now)
        .await
        .unwrap();
    multiplayer
        .start_match(bob_uid, nagoya_domain::RoomId(room_id), now)
        .await
        .unwrap();
    multiplayer
        .abort_match(bob_uid, nagoya_domain::RoomId(room_id), now)
        .await
        .unwrap();
    multiplayer
        .report_beatmap_available(alice_uid, nagoya_domain::RoomId(room_id), true, now)
        .await
        .unwrap();
    multiplayer
        .report_beatmap_available(bob_uid, nagoya_domain::RoomId(room_id), true, now)
        .await
        .unwrap();
    multiplayer
        .start_match(bob_uid, nagoya_domain::RoomId(room_id), now)
        .await
        .unwrap();
    multiplayer
        .begin_play(nagoya_domain::RoomId(room_id), now)
        .await
        .unwrap();
    multiplayer
        .player_finished(alice_uid, nagoya_domain::RoomId(room_id), now)
        .await
        .unwrap();
    multiplayer
        .player_finished(bob_uid, nagoya_domain::RoomId(room_id), now)
        .await
        .unwrap();

    let events = request(
        server.addr,
        "GET",
        &format!("/api/v2/rooms/{room_id}/events"),
        &[],
        &[],
        None,
    )
    .await;
    assert_eq!(events.status, 200, "{:?}", events.body);
    let body = events.json();
    let types: Vec<&str> = body["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["event_type"].as_str().unwrap())
        .collect();
    assert_eq!(
        types,
        vec![
            "room_created",
            "player_joined",
            "player_joined",
            "host_changed",
            "game_started",
            "game_aborted",
            "game_started",
            "game_completed",
        ]
    );
    let ids: Vec<u64> = body["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["id"].as_u64().unwrap())
        .collect();
    assert!(ids.windows(2).all(|w| w[0] < w[1]));
    assert_eq!(body["first_event_id"].as_u64(), Some(ids[0]));
    assert_eq!(body["last_event_id"].as_u64(), Some(*ids.last().unwrap()));
    assert_eq!(body["events"][0]["user_id"].as_i64(), Some(alice_id));
    assert_eq!(body["events"][3]["user_id"].as_i64(), Some(bob_id));
    assert_eq!(body["room"]["id"].as_u64(), Some(room_id));
    assert_eq!(body["room"]["type"].as_str(), Some("head_to_head"));
    let item = &body["playlist_items"][0];
    assert_eq!(item["beatmap_id"].as_u64(), Some(BEATMAP_ID));
    assert!(item["created_at"].as_str().is_some());
    assert_eq!(item["details"]["room_type"].as_str(), Some("head_to_head"));
    assert!(item["details"]["started_at"].as_str().is_some());
    assert_eq!(
        item["details"]["slots"][alice_id.to_string()].as_u64(),
        Some(0)
    );
    assert!(body["beatmaps"]
        .as_array()
        .unwrap()
        .iter()
        .any(|b| b["id"].as_u64() == Some(BEATMAP_ID)));
    assert!(body["beatmapsets"]
        .as_array()
        .unwrap()
        .iter()
        .any(|s| s["title"].as_str() == Some("Events Test")));
    let usernames: Vec<&str> = body["users"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| u["username"].as_str().unwrap())
        .collect();
    assert!(usernames.contains(&"alice"));
    assert!(usernames.contains(&"bob"));

    // Default (no after): last `limit` events, returned ascending.
    let tail = request(
        server.addr,
        "GET",
        &format!("/api/v2/rooms/{room_id}/events?limit=2"),
        &[],
        &[],
        None,
    )
    .await;
    let tail_json = tail.json();
    let tail_types: Vec<&str> = tail_json["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["event_type"].as_str().unwrap())
        .collect();
    assert_eq!(tail_types, vec!["game_started", "game_completed"]);

    // before: events below the bound, returned ascending.
    let before = request(
        server.addr,
        "GET",
        &format!("/api/v2/rooms/{room_id}/events?before={}", ids[2]),
        &[],
        &[],
        None,
    )
    .await;
    let before_ids: Vec<u64> = before.json()["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["id"].as_u64().unwrap())
        .collect();
    assert_eq!(before_ids, vec![ids[0], ids[1]]);

    // after takes precedence over before.
    let after = request(
        server.addr,
        "GET",
        &format!(
            "/api/v2/rooms/{room_id}/events?after={}&before={}",
            ids[3], ids[1]
        ),
        &[],
        &[],
        None,
    )
    .await;
    let after_ids: Vec<u64> = after.json()["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["id"].as_u64().unwrap())
        .collect();
    assert_eq!(after_ids, ids[4..].to_vec());

    // limit clamps to 101 maximum: requesting 1000 is accepted.
    let clamped = request(
        server.addr,
        "GET",
        &format!("/api/v2/rooms/{room_id}/events?limit=1000"),
        &[],
        &[],
        None,
    )
    .await;
    assert_eq!(clamped.status, 200);
}

#[tokio::test]
async fn room_events_visibility_validation_and_non_realtime() {
    let server = TestServer::start().await;
    let (alice_id, alice) = server.register_and_login("alice").await;
    let (_, bob) = server.register_and_login("bob").await;
    let alice_auth = format!("Bearer {alice}");
    let bob_auth = format!("Bearer {bob}");

    // Private realtime room: hidden from anonymous and non-participant
    // viewers, visible to the participant.
    let room_id = create_realtime_room(&server, &alice, Some("secret")).await;
    let anonymous = request(
        server.addr,
        "GET",
        &format!("/api/v2/rooms/{room_id}/events"),
        &[],
        &[],
        None,
    )
    .await;
    assert_eq!(anonymous.status, 404);
    let non_participant = request(
        server.addr,
        "GET",
        &format!("/api/v2/rooms/{room_id}/events"),
        &[("Authorization", &bob_auth)],
        &[],
        None,
    )
    .await;
    assert_eq!(non_participant.status, 404);
    let participant = request(
        server.addr,
        "GET",
        &format!("/api/v2/rooms/{room_id}/events"),
        &[("Authorization", &alice_auth)],
        &[],
        None,
    )
    .await;
    assert_eq!(participant.status, 200);
    assert_eq!(
        participant.json()["events"][0]["user_id"].as_i64(),
        Some(alice_id)
    );

    // Unknown room: 404.
    let unknown = request(
        server.addr,
        "GET",
        "/api/v2/rooms/424242/events",
        &[],
        &[],
        None,
    )
    .await;
    assert_eq!(unknown.status, 404);

    // Playlist rooms: 422 with the verified upstream message.
    let body = format!(
        r#"{{"name":"Playlist","type":"playlists","playlist":[{{"beatmap_id":{BEATMAP_ID},"ruleset_id":0,"beatmap_checksum":"{}"}}]}}"#,
        server.map_md5
    );
    let playlist = request(
        server.addr,
        "POST",
        "/api/v2/rooms",
        &[("Authorization", &bob_auth)],
        body.as_bytes(),
        Some("application/json"),
    )
    .await;
    assert_eq!(playlist.status, 200, "{:?}", playlist.body);
    let playlist_id = playlist.json()["id"].as_u64().unwrap();
    let rejected = request(
        server.addr,
        "GET",
        &format!("/api/v2/rooms/{playlist_id}/events"),
        &[],
        &[],
        None,
    )
    .await;
    assert_eq!(rejected.status, 422);
    assert_eq!(
        rejected.json()["error"].as_str(),
        Some("retrieving events is only supported for realtime rooms")
    );

    // Concurrent joins on the realtime room all persist with unique ids.
    let mut tokens = Vec::new();
    for i in 0..4 {
        let (_, token) = server.register_and_login(&format!("peer{i}")).await;
        tokens.push(token);
    }
    let mut requests = Vec::new();
    for (i, token) in tokens.iter().enumerate() {
        let username = format!("peer{i}");
        let stored = server
            .state
            .accounts
            .find_user_by_username(&username)
            .await
            .unwrap()
            .unwrap();
        let auth = format!("Bearer {token}");
        let addr = server.addr;
        let path = format!(
            "/api/v2/rooms/{room_id}/users/{}?password=secret",
            stored.id.get()
        );
        requests.push(async move {
            request(addr, "PUT", &path, &[("Authorization", &auth)], &[], None).await
        });
    }
    let results = tokio::join!(
        requests.remove(0),
        requests.remove(0),
        requests.remove(0),
        requests.remove(0)
    );
    for response in [results.0, results.1, results.2, results.3] {
        assert_eq!(response.status, 200, "{:?}", response.body);
    }
    let events = request(
        server.addr,
        "GET",
        &format!("/api/v2/rooms/{room_id}/events?after=0"),
        &[("Authorization", &alice_auth)],
        &[],
        None,
    )
    .await;
    let body = events.json();
    let ids: Vec<u64> = body["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["id"].as_u64().unwrap())
        .collect();
    let mut unique = ids.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), ids.len());
    let joined = body["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["event_type"].as_str() == Some("player_joined"))
        .count();
    assert_eq!(joined, 5, "creator + 4 concurrent joins");
}
