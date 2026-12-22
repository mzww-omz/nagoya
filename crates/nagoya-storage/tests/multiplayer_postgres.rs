//! PostgreSQL adapter integration tests for the multiplayer port and
//! notifications (v0.6.0).
//!
//! Run only when `NAGOYA_TEST_DATABASE_URL` points at a disposable
//! PostgreSQL database (see `docs/development.md`); otherwise they skip
//! with a clear message. The database is truncated between tests, so
//! tests must not run concurrently (DB_LOCK).
//!
//! ```sh
//! NAGOYA_TEST_DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55432/nagoya_test \
//!   cargo test -p nagoya-storage --features postgres --test multiplayer_postgres
//! ```

#![cfg(feature = "postgres")]

use std::sync::Arc;

use nagoya_domain::{
    BeatmapId, CredentialKind, ModConfiguration, Readiness, RoomId, Ruleset, Team, TeamMode,
    Timestamp, UserId, WinCondition,
};
use nagoya_multiplayer::{MultiplayerRepository, NewMatchResult, NewRoomChatMessage};
use nagoya_social::{NewNotification, SocialRepository};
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
    sqlx::query(
        "TRUNCATE TABLE sessions, users, match_results, match_result_entries, room_chat_messages, notifications RESTART IDENTITY CASCADE",
    )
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

async fn create_user(storage: &PostgresStorage, username: &str) -> UserId {
    let accounts = nagoya_core::AccountService::new(
        Arc::new(storage.clone()),
        nagoya_core::AuthRateLimit::default(),
    );
    accounts
        .register(username, MD5_OF_PASSWORD, CredentialKind::StableMd5Hex)
        .await
        .unwrap()
        .id
}

fn sample_result(room_id: RoomId, alice: UserId, bob: UserId) -> NewMatchResult {
    NewMatchResult {
        room_id,
        room_name: "pg room".to_owned(),
        ruleset: Ruleset::Osu,
        beatmap_id: Some(BeatmapId::new(75).unwrap()),
        team_mode: TeamMode::HeadToHead,
        win_condition: WinCondition::Score,
        started_at: Timestamp::from_unix(1_000_000),
        ended_at: Timestamp::from_unix(1_000_100),
        entries: vec![
            nagoya_domain::MatchScoreEntry {
                user_id: alice,
                slot: 0,
                team: Team::Neutral,
                mods: ModConfiguration::Stable { legacy_bits: 8 },
                score: Some(nagoya_domain::SlotScore {
                    total_score: 500_000,
                    accuracy: 0.99,
                    max_combo: 100,
                    combo: 100,
                    misses: 0,
                }),
                readiness: Readiness::Finished,
                placement: 1,
            },
            nagoya_domain::MatchScoreEntry {
                user_id: bob,
                slot: 1,
                team: Team::Blue,
                mods: ModConfiguration::Lazer {
                    acronyms: vec!["HD".to_owned(), "DT".to_owned()],
                },
                score: None,
                readiness: Readiness::Failed,
                placement: 2,
            },
        ],
    }
}

#[tokio::test]
async fn match_results_round_trip_transactionally() {
    let _guard = DB_LOCK.lock().await;
    let storage = require_db!();
    let alice = create_user(&storage, "alice").await;
    let bob = create_user(&storage, "bob").await;

    let room_id = RoomId(42);
    let result = storage
        .record_match_result(&sample_result(room_id, alice, bob))
        .await
        .unwrap();
    assert!(result.id >= 1);
    assert_eq!(result.entries.len(), 2);

    // Find by ID: entries ordered by placement, mods preserved in the
    // original client representation.
    let found = storage.find_match_result(result.id).await.unwrap().unwrap();
    assert_eq!(found.room_id, room_id);
    assert_eq!(found.entries.len(), 2);
    assert_eq!(found.entries[0].user_id, alice);
    assert_eq!(found.entries[0].placement, 1);
    assert_eq!(
        found.entries[0].mods,
        ModConfiguration::Stable { legacy_bits: 8 }
    );
    assert_eq!(found.entries[1].user_id, bob);
    assert_eq!(found.entries[1].team, Team::Blue);
    assert_eq!(
        found.entries[1].mods,
        ModConfiguration::Lazer {
            acronyms: vec!["HD".to_owned(), "DT".to_owned()]
        }
    );
    assert!(found.entries[1].score.is_none());
    assert_eq!(found.entries[1].readiness, Readiness::Failed);

    // Room and user listings.
    let room_results = storage.list_room_match_results(room_id, 10).await.unwrap();
    assert_eq!(room_results.len(), 1);
    let alice_results = storage.list_user_match_results(alice, 10).await.unwrap();
    assert_eq!(alice_results.len(), 1);
    let carol_results = storage
        .list_user_match_results(UserId::new(999).unwrap(), 10)
        .await
        .unwrap();
    assert!(carol_results.is_empty());

    // A second result for the same room lists newest-first.
    let second = storage
        .record_match_result(&sample_result(room_id, alice, bob))
        .await
        .unwrap();
    assert!(second.id > result.id);
    let room_results = storage.list_room_match_results(room_id, 10).await.unwrap();
    assert_eq!(room_results.len(), 2);
    assert_eq!(room_results[0].id, second.id);
}

#[tokio::test]
async fn room_chat_messages_persist_prune_and_delete() {
    let _guard = DB_LOCK.lock().await;
    let storage = require_db!();
    let alice = create_user(&storage, "alice").await;
    let room_id = RoomId(7);

    for i in 0..5 {
        storage
            .add_room_chat_message(&NewRoomChatMessage {
                room_id,
                sender_id: alice,
                content: format!("msg {i}"),
                sent_at: Timestamp::from_unix(1_000_000 + i),
            })
            .await
            .unwrap();
    }

    // History: newest `limit`, ascending order, `since` exclusive.
    let all = storage.room_chat_messages(room_id, 10, None).await.unwrap();
    assert_eq!(all.len(), 5);
    assert_eq!(all[0].content, "msg 0");
    let limited = storage.room_chat_messages(room_id, 2, None).await.unwrap();
    assert_eq!(limited.len(), 2);
    assert_eq!(limited[0].content, "msg 3");
    let since = storage
        .room_chat_messages(room_id, 10, Some(all[2].id))
        .await
        .unwrap();
    assert_eq!(since.len(), 2);
    assert_eq!(since[0].content, "msg 3");

    // Retention pruning keeps the newest.
    let removed = storage.prune_room_chat(room_id, 3).await.unwrap();
    assert_eq!(removed, 2);
    let remaining = storage.room_chat_messages(room_id, 10, None).await.unwrap();
    assert_eq!(remaining.len(), 3);
    assert_eq!(remaining[0].content, "msg 2");

    // Room deletion cleanup removes all chat rows.
    let deleted = storage.delete_room_chat(room_id).await.unwrap();
    assert_eq!(deleted, 3);
    assert!(storage
        .room_chat_messages(room_id, 10, None)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn notifications_round_trip_and_acknowledge() {
    let _guard = DB_LOCK.lock().await;
    let storage = require_db!();
    let alice = create_user(&storage, "alice").await;
    let bob = create_user(&storage, "bob").await;

    let n1 = storage
        .add_notification(&NewNotification {
            user_id: alice,
            name: "room_invite".to_owned(),
            object_type: Some("room".to_owned()),
            object_id: Some(42),
            source_user_id: Some(bob),
            details: "{\"room_name\":\"pg\"}".to_owned(),
            idempotency_key: None,
            created_at: Timestamp::from_unix(1_000_000),
        })
        .await
        .unwrap();
    let n2 = storage
        .add_notification(&NewNotification {
            user_id: alice,
            name: "report_resolved".to_owned(),
            object_type: None,
            object_id: None,
            source_user_id: None,
            details: "{}".to_owned(),
            idempotency_key: None,
            created_at: Timestamp::from_unix(1_000_001),
        })
        .await
        .unwrap();
    assert!(!n1.is_read);
    assert_eq!(n1.source_user_id, Some(bob));

    assert_eq!(storage.unread_notification_count(alice).await.unwrap(), 2);

    // Newest-first listing; unread-only filter.
    let list = storage.list_notifications(alice, 10, false).await.unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].id, n2.id);
    let unread = storage.list_notifications(alice, 10, true).await.unwrap();
    assert_eq!(unread.len(), 2);

    // Acknowledge: recipient-scoped and idempotent.
    assert_eq!(
        storage
            .mark_notifications_read(alice, &[n1.id])
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        storage
            .mark_notifications_read(alice, &[n1.id])
            .await
            .unwrap(),
        0
    );
    // Another user cannot acknowledge alice's rows.
    assert_eq!(
        storage
            .mark_notifications_read(bob, &[n2.id])
            .await
            .unwrap(),
        0
    );
    assert_eq!(storage.unread_notification_count(alice).await.unwrap(), 1);

    assert_eq!(storage.mark_all_notifications_read(alice).await.unwrap(), 1);
    assert_eq!(storage.unread_notification_count(alice).await.unwrap(), 0);
    assert!(storage
        .list_notifications(alice, 10, true)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn notifications_creation_is_idempotent_on_the_caller_key() {
    let _guard = DB_LOCK.lock().await;
    let storage = require_db!();
    let alice = create_user(&storage, "alice").await;
    let bob = create_user(&storage, "bob").await;

    let base = |user_id: UserId, key: Option<&str>, at: i64| NewNotification {
        user_id,
        name: "room_invite".to_owned(),
        object_type: None,
        object_id: None,
        source_user_id: None,
        details: "{}".to_owned(),
        idempotency_key: key.map(str::to_owned),
        created_at: Timestamp::from_unix(at),
    };

    // A retry with the same (recipient, key) returns the original row;
    // this exercises the migration 0014 column + partial unique index
    // (without the index the retry would insert a duplicate).
    let first = storage
        .add_notification(&base(alice, Some("invite-42"), 1_000_000))
        .await
        .unwrap();
    let retry = storage
        .add_notification(&base(alice, Some("invite-42"), 1_000_001))
        .await
        .unwrap();
    assert_eq!(retry.id, first.id);
    assert_eq!(
        storage
            .list_notifications(alice, 10, false)
            .await
            .unwrap()
            .len(),
        1
    );

    // Uniqueness is recipient-scoped.
    let other = storage
        .add_notification(&base(bob, Some("invite-42"), 1_000_002))
        .await
        .unwrap();
    assert_ne!(other.id, first.id);

    // Callers that pass no key keep the original duplicating behavior.
    storage
        .add_notification(&base(alice, None, 1_000_003))
        .await
        .unwrap();
    storage
        .add_notification(&base(alice, None, 1_000_004))
        .await
        .unwrap();
    assert_eq!(
        storage
            .list_notifications(alice, 10, false)
            .await
            .unwrap()
            .len(),
        3
    );
}

#[tokio::test]
async fn notifications_retention_prune_keeps_the_newest() {
    let _guard = DB_LOCK.lock().await;
    let storage = require_db!();
    let alice = create_user(&storage, "alice").await;
    let bob = create_user(&storage, "bob").await;

    let base = |user_id: UserId, name: &str, key: Option<&str>, at: i64| NewNotification {
        user_id,
        name: name.to_owned(),
        object_type: None,
        object_id: None,
        source_user_id: None,
        details: "{}".to_owned(),
        idempotency_key: key.map(str::to_owned),
        created_at: Timestamp::from_unix(at),
    };

    let first = storage
        .add_notification(&base(alice, "n0", Some("k0"), 1_000_000))
        .await
        .unwrap();
    for i in 1..5 {
        storage
            .add_notification(&base(
                alice,
                &format!("n{i}"),
                Some(&format!("k{i}")),
                1_000_000 + i,
            ))
            .await
            .unwrap();
    }
    storage
        .add_notification(&base(bob, "b0", None, 1_000_000))
        .await
        .unwrap();

    // Pruning keeps the newest N rows of the target user only.
    let removed = storage.prune_notifications(alice, 2).await.unwrap();
    assert_eq!(removed, 3);
    let list = storage.list_notifications(alice, 10, false).await.unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].name, "n4");
    assert_eq!(list[1].name, "n3");
    assert_eq!(
        storage
            .list_notifications(bob, 10, false)
            .await
            .unwrap()
            .len(),
        1
    );

    // Idempotent once within the bound.
    assert_eq!(storage.prune_notifications(alice, 2).await.unwrap(), 0);

    // A pruned row's idempotency key no longer conflicts: a retry
    // creates a fresh notification.
    let retried = storage
        .add_notification(&base(alice, "n0-retry", Some("k0"), 1_000_100))
        .await
        .unwrap();
    assert_ne!(retried.id, first.id);
    assert_eq!(
        storage
            .list_notifications(alice, 10, false)
            .await
            .unwrap()
            .len(),
        3
    );
}
