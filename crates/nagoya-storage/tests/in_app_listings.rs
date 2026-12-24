//! Storage-level tests for the v0.5.0 in-app listing ports:
//! user search, per-user score listings (best/recent/firsts/pinned),
//! score pins, score positions, sorted global rankings and beatmapset
//! favourites.
//!
//! The in-memory adapter tests always run; the PostgreSQL adapter
//! tests run only when `NAGOYA_TEST_DATABASE_URL` points at a
//! disposable database (see docs/development.md) and the `postgres`
//! feature is enabled.

use std::sync::Arc;

use md5::Digest as _;
use nagoya_beatmaps::{MockFileProvider, MockProvider};
use nagoya_core::ports::{ScoreRepository, UserRepository};
use nagoya_core::{
    AccountService, AuthRateLimit, FavouriteRepository, GlobalRankingSort, RankingService,
    ScoreService, UserScoreKind, UserScoresQuery,
};
use nagoya_domain::{
    BeatmapId, BeatmapMetadata, BeatmapStatus, BeatmapsetId, ClientKind, CredentialKind, Grade,
    ModConfiguration, RankingCategory, RankingPartition, Ruleset, ScoreId, Timestamp, UserId,
};
use nagoya_performance::PerformanceCalculator;
use nagoya_ranking::PageRequest;
use nagoya_scoring::{HitCounts, ScoreSubmission};
use nagoya_storage::MemoryStorage;

const MD5_OF_PASSWORD: &str = "5f4dcc3b5aa765d61d8327deb882cf99";
const BEATMAP_ID: u64 = 75;
const BEATMAP_ID_2: u64 = 76;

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

fn metadata(id: u64, md5: String) -> BeatmapMetadata {
    BeatmapMetadata {
        beatmap_id: BeatmapId::new_trusted(id),
        beatmapset_id: BeatmapsetId::new_trusted(1),
        md5,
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
        count_circles: 300,
        count_sliders: 0,
        count_spinners: 0,
        last_updated: None,
        ranked_date: None,
    }
}

/// A fixture over any storage adapter implementing the core ports.
struct Fixture<S> {
    storage: Arc<S>,
    accounts: AccountService,
    scores: ScoreService,
    ranking: RankingService,
    map_md5: String,
    map_md5_2: String,
    objects: usize,
}

impl Fixture<MemoryStorage> {
    fn memory() -> Self {
        let storage = Arc::new(MemoryStorage::new());
        Self::over(storage)
    }
}

impl<S> Fixture<S>
where
    S: ScoreRepository + UserRepository + nagoya_core::SessionRepository + Send + Sync + 'static,
{
    fn over(storage: Arc<S>) -> Self {
        let objects = 300;
        let map_bytes = synthetic_map(objects);
        let map_md5 = md5_hex(&map_bytes);
        // A second map with different content (different pp curve).
        let mut map_bytes_2 = synthetic_map(objects);
        map_bytes_2.push(b'\n');
        let map_md5_2 = md5_hex(&map_bytes_2);
        let beatmaps = Arc::new(MockProvider::new(vec![
            metadata(BEATMAP_ID, map_md5.clone()),
            metadata(BEATMAP_ID_2, map_md5_2.clone()),
        ]));
        let files = Arc::new(MockFileProvider::new(vec![
            (BeatmapId::new_trusted(BEATMAP_ID), map_bytes),
            (BeatmapId::new_trusted(BEATMAP_ID_2), map_bytes_2),
        ]));
        let accounts = AccountService::new(
            storage.clone(),
            AuthRateLimit {
                capacity: 100,
                refill_per_sec: 10.0,
            },
        );
        let scores = ScoreService::new(
            storage.clone(),
            beatmaps,
            files,
            PerformanceCalculator::new(),
        );
        let ranking = RankingService::new(storage.clone());
        Self {
            storage,
            accounts,
            scores,
            ranking,
            map_md5,
            map_md5_2,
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

    /// Seed a competitive Lazer-partition score through the real
    /// lifecycle.
    async fn seed(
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
        let total = greats + misses;
        let accuracy = if total == 0 {
            0.0
        } else {
            100.0 * (300.0 * f64::from(greats)) / (300.0 * f64::from(total))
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
        self.scores.submit(user_id, submission).await.unwrap().score
    }

    fn query(
        &self,
        user_id: UserId,
        kind: UserScoreKind,
        offset: u32,
        limit: u32,
    ) -> UserScoresQuery {
        UserScoresQuery {
            user_id,
            ruleset: Ruleset::Osu,
            category: RankingCategory::Vanilla,
            partition: RankingPartition::Lazer,
            kind,
            include_fails: false,
            page: PageRequest { offset, limit },
        }
    }
}

#[tokio::test]
async fn user_search_orders_deterministically_and_excludes_restricted() {
    let fixture = Fixture::memory();
    fixture.register("Alice").await;
    fixture.register("alice2").await;
    fixture.register("malice").await;
    fixture.register("Bob").await;
    let restricted = fixture.register("alice-hidden").await;
    nagoya_social::SocialRepository::set_user_restricted(&*fixture.storage, restricted, true)
        .await
        .unwrap();

    // Exact first, then prefix, then substring; each group by name.
    let (users, total) = fixture.storage.search_users("alice", 50, 0).await.unwrap();
    assert_eq!(total, 3, "restricted excluded from the total");
    let names: Vec<&str> = users.iter().map(|u| u.username.as_str()).collect();
    assert_eq!(names, vec!["Alice", "alice2", "malice"]);

    // Pagination applies after ordering.
    let (page, total) = fixture.storage.search_users("alice", 1, 1).await.unwrap();
    assert_eq!(total, 3);
    assert_eq!(page.len(), 1);
    assert_eq!(page[0].username.as_str(), "alice2");

    // No match.
    let (users, total) = fixture.storage.search_users("zzz", 50, 0).await.unwrap();
    assert_eq!(total, 0);
    assert!(users.is_empty());
}

#[tokio::test]
async fn user_score_listings_cover_all_kinds() {
    let fixture = Fixture::memory();
    let alice = fixture.register("alice").await;
    let bob = fixture.register("bob").await;

    fixture
        .seed(alice, "a1", BEATMAP_ID, 500_000, true, 10)
        .await;
    let alice_best = fixture
        .seed(alice, "a2", BEATMAP_ID, 900_000, true, 0)
        .await;
    let alice_b2 = fixture
        .seed(alice, "a3", BEATMAP_ID_2, 800_000, true, 0)
        .await;
    fixture
        .seed(alice, "a4", BEATMAP_ID_2, 100_000, false, 100)
        .await;
    fixture.seed(bob, "b1", BEATMAP_ID, 990_000, true, 0).await;

    // Best: one per beatmap; the better beatmap-1 score wins.
    let page = fixture
        .storage
        .user_scores(&fixture.query(alice, UserScoreKind::Best, 0, 50))
        .await
        .unwrap();
    assert_eq!(page.total, 2);
    assert_eq!(page.items.len(), 2);
    let b1 = page
        .items
        .iter()
        .find(|s| s.beatmap_id.get() == BEATMAP_ID)
        .unwrap();
    assert_eq!(b1.id, alice_best.id);
    // Deterministic ordering: identical queries return identical order.
    let again = fixture
        .storage
        .user_scores(&fixture.query(alice, UserScoreKind::Best, 0, 50))
        .await
        .unwrap();
    let order: Vec<u64> = page.items.iter().map(|s| s.id.0).collect();
    let order2: Vec<u64> = again.items.iter().map(|s| s.id.0).collect();
    assert_eq!(order, order2);

    // Recent: passed only by default; include_fails adds the failure.
    let page = fixture
        .storage
        .user_scores(&fixture.query(alice, UserScoreKind::Recent, 0, 50))
        .await
        .unwrap();
    assert_eq!(page.total, 3);
    let mut with_fails = fixture.query(alice, UserScoreKind::Recent, 0, 50);
    with_fails.include_fails = true;
    let page = fixture.storage.user_scores(&with_fails).await.unwrap();
    assert_eq!(page.total, 4);
    // Newest first: the failed score was submitted last.
    assert!(!page.items[0].passed);

    // Firsts: Alice leads only beatmap 2 (Bob leads beatmap 1).
    let page = fixture
        .storage
        .user_scores(&fixture.query(alice, UserScoreKind::Firsts, 0, 50))
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.items[0].id, alice_b2.id);
    let page = fixture
        .storage
        .user_scores(&fixture.query(bob, UserScoreKind::Firsts, 0, 50))
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.items[0].beatmap_id.get(), BEATMAP_ID);

    // Pagination bounds the page but not the total.
    let page = fixture
        .storage
        .user_scores(&fixture.query(alice, UserScoreKind::Recent, 1, 1))
        .await
        .unwrap();
    assert_eq!(page.total, 3);
    assert_eq!(page.items.len(), 1);
}

#[tokio::test]
async fn score_pins_are_owner_enforced_and_ordered() {
    let fixture = Fixture::memory();
    let alice = fixture.register("alice").await;
    let bob = fixture.register("bob").await;
    let first = fixture
        .seed(alice, "p1", BEATMAP_ID, 900_000, true, 0)
        .await;
    let second = fixture
        .seed(alice, "p2", BEATMAP_ID_2, 800_000, true, 0)
        .await;
    let foreign = fixture.seed(bob, "p3", BEATMAP_ID, 950_000, true, 0).await;

    // Unknown score and foreign score are rejected.
    assert!(!fixture
        .storage
        .set_score_pinned(alice, ScoreId(999_999), true)
        .await
        .unwrap());
    assert!(!fixture
        .storage
        .set_score_pinned(alice, foreign.id, true)
        .await
        .unwrap());

    // Pin both own scores; display order follows pin order.
    assert!(fixture
        .storage
        .set_score_pinned(alice, first.id, true)
        .await
        .unwrap());
    assert!(fixture
        .storage
        .set_score_pinned(alice, second.id, true)
        .await
        .unwrap());
    // Idempotent.
    assert!(fixture
        .storage
        .set_score_pinned(alice, first.id, true)
        .await
        .unwrap());
    assert!(fixture.storage.score_pinned(alice, first.id).await.unwrap());
    assert!(!fixture.storage.score_pinned(bob, first.id).await.unwrap());

    let page = fixture
        .storage
        .user_scores(&fixture.query(alice, UserScoreKind::Pinned, 0, 50))
        .await
        .unwrap();
    assert_eq!(page.total, 2);
    assert_eq!(page.items[0].id, first.id);
    assert_eq!(page.items[1].id, second.id);

    // Unpin removes the pin.
    assert!(fixture
        .storage
        .set_score_pinned(alice, first.id, false)
        .await
        .unwrap());
    assert!(!fixture.storage.score_pinned(alice, first.id).await.unwrap());
    let page = fixture
        .storage
        .user_scores(&fixture.query(alice, UserScoreKind::Pinned, 0, 50))
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.items[0].id, second.id);
}

#[tokio::test]
async fn score_position_reflects_the_leaderboard() {
    let fixture = Fixture::memory();
    let alice = fixture.register("alice").await;
    let bob = fixture.register("bob").await;
    let alice_score = fixture
        .seed(alice, "s1", BEATMAP_ID, 900_000, true, 0)
        .await;
    let bob_score = fixture.seed(bob, "s2", BEATMAP_ID, 990_000, true, 0).await;
    let failed = fixture
        .seed(alice, "s3", BEATMAP_ID_2, 100_000, false, 100)
        .await;

    // Bob's higher-pp score leads; Alice's is second.
    assert_eq!(
        fixture.storage.score_position(bob_score.id).await.unwrap(),
        Some(1)
    );
    assert_eq!(
        fixture
            .storage
            .score_position(alice_score.id)
            .await
            .unwrap(),
        Some(2)
    );
    // Non-competitive and unknown scores have no position.
    assert_eq!(
        fixture.storage.score_position(failed.id).await.unwrap(),
        None
    );
    assert_eq!(
        fixture
            .storage
            .score_position(ScoreId(999_999))
            .await
            .unwrap(),
        None
    );
}

/// v0.9.1: the country-filtered ranking is computed at the storage
/// layer (pushdown), so pagination, totals and ordering are correct
/// within the filtered set, restricted users are excluded, and both
/// adapters agree. Runs against any adapter implementing the ports.
async fn country_ranking_pushdown<S>(storage: Arc<S>)
where
    S: ScoreRepository
        + UserRepository
        + nagoya_core::SessionRepository
        + nagoya_social::SocialRepository
        + Send
        + Sync
        + 'static,
{
    let fixture = Fixture::over(storage);
    let alice = fixture.register("cb-alice").await;
    let bob = fixture.register("cb-bob").await;
    let carol = fixture.register("cb-carol").await;
    let dave = fixture.register("cb-dave").await;
    let erin = fixture.register("cb-erin").await;

    let us = nagoya_domain::CountryCode::parse("US").unwrap();
    let nl = nagoya_domain::CountryCode::parse("NL").unwrap();
    fixture.accounts.set_country(alice, Some(us)).await.unwrap();
    fixture.accounts.set_country(bob, Some(us)).await.unwrap();
    fixture.accounts.set_country(carol, Some(nl)).await.unwrap();
    fixture.accounts.set_country(erin, Some(us)).await.unwrap();
    // dave keeps no country; erin is restricted (ADR-0008: treated as
    // nonexistent, so excluded from the country ranking even though
    // her pp would top it).
    fixture
        .storage
        .set_user_restricted(erin, true)
        .await
        .unwrap();

    // Distinct pp via miss counts; distinct ranked scores via totals.
    fixture
        .seed(alice, "cb1", BEATMAP_ID, 100_000, true, 10)
        .await;
    fixture.seed(bob, "cb2", BEATMAP_ID, 900_000, true, 0).await;
    fixture
        .seed(carol, "cb3", BEATMAP_ID, 500_000, true, 5)
        .await;
    fixture
        .seed(dave, "cb4", BEATMAP_ID, 700_000, true, 2)
        .await;
    fixture
        .seed(erin, "cb5", BEATMAP_ID, 990_000, true, 0)
        .await;

    let bucket = (
        Ruleset::Osu,
        RankingCategory::Vanilla,
        RankingPartition::Lazer,
    );
    let page = |offset: u32, limit: u32| PageRequest { offset, limit };

    // Unfiltered global ranking (no regression): all five users.
    let global = fixture
        .ranking
        .global_ranking_sorted(
            bucket.0,
            bucket.1,
            bucket.2,
            GlobalRankingSort::Performance,
            page(0, 50),
        )
        .await
        .unwrap();
    assert_eq!(global.total, 5, "unfiltered ranking is unchanged");

    // The expected country ordering: the global ordering restricted to
    // non-restricted users with the matching country.
    let expected_us: Vec<UserId> = global
        .items
        .iter()
        .map(|s| s.user_id)
        .filter(|id| *id == alice || *id == bob)
        .collect();
    assert_eq!(expected_us.len(), 2);

    // Country filter, full page: only alice + bob (erin restricted,
    // dave no country, carol NL), same relative order as global.
    let us_page = fixture
        .ranking
        .global_ranking_sorted_in_country(
            bucket.0,
            bucket.1,
            bucket.2,
            GlobalRankingSort::Performance,
            us,
            page(0, 50),
        )
        .await
        .unwrap();
    assert_eq!(us_page.total, 2, "total counts only matching users");
    let got_us: Vec<UserId> = us_page.items.iter().map(|s| s.user_id).collect();
    assert_eq!(
        got_us, expected_us,
        "country ordering matches the global ordering restricted to the country"
    );

    // Pagination within the filtered set: page size 1 walks the two
    // matching users; offset 2 is empty but keeps the filtered total.
    let p1 = fixture
        .ranking
        .global_ranking_sorted_in_country(
            bucket.0,
            bucket.1,
            bucket.2,
            GlobalRankingSort::Performance,
            us,
            page(0, 1),
        )
        .await
        .unwrap();
    let p2 = fixture
        .ranking
        .global_ranking_sorted_in_country(
            bucket.0,
            bucket.1,
            bucket.2,
            GlobalRankingSort::Performance,
            us,
            page(1, 1),
        )
        .await
        .unwrap();
    let p3 = fixture
        .ranking
        .global_ranking_sorted_in_country(
            bucket.0,
            bucket.1,
            bucket.2,
            GlobalRankingSort::Performance,
            us,
            page(2, 1),
        )
        .await
        .unwrap();
    assert_eq!(p1.items.len(), 1);
    assert_eq!(p2.items.len(), 1);
    assert_eq!(p3.items.len(), 0, "pagination is within the filtered set");
    assert_eq!(p1.total, 2);
    assert_eq!(p2.total, 2);
    assert_eq!(p3.total, 2);
    assert_eq!(p1.items[0].user_id, expected_us[0]);
    assert_eq!(p2.items[0].user_id, expected_us[1]);
    assert_ne!(p1.items[0].user_id, p2.items[0].user_id);

    // Score sort within the country: bob's 900k > alice's 100k.
    let us_score = fixture
        .ranking
        .global_ranking_sorted_in_country(
            bucket.0,
            bucket.1,
            bucket.2,
            GlobalRankingSort::Score,
            us,
            page(0, 50),
        )
        .await
        .unwrap();
    assert_eq!(us_score.total, 2);
    assert_eq!(us_score.items[0].user_id, bob);
    assert_eq!(us_score.items[1].user_id, alice);

    // NL: carol only.
    let nl_page = fixture
        .ranking
        .global_ranking_sorted_in_country(
            bucket.0,
            bucket.1,
            bucket.2,
            GlobalRankingSort::Performance,
            nl,
            page(0, 50),
        )
        .await
        .unwrap();
    assert_eq!(nl_page.total, 1);
    assert_eq!(nl_page.items[0].user_id, carol);
}

#[tokio::test]
async fn country_ranking_pushdown_memory() {
    country_ranking_pushdown(Arc::new(MemoryStorage::new())).await;
}

#[tokio::test]
async fn global_ranking_sorts_by_performance_and_score() {
    let fixture = Fixture::memory();
    let alice = fixture.register("alice").await;
    let bob = fixture.register("bob").await;
    // Alice: lower pp but higher ranked score than Bob is not
    // constructible with one beatmap; use two beatmaps so the orderings
    // differ: Alice has the higher total ranked score, Bob the higher
    // single pp.
    fixture
        .seed(alice, "g1", BEATMAP_ID, 900_000, true, 0)
        .await;
    fixture
        .seed(alice, "g2", BEATMAP_ID_2, 900_000, true, 0)
        .await;
    fixture.seed(bob, "g3", BEATMAP_ID, 990_000, true, 0).await;

    let performance = fixture
        .ranking
        .global_ranking_sorted(
            Ruleset::Osu,
            RankingCategory::Vanilla,
            RankingPartition::Lazer,
            GlobalRankingSort::Performance,
            PageRequest {
                offset: 0,
                limit: 50,
            },
        )
        .await
        .unwrap();
    assert_eq!(performance.total, 2);
    // Weighted pp: Bob's single best weights higher than Alice's two
    // (0.95 weighting) only if his pp is sufficiently higher — assert
    // the deterministic invariant instead: ordering matches the sort
    // key with user-id tiebreak.
    let pps: Vec<f64> = performance.items.iter().map(|s| s.weighted_pp).collect();
    assert!(pps[0] >= pps[1], "performance sort is descending");

    let score = fixture
        .ranking
        .global_ranking_sorted(
            Ruleset::Osu,
            RankingCategory::Vanilla,
            RankingPartition::Lazer,
            GlobalRankingSort::Score,
            PageRequest {
                offset: 0,
                limit: 50,
            },
        )
        .await
        .unwrap();
    let scores: Vec<i64> = score.items.iter().map(|s| s.ranked_score).collect();
    assert!(scores[0] >= scores[1], "score sort is descending");
    // Alice has two ranked scores; her ranked total exceeds Bob's.
    assert_eq!(score.items[0].user_id, alice);
}

#[tokio::test]
async fn favourites_round_trip_through_the_repository() {
    let fixture = Fixture::memory();
    let alice = fixture.register("alice").await;
    let bob = fixture.register("bob").await;
    let set_a = BeatmapsetId::new_trusted(101);
    let set_b = BeatmapsetId::new_trusted(102);

    // Empty initially.
    assert!(!fixture.storage.is_favourite(alice, set_a).await.unwrap());
    assert_eq!(fixture.storage.favourite_count(set_a).await.unwrap(), 0);

    fixture
        .storage
        .set_favourite(alice, set_a, true)
        .await
        .unwrap();
    fixture
        .storage
        .set_favourite(alice, set_b, true)
        .await
        .unwrap();
    fixture
        .storage
        .set_favourite(bob, set_a, true)
        .await
        .unwrap();
    // Idempotent.
    fixture
        .storage
        .set_favourite(alice, set_a, true)
        .await
        .unwrap();

    assert!(fixture.storage.is_favourite(alice, set_a).await.unwrap());
    assert_eq!(fixture.storage.favourite_count(set_a).await.unwrap(), 2);
    assert_eq!(fixture.storage.favourite_count(set_b).await.unwrap(), 1);

    let ids = fixture.storage.favourite_set_ids(alice).await.unwrap();
    assert_eq!(
        ids.iter().map(|id| id.get()).collect::<Vec<_>>(),
        vec![101, 102]
    );

    let page = fixture
        .storage
        .favourites_page(
            alice,
            PageRequest {
                offset: 0,
                limit: 1,
            },
        )
        .await
        .unwrap();
    assert_eq!(page.total, 2);
    assert_eq!(page.items.len(), 1);

    fixture
        .storage
        .set_favourite(alice, set_a, false)
        .await
        .unwrap();
    assert!(!fixture.storage.is_favourite(alice, set_a).await.unwrap());
    assert_eq!(fixture.storage.favourite_count(set_a).await.unwrap(), 1);
}

/// PostgreSQL adapter tests for the same ports (gated on the
/// `postgres` feature and `NAGOYA_TEST_DATABASE_URL`).
#[cfg(feature = "postgres")]
mod postgres {
    use super::*;
    use nagoya_storage::PostgresStorage;

    static DB_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    async fn storage() -> Option<Arc<PostgresStorage>> {
        let url = std::env::var("NAGOYA_TEST_DATABASE_URL").ok()?;
        let storage = Arc::new(
            PostgresStorage::connect(&url)
                .await
                .expect("connect + migrate must succeed"),
        );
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
    async fn pg_country_ranking_pushdown() {
        let _guard = DB_LOCK.lock().await;
        let storage = require_db!();
        country_ranking_pushdown(storage).await;
    }

    #[tokio::test]
    async fn pg_user_search_and_listings_and_pins_and_favourites() {
        let _guard = DB_LOCK.lock().await;
        let storage = require_db!();
        let fixture = Fixture::over(storage.clone());

        let alice = fixture.register("Alice").await;
        let bob = fixture.register("bob").await;
        fixture
            .seed(alice, "a1", BEATMAP_ID, 900_000, true, 0)
            .await;
        fixture
            .seed(alice, "a2", BEATMAP_ID_2, 800_000, true, 0)
            .await;
        fixture.seed(bob, "b1", BEATMAP_ID, 990_000, true, 0).await;

        // Search.
        let (users, total) = storage.search_users("ali", 50, 0).await.unwrap();
        assert_eq!(total, 1);
        assert_eq!(users[0].username.as_str(), "Alice");

        // Listings.
        let page = storage
            .user_scores(&fixture.query(alice, UserScoreKind::Best, 0, 50))
            .await
            .unwrap();
        assert_eq!(page.total, 2);
        let page = storage
            .user_scores(&fixture.query(alice, UserScoreKind::Firsts, 0, 50))
            .await
            .unwrap();
        assert_eq!(page.total, 1);
        assert_eq!(page.items[0].beatmap_id.get(), BEATMAP_ID_2);
        let page = storage
            .user_scores(&fixture.query(bob, UserScoreKind::Firsts, 0, 50))
            .await
            .unwrap();
        assert_eq!(page.total, 1);

        // Pins.
        let score = storage
            .user_scores(&fixture.query(alice, UserScoreKind::Best, 0, 50))
            .await
            .unwrap()
            .items
            .remove(0);
        assert!(storage
            .set_score_pinned(alice, score.id, true)
            .await
            .unwrap());
        assert!(!storage.set_score_pinned(bob, score.id, true).await.unwrap());
        assert!(storage.score_pinned(alice, score.id).await.unwrap());
        let page = storage
            .user_scores(&fixture.query(alice, UserScoreKind::Pinned, 0, 50))
            .await
            .unwrap();
        assert_eq!(page.total, 1);

        // Position.
        assert_eq!(storage.score_position(score.id).await.unwrap(), Some(2));

        // Sorted rankings.
        let ranking = fixture
            .ranking
            .global_ranking_sorted(
                Ruleset::Osu,
                RankingCategory::Vanilla,
                RankingPartition::Lazer,
                GlobalRankingSort::Score,
                PageRequest {
                    offset: 0,
                    limit: 50,
                },
            )
            .await
            .unwrap();
        assert_eq!(ranking.total, 2);

        // Favourites.
        let set = BeatmapsetId::new_trusted(4242);
        storage.set_favourite(alice, set, true).await.unwrap();
        storage.set_favourite(bob, set, true).await.unwrap();
        assert_eq!(storage.favourite_count(set).await.unwrap(), 2);
        assert!(storage.is_favourite(alice, set).await.unwrap());
        assert_eq!(storage.favourite_set_ids(alice).await.unwrap().len(), 1);
        storage.set_favourite(alice, set, false).await.unwrap();
        assert_eq!(storage.favourite_count(set).await.unwrap(), 1);
    }
}
