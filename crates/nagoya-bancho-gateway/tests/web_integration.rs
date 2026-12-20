//! Integration tests for the osu!stable web endpoints observed in the
//! macOS actual-client laboratory (v0.4.2):
//! `/web/bancho_connect.php`, `/web/osu-getfriends.php`,
//! `/web/osu-getbeatmapinfo.php`, `/web/osu-osz2-getscores.php` and the
//! avatar host (`a.localhost/{id}`).
//!
//! Tests speak raw HTTP against a real axum server on a loopback port,
//! use the real login transport to establish online presence, and seed
//! scores through the shared `ScoreRepository` port.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use nagoya_bancho_gateway::{router, BanchoGatewayConfig, BanchoGatewayState};
use nagoya_beatmaps::{BeatmapProvider, LocalDirectoryProvider};
use nagoya_core::{
    AccountService, AuthRateLimit, PresenceService, RankingService, ReplayService, ScoreRecord,
    ScoreRepository, SessionService, StatsUpdate,
};
use nagoya_domain::{
    AccuracySource, BeatmapId, ClientKind, CredentialKind, Grade, HitCounts, ModConfiguration,
    PerformanceAttributes, RankingCategory, RankingPartition, ReplayReference, Ruleset, Score,
    ScoreId, Timestamp, User, UserId,
};
use nagoya_social::{MessageRouter, SocialConfig, SocialService};
use nagoya_storage::{MemoryReplayBlobStore, MemoryStorage};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const MD5_OF_PASSWORD: &str = "5f4dcc3b5aa765d61d8327deb882cf99";

struct RawResponse {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl RawResponse {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

struct TestServer {
    addr: std::net::SocketAddr,
    state: Arc<BanchoGatewayState>,
    repo: Arc<dyn ScoreRepository>,
    provider: Arc<LocalDirectoryProvider>,
    replays: Arc<ReplayService>,
    shutdown: tokio::sync::oneshot::Sender<()>,
    temp_root: PathBuf,
}

impl Drop for TestServer {
    fn drop(&mut self) {
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let shutdown = std::mem::replace(&mut self.shutdown, tx);
        let _ = shutdown.send(());
        drop(rx);
        let _ = std::fs::remove_dir_all(&self.temp_root);
    }
}

fn write_test_set(root: &Path, set_id: u64, diff_id: u64, status: &str) {
    let dir = root.join(set_id.to_string());
    std::fs::create_dir_all(&dir).unwrap();
    let osu = format!(
        "osu file format v14\n\n[General]\nAudioFilename: audio.wav\nMode: 0\n\n[Metadata]\nTitle:Test Song {set_id}\nArtist:Test Artist\nCreator:Test Mapper\nVersion:Normal\n\n[Difficulty]\nHPDrainRate:5\nCircleSize:4\nOverallDifficulty:5\nApproachRate:5\nSliderMultiplier:1.4\nSliderTickRate:1\n\n[TimingPoints]\n0,500,4,2,0,100,1,0\n\n[HitObjects]\n256,192,1000,1,0\n256,192,2000,1,0\n"
    );
    std::fs::write(dir.join(format!("{diff_id}.osu")), osu).unwrap();
    std::fs::write(dir.join("audio.wav"), b"RIFF....WAVEfmt ").unwrap();
    let set_json = format!(
        r#"{{"title":"Test Song {set_id}","artist":"Test Artist","creator":"Test Mapper","status":"{status}","bpm":120.0,"tags":["test"],"beatmaps":[{{"id":{diff_id},"file":"{diff_id}.osu","version":"Normal","ruleset":"osu","difficulty_rating":1.5}}]}}"#
    );
    std::fs::write(dir.join("set.json"), set_json).unwrap();
}

impl TestServer {
    async fn start(tag: &str) -> Self {
        Self::start_with_avatars(tag, None).await
    }

    async fn start_with_avatars(tag: &str, avatars_dir: Option<PathBuf>) -> Self {
        let temp_root =
            std::env::temp_dir().join(format!("nagoya-web-test-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp_root);
        let beatmaps_root = temp_root.join("beatmaps");
        std::fs::create_dir_all(&beatmaps_root).unwrap();
        write_test_set(&beatmaps_root, 9001, 90011, "ranked");
        write_test_set(&beatmaps_root, 9002, 90021, "pending");
        let provider = Arc::new(LocalDirectoryProvider::load(&beatmaps_root).unwrap());

        let storage = Arc::new(MemoryStorage::new());
        let repo: Arc<dyn ScoreRepository> = storage.clone();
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
        let ranking = Arc::new(RankingService::new(repo.clone()));
        let replays = Arc::new(ReplayService::new(
            repo.clone(),
            Arc::new(MemoryReplayBlobStore::new()),
        ));
        let mut state = BanchoGatewayState::new(
            accounts,
            sessions,
            presence,
            BanchoGatewayConfig {
                welcome_message: "Welcome to Nagoya test.".to_owned(),
                ..BanchoGatewayConfig::default()
            },
        )
        .with_social(social)
        .with_beatmaps(provider.clone())
        .with_beatmap_sets(provider.clone())
        .with_ranking(ranking)
        .with_replays(replays.clone());
        if let Some(dir) = avatars_dir {
            state = state.with_avatars_dir(dir);
        }
        let state = Arc::new(state);

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
        let app = router(state.clone());
        tokio::spawn(async move {
            axum::serve(
                listener,
                app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
            )
            .with_graceful_shutdown(async move {
                let _ = shutdown_rx.await;
            })
            .await
            .unwrap();
        });
        Self {
            addr,
            state,
            repo,
            provider,
            replays,
            shutdown: shutdown_tx,
            temp_root,
        }
    }

    async fn register(&self, username: &str) -> User {
        self.state
            .accounts
            .register(username, MD5_OF_PASSWORD, CredentialKind::StableMd5Hex)
            .await
            .unwrap()
    }

    async fn login(&self, username: &str) -> String {
        let body = format!(
            "{username}\n{MD5_OF_PASSWORD}\nb20261118.1|0|0|aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa:bb:cccccccccccccccccccccccccccccccc:dddddddddddddddddddddddddddddddd:eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee:|0\n"
        );
        let response = request(
            self.addr,
            "POST",
            "/",
            &[("User-Agent", "osu!")],
            body.as_bytes(),
        )
        .await;
        assert_eq!(response.status, 200, "login failed: {}", response.text());
        response
            .header("cho-token")
            .expect("cho-token header")
            .to_owned()
    }

    async fn logout(&self, token: &str) {
        // LOGOUT packet (id 2, empty payload except the reference i32
        // reserved field? Nagoya's encoder expects a framed packet).
        let response = request(
            self.addr,
            "POST",
            "/",
            &[("User-Agent", "osu!"), ("osu-token", token)],
            &[2, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0],
        )
        .await;
        assert_eq!(response.status, 200);
    }

    async fn beatmap_md5(&self, id: u64) -> String {
        let beatmap_id = BeatmapId::new(id).unwrap();
        self.provider.beatmap_by_id(beatmap_id).await.unwrap().md5
    }

    async fn seed_score(&self, score: Score) {
        let partition = RankingPartition::of(&score.client_kind);
        let competitive = score.competitive;
        let total = score.client_total_score;
        self.repo
            .record_submission(&ScoreRecord {
                stats: StatsUpdate {
                    user_id: score.user_id,
                    ruleset: score.ruleset,
                    category: score.ranking_category,
                    partition,
                    play_count_delta: 1,
                    pass_count_delta: i64::from(score.passed),
                    ranked_score_delta: if competitive { total } else { 0 },
                    total_score_delta: total,
                    weighted_pp: None,
                    weighted_accuracy: None,
                },
                score,
            })
            .await
            .unwrap();
    }
}

async fn request(
    addr: std::net::SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> RawResponse {
    let mut stream = TcpStream::connect(addr).await.unwrap();
    let mut head = format!(
        "{method} {path} HTTP/1.1\r\nConnection: close\r\nContent-Length: {}\r\n",
        body.len()
    );
    let mut has_host = false;
    for (k, v) in headers {
        if k.eq_ignore_ascii_case("host") {
            has_host = true;
        }
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    if !has_host {
        head.push_str(&format!("Host: {addr}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes()).await.unwrap();
    if !body.is_empty() {
        stream.write_all(body).await.unwrap();
    }
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await.unwrap();
    let pos = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("response header terminator");
    let head_text = String::from_utf8_lossy(&raw[..pos]);
    let mut lines = head_text.lines();
    let status = lines
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let headers = lines
        .filter_map(|line| {
            line.split_once(':')
                .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
        })
        .collect();
    RawResponse {
        status,
        headers,
        body: raw[pos + 4..].to_vec(),
    }
}

fn credential_query(username: &str) -> String {
    format!("u={username}&h={MD5_OF_PASSWORD}")
}

fn stable_credentials_query(username: &str) -> String {
    format!("us={username}&ha={MD5_OF_PASSWORD}")
}

#[allow(clippy::too_many_arguments)]
fn make_score(
    user_id: i32,
    beatmap_id: u64,
    pp: Option<f64>,
    total_score: i64,
    accuracy: f64,
    mods: ModConfiguration,
    category: RankingCategory,
    kind: ClientKind,
    key: &str,
    submitted_at: i64,
) -> Score {
    Score {
        id: ScoreId(0),
        user_id: UserId::new(user_id).unwrap(),
        beatmap_id: BeatmapId::new(beatmap_id).unwrap(),
        ruleset: Ruleset::Osu,
        mods,
        ranking_category: category,
        client_kind: kind,
        submission_key: key.to_owned(),
        counts: HitCounts {
            n300: 40,
            ..HitCounts::default()
        },
        judgement_stats: None,
        grade: Grade::X,
        passed: true,
        perfect: false,
        client_total_score: total_score,
        client_accuracy: Some(accuracy),
        client_max_combo: 40,
        accuracy_percent: accuracy,
        accuracy_source: AccuracySource::ServerComputed,
        competitive: true,
        unranked_reason: None,
        performance: pp.map(|pp| PerformanceAttributes {
            pp,
            algorithm_version: "rosu-pp/4.0.1".to_owned(),
            inputs_digest: "digest".to_owned(),
        }),
        replay: None,
        submitted_at: Timestamp::from_unix(submitted_at),
    }
}

fn stable_kind() -> ClientKind {
    ClientKind::Stable {
        version: "b20261118.1".to_owned(),
    }
}

fn lazer_kind() -> ClientKind {
    ClientKind::Lazer {
        version: "2026.1201.0".to_owned(),
    }
}

#[tokio::test]
async fn bancho_connect_is_an_empty_connectivity_probe() {
    let server = TestServer::start("connect").await;
    let ok = request(
        server.addr,
        "GET",
        "/web/bancho_connect.php?v=b20261118.1&u=labstable&h=abc&fx=dotnet4%7Cdotnet4%7Cdotnet4&ch=def&retry=0",
        &[("User-Agent", "osu!")],
        b"",
    )
    .await;
    assert_eq!(ok.status, 200);
    assert!(ok.body.is_empty(), "bancho_connect body must be empty");

    let missing = request(
        server.addr,
        "GET",
        "/web/bancho_connect.php?fx=dotnet4",
        &[("User-Agent", "osu!")],
        b"",
    )
    .await;
    assert_eq!(missing.status, 400);

    let long_v = format!("/web/bancho_connect.php?v={}", "a".repeat(600));
    let too_long = request(server.addr, "GET", &long_v, &[], b"").await;
    assert_eq!(too_long.status, 400);
}

#[tokio::test]
async fn getfriends_requires_online_stable_credentials_and_returns_ids() {
    let server = TestServer::start("friends").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;

    // Not online yet -> 401 even with valid credentials.
    let offline = request(
        server.addr,
        "GET",
        &format!("/web/osu-getfriends.php?{}", credential_query("alice")),
        &[],
        b"",
    )
    .await;
    assert_eq!(offline.status, 401);

    let alice_token = server.login("alice").await;
    let _bob_token = server.login("bob").await;

    // Wrong password -> 401.
    let wrong = request(
        server.addr,
        "GET",
        "/web/osu-getfriends.php?u=alice&h=00000000000000000000000000000000",
        &[],
        b"",
    )
    .await;
    assert_eq!(wrong.status, 401);

    // No friends yet: empty 200.
    let empty = request(
        server.addr,
        "GET",
        &format!("/web/osu-getfriends.php?{}", credential_query("alice")),
        &[],
        b"",
    )
    .await;
    assert_eq!(empty.status, 200);
    assert_eq!(empty.text(), "");

    let social = server.state.social.as_ref().expect("social attached");
    social.add_friend(alice.id, bob.id).await.unwrap();
    let friends = request(
        server.addr,
        "GET",
        &format!("/web/osu-getfriends.php?{}", credential_query("alice")),
        &[],
        b"",
    )
    .await;
    assert_eq!(friends.status, 200);
    assert_eq!(friends.text(), bob.id.get().to_string());

    // Logout ends online presence -> 401 again.
    server.logout(&alice_token).await;
    let after_logout = request(
        server.addr,
        "GET",
        &format!("/web/osu-getfriends.php?{}", credential_query("alice")),
        &[],
        b"",
    )
    .await;
    assert_eq!(after_logout.status, 401);
}

#[tokio::test]
async fn getbeatmapinfo_resolves_local_filename_status_md5_and_grades() {
    let server = TestServer::start("mapinfo").await;
    let alice = server.register("alice").await;
    server.login("alice").await;
    let md5 = server.beatmap_md5(90011).await;
    server
        .seed_score(make_score(
            alice.id.get(),
            90011,
            Some(100.0),
            500_000,
            99.0,
            ModConfiguration::stable_nomod(),
            RankingCategory::Vanilla,
            stable_kind(),
            "mapinfo-grade",
            100,
        ))
        .await;

    let body = serde_json::json!({
        "Filenames": ["missing - map.osu", "Test Artist - Test Song 9001 (Test Mapper) [Normal].osu"],
        "Ids": [42]
    })
    .to_string();
    let response = request(
        server.addr,
        "POST",
        &format!("/web/osu-getbeatmapinfo.php?{}", credential_query("alice")),
        &[("Content-Type", "application/json")],
        body.as_bytes(),
    )
    .await;
    assert_eq!(response.status, 200, "{}", response.text());
    assert_eq!(response.text(), format!("1|90011|9001|{md5}|1|X|N|N|N"));

    // Malformed JSON -> 400.
    let malformed = request(
        server.addr,
        "POST",
        &format!("/web/osu-getbeatmapinfo.php?{}", credential_query("alice")),
        &[("Content-Type", "application/json")],
        b"not json",
    )
    .await;
    assert_eq!(malformed.status, 400);

    // Missing auth -> 401.
    let unauthorized = request(
        server.addr,
        "POST",
        "/web/osu-getbeatmapinfo.php?u=alice&h=00000000000000000000000000000000",
        &[("Content-Type", "application/json")],
        body.as_bytes(),
    )
    .await;
    assert_eq!(unauthorized.status, 401);

    // Too many filenames -> 400 (bounded parameters).
    let many = serde_json::json!({
        "Filenames": vec!["x.osu"; 2000],
        "Ids": []
    })
    .to_string();
    let too_many = request(
        server.addr,
        "POST",
        &format!("/web/osu-getbeatmapinfo.php?{}", credential_query("alice")),
        &[("Content-Type", "application/json")],
        many.as_bytes(),
    )
    .await;
    assert_eq!(too_many.status, 400);
}

#[tokio::test]
async fn getscores_serves_stable_leaderboards_pb_and_empty_states() {
    let server = TestServer::start("getscores").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    server.login("alice").await;
    let md5_ranked = server.beatmap_md5(90011).await;
    let md5_pending = server.beatmap_md5(90021).await;

    let nomod = ModConfiguration::stable_nomod();
    let relax = ModConfiguration::Stable {
        legacy_bits: nagoya_domain::legacy_bits::RELAX,
    };
    // Vanilla Stable scores: bob has higher pp (lower score), alice
    // has higher score but lower pp -> pp ordering puts bob first.
    server
        .seed_score(make_score(
            alice.id.get(),
            90011,
            Some(100.0),
            5000,
            95.0,
            nomod.clone(),
            RankingCategory::Vanilla,
            stable_kind(),
            "v-alice",
            100,
        ))
        .await;
    server
        .seed_score(make_score(
            bob.id.get(),
            90011,
            Some(200.0),
            4000,
            90.0,
            nomod.clone(),
            RankingCategory::Vanilla,
            stable_kind(),
            "v-bob",
            50,
        ))
        .await;
    // Lazer partition on the same beatmap: must not enter Stable.
    server
        .seed_score(make_score(
            alice.id.get(),
            90011,
            Some(999.0),
            9000,
            100.0,
            nomod.clone(),
            RankingCategory::Vanilla,
            lazer_kind(),
            "lazer-alice",
            10,
        ))
        .await;
    // Relax category: orders by total score (no pp model).
    server
        .seed_score(make_score(
            alice.id.get(),
            90011,
            None,
            3000,
            90.0,
            relax.clone(),
            RankingCategory::Relax,
            stable_kind(),
            "rx-alice",
            100,
        ))
        .await;
    server
        .seed_score(make_score(
            bob.id.get(),
            90011,
            None,
            6000,
            90.0,
            relax.clone(),
            RankingCategory::Relax,
            stable_kind(),
            "rx-bob",
            100,
        ))
        .await;

    let filename = "Test Artist - Test Song 9001 (Test Mapper) [Normal].osu";
    let encoded_filename = filename
        .replace(' ', "%20")
        .replace('(', "%28")
        .replace(')', "%29")
        .replace('[', "%5B")
        .replace(']', "%5D");
    let base = format!(
        "/web/osu-osz2-getscores.php?{}&s=0&vv=4&v=1&c={md5_ranked}&f={encoded_filename}&m=0&i=9001&mods=0&h=deadbeef&a=0",
        stable_credentials_query("alice")
    );
    let response = request(server.addr, "GET", &base, &[("User-Agent", "osu!")], b"").await;
    assert_eq!(response.status, 200, "{}", response.text());
    let body_text = response.text();
    let lines: Vec<&str> = body_text.lines().collect();
    assert_eq!(lines[0], "2|false|90011|9001|2|0|");
    assert_eq!(lines[1], "0");
    assert_eq!(lines[2], "Test Artist - Test Song 9001 [Normal]");
    assert_eq!(lines[3], "1.5");
    // Personal best for alice: rank 2, total score 5000.
    let pb = lines[4].split('|').collect::<Vec<_>>();
    assert_eq!(pb[1], "alice");
    assert_eq!(pb[2], "5000");
    assert_eq!(pb[13], "2");
    assert_eq!(pb[15], "0"); // no replay claimed
                             // Leaderboard rows: bob (#1 pp 200), alice (#2 pp 100). No lazer row.
    let row1 = lines[5].split('|').collect::<Vec<_>>();
    let row2 = lines[6].split('|').collect::<Vec<_>>();
    assert_eq!(row1[1], "bob");
    assert_eq!(row1[13], "1");
    assert_eq!(row2[1], "alice");
    assert_eq!(row2[13], "2");
    assert_eq!(lines.len(), 7, "only the two stable vanilla rows");
    assert!(!body_text.contains("9000"), "lazer partition must not leak");

    // Relax category request (mods RELAX bit = 128) uses its own rows and
    // score ordering: bob 6000 before alice 3000.
    let relax_query = base.replace("mods=0", "mods=128");
    let relax_response = request(
        server.addr,
        "GET",
        &relax_query,
        &[("User-Agent", "osu!")],
        b"",
    )
    .await;
    assert_eq!(relax_response.status, 200);
    let relax_body = relax_response.text();
    let relax_lines: Vec<&str> = relax_body.lines().collect();
    assert_eq!(relax_lines[0], "2|false|90011|9001|2|0|");
    assert_eq!(relax_lines[4].split('|').collect::<Vec<_>>()[1], "alice");
    assert_eq!(relax_lines[4].split('|').collect::<Vec<_>>()[2], "3000");
    assert_eq!(relax_lines[5].split('|').collect::<Vec<_>>()[1], "bob");
    assert_eq!(relax_lines[6].split('|').collect::<Vec<_>>()[1], "alice");

    // Autopilot category has no scores: honest empty leaderboard.
    let ap_query = base.replace("mods=0", "mods=8192");
    let ap_response = request(
        server.addr,
        "GET",
        &ap_query,
        &[("User-Agent", "osu!")],
        b"",
    )
    .await;
    assert_eq!(ap_response.status, 200);
    assert_eq!(
        ap_response.text(),
        "2|false|90011|9001|0|0|\n0\nTest Artist - Test Song 9001 [Normal]\n1.5\n\n"
    );

    // Unsupported scope (mods leaderboard v=2) returns an honest empty
    // leaderboard instead of unfiltered rows.
    let scoped = base.replace("v=1", "v=2");
    let scoped_response =
        request(server.addr, "GET", &scoped, &[("User-Agent", "osu!")], b"").await;
    assert_eq!(scoped_response.status, 200);
    assert!(scoped_response
        .text()
        .starts_with("2|false|90011|9001|0|0|\n"));

    // Editor song-select request: no leaderboard rows.
    let editor = base.replace("s=0", "s=1");
    let editor_response =
        request(server.addr, "GET", &editor, &[("User-Agent", "osu!")], b"").await;
    assert_eq!(editor_response.status, 200);
    assert!(editor_response
        .text()
        .starts_with("2|false|90011|9001|0|0|\n"));

    // Unknown map -> -1|false (unknown md5 and unknown filename).
    let unknown = base
        .replace(&md5_ranked, &"0".repeat(32))
        .replace(&encoded_filename, "unknown-map.osu");
    let unknown_response =
        request(server.addr, "GET", &unknown, &[("User-Agent", "osu!")], b"").await;
    assert_eq!(unknown_response.status, 200);
    assert_eq!(unknown_response.text(), "-1|false");

    // Known filename with a different md5 -> needs update: 1|false.
    let needs_update = base.replace(&md5_ranked, &"1".repeat(32));
    let needs_update_response = request(
        server.addr,
        "GET",
        &needs_update,
        &[("User-Agent", "osu!")],
        b"",
    )
    .await;
    assert_eq!(needs_update_response.status, 200);
    assert_eq!(needs_update_response.text(), "1|false");

    // Unranked map -> 0|false (no leaderboard).
    let pending = base.replace(&md5_ranked, &md5_pending);
    let pending_response =
        request(server.addr, "GET", &pending, &[("User-Agent", "osu!")], b"").await;
    assert_eq!(pending_response.status, 200);
    assert_eq!(pending_response.text(), "0|false");

    // Bounds/validation and auth.
    let bad_mode = base.replace("m=0", "m=9");
    assert_eq!(
        request(server.addr, "GET", &bad_mode, &[], b"")
            .await
            .status,
        400
    );
    let bad_md5 = base.replace(&md5_ranked, "short");
    assert_eq!(
        request(server.addr, "GET", &bad_md5, &[], b"").await.status,
        400
    );
    let bad_scope = base.replace("v=1", "v=9");
    assert_eq!(
        request(server.addr, "GET", &bad_scope, &[], b"")
            .await
            .status,
        400
    );
    let wrong_auth = base.replace(MD5_OF_PASSWORD, "00000000000000000000000000000000");
    assert_eq!(
        request(server.addr, "GET", &wrong_auth, &[], b"")
            .await
            .status,
        401
    );
}

#[tokio::test]
async fn avatar_host_serves_operator_files_and_honest_404() {
    let avatars = std::env::temp_dir().join(format!("nagoya-web-avatars-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&avatars);
    std::fs::create_dir_all(&avatars).unwrap();
    std::fs::write(avatars.join("3.png"), b"\x89PNG\r\n\x1a\navatar").unwrap();

    let server = TestServer::start_with_avatars("avatars", Some(avatars.clone())).await;
    let served = request(
        server.addr,
        "GET",
        "/3",
        &[("Host", "a.localhost"), ("User-Agent", "osu!")],
        b"",
    )
    .await;
    assert_eq!(served.status, 200);
    assert_eq!(served.header("content-type"), Some("image/png"));
    assert_eq!(served.body, b"\x89PNG\r\n\x1a\navatar");

    // No such id and no default.jpg -> 404.
    let missing = request(
        server.addr,
        "GET",
        "/4",
        &[("Host", "a.localhost"), ("User-Agent", "osu!")],
        b"",
    )
    .await;
    assert_eq!(missing.status, 404);

    // default.jpg fallback (reference Caddy/nginx try_files contract).
    std::fs::write(avatars.join("default.jpg"), b"\xff\xd8\xffdefault").unwrap();
    let fallback = request(
        server.addr,
        "GET",
        "/4",
        &[("Host", "a.localhost"), ("User-Agent", "osu!")],
        b"",
    )
    .await;
    assert_eq!(fallback.status, 200);
    assert_eq!(fallback.header("content-type"), Some("image/jpeg"));
    assert_eq!(fallback.body, b"\xff\xd8\xffdefault");

    // Same path on another host is not an avatar request.
    let other_host = request(
        server.addr,
        "GET",
        "/3",
        &[("Host", "osu.localhost"), ("User-Agent", "osu!")],
        b"",
    )
    .await;
    assert_eq!(other_host.status, 404);

    // Non-numeric path rejected without filesystem lookup.
    let invalid = request(
        server.addr,
        "GET",
        "/not-a-user",
        &[("Host", "a.localhost"), ("User-Agent", "osu!")],
        b"",
    )
    .await;
    assert_eq!(invalid.status, 404);

    // Without a configured avatar directory the host answers 404.
    let bare = TestServer::start("avatars-none").await;
    let no_dir = request(
        bare.addr,
        "GET",
        "/3",
        &[("Host", "a.localhost"), ("User-Agent", "osu!")],
        b"",
    )
    .await;
    assert_eq!(no_dir.status, 404);

    let _ = std::fs::remove_dir_all(&avatars);
}

#[tokio::test]
async fn replay_reference_marks_has_replay_honestly() {
    let server = TestServer::start("replay-flag").await;
    let alice = server.register("alice").await;
    server.login("alice").await;
    let md5 = server.beatmap_md5(90011).await;
    let mut score = make_score(
        alice.id.get(),
        90011,
        Some(50.0),
        1234,
        98.0,
        ModConfiguration::stable_nomod(),
        RankingCategory::Vanilla,
        stable_kind(),
        "replay-score",
        100,
    );
    score.replay = Some(ReplayReference {
        score_id: ScoreId(1),
        format: nagoya_domain::ReplayFormat::StableOsr,
        storage_key: "1.osr".to_owned(),
        md5: "d41d8cd98f00b204e9800998ecf8427e".to_owned(),
    });
    server.seed_score(score).await;
    let query = format!(
        "/web/osu-osz2-getscores.php?{}&s=0&vv=4&v=1&c={md5}&f=map.osu&m=0&i=9001&mods=0&h=deadbeef&a=0",
        stable_credentials_query("alice")
    );
    let response = request(server.addr, "GET", &query, &[("User-Agent", "osu!")], b"").await;
    assert_eq!(response.status, 200);
    let body_text = response.text();
    let lines: Vec<&str> = body_text.lines().collect();
    // PB line and score row both report has_replay=1 only when stored.
    assert_eq!(lines[4].split('|').collect::<Vec<_>>()[15], "1");
    assert_eq!(lines[5].split('|').collect::<Vec<_>>()[15], "1");
}

#[tokio::test]
async fn stable_getreplay_serves_authenticated_online_replay_and_honest_404s() {
    let server = TestServer::start("getreplay").await;
    let alice = server.register("alice").await;
    server.login("alice").await;
    let score = make_score(
        alice.id.get(),
        90011,
        Some(50.0),
        1234,
        98.0,
        ModConfiguration::stable_nomod(),
        RankingCategory::Vanilla,
        stable_kind(),
        "getreplay-score",
        100,
    );
    server.seed_score(score).await;
    let replay_bytes = b"\x00\x01synthetic-stable-osr-payload\xfe\xff".to_vec();
    server
        .replays
        .attach_replay(
            ScoreId(1),
            nagoya_domain::ReplayFormat::StableOsr,
            &replay_bytes,
        )
        .await
        .unwrap();
    let credentials = format!("u=alice&h={MD5_OF_PASSWORD}");

    let ok = request(
        server.addr,
        "GET",
        &format!("/web/osu-getreplay.php?{credentials}&m=0&c=1"),
        &[("User-Agent", "osu!")],
        b"",
    )
    .await;
    assert_eq!(ok.status, 200);
    assert_eq!(ok.body, replay_bytes);
    assert_eq!(
        ok.header("content-type"),
        Some("application/octet-stream"),
        "stable replay is served as binary"
    );
    assert_eq!(
        ok.header("content-disposition"),
        Some("attachment; filename=\"1.osr\"")
    );

    // Score with replay metadata cleared is an honest 404 (not empty 200).
    let second = make_score(
        alice.id.get(),
        90011,
        Some(40.0),
        900,
        90.0,
        ModConfiguration::stable_nomod(),
        RankingCategory::Vanilla,
        stable_kind(),
        "getreplay-no-blob",
        100,
    );
    server.seed_score(second).await;
    let missing = request(
        server.addr,
        "GET",
        &format!("/web/osu-getreplay.php?{credentials}&m=0&c=2"),
        &[("User-Agent", "osu!")],
        b"",
    )
    .await;
    assert_eq!(missing.status, 404);
    assert!(missing.body.is_empty());

    // Unknown score id → 404.
    let unknown = request(
        server.addr,
        "GET",
        &format!("/web/osu-getreplay.php?{credentials}&m=0&c=999"),
        &[("User-Agent", "osu!")],
        b"",
    )
    .await;
    assert_eq!(unknown.status, 404);

    // Invalid mode/score id are rejected; unauthenticated is 401.
    for bad in ["m=4&c=1", "m=0&c=-1", "m=x&c=1", "m=0&c=x"] {
        let response = request(
            server.addr,
            "GET",
            &format!("/web/osu-getreplay.php?{credentials}&{bad}"),
            &[("User-Agent", "osu!")],
            b"",
        )
        .await;
        assert_eq!(response.status, 400, "{bad}");
    }
    let anon = request(
        server.addr,
        "GET",
        "/web/osu-getreplay.php?u=alice&h=wrong&c=1&m=0",
        &[("User-Agent", "osu!")],
        b"",
    )
    .await;
    assert_eq!(anon.status, 401);
}

#[tokio::test]
async fn stable_markasread_updates_shared_pm_read_state() {
    let server = TestServer::start("markasread").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let social = server.state.social.as_ref().unwrap().clone();
    // Bob has friended alice so alice may send him a PM (friend-only DMs).
    social.add_friend(bob.id, alice.id).await.unwrap();
    let outcome = social
        .send_private_message(alice.id, "bob", "read me", false, None)
        .await
        .unwrap();
    let message_id = outcome.message.id;
    server.login("alice").await;
    let credentials = format!("u=alice&h={MD5_OF_PASSWORD}");

    let response = request(
        server.addr,
        "GET",
        &format!("/web/osu-markasread.php?{credentials}&channel=bob"),
        &[("User-Agent", "osu!")],
        b"",
    )
    .await;
    assert_eq!(response.status, 200);
    assert!(response.body.is_empty());
    let membership = social
        .find_membership(outcome.channel.id, alice.id)
        .await
        .unwrap()
        .expect("alice is a PM participant");
    assert_eq!(
        membership.last_read_message_id,
        Some(message_id),
        "stable mark-as-read advances the shared channel read marker"
    );

    // Public/unknown channel names and empty channel are silent no-ops.
    for channel in ["%23osu", "nobody", ""] {
        let response = request(
            server.addr,
            "GET",
            &format!("/web/osu-markasread.php?{credentials}&channel={channel}"),
            &[("User-Agent", "osu!")],
            b"",
        )
        .await;
        assert_eq!(response.status, 200, "channel={channel}");
        assert!(response.body.is_empty());
    }
    let anon = request(
        server.addr,
        "GET",
        "/web/osu-markasread.php?u=alice&h=wrong&channel=bob",
        &[("User-Agent", "osu!")],
        b"",
    )
    .await;
    assert_eq!(anon.status, 401);
    let _ = bob;
}
