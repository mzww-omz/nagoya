//! Rank-history + statistics correctness tests over the memory adapter
//! (v0.10.0). The PostgreSQL adapter is covered by `rank_history_postgres.rs`.

use nagoya_core::{
    AccountService, AuthRateLimit, RankHistoryConfig, RankHistoryRepository, RankHistoryService,
    RankingService, ScoreRepository, UserRepository,
};
use nagoya_domain::{
    CountryCode, CredentialKind, PlayerStatistics as DomainStats, RankingCategory,
    RankingPartition, Ruleset, Timestamp,
};
use nagoya_social::SocialRepository;
use nagoya_storage::MemoryStorage;
use std::sync::Arc;

async fn setup() -> (
    Arc<MemoryStorage>,
    Arc<AccountService>,
    Vec<nagoya_domain::User>,
) {
    let storage = Arc::new(MemoryStorage::new());
    let accounts = Arc::new(AccountService::new(
        storage.clone(),
        AuthRateLimit {
            capacity: 100,
            refill_per_sec: 10.0,
        },
    ));
    let mut users = Vec::new();
    for name in ["alice", "bob", "carol"] {
        users.push(
            accounts
                .register(name, "correct-horse-9", CredentialKind::RawPassword)
                .await
                .unwrap(),
        );
    }
    (storage, accounts, users)
}

fn stats(user_id: nagoya_domain::UserId, pp: f64, rank: u32, score: i64) -> DomainStats {
    DomainStats {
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

#[tokio::test]
async fn snapshots_persist_are_idempotent_exclude_restricted_and_prune() {
    let (storage, _accounts, users) = setup().await;
    let (alice, bob, carol) = (users[0].id, users[1].id, users[2].id);
    let ranking = Arc::new(RankingService::new(storage.clone()));
    let service = Arc::new(RankHistoryService::new(
        ranking.clone(),
        storage.clone(),
        storage.clone(),
        RankHistoryConfig {
            retention_secs: 86_400,
        },
    ));

    // Seed real statistics rows; carol is restricted and must be excluded.
    storage
        .replace_bucket_statistics(
            Ruleset::Osu,
            RankingCategory::Vanilla,
            RankingPartition::Lazer,
            &[
                stats(alice, 150.0, 1, 3_000_000),
                stats(bob, 100.0, 2, 2_000_000),
                stats(carol, 200.0, 3, 4_000_000),
            ],
        )
        .await
        .unwrap();
    storage.set_user_restricted(carol, true).await.unwrap();

    let t1 = Timestamp::from_unix(1_800_000_000);
    assert_eq!(service.snapshot(t1).await.unwrap(), 2);
    // Same instant is idempotent.
    assert_eq!(service.snapshot(t1).await.unwrap(), 0);

    let history = service
        .history(alice, Ruleset::Osu, None, 100)
        .await
        .unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].global_rank, 1);
    assert_eq!(history[0].pp, 150.0);
    assert_eq!(history[0].recorded_at, t1);

    // Restricted player has no history; unknown ruleset bucket empty.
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

    // Later snapshot reflects changed ordering; service returns chronological.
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
    assert_eq!(history[1].global_rank, 2);
    assert_eq!(history[1].pp, 150.0);
    // `since` filters older points.
    let recent = service
        .history(alice, Ruleset::Osu, Some(t2.unix()), 100)
        .await
        .unwrap();
    assert_eq!(recent.len(), 1);

    // Retention pruning bounds storage growth.
    let later = Timestamp::from_unix(t2.unix() + 3 * 86_400);
    service.snapshot(later).await.unwrap();
    let all = storage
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
    assert_eq!(all.len(), 1, "points older than retention are pruned");
    assert_eq!(all[0].recorded_at, later);
}

#[tokio::test]
async fn country_rank_and_extra_statistics_match_stored_data() {
    let (storage, _accounts, users) = setup().await;
    let (alice, bob, carol) = (users[0].id, users[1].id, users[2].id);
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
                stats(bob, 300.0, 2, 2_000_000),
                stats(carol, 900.0, 3, 4_000_000),
            ],
        )
        .await
        .unwrap();
    let ranking = RankingService::new(storage.clone());
    // Bob outranks Alice in JP; Carol (US) is excluded from JP.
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
        Some(2)
    );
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
        Some(1)
    );
    // Restricting Bob removes him from JP ordering.
    storage.set_user_restricted(bob, true).await.unwrap();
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
    // No country -> None.
    let (_id, _cookie) = {
        let accounts = AccountService::new(
            storage.clone(),
            AuthRateLimit {
                capacity: 100,
                refill_per_sec: 10.0,
            },
        );
        let user = accounts
            .register("nocountry", "correct-horse-9", CredentialKind::RawPassword)
            .await
            .unwrap();
        (user.id, ())
    };
    let no_country = storage
        .find_user_by_name("nocountry")
        .await
        .unwrap()
        .unwrap()
        .user;
    assert_eq!(
        ranking
            .country_rank(
                no_country.id,
                Ruleset::Osu,
                RankingCategory::Vanilla,
                RankingPartition::Lazer
            )
            .await
            .unwrap(),
        None
    );
    let _ = alice;
}
