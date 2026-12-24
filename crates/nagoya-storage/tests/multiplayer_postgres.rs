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

use nagoya_core::ports::{NewScoreToken, ScoreTokenRepository};
use nagoya_domain::{
    BeatmapId, CredentialKind, ModConfiguration, Readiness, RoomId, Ruleset, Team, TeamMode,
    Timestamp, UserId, WinCondition,
};
use nagoya_domain::{RoomKind, ScoreId};
use nagoya_multiplayer::{
    MatchStartedDetail, MultiplayerRepository, NewMatchResult, NewRoomChatMessage, NewRoomEvent,
    NewRoomScoreAttempt, RoomEventDetail, RoomEventQuery, RoomEventType,
};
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
        "TRUNCATE TABLE sessions, users, match_results, match_result_entries, room_chat_messages, notifications, multiplayer_realtime_room_events, multiplayer_playlist_item_scores, multiplayer_scores_high, score_tokens, scores RESTART IDENTITY CASCADE",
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

#[tokio::test]
async fn room_events_round_trip_paginate_and_survive_reconnect() {
    let _guard = DB_LOCK.lock().await;
    let storage = require_db!();
    let alice = create_user(&storage, "alice").await;
    let bob = create_user(&storage, "bob").await;
    let room_id = RoomId(77);
    let other_room = RoomId(88);

    let mut ids = Vec::new();
    let created = storage
        .add_room_event(&NewRoomEvent {
            room_id,
            event_type: RoomEventType::RoomCreated,
            playlist_item_id: None,
            user_id: Some(alice),
            detail: None,
            created_at: Timestamp::from_unix(1_000_000),
        })
        .await
        .unwrap();
    ids.push(created.id);
    assert_eq!(created.event_type, RoomEventType::RoomCreated);
    assert!(created.id >= 1);
    let joined = storage
        .add_room_event(&NewRoomEvent {
            room_id,
            event_type: RoomEventType::PlayerJoined,
            playlist_item_id: None,
            user_id: Some(bob),
            detail: None,
            created_at: Timestamp::from_unix(1_000_001),
        })
        .await
        .unwrap();
    ids.push(joined.id);
    let mut slots = std::collections::BTreeMap::new();
    slots.insert(alice, 0u8);
    slots.insert(bob, 1u8);
    let mut teams = std::collections::BTreeMap::new();
    teams.insert(alice, "red".to_owned());
    teams.insert(bob, "blue".to_owned());
    let started = storage
        .add_room_event(&NewRoomEvent {
            room_id,
            event_type: RoomEventType::GameStarted,
            playlist_item_id: Some(9100),
            user_id: None,
            detail: Some(RoomEventDetail::MatchStarted(MatchStartedDetail {
                room_type: "team_versus".to_owned(),
                slots: Some(slots.clone()),
                teams: Some(teams.clone()),
            })),
            created_at: Timestamp::from_unix(1_000_002),
        })
        .await
        .unwrap();
    ids.push(started.id);
    assert_eq!(
        started.detail,
        Some(RoomEventDetail::MatchStarted(MatchStartedDetail {
            room_type: "team_versus".to_owned(),
            slots: Some(slots),
            teams: Some(teams),
        }))
    );
    let aborted = storage
        .add_room_event(&NewRoomEvent {
            room_id,
            event_type: RoomEventType::GameAborted,
            playlist_item_id: Some(9100),
            user_id: None,
            detail: None,
            created_at: Timestamp::from_unix(1_000_003),
        })
        .await
        .unwrap();
    ids.push(aborted.id);
    // Another room's events do not leak into this room's queries.
    storage
        .add_room_event(&NewRoomEvent {
            room_id: other_room,
            event_type: RoomEventType::RoomCreated,
            playlist_item_id: None,
            user_id: Some(alice),
            detail: None,
            created_at: Timestamp::from_unix(1_000_004),
        })
        .await
        .unwrap();
    assert!(ids.windows(2).all(|w| w[0] < w[1]));

    let all = storage
        .room_events(
            room_id,
            &RoomEventQuery {
                limit: 100,
                after: None,
                before: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(all.iter().map(|e| e.id).collect::<Vec<_>>(), ids);
    assert_eq!(
        all.iter().map(|e| e.event_type).collect::<Vec<_>>(),
        vec![
            RoomEventType::RoomCreated,
            RoomEventType::PlayerJoined,
            RoomEventType::GameStarted,
            RoomEventType::GameAborted
        ]
    );
    assert_eq!(
        storage.room_event_bounds(room_id).await.unwrap(),
        (ids[0], *ids.last().unwrap())
    );
    assert_eq!(
        storage.room_event_bounds(RoomId(999)).await.unwrap(),
        (0, 0)
    );

    // after takes precedence over before, ascending.
    let after = storage
        .room_events(
            room_id,
            &RoomEventQuery {
                limit: 10,
                after: Some(ids[1]),
                before: Some(ids[0]),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        after.iter().map(|e| e.id).collect::<Vec<_>>(),
        ids[2..].to_vec()
    );
    // before + limit selects the last N before the cursor, reversed
    // into ascending order.
    let before = storage
        .room_events(
            room_id,
            &RoomEventQuery {
                limit: 2,
                after: None,
                before: Some(ids[3]),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        before.iter().map(|e| e.id).collect::<Vec<_>>(),
        vec![ids[1], ids[2]]
    );
    let detail_event = storage
        .room_playlist_game_started_event(room_id, 9100)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(detail_event.id, started.id);
    assert!(detail_event.detail.is_some());

    // Persistence across a new connection ("server restart").
    let url = std::env::var("NAGOYA_TEST_DATABASE_URL").unwrap();
    let reopened = PostgresStorage::connect(&url).await.unwrap();
    let persisted = reopened
        .room_events(
            room_id,
            &RoomEventQuery {
                limit: 100,
                after: None,
                before: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(persisted, all);
}

#[tokio::test]
async fn room_score_attempts_links_and_high_scores_round_trip() {
    let _guard = DB_LOCK.lock().await;
    let storage = require_db!();
    let alice = create_user(&storage, "alice").await;
    let bob = create_user(&storage, "bob").await;
    let room_id = RoomId(314);
    let created_at = Timestamp::from_unix(2_000_000);

    // Seed the core score token row (migration 0009) that migration
    // 0015 links to the room playlist item.
    let token = storage
        .create_token(&NewScoreToken {
            user_id: alice,
            beatmap_id: BeatmapId::new(75).unwrap(),
            ruleset: Ruleset::Osu,
            created_at,
            expires_at: Timestamp::from_unix(2_003_600),
        })
        .await
        .unwrap();
    let attempt = NewRoomScoreAttempt {
        token_id: token.id,
        room_id,
        playlist_item_id: 9100,
        user_id: alice,
        beatmap_id: BeatmapId::new(75).unwrap(),
        ruleset: Ruleset::Osu,
        room_kind: RoomKind::Playlist,
        created_at,
    };
    assert!(storage
        .create_room_score_attempt(&attempt, Some(1), Some(5))
        .await
        .unwrap());
    let pending = storage
        .find_room_score_link(token.id)
        .await
        .unwrap()
        .unwrap();
    assert!(pending.score_id.is_none());
    let highs = storage.room_high_scores(room_id).await.unwrap();
    assert_eq!(highs.len(), 1);
    assert_eq!(highs[0].attempts, 1);

    // Item attempt limit (1) rejects a second attempt before writing
    // a second link/row.
    let second_token = storage
        .create_token(&NewScoreToken {
            user_id: bob,
            beatmap_id: BeatmapId::new(75).unwrap(),
            ruleset: Ruleset::Osu,
            created_at,
            expires_at: Timestamp::from_unix(2_003_600),
        })
        .await
        .unwrap();
    let bob_attempt = NewRoomScoreAttempt {
        token_id: second_token.id,
        playlist_item_id: 9100,
        user_id: bob,
        ..attempt.clone()
    };
    assert!(storage
        .create_room_score_attempt(&bob_attempt, Some(1), Some(5))
        .await
        .unwrap());
    let third_token = storage
        .create_token(&NewScoreToken {
            user_id: bob,
            beatmap_id: BeatmapId::new(75).unwrap(),
            ruleset: Ruleset::Osu,
            created_at,
            expires_at: Timestamp::from_unix(2_003_600),
        })
        .await
        .unwrap();
    let over_limit = NewRoomScoreAttempt {
        token_id: third_token.id,
        ..bob_attempt
    };
    assert!(!storage
        .create_room_score_attempt(&over_limit, Some(1), Some(5))
        .await
        .unwrap());

    // Seed a stored score row and complete Alice's link; the high score
    // is updated and repeated completion is idempotent.
    let score_id: i64 = sqlx::query_scalar(
        "INSERT INTO scores
             (user_id, beatmap_id, submission_key, ruleset, mods_repr, category,
              client_kind, client_version, n300, n100, n50, n_geki, n_katu, n_miss,
              grade, passed, perfect, total_score, max_combo, client_accuracy,
              accuracy_percent, accuracy_source, competitive, unranked_reason,
              pp, algorithm_version, inputs_digest, replay_format, replay_key,
              replay_md5, submitted_at)
         VALUES ($1, 75, $2, 'osu', 'lazer:', 'vanilla', 'lazer', 'test',
                 45, 0, 0, 0, 0, 5, 'A', true, false, 900000, 40, 0.9,
                 90, 'verified', true, NULL, NULL, NULL, NULL, NULL, NULL, NULL, $3)
         RETURNING id",
    )
    .bind(alice.get())
    .bind(format!("room-token-{}", token.id))
    .bind(2_000_100i64)
    .fetch_one(storage.pool())
    .await
    .unwrap();
    let score_id = ScoreId(score_id as u64);
    let completed = storage
        .complete_room_score_link(
            token.id,
            score_id,
            true,
            0.9,
            900_000,
            Timestamp::from_unix(2_000_200),
        )
        .await
        .unwrap();
    assert_eq!(completed.score_id, Some(score_id));
    assert_eq!(completed.passed, Some(true));
    let repeated = storage
        .complete_room_score_link(
            token.id,
            score_id,
            false,
            0.1,
            1,
            Timestamp::from_unix(2_000_300),
        )
        .await
        .unwrap();
    assert_eq!(repeated, completed, "completion is idempotent");
    let highs = storage.room_high_scores(room_id).await.unwrap();
    let alice_high = highs.iter().find(|row| row.user_id == alice).unwrap();
    assert_eq!(alice_high.score_id, Some(score_id));
    assert_eq!(alice_high.total_score, 900_000);
    let links = storage.room_score_links(room_id).await.unwrap();
    assert_eq!(links.len(), 2);
}

#[tokio::test]
async fn concurrent_room_score_attempts_respect_item_and_room_limits() {
    let _guard = DB_LOCK.lock().await;
    let storage = require_db!();
    let alice = create_user(&storage, "alice").await;
    let created_at = Timestamp::from_unix(2_100_000);
    let beatmap_id = BeatmapId::new(75).unwrap();

    let make_token = |storage: &PostgresStorage| {
        let accounts_storage = storage.clone();
        async move {
            accounts_storage
                .create_token(&NewScoreToken {
                    user_id: alice,
                    beatmap_id,
                    ruleset: Ruleset::Osu,
                    created_at,
                    expires_at: Timestamp::from_unix(2_103_600),
                })
                .await
                .unwrap()
        }
    };

    // Per-item limit: concurrent attempts on the same item with
    // max_attempts=1 must admit exactly one.
    let item_room = RoomId(501);
    let mut tokens = Vec::new();
    for _ in 0..4 {
        tokens.push(make_token(&storage).await);
    }
    let mut handles = Vec::new();
    for token in tokens {
        let storage = storage.clone();
        handles.push(tokio::spawn(async move {
            storage
                .create_room_score_attempt(
                    &NewRoomScoreAttempt {
                        token_id: token.id,
                        room_id: item_room,
                        playlist_item_id: 9100,
                        user_id: alice,
                        beatmap_id,
                        ruleset: Ruleset::Osu,
                        room_kind: RoomKind::Playlist,
                        created_at,
                    },
                    Some(1),
                    Some(10),
                )
                .await
                .unwrap()
        }));
    }
    let mut admitted = 0;
    for handle in handles {
        if handle.await.unwrap() {
            admitted += 1;
        }
    }
    assert_eq!(admitted, 1, "exactly one concurrent item attempt wins");
    let highs = storage.room_high_scores(item_room).await.unwrap();
    assert_eq!(highs.len(), 1);
    assert_eq!(highs[0].attempts, 1);
    assert_eq!(storage.room_score_links(item_room).await.unwrap().len(), 1);

    // Room-wide limit across different items: concurrent attempts with
    // room max_attempts=2 must admit exactly two total.
    let room_wide = RoomId(502);
    let mut tokens = Vec::new();
    for _ in 0..4 {
        tokens.push(make_token(&storage).await);
    }
    let mut handles = Vec::new();
    for (index, token) in tokens.into_iter().enumerate() {
        let storage = storage.clone();
        handles.push(tokio::spawn(async move {
            storage
                .create_room_score_attempt(
                    &NewRoomScoreAttempt {
                        token_id: token.id,
                        room_id: room_wide,
                        playlist_item_id: 9200 + index as u64,
                        user_id: alice,
                        beatmap_id,
                        ruleset: Ruleset::Osu,
                        room_kind: RoomKind::Playlist,
                        created_at,
                    },
                    Some(10),
                    Some(2),
                )
                .await
                .unwrap()
        }));
    }
    let mut admitted = 0;
    for handle in handles {
        if handle.await.unwrap() {
            admitted += 1;
        }
    }
    assert_eq!(
        admitted, 2,
        "room-wide attempt limit is enforced atomically"
    );
    let total_attempts: u32 = storage
        .room_high_scores(room_wide)
        .await
        .unwrap()
        .iter()
        .map(|row| row.attempts)
        .sum();
    assert_eq!(total_attempts, 2);
    assert_eq!(storage.room_score_links(room_wide).await.unwrap().len(), 2);
}

#[tokio::test]
async fn concurrent_room_score_completions_are_idempotent() {
    let _guard = DB_LOCK.lock().await;
    let storage = require_db!();
    let alice = create_user(&storage, "alice").await;
    let room_id = RoomId(503);
    let beatmap_id = BeatmapId::new(75).unwrap();
    let token = storage
        .create_token(&NewScoreToken {
            user_id: alice,
            beatmap_id,
            ruleset: Ruleset::Osu,
            created_at: Timestamp::from_unix(2_200_000),
            expires_at: Timestamp::from_unix(2_203_600),
        })
        .await
        .unwrap();
    assert!(storage
        .create_room_score_attempt(
            &NewRoomScoreAttempt {
                token_id: token.id,
                room_id,
                playlist_item_id: 9300,
                user_id: alice,
                beatmap_id,
                ruleset: Ruleset::Osu,
                room_kind: RoomKind::Playlist,
                created_at: Timestamp::from_unix(2_200_000),
            },
            None,
            None,
        )
        .await
        .unwrap());
    let score_id: i64 = sqlx::query_scalar(
        "INSERT INTO scores
             (user_id, beatmap_id, submission_key, ruleset, mods_repr, category,
              client_kind, client_version, n300, n100, n50, n_geki, n_katu, n_miss,
              grade, passed, perfect, total_score, max_combo, client_accuracy,
              accuracy_percent, accuracy_source, competitive, unranked_reason,
              pp, algorithm_version, inputs_digest, replay_format, replay_key,
              replay_md5, submitted_at)
         VALUES ($1, 75, $2, 'osu', 'lazer:', 'vanilla', 'lazer', 'test',
                 45, 0, 0, 0, 0, 5, 'A', true, false, 900000, 40, 0.9,
                 90, 'verified', true, NULL, NULL, NULL, NULL, NULL, NULL, NULL, $3)
         RETURNING id",
    )
    .bind(alice.get())
    .bind(format!("room-token-{}", token.id))
    .bind(2_200_100i64)
    .fetch_one(storage.pool())
    .await
    .unwrap();
    let score_id = ScoreId(score_id as u64);

    let mut handles = Vec::new();
    for _ in 0..4 {
        let storage = storage.clone();
        handles.push(tokio::spawn(async move {
            storage
                .complete_room_score_link(
                    token.id,
                    score_id,
                    true,
                    0.9,
                    900_000,
                    Timestamp::from_unix(2_200_200),
                )
                .await
                .unwrap()
        }));
    }
    let mut results = Vec::new();
    for handle in handles {
        results.push(handle.await.unwrap());
    }
    for link in &results {
        assert_eq!(link.score_id, Some(score_id));
        assert_eq!(link.passed, Some(true));
    }
    assert_eq!(storage.room_score_links(room_id).await.unwrap().len(), 1);
    let highs = storage.room_high_scores(room_id).await.unwrap();
    assert_eq!(highs.len(), 1);
    assert_eq!(highs[0].score_id, Some(score_id));
    assert_eq!(highs[0].attempts, 1);
}

fn database_url_with_name(url: &str, database: &str) -> String {
    let (before_query, query) = match url.split_once('?') {
        Some((base, query)) => (base, Some(query)),
        None => (url, None),
    };
    let prefix = before_query
        .rsplit_once('/')
        .map(|(prefix, _)| prefix)
        .expect("database URL must include a database path");
    match query {
        Some(query) => format!("{prefix}/{database}?{query}"),
        None => format!("{prefix}/{database}"),
    }
}

#[tokio::test]
async fn migrations_upgrade_from_0014_through_latest_preserve_data() {
    let _guard = DB_LOCK.lock().await;
    let Some(base_url) = std::env::var("NAGOYA_TEST_DATABASE_URL").ok() else {
        eprintln!("skipping: NAGOYA_TEST_DATABASE_URL is not set (see docs/development.md)");
        return;
    };
    let db_name = format!(
        "nagoya_upgrade_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let temp_dir = std::env::temp_dir().join(&db_name);
    let admin_url = database_url_with_name(&base_url, "postgres");
    let upgrade_url = database_url_with_name(&base_url, &db_name);
    let admin = sqlx::PgPool::connect(&admin_url)
        .await
        .expect("connect admin database");
    sqlx::query(&format!("CREATE DATABASE {db_name}"))
        .execute(&admin)
        .await
        .expect("create disposable upgrade database");

    let outcome: Result<(), String> = async {
        // Copy migrations 0001..0014 into a temporary directory and run
        // them via SQLx so the migration history/checksums match a real
        // v0.6-era database.
        std::fs::create_dir_all(&temp_dir).map_err(|e| e.to_string())?;
        let migrations_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../migrations");
        // The expected post-upgrade version set is derived from the
        // migrations directory itself so this test cannot go stale when
        // a new migration is added (v0.9.1: it hardcoded 1..=17 and
        // broke when 0018 landed).
        let mut expected_versions: Vec<i64> = Vec::new();
        for entry in std::fs::read_dir(&migrations_dir).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let version: u64 = name
                .split('_')
                .next()
                .and_then(|v| v.parse().ok())
                .ok_or_else(|| format!("unexpected migration name {name}"))?;
            if name.ends_with(".sql") {
                expected_versions.push(version as i64);
                if version <= 14 {
                    std::fs::copy(entry.path(), temp_dir.join(name.as_ref()))
                        .map_err(|e| e.to_string())?;
                }
            }
        }
        expected_versions.sort_unstable();
        let pool = sqlx::PgPool::connect(&upgrade_url)
            .await
            .map_err(|e| e.to_string())?;
        let migrator = sqlx::migrate::Migrator::new(temp_dir.as_path())
            .await
            .map_err(|e| e.to_string())?;
        migrator.run(&pool).await.map_err(|e| e.to_string())?;
        let applied: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM _sqlx_migrations")
            .fetch_one(&pool)
            .await
            .map_err(|e| e.to_string())?;
        if applied != 14 {
            return Err(format!("expected 14 migrations at 0014, got {applied}"));
        }
        // Seed legacy rows that must survive the additive upgrade.
        sqlx::query(
            "INSERT INTO users
                 (id, username, username_lower, credential_kind, credential_hash, created_at)
             VALUES (3, 'legacy', 'legacy', 'stable_md5_hex', 'hash', 1)",
        )
        .execute(&pool)
        .await
        .map_err(|e| e.to_string())?;
        sqlx::query(
            "INSERT INTO notifications
                 (user_id, name, object_type, object_id, details, is_read, created_at, idempotency_key)
             VALUES (3, 'legacy_note', 'channel', 7, '{}', FALSE, 2, 'legacy-key')",
        )
        .execute(&pool)
        .await
        .map_err(|e| e.to_string())?;
        pool.close().await;

        // Upgrading through the current adapter applies every migration
        // after 0014 without re-running or invalidating the earlier
        // migrations.
        let storage = PostgresStorage::connect(&upgrade_url)
            .await
            .map_err(|e| e.to_string())?;
        let versions: Vec<i64> =
            sqlx::query_scalar("SELECT version FROM _sqlx_migrations ORDER BY version")
                .fetch_all(storage.pool())
                .await
                .map_err(|e| e.to_string())?;
        if versions != expected_versions {
            return Err(format!("unexpected migration versions {versions:?}"));
        }
        let legacy_user: String =
            sqlx::query_scalar("SELECT username FROM users WHERE id = 3")
                .fetch_one(storage.pool())
                .await
                .map_err(|e| e.to_string())?;
        if legacy_user != "legacy" {
            return Err(format!("legacy user lost: {legacy_user}"));
        }
        let legacy_note: String = sqlx::query_scalar(
            "SELECT idempotency_key FROM notifications WHERE name = 'legacy_note'",
        )
        .fetch_one(storage.pool())
        .await
        .map_err(|e| e.to_string())?;
        if legacy_note != "legacy-key" {
            return Err(format!("legacy notification changed: {legacy_note}"));
        }
        // v0.9.0 migration 0018: the country column exists after the
        // upgrade and legacy rows keep NULL (no country information).
        let country_column: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM information_schema.columns
             WHERE table_name = 'users' AND column_name = 'country_code'",
        )
        .fetch_one(storage.pool())
        .await
        .map_err(|e| e.to_string())?;
        if country_column != 1 {
            return Err("migration 0018 did not add users.country_code".to_owned());
        }
        let legacy_country: Option<String> =
            sqlx::query_scalar("SELECT country_code FROM users WHERE id = 3")
                .fetch_one(storage.pool())
                .await
                .map_err(|e| e.to_string())?;
        if legacy_country.is_some() {
            return Err(format!(
                "legacy user gained a country code: {legacy_country:?}"
            ));
        }
        // New tables from 0015/0016 are usable immediately.
        let event = storage
            .add_room_event(&NewRoomEvent {
                room_id: RoomId(1),
                event_type: RoomEventType::RoomCreated,
                playlist_item_id: None,
                user_id: Some(UserId::new(3).unwrap()),
                detail: None,
                created_at: Timestamp::from_unix(3),
            })
            .await
            .map_err(|e| e.to_string())?;
        if event.id != 1 {
            return Err(format!("unexpected event id {}", event.id));
        }
        let attempts: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM multiplayer_scores_high")
                .fetch_one(storage.pool())
                .await
                .map_err(|e| e.to_string())?;
        if attempts != 0 {
            return Err(format!("unexpected high score rows {attempts}"));
        }
        Ok(())
    }
    .await;

    let _ = sqlx::query(&format!("DROP DATABASE IF EXISTS {db_name} WITH (FORCE)"))
        .execute(&admin)
        .await;
    admin.close().await;
    let _ = std::fs::remove_dir_all(&temp_dir);
    if let Err(message) = outcome {
        panic!("upgrade verification failed: {message}");
    }
}

#[tokio::test]
async fn concurrent_notification_creation_is_idempotent() {
    let _guard = DB_LOCK.lock().await;
    let storage = require_db!();
    let alice = create_user(&storage, "alice").await;
    let mut handles = Vec::new();
    for i in 0..4 {
        let storage = storage.clone();
        handles.push(tokio::spawn(async move {
            storage
                .add_notification(&NewNotification {
                    user_id: alice,
                    name: "channel_message".to_owned(),
                    object_type: Some("channel".to_owned()),
                    object_id: Some(9),
                    source_user_id: None,
                    details: "{}".to_owned(),
                    idempotency_key: Some("concurrent-note".to_owned()),
                    created_at: Timestamp::from_unix(1_000_000 + i),
                })
                .await
                .unwrap()
        }));
    }
    let mut ids = Vec::new();
    for handle in handles {
        ids.push(handle.await.unwrap().id);
    }
    assert!(ids.windows(2).all(|w| w[0] == w[1]));
    assert_eq!(
        storage
            .list_notifications(alice, 10, false)
            .await
            .unwrap()
            .len(),
        1
    );
}
