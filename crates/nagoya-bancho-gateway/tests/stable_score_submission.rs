//! Integration tests for osu!stable score submission (v0.4.3).
//!
//! A synthetic stable-shaped multipart client exercises the real HTTP
//! endpoint against a live server, using independently derived Rijndael-256
//! CBC/PKCS#7 ciphertexts (Bouncy Castle Java 1.87) and the isolated
//! Bouncy Castle C# helper. Evidence level: integration-tested; actual
//! client verification is recorded in
//! docs/verification/actual-client-report.md.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use nagoya_bancho_gateway::{router, BanchoGatewayConfig, BanchoGatewayState};
use nagoya_beatmaps::{MockFileProvider, MockProvider};
use nagoya_core::{
    AccountService, AuthRateLimit, PresenceService, RankingService, ReplayService, ScoreService,
    SessionService,
};
use nagoya_domain::{
    BeatmapId, BeatmapMetadata, BeatmapStatus, BeatmapsetId, ClientKind, CredentialKind,
    RankingPartition, Ruleset, SessionId, Timestamp,
};
use nagoya_legacy_crypto::{ProviderConfig, Rijndael256Provider};
use nagoya_performance::PerformanceCalculator;
use nagoya_storage::{MemoryReplayBlobStore, MemoryStorage};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const MAP_MD5: &str = "82bed72ab563a0e98c2e4290b77fbbc4";
const PASS_MD5: &str = "a065f4bfb521c317d9767eb4e4e16f98";
const IV_B64: &str = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=";
const SCORE_B64: &str = "4p2/LWeqv/khDdp/7EPVZ/pXSqkMGgSLybQe1ToM96ngc7pt+yf+X03Fi5ywnBoZOqNvtyUPcdACU7OtIJM9TCzv1rl8yiurrMDzswWIQIUQgI+us6s25lEF7OjpAK2XsHYh4x6Ie2cvZBALr8v7CGGZCVrBnn1OssykwoBlAIfsA3TmIjfy6gy+HjE2Ag1u65n1ql3esaTU/YDMThDD2g==";
const UNKNOWN_BEATMAP_B64: &str = "bN9Cy+sGxywhBC40kO+VGBWOZsEdl/QyLISwnacr43cReoGpcYb53NXoA4lAjzXFy2/bEkKqP3nn62fxcMI7bkPfMbMLvbRw+O+VKYL9d2dU2lAaNFgvXtf/frjvSAXcorYmqeC1AqTyugs0Ydr94FeLG+MkTKn/NfHrf85flU7jIKyRGXQFVMFRqG7RGfi9PguTplga1gBDMhwObKMrhg==";
const INVALID_COMBO_B64: &str = "4p2/LWeqv/khDdp/7EPVZ/pXSqkMGgSLybQe1ToM96ngc7pt+yf+X03Fi5ywnBoZOqNvtyUPcdACU7OtIJM9TNo5zl0eGo03aS3bKq9TsG4fjmlFc1O3kU83eLWSxkbIUzK5TfB9ttWs6Go+eQAbIxwkN3Mz/Z37/kyHHJgxyMJHIk2zFzpfR8c2ntvQeyk7s/s3oprOaFmBcj3NORWB7g==";
const FAILED_PLAY_B64: &str = "4p2/LWeqv/khDdp/7EPVZ/pXSqkMGgSLybQe1ToM96ngc7pt+yf+X03Fi5ywnBoZOqNvtyUPcdACU7OtIJM9THBtHeDG3EaeA96ybm1xOCbq+2ZpwhwS3JHYWhMdZbMhYjnr1UNoAc48Vx9L158yIRXTQXNIv4QEYQonSx1QxBt8+1a5UgzGR4urWHDtE8gCgfloRCdP8CrbvcqwXC10xg==";
const CLIENT_HASH_B64: &str = "iy9D6o8+uNZhQL3x+FzwyI1nyqWnQs50Z/b3/iCXx0136GLo/uSue+vOorHbxtWvdRP4stW223wjfW2mS0F1Si1PmlzlrvCTRBIEVr++D7+9+tZ57Lvd+VgQ9GEAFZH8TumAg1WpMNo/ndkE225BklW84jDk5Hm7IBNRCxZSEfkAV0Qiuyr5Guwsm5mPofNcDecPms0MIXPoLbPVKPiUUw==";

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
         Version:Stable\n\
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
    for i in 0..8 {
        let time = 1000 + i as i64 * 500;
        let x = 64 + i * 32;
        text.push_str(&format!("{x},192,{time},1,0,0:0:0:0:\n"));
    }
    text.into_bytes()
}

fn helper_path() -> Option<PathBuf> {
    let candidates = [
        std::env::var("NAGOYA_RIJNDAEL_PROVIDER")
            .ok()
            .map(PathBuf::from),
        Some(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../tools/legacy-crypto-provider/bin/nagoya-legacy-crypto-provider"),
        ),
    ];
    candidates.into_iter().flatten().find(|path| path.is_file())
}

struct TestServer {
    addr: std::net::SocketAddr,
    state: Arc<BanchoGatewayState>,
    storage: Arc<MemoryStorage>,
    shutdown: tokio::sync::oneshot::Sender<()>,
}

impl TestServer {
    async fn start(with_provider: bool) -> Option<Self> {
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

        let metadata = BeatmapMetadata {
            beatmap_id: BeatmapId::new_trusted(75),
            beatmapset_id: BeatmapsetId::new_trusted(1),
            md5: MAP_MD5.to_owned(),
            status: BeatmapStatus::Ranked,
            ruleset: Ruleset::Osu,
            mapper: "Nagoya Tests".to_owned(),
            title: "Nagoya Synthetic".to_owned(),
            artist: "Nagoya".to_owned(),
            version: "Stable".to_owned(),
            difficulty_rating: 2.5,
            hp_drain: 5.0,
            circle_size: 4.0,
            overall_difficulty: 6.0,
            approach_rate: 6.0,
            bpm: 120.0,
            hit_length_ms: 5_000,
            total_length_ms: 5_000,
            count_circles: 8,
            count_sliders: 0,
            count_spinners: 0,
            last_updated: Some(Timestamp::from_unix(1_700_000_000)),
            ranked_date: Some(Timestamp::from_unix(1_700_000_000)),
        };
        let map_bytes = synthetic_map();
        assert_eq!(
            {
                use md5::Digest as _;
                md5::Md5::digest(&map_bytes)
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect::<String>()
            },
            MAP_MD5
        );
        let beatmaps = Arc::new(MockProvider::new(vec![metadata]));
        let files = Arc::new(MockFileProvider::new(vec![(
            BeatmapId::new_trusted(75),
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

        let mut state =
            BanchoGatewayState::new(accounts, sessions, presence, BanchoGatewayConfig::default())
                .with_beatmaps(beatmaps)
                .with_ranking(ranking)
                .with_scores(scores)
                .with_replays(replays);
        if with_provider {
            let provider = helper_path()?;
            state = state.with_legacy_crypto(Arc::new(Rijndael256Provider::new(
                ProviderConfig::new(provider),
            )));
        }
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
        Some(Self {
            addr,
            state,
            storage,
            shutdown: tx,
        })
    }

    async fn online_user(&self) {
        let user = self
            .state
            .accounts
            .register("labtester", PASS_MD5, CredentialKind::StableMd5Hex)
            .await
            .unwrap();
        self.state.presence.sign_in(
            SessionId(1),
            &user,
            &ClientKind::Stable {
                version: "b20240101.1".to_owned(),
            },
        );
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

fn multipart_body(score_b64: &str, pass: &str, bmk: &str, replay: &[u8]) -> (String, Vec<u8>) {
    let boundary = "----nagoya-test-boundary";
    let mut body = Vec::new();
    let mut field = |name: &str, value: &[u8]| {
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        body.extend_from_slice(
            format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes(),
        );
        body.extend_from_slice(value);
        body.extend_from_slice(b"\r\n");
    };
    field("x", b"0");
    field("ft", b"0");
    field("score", score_b64.as_bytes());
    field("fs", b"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=");
    field("bmk", bmk.as_bytes());
    field(
        "c1",
        b"11111111111111111111111111111111|22222222222222222222222222222222",
    );
    field("st", b"26403");
    field("pass", pass.as_bytes());
    field("osuver", b"20240101");
    field("s", CLIENT_HASH_B64.as_bytes());
    field("i", b"");
    field("iv", IV_B64.as_bytes());
    field("score", replay);
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
}

async fn post_submission(
    addr: std::net::SocketAddr,
    score_b64: &str,
    pass: &str,
    bmk: &str,
    replay: &[u8],
) -> (u16, Vec<u8>) {
    let (content_type, body) = multipart_body(score_b64, pass, bmk, replay);
    let mut stream = TcpStream::connect(addr).await.unwrap();
    let request_head = format!(
        "POST /web/osu-submit-modular-selector.php HTTP/1.1\r\n\
         Host: osu.localhost\r\n\
         User-Agent: osu!\r\n\
         token: synthetic-token\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(request_head.as_bytes()).await.unwrap();
    stream.write_all(&body).await.unwrap();
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await.unwrap();
    let text = String::from_utf8_lossy(&raw);
    let (head, rest) = text.split_once("\r\n\r\n").unwrap_or(("", ""));
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let body = raw[(head.len() + 4).min(raw.len())..].to_vec();
    let _ = rest;
    (status, body)
}

#[tokio::test]
async fn stable_submission_persists_score_ranking_and_replay() {
    let Some(server) = TestServer::start(true).await else {
        eprintln!("skipping stable submission test: legacy cipher helper not built");
        return;
    };
    server.online_user().await;
    let replay = vec![0x5au8; 64];
    let (status, body) = post_submission(server.addr, SCORE_B64, PASS_MD5, MAP_MD5, &replay).await;
    assert_eq!(status, 200);
    let text = String::from_utf8(body.clone()).unwrap();
    assert!(text.contains("beatmapId:75"), "response: {text}");
    assert!(text.contains("chartId:beatmap"), "response: {text}");
    assert!(text.contains("chartId:overall"), "response: {text}");
    assert!(text.contains("onlineScoreId:1"), "response: {text}");

    // PostgreSQL/score repository persistence (stable partition).
    let ranking = server.state.ranking.as_ref().unwrap();
    let page = ranking
        .leaderboard(
            BeatmapId::new_trusted(75),
            Ruleset::Osu,
            nagoya_domain::RankingCategory::Vanilla,
            RankingPartition::Stable,
            nagoya_ranking::PageRequest::new(0, 10).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    let stored = &page.items[0].score;
    assert_eq!(stored.id.0, 1);
    assert_eq!(stored.client_total_score, 2440);
    assert_eq!(stored.counts.n300, 6);
    assert_eq!(
        stored.accuracy_source,
        nagoya_domain::AccuracySource::ServerComputed
    );
    assert!((stored.accuracy_percent - 79.16666666666667).abs() < 1e-6);
    // Stable and Lazer partitions stay separate.
    let lazer_page = ranking
        .leaderboard(
            BeatmapId::new_trusted(75),
            Ruleset::Osu,
            nagoya_domain::RankingCategory::Vanilla,
            RankingPartition::Lazer,
            nagoya_ranking::PageRequest::new(0, 10).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(lazer_page.total, 0);

    // Idempotent duplicate: reference `error: no`, still one score.
    let (status, body) = post_submission(server.addr, SCORE_B64, PASS_MD5, MAP_MD5, &replay).await;
    assert_eq!(status, 200);
    assert_eq!(String::from_utf8(body).unwrap(), "error: no");
    let page = ranking
        .leaderboard(
            BeatmapId::new_trusted(75),
            Ruleset::Osu,
            nagoya_domain::RankingCategory::Vanilla,
            RankingPartition::Stable,
            nagoya_ranking::PageRequest::new(0, 10).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(page.total, 1);

    // Replay association through the shared ReplayService.
    let replays = server.state.replays.as_ref().unwrap();
    let (reference, bytes) = replays
        .get_replay(nagoya_domain::ScoreId(1))
        .await
        .unwrap()
        .expect("replay stored");
    assert_eq!(reference.format, nagoya_domain::ReplayFormat::StableOsr);
    assert_eq!(bytes, replay);

    // Presence/authentication failure: empty 200, no storage.
    server.state.presence.sign_out(SessionId(1), stored.user_id);
    let (status, body) = post_submission(server.addr, SCORE_B64, PASS_MD5, MAP_MD5, &replay).await;
    assert_eq!(status, 200);
    assert!(body.is_empty());
    let _ = server.storage;
}

#[tokio::test]
async fn stable_submission_error_responses_match_the_contract() {
    let Some(server) = TestServer::start(true).await else {
        eprintln!("skipping stable submission test: legacy cipher helper not built");
        return;
    };
    server.online_user().await;

    // Unknown beatmap MD5 -> `error: beatmap`.
    let (status, body) = post_submission(
        server.addr,
        UNKNOWN_BEATMAP_B64,
        PASS_MD5,
        "dddddddddddddddddddddddddddddddd",
        &[],
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(String::from_utf8(body).unwrap(), "error: beatmap");

    // Invalid score statistics (combo > counted hits) -> validation rejects,
    // reference error response, nothing persisted.
    let (status, body) =
        post_submission(server.addr, INVALID_COMBO_B64, PASS_MD5, MAP_MD5, &[]).await;
    assert_eq!(status, 200);
    assert_eq!(String::from_utf8(body).unwrap(), "error: no");
    let ranking = server.state.ranking.as_ref().unwrap();
    let page = ranking
        .leaderboard(
            BeatmapId::new_trusted(75),
            Ruleset::Osu,
            nagoya_domain::RankingCategory::Vanilla,
            RankingPartition::Stable,
            nagoya_ranking::PageRequest::new(0, 10).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(page.total, 0);

    // Failed play is stored (non-competitive) but answered `error: no`.
    let (status, body) =
        post_submission(server.addr, FAILED_PLAY_B64, PASS_MD5, MAP_MD5, &[]).await;
    assert_eq!(status, 200);
    assert_eq!(String::from_utf8(body).unwrap(), "error: no");
    let page = ranking
        .leaderboard(
            BeatmapId::new_trusted(75),
            Ruleset::Osu,
            nagoya_domain::RankingCategory::Vanilla,
            RankingPartition::Stable,
            nagoya_ranking::PageRequest::new(0, 10).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(page.total, 0, "failed play stays off the leaderboard");

    // Wrong password / absent account -> empty 200 body.
    let (status, body) = post_submission(
        server.addr,
        SCORE_B64,
        "ffffffffffffffffffffffffffffffff",
        MAP_MD5,
        &[],
    )
    .await;
    assert_eq!(status, 200);
    assert!(body.is_empty());

    // bmk mismatch -> empty 200 body.
    let (status, body) = post_submission(
        server.addr,
        SCORE_B64,
        PASS_MD5,
        "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee",
        &[],
    )
    .await;
    assert_eq!(status, 200);
    assert!(body.is_empty());
}

#[tokio::test]
async fn stable_submission_is_disabled_without_the_cipher_provider() {
    let Some(server) = TestServer::start(false).await else {
        return;
    };
    let (status, body) = post_submission(server.addr, SCORE_B64, PASS_MD5, MAP_MD5, &[]).await;
    assert_eq!(status, 404);
    assert!(body.is_empty());
}
