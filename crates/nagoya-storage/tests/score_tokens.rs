//! Score token lifecycle integration tests (v0.4.1).
//!
//! Covers the persistent pending-submission lifecycle: explicit states,
//! expiry, atomic consumption under concurrency, idempotent retries,
//! and — for the PostgreSQL adapter — recovery after a process restart
//! (a new adapter instance over the same database finds the pending
//! token and can still consume it).
//!
//! PostgreSQL tests run only when `NAGOYA_TEST_DATABASE_URL` points at
//! a disposable database (see `docs/development.md`); otherwise they
//! skip with a clear message.

#![cfg(feature = "postgres")]

use std::sync::Arc;

use nagoya_core::{NewScoreToken, ScoreTokenRepository, ScoreTokenState, TokenConsumeResult};
use nagoya_domain::{BeatmapId, Ruleset, ScoreId, Timestamp, UserId};
use nagoya_storage::{MemoryStorage, PostgresStorage};
use sqlx::Row;

fn new_token(user: i32, beatmap: u64, ttl_secs: i64) -> NewScoreToken {
    let now = Timestamp::now();
    NewScoreToken {
        user_id: UserId::new_trusted(user),
        beatmap_id: BeatmapId::new_trusted(beatmap),
        ruleset: Ruleset::Osu,
        created_at: now,
        expires_at: Timestamp::from_unix(now.unix() + ttl_secs),
    }
}

// --- in-memory adapter ---

#[tokio::test]
async fn memory_token_lifecycle() {
    let storage = MemoryStorage::new();
    let repo = &storage as &dyn ScoreTokenRepository;

    // Create: pending, bound, Int64-range id.
    let token = repo.create_token(&new_token(3, 75, 3600)).await.unwrap();
    assert_eq!(token.state, ScoreTokenState::Pending);
    assert_eq!(token.user_id, UserId::new_trusted(3));
    assert_eq!(token.beatmap_id, BeatmapId::new_trusted(75));
    assert_eq!(token.ruleset, Ruleset::Osu);
    assert!(token.id >= 1 && token.id <= i64::MAX as u64);
    assert!(token.is_live(Timestamp::now()));
    assert_eq!(token.score_id, None);

    // Find round-trip.
    let found = repo.find_token(token.id).await.unwrap().unwrap();
    assert_eq!(found, token);

    // Atomic consumption: first wins, retries observe the score.
    assert_eq!(
        repo.consume_token(token.id, ScoreId(42)).await.unwrap(),
        TokenConsumeResult::Consumed
    );
    assert_eq!(
        repo.consume_token(token.id, ScoreId(42)).await.unwrap(),
        TokenConsumeResult::AlreadyConsumed {
            score_id: ScoreId(42)
        }
    );
    let consumed = repo.find_token(token.id).await.unwrap().unwrap();
    assert_eq!(consumed.state, ScoreTokenState::Consumed);
    assert_eq!(consumed.score_id, Some(ScoreId(42)));
    assert!(!consumed.is_live(Timestamp::now()));

    // Unknown token.
    assert_eq!(
        repo.consume_token(999_999, ScoreId(1)).await.unwrap(),
        TokenConsumeResult::NotPending
    );
    assert_eq!(repo.find_token(999_999).await.unwrap(), None);
}

#[tokio::test]
async fn memory_expired_tokens_are_not_live() {
    let storage = MemoryStorage::new();
    let repo = &storage as &dyn ScoreTokenRepository;

    // Already-expired token: created in the past with a short TTL.
    let mut new = new_token(3, 75, 10);
    new.created_at = Timestamp::from_unix(Timestamp::now().unix() - 100);
    new.expires_at = Timestamp::from_unix(Timestamp::now().unix() - 90);
    let token = repo.create_token(&new).await.unwrap();
    assert!(!token.is_live(Timestamp::now()));

    // expire_tokens transitions the state explicitly.
    let expired = repo.expire_tokens(Timestamp::now()).await.unwrap();
    assert_eq!(expired, 1);
    let found = repo.find_token(token.id).await.unwrap().unwrap();
    assert_eq!(found.state, ScoreTokenState::Expired);
    assert_eq!(
        repo.consume_token(token.id, ScoreId(1)).await.unwrap(),
        TokenConsumeResult::NotPending
    );
}

#[tokio::test]
async fn memory_concurrent_consume_has_exactly_one_winner() {
    let storage = Arc::new(MemoryStorage::new());
    let repo: Arc<dyn ScoreTokenRepository> = storage.clone();
    let token = repo.create_token(&new_token(3, 75, 3600)).await.unwrap();

    let mut handles = Vec::new();
    for score in 1..=16u64 {
        let repo = repo.clone();
        let id = token.id;
        handles.push(tokio::spawn(async move {
            repo.consume_token(id, ScoreId(score)).await.unwrap()
        }));
    }
    let mut consumed = 0;
    let mut already = 0;
    for handle in handles {
        match handle.await.unwrap() {
            TokenConsumeResult::Consumed => consumed += 1,
            TokenConsumeResult::AlreadyConsumed { .. } => already += 1,
            TokenConsumeResult::NotPending => panic!("token must stay consumable"),
        }
    }
    assert_eq!(consumed, 1, "exactly one concurrent consumption wins");
    assert_eq!(already, 15);
}

/// Seed the user row the token FK references (the gateway only issues
/// tokens to authenticated users).
async fn seed_user(storage: &PostgresStorage) {
    sqlx::query(
        "INSERT INTO users (id, username, username_lower, credential_kind, credential_hash, created_at)
         VALUES (3, 'lab', 'lab', 'raw_password', 'x', 0) ON CONFLICT (id) DO NOTHING",
    )
    .execute(storage.pool())
    .await
    .expect("seed user");
}

/// Seed a stored score row and return its id (token consumption
/// references a real score, exactly like the gateway flow: submit
/// first, then consume).
async fn seed_score(storage: &PostgresStorage, key: &str) -> ScoreId {
    let row = sqlx::query(
        "INSERT INTO scores (user_id, beatmap_id, submission_key, ruleset, mods_repr, category,
                             client_kind, client_version, n300, n100, n50, n_geki, n_katu, n_miss,
                             grade, passed, perfect, total_score, max_combo, accuracy_percent,
                             accuracy_source, competitive, submitted_at)
         VALUES (3, 75, $1, 'osu', 'stable:0x0', 'vanilla', 'stable', 'b20240101',
                 1,0,0,0,0,0, 'x', true, false, 1000, 1, 100.0, 'server_computed', true, 0)
         RETURNING id",
    )
    .bind(key)
    .fetch_one(storage.pool())
    .await
    .expect("seed score");
    ScoreId(row.get::<i64, _>("id") as u64)
}

// --- PostgreSQL adapter ---

/// Tests share one database and truncate it, so they must not run
/// concurrently.
static DB_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn storage() -> Option<PostgresStorage> {
    let url = std::env::var("NAGOYA_TEST_DATABASE_URL").ok()?;
    let storage = PostgresStorage::connect(&url)
        .await
        .expect("connect + migrate must succeed");
    sqlx::query("TRUNCATE TABLE score_tokens, scores, sessions, users RESTART IDENTITY CASCADE")
        .execute(storage.pool())
        .await
        .expect("truncate");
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
async fn postgres_token_round_trip_and_states() {
    let _guard = DB_LOCK.lock().await;
    let storage = require_db!();
    seed_user(&storage).await;
    let score_id = seed_score(&storage, "seed-round-trip").await;
    let repo = &storage as &dyn ScoreTokenRepository;

    let token = repo.create_token(&new_token(3, 75, 3600)).await.unwrap();
    assert_eq!(token.state, ScoreTokenState::Pending);
    assert!(token.id <= i64::MAX as u64);

    let found = repo.find_token(token.id).await.unwrap().unwrap();
    assert_eq!(found, token);

    assert_eq!(
        repo.consume_token(token.id, score_id).await.unwrap(),
        TokenConsumeResult::Consumed
    );
    assert_eq!(
        repo.consume_token(token.id, score_id).await.unwrap(),
        TokenConsumeResult::AlreadyConsumed { score_id }
    );
    let consumed = repo.find_token(token.id).await.unwrap().unwrap();
    assert_eq!(consumed.state, ScoreTokenState::Consumed);
    assert_eq!(consumed.score_id, Some(score_id));
}

#[tokio::test]
async fn postgres_pending_token_survives_restart() {
    let _guard = DB_LOCK.lock().await;
    let url = match std::env::var("NAGOYA_TEST_DATABASE_URL") {
        Ok(url) => url,
        Err(_) => {
            eprintln!("skipping: NAGOYA_TEST_DATABASE_URL is not set");
            return;
        }
    };

    // "Process 1": create a pending token, then drop the adapter
    // without consuming it (the simulated crash/restart).
    let token = {
        let storage = PostgresStorage::connect(&url)
            .await
            .expect("connect + migrate");
        sqlx::query(
            "TRUNCATE TABLE score_tokens, scores, sessions, users RESTART IDENTITY CASCADE",
        )
        .execute(storage.pool())
        .await
        .expect("truncate");
        seed_user(&storage).await;
        let repo = &storage as &dyn ScoreTokenRepository;
        repo.create_token(&new_token(3, 75, 3600)).await.unwrap()
    };

    // "Process 2" (after restart): a fresh adapter over the same
    // database finds the pending token and can consume it.
    let storage = PostgresStorage::connect(&url)
        .await
        .expect("connect + migrate after restart");
    let repo = &storage as &dyn ScoreTokenRepository;
    let found = repo
        .find_token(token.id)
        .await
        .unwrap()
        .expect("pending token survives the restart");
    assert_eq!(found.state, ScoreTokenState::Pending);
    assert!(found.is_live(Timestamp::now()));
    let score_id = seed_score(&storage, "seed-restart").await;
    assert_eq!(
        repo.consume_token(token.id, score_id).await.unwrap(),
        TokenConsumeResult::Consumed
    );
}

#[tokio::test]
async fn postgres_concurrent_consume_has_exactly_one_winner() {
    let _guard = DB_LOCK.lock().await;
    let storage = Arc::new(require_db!());
    seed_user(&storage).await;
    let score_id = seed_score(&storage, "seed-concurrent").await;
    let repo: Arc<dyn ScoreTokenRepository> = storage.clone();
    let token = repo.create_token(&new_token(3, 75, 3600)).await.unwrap();

    let mut handles = Vec::new();
    for _ in 0..8 {
        let repo = repo.clone();
        let id = token.id;
        handles.push(tokio::spawn(async move {
            repo.consume_token(id, score_id).await.unwrap()
        }));
    }
    let mut consumed = 0;
    let mut already = 0;
    for handle in handles {
        match handle.await.unwrap() {
            TokenConsumeResult::Consumed => consumed += 1,
            TokenConsumeResult::AlreadyConsumed { .. } => already += 1,
            TokenConsumeResult::NotPending => panic!("token must stay consumable"),
        }
    }
    assert_eq!(consumed, 1, "exactly one concurrent consumption wins");
    assert_eq!(already, 7);
}

#[tokio::test]
async fn postgres_expired_tokens_are_cleaned_up() {
    let _guard = DB_LOCK.lock().await;
    let storage = require_db!();
    seed_user(&storage).await;
    let repo = &storage as &dyn ScoreTokenRepository;

    let mut new = new_token(3, 75, 10);
    new.created_at = Timestamp::from_unix(Timestamp::now().unix() - 100);
    new.expires_at = Timestamp::from_unix(Timestamp::now().unix() - 90);
    let token = repo.create_token(&new).await.unwrap();
    assert!(!token.is_live(Timestamp::now()));

    let expired = repo.expire_tokens(Timestamp::now()).await.unwrap();
    assert_eq!(expired, 1);
    let found = repo.find_token(token.id).await.unwrap().unwrap();
    assert_eq!(found.state, ScoreTokenState::Expired);
    assert_eq!(
        repo.consume_token(token.id, ScoreId(1)).await.unwrap(),
        TokenConsumeResult::NotPending
    );
}
