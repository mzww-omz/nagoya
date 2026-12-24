//! PostgreSQL adapter integration tests for the social port.
//!
//! Run only when `NAGOYA_TEST_DATABASE_URL` points at a disposable
//! PostgreSQL database (see `docs/development.md`); otherwise they skip
//! with a clear message. The database is truncated between tests, so
//! tests must not run concurrently (DB_LOCK).
//!
//! ```sh
//! NAGOYA_TEST_DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55432/nagoya_test \
//!   cargo test -p nagoya-storage --features postgres --test social_postgres
//! ```

#![cfg(feature = "postgres")]

use std::sync::Arc;

use nagoya_core::UserRepository;
use nagoya_domain::{ClientPrivileges, CredentialKind, SessionState, Timestamp, UserId};
use nagoya_social::{
    ChannelId, ChannelKind, MessageId, ModerationActionKind, NewChannel, NewMessage,
    NewModerationAction, NewReport, ReportStatus, Silence, SocialRepository,
};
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
    sqlx::query("TRUNCATE TABLE sessions, users, channels RESTART IDENTITY CASCADE")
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

#[tokio::test]
async fn postgres_social_graph_round_trip() {
    let _guard = DB_LOCK.lock().await;
    let storage = require_db!();
    let alice = create_user(&storage, "alice").await;
    let bob = create_user(&storage, "bob").await;

    // Friends.
    assert!(storage
        .add_friend(alice, bob, Timestamp::now())
        .await
        .unwrap());
    assert!(!storage
        .add_friend(alice, bob, Timestamp::now())
        .await
        .unwrap());
    assert!(storage.is_friend(alice, bob).await.unwrap());
    assert!(!storage.is_friend(bob, alice).await.unwrap());
    assert_eq!(storage.list_friends(alice).await.unwrap(), vec![bob]);
    assert!(storage.remove_friend(alice, bob).await.unwrap());
    assert!(!storage.remove_friend(alice, bob).await.unwrap());

    // Blocks and mutes.
    assert!(storage
        .add_block(alice, bob, Timestamp::now())
        .await
        .unwrap());
    assert!(storage.is_blocked(alice, bob).await.unwrap());
    assert!(!storage.is_blocked(bob, alice).await.unwrap());
    assert_eq!(storage.list_blocks(alice).await.unwrap(), vec![bob]);
    assert!(storage.remove_block(alice, bob).await.unwrap());

    assert!(storage
        .add_mute(alice, bob, Timestamp::now())
        .await
        .unwrap());
    assert!(storage.is_muted(alice, bob).await.unwrap());
    assert_eq!(storage.list_mutes(alice).await.unwrap(), vec![bob]);
    assert!(storage.remove_mute(alice, bob).await.unwrap());
}

#[tokio::test]
async fn postgres_channels_membership_and_messages() {
    let _guard = DB_LOCK.lock().await;
    let storage = require_db!();
    let alice = create_user(&storage, "alice").await;
    let bob = create_user(&storage, "bob").await;

    // Channel creation + lookup by name and ID; duplicate name rejected.
    let channel = storage
        .create_channel(&NewChannel {
            name: "#osu".to_owned(),
            topic: "The default channel.".to_owned(),
            kind: ChannelKind::Public,
            moderated: false,
            history_enabled: true,
            created_at: Timestamp::now(),
        })
        .await
        .unwrap();
    assert_eq!(channel.name, "#osu");
    assert_eq!(
        storage
            .find_channel_by_name("#osu")
            .await
            .unwrap()
            .unwrap()
            .id,
        channel.id
    );
    assert_eq!(
        storage
            .find_channel_by_id(channel.id)
            .await
            .unwrap()
            .unwrap()
            .id,
        channel.id
    );
    assert!(storage
        .create_channel(&NewChannel {
            name: "#osu".to_owned(),
            topic: String::new(),
            kind: ChannelKind::Public,
            moderated: false,
            history_enabled: true,
            created_at: Timestamp::now(),
        })
        .await
        .is_err());
    assert_eq!(storage.list_public_channels().await.unwrap().len(), 1);

    // PM channel lookup by participant pair.
    let pm = storage
        .create_channel(&NewChannel {
            name: nagoya_social::SocialChannel::pm_name(alice, bob),
            topic: String::new(),
            kind: ChannelKind::Pm,
            moderated: false,
            history_enabled: true,
            created_at: Timestamp::now(),
        })
        .await
        .unwrap();
    assert_eq!(
        storage
            .find_pm_channel(alice, bob)
            .await
            .unwrap()
            .unwrap()
            .id,
        pm.id
    );
    assert_eq!(
        storage
            .find_pm_channel(bob, alice)
            .await
            .unwrap()
            .unwrap()
            .id,
        pm.id
    );

    // Membership.
    assert!(storage
        .add_member(channel.id, alice, Timestamp::now())
        .await
        .unwrap());
    assert!(!storage
        .add_member(channel.id, alice, Timestamp::now())
        .await
        .unwrap());
    assert!(storage.is_member(channel.id, alice).await.unwrap());
    assert_eq!(storage.member_count(channel.id).await.unwrap(), 1);
    storage
        .add_member(channel.id, bob, Timestamp::now())
        .await
        .unwrap();
    assert_eq!(storage.list_members(channel.id).await.unwrap().len(), 2);
    assert_eq!(
        storage.list_memberships(alice).await.unwrap(),
        vec![channel.id]
    );
    let membership = storage
        .find_membership(channel.id, alice)
        .await
        .unwrap()
        .unwrap();
    assert!(membership.can_write);
    assert!(storage
        .set_member_write(channel.id, alice, false)
        .await
        .unwrap());
    assert!(
        !storage
            .find_membership(channel.id, alice)
            .await
            .unwrap()
            .unwrap()
            .can_write
    );
    assert!(storage.remove_member(channel.id, bob).await.unwrap());
    assert_eq!(storage.member_count(channel.id).await.unwrap(), 1);

    // Messages: insert, UUID dedup (unique violation mapping), history
    // pagination, retention pruning.
    let first = storage
        .add_message(&NewMessage {
            channel_id: channel.id,
            sender_id: alice,
            content: "hello".to_owned(),
            is_action: false,
            client_uuid: Some("uuid-1".to_owned()),
            sent_at: Timestamp::now(),
        })
        .await
        .unwrap();
    assert!(matches!(
        storage
            .add_message(&NewMessage {
                channel_id: channel.id,
                sender_id: alice,
                content: "hello".to_owned(),
                is_action: false,
                client_uuid: Some("uuid-1".to_owned()),
                sent_at: Timestamp::now(),
            })
            .await,
        Err(nagoya_core::StorageError::DuplicateMessage)
    ));
    assert_eq!(
        storage
            .find_message_by_uuid(channel.id, alice, "uuid-1")
            .await
            .unwrap()
            .unwrap()
            .id,
        first.id
    );

    let mut ids = vec![first.id];
    for i in 0..9 {
        let message = storage
            .add_message(&NewMessage {
                channel_id: channel.id,
                sender_id: alice,
                content: format!("msg {i}"),
                is_action: false,
                client_uuid: None,
                sent_at: Timestamp::now(),
            })
            .await
            .unwrap();
        ids.push(message.id);
    }

    // History: newest-first limited, then ascending.
    let page = storage
        .channel_messages(channel.id, 3, None, None)
        .await
        .unwrap();
    assert_eq!(page.len(), 3);
    assert_eq!(page.last().unwrap().id, *ids.last().unwrap());
    // since / until pagination.
    let after = storage
        .channel_messages(channel.id, 50, Some(ids[2]), None)
        .await
        .unwrap();
    assert_eq!(after.len(), 7);
    assert_eq!(after[0].id, ids[3]);
    let before = storage
        .channel_messages(channel.id, 50, None, Some(ids[2]))
        .await
        .unwrap();
    assert_eq!(before.len(), 2);

    // Retention: keep the newest 5.
    let pruned = storage.prune_channel_messages(channel.id, 5).await.unwrap();
    assert_eq!(pruned, 5);
    let remaining = storage
        .channel_messages(channel.id, 50, None, None)
        .await
        .unwrap();
    assert_eq!(remaining.len(), 5);
    assert_eq!(remaining.last().unwrap().id, *ids.last().unwrap());
    // Pruned messages are gone, including their UUID index entries.
    assert!(storage
        .find_message_by_uuid(channel.id, alice, "uuid-1")
        .await
        .unwrap()
        .is_none());
    let _ = MessageId(0);
    let _ = ChannelId(0);
}

#[tokio::test]
async fn postgres_reports_and_moderation_audit() {
    let _guard = DB_LOCK.lock().await;
    let storage = require_db!();
    let alice = create_user(&storage, "alice").await;
    let bob = create_user(&storage, "bob").await;
    let moderator = create_user(&storage, "moderator").await;

    // Reports: file, list, resolve; already-resolved cannot be re-resolved.
    let report = storage
        .add_report(&NewReport {
            reporter_id: alice,
            target_id: bob,
            reason: "spam".to_owned(),
            message_id: None,
            created_at: Timestamp::now(),
        })
        .await
        .unwrap();
    assert_eq!(report.status, ReportStatus::Open);
    assert_eq!(
        storage
            .list_reports(Some(ReportStatus::Open), 10)
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(storage
        .resolve_report(
            report.id,
            ReportStatus::Resolved,
            moderator,
            "warned",
            Timestamp::now(),
        )
        .await
        .unwrap());
    assert!(!storage
        .resolve_report(
            report.id,
            ReportStatus::Dismissed,
            moderator,
            "again",
            Timestamp::now(),
        )
        .await
        .unwrap());
    let resolved = storage.find_report(report.id).await.unwrap().unwrap();
    assert_eq!(resolved.status, ReportStatus::Resolved);
    assert_eq!(resolved.resolved_by, Some(moderator));
    assert_eq!(
        storage
            .list_reports(Some(ReportStatus::Open), 10)
            .await
            .unwrap()
            .len(),
        0
    );

    // Moderation audit log.
    let action = storage
        .add_moderation_action(&NewModerationAction {
            moderator_id: moderator,
            target_id: bob,
            kind: ModerationActionKind::Silence,
            reason: "abuse".to_owned(),
            channel_id: None,
            created_at: Timestamp::now(),
            expires_at: Some(Timestamp::now().add_seconds(300)),
        })
        .await
        .unwrap();
    assert_eq!(action.kind, ModerationActionKind::Silence);
    let actions = storage
        .list_moderation_actions(Some(bob), 10)
        .await
        .unwrap();
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0].id, action.id);

    // Silences: set, read, replace, clear.
    storage
        .set_silence(&Silence {
            user_id: bob,
            expires_at: Timestamp::now().add_seconds(300),
            reason: "abuse".to_owned(),
            moderated_by: moderator,
            created_at: Timestamp::now(),
        })
        .await
        .unwrap();
    let silence = storage.get_silence(bob).await.unwrap().unwrap();
    assert!(silence.is_active(Timestamp::now()));
    // Replace (upsert).
    storage
        .set_silence(&Silence {
            user_id: bob,
            expires_at: Timestamp::now().add_seconds(600),
            reason: "longer".to_owned(),
            moderated_by: moderator,
            created_at: Timestamp::now(),
        })
        .await
        .unwrap();
    assert_eq!(
        storage.get_silence(bob).await.unwrap().unwrap().reason,
        "longer"
    );
    assert!(storage.clear_silence(bob).await.unwrap());
    assert!(!storage.clear_silence(bob).await.unwrap());
    assert!(storage.get_silence(bob).await.unwrap().is_none());
}

#[tokio::test]
async fn postgres_account_flags_and_session_revocation() {
    let _guard = DB_LOCK.lock().await;
    let storage = require_db!();
    let alice = create_user(&storage, "alice").await;

    // Restricted flag.
    assert!(storage.set_user_restricted(alice, true).await.unwrap());
    let stored = storage.find_user_by_id(alice).await.unwrap().unwrap();
    assert!(stored.user.restricted);
    assert!(storage.set_user_restricted(alice, false).await.unwrap());
    assert!(
        !storage
            .find_user_by_id(alice)
            .await
            .unwrap()
            .unwrap()
            .user
            .restricted
    );
    // Unknown user returns false, not an error.
    assert!(!storage
        .set_user_restricted(UserId::new(999).unwrap(), true)
        .await
        .unwrap());

    // Privileges (moderator grant).
    let mut privileges = ClientPrivileges::player();
    privileges.0 |= ClientPrivileges::MODERATOR;
    assert!(storage
        .set_user_privileges(alice, privileges)
        .await
        .unwrap());
    assert!(storage
        .find_user_by_id(alice)
        .await
        .unwrap()
        .unwrap()
        .user
        .privileges
        .contains(ClientPrivileges::MODERATOR));

    // Session revocation: only active sessions of the target user.
    let sessions = nagoya_core::SessionService::new(
        Arc::new(storage.clone()),
        std::time::Duration::from_secs(3600),
    );
    let bob = create_user(&storage, "bob").await;
    let (alice_session, _token) = sessions
        .login(
            alice,
            nagoya_domain::ClientKind::Stable {
                version: "b2024".to_owned(),
            },
        )
        .await
        .unwrap();
    let (bob_session, _token2) = sessions
        .login(
            bob,
            nagoya_domain::ClientKind::Stable {
                version: "b2024".to_owned(),
            },
        )
        .await
        .unwrap();
    let revoked = storage.revoke_user_sessions(alice).await.unwrap();
    assert_eq!(revoked, 1);
    let alice_row = sqlx::query("SELECT state FROM sessions WHERE id = $1")
        .bind(alice_session.id.0 as i64)
        .fetch_one(storage.pool())
        .await
        .unwrap();
    use sqlx::Row;
    assert_eq!(alice_row.get::<String, _>("state"), "revoked");
    let bob_row = sqlx::query("SELECT state FROM sessions WHERE id = $1")
        .bind(bob_session.id.0 as i64)
        .fetch_one(storage.pool())
        .await
        .unwrap();
    assert_eq!(bob_row.get::<String, _>("state"), "active");
    let _ = SessionState::Active;
}

#[tokio::test]
async fn postgres_channel_read_state_round_trip() {
    let _guard = DB_LOCK.lock().await;
    let storage = require_db!();
    let repo = &storage as &dyn SocialRepository;
    let alice = create_user(&storage, "alice").await;
    let bob = create_user(&storage, "bob").await;

    let channel = repo
        .create_channel(&NewChannel {
            name: "#readstate".to_owned(),
            topic: String::new(),
            kind: ChannelKind::Public,
            moderated: false,
            history_enabled: true,
            created_at: Timestamp::now(),
        })
        .await
        .unwrap();
    repo.add_member(channel.id, alice, Timestamp::now())
        .await
        .unwrap();

    // No marker initially.
    let membership = repo
        .find_membership(channel.id, alice)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(membership.last_read_message_id, None);

    // Mark read: persisted and monotonic.
    assert!(repo
        .set_last_read(channel.id, alice, MessageId(10))
        .await
        .unwrap());
    let membership = repo
        .find_membership(channel.id, alice)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(membership.last_read_message_id, Some(MessageId(10)));

    // Older marker never moves it backwards (GREATEST semantics).
    repo.set_last_read(channel.id, alice, MessageId(5))
        .await
        .unwrap();
    let membership = repo
        .find_membership(channel.id, alice)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(membership.last_read_message_id, Some(MessageId(10)));

    // Newer marker advances it.
    repo.set_last_read(channel.id, alice, MessageId(20))
        .await
        .unwrap();
    let membership = repo
        .find_membership(channel.id, alice)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(membership.last_read_message_id, Some(MessageId(20)));

    // Non-member: no row updated.
    assert!(!repo
        .set_last_read(channel.id, bob, MessageId(1))
        .await
        .unwrap());
}

#[tokio::test]
async fn postgres_find_message_by_id_resolves_reported_messages() {
    let _guard = DB_LOCK.lock().await;
    let storage = require_db!();
    let alice = create_user(&storage, "alice").await;
    let bob = create_user(&storage, "bob").await;

    let channel = storage
        .create_channel(&NewChannel {
            name: "#osu".to_owned(),
            topic: String::new(),
            kind: ChannelKind::Public,
            moderated: false,
            history_enabled: true,
            created_at: Timestamp::now(),
        })
        .await
        .unwrap();
    let message = storage
        .add_message(&NewMessage {
            channel_id: channel.id,
            sender_id: alice,
            content: "reported content".to_owned(),
            is_action: false,
            client_uuid: None,
            sent_at: Timestamp::now(),
        })
        .await
        .unwrap();

    // v0.8.0: message reports resolve the author through this lookup
    // (osu-web ReportsController@store, reportable_type=message).
    let found = storage
        .find_message_by_id(message.id)
        .await
        .unwrap()
        .expect("message found by ID");
    assert_eq!(found.id, message.id);
    assert_eq!(found.sender_id, alice);
    assert_eq!(found.content, "reported content");

    assert!(storage
        .find_message_by_id(MessageId(999_999))
        .await
        .unwrap()
        .is_none());

    // A report referencing the message persists the association.
    let report = storage
        .add_report(&NewReport {
            reporter_id: bob,
            target_id: found.sender_id,
            reason: "Spam".to_owned(),
            message_id: Some(message.id),
            created_at: Timestamp::now(),
        })
        .await
        .unwrap();
    let stored = storage.find_report(report.id).await.unwrap().unwrap();
    assert_eq!(stored.message_id, Some(message.id));
    assert_eq!(stored.target_id, alice);
}
