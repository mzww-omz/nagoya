//! PostgreSQL adapter integration tests.
//!
//! These run only when `NAGOYA_TEST_DATABASE_URL` points at a disposable
//! PostgreSQL database (see `docs/development.md`); otherwise they skip
//! with a clear message. The database is truncated between tests.
//!
//! Example:
//! ```sh
//! docker run --rm -d --name nagoya-test-pg \
//!   -e POSTGRES_PASSWORD=postgres -e POSTGRES_DB=nagoya_test \
//!   -p 127.0.0.1:55432:5432 postgres:18-alpine
//! NAGOYA_TEST_DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55432/nagoya_test \
//!   cargo test -p nagoya-storage --features postgres --test services_postgres
//! ```

#![cfg(feature = "postgres")]

use std::sync::Arc;
use std::time::Duration;

use nagoya_core::{AccountService, AuthRateLimit, SessionService};
use nagoya_domain::{CredentialKind, SessionState};
use nagoya_storage::PostgresStorage;

const MD5_OF_PASSWORD: &str = "5f4dcc3b5aa765d61d8327deb882cf99";

/// Tests share one database and truncate it, so they must not run
/// concurrently.
static DB_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn storage() -> Option<PostgresStorage> {
    let url = std::env::var("NAGOYA_TEST_DATABASE_URL").ok()?;
    let storage = PostgresStorage::connect(&url)
        .await
        .expect("connect + migrate must succeed");
    // Truncate between tests; restart the user ID sequence at 3.
    sqlx::query("TRUNCATE TABLE sessions, users RESTART IDENTITY CASCADE")
        .execute(storage.pool())
        .await
        .expect("truncate");
    sqlx::query("ALTER SEQUENCE user_id_seq RESTART WITH 3")
        .execute(storage.pool())
        .await
        .expect("restart sequence");
    Some(storage)
}

macro_rules! require_db {
    () => {
        match storage().await {
            Some(s) => s,
            None => {
                eprintln!(
                    "skipping: NAGOYA_TEST_DATABASE_URL is not set (see docs/development.md)"
                );
                return;
            }
        }
    };
}

#[tokio::test]
async fn postgres_user_crud_and_unique_usernames() {
    let _guard = DB_LOCK.lock().await;
    let storage = require_db!();
    let storage = Arc::new(storage);
    let accounts = AccountService::new(storage.clone(), AuthRateLimit::default());

    let user = accounts
        .register("alice", MD5_OF_PASSWORD, CredentialKind::StableMd5Hex)
        .await
        .unwrap();
    assert_eq!(user.id.get(), 3);

    // Duplicate (case-insensitive) is rejected by the database constraint.
    let err = accounts
        .register("ALICE", MD5_OF_PASSWORD, CredentialKind::StableMd5Hex)
        .await
        .unwrap_err();
    assert!(matches!(err, nagoya_core::RegisterError::DuplicateUsername));

    // Authentication round trip through the database.
    let authed = accounts
        .authenticate(
            "alice",
            MD5_OF_PASSWORD,
            CredentialKind::StableMd5Hex,
            "127.0.0.1",
        )
        .await
        .unwrap();
    assert_eq!(authed.id, user.id);

    // Lookup by ID reconstructs the domain user.
    let found = accounts.find_user(user.id).await.unwrap().expect("found");
    assert_eq!(found.username.as_str(), "alice");
    assert_eq!(found.credential_kind, CredentialKind::StableMd5Hex);
}

#[tokio::test]
async fn postgres_session_lifecycle() {
    let _guard = DB_LOCK.lock().await;
    let storage = require_db!();
    let storage = Arc::new(storage);
    let accounts = AccountService::new(storage.clone(), AuthRateLimit::default());
    let sessions = SessionService::new(storage.clone(), Duration::from_secs(3600));

    let user = accounts
        .register("alice", MD5_OF_PASSWORD, CredentialKind::StableMd5Hex)
        .await
        .unwrap();
    let kind = nagoya_domain::ClientKind::Stable {
        version: "b20240101.1".to_owned(),
    };
    let (session, token) = sessions.login(user.id, kind).await.unwrap();
    assert_eq!(session.state, SessionState::Active);

    let resolved = sessions.resolve(&token).await.unwrap().expect("resolves");
    assert_eq!(resolved.id, session.id);
    assert_eq!(
        resolved.client_kind,
        nagoya_domain::ClientKind::Stable {
            version: "b20240101.1".to_owned()
        }
    );

    sessions.revoke_token(&token).await.unwrap();
    assert!(sessions.resolve(&token).await.unwrap().is_none());

    // Expiry + purge through SQL.
    let (_s2, t2) = sessions
        .login_with_ttl(
            user.id,
            nagoya_domain::ClientKind::Lazer {
                version: "2024.1".to_owned(),
            },
            Duration::from_secs(0),
        )
        .await
        .unwrap();
    assert!(sessions.resolve(&t2).await.unwrap().is_none());
    let purged = sessions.purge_expired().await.unwrap();
    assert!(purged >= 1);
}

#[tokio::test]
async fn postgres_ping_and_migrations_are_idempotent() {
    let _guard = DB_LOCK.lock().await;
    let storage = require_db!();
    storage.ping().await.unwrap();
    // Re-running migrations on an up-to-date database is a no-op.
    let url = std::env::var("NAGOYA_TEST_DATABASE_URL").unwrap();
    let again = PostgresStorage::connect(&url).await.unwrap();
    again.ping().await.unwrap();
}

#[tokio::test]
async fn postgres_refresh_rotation_is_compare_and_swap() {
    use nagoya_auth::SessionToken;
    use nagoya_core::SessionRepository;
    use nagoya_domain::{ClientKind, Timestamp};

    let _guard = DB_LOCK.lock().await;
    let storage = require_db!();
    let storage = Arc::new(storage);
    let accounts = AccountService::new(storage.clone(), AuthRateLimit::default());
    let sessions = SessionService::new(storage.clone(), Duration::from_secs(3600));

    let user = accounts
        .register("alice", MD5_OF_PASSWORD, CredentialKind::StableMd5Hex)
        .await
        .unwrap();
    let (session, _access, refresh) = sessions
        .login_with_refresh(
            user.id,
            ClientKind::Lazer {
                version: "test".to_owned(),
            },
        )
        .await
        .unwrap();

    let repo = storage.as_ref() as &dyn SessionRepository;
    let presented = refresh.digest();
    let new_refresh = SessionToken::generate();
    let expires_at = Timestamp::now().add_seconds(3600);

    // First rotation with the presented digest succeeds.
    let ok = repo
        .rotate_session_tokens(
            session.id,
            Some(presented),
            SessionToken::generate().digest(),
            Some(new_refresh.digest()),
            expires_at,
        )
        .await
        .unwrap();
    assert!(ok);

    // Replaying the same presented digest fails (concurrent reuse).
    let replay = repo
        .rotate_session_tokens(
            session.id,
            Some(presented),
            SessionToken::generate().digest(),
            Some(SessionToken::generate().digest()),
            expires_at,
        )
        .await
        .unwrap();
    assert!(!replay);

    // The rotated refresh token still resolves.
    let current = repo
        .find_session_by_refresh_digest(&new_refresh.digest())
        .await
        .unwrap()
        .expect("rotated refresh token resolves");
    assert_eq!(current.id, session.id);

    // Rotation on a revoked session fails.
    repo.set_session_state(session.id, SessionState::Revoked)
        .await
        .unwrap();
    let revoked = repo
        .rotate_session_tokens(
            session.id,
            Some(new_refresh.digest()),
            SessionToken::generate().digest(),
            Some(SessionToken::generate().digest()),
            expires_at,
        )
        .await
        .unwrap();
    assert!(!revoked);
}

#[tokio::test]
async fn postgres_beatmap_cache_round_trip() {
    use nagoya_beatmaps::{BeatmapCache, CachedBeatmap};
    use nagoya_domain::{
        BeatmapId, BeatmapMetadata, BeatmapStatus, BeatmapsetId, Ruleset, Timestamp,
    };

    let _guard = DB_LOCK.lock().await;
    let storage = require_db!();
    sqlx::query("TRUNCATE TABLE beatmap_cache")
        .execute(storage.pool())
        .await
        .expect("truncate beatmap_cache");

    let metadata = BeatmapMetadata {
        beatmap_id: BeatmapId::new_trusted(75),
        beatmapset_id: BeatmapsetId::new_trusted(1),
        md5: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_owned(),
        status: BeatmapStatus::Ranked,
        ruleset: Ruleset::Osu,
        mapper: "mapper".to_owned(),
        title: "title".to_owned(),
        artist: "artist".to_owned(),
        version: "Extra".to_owned(),
        difficulty_rating: 5.37,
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
        last_updated: Some(Timestamp::from_unix(1_431_957_126)),
        ranked_date: Some(Timestamp::from_unix(1_388_534_400)),
    };
    let entry = CachedBeatmap {
        metadata: metadata.clone(),
        cached_at: Timestamp::from_unix(1_700_000_000),
    };
    storage.put(&entry).await.unwrap();

    let by_id = storage
        .get_by_id(BeatmapId::new_trusted(75))
        .await
        .unwrap()
        .expect("entry by id");
    assert_eq!(by_id, entry);
    let by_md5 = storage
        .get_by_md5("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
        .await
        .unwrap()
        .expect("entry by md5");
    assert_eq!(by_md5.metadata.beatmap_id, metadata.beatmap_id);
    assert_eq!(storage.all().await.unwrap().len(), 1);

    // Replacement updates in place (status change from a sync pass).
    let mut updated = entry.clone();
    updated.metadata.status = BeatmapStatus::Loved;
    updated.cached_at = Timestamp::from_unix(1_700_000_100);
    storage.put(&updated).await.unwrap();
    let reloaded = storage
        .get_by_id(BeatmapId::new_trusted(75))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(reloaded.metadata.status, BeatmapStatus::Loved);
    assert_eq!(reloaded.cached_at, Timestamp::from_unix(1_700_000_100));
    assert_eq!(storage.all().await.unwrap().len(), 1);

    assert!(storage
        .get_by_id(BeatmapId::new_trusted(999))
        .await
        .unwrap()
        .is_none());
}

#[tokio::test]
async fn postgres_score_record_and_leaderboard_round_trip() {
    use nagoya_core::{ScoreRecord, ScoreRepository, StatsUpdate};
    use nagoya_domain::{
        AccuracySource, BeatmapId, ClientKind, Grade, HitCounts, ModConfiguration,
        PerformanceAttributes, RankingCategory, RankingPartition, Ruleset, Score, ScoreId,
        Timestamp,
    };
    use nagoya_ranking::{LeaderboardQuery, PageRequest};

    let _guard = DB_LOCK.lock().await;
    let storage = require_db!();
    let storage = Arc::new(storage);
    sqlx::query("TRUNCATE TABLE scores, player_statistics RESTART IDENTITY CASCADE")
        .execute(storage.pool())
        .await
        .expect("truncate scores");

    let accounts = AccountService::new(storage.clone(), AuthRateLimit::default());
    let user = accounts
        .register("alice", MD5_OF_PASSWORD, CredentialKind::StableMd5Hex)
        .await
        .unwrap();

    let repo = storage.as_ref() as &dyn ScoreRepository;
    let score = Score {
        id: ScoreId(0),
        user_id: user.id,
        beatmap_id: BeatmapId::new_trusted(75),
        ruleset: Ruleset::Osu,
        mods: ModConfiguration::Stable {
            legacy_bits: nagoya_domain::legacy_bits::HIDDEN,
        },
        ranking_category: RankingCategory::Vanilla,
        client_kind: ClientKind::Stable {
            version: "b20240101".to_owned(),
        },
        submission_key: "checksum-pg-1".to_owned(),
        counts: HitCounts {
            n300: 900,
            n100: 80,
            n50: 15,
            n_geki: 0,
            n_katu: 0,
            n_miss: 5,
        },
        judgement_stats: Some(nagoya_domain::LazerJudgementStats {
            statistics: nagoya_domain::JudgementStatistics {
                great: 900,
                ok: 80,
                meh: 15,
                miss: 5,
                ..Default::default()
            },
            maximum_statistics: nagoya_domain::JudgementStatistics {
                great: 1000,
                ..Default::default()
            },
            complete: true,
        }),
        grade: Grade::S,
        passed: true,
        perfect: false,
        client_total_score: 1_000_000,
        client_accuracy: None,
        client_max_combo: 500,
        accuracy_percent: 92.91666666666667,
        accuracy_source: AccuracySource::ServerComputed,
        competitive: true,
        unranked_reason: None,
        performance: Some(PerformanceAttributes {
            pp: 123.456,
            algorithm_version: "rosu-pp/4.0.1".to_owned(),
            inputs_digest: "abc123".to_owned(),
        }),
        replay: None,
        submitted_at: Timestamp::from_unix(1_700_000_000),
    };
    let record = ScoreRecord {
        score: score.clone(),
        stats: StatsUpdate {
            user_id: user.id,
            ruleset: Ruleset::Osu,
            category: RankingCategory::Vanilla,
            partition: RankingPartition::Stable,
            play_count_delta: 1,
            pass_count_delta: 1,
            ranked_score_delta: 1_000_000,
            total_score_delta: 1_000_000,
            weighted_pp: Some(123.7),
            weighted_accuracy: Some(92.9),
        },
    };

    let stored = repo.record_submission(&record).await.unwrap();
    assert!(stored.id.0 > 0);

    // Round-trip: every field survives storage.
    let loaded = repo.find_score(stored.id).await.unwrap().unwrap();
    assert_eq!(loaded.submission_key, "checksum-pg-1");
    assert_eq!(loaded.counts.n300, 900);
    assert_eq!(loaded.mods, score.mods);
    assert_eq!(loaded.client_kind, score.client_kind);
    assert_eq!(loaded.grade, Grade::S);
    assert!((loaded.accuracy_percent - score.accuracy_percent).abs() < 1e-9);
    let perf = loaded.performance.unwrap();
    assert!((perf.pp - 123.456).abs() < 1e-9);
    assert_eq!(perf.algorithm_version, "rosu-pp/4.0.1");
    // Full judgement statistics survive the round-trip (migration 0008).
    let stats = loaded.judgement_stats.unwrap();
    assert!(stats.complete);
    assert_eq!(stats.statistics.great, 900);
    assert_eq!(stats.statistics.miss, 5);
    assert_eq!(stats.maximum_statistics.great, 1000);

    // Idempotency: the unique (user, submission key) index rejects
    // duplicates at the database level.
    let dup = repo.record_submission(&record).await;
    assert!(matches!(
        dup,
        Err(nagoya_core::StorageError::DuplicateSubmission)
    ));
    let found = repo
        .find_by_submission_key(user.id, "checksum-pg-1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(found.id, stored.id);

    // Statistics applied in the same transaction.
    let stats = repo
        .player_statistics(
            user.id,
            Ruleset::Osu,
            RankingCategory::Vanilla,
            RankingPartition::Stable,
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stats.play_count, 1);
    assert_eq!(stats.ranked_score, 1_000_000);
    assert!((stats.weighted_pp - 123.7).abs() < 1e-9);
    assert_eq!(stats.global_rank, Some(1));

    // Leaderboard query returns the competitive score.
    let page = repo
        .leaderboard(&LeaderboardQuery {
            beatmap_id: BeatmapId::new_trusted(75),
            ruleset: Ruleset::Osu,
            category: RankingCategory::Vanilla,
            partition: RankingPartition::Stable,
            page: PageRequest::first(),
        })
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.items[0].id, stored.id);

    // Global ranking includes the player.
    let global = repo
        .global_ranking(
            Ruleset::Osu,
            RankingCategory::Vanilla,
            RankingPartition::Stable,
            PageRequest::first(),
        )
        .await
        .unwrap();
    assert_eq!(global.total, 1);
    assert_eq!(global.items[0].user_id, user.id);
}

/// PostgreSQL ordering is category-specific and personal-best rank
/// uses the same total order (v0.4.2): Relax/Autopilot order by total
/// score, never by the Vanilla pp formula.
#[tokio::test]
async fn postgres_category_ordering_and_best_rank() {
    use nagoya_core::{ScoreRecord, ScoreRepository, StatsUpdate};
    use nagoya_domain::{
        AccuracySource, BeatmapId, ClientKind, Grade, HitCounts, ModConfiguration,
        PerformanceAttributes, RankingCategory, RankingPartition, Ruleset, Score, ScoreId,
        Timestamp,
    };
    use nagoya_ranking::LeaderboardQuery;

    let _guard = DB_LOCK.lock().await;
    let storage = require_db!();
    let storage = Arc::new(storage);
    sqlx::query("TRUNCATE TABLE scores, player_statistics RESTART IDENTITY CASCADE")
        .execute(storage.pool())
        .await
        .expect("truncate scores");
    let accounts = AccountService::new(storage.clone(), AuthRateLimit::default());
    let alice = accounts
        .register("alice", MD5_OF_PASSWORD, CredentialKind::StableMd5Hex)
        .await
        .unwrap()
        .id;
    let bob = accounts
        .register("bob", MD5_OF_PASSWORD, CredentialKind::StableMd5Hex)
        .await
        .unwrap()
        .id;
    let repo = storage.as_ref() as &dyn ScoreRepository;

    let seed = |user, key: &'static str, pp: Option<f64>, total: i64, category| {
        let repo = repo;
        async move {
            let score = Score {
                id: ScoreId(0),
                user_id: user,
                beatmap_id: BeatmapId::new_trusted(75),
                ruleset: Ruleset::Osu,
                mods: ModConfiguration::stable_nomod(),
                ranking_category: category,
                client_kind: ClientKind::Stable {
                    version: "b20240101".to_owned(),
                },
                submission_key: key.to_owned(),
                counts: HitCounts {
                    n300: 300,
                    ..HitCounts::default()
                },
                judgement_stats: None,
                grade: Grade::X,
                passed: true,
                perfect: false,
                client_total_score: total,
                client_accuracy: Some(100.0),
                client_max_combo: 300,
                accuracy_percent: 100.0,
                accuracy_source: AccuracySource::ServerComputed,
                competitive: true,
                unranked_reason: None,
                performance: pp.map(|pp| PerformanceAttributes {
                    pp,
                    algorithm_version: "rosu-pp/4.0.1".to_owned(),
                    inputs_digest: "d".to_owned(),
                }),
                replay: None,
                submitted_at: Timestamp::from_unix(1_700_000_000),
            };
            repo.record_submission(&ScoreRecord {
                stats: StatsUpdate {
                    user_id: user,
                    ruleset: Ruleset::Osu,
                    category,
                    partition: RankingPartition::Stable,
                    play_count_delta: 1,
                    pass_count_delta: 1,
                    ranked_score_delta: total,
                    total_score_delta: total,
                    weighted_pp: None,
                    weighted_accuracy: None,
                },
                score,
            })
            .await
            .unwrap();
        }
    };

    // Vanilla: bob has higher pp despite lower total score.
    seed(
        alice,
        "van-alice",
        Some(100.0),
        5_000,
        RankingCategory::Vanilla,
    )
    .await;
    seed(bob, "van-bob", Some(200.0), 4_000, RankingCategory::Vanilla).await;
    // Relax: no pp model; ordering must use total score (alice 6000 > bob 3000).
    seed(alice, "rx-alice", None, 6_000, RankingCategory::Relax).await;
    seed(bob, "rx-bob", None, 3_000, RankingCategory::Relax).await;

    let query = |category| LeaderboardQuery {
        beatmap_id: BeatmapId::new_trusted(75),
        ruleset: Ruleset::Osu,
        category,
        partition: RankingPartition::Stable,
        page: nagoya_ranking::PageRequest::first(),
    };

    let vanilla = repo
        .leaderboard(&query(RankingCategory::Vanilla))
        .await
        .unwrap();
    assert_eq!(vanilla.items.len(), 2);
    assert_eq!(vanilla.items[0].user_id, bob);
    assert_eq!(vanilla.items[1].user_id, alice);

    // Relax leaderboard ignores pp (both None here) and orders by score.
    let relax = repo
        .leaderboard(&query(RankingCategory::Relax))
        .await
        .unwrap();
    assert_eq!(relax.items.len(), 2);
    assert_eq!(relax.items[0].user_id, alice);
    assert_eq!(relax.items[1].user_id, bob);

    let (_, alice_vanilla_rank) = repo
        .player_best_with_rank(
            alice,
            BeatmapId::new_trusted(75),
            Ruleset::Osu,
            RankingCategory::Vanilla,
            RankingPartition::Stable,
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(alice_vanilla_rank, 2);
    let (pb, alice_relax_rank) = repo
        .player_best_with_rank(
            alice,
            BeatmapId::new_trusted(75),
            Ruleset::Osu,
            RankingCategory::Relax,
            RankingPartition::Stable,
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(pb.client_total_score, 6_000);
    assert_eq!(alice_relax_rank, 1);
}

/// Full-ranking recalculation over PostgreSQL (v0.4.1): the SQL
/// aggregation paths reproduce the incrementally maintained state and
/// the bucket replacement is transactional.
#[tokio::test]
async fn postgres_recalculation_rebuilds_bucket() {
    let _guard = DB_LOCK.lock().await;
    let storage = require_db!();
    let storage = Arc::new(storage);
    sqlx::query("TRUNCATE TABLE scores, player_statistics RESTART IDENTITY CASCADE")
        .execute(storage.pool())
        .await
        .expect("truncate scores");
    let accounts = AccountService::new(storage.clone(), AuthRateLimit::default());
    let alice = accounts
        .register("alice", MD5_OF_PASSWORD, CredentialKind::StableMd5Hex)
        .await
        .unwrap()
        .id;
    let bob = accounts
        .register("bob", MD5_OF_PASSWORD, CredentialKind::StableMd5Hex)
        .await
        .unwrap()
        .id;

    let repo = storage.as_ref() as &dyn nagoya_core::ScoreRepository;
    let ranking = nagoya_core::RankingService::new(storage.clone());
    let bucket = (
        nagoya_domain::Ruleset::Osu,
        nagoya_domain::RankingCategory::Vanilla,
        nagoya_domain::RankingPartition::Stable,
    );

    // Two players, one competitive score each (pp present).
    for (user, key, pp, total) in [
        (alice, "rec-pg-alice", 200.0, 1_000_000i64),
        (bob, "rec-pg-bob", 100.0, 500_000i64),
    ] {
        let score = nagoya_domain::Score {
            id: nagoya_domain::ScoreId(0),
            user_id: user,
            beatmap_id: nagoya_domain::BeatmapId::new_trusted(75 + pp as u64),
            ruleset: bucket.0,
            mods: nagoya_domain::ModConfiguration::stable_nomod(),
            ranking_category: bucket.1,
            client_kind: nagoya_domain::ClientKind::Stable {
                version: "b20240101".to_owned(),
            },
            submission_key: key.to_owned(),
            counts: nagoya_domain::HitCounts {
                n300: 300,
                n100: 0,
                n50: 0,
                n_geki: 0,
                n_katu: 0,
                n_miss: 0,
            },
            judgement_stats: None,
            grade: nagoya_domain::Grade::X,
            passed: true,
            perfect: false,
            client_total_score: total,
            client_accuracy: None,
            client_max_combo: 300,
            accuracy_percent: 100.0,
            accuracy_source: nagoya_domain::AccuracySource::ServerComputed,
            competitive: true,
            unranked_reason: None,
            performance: Some(nagoya_domain::PerformanceAttributes {
                pp,
                algorithm_version: "rosu-pp/4.0.1".to_owned(),
                inputs_digest: "rec".to_owned(),
            }),
            replay: None,
            submitted_at: nagoya_domain::Timestamp::from_unix(1_700_000_000),
        };
        let record = nagoya_core::ScoreRecord {
            score,
            stats: nagoya_core::StatsUpdate {
                user_id: user,
                ruleset: bucket.0,
                category: bucket.1,
                partition: bucket.2,
                play_count_delta: 1,
                pass_count_delta: 1,
                ranked_score_delta: total,
                total_score_delta: total,
                weighted_pp: Some(pp),
                weighted_accuracy: Some(100.0),
            },
        };
        repo.record_submission(&record).await.unwrap();
    }

    let alice_before = ranking
        .player_statistics(alice, bucket.0, bucket.1, bucket.2)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(alice_before.play_count, 1);

    // Corrupt the derived state, then recalculate.
    let mut corrupted = alice_before.clone();
    corrupted.play_count = 42;
    corrupted.weighted_pp = 0.0;
    repo.replace_bucket_statistics(bucket.0, bucket.1, bucket.2, &[corrupted])
        .await
        .unwrap();
    // Bob's row was removed by the corruption replace; recalculation
    // must rebuild both players from the scores.
    assert!(ranking
        .player_statistics(bob, bucket.0, bucket.1, bucket.2)
        .await
        .unwrap()
        .is_none());

    let report = ranking
        .recalculate_bucket(bucket.0, bucket.1, bucket.2)
        .await
        .unwrap();
    assert_eq!(report.users, 2);

    let alice_after = ranking
        .player_statistics(alice, bucket.0, bucket.1, bucket.2)
        .await
        .unwrap()
        .unwrap();
    let bob_after = ranking
        .player_statistics(bob, bucket.0, bucket.1, bucket.2)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(alice_after.play_count, 1);
    assert_eq!(alice_after.ranked_score, 1_000_000);
    assert_eq!(bob_after.play_count, 1);
    assert_eq!(bob_after.ranked_score, 500_000);
    // Weighted totals use the pinned 0.95^i + bonus formula over the
    // best performances (single score each here).
    let expected_alice = nagoya_ranking::weighted_pp(&[200.0]);
    let expected_bob = nagoya_ranking::weighted_pp(&[100.0]);
    assert!((alice_after.weighted_pp - expected_alice).abs() < 1e-9);
    assert!((bob_after.weighted_pp - expected_bob).abs() < 1e-9);
    assert_eq!(alice_after.global_rank, Some(1));
    assert_eq!(bob_after.global_rank, Some(2));

    // Reproducible: a second run converges to the same state.
    ranking
        .recalculate_bucket(bucket.0, bucket.1, bucket.2)
        .await
        .unwrap();
    let alice_again = ranking
        .player_statistics(alice, bucket.0, bucket.1, bucket.2)
        .await
        .unwrap()
        .unwrap();
    assert!((alice_again.weighted_pp - alice_after.weighted_pp).abs() < 1e-12);
    assert_eq!(alice_again.global_rank, Some(1));
}
