//! End-to-end score lifecycle tests over the in-memory adapter.
//!
//! A synthetic client path exercises the complete lifecycle through the
//! application services: account creation → authentication → beatmap
//! metadata retrieval → score submission → validation → performance
//! calculation → leaderboard update → statistics update, plus duplicate
//! rejection, category separation and failure paths.
//!
//! All beatmaps are synthetic (generated below); no copyrighted files
//! are used. Evidence level: integration-tested with synthetic clients;
//! no real osu! client was used (docs/compatibility.md).

use std::sync::Arc;
use std::time::Duration;

use md5::Digest as _;
use nagoya_beatmaps::{
    BeatmapProvider, CachingProvider, MemoryBeatmapCache, MockFileProvider, MockProvider,
};
use nagoya_core::{
    AccountService, AuthRateLimit, RankingService, ScoreService, SessionService, SubmitError,
};
use nagoya_domain::{
    BeatmapId, BeatmapMetadata, BeatmapStatus, BeatmapsetId, ClientKind, CredentialKind, Grade,
    RankingCategory, RankingPartition, Ruleset, Timestamp, UserId,
};
use nagoya_performance::PerformanceCalculator;
use nagoya_ranking::PageRequest;
use nagoya_scoring::{HitCounts, ScoreSubmission};
use nagoya_storage::MemoryStorage;

const MD5_OF_PASSWORD: &str = "5f4dcc3b5aa765d61d8327deb882cf99";
const BEATMAP_ID: u64 = 75;

/// Generate a minimal valid synthetic .osu file (see
/// nagoya-performance tests for the same generator).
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

struct Fixture {
    #[allow(dead_code)]
    storage: Arc<MemoryStorage>,
    accounts: AccountService,
    #[allow(dead_code)]
    sessions: SessionService,
    scores: ScoreService,
    ranking: RankingService,
    beatmaps: Arc<MockProvider>,
    map_md5: String,
    objects: usize,
}

impl Fixture {
    fn new() -> Self {
        Self::with_status(BeatmapStatus::Ranked)
    }

    fn with_status(status: BeatmapStatus) -> Self {
        let storage = Arc::new(MemoryStorage::new());
        let objects = 300;
        let map_bytes = synthetic_map(objects);
        let map_md5 = md5_hex(&map_bytes);
        let metadata = BeatmapMetadata {
            beatmap_id: BeatmapId::new_trusted(BEATMAP_ID),
            beatmapset_id: BeatmapsetId::new_trusted(1),
            md5: map_md5.clone(),
            status,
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
            ranked_date: Some(Timestamp::from_unix(1_600_000_000)),
        };
        let beatmaps = Arc::new(MockProvider::new(vec![metadata]));
        let provider: Arc<dyn BeatmapProvider> = Arc::new(CachingProvider::new(
            beatmaps.clone(),
            MemoryBeatmapCache::new(),
            Duration::from_secs(3600),
        ));
        let files = Arc::new(MockFileProvider::new(vec![(
            BeatmapId::new_trusted(BEATMAP_ID),
            map_bytes,
        )]));
        let accounts = AccountService::new(
            storage.clone(),
            AuthRateLimit {
                capacity: 100,
                refill_per_sec: 10.0,
            },
        );
        let sessions = SessionService::new(storage.clone(), Duration::from_secs(3600));
        let scores = ScoreService::new(
            storage.clone(),
            provider,
            files,
            PerformanceCalculator::new(),
        );
        let ranking = RankingService::new(storage.clone());
        Self {
            storage,
            accounts,
            sessions,
            scores,
            ranking,
            beatmaps,
            map_md5,
            objects,
        }
    }

    async fn register(&self, username: &str) -> UserId {
        self.accounts
            .register(username, MD5_OF_PASSWORD, CredentialKind::StableMd5Hex)
            .await
            .unwrap()
            .id
    }

    #[allow(clippy::too_many_arguments)]
    fn submission(
        &self,
        user_id: UserId,
        key: &str,
        mods: nagoya_domain::ModConfiguration,
        counts: HitCounts,
        total_score: i64,
        combo: u32,
        passed: bool,
    ) -> ScoreSubmission {
        ScoreSubmission {
            submission_key: key.to_owned(),
            user_id,
            beatmap_id: BeatmapId::new_trusted(BEATMAP_ID),
            beatmap_md5: self.map_md5.clone(),
            ruleset: Ruleset::Osu,
            mods,
            client_kind: ClientKind::Stable {
                version: "b20240101".to_owned(),
            },
            counts,
            judgement_stats: None,
            total_score,
            max_combo: combo,
            perfect: false,
            passed,
            grade: if passed { Grade::S } else { Grade::F },
            client_accuracy: None,
            accuracy_cross_checkable: true,
            submitted_at: Timestamp::now(),
        }
    }

    fn ss_counts(&self) -> HitCounts {
        HitCounts {
            n300: self.objects as u32,
            n100: 0,
            n50: 0,
            n_geki: 0,
            n_katu: 0,
            n_miss: 0,
        }
    }
}

#[tokio::test]
async fn complete_score_lifecycle() {
    let fixture = Fixture::new();

    // 1. Account creation.
    let user_id = fixture.register("alice").await;

    // 2. Client authentication.
    let user = fixture
        .accounts
        .authenticate(
            "alice",
            MD5_OF_PASSWORD,
            CredentialKind::StableMd5Hex,
            "127.0.0.1",
        )
        .await
        .unwrap();
    assert_eq!(user.id, user_id);

    // 3. Beatmap metadata retrieval (through the caching provider).
    let metadata = fixture
        .beatmaps
        .beatmap_by_md5(&fixture.map_md5)
        .await
        .unwrap();
    assert_eq!(metadata.beatmap_id.get(), BEATMAP_ID);
    assert!(metadata.is_ranked_like());

    // 4-6. Score submission → validation → performance calculation.
    let submission = fixture.submission(
        user_id,
        "checksum-1",
        nagoya_domain::ModConfiguration::stable_nomod(),
        fixture.ss_counts(),
        1_000_000,
        fixture.objects as u32,
        true,
    );
    let outcome = fixture.scores.submit(user_id, submission).await.unwrap();
    assert!(!outcome.duplicate);
    let score = &outcome.score;
    assert!(score.competitive, "score must be competitive: {score:?}");
    assert_eq!(score.ranking_category, RankingCategory::Vanilla);
    let perf = score.performance.as_ref().expect("pp calculated");
    assert!(perf.pp > 0.0, "server-computed pp must be positive");
    assert_eq!(perf.algorithm_version, "rosu-pp/4.0.1");
    assert_eq!(perf.inputs_digest.len(), 64);
    assert!(score.id.0 > 0, "adapter assigned a score ID");

    // 7. Leaderboard update.
    let page = fixture
        .ranking
        .leaderboard(
            BeatmapId::new_trusted(BEATMAP_ID),
            Ruleset::Osu,
            RankingCategory::Vanilla,
            RankingPartition::Stable,
            PageRequest::first(),
        )
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].position, 1);
    assert_eq!(page.items[0].score.id, score.id);

    // 8. Personal statistics update.
    let stats = fixture
        .ranking
        .player_statistics(
            user_id,
            Ruleset::Osu,
            RankingCategory::Vanilla,
            RankingPartition::Stable,
        )
        .await
        .unwrap()
        .expect("statistics recorded");
    assert_eq!(stats.play_count, 1);
    assert_eq!(stats.pass_count, 1);
    assert_eq!(stats.ranked_score, 1_000_000);
    assert_eq!(stats.total_score, 1_000_000);
    assert!(stats.weighted_pp > 0.0);
    assert!((stats.weighted_accuracy - 100.0).abs() < 1e-6);
    assert_eq!(stats.global_rank, Some(1));

    // Global ranking contains the player.
    let global = fixture
        .ranking
        .global_ranking(
            Ruleset::Osu,
            RankingCategory::Vanilla,
            RankingPartition::Stable,
            PageRequest::first(),
        )
        .await
        .unwrap();
    assert_eq!(global.total, 1);
    assert_eq!(global.items[0].user_id, user_id);

    // Personal best on the beatmap.
    let best = fixture
        .ranking
        .player_best(
            user_id,
            BeatmapId::new_trusted(BEATMAP_ID),
            Ruleset::Osu,
            RankingCategory::Vanilla,
            RankingPartition::Stable,
        )
        .await
        .unwrap()
        .expect("personal best");
    assert_eq!(best.id, score.id);
}

#[tokio::test]
async fn duplicate_submission_is_idempotent() {
    let fixture = Fixture::new();
    let user_id = fixture.register("alice").await;
    let submission = fixture.submission(
        user_id,
        "checksum-dup",
        nagoya_domain::ModConfiguration::stable_nomod(),
        fixture.ss_counts(),
        1_000_000,
        fixture.objects as u32,
        true,
    );

    let first = fixture
        .scores
        .submit(user_id, submission.clone())
        .await
        .unwrap();
    assert!(!first.duplicate);
    let second = fixture.scores.submit(user_id, submission).await.unwrap();
    assert!(second.duplicate, "replay returns the original score");
    assert_eq!(second.score.id, first.score.id);

    // Statistics were not double-counted.
    let stats = fixture
        .ranking
        .player_statistics(
            user_id,
            Ruleset::Osu,
            RankingCategory::Vanilla,
            RankingPartition::Stable,
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stats.play_count, 1);
    let page = fixture
        .ranking
        .leaderboard(
            BeatmapId::new_trusted(BEATMAP_ID),
            Ruleset::Osu,
            RankingCategory::Vanilla,
            RankingPartition::Stable,
            PageRequest::first(),
        )
        .await
        .unwrap();
    assert_eq!(page.total, 1);
}

#[tokio::test]
async fn concurrent_duplicate_submissions_record_exactly_once() {
    let fixture = Arc::new(Fixture::new());
    let user_id = fixture.register("alice").await;
    let submission = fixture.submission(
        user_id,
        "checksum-race",
        nagoya_domain::ModConfiguration::stable_nomod(),
        fixture.ss_counts(),
        1_000_000,
        fixture.objects as u32,
        true,
    );

    let mut handles = Vec::new();
    for _ in 0..8 {
        let fixture = fixture.clone();
        let submission = submission.clone();
        handles.push(tokio::spawn(async move {
            fixture.scores.submit(user_id, submission).await
        }));
    }
    let mut recorded = 0;
    for handle in handles {
        let outcome = handle.await.unwrap().unwrap();
        if !outcome.duplicate {
            recorded += 1;
        }
    }
    assert_eq!(recorded, 1, "exactly one submission may be recorded");

    let stats = fixture
        .ranking
        .player_statistics(
            user_id,
            Ruleset::Osu,
            RankingCategory::Vanilla,
            RankingPartition::Stable,
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stats.play_count, 1);
}

#[tokio::test]
async fn vanilla_and_relax_categories_are_separated() {
    let fixture = Fixture::new();
    let user_id = fixture.register("alice").await;

    // A Vanilla score.
    let vanilla = fixture.submission(
        user_id,
        "checksum-vanilla",
        nagoya_domain::ModConfiguration::stable_nomod(),
        fixture.ss_counts(),
        1_000_000,
        fixture.objects as u32,
        true,
    );
    let vanilla_outcome = fixture.scores.submit(user_id, vanilla).await.unwrap();
    assert!(vanilla_outcome.score.performance.is_some());

    // A Relax score on the same beatmap.
    let relax = fixture.submission(
        user_id,
        "checksum-relax",
        nagoya_domain::ModConfiguration::Stable {
            legacy_bits: nagoya_domain::legacy_bits::RELAX,
        },
        fixture.ss_counts(),
        2_000_000,
        fixture.objects as u32,
        true,
    );
    let relax_outcome = fixture.scores.submit(user_id, relax).await.unwrap();
    assert_eq!(relax_outcome.score.ranking_category, RankingCategory::Relax);
    assert!(
        relax_outcome.score.performance.is_none(),
        "assist categories have no pp model"
    );
    assert!(relax_outcome.score.competitive);

    // The Vanilla leaderboard contains only the Vanilla score.
    let vanilla_board = fixture
        .ranking
        .leaderboard(
            BeatmapId::new_trusted(BEATMAP_ID),
            Ruleset::Osu,
            RankingCategory::Vanilla,
            RankingPartition::Stable,
            PageRequest::first(),
        )
        .await
        .unwrap();
    assert_eq!(vanilla_board.total, 1);
    assert_eq!(vanilla_board.items[0].score.id, vanilla_outcome.score.id);

    // The Relax leaderboard contains only the Relax score, ordered by
    // total score (no pp involved).
    let relax_board = fixture
        .ranking
        .leaderboard(
            BeatmapId::new_trusted(BEATMAP_ID),
            Ruleset::Osu,
            RankingCategory::Relax,
            RankingPartition::Stable,
            PageRequest::first(),
        )
        .await
        .unwrap();
    assert_eq!(relax_board.total, 1);
    assert_eq!(relax_board.items[0].score.id, relax_outcome.score.id);

    // Statistics are tracked per category.
    let vanilla_stats = fixture
        .ranking
        .player_statistics(
            user_id,
            Ruleset::Osu,
            RankingCategory::Vanilla,
            RankingPartition::Stable,
        )
        .await
        .unwrap()
        .unwrap();
    let relax_stats = fixture
        .ranking
        .player_statistics(
            user_id,
            Ruleset::Osu,
            RankingCategory::Relax,
            RankingPartition::Stable,
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(vanilla_stats.play_count, 1);
    assert_eq!(relax_stats.play_count, 1);
    assert!(vanilla_stats.weighted_pp > 0.0);
    assert_eq!(relax_stats.weighted_pp, 0.0, "no pp in assist categories");
}

#[tokio::test]
async fn stable_and_lazer_partitions_are_separated() {
    let fixture = Fixture::new();
    let user_id = fixture.register("alice").await;

    let mut stable_sub = fixture.submission(
        user_id,
        "checksum-stable",
        nagoya_domain::ModConfiguration::stable_nomod(),
        fixture.ss_counts(),
        1_000_000,
        fixture.objects as u32,
        true,
    );
    stable_sub.client_kind = ClientKind::Stable {
        version: "b20240101".to_owned(),
    };
    fixture.scores.submit(user_id, stable_sub).await.unwrap();

    let mut lazer_sub = fixture.submission(
        user_id,
        "token-lazer",
        nagoya_domain::ModConfiguration::Lazer { acronyms: vec![] },
        fixture.ss_counts(),
        900_000,
        fixture.objects as u32,
        true,
    );
    lazer_sub.client_kind = ClientKind::Lazer {
        version: "2024.1".to_owned(),
    };
    lazer_sub.client_accuracy = Some(100.0);
    fixture.scores.submit(user_id, lazer_sub).await.unwrap();

    // Each partition's leaderboard contains only its own client's score.
    let stable_board = fixture
        .ranking
        .leaderboard(
            BeatmapId::new_trusted(BEATMAP_ID),
            Ruleset::Osu,
            RankingCategory::Vanilla,
            RankingPartition::Stable,
            PageRequest::first(),
        )
        .await
        .unwrap();
    let lazer_board = fixture
        .ranking
        .leaderboard(
            BeatmapId::new_trusted(BEATMAP_ID),
            Ruleset::Osu,
            RankingCategory::Vanilla,
            RankingPartition::Lazer,
            PageRequest::first(),
        )
        .await
        .unwrap();
    assert_eq!(stable_board.total, 1);
    assert_eq!(lazer_board.total, 1);
    assert_ne!(
        stable_board.items[0].score.id, lazer_board.items[0].score.id,
        "partitions hold different scores"
    );
}

#[tokio::test]
async fn failure_paths_are_explicit() {
    let fixture = Fixture::new();
    let user_id = fixture.register("alice").await;
    let other_id = fixture.register("bob").await;

    // Unknown beatmap.
    let mut sub = fixture.submission(
        user_id,
        "k1",
        nagoya_domain::ModConfiguration::stable_nomod(),
        fixture.ss_counts(),
        1_000_000,
        100,
        true,
    );
    sub.beatmap_md5 = "ffffffffffffffffffffffffffffffff".to_owned();
    assert!(matches!(
        fixture.scores.submit(user_id, sub).await,
        Err(SubmitError::BeatmapUnknown)
    ));

    // Beatmap identity mismatch (id does not match the md5's map).
    let mut sub = fixture.submission(
        user_id,
        "k2",
        nagoya_domain::ModConfiguration::stable_nomod(),
        fixture.ss_counts(),
        1_000_000,
        100,
        true,
    );
    sub.beatmap_id = BeatmapId::new_trusted(9999);
    assert!(matches!(
        fixture.scores.submit(user_id, sub).await,
        Err(SubmitError::Rejected(_))
    ));

    // Score ownership mismatch.
    let sub = fixture.submission(
        other_id,
        "k3",
        nagoya_domain::ModConfiguration::stable_nomod(),
        fixture.ss_counts(),
        1_000_000,
        100,
        true,
    );
    assert!(matches!(
        fixture.scores.submit(user_id, sub).await,
        Err(SubmitError::Rejected(_))
    ));

    // Automation-assisted mods are rejected.
    let sub = fixture.submission(
        user_id,
        "k4",
        nagoya_domain::ModConfiguration::Stable {
            legacy_bits: nagoya_domain::legacy_bits::AUTOPLAY,
        },
        fixture.ss_counts(),
        1_000_000,
        100,
        true,
    );
    assert!(matches!(
        fixture.scores.submit(user_id, sub).await,
        Err(SubmitError::Rejected(_))
    ));

    // Malformed statistics (combo exceeds judgements).
    let sub = fixture.submission(
        user_id,
        "k5",
        nagoya_domain::ModConfiguration::stable_nomod(),
        fixture.ss_counts(),
        1_000_000,
        100_000,
        true,
    );
    assert!(matches!(
        fixture.scores.submit(user_id, sub).await,
        Err(SubmitError::Rejected(_))
    ));

    // Nothing was persisted by the rejected submissions.
    let page = fixture
        .ranking
        .leaderboard(
            BeatmapId::new_trusted(BEATMAP_ID),
            Ruleset::Osu,
            RankingCategory::Vanilla,
            RankingPartition::Stable,
            PageRequest::first(),
        )
        .await
        .unwrap();
    assert_eq!(page.total, 0);
}

#[tokio::test]
async fn unranked_beatmaps_and_failed_plays_are_accepted_unranked() {
    // Unranked (pending) beatmap.
    let fixture = Fixture::with_status(BeatmapStatus::Pending);
    let user_id = fixture.register("alice").await;
    let sub = fixture.submission(
        user_id,
        "k-pending",
        nagoya_domain::ModConfiguration::stable_nomod(),
        fixture.ss_counts(),
        1_000_000,
        fixture.objects as u32,
        true,
    );
    let outcome = fixture.scores.submit(user_id, sub).await.unwrap();
    assert!(!outcome.score.competitive);
    assert_eq!(
        outcome.score.unranked_reason,
        Some(nagoya_domain::UnrankedReason::UnrankedBeatmap)
    );
    // Not on any leaderboard, but play counts still update.
    let page = fixture
        .ranking
        .leaderboard(
            BeatmapId::new_trusted(BEATMAP_ID),
            Ruleset::Osu,
            RankingCategory::Vanilla,
            RankingPartition::Stable,
            PageRequest::first(),
        )
        .await
        .unwrap();
    assert_eq!(page.total, 0);
    let stats = fixture
        .ranking
        .player_statistics(
            user_id,
            Ruleset::Osu,
            RankingCategory::Vanilla,
            RankingPartition::Stable,
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stats.play_count, 1);
    assert_eq!(stats.ranked_score, 0, "unranked scores add no ranked score");

    // Failed play on a ranked beatmap.
    let fixture = Fixture::new();
    let user_id = fixture.register("alice").await;
    let mut counts = fixture.ss_counts();
    counts.n300 = 100;
    counts.n_miss = 200;
    let sub = fixture.submission(
        user_id,
        "k-failed",
        nagoya_domain::ModConfiguration::stable_nomod(),
        counts,
        100_000,
        50,
        false,
    );
    let outcome = fixture.scores.submit(user_id, sub).await.unwrap();
    assert!(!outcome.score.competitive);
    assert_eq!(
        outcome.score.unranked_reason,
        Some(nagoya_domain::UnrankedReason::FailedPlay)
    );
    assert!(outcome.score.performance.is_none());
}

#[tokio::test]
async fn unavailable_beatmap_provider_is_an_explicit_error() {
    let fixture = Fixture::new();
    let user_id = fixture.register("alice").await;
    fixture
        .beatmaps
        .set_failure(Some("upstream down".to_owned()));
    let sub = fixture.submission(
        user_id,
        "k-down",
        nagoya_domain::ModConfiguration::stable_nomod(),
        fixture.ss_counts(),
        1_000_000,
        100,
        true,
    );
    // The caching provider serves the stale entry if one exists; with an
    // empty cache the unavailability propagates.
    assert!(matches!(
        fixture.scores.submit(user_id, sub).await,
        Err(SubmitError::BeatmapUnavailable(_))
    ));
}

#[tokio::test]
async fn leaderboard_pagination_and_deterministic_ordering() {
    let fixture = Fixture::new();
    let alice = fixture.register("alice").await;
    let bob = fixture.register("bob").await;

    // Three scores with different accuracy → different pp.
    for (user, key, n100, total) in [
        (alice, "pg-1", 0u32, 1_000_000i64),
        (bob, "pg-2", 30, 900_000),
        (alice, "pg-3", 60, 800_000),
    ] {
        let mut counts = fixture.ss_counts();
        counts.n300 -= n100;
        counts.n100 = n100;
        let sub = fixture.submission(
            user,
            key,
            nagoya_domain::ModConfiguration::stable_nomod(),
            counts,
            total,
            fixture.objects as u32 - n100,
            true,
        );
        fixture.scores.submit(user, sub).await.unwrap();
    }

    let page = fixture
        .ranking
        .leaderboard(
            BeatmapId::new_trusted(BEATMAP_ID),
            Ruleset::Osu,
            RankingCategory::Vanilla,
            RankingPartition::Stable,
            PageRequest::new(0, 2).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(page.total, 3);
    assert_eq!(page.items.len(), 2);
    assert_eq!(page.items[0].position, 1);
    assert_eq!(page.items[1].position, 2);
    // Ordered by pp descending: the SS score first.
    let pps: Vec<f64> = page
        .items
        .iter()
        .map(|e| e.score.performance.as_ref().unwrap().pp)
        .collect();
    assert!(pps[0] > pps[1], "leaderboard ordered by pp descending");

    let second_page = fixture
        .ranking
        .leaderboard(
            BeatmapId::new_trusted(BEATMAP_ID),
            Ruleset::Osu,
            RankingCategory::Vanilla,
            RankingPartition::Stable,
            PageRequest::new(2, 2).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(second_page.items.len(), 1);
    assert_eq!(second_page.items[0].position, 3);

    // Alice's global weighted pp reflects her best per-beatmap score
    // only (her weaker second score on the same beatmap is ignored).
    let stats = fixture
        .ranking
        .player_statistics(
            alice,
            Ruleset::Osu,
            RankingCategory::Vanilla,
            RankingPartition::Stable,
        )
        .await
        .unwrap()
        .unwrap();
    let best_pp = fixture
        .ranking
        .player_best(
            alice,
            BeatmapId::new_trusted(BEATMAP_ID),
            Ruleset::Osu,
            RankingCategory::Vanilla,
            RankingPartition::Stable,
        )
        .await
        .unwrap()
        .unwrap()
        .performance
        .unwrap()
        .pp;
    let expected = nagoya_ranking::weighted_pp(&[best_pp]);
    assert!(
        (stats.weighted_pp - expected).abs() < 1e-6,
        "weighted pp {} should equal single-best aggregation {expected}",
        stats.weighted_pp
    );

    // Personal best with its full-leaderboard position (v0.4.2 stable
    // leaderboard contract): alice's best is #1, bob's is #2.
    let (alice_best, alice_rank) = fixture
        .ranking
        .player_best_with_rank(
            alice,
            BeatmapId::new_trusted(BEATMAP_ID),
            Ruleset::Osu,
            RankingCategory::Vanilla,
            RankingPartition::Stable,
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(alice_best.performance.unwrap().pp, best_pp);
    assert_eq!(alice_rank, 1);
    let (_bob_best, bob_rank) = fixture
        .ranking
        .player_best_with_rank(
            bob,
            BeatmapId::new_trusted(BEATMAP_ID),
            Ruleset::Osu,
            RankingCategory::Vanilla,
            RankingPartition::Stable,
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(bob_rank, 2);
}

/// Full-ranking recalculation (v0.4.1): the rebuilt statistics are a
/// pure function of the stored scores — reproducible, repairing drift,
/// and consistent across multiple players.
#[tokio::test]
async fn recalculation_rebuilds_statistics_reproducibly() {
    let f = Fixture::new();
    let alice = f.register("alice").await;
    let bob = f.register("bob").await;

    // Alice: one strong pass; Bob: one weaker pass and one failed play.
    let strong = f
        .scores
        .submit(
            alice,
            f.submission(
                alice,
                "rec-alice-1",
                nagoya_domain::ModConfiguration::stable_nomod(),
                f.ss_counts(),
                1_000_000,
                300,
                true,
            ),
        )
        .await
        .unwrap();
    assert!(strong.score.competitive);
    let alice_pp = strong.score.performance.as_ref().unwrap().pp;
    // Bob's pass is weaker (250 greats + 50 hundreds → 88.9% accuracy).
    let mut bob_counts = f.ss_counts();
    bob_counts.n300 = 250;
    bob_counts.n100 = 50;
    f.scores
        .submit(
            bob,
            f.submission(
                bob,
                "rec-bob-1",
                nagoya_domain::ModConfiguration::stable_nomod(),
                bob_counts,
                500_000,
                300,
                true,
            ),
        )
        .await
        .unwrap();
    let mut failed_counts = f.ss_counts();
    failed_counts.n_miss = 300;
    failed_counts.n300 = 0;
    f.scores
        .submit(
            bob,
            f.submission(
                bob,
                "rec-bob-2",
                nagoya_domain::ModConfiguration::stable_nomod(),
                failed_counts,
                0,
                0,
                false,
            ),
        )
        .await
        .unwrap();

    // Snapshot the incrementally maintained statistics.
    let bucket = (
        Ruleset::Osu,
        RankingCategory::Vanilla,
        RankingPartition::Stable,
    );
    let alice_before = f
        .ranking
        .player_statistics(alice, bucket.0, bucket.1, bucket.2)
        .await
        .unwrap()
        .unwrap();
    let bob_before = f
        .ranking
        .player_statistics(bob, bucket.0, bucket.1, bucket.2)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(alice_before.play_count, 1);
    assert_eq!(bob_before.play_count, 2);
    assert_eq!(bob_before.pass_count, 1);
    assert!(alice_before.weighted_pp > bob_before.weighted_pp);
    assert_eq!(alice_before.global_rank, Some(1));
    assert_eq!(bob_before.global_rank, Some(2));

    // Corrupt the derived state (simulated drift from an interrupted
    // update): recalculation must repair it exactly.
    {
        use nagoya_core::ScoreRepository;
        let repo = f.storage.as_ref() as &dyn ScoreRepository;
        let mut corrupted = alice_before.clone();
        corrupted.play_count = 999;
        corrupted.weighted_pp = 0.0;
        corrupted.global_rank = Some(50);
        repo.replace_bucket_statistics(
            bucket.0,
            bucket.1,
            bucket.2,
            &[corrupted, {
                let mut b = bob_before.clone();
                b.play_count = 0;
                b
            }],
        )
        .await
        .unwrap();
    }

    // Recalculate: both players' rows are rebuilt from the scores.
    let report = f
        .ranking
        .recalculate_bucket(bucket.0, bucket.1, bucket.2)
        .await
        .unwrap();
    assert_eq!(report.users, 2);

    let alice_after = f
        .ranking
        .player_statistics(alice, bucket.0, bucket.1, bucket.2)
        .await
        .unwrap()
        .unwrap();
    let bob_after = f
        .ranking
        .player_statistics(bob, bucket.0, bucket.1, bucket.2)
        .await
        .unwrap()
        .unwrap();

    // Counters and weighted totals match the incremental state.
    assert_eq!(alice_after.play_count, alice_before.play_count);
    assert_eq!(alice_after.pass_count, alice_before.pass_count);
    assert_eq!(alice_after.ranked_score, alice_before.ranked_score);
    assert_eq!(alice_after.total_score, alice_before.total_score);
    assert!(
        (alice_after.weighted_pp - alice_before.weighted_pp).abs() < 1e-9,
        "weighted pp reproduced: {} vs {}",
        alice_after.weighted_pp,
        alice_before.weighted_pp
    );
    assert!((alice_after.weighted_accuracy - alice_before.weighted_accuracy).abs() < 1e-9);
    assert_eq!(bob_after.play_count, 2);
    assert_eq!(bob_after.pass_count, 1);
    assert_eq!(alice_after.global_rank, Some(1));
    assert_eq!(bob_after.global_rank, Some(2));
    assert!(alice_after.weighted_pp > 0.0);
    assert!(alice_pp > 0.0);

    // Reproducible: re-running converges to the same state.
    f.ranking
        .recalculate_bucket(bucket.0, bucket.1, bucket.2)
        .await
        .unwrap();
    let alice_again = f
        .ranking
        .player_statistics(alice, bucket.0, bucket.1, bucket.2)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(alice_again.play_count, alice_after.play_count);
    assert!((alice_again.weighted_pp - alice_after.weighted_pp).abs() < 1e-12);
    assert_eq!(alice_again.global_rank, alice_after.global_rank);

    // The global ranking reflects both players in the right order.
    let global = f
        .ranking
        .global_ranking(bucket.0, bucket.1, bucket.2, PageRequest::first())
        .await
        .unwrap();
    assert_eq!(global.items.len(), 2);
    assert_eq!(global.items[0].user_id, alice);
    assert_eq!(global.items[1].user_id, bob);
}
