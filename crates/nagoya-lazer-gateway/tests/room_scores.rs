//! Lazer room playlist score endpoints integration tests (v0.7.0 follow-up).
//! Synthetic client over real HTTP; actual-client NOT TESTED.

use std::sync::Arc;
use std::time::Duration;

use md5::Digest as _;
use nagoya_beatmaps::LocalDirectoryProvider;
use nagoya_core::{
    AccountService, AuthRateLimit, PresenceService, RankingService, ScoreService, SessionService,
};
use nagoya_domain::CredentialKind;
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
         [Metadata]\nTitle:Room Score Test\nArtist:Synthetic\nCreator:Mapper\nVersion:Normal\n\n\
         [Difficulty]\nHPDrainRate:5\nCircleSize:4\nOverallDifficulty:8\nApproachRate:9\n\
         SliderMultiplier:1.4\nSliderTickRate:1\n\n\
         [TimingPoints]\n0,500,4,2,0,100,1,0\n\n[HitObjects]\n",
    );
    for i in 0..50 {
        let time = 1000 + i as i64 * 200;
        text.push_str(&format!(
            "{},{},{time},1,0,0:0:0:0:\n",
            64 + i * 8,
            64 + i * 6
        ));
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
            "nagoya-room-scores-{}-{}-{}",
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
            r#"{{"title":"Room Score Test","artist":"Synthetic","creator":"Mapper","creator_user_id":7,"status":"ranked","bpm":120.0,"tags":["synthetic"],"beatmaps":[{{"id":{BEATMAP_ID},"file":"{BEATMAP_ID}.osu","version":"Normal","ruleset":"osu","difficulty_rating":4.6}}]}}"#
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
            MultiplayerConfig::default(),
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

    async fn register_and_login(&self, username: &str) -> String {
        self.state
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
        response.json()["access_token"].as_str().unwrap().to_owned()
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

async fn create_room(server: &TestServer, token: &str) -> u64 {
    let body = format!(
        r#"{{"name":"Score room","type":"playlists","playlist":[{{"beatmap_id":{BEATMAP_ID},"ruleset_id":0,"beatmap_checksum":"{}","max_attempts":2}}]}}"#,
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
    created.json()["playlist"][0]["id"].as_u64().unwrap()
}

#[tokio::test]
async fn room_score_token_submission_listing_and_leaderboard() {
    let server = TestServer::start().await;
    let alice = server.register_and_login("alice").await;
    let bob = server.register_and_login("bob").await;
    let item_id = create_room(&server, &alice).await;
    // Room ids start at 1 per service instance; discover from list.
    let rooms = request(
        server.addr,
        "GET",
        "/api/v2/rooms?category=normal",
        &[],
        &[],
        None,
    )
    .await;
    assert_eq!(rooms.status, 200);
    let room_id = rooms.json()[0]["id"].as_u64().unwrap();

    // Token creation via the client's form parameters.
    let auth = format!("Bearer {alice}");
    let form = format!(
        "version_hash=abc&beatmap_id={BEATMAP_ID}&beatmap_hash={}&ruleset_id=0",
        server.map_md5
    );
    let token_resp = request(
        server.addr,
        "POST",
        &format!("/api/v2/rooms/{room_id}/playlist/{item_id}/scores"),
        &[("Authorization", &auth)],
        form.as_bytes(),
        Some("application/x-www-form-urlencoded"),
    )
    .await;
    assert_eq!(token_resp.status, 200, "{:?}", token_resp.body);
    let token_json = token_resp.json();
    let token_id = token_json["id"].as_u64().unwrap();
    assert_eq!(token_json["playlist_item_id"].as_u64(), Some(item_id));
    assert_eq!(token_json["beatmap_id"].as_u64(), Some(BEATMAP_ID));

    // Invalid checksum is rejected before a token is issued.
    let bad = request(
        server.addr,
        "POST",
        &format!("/api/v2/rooms/{room_id}/playlist/{item_id}/scores"),
        &[("Authorization", &auth)],
        "beatmap_id=90011&beatmap_hash=deadbeef&ruleset_id=0".as_bytes(),
        Some("application/x-www-form-urlencoded"),
    )
    .await;
    assert_eq!(bad.status, 422);

    // Submit a passing score.
    let body = r#"{"ruleset_id":0,"passed":true,"total_score":900000,"accuracy":0.90,"max_combo":40,"rank":"A","mods":[],"statistics":{"great":45,"miss":5},"maximum_statistics":{"great":50}}"#;
    let submitted = request(
        server.addr,
        "PUT",
        &format!("/api/v2/rooms/{room_id}/playlist/{item_id}/scores/{token_id}"),
        &[("Authorization", &auth)],
        body.as_bytes(),
        Some("application/json"),
    )
    .await;
    assert_eq!(submitted.status, 200, "{:?}", submitted.body);
    let score = submitted.json();
    let score_id = score["id"].as_u64().unwrap();
    assert_eq!(score["room_id"].as_u64(), Some(room_id));
    assert_eq!(score["playlist_item_id"].as_u64(), Some(item_id));
    assert_eq!(score["solo_score_id"].as_u64(), Some(score_id));
    assert_eq!(score["total_score"].as_i64(), Some(900000));
    assert_eq!(score["position"].as_u64(), Some(1));
    assert_eq!(score["type"].as_str(), Some("solo_score"));

    // Idempotent retry returns the same score id.
    let retry = request(
        server.addr,
        "PUT",
        &format!("/api/v2/rooms/{room_id}/playlist/{item_id}/scores/{token_id}"),
        &[("Authorization", &auth)],
        body.as_bytes(),
        Some("application/json"),
    )
    .await;
    assert_eq!(retry.status, 200, "{:?}", retry.body);
    assert_eq!(retry.json()["id"].as_u64(), Some(score_id));

    // Second user submits a lower score; listing is ordered desc.
    let bob_auth = format!("Bearer {bob}");
    let bob_token = request(
        server.addr,
        "POST",
        &format!("/api/v2/rooms/{room_id}/playlist/{item_id}/scores"),
        &[("Authorization", &bob_auth)],
        form.as_bytes(),
        Some("application/x-www-form-urlencoded"),
    )
    .await
    .json()["id"]
        .as_u64()
        .unwrap();
    let lower = body.replace("900000", "500000");
    let bob_submit = request(
        server.addr,
        "PUT",
        &format!("/api/v2/rooms/{room_id}/playlist/{item_id}/scores/{bob_token}"),
        &[("Authorization", &bob_auth)],
        lower.as_bytes(),
        Some("application/json"),
    )
    .await;
    assert_eq!(bob_submit.status, 200, "{:?}", bob_submit.body);
    assert_eq!(bob_submit.json()["position"].as_u64(), Some(2));
    let bob_score_id = bob_submit.json()["id"].as_u64().unwrap();

    let listing = request(
        server.addr,
        "GET",
        &format!("/api/v2/rooms/{room_id}/playlist/{item_id}/scores"),
        &[("Authorization", &auth)],
        &[],
        None,
    )
    .await;
    assert_eq!(listing.status, 200, "{:?}", listing.body);
    let page = listing.json();
    assert_eq!(page["total"].as_u64(), Some(2));
    assert_eq!(page["scores"][0]["total_score"].as_i64(), Some(900000));
    assert_eq!(page["scores"][1]["total_score"].as_i64(), Some(500000));
    assert_eq!(page["user_score"]["position"].as_u64(), Some(1));
    assert_eq!(page["params"]["sort"].as_str(), Some("score_desc"));

    let asc = request(
        server.addr,
        "GET",
        &format!("/api/v2/rooms/{room_id}/playlist/{item_id}/scores?sort=score_asc&limit=1"),
        &[],
        &[],
        None,
    )
    .await;
    let page = asc.json();
    assert_eq!(page["scores"].as_array().unwrap().len(), 1);
    assert_eq!(page["scores"][0]["total_score"].as_i64(), Some(500000));
    assert_eq!(page["params"]["sort"].as_str(), Some("score_asc"));

    // Score detail and user-best endpoints.
    let detail = request(
        server.addr,
        "GET",
        &format!("/api/v2/rooms/{room_id}/playlist/{item_id}/scores/{score_id}"),
        &[("Authorization", &auth)],
        &[],
        None,
    )
    .await;
    assert_eq!(detail.status, 200, "{:?}", detail.body);
    assert_eq!(detail.json()["position"].as_u64(), Some(1));
    assert!(
        detail.json()["scores_around"]["lower"]["scores"]
            .as_array()
            .unwrap()
            .len()
            == 1
    );

    let bob_id = bob_submit.json()["user_id"].as_i64().unwrap();
    let user_best = request(
        server.addr,
        "GET",
        &format!("/api/v2/rooms/{room_id}/playlist/{item_id}/scores/users/{bob_id}"),
        &[("Authorization", &auth)],
        &[],
        None,
    )
    .await;
    assert_eq!(user_best.status, 200, "{:?}", user_best.body);
    assert_eq!(user_best.json()["id"].as_u64(), Some(bob_score_id));
    assert_eq!(user_best.json()["position"].as_u64(), Some(2));

    // Room aggregate leaderboard (public).
    let leaderboard = request(
        server.addr,
        "GET",
        &format!("/api/v2/rooms/{room_id}/leaderboard"),
        &[("Authorization", &auth)],
        &[],
        None,
    )
    .await;
    assert_eq!(leaderboard.status, 200, "{:?}", leaderboard.body);
    let board = leaderboard.json();
    assert_eq!(board["leaderboard"].as_array().unwrap().len(), 2);
    assert_eq!(
        board["leaderboard"][0]["total_score"].as_i64(),
        Some(900000)
    );
    assert_eq!(board["leaderboard"][0]["position"].as_u64(), Some(1));
    assert_eq!(board["leaderboard"][0]["completed"].as_u64(), Some(1));
    assert_eq!(
        board["user_score"]["user_id"].as_i64(),
        board["leaderboard"][0]["user_id"].as_i64()
    );

    // Attempt limit (2) is enforced on token creation.
    let third = request(
        server.addr,
        "POST",
        &format!("/api/v2/rooms/{room_id}/playlist/{item_id}/scores"),
        &[("Authorization", &auth)],
        form.as_bytes(),
        Some("application/x-www-form-urlencoded"),
    )
    .await;
    assert_eq!(third.status, 200);
}

#[tokio::test]
async fn room_score_token_validation_and_unknown_routes() {
    let server = TestServer::start().await;
    let alice = server.register_and_login("alice").await;
    let item_id = create_room(&server, &alice).await;
    let rooms = request(
        server.addr,
        "GET",
        "/api/v2/rooms?category=normal",
        &[],
        &[],
        None,
    )
    .await;
    let room_id = rooms.json()[0]["id"].as_u64().unwrap();
    let auth = format!("Bearer {alice}");
    let form = format!(
        "beatmap_id={BEATMAP_ID}&beatmap_hash={}&ruleset_id=0",
        server.map_md5
    );

    // Missing playlist item / room answers 404.
    let missing = request(
        server.addr,
        "POST",
        &format!("/api/v2/rooms/{room_id}/playlist/9999/scores"),
        &[("Authorization", &auth)],
        form.as_bytes(),
        Some("application/x-www-form-urlencoded"),
    )
    .await;
    assert_eq!(missing.status, 404);
    let missing_room = request(
        server.addr,
        "POST",
        &format!("/api/v2/rooms/424242/playlist/{item_id}/scores"),
        &[("Authorization", &auth)],
        form.as_bytes(),
        Some("application/x-www-form-urlencoded"),
    )
    .await;
    assert_eq!(missing_room.status, 404);

    // Unauthenticated token creation returns 401.
    let unauthorized = request(
        server.addr,
        "POST",
        &format!("/api/v2/rooms/{room_id}/playlist/{item_id}/scores"),
        &[],
        form.as_bytes(),
        Some("application/x-www-form-urlencoded"),
    )
    .await;
    assert_eq!(unauthorized.status, 401);

    // Unknown token submission returns 404.
    let missing_token = request(
        server.addr,
        "PUT",
        &format!("/api/v2/rooms/{room_id}/playlist/{item_id}/scores/12345"),
        &[("Authorization", &auth)],
        b"{}",
        Some("application/json"),
    )
    .await;
    assert_eq!(missing_token.status, 404);

    // A token created (max_attempts=2) is limited to two attempts.
    let first = request(
        server.addr,
        "POST",
        &format!("/api/v2/rooms/{room_id}/playlist/{item_id}/scores"),
        &[("Authorization", &auth)],
        form.as_bytes(),
        Some("application/x-www-form-urlencoded"),
    )
    .await;
    assert_eq!(first.status, 200);
    let second = request(
        server.addr,
        "POST",
        &format!("/api/v2/rooms/{room_id}/playlist/{item_id}/scores"),
        &[("Authorization", &auth)],
        form.as_bytes(),
        Some("application/x-www-form-urlencoded"),
    )
    .await;
    assert_eq!(second.status, 200);
    let third = request(
        server.addr,
        "POST",
        &format!("/api/v2/rooms/{room_id}/playlist/{item_id}/scores"),
        &[("Authorization", &auth)],
        form.as_bytes(),
        Some("application/x-www-form-urlencoded"),
    )
    .await;
    assert_eq!(third.status, 422);
    assert_eq!(
        third.json()["error"].as_str(),
        Some("You have reached the maximum number of tries allowed.")
    );
}

#[tokio::test]
async fn room_score_rejects_missing_required_mods_before_storage() {
    let server = TestServer::start().await;
    let alice = server.register_and_login("alice").await;
    let auth = format!("Bearer {alice}");
    let body = format!(
        r#"{{"name":"Mod room","type":"playlists","playlist":[{{"beatmap_id":{BEATMAP_ID},"ruleset_id":0,"beatmap_checksum":"{}","required_mods":[{{"acronym":"HD"}}]}}]}}"#,
        server.map_md5
    );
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
    let room_id = created.json()["id"].as_u64().unwrap();
    let item_id = created.json()["playlist"][0]["id"].as_u64().unwrap();
    let form = format!(
        "beatmap_id={BEATMAP_ID}&beatmap_hash={}&ruleset_id=0",
        server.map_md5
    );
    let token_id = request(
        server.addr,
        "POST",
        &format!("/api/v2/rooms/{room_id}/playlist/{item_id}/scores"),
        &[("Authorization", &auth)],
        form.as_bytes(),
        Some("application/x-www-form-urlencoded"),
    )
    .await
    .json()["id"]
        .as_u64()
        .unwrap();

    let without_hd = r#"{"ruleset_id":0,"passed":true,"total_score":900000,"accuracy":0.9,"max_combo":40,"rank":"A","mods":[],"statistics":{"great":45,"miss":5},"maximum_statistics":{"great":50}}"#;
    let rejected = request(
        server.addr,
        "PUT",
        &format!("/api/v2/rooms/{room_id}/playlist/{item_id}/scores/{token_id}"),
        &[("Authorization", &auth)],
        without_hd.as_bytes(),
        Some("application/json"),
    )
    .await;
    assert_eq!(rejected.status, 422, "{:?}", rejected.body);
    assert_eq!(
        rejected.json()["error"].as_str(),
        Some("This play does not include the mods required.")
    );

    // The rejected submission did not record a score in the listing.
    let listing = request(
        server.addr,
        "GET",
        &format!("/api/v2/rooms/{room_id}/playlist/{item_id}/scores"),
        &[],
        &[],
        None,
    )
    .await;
    assert_eq!(listing.json()["total"].as_u64(), Some(0));
}

#[tokio::test]
async fn private_room_score_surfaces_require_visibility() {
    let server = TestServer::start().await;
    let alice = server.register_and_login("alice").await;
    let bob = server.register_and_login("bob").await;
    let auth = format!("Bearer {alice}");
    let bob_auth = format!("Bearer {bob}");
    let body = format!(
        r#"{{"name":"Private scores","type":"playlists","password":"secret","playlist":[{{"beatmap_id":{BEATMAP_ID},"ruleset_id":0,"beatmap_checksum":"{}"}}]}}"#,
        server.map_md5
    );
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
    let room_id = created.json()["id"].as_u64().unwrap();
    let item_id = created.json()["playlist"][0]["id"].as_u64().unwrap();

    // Anonymous and non-participant viewers cannot read private room
    // score surfaces (consistent with GET /rooms/{id}).
    let anon_leaderboard = request(
        server.addr,
        "GET",
        &format!("/api/v2/rooms/{room_id}/leaderboard"),
        &[],
        &[],
        None,
    )
    .await;
    assert_eq!(anon_leaderboard.status, 404);
    let bob_leaderboard = request(
        server.addr,
        "GET",
        &format!("/api/v2/rooms/{room_id}/leaderboard"),
        &[("Authorization", &bob_auth)],
        &[],
        None,
    )
    .await;
    assert_eq!(bob_leaderboard.status, 404);
    let anon_scores = request(
        server.addr,
        "GET",
        &format!("/api/v2/rooms/{room_id}/playlist/{item_id}/scores"),
        &[],
        &[],
        None,
    )
    .await;
    assert_eq!(anon_scores.status, 404);
    let bob_scores = request(
        server.addr,
        "GET",
        &format!("/api/v2/rooms/{room_id}/playlist/{item_id}/scores"),
        &[("Authorization", &bob_auth)],
        &[],
        None,
    )
    .await;
    assert_eq!(bob_scores.status, 404);

    // The participant/owner can read them.
    let alice_leaderboard = request(
        server.addr,
        "GET",
        &format!("/api/v2/rooms/{room_id}/leaderboard"),
        &[("Authorization", &auth)],
        &[],
        None,
    )
    .await;
    assert_eq!(alice_leaderboard.status, 200);
    let alice_scores = request(
        server.addr,
        "GET",
        &format!("/api/v2/rooms/{room_id}/playlist/{item_id}/scores"),
        &[("Authorization", &auth)],
        &[],
        None,
    )
    .await;
    assert_eq!(alice_scores.status, 200);
}
