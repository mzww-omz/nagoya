//! Integration tests for the v0.5.0 in-app experience endpoints:
//! user profiles, user search, per-user score listings, global
//! rankings, score details, score pins, beatmapset favourites and the
//! multiplayer rooms listing.
//!
//! A synthetic client exercises the endpoints over real HTTP against a
//! live server backed by in-memory storage, with scores seeded through
//! the real `ScoreService` lifecycle (server-computed pp, competitive
//! Lazer-partition scores). Contracts per ppy/osu @ `88a1332` and
//! ppy/osu-web @ `110e9d0` (docs/protocol/lazer.md). Evidence level:
//! integration-tested with a synthetic client; actual-client
//! verification lives in docs/verification/actual-client-report.md.

use std::sync::Arc;
use std::time::Duration;

use md5::Digest as _;
use nagoya_beatmaps::{MockFileProvider, MockProvider, MockSetProvider};
use nagoya_core::{
    AccountService, AuthRateLimit, FavouriteService, PresenceService, RankingService, ScoreService,
    SessionService,
};
use nagoya_domain::{
    BeatmapId, BeatmapMetadata, BeatmapSetMetadata, BeatmapStatus, BeatmapsetId, ClientKind,
    CredentialKind, Grade, ModConfiguration, Ruleset, Timestamp, UserId,
};
use nagoya_lazer_gateway::{router, LazerGatewayState};
use nagoya_performance::PerformanceCalculator;
use nagoya_scoring::{HitCounts, ScoreSubmission};
use nagoya_storage::MemoryStorage;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const SET_ID: u64 = 9001;
const SET_ID_2: u64 = 9002;
const BEATMAP_ID: u64 = 90011;
const BEATMAP_ID_2: u64 = 90021;
const PASSWORD: &str = "test-password";

/// Generate a minimal valid synthetic .osu file.
fn synthetic_map(objects: usize, title: &str) -> Vec<u8> {
    let mut text = format!(
        "osu file format v14\n\
         \n\
         [General]\n\
         AudioFilename: synthetic.mp3\n\
         Mode: 0\n\
         \n\
         [Metadata]\n\
         Title:{title}\n\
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
         [HitObjects]\n"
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

fn beatmap_metadata(id: u64, set_id: u64, md5: String, title: &str) -> BeatmapMetadata {
    BeatmapMetadata {
        beatmap_id: BeatmapId::new_trusted(id),
        beatmapset_id: BeatmapsetId::new_trusted(set_id),
        md5,
        status: BeatmapStatus::Ranked,
        ruleset: Ruleset::Osu,
        mapper: "mapper".to_owned(),
        title: title.to_owned(),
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
        count_circles: 300,
        count_sliders: 0,
        count_spinners: 0,
        last_updated: Some(Timestamp::from_unix(1_700_000_000)),
        ranked_date: Some(Timestamp::from_unix(1_600_000_000)),
    }
}

fn set_metadata(set_id: u64, beatmap: &BeatmapMetadata, title: &str) -> BeatmapSetMetadata {
    BeatmapSetMetadata {
        beatmapset_id: BeatmapsetId::new_trusted(set_id),
        title: title.to_owned(),
        artist: "Synthetic".to_owned(),
        creator: "mapper".to_owned(),
        creator_user_id: None,
        status: BeatmapStatus::Ranked,
        bpm: 120.0,
        source: String::new(),
        tags: vec!["synthetic".to_owned()],
        featured_artist: false,
        has_video: false,
        has_storyboard: false,
        beatmaps: vec![beatmap.clone()],
        last_updated: Some(Timestamp::from_unix(1_700_000_000)),
        ranked_date: Some(Timestamp::from_unix(1_600_000_000)),
        submitted_date: Some(Timestamp::from_unix(1_700_000_000)),
    }
}

struct TestServer {
    addr: std::net::SocketAddr,
    state: Arc<LazerGatewayState>,
    storage: Arc<MemoryStorage>,
    scores: Arc<ScoreService>,
    map_md5: String,
    map_md5_2: String,
    objects: usize,
    shutdown: tokio::sync::oneshot::Sender<()>,
}

impl TestServer {
    async fn start() -> Self {
        let storage = Arc::new(MemoryStorage::new());
        let objects = 300;
        let map_bytes = synthetic_map(objects, "First");
        let map_md5 = md5_hex(&map_bytes);
        let map_bytes_2 = synthetic_map(objects, "Second");
        let map_md5_2 = md5_hex(&map_bytes_2);

        let meta1 = beatmap_metadata(BEATMAP_ID, SET_ID, map_md5.clone(), "First");
        let meta2 = beatmap_metadata(BEATMAP_ID_2, SET_ID_2, map_md5_2.clone(), "Second");
        let beatmaps = Arc::new(MockProvider::new(vec![meta1.clone(), meta2.clone()]));
        let files = Arc::new(MockFileProvider::new(vec![
            (BeatmapId::new_trusted(BEATMAP_ID), map_bytes),
            (BeatmapId::new_trusted(BEATMAP_ID_2), map_bytes_2),
        ]));
        let sets = Arc::new(MockSetProvider::new(vec![
            set_metadata(SET_ID, &meta1, "First Set"),
            set_metadata(SET_ID_2, &meta2, "Second Set"),
        ]));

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
            beatmaps.clone(),
            files,
            PerformanceCalculator::new(),
        ));
        let ranking = Arc::new(RankingService::new(storage.clone()));
        let favourites = Arc::new(FavouriteService::new(
            storage.clone(),
            storage.clone(),
            sets.clone(),
        ));

        let multiplayer = std::sync::Arc::new(nagoya_multiplayer::MultiplayerService::new(
            storage.clone(),
            storage.clone(),
            std::sync::Arc::new(nagoya_multiplayer::MultiplayerRouter::new()),
            nagoya_multiplayer::MultiplayerConfig::default(),
        ));
        let state = LazerGatewayState::new(accounts, sessions, presence, Duration::from_secs(3600))
            .with_beatmaps(beatmaps)
            .with_beatmap_sets(sets)
            .with_ranking(ranking)
            .with_favourites(favourites)
            .with_multiplayer(multiplayer);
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
            storage,
            scores,
            map_md5,
            map_md5_2,
            objects,
            shutdown: tx,
        }
    }

    async fn register(&self, username: &str) -> UserId {
        self.state
            .accounts
            .register(username, PASSWORD, CredentialKind::RawPassword)
            .await
            .unwrap()
            .id
    }

    async fn login(&self, username: &str) -> String {
        let response = request(
            self.addr,
            "POST",
            "/oauth/token",
            &[],
            format!("grant_type=password&client_id=5&client_secret=x&username={username}&password={PASSWORD}").as_bytes(),
            Some("application/x-www-form-urlencoded"),
        )
        .await;
        assert_eq!(response.status, 200, "login failed: {:?}", response.body);
        response.json()["access_token"].as_str().unwrap().to_owned()
    }

    /// Seed a competitive Lazer-partition score through the real score
    /// lifecycle (server-computed accuracy and pp).
    async fn seed_score(
        &self,
        user_id: UserId,
        key: &str,
        beatmap_id: u64,
        total_score: i64,
        passed: bool,
        misses: u32,
    ) -> nagoya_domain::Score {
        let md5 = if beatmap_id == BEATMAP_ID {
            &self.map_md5
        } else {
            &self.map_md5_2
        };
        let greats = self.objects as u32 - misses;
        let counts = HitCounts {
            n300: greats,
            n100: 0,
            n50: 0,
            n_geki: 0,
            n_katu: 0,
            n_miss: misses,
        };
        // Accuracy the server recomputes from the counts (osu!:
        // (300*great) / (300*total)).
        let total_judgements = greats + misses;
        let accuracy = if total_judgements == 0 {
            0.0
        } else {
            100.0 * (300.0 * f64::from(greats)) / (300.0 * f64::from(total_judgements))
        };
        let submission = ScoreSubmission {
            submission_key: key.to_owned(),
            user_id,
            beatmap_id: BeatmapId::new_trusted(beatmap_id),
            beatmap_md5: md5.clone(),
            ruleset: Ruleset::Osu,
            mods: ModConfiguration::Lazer { acronyms: vec![] },
            client_kind: ClientKind::Lazer {
                version: "2024.1".to_owned(),
            },
            counts,
            judgement_stats: None,
            total_score,
            max_combo: greats,
            perfect: misses == 0,
            passed,
            grade: if passed { Grade::S } else { Grade::F },
            client_accuracy: Some(accuracy),
            accuracy_cross_checkable: true,
            submitted_at: Timestamp::now(),
        };
        let outcome = self.scores.submit(user_id, submission).await.unwrap();
        outcome.score
    }

    async fn get(&self, path: &str, access: Option<&str>) -> RawResponse {
        let mut headers: Vec<(&str, &str)> = Vec::new();
        if let Some(access) = access {
            headers.push((
                "Authorization",
                Box::leak(format!("Bearer {access}").into_boxed_str()),
            ));
        }
        request(self.addr, "GET", path, &headers, &[], None).await
    }

    async fn send(
        &self,
        method: &str,
        path: &str,
        access: Option<&str>,
        body: &str,
        content_type: Option<&str>,
    ) -> RawResponse {
        let mut headers: Vec<(&str, &str)> = Vec::new();
        if let Some(access) = access {
            headers.push((
                "Authorization",
                Box::leak(format!("Bearer {access}").into_boxed_str()),
            ));
        }
        request(
            self.addr,
            method,
            path,
            &headers,
            body.as_bytes(),
            content_type,
        )
        .await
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
        body: parts.next().unwrap_or("").as_bytes().to_vec(),
    }
}

#[tokio::test]
async fn profile_returns_real_stored_statistics() {
    let server = TestServer::start().await;
    let user_id = server.register("profile-user").await;
    server
        .seed_score(user_id, "p1", BEATMAP_ID, 1_000_000, true, 0)
        .await;

    // By ID.
    let response = server
        .get(&format!("/api/v2/users/{}", user_id.get()), None)
        .await;
    assert_eq!(response.status, 200);
    let body = response.json();
    assert_eq!(body["id"], user_id.get());
    assert_eq!(body["username"], "profile-user");
    // Statistics come from real stored PlayerStatistics.
    assert!(body["statistics"]["pp"].as_f64().unwrap() > 0.0);
    assert_eq!(body["statistics"]["play_count"], 1);
    assert!(body["statistics"]["global_rank"].as_u64().unwrap() >= 1);
    assert!(body["statistics_rulesets"]["osu"]["pp"].as_f64().unwrap() > 0.0);
    assert_eq!(body["scores_best_count"], 1);
    assert_eq!(body["scores_first_count"], 1);
    assert_eq!(body["scores_recent_count"], 1);
    assert_eq!(body["scores_pinned_count"], 0);
    // The client only adds profile sections listed in profile_order;
    // osu-web always emits the default section order.
    assert_eq!(
        body["profile_order"],
        serde_json::json!(["top_ranks", "historical"])
    );

    // The pinned client omits the ruleset segment as a trailing slash
    // (`users/{id}/?key=id`; GetUserRequest.Target) when no ruleset is
    // selected.
    let response = server
        .get(&format!("/api/v2/users/{}/?key=id", user_id.get()), None)
        .await;
    assert_eq!(response.status, 200);
    assert_eq!(response.json()["username"], "profile-user");

    // By username (key=username and @-prefix).
    let response = server
        .get("/api/v2/users/profile-user?key=username", None)
        .await;
    assert_eq!(response.status, 200);
    assert_eq!(response.json()["id"], user_id.get());
    let response = server.get("/api/v2/users/@profile-user", None).await;
    assert_eq!(response.status, 200);

    // Ruleset segment.
    let response = server
        .get(&format!("/api/v2/users/{}/osu", user_id.get()), None)
        .await;
    assert_eq!(response.status, 200);
    let response = server
        .get(&format!("/api/v2/users/{}/nonsense", user_id.get()), None)
        .await;
    assert_eq!(response.status, 404);

    // Unknown user.
    let response = server.get("/api/v2/users/999999", None).await;
    assert_eq!(response.status, 404);
}

#[tokio::test]
async fn profile_hides_restricted_users() {
    let server = TestServer::start().await;
    let user_id = server.register("restricted-user").await;
    // Restrict through the storage port (test seeding; the social
    // service enforces the same flag at runtime).
    nagoya_social::SocialRepository::set_user_restricted(&*server.storage, user_id, true)
        .await
        .unwrap();
    let response = server
        .get(&format!("/api/v2/users/{}", user_id.get()), None)
        .await;
    assert_eq!(response.status, 404);
}

#[tokio::test]
async fn user_search_matches_orders_and_bounds() {
    let server = TestServer::start().await;
    server.register("Alice").await;
    server.register("alice2").await;
    server.register("Bob").await;
    let restricted = server.register("alice-restricted").await;
    nagoya_social::SocialRepository::set_user_restricted(&*server.storage, restricted, true)
        .await
        .unwrap();

    // Prefix matches rank before substring matches; exact first.
    let response = server.get("/api/v2/search?mode=user&query=ali", None).await;
    assert_eq!(response.status, 200);
    let body = response.json();
    assert_eq!(body["total"], 2, "restricted users are excluded");
    let data = body["user"]["data"].as_array().unwrap();
    assert_eq!(data.len(), 2);
    assert_eq!(data[0]["username"], "Alice");
    assert_eq!(data[1]["username"], "alice2");

    // Exact match ranks first.
    let response = server
        .get("/api/v2/search?mode=user&query=alice2", None)
        .await;
    let body = response.json();
    assert_eq!(body["user"]["data"][0]["username"], "alice2");

    // Empty query matches nothing (an unfiltered listing is not a
    // search).
    let response = server.get("/api/v2/search?mode=user&query=", None).await;
    assert_eq!(response.json()["total"], 0);

    // Unsupported modes answer an honest empty result.
    let response = server
        .get("/api/v2/search?mode=beatmapset&query=ali", None)
        .await;
    assert_eq!(response.status, 200);
    assert_eq!(response.json()["total"], 0);
}

#[tokio::test]
async fn user_score_listings_reflect_real_scores() {
    let server = TestServer::start().await;
    let alice = server.register("scores-alice").await;
    let bob = server.register("scores-bob").await;

    // Alice: two scores on beatmap 1 (the better one is her best), one
    // on beatmap 2, one failed score on beatmap 2.
    server
        .seed_score(alice, "a1", BEATMAP_ID, 500_000, true, 10)
        .await;
    let alice_best_b1 = server
        .seed_score(alice, "a2", BEATMAP_ID, 900_000, true, 0)
        .await;
    let alice_b2 = server
        .seed_score(alice, "a3", BEATMAP_ID_2, 800_000, true, 0)
        .await;
    server
        .seed_score(alice, "a4", BEATMAP_ID_2, 100_000, false, 100)
        .await;
    // Bob beats Alice on beatmap 1 only.
    server
        .seed_score(bob, "b1", BEATMAP_ID, 990_000, true, 0)
        .await;

    // Best: one entry per beatmap, best first (beatmap 1 pp > beatmap
    // 2 pp is not guaranteed; assert set semantics + ordering
    // determinism instead).
    let response = server
        .get(&format!("/api/v2/users/{alice}/scores/best?mode=osu"), None)
        .await;
    assert_eq!(response.status, 200);
    let best = response.json();
    let best = best.as_array().unwrap();
    assert_eq!(best.len(), 2, "one best score per beatmap");
    let ids: Vec<u64> = best
        .iter()
        .map(|s| s["beatmap_id"].as_u64().unwrap())
        .collect();
    assert!(ids.contains(&BEATMAP_ID) && ids.contains(&BEATMAP_ID_2));
    // The beatmap-1 entry is Alice's better score.
    let b1 = best.iter().find(|s| s["beatmap_id"] == BEATMAP_ID).unwrap();
    assert_eq!(b1["id"], alice_best_b1.id.0);
    // Includes honored for profile listings.
    assert!(b1["user"]["username"].is_string());
    assert!(b1["beatmap"]["id"].is_number());
    assert!(b1["beatmapset"]["id"].is_number());

    // Recent: newest first, failed excluded by default.
    let response = server
        .get(
            &format!("/api/v2/users/{alice}/scores/recent?mode=osu"),
            None,
        )
        .await;
    let recent = response.json();
    let recent = recent.as_array().unwrap();
    assert_eq!(recent.len(), 3, "failed scores excluded by default");
    // include_fails honors the failed score.
    let response = server
        .get(
            &format!("/api/v2/users/{alice}/scores/recent?mode=osu&include_fails=1"),
            None,
        )
        .await;
    assert_eq!(response.json().as_array().unwrap().len(), 4);

    // Firsts: Alice holds position 1 only on beatmap 2.
    let response = server
        .get(
            &format!("/api/v2/users/{alice}/scores/firsts?mode=osu"),
            None,
        )
        .await;
    let firsts = response.json();
    let firsts = firsts.as_array().unwrap();
    assert_eq!(firsts.len(), 1);
    assert_eq!(firsts[0]["id"], alice_b2.id.0);

    // Pinned: empty until pinned.
    let response = server
        .get(
            &format!("/api/v2/users/{alice}/scores/pinned?mode=osu"),
            None,
        )
        .await;
    assert_eq!(response.json().as_array().unwrap().len(), 0);

    // Pagination: limit+offset are honored.
    let response = server
        .get(
            &format!("/api/v2/users/{alice}/scores/recent?mode=osu&limit=1&offset=1"),
            None,
        )
        .await;
    assert_eq!(response.json().as_array().unwrap().len(), 1);

    // Unknown type and unknown user.
    let response = server
        .get(&format!("/api/v2/users/{alice}/scores/nonsense"), None)
        .await;
    assert_eq!(response.status, 404);
    let response = server.get("/api/v2/users/999999/scores/best", None).await;
    assert_eq!(response.status, 404);
}

#[tokio::test]
async fn rankings_are_paginated_and_sorted() {
    let server = TestServer::start().await;
    let alice = server.register("rank-alice").await;
    let bob = server.register("rank-bob").await;
    server
        .seed_score(alice, "ra1", BEATMAP_ID, 500_000, true, 10)
        .await;
    server
        .seed_score(bob, "rb1", BEATMAP_ID, 900_000, true, 0)
        .await;

    // Performance ranking: Bob (higher pp) first, with user include.
    let response = server.get("/api/v2/rankings/osu/performance", None).await;
    assert_eq!(response.status, 200);
    let body = response.json();
    assert_eq!(body["total"], 2);
    let ranking = body["ranking"].as_array().unwrap();
    assert_eq!(ranking.len(), 2);
    assert_eq!(ranking[0]["user"]["username"], "rank-bob");
    assert_eq!(ranking[1]["user"]["username"], "rank-alice");
    assert!(ranking[0]["pp"].as_f64().unwrap() > ranking[1]["pp"].as_f64().unwrap());
    assert!(body["cursor"].is_null(), "single page: no cursor");

    // Score ranking: ordered by ranked score (Bob's 900k > Alice 500k).
    let response = server.get("/api/v2/rankings/osu/score", None).await;
    let body = response.json();
    let ranking = body["ranking"].as_array().unwrap();
    assert_eq!(ranking[0]["user"]["username"], "rank-bob");

    // Page beyond the results: empty ranking, no cursor.
    let response = server
        .get("/api/v2/rankings/osu/performance?page=2", None)
        .await;
    let body = response.json();
    assert_eq!(body["ranking"].as_array().unwrap().len(), 0);
    assert!(body["cursor"].is_null());

    // Unsupported types and filters fail closed.
    let response = server.get("/api/v2/rankings/osu/country", None).await;
    assert_eq!(response.status, 404);

    // v0.9.0+: the `country` filter is supported (user-selected ISO
    // codes). v0.9.1: it is pushed into the storage query, so the
    // total, pagination and positions are computed within the
    // filtered set and entries carry `country_rank`.
    server
        .state
        .accounts
        .set_country(alice, nagoya_domain::CountryCode::parse("US"))
        .await
        .unwrap();
    server
        .state
        .accounts
        .set_country(bob, nagoya_domain::CountryCode::parse("NL"))
        .await
        .unwrap();

    let response = server
        .get("/api/v2/rankings/osu/performance?country=US", None)
        .await;
    assert_eq!(response.status, 200);
    let body = response.json();
    assert_eq!(body["total"], 1, "total counts only matching users");
    let ranking = body["ranking"].as_array().unwrap();
    assert_eq!(ranking.len(), 1);
    assert_eq!(ranking[0]["user"]["username"], "rank-alice");
    assert_eq!(ranking[0]["country_rank"], 1);
    assert!(
        ranking[0]["global_rank"].is_number(),
        "entries keep their global rank"
    );

    // Page 2 of a one-user country ranking is empty (pagination within
    // the filtered set, not a post-filtered global page).
    let response = server
        .get("/api/v2/rankings/osu/performance?country=US&page=2", None)
        .await;
    let body = response.json();
    assert_eq!(body["ranking"].as_array().unwrap().len(), 0);
    assert_eq!(body["total"], 1);
    assert!(body["cursor"].is_null());

    // NL: bob only.
    let response = server
        .get("/api/v2/rankings/osu/performance?country=NL", None)
        .await;
    let body = response.json();
    assert_eq!(body["total"], 1);
    assert_eq!(body["ranking"][0]["user"]["username"], "rank-bob");
    assert_eq!(body["ranking"][0]["country_rank"], 1);

    // A country with no users: empty, honest total.
    let response = server
        .get("/api/v2/rankings/osu/performance?country=DE", None)
        .await;
    let body = response.json();
    assert_eq!(body["total"], 0);
    assert_eq!(body["ranking"].as_array().unwrap().len(), 0);

    // Invalid country codes are rejected.
    let response = server
        .get("/api/v2/rankings/osu/performance?country=XX", None)
        .await;
    assert_eq!(response.status, 400);
    // `filter` and `variant` remain unsupported (fail closed).
    let response = server
        .get("/api/v2/rankings/osu/performance?filter=friends", None)
        .await;
    assert_eq!(response.status, 400);
    let response = server
        .get("/api/v2/rankings/nonsense/performance", None)
        .await;
    assert_eq!(response.status, 404);
}

#[tokio::test]
async fn score_details_and_pins_enforce_ownership() {
    let server = TestServer::start().await;
    let alice = server.register("pin-alice").await;
    let bob = server.register("pin-bob").await;
    let alice_score = server
        .seed_score(alice, "pa1", BEATMAP_ID, 900_000, true, 0)
        .await;
    server
        .seed_score(bob, "pb1", BEATMAP_ID, 990_000, true, 0)
        .await;
    let alice_token = server.login("pin-alice").await;
    let bob_token = server.login("pin-bob").await;

    // Score details require authentication.
    let response = server
        .get(&format!("/api/v2/scores/{}", alice_score.id.0), None)
        .await;
    assert_eq!(response.status, 401);

    // Authenticated: full details with real rank_global (Bob's score
    // ranks first, Alice's second).
    let response = server
        .get(
            &format!("/api/v2/scores/{}", alice_score.id.0),
            Some(&alice_token),
        )
        .await;
    assert_eq!(response.status, 200);
    let body = response.json();
    assert_eq!(body["id"], alice_score.id.0);
    assert_eq!(body["rank_global"], 2);
    assert_eq!(body["user"]["username"], "pin-alice");
    assert_eq!(body["beatmap"]["id"], BEATMAP_ID);
    assert_eq!(body["beatmapset"]["id"], SET_ID);
    assert_eq!(body["current_user_attributes"]["pin"], false);

    // Unknown score.
    let response = server
        .get("/api/v2/scores/999999999", Some(&alice_token))
        .await;
    assert_eq!(response.status, 404);

    // Pin own score: 204, idempotent, reflected in score JSON.
    let response = server
        .send(
            "PUT",
            &format!("/api/v2/score-pins/{}", alice_score.id.0),
            Some(&alice_token),
            "",
            None,
        )
        .await;
    assert_eq!(response.status, 204);
    let response = server
        .send(
            "PUT",
            &format!("/api/v2/score-pins/{}", alice_score.id.0),
            Some(&alice_token),
            "",
            None,
        )
        .await;
    assert_eq!(response.status, 204, "pinning is idempotent");
    let response = server
        .get(
            &format!("/api/v2/scores/{}", alice_score.id.0),
            Some(&alice_token),
        )
        .await;
    assert_eq!(response.json()["current_user_attributes"]["pin"], true);

    // The pinned listing now contains the score.
    let response = server
        .get(
            &format!("/api/v2/users/{alice}/scores/pinned?mode=osu"),
            Some(&alice_token),
        )
        .await;
    let pinned = response.json();
    assert_eq!(pinned.as_array().unwrap().len(), 1);
    assert_eq!(pinned[0]["current_user_attributes"]["pin"], true);

    // Pinning someone else's score: 403.
    let response = server
        .send(
            "PUT",
            &format!("/api/v2/score-pins/{}", alice_score.id.0),
            Some(&bob_token),
            "",
            None,
        )
        .await;
    assert_eq!(response.status, 403);

    // Pinning an unknown score: 422.
    let response = server
        .send(
            "PUT",
            "/api/v2/score-pins/999999999",
            Some(&alice_token),
            "",
            None,
        )
        .await;
    assert_eq!(response.status, 422);

    // Unauthenticated pin: 401.
    let response = server
        .send(
            "PUT",
            &format!("/api/v2/score-pins/{}", alice_score.id.0),
            None,
            "",
            None,
        )
        .await;
    assert_eq!(response.status, 401);

    // Unpin: 204, pin state cleared.
    let response = server
        .send(
            "DELETE",
            &format!("/api/v2/score-pins/{}", alice_score.id.0),
            Some(&alice_token),
            "",
            None,
        )
        .await;
    assert_eq!(response.status, 204);
    let response = server
        .get(
            &format!("/api/v2/scores/{}", alice_score.id.0),
            Some(&alice_token),
        )
        .await;
    assert_eq!(response.json()["current_user_attributes"]["pin"], false);
}

#[tokio::test]
async fn favourites_flow_end_to_end() {
    let server = TestServer::start().await;
    let alice = server.register("fav-alice").await;
    let token = server.login("fav-alice").await;

    // Unauthenticated favourite: 401.
    let response = server
        .send(
            "POST",
            &format!("/api/v2/beatmapsets/{SET_ID}/favourites"),
            None,
            "action=favourite",
            Some("application/x-www-form-urlencoded"),
        )
        .await;
    assert_eq!(response.status, 401);

    // Favourite: 200 with the real count.
    let response = server
        .send(
            "POST",
            &format!("/api/v2/beatmapsets/{SET_ID}/favourites"),
            Some(&token),
            "action=favourite",
            Some("application/x-www-form-urlencoded"),
        )
        .await;
    assert_eq!(response.status, 200);
    assert_eq!(response.json()["favourite_count"], 1);

    // Idempotent re-favourite keeps the count.
    let response = server
        .send(
            "POST",
            &format!("/api/v2/beatmapsets/{SET_ID}/favourites"),
            Some(&token),
            "action=favourite",
            Some("application/x-www-form-urlencoded"),
        )
        .await;
    assert_eq!(response.json()["favourite_count"], 1);

    // My favourites listing.
    let response = server
        .get("/api/v2/me/beatmapset-favourites", Some(&token))
        .await;
    assert_eq!(response.status, 200);
    assert_eq!(
        response.json()["beatmapset_ids"],
        serde_json::json!([SET_ID])
    );

    // Set details reflect the viewer's state.
    let response = server
        .get(&format!("/api/v2/beatmapsets/{SET_ID}"), Some(&token))
        .await;
    let body = response.json();
    assert_eq!(body["has_favourited"], true);
    assert_eq!(body["favourite_count"], 1);
    // Anonymous viewers see honest defaults.
    let response = server
        .get(&format!("/api/v2/beatmapsets/{SET_ID}"), None)
        .await;
    assert_eq!(response.json()["has_favourited"], false);

    // The s=favourites search filter honors the marks (authenticated).
    let response = server
        .get("/api/v2/beatmapsets/search?s=favourites", Some(&token))
        .await;
    let body = response.json();
    assert_eq!(body["total"], 1);
    assert_eq!(body["beatmapsets"][0]["id"], SET_ID);
    assert_eq!(body["beatmapsets"][0]["has_favourited"], true);

    // Without a viewer the filter fails closed (empty, not an error).
    let response = server
        .get("/api/v2/beatmapsets/search?s=favourites", None)
        .await;
    assert_eq!(response.json()["total"], 0);

    // Unknown set: 404. Invalid action: 400.
    let response = server
        .send(
            "POST",
            "/api/v2/beatmapsets/999999/favourites",
            Some(&token),
            "action=favourite",
            Some("application/x-www-form-urlencoded"),
        )
        .await;
    assert_eq!(response.status, 404);
    let response = server
        .send(
            "POST",
            &format!("/api/v2/beatmapsets/{SET_ID}/favourites"),
            Some(&token),
            "action=nonsense",
            Some("application/x-www-form-urlencoded"),
        )
        .await;
    assert_eq!(response.status, 400);

    // Unfavourite: count drops, listings update.
    let response = server
        .send(
            "POST",
            &format!("/api/v2/beatmapsets/{SET_ID}/favourites"),
            Some(&token),
            "action=unfavourite",
            Some("application/x-www-form-urlencoded"),
        )
        .await;
    assert_eq!(response.status, 200);
    assert_eq!(response.json()["favourite_count"], 0);
    let response = server
        .get("/api/v2/me/beatmapset-favourites", Some(&token))
        .await;
    assert_eq!(response.json()["beatmapset_ids"], serde_json::json!([]));

    let _ = alice;
}

#[tokio::test]
async fn rooms_listing_is_empty_when_no_rooms_exist() {
    // v0.7.0: discovery is public with an optional viewer (researched
    // osu-web contract); with no rooms created the truthful listing is
    // empty for anonymous and authenticated callers alike.
    let server = TestServer::start().await;
    server.register("rooms-user").await;
    let token = server.login("rooms-user").await;

    let response = server.get("/api/v2/rooms", None).await;
    assert_eq!(response.status, 200);
    assert_eq!(response.json(), serde_json::json!([]));
    let response = server.get("/api/v2/rooms", Some(&token)).await;
    assert_eq!(response.status, 200);
    assert_eq!(response.json(), serde_json::json!([]));
}
