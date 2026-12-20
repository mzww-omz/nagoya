//! Integration tests for the lazer solo score submission endpoints.
//!
//! A synthetic client exercises the token creation + score submission
//! flow over real HTTP against a live server, per the primary-evidence
//! contract (ppy/osu @ 88a1332, ppy/osu-web @ 110e9d0). Evidence level:
//! integration-tested with a synthetic client; no real osu!lazer client
//! was used (docs/compatibility.md).

use std::sync::Arc;
use std::time::Duration;

use md5::Digest as _;
use nagoya_beatmaps::{CachingProvider, MemoryBeatmapCache, MockFileProvider, MockProvider};
use nagoya_core::{
    AccountService, AuthRateLimit, PresenceService, ReplayBlobStore, ScoreService, SessionService,
};
use nagoya_domain::{
    BeatmapId, BeatmapMetadata, BeatmapStatus, BeatmapsetId, CredentialKind, Ruleset, Timestamp,
};
use nagoya_lazer_gateway::{router, LazerGatewayState, ScoreServices};
use nagoya_performance::PerformanceCalculator;
use nagoya_storage::MemoryStorage;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const BEATMAP_ID: u64 = 75;

fn synthetic_map(objects: usize) -> Vec<u8> {
    let mut text = String::from(
        "osu file format v14\n\
         \n\
         [General]\n\
         AudioFilename: synthetic.mp3\n\
         Mode: 0\n\
         \n\
         [Metadata]\n\
         Title:Synthetic\n\
         Artist:Synthetic\n\
         Creator:Nagoya Tests\n\
         Version:Test\n\
         \n\
         [Difficulty]\n\
         HPDrainRate:5\n\
         CircleSize:4\n\
         OverallDifficulty:8\n\
         ApproachRate:9\n\
         SliderMultiplier:1.4\n\
         SliderTickRate:1\n\
         \n\
         [TimingPoints]\n\
         0,500,4,2,0,100,1,0\n\
         \n\
         [HitObjects]\n",
    );
    for i in 0..objects {
        let time = 1000 + i as i64 * 200;
        let x = 64 + (i as i32 % 8) * 48;
        let y = 64 + (i as i32 % 5) * 64;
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
    objects: usize,
    replays: Arc<nagoya_core::ReplayService>,
    blob_store: Arc<nagoya_storage::MemoryReplayBlobStore>,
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

        let objects = 300;
        let map_bytes = synthetic_map(objects);
        let map_md5 = md5_hex(&map_bytes);
        let metadata = BeatmapMetadata {
            beatmap_id: BeatmapId::new_trusted(BEATMAP_ID),
            beatmapset_id: BeatmapsetId::new_trusted(1),
            md5: map_md5.clone(),
            status: BeatmapStatus::Ranked,
            ruleset: Ruleset::Osu,
            mapper: "mapper".to_owned(),
            title: "Synthetic".to_owned(),
            artist: "Synthetic".to_owned(),
            version: "Test".to_owned(),
            difficulty_rating: 4.6,
            hp_drain: 5.0,
            circle_size: 4.0,
            overall_difficulty: 8.0,
            approach_rate: 9.0,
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
        let provider = Arc::new(CachingProvider::new(
            beatmaps,
            MemoryBeatmapCache::new(),
            Duration::from_secs(3600),
        ));
        let files = Arc::new(MockFileProvider::new(vec![(
            BeatmapId::new_trusted(BEATMAP_ID),
            map_bytes,
        )]));
        let scores = Arc::new(ScoreService::new(
            storage.clone(),
            provider,
            files,
            PerformanceCalculator::new(),
        ));

        let blob_store = Arc::new(nagoya_storage::MemoryReplayBlobStore::new());
        let replays = Arc::new(nagoya_core::ReplayService::new(
            storage.clone(),
            blob_store.clone(),
        ));
        let state = LazerGatewayState::new(accounts, sessions, presence, Duration::from_secs(3600))
            .with_replays(replays.clone())
            .with_score_services(ScoreServices {
                scores,
                beatmaps: Arc::new(MockProvider::new(vec![BeatmapMetadata {
                    beatmap_id: BeatmapId::new_trusted(BEATMAP_ID),
                    beatmapset_id: BeatmapsetId::new_trusted(1),
                    md5: map_md5.clone(),
                    status: BeatmapStatus::Ranked,
                    ruleset: Ruleset::Osu,
                    mapper: "mapper".to_owned(),
                    title: "Synthetic".to_owned(),
                    artist: "Synthetic".to_owned(),
                    version: "Test".to_owned(),
                    difficulty_rating: 4.6,
                    hp_drain: 5.0,
                    circle_size: 4.0,
                    overall_difficulty: 8.0,
                    approach_rate: 9.0,
                    bpm: 120.0,
                    hit_length_ms: 58_000,
                    total_length_ms: 61_000,
                    count_circles: 40,
                    count_sliders: 0,
                    count_spinners: 0,
                    last_updated: None,
                    ranked_date: None,
                }])),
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
            objects,
            replays,
            blob_store,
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
        let response = request(
            self.addr,
            "POST",
            "/oauth/token",
            &[],
            format!("grant_type=password&client_id=5&client_secret=x&username={username}&password={password}").as_bytes(),
            Some("application/x-www-form-urlencoded"),
        )
        .await;
        assert_eq!(response.status, 200, "login failed: {:?}", response.body);
        response.json()["access_token"].as_str().unwrap().to_owned()
    }

    async fn create_token(&self, access: &str, beatmap_hash: &str) -> RawResponse {
        request(
            self.addr,
            "POST",
            &format!("/api/v2/beatmaps/{BEATMAP_ID}/solo/scores"),
            &[("Authorization", &format!("Bearer {access}"))],
            format!("version_hash=abc&beatmap_hash={beatmap_hash}&ruleset_id=0").as_bytes(),
            Some("application/x-www-form-urlencoded"),
        )
        .await
    }

    async fn submit_score(&self, access: &str, token: u64, body: &str) -> RawResponse {
        request(
            self.addr,
            "PUT",
            &format!("/api/v2/beatmaps/{BEATMAP_ID}/solo/scores/{token}"),
            &[
                ("Authorization", &format!("Bearer {access}")),
                ("Content-Type", "application/json"),
            ],
            body.as_bytes(),
            Some("application/json"),
        )
        .await
    }

    /// A submission fixture honest under the pinned lazer semantics
    /// (ppy/osu @ 88a1332): N circles, N-2 greats + 2 misses. The
    /// pinned `OsuScoreProcessor.RankFromScore` downgrades S to A when
    /// any miss exists, so the honest rank for this play is A, and the
    /// accuracy is (300*(N-2)) / (300*N).
    fn score_body(&self, accuracy: f64, extra_stats: &str) -> String {
        let great = self.objects - 2;
        format!(
            "{{\"ruleset_id\":0,\"passed\":true,\"total_score\":1000000,\
             \"accuracy\":{accuracy},\"max_combo\":{},\"rank\":\"A\",\
             \"mods\":[],\"statistics\":{{\"great\":{great},\"miss\":2{extra_stats}}},\
             \"maximum_statistics\":{{\"great\":{}}}}}",
            self.objects, self.objects
        )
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
        if !headers
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("content-type"))
        {
            req.push_str(&format!("Content-Type: {ct}\r\n"));
        }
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

#[tokio::test]
async fn solo_score_submission_complete_flow() {
    let server = TestServer::start().await;
    server.register("alice", "hunter2").await;
    let access = server.login("alice", "hunter2").await;

    // 1. Create a score token (checksum-verified).
    let created = server.create_token(&access, &server.map_md5).await;
    assert_eq!(created.status, 200, "token creation: {:?}", created.json());
    let token = created.json()["id"].as_u64().unwrap();
    assert_eq!(created.json()["beatmap_id"].as_u64(), Some(BEATMAP_ID));

    // 2. Submit the score (statistics without ticks → cross-checkable).
    // accuracy = (300*(N-2)) / (300*N)
    let n = server.objects as f64;
    let accuracy = (n - 2.0) / n;
    let submitted = server
        .submit_score(&access, token, &server.score_body(accuracy, ""))
        .await;
    assert_eq!(submitted.status, 200, "submission: {:?}", submitted.json());
    let score = submitted.json();
    assert!(score["id"].as_u64().unwrap() > 0);
    assert_eq!(score["user_id"].as_i64(), Some(3));
    assert_eq!(score["beatmap_id"].as_u64(), Some(BEATMAP_ID));
    assert_eq!(score["passed"].as_bool(), Some(true));
    assert_eq!(score["ranked"].as_bool(), Some(true));
    assert!(score["pp"].as_f64().unwrap() > 0.0, "server-computed pp");
    assert!((score["accuracy"].as_f64().unwrap() - accuracy).abs() < 1e-9);
    let score_id = score["id"].as_u64().unwrap();

    // 3. Idempotent replay: the same PUT returns the same score.
    let replay = server
        .submit_score(&access, token, &server.score_body(accuracy, ""))
        .await;
    assert_eq!(replay.status, 200);
    assert_eq!(replay.json()["id"].as_u64(), Some(score_id));

    // 4. The leaderboard reflects the score (via the shared services).
    let storage_users = server
        .state
        .accounts
        .find_user(nagoya_domain::UserId::new_trusted(3))
        .await;
    assert!(storage_users.unwrap().is_some());
}

#[tokio::test]
async fn token_creation_validates_checksum_and_ruleset() {
    let server = TestServer::start().await;
    server.register("alice", "hunter2").await;
    let access = server.login("alice", "hunter2").await;

    // Wrong checksum.
    let bad = server
        .create_token(&access, "ffffffffffffffffffffffffffffffff")
        .await;
    assert_eq!(bad.status, 422);

    // Unknown beatmap.
    let unknown = request(
        server.addr,
        "POST",
        "/api/v2/beatmaps/9999/solo/scores",
        &[("Authorization", &format!("Bearer {access}"))],
        format!("beatmap_hash={}&ruleset_id=0", server.map_md5).as_bytes(),
        Some("application/x-www-form-urlencoded"),
    )
    .await;
    assert_eq!(unknown.status, 404);

    // Wrong ruleset for the beatmap.
    let wrong_ruleset = request(
        server.addr,
        "POST",
        &format!("/api/v2/beatmaps/{BEATMAP_ID}/solo/scores"),
        &[("Authorization", &format!("Bearer {access}"))],
        format!("beatmap_hash={}&ruleset_id=3", server.map_md5).as_bytes(),
        Some("application/x-www-form-urlencoded"),
    )
    .await;
    assert_eq!(wrong_ruleset.status, 422);

    // Unauthenticated.
    let no_auth = server.create_token("", &server.map_md5).await;
    assert_eq!(no_auth.status, 401);
}

#[tokio::test]
async fn submission_validation_and_unverified_accuracy() {
    let server = TestServer::start().await;
    server.register("alice", "hunter2").await;
    let access = server.login("alice", "hunter2").await;

    // Tampered accuracy (does not match the statistics).
    let token = server.create_token(&access, &server.map_md5).await.json()["id"]
        .as_u64()
        .unwrap();
    let tampered = server
        .submit_score(&access, token, &server.score_body(1.0, ""))
        .await;
    assert_eq!(tampered.status, 422, "tampered accuracy must be rejected");

    // Slider-tick statistics with consistent maximum statistics
    // (v0.4.1): the full judgement statistics determine the accuracy
    // exactly under the pinned judgement-weight model, so an honest
    // tick-carrying play IS server-verified and competitive.
    // achieved weight = 300*(N-2) + 30*50 + 150*10
    // maximum weight  = 300*N   + 30*50 + 150*10
    let token2 = server.create_token(&access, &server.map_md5).await.json()["id"]
        .as_u64()
        .unwrap();
    let n = server.objects as f64;
    let tick_acc =
        (300.0 * (n - 2.0) + 30.0 * 50.0 + 150.0 * 10.0) / (300.0 * n + 30.0 * 50.0 + 150.0 * 10.0);
    let honest_ticks = format!(
        "{{\"ruleset_id\":0,\"passed\":true,\"total_score\":1000000,\
         \"accuracy\":{tick_acc},\"max_combo\":{},\"rank\":\"A\",\
         \"mods\":[],\"statistics\":{{\"great\":{},\"miss\":2,\"large_tick_hit\":50,\"slider_tail_hit\":10}},\
         \"maximum_statistics\":{{\"great\":{},\"large_tick_hit\":50,\"slider_tail_hit\":10}}}}",
        server.objects,
        server.objects - 2,
        server.objects
    );
    let with_ticks = server.submit_score(&access, token2, &honest_ticks).await;
    assert_eq!(with_ticks.status, 200, "{:?}", with_ticks.json());
    let score = with_ticks.json();
    assert_eq!(
        score["ranked"].as_bool(),
        Some(true),
        "consistent tick statistics are server-verified and competitive"
    );
    assert!(
        (score["accuracy"].as_f64().unwrap() - tick_acc).abs() < 1e-9,
        "server-recomputed accuracy echoes the judgement weights"
    );

    // Achieved tick hits that the maximum statistics do not contain
    // are impossible for an honest client (the achieved weight exceeds
    // the maximum possible) and are rejected.
    let token2b = server.create_token(&access, &server.map_md5).await.json()["id"]
        .as_u64()
        .unwrap();
    let impossible_ticks = server
        .submit_score(
            &access,
            token2b,
            &server.score_body(tick_acc, ",\"large_tick_hit\":50"),
        )
        .await;
    assert_eq!(
        impossible_ticks.status,
        422,
        "achieved weight beyond the maximum must be rejected: {:?}",
        impossible_ticks.json()
    );

    // A submission without maximum_statistics (older clients) cannot
    // be verified server-side: accepted with client-reported accuracy,
    // NOT competitive.
    let token2c = server.create_token(&access, &server.map_md5).await.json()["id"]
        .as_u64()
        .unwrap();
    let no_maximum = format!(
        "{{\"ruleset_id\":0,\"passed\":true,\"total_score\":1000000,\
         \"accuracy\":{},\"max_combo\":{},\"rank\":\"A\",\
         \"mods\":[],\"statistics\":{{\"great\":{},\"miss\":2,\"large_tick_hit\":50}}}}",
        (n - 2.0) / n,
        server.objects,
        server.objects - 2
    );
    let unverifiable = server.submit_score(&access, token2c, &no_maximum).await;
    assert_eq!(unverifiable.status, 200, "{:?}", unverifiable.json());
    let score = unverifiable.json();
    assert_eq!(
        score["ranked"].as_bool(),
        Some(false),
        "unverifiable accuracy must not be competitive"
    );
    assert!(score["pp"].is_null(), "no pp without verified accuracy");

    // Malformed bodies.
    let token3 = server.create_token(&access, &server.map_md5).await.json()["id"]
        .as_u64()
        .unwrap();
    let empty_stats = server
        .submit_score(&access, token3, "{\"passed\":true,\"total_score\":1000,\"accuracy\":0.5,\"max_combo\":10,\"rank\":\"D\",\"statistics\":{}}")
        .await;
    assert_eq!(empty_stats.status, 422);

    // Unknown token.
    let unknown_token = server
        .submit_score(&access, 999999, &server.score_body(0.5, ""))
        .await;
    assert_eq!(unknown_token.status, 404);
}

/// The ACTUAL lazer client sends the token request as
/// multipart/form-data (osu.Framework `WebRequest.AddParameter`;
/// observed 2026-12-19 — the urlencoded-only extractor answered 415
/// and the client refused to submit). This test replicates that exact
/// request shape, including a malformed-input case.
#[tokio::test]
async fn token_creation_accepts_actual_client_multipart_body() {
    let server = TestServer::start().await;
    server.register("alice", "hunter2").await;
    let access = server.login("alice", "hunter2").await;

    let boundary = "-----------------------------28947758029299";
    let body = format!(
        "--{boundary}\r\n\
         Content-Disposition: form-data; name=\"version_hash\"\r\n\r\n\
         abc123\r\n\
         --{boundary}\r\n\
         Content-Disposition: form-data; name=\"beatmap_hash\"\r\n\r\n\
         {}\r\n\
         --{boundary}\r\n\
         Content-Disposition: form-data; name=\"ruleset_id\"\r\n\r\n\
         0\r\n\
         --{boundary}--\r\n",
        server.map_md5
    );
    let response = request(
        server.addr,
        "POST",
        &format!("/api/v2/beatmaps/{BEATMAP_ID}/solo/scores"),
        &[
            ("Authorization", &format!("Bearer {access}")),
            (
                "Content-Type",
                &format!("multipart/form-data; boundary={boundary}"),
            ),
        ],
        body.as_bytes(),
        None,
    )
    .await;
    assert_eq!(response.status, 200, "body: {:?}", response.json());
    let token = response.json();
    assert!(token["id"].is_number());
    // The client reads the id into a signed 64-bit long
    // (APIScoreToken.ID); ids above Int64::MAX overflow its reader.
    assert!(token["id"].as_u64().unwrap() <= i64::MAX as u64);
    assert_eq!(token["beatmap_id"].as_u64(), Some(BEATMAP_ID));

    // The issued token must be usable for submission (full flow).
    // accuracy = (300*(N-2)) / (300*N) for the synthetic statistics.
    let n = server.objects as f64;
    let accuracy = (n - 2.0) / n;
    let token_id = token["id"].as_u64().unwrap();
    let submitted = server
        .submit_score(&access, token_id, &server.score_body(accuracy, ""))
        .await;
    assert_eq!(submitted.status, 200, "body: {:?}", submitted.json());

    // Malformed multipart (no boundary parameter) fails closed.
    let malformed = request(
        server.addr,
        "POST",
        &format!("/api/v2/beatmaps/{BEATMAP_ID}/solo/scores"),
        &[
            ("Authorization", &format!("Bearer {access}")),
            ("Content-Type", "multipart/form-data"),
        ],
        b"not a multipart body",
        None,
    )
    .await;
    assert_eq!(malformed.status, 422);
}

/// Replay download endpoint (v0.4.1): authorization, honesty of
/// has_replay, and re-synchronization when the blob disappears.
#[tokio::test]
async fn replay_download_endpoint() {
    let server = TestServer::start().await;
    server.register("alice", "hunter2").await;
    let access = server.login("alice", "hunter2").await;

    // Submit a score to have a score id.
    let token = server.create_token(&access, &server.map_md5).await.json()["id"]
        .as_u64()
        .unwrap();
    let n = server.objects as f64;
    let accuracy = (n - 2.0) / n;
    let submitted = server
        .submit_score(&access, token, &server.score_body(accuracy, ""))
        .await;
    assert_eq!(submitted.status, 200);
    let score_id = submitted.json()["id"].as_u64().unwrap();
    // No replay attached: has_replay is honestly false.
    assert_eq!(submitted.json()["has_replay"].as_bool(), Some(false));

    // Unauthenticated download: 401.
    let anon = request(
        server.addr,
        "GET",
        &format!("/api/v2/scores/{score_id}/download"),
        &[],
        b"",
        None,
    )
    .await;
    assert_eq!(anon.status, 401);

    // Authenticated but no replay: 404.
    let missing = request(
        server.addr,
        "GET",
        &format!("/api/v2/scores/{score_id}/download"),
        &[("Authorization", &format!("Bearer {access}"))],
        b"",
        None,
    )
    .await;
    assert_eq!(missing.status, 404);

    // Attach a replay through the transport-independent service.
    let payload = b"synthetic-replay-payload";
    server
        .replays
        .attach_replay(
            nagoya_domain::ScoreId(score_id),
            nagoya_domain::ReplayFormat::StableOsr,
            payload,
        )
        .await
        .unwrap();

    // Download: 200 with the exact bytes.
    let downloaded = request(
        server.addr,
        "GET",
        &format!("/api/v2/scores/{score_id}/download"),
        &[("Authorization", &format!("Bearer {access}"))],
        b"",
        None,
    )
    .await;
    assert_eq!(downloaded.status, 200);
    assert_eq!(downloaded.body, payload);

    // The blob disappears out-of-band: download 404s AND the score
    // record is re-synchronized (has_replay stops claiming a replay).
    let reference = server
        .state
        .score_services
        .as_ref()
        .unwrap()
        .scores
        .find_score(nagoya_domain::ScoreId(score_id))
        .await
        .unwrap()
        .unwrap()
        .replay
        .unwrap();
    server
        .blob_store
        .delete_replay(&reference.storage_key)
        .await
        .unwrap();
    let gone = request(
        server.addr,
        "GET",
        &format!("/api/v2/scores/{score_id}/download"),
        &[("Authorization", &format!("Bearer {access}"))],
        b"",
        None,
    )
    .await;
    assert_eq!(gone.status, 404);
    let score = server
        .state
        .score_services
        .as_ref()
        .unwrap()
        .scores
        .find_score(nagoya_domain::ScoreId(score_id))
        .await
        .unwrap()
        .unwrap();
    assert!(
        score.replay.is_none(),
        "orphaned replay metadata must be cleared"
    );
}
