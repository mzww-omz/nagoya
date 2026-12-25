//! PostgreSQL rank-history + statistics correctness tests (v0.10.0).
//!
//! Exercises migration 0020, the PostgreSQL `RankHistoryRepository`,
//! `RankHistoryService` snapshots, and the SQL aggregations behind
//! grade counts, maximum combo and country rank.
//!
//! ```sh
//! NAGOYA_TEST_DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55432/nagoya_test \
//!   cargo test -p nagoya-storage --features postgres --test rank_history_postgres
//! ```

#![cfg(feature = "postgres")]

use std::sync::Arc;

use nagoya_core::{
    AccountService, AuthRateLimit, RankHistoryConfig, RankHistoryRepository, RankHistoryService,
    RankingService, ScoreRepository, UserRepository,
};
use nagoya_domain::{
    CountryCode, CredentialKind, PlayerStatistics, RankingCategory, RankingPartition, Ruleset,
    Timestamp,
};
use nagoya_social::SocialRepository;
use nagoya_storage::PostgresStorage;

static DB_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn connect() -> Option<(Arc<PostgresStorage>, String)> {
    let url = std::env::var("NAGOYA_TEST_DATABASE_URL").ok()?;
    let storage = PostgresStorage::connect(&url)
        .await
        .expect("connect + migrate must succeed");
    sqlx::query(
        "TRUNCATE TABLE sessions, users, scores, player_statistics, rank_history, news_posts, media_assets, beatmapset_covers RESTART IDENTITY CASCADE",
    )
    .execute(storage.pool())
    .await
    .expect("truncate");
    sqlx::query("ALTER SEQUENCE user_id_seq RESTART WITH 3")
        .execute(storage.pool())
        .await
        .expect("restart sequence");
    Some((Arc::new(storage), url))
}

macro_rules! require_db {
    () => {
        match connect().await {
            Some(value) => value,
            None => {
                eprintln!(
                    "skipping: NAGOYA_TEST_DATABASE_URL is not set (see docs/development.md)"
                );
                return;
            }
        }
    };
}

async fn create_user(storage: &Arc<PostgresStorage>, username: &str) -> nagoya_domain::UserId {
    let accounts = AccountService::new(storage.clone(), AuthRateLimit::default());
    accounts
        .register(username, "rank-test-password", CredentialKind::RawPassword)
        .await
        .unwrap()
        .id
}

fn stats(user_id: nagoya_domain::UserId, pp: f64, rank: u32, score: i64) -> PlayerStatistics {
    PlayerStatistics {
        user_id,
        ruleset: Ruleset::Osu,
        category: RankingCategory::Vanilla,
        partition: RankingPartition::Lazer,
        play_count: 5,
        pass_count: 4,
        ranked_score: score,
        total_score: score + 100,
        weighted_pp: pp,
        weighted_accuracy: 97.5,
        global_rank: Some(rank),
        updated_at: Timestamp::from_unix(1_700_000_000),
    }
}

async fn insert_score(
    storage: &PostgresStorage,
    user_id: nagoya_domain::UserId,
    submission_key: &str,
    client_kind: &str,
    grade: &str,
    max_combo: i32,
    total_score: i64,
) {
    sqlx::query(
        "INSERT INTO scores
         (user_id, beatmap_id, submission_key, ruleset, mods_repr, category, client_kind,
          client_version, n300, n100, n50, n_geki, n_katu, n_miss, grade, passed, perfect,
          total_score, max_combo, client_accuracy, accuracy_percent, accuracy_source,
          competitive, unranked_reason, submitted_at)
         VALUES ($1, 9001, $2, 'osu', 'lazer:', 'vanilla', $3, '2026.1010.0', 300, 0, 0, 0, 0,
                 0, $4, TRUE, TRUE, $5, $6, 100.0, 100.0, 'server_computed', TRUE, NULL, 1700000000)",
    )
    .bind(user_id.get())
    .bind(submission_key)
    .bind(client_kind)
    .bind(grade)
    .bind(total_score)
    .bind(max_combo)
    .execute(storage.pool())
    .await
    .unwrap();
}

#[tokio::test]
async fn postgres_rank_history_snapshots_restart_idempotency_and_pruning() {
    let _guard = DB_LOCK.lock().await;
    let (storage, url) = require_db!();
    let alice = create_user(&storage, "alice").await;
    let bob = create_user(&storage, "bob").await;
    let carol = create_user(&storage, "carol").await;

    storage
        .set_country(alice, Some(CountryCode::parse("JP").unwrap()))
        .await
        .unwrap();
    storage
        .set_country(bob, Some(CountryCode::parse("JP").unwrap()))
        .await
        .unwrap();
    storage
        .set_country(carol, Some(CountryCode::parse("US").unwrap()))
        .await
        .unwrap();

    storage
        .replace_bucket_statistics(
            Ruleset::Osu,
            RankingCategory::Vanilla,
            RankingPartition::Lazer,
            &[
                stats(alice, 150.0, 1, 3_000_000),
                stats(bob, 100.0, 2, 2_000_000),
                stats(carol, 900.0, 3, 4_000_000),
            ],
        )
        .await
        .unwrap();
    storage.set_user_restricted(carol, true).await.unwrap();

    let ranking = Arc::new(RankingService::new(storage.clone()));
    let service = RankHistoryService::new(
        ranking.clone(),
        storage.clone(),
        storage.clone(),
        RankHistoryConfig {
            retention_secs: 86_400,
        },
    );

    // All-scores grade counts + maximum combo from the SQL aggregate.
    for (key, grade, combo) in [
        ("k1", "xh", 1200),
        ("k2", "sh", 900),
        ("k3", "a", 700),
        ("k4", "f", 250),
        ("k5", "c", 400),
    ] {
        insert_score(&storage, alice, key, "lazer", grade, combo, 1_000_000).await;
    }
    // Stable-partition score must not leak into the Lazer bucket.
    insert_score(&storage, alice, "k6", "stable", "x", 2000, 2_000_000).await;
    let extra = ranking
        .player_extra_statistics(
            alice,
            Ruleset::Osu,
            RankingCategory::Vanilla,
            RankingPartition::Lazer,
        )
        .await
        .unwrap();
    assert_eq!(extra.grade_counts.ss, 1);
    assert_eq!(extra.grade_counts.s, 1);
    assert_eq!(extra.grade_counts.a, 1);
    assert_eq!(extra.grade_counts.c, 1);
    assert_eq!(extra.grade_counts.f, 1);
    assert_eq!(extra.grade_counts.b, 0);
    assert_eq!(extra.maximum_combo, Some(1200));

    // Country rank excludes restricted players and other countries.
    assert_eq!(
        ranking
            .country_rank(
                alice,
                Ruleset::Osu,
                RankingCategory::Vanilla,
                RankingPartition::Lazer
            )
            .await
            .unwrap(),
        Some(1)
    );
    // Carol is restricted -> None.
    assert_eq!(
        ranking
            .country_rank(
                carol,
                Ruleset::Osu,
                RankingCategory::Vanilla,
                RankingPartition::Lazer
            )
            .await
            .unwrap(),
        None
    );
    // Bob has a JP country and ranked pp -> position 2 initially (alice first).
    assert_eq!(
        ranking
            .country_rank(
                bob,
                Ruleset::Osu,
                RankingCategory::Vanilla,
                RankingPartition::Lazer
            )
            .await
            .unwrap(),
        Some(2)
    );

    let t1 = Timestamp::from_unix(1_800_000_000);
    assert_eq!(service.snapshot(t1).await.unwrap(), 2);
    assert_eq!(service.snapshot(t1).await.unwrap(), 0);

    // Reconnect proves persistence through migration 0020.
    let reopened = Arc::new(PostgresStorage::connect(&url).await.unwrap());
    let persisted = reopened
        .list_rank_history(
            alice,
            Ruleset::Osu,
            RankingCategory::Vanilla,
            RankingPartition::Lazer,
            None,
            100,
        )
        .await
        .unwrap();
    assert_eq!(persisted.len(), 1);
    assert_eq!(persisted[0].global_rank, 1);
    assert_eq!(persisted[0].pp, 150.0);
    assert_eq!(persisted[0].recorded_at, t1);

    let alice_history = service
        .history(alice, Ruleset::Osu, None, 100)
        .await
        .unwrap();
    assert_eq!(alice_history.len(), 1);
    // Restricted player and unrecorded ruleset have no snapshots.
    assert!(service
        .history(carol, Ruleset::Osu, None, 100)
        .await
        .unwrap()
        .is_empty());
    assert!(service
        .history(alice, Ruleset::Taiko, None, 100)
        .await
        .unwrap()
        .is_empty());

    // Ordering change -> next snapshot; chronological history query.
    storage
        .replace_bucket_statistics(
            Ruleset::Osu,
            RankingCategory::Vanilla,
            RankingPartition::Lazer,
            &[
                stats(bob, 300.0, 1, 2_500_000),
                stats(alice, 150.0, 2, 3_000_000),
                stats(carol, 900.0, 3, 4_000_000),
            ],
        )
        .await
        .unwrap();
    let t2 = Timestamp::from_unix(1_800_000_100);
    assert_eq!(service.snapshot(t2).await.unwrap(), 2);
    let history = service
        .history(alice, Ruleset::Osu, None, 100)
        .await
        .unwrap();
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].recorded_at, t1);
    assert_eq!(history[1].recorded_at, t2);
    assert_eq!(history[1].global_rank, 2);
    let recent = service
        .history(alice, Ruleset::Osu, Some(t2.unix()), 100)
        .await
        .unwrap();
    assert_eq!(recent.len(), 1);
    assert_eq!(recent[0].recorded_at, t2);

    // Retention pruning.
    let later = Timestamp::from_unix(t2.unix() + 3 * 86_400);
    service.snapshot(later).await.unwrap();
    let all = reopened
        .list_rank_history(
            alice,
            Ruleset::Osu,
            RankingCategory::Vanilla,
            RankingPartition::Lazer,
            None,
            100,
        )
        .await
        .unwrap();
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].recorded_at, later);
}
