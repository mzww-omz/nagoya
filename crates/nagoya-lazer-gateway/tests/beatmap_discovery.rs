//! Integration tests for the lazer beatmap discovery and leaderboard
//! endpoints (v0.4.0).
//!
//! A synthetic client exercises search, set details, archive download
//! and the leaderboard (including the personal-best `user_score`)
//! over real HTTP against a live server backed by the local content
//! provider, per the primary-evidence contracts (ppy/osu @ `88a1332`,
//! ppy/osu-web @ `110e9d0`). Evidence level: integration-tested with
//! a synthetic client; actual-client verification lives in
//! docs/verification/actual-client-report.md.

use std::sync::Arc;
use std::time::Duration;

use nagoya_beatmaps::LocalDirectoryProvider;
use nagoya_core::{
    AccountService, AuthRateLimit, PresenceService, RankingService, ScoreService, SessionService,
};
use nagoya_domain::CredentialKind;
use nagoya_lazer_gateway::{router, LazerGatewayState, ScoreServices};
use nagoya_performance::PerformanceCalculator;
use nagoya_storage::MemoryStorage;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const SET_ID: u64 = 9001;
const BEATMAP_ID: u64 = 90011;

fn synthetic_map(objects: usize) -> Vec<u8> {
    let mut text = String::from(
        "osu file format v14\n\
         \n\
         [General]\n\
         AudioFilename: audio.wav\n\
         Mode: 0\n\
         \n\
         [Metadata]\n\
         Title:Discovery Test\n\
         Artist:Synthetic\n\
         Creator:Mapper\n\
         Version:Normal\n\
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

use md5::Digest as _;

static NEXT_TEST_DIR: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

struct TestServer {
    addr: std::net::SocketAddr,
    state: Arc<LazerGatewayState>,
    map_md5: String,
    objects: usize,
    root: std::path::PathBuf,
    shutdown: tokio::sync::oneshot::Sender<()>,
}

impl TestServer {
    async fn start() -> Self {
        let root = std::env::temp_dir().join(format!(
            "nagoya-discovery-test-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT_TEST_DIR.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let set_dir = root.join(SET_ID.to_string());
        std::fs::create_dir_all(&set_dir).unwrap();

        let objects = 300;
        let map_bytes = synthetic_map(objects);
        let map_md5 = md5_hex(&map_bytes);
        std::fs::write(set_dir.join(format!("{BEATMAP_ID}.osu")), &map_bytes).unwrap();
        std::fs::write(set_dir.join("audio.wav"), b"RIFF....WAVEfmt ").unwrap();
        let set_json = format!(
            r#"{{"title":"Discovery Test","artist":"Synthetic","creator":"Mapper","creator_user_id":7,"status":"ranked","submitted_date":"2026-12-01T00:00:00Z","ranked_date":"2026-12-05T00:00:00Z","featured_artist":true,"bpm":120.0,"tags":["synthetic"],"beatmaps":[{{"id":{BEATMAP_ID},"file":"{BEATMAP_ID}.osu","version":"Normal","ruleset":"osu","difficulty_rating":4.6}}]}}"#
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

        let state = LazerGatewayState::new(accounts, sessions, presence, Duration::from_secs(3600))
            .with_score_services(ScoreServices {
                scores,
                beatmaps: local.clone(),
                tokens: storage.clone(),
                token_ttl: Duration::from_secs(3600),
            })
            .with_beatmap_sets(local.clone())
            .with_beatmaps(local)
            .with_ranking(ranking);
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
            root,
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

    async fn get(
        &self,
        path: &str,
        access: Option<&str>,
        extra_headers: &[(&str, &str)],
    ) -> RawResponse {
        let mut headers: Vec<(&str, &str)> = Vec::new();
        if let Some(access) = access {
            headers.push((
                "Authorization",
                Box::leak(format!("Bearer {access}").into_boxed_str()),
            ));
        }
        for (k, v) in extra_headers {
            headers.push((k, v));
        }
        request(self.addr, "GET", path, &headers, &[], None).await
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
    head: String,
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
        head: head.to_owned(),
        body: raw[(head.len() + 4).min(raw.len())..].to_vec(),
    }
}

#[tokio::test]
async fn search_finds_local_content_and_honors_filters() {
    let server = TestServer::start().await;

    // Text query matches title/artist/creator/tags.
    let found = server
        .get("/api/v2/beatmapsets/search?q=discovery", None, &[])
        .await;
    assert_eq!(found.status, 200);
    let body = found.json();
    assert_eq!(body["total"].as_u64(), Some(1));
    let set = &body["beatmapsets"][0];
    assert_eq!(set["id"].as_u64(), Some(SET_ID));
    assert_eq!(set["title"].as_str(), Some("Discovery Test"));
    assert_eq!(set["status"].as_str(), Some("ranked"));
    assert_eq!(set["beatmaps"][0]["id"].as_u64(), Some(BEATMAP_ID));
    assert_eq!(
        set["beatmaps"][0]["checksum"].as_str(),
        Some(server.map_md5.as_str()),
        "the checksum matches the served .osu content"
    );

    // No match.
    let empty = server
        .get("/api/v2/beatmapsets/search?q=nonexistent", None, &[])
        .await;
    assert_eq!(empty.json()["total"].as_u64(), Some(0));
    assert_eq!(empty.json()["beatmapsets"].as_array().unwrap().len(), 0);

    // Ruleset filter.
    let mania = server
        .get("/api/v2/beatmapsets/search?m=3", None, &[])
        .await;
    assert_eq!(mania.json()["total"].as_u64(), Some(0));
    let osu = server
        .get("/api/v2/beatmapsets/search?m=0", None, &[])
        .await;
    assert_eq!(osu.json()["total"].as_u64(), Some(1));

    // Unsupported filters fail closed (empty, never unfiltered data).
    let genre = server
        .get("/api/v2/beatmapsets/search?g=3", None, &[])
        .await;
    assert_eq!(genre.status, 200);
    assert_eq!(genre.json()["total"].as_u64(), Some(0));
    let category = server
        .get("/api/v2/beatmapsets/search?s=favourites", None, &[])
        .await;
    assert_eq!(category.json()["total"].as_u64(), Some(0));

    // Supported honest sort orders succeed; unsupported orderings fail
    // closed rather than silently returning unsorted data.
    let sorted = server
        .get("/api/v2/beatmapsets/search?sort=title", None, &[])
        .await;
    assert_eq!(sorted.status, 200);
    assert_eq!(sorted.json()["total"].as_u64(), Some(1));
    assert_eq!(sorted.json()["search"]["sort"].as_str(), Some("title"));
    let unsupported_sort = server
        .get("/api/v2/beatmapsets/search?sort=plays", None, &[])
        .await;
    assert_eq!(unsupported_sort.status, 200);
    assert_eq!(unsupported_sort.json()["total"].as_u64(), Some(0));
}

#[tokio::test]
async fn show_and_download_serve_consistent_content() {
    let server = TestServer::start().await;

    let show = server
        .get(&format!("/api/v2/beatmapsets/{SET_ID}"), None, &[])
        .await;
    assert_eq!(show.status, 200);
    let set = show.json();
    assert_eq!(set["id"].as_u64(), Some(SET_ID));
    assert_eq!(
        set["beatmaps"][0]["checksum"].as_str(),
        Some(server.map_md5.as_str())
    );
    // Difficulty attributes parsed from the .osu [Difficulty] section
    // (synthetic_map declares HP5/CS4/OD8/AR9); the client renders these
    // on set panels and they are non-nullable there.
    let diff = &set["beatmaps"][0];
    assert_eq!(diff["drain"].as_f64(), Some(5.0));
    assert_eq!(diff["cs"].as_f64(), Some(4.0));
    assert_eq!(diff["accuracy"].as_f64(), Some(8.0));
    assert_eq!(diff["ar"].as_f64(), Some(9.0));
    // Content statistics parsed from the .osu body (synthetic_map:
    // 300 circles from t=1000ms every 200ms at 120 BPM; lengths are
    // emitted in seconds).
    assert_eq!(diff["bpm"].as_f64(), Some(120.0));
    assert_eq!(diff["count_circles"].as_u64(), Some(300));
    assert_eq!(diff["count_sliders"].as_u64(), Some(0));
    assert_eq!(diff["count_spinners"].as_u64(), Some(0));
    let hit_length = diff["hit_length"].as_f64().unwrap();
    assert!((hit_length - 59.8).abs() < 1e-9, "hit_length {hit_length}");
    let total_length = diff["total_length"].as_f64().unwrap();
    assert!(
        (total_length - 60.8).abs() < 1e-9,
        "total_length {total_length}"
    );
    // Operator-declared dates are emitted (RFC 3339 with offset).
    assert_eq!(
        set["submitted_date"].as_str(),
        Some("2026-12-01T00:00:00+00:00")
    );
    assert_eq!(
        set["ranked_date"].as_str(),
        Some("2026-12-05T00:00:00+00:00")
    );

    let missing = server.get("/api/v2/beatmapsets/424242", None, &[]).await;
    assert_eq!(missing.status, 404);

    // The download is a zip whose .osu entry hashes to the advertised
    // checksum — the property the actual client verifies on import.
    let download = server
        .get(&format!("/api/v2/beatmapsets/{SET_ID}/download"), None, &[])
        .await;
    assert_eq!(download.status, 200);
    assert_eq!(&download.body[0..4], &0x04034b50u32.to_le_bytes());
    let entries = zip_entries(&download.body);
    let osu_entry = entries
        .iter()
        .find(|(name, _)| name == &format!("{BEATMAP_ID}.osu"))
        .expect("the .osu file is in the archive");
    assert_eq!(md5_hex(&osu_entry.1), server.map_md5);
    assert!(entries.iter().any(|(name, _)| name == "audio.wav"));
    assert!(!entries.iter().any(|(name, _)| name == "set.json"));
}

/// Minimal zip reader: returns (name, data) for stored entries.
fn zip_entries(archive: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut entries = Vec::new();
    let mut pos = 0;
    while pos + 30 <= archive.len() {
        let sig = u32::from_le_bytes([
            archive[pos],
            archive[pos + 1],
            archive[pos + 2],
            archive[pos + 3],
        ]);
        if sig != 0x04034b50 {
            break;
        }
        let size = u32::from_le_bytes([
            archive[pos + 18],
            archive[pos + 19],
            archive[pos + 20],
            archive[pos + 21],
        ]) as usize;
        let name_len = u16::from_le_bytes([archive[pos + 26], archive[pos + 27]]) as usize;
        let extra_len = u16::from_le_bytes([archive[pos + 28], archive[pos + 29]]) as usize;
        let name_start = pos + 30;
        let name =
            String::from_utf8_lossy(&archive[name_start..name_start + name_len]).into_owned();
        let data_start = name_start + name_len + extra_len;
        entries.push((name, archive[data_start..data_start + size].to_vec()));
        pos = data_start + size;
    }
    entries
}

#[tokio::test]
async fn leaderboard_reflects_submitted_scores_and_personal_best() {
    let server = TestServer::start().await;
    server.register("alice", "hunter2").await;
    let access = server.login("alice", "hunter2").await;

    // Empty board before any score.
    let empty = server
        .get(
            &format!("/api/v2/beatmaps/{BEATMAP_ID}/scores"),
            Some(&access),
            &[("x-api-version", "20261219")],
        )
        .await;
    assert_eq!(empty.status, 200, "{:?}", empty.json());
    assert_eq!(empty.json()["scores"].as_array().unwrap().len(), 0);
    assert!(empty.json().get("user_score").is_none());

    // Submit a competitive score through the solo score lifecycle.
    let created = request(
        server.addr,
        "POST",
        &format!("/api/v2/beatmaps/{BEATMAP_ID}/solo/scores"),
        &[
            ("Authorization", &format!("Bearer {access}")),
            ("Content-Type", "application/x-www-form-urlencoded"),
        ],
        format!(
            "version_hash=abc&beatmap_hash={}&ruleset_id=0",
            server.map_md5
        )
        .as_bytes(),
        None,
    )
    .await;
    assert_eq!(created.status, 200, "{:?}", created.json());
    let token = created.json()["id"].as_u64().unwrap();

    let n = server.objects as f64;
    let accuracy = (n - 2.0) / n;
    let great = server.objects - 2;
    let body = format!(
        "{{\"ruleset_id\":0,\"passed\":true,\"total_score\":1000000,\
         \"accuracy\":{accuracy},\"max_combo\":{},\"rank\":\"A\",\
         \"mods\":[],\"statistics\":{{\"great\":{great},\"miss\":2}},\
         \"maximum_statistics\":{{\"great\":{}}}}}",
        server.objects, server.objects
    );
    let submitted = request(
        server.addr,
        "PUT",
        &format!("/api/v2/beatmaps/{BEATMAP_ID}/solo/scores/{token}"),
        &[
            ("Authorization", &format!("Bearer {access}")),
            ("Content-Type", "application/json"),
        ],
        body.as_bytes(),
        None,
    )
    .await;
    assert_eq!(submitted.status, 200, "{:?}", submitted.json());
    assert_eq!(submitted.json()["ranked"].as_bool(), Some(true));

    // The leaderboard now contains the score with the user include.
    let board = server
        .get(
            &format!("/api/v2/beatmaps/{BEATMAP_ID}/scores"),
            Some(&access),
            &[("x-api-version", "20261219")],
        )
        .await;
    assert_eq!(board.status, 200, "{:?}", board.json());
    let body = board.json();
    let scores = body["scores"].as_array().unwrap();
    assert_eq!(scores.len(), 1);
    assert_eq!(scores[0]["user_id"].as_i64(), Some(3));
    assert_eq!(scores[0]["total_score"].as_i64(), Some(1_000_000));
    // The pinned OsuScoreProcessor downgrades S to A when any miss
    // exists; the fixture plays N-2 greats + 2 misses, so the honest
    // rank is A.
    assert_eq!(scores[0]["rank"].as_str(), Some("A"));
    assert_eq!(scores[0]["user"]["username"].as_str(), Some("alice"));
    assert_eq!(
        scores[0]["statistics"]["great"].as_u64(),
        Some(great as u64)
    );
    assert!(scores[0]["pp"].as_f64().unwrap() > 0.0);

    // The personal best is returned as user_score with its position.
    let user_score = &body["user_score"];
    assert_eq!(user_score["position"].as_u64(), Some(1));
    assert_eq!(user_score["score"]["user_id"].as_i64(), Some(3));

    // A different user has no personal best.
    server.register("bob", "hunter2").await;
    let bob = server.login("bob", "hunter2").await;
    let bob_board = server
        .get(
            &format!("/api/v2/beatmaps/{BEATMAP_ID}/scores"),
            Some(&bob),
            &[("x-api-version", "20261219")],
        )
        .await;
    assert_eq!(bob_board.json()["scores"].as_array().unwrap().len(), 1);
    assert!(bob_board.json().get("user_score").is_none());
}

#[tokio::test]
async fn leaderboard_accepts_web_session_cookie() {
    let server = TestServer::start().await;
    server.register("cookiejar", "hunter2").await;

    let login = request(
        server.addr,
        "POST",
        "/api/v2/auth/login",
        &[],
        br#"{"username":"cookiejar","password":"hunter2"}"#,
        Some("application/json"),
    )
    .await;
    assert_eq!(login.status, 200, "login failed: {:?}", login.json());
    let session_cookie = login
        .head
        .lines()
        .filter_map(|line| line.strip_prefix("set-cookie: "))
        .find_map(|value| value.split(';').next())
        .filter(|pair| pair.starts_with("nagoya_session="))
        .expect("login sets the session cookie");

    // The browser cookie authenticates the read-only leaderboard
    // endpoint (no bearer token), including the viewer's personal best.
    let board = request(
        server.addr,
        "GET",
        &format!("/api/v2/beatmaps/{BEATMAP_ID}/scores"),
        &[("Cookie", session_cookie), ("x-api-version", "20261219")],
        b"",
        None,
    )
    .await;
    assert_eq!(board.status, 200, "cookie leaderboard: {:?}", board.json());
    assert!(board.json()["scores"].is_array());

    let invalid = request(
        server.addr,
        "GET",
        &format!("/api/v2/beatmaps/{BEATMAP_ID}/scores"),
        &[
            ("Cookie", "nagoya_session=not-a-valid-token"),
            ("x-api-version", "20261219"),
        ],
        b"",
        None,
    )
    .await;
    assert_eq!(invalid.status, 401);
}

#[tokio::test]
async fn leaderboard_rejects_unsupported_versions_scopes_and_auth() {
    let server = TestServer::start().await;
    server.register("alice", "hunter2").await;
    let access = server.login("alice", "hunter2").await;
    let path = format!("/api/v2/beatmaps/{BEATMAP_ID}/scores");

    // No authentication.
    let unauth = server
        .get(&path, None, &[("x-api-version", "20261219")])
        .await;
    assert_eq!(unauth.status, 401);

    // Legacy / absent x-api-version is refused honestly.
    let legacy = server.get(&path, Some(&access), &[]).await;
    assert_eq!(legacy.status, 400);
    let old = server
        .get(&path, Some(&access), &[("x-api-version", "20200101")])
        .await;
    assert_eq!(old.status, 400);

    // Non-global scopes and mod filters are refused, not answered
    // with unfiltered data.
    let scope = server
        .get(
            &format!("{path}?type=friend"),
            Some(&access),
            &[("x-api-version", "20261219")],
        )
        .await;
    assert_eq!(scope.status, 400);
    let mods = server
        .get(
            &format!("{path}?mods[]=HD"),
            Some(&access),
            &[("x-api-version", "20261219")],
        )
        .await;
    assert_eq!(mods.status, 400);

    // Unknown beatmap.
    let missing = server
        .get(
            "/api/v2/beatmaps/424242/scores",
            Some(&access),
            &[("x-api-version", "20261219")],
        )
        .await;
    assert_eq!(missing.status, 404);
}

/// `GET /api/v2/beatmaps/lookup` resolves a difficulty by its .osu MD5
/// (the actual-client import flow, 2026-12-19) and by online ID, and
/// fails closed for unknown/malformed identifiers.
#[tokio::test]
async fn lookup_resolves_by_checksum_and_id() {
    let server = TestServer::start().await;

    // The exact request shape the pinned client issues during import
    // (APIBeatmapMetadataSource.TryLookup -> GetBeatmapRequest).
    let by_md5 = server
        .get(
            &format!(
                "/api/v2/beatmaps/lookup?checksum={}&filename={BEATMAP_ID}.osu",
                server.map_md5
            ),
            None,
            &[],
        )
        .await;
    assert_eq!(by_md5.status, 200);
    let body = by_md5.json();
    assert_eq!(body["id"].as_u64(), Some(BEATMAP_ID));
    assert_eq!(body["beatmapset_id"].as_u64(), Some(SET_ID));
    assert_eq!(body["checksum"].as_str(), Some(server.map_md5.as_str()));
    assert_eq!(body["status"].as_str(), Some("ranked"));
    assert_eq!(body["mode_int"].as_u64(), Some(0));
    assert_eq!(body["drain"].as_f64(), Some(5.0));
    assert_eq!(body["cs"].as_f64(), Some(4.0));
    assert_eq!(body["accuracy"].as_f64(), Some(8.0));
    assert_eq!(body["ar"].as_f64(), Some(9.0));
    assert_eq!(body["bpm"].as_f64(), Some(120.0));
    assert_eq!(body["count_circles"].as_u64(), Some(300));
    // The nested set object carries what TryLookup reads.
    assert_eq!(body["beatmapset"]["id"].as_u64(), Some(SET_ID));
    assert_eq!(body["beatmapset"]["status"].as_str(), Some("ranked"));
    assert_eq!(body["beatmapset"]["online_offset"].as_i64(), Some(0));
    // Non-nullable client fields are present, never null.
    assert!(body["user_id"].is_number());
    assert!(
        body.get("last_updated")
            .map(|v| !v.is_null())
            .unwrap_or(false)
            || body.get("last_updated").is_none()
    );

    // Uppercase hex resolves too (checksums are case-insensitive hex).
    let upper = server
        .get(
            &format!(
                "/api/v2/beatmaps/lookup?checksum={}",
                server.map_md5.to_ascii_uppercase()
            ),
            None,
            &[],
        )
        .await;
    assert_eq!(upper.status, 200);

    // By online ID.
    let by_id = server
        .get(
            &format!("/api/v2/beatmaps/lookup?id={BEATMAP_ID}"),
            None,
            &[],
        )
        .await;
    assert_eq!(by_id.status, 200);
    assert_eq!(
        by_id.json()["checksum"].as_str(),
        Some(server.map_md5.as_str())
    );

    // Unknown checksum / ID, malformed checksum, and missing parameters
    // all fail closed.
    let unknown_md5 = server
        .get(
            "/api/v2/beatmaps/lookup?checksum=00000000000000000000000000000000",
            None,
            &[],
        )
        .await;
    assert_eq!(unknown_md5.status, 404);

    let unknown_id = server
        .get("/api/v2/beatmaps/lookup?id=424242", None, &[])
        .await;
    assert_eq!(unknown_id.status, 404);

    let malformed = server
        .get("/api/v2/beatmaps/lookup?checksum=not-a-md5", None, &[])
        .await;
    assert_eq!(malformed.status, 404);

    let no_params = server.get("/api/v2/beatmaps/lookup", None, &[]).await;
    assert_eq!(no_params.status, 422);
}

/// `GET /api/v2/beatmaps?ids[]=…` — the batch lookup issued by the
/// pinned client's `GetBeatmapsRequest` (up to 50 IDs). Returns found
/// difficulties ordered by ID with a nested beatmapset so multiplayer
/// rooms render real metadata; unknown/malformed IDs are omitted.
#[tokio::test]
async fn batch_beatmap_lookup_returns_metadata_with_beatmapset() {
    let server = TestServer::start().await;

    // The exact trailing-slash request shape from GetBeatmapsRequest.
    let batch = server
        .get(
            &format!("/api/v2/beatmaps/?ids[]={BEATMAP_ID}&ids[]=424242"),
            None,
            &[],
        )
        .await;
    assert_eq!(batch.status, 200, "{:?}", batch.json());
    let body = batch.json();
    let beatmaps = body["beatmaps"].as_array().unwrap();
    assert_eq!(beatmaps.len(), 1, "unknown IDs are omitted");
    let item = &beatmaps[0];
    assert_eq!(item["id"].as_u64(), Some(BEATMAP_ID));
    assert_eq!(item["checksum"].as_str(), Some(server.map_md5.as_str()));
    assert_eq!(item["beatmapset_id"].as_u64(), Some(SET_ID));
    assert_eq!(item["user_id"].as_u64(), Some(7));
    // Nested set carries the fields the multiplayer room UI renders.
    assert_eq!(item["beatmapset"]["id"].as_u64(), Some(SET_ID));
    assert_eq!(item["beatmapset"]["title"].as_str(), Some("Discovery Test"));
    assert_eq!(item["beatmapset"]["artist"].as_str(), Some("Synthetic"));
    assert_eq!(item["beatmapset"]["creator"].as_str(), Some("Mapper"));

    // Percent-encoded bracket keys and the plain route are accepted too.
    let encoded = server
        .get(
            &format!("/api/v2/beatmaps?ids%5B%5D={BEATMAP_ID}"),
            None,
            &[],
        )
        .await;
    assert_eq!(encoded.status, 200);

    // No IDs / only unknown IDs → honest empty list, not 404.
    let empty = server
        .get("/api/v2/beatmaps/?ids[]=424242", None, &[])
        .await;
    assert_eq!(empty.status, 200);
    assert_eq!(empty.json()["beatmaps"].as_array().unwrap().len(), 0);
    let none = server.get("/api/v2/beatmaps/", None, &[]).await;
    assert_eq!(none.status, 200);
    assert_eq!(none.json()["beatmaps"].as_array().unwrap().len(), 0);
}
