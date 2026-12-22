//! Social service integration tests over the in-memory adapter.
//!
//! Exercises the shared social layer through the application service:
//! friends, blocks, mutes, channels, membership, messaging permissions,
//! rate limits, retention, reports and moderation — the rules both
//! gateways rely on (project requirements §6, §9, §12).
//!
//! Evidence level: integration-tested with synthetic clients at the
//! service level; gateway-level cross-client tests live in
//! `crates/nagoya-lazer-gateway/tests/social_cross_client.rs`.

use std::sync::Arc;

use nagoya_core::{AccountService, AuthRateLimit, UserRepository};
use nagoya_domain::{CredentialKind, SessionId, UserId};
use nagoya_social::{
    ChannelKind, MessageRouter, ReportStatus, SocialConfig, SocialError, SocialRepository,
    SocialService,
};
use nagoya_storage::MemoryStorage;

const MD5_OF_PASSWORD: &str = "5f4dcc3b5aa765d61d8327deb882cf99";

struct Fixture {
    storage: Arc<MemoryStorage>,
    social: Arc<SocialService>,
    router: Arc<MessageRouter>,
    alice: UserId,
    bob: UserId,
    carol: UserId,
}

impl Fixture {
    async fn new() -> Self {
        Self::with_config(SocialConfig::default()).await
    }

    async fn with_config(config: SocialConfig) -> Self {
        let storage = Arc::new(MemoryStorage::new());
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
        let carol = accounts
            .register("carol", MD5_OF_PASSWORD, CredentialKind::StableMd5Hex)
            .await
            .unwrap()
            .id;
        let router = Arc::new(MessageRouter::new());
        let social = Arc::new(SocialService::new(
            storage.clone(),
            storage.clone(),
            router.clone(),
            config,
        ));
        Self {
            storage,
            social,
            router,
            alice,
            bob,
            carol,
        }
    }

    /// Create a public channel and return its ID.
    async fn public_channel(&self, name: &str) -> nagoya_social::ChannelId {
        self.social
            .create_channel(name, "test channel", ChannelKind::Public, false, true)
            .await
            .unwrap()
            .id
    }

    async fn make_moderator(&self, user: UserId) {
        // Bootstrapping: the first moderator is granted directly through
        // the repository (the CLI does the same under the admin token).
        use nagoya_social::SocialRepository;
        let stored = self.storage.find_user_by_id(user).await.unwrap().unwrap();
        let mut privileges = stored.user.privileges;
        privileges.0 |= nagoya_domain::ClientPrivileges::MODERATOR;
        self.storage
            .set_user_privileges(user, privileges)
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn friend_add_remove_list_and_persistence() {
    let f = Fixture::new().await;
    assert!(f.social.add_friend(f.alice, f.bob).await.unwrap());
    // Idempotent: adding again returns false.
    assert!(!f.social.add_friend(f.alice, f.bob).await.unwrap());
    let friends = f.social.list_friends(f.alice).await.unwrap();
    assert_eq!(friends.len(), 1);
    assert_eq!(friends[0].username.as_str(), "bob");

    // Friendship persists in the repository (survives "reconnect":
    // a new service instance over the same storage sees it).
    let router2 = Arc::new(MessageRouter::new());
    let social2 = SocialService::new(
        f.storage.clone(),
        f.storage.clone(),
        router2,
        SocialConfig::default(),
    );
    assert!(social2.is_friend(f.alice, f.bob).await.unwrap());

    assert!(f.social.remove_friend(f.alice, f.bob).await.unwrap());
    assert!(!f.social.remove_friend(f.alice, f.bob).await.unwrap());
    assert!(f.social.list_friends(f.alice).await.unwrap().is_empty());
}

#[tokio::test]
async fn friend_rejects_self_unknown_and_blocked() {
    let f = Fixture::new().await;
    assert!(matches!(
        f.social.add_friend(f.alice, f.alice).await,
        Err(SocialError::Forbidden(_))
    ));
    assert!(matches!(
        f.social
            .add_friend(f.alice, UserId::new(999).unwrap())
            .await,
        Err(SocialError::NotFound)
    ));
    f.social.block(f.alice, f.bob).await.unwrap();
    assert!(matches!(
        f.social.add_friend(f.alice, f.bob).await,
        Err(SocialError::Forbidden(_))
    ));
    assert!(matches!(
        f.social.add_friend(f.bob, f.alice).await,
        Err(SocialError::Forbidden(_))
    ));
}

#[tokio::test]
async fn pm_requires_friendship_by_default() {
    let f = Fixture::new().await;
    // Stranger DM rejected under the privacy-preserving default.
    assert!(matches!(
        f.social
            .send_private_message(f.alice, "bob", "hi", false, None)
            .await,
        Err(SocialError::Blocked)
    ));
    // After the target friends the sender, the DM succeeds.
    f.social.add_friend(f.bob, f.alice).await.unwrap();
    let outcome = f
        .social
        .send_private_message(f.alice, "bob", "hi", false, None)
        .await
        .unwrap();
    assert_eq!(outcome.target_id, f.bob);
    assert_eq!(outcome.message.content, "hi");
}

#[tokio::test]
async fn pm_friends_only_can_be_disabled() {
    let config = SocialConfig {
        pm_friends_only: false,
        ..SocialConfig::default()
    };
    let f = Fixture::with_config(config).await;
    f.social
        .send_private_message(f.alice, "bob", "hi", false, None)
        .await
        .unwrap();
}

#[tokio::test]
async fn block_prevents_pm_and_channel_delivery() {
    let f = Fixture::new().await;
    let channel = f.public_channel("#osu").await;
    f.social.join_channel(f.alice, channel).await.unwrap();
    f.social.join_channel(f.bob, channel).await.unwrap();
    f.social.add_friend(f.bob, f.alice).await.unwrap();

    // Bob blocks Alice.
    f.social.block(f.bob, f.alice).await.unwrap();

    // PM from Alice to Bob is rejected.
    assert!(matches!(
        f.social
            .send_private_message(f.alice, "bob", "hi", false, None)
            .await,
        Err(SocialError::Blocked)
    ));

    // Channel message from Alice is not delivered to Bob (but is
    // persisted and delivered to other members).
    f.router.register_session(SessionId(1), f.alice);
    f.router.register_session(SessionId(2), f.bob);
    f.router.register_session(SessionId(3), f.carol);
    f.social.join_channel(f.carol, channel).await.unwrap();
    // Drain the channel-info updates caused by the joins; the block
    // filter applies to messages, not membership events.
    let _ = f.router.drain(SessionId(1));
    let _ = f.router.drain(SessionId(2));
    let _ = f.router.drain(SessionId(3));
    let outcome = f
        .social
        .send_channel_message(f.alice, channel, "hello", false, None)
        .await
        .unwrap();
    assert_eq!(outcome.delivery.delivered_sessions, 1); // carol only
    let (events, _) = f.router.drain(SessionId(2));
    assert!(events.is_empty());
    let (events, _) = f.router.drain(SessionId(3));
    assert_eq!(events.len(), 1);

    // Unblock restores delivery.
    f.social.unblock(f.bob, f.alice).await.unwrap();
    let outcome = f
        .social
        .send_channel_message(f.alice, channel, "again", false, None)
        .await
        .unwrap();
    assert_eq!(outcome.delivery.delivered_sessions, 2);
}

#[tokio::test]
async fn mute_filters_channel_messages_for_muter_only() {
    let f = Fixture::new().await;
    let channel = f.public_channel("#osu").await;
    f.social.join_channel(f.alice, channel).await.unwrap();
    f.social.join_channel(f.bob, channel).await.unwrap();
    f.social.join_channel(f.carol, channel).await.unwrap();
    f.router.register_session(SessionId(1), f.alice);
    f.router.register_session(SessionId(2), f.bob);
    f.router.register_session(SessionId(3), f.carol);

    // Bob mutes Alice.
    f.social.mute(f.bob, f.alice).await.unwrap();

    let outcome = f
        .social
        .send_channel_message(f.alice, channel, "hello", false, None)
        .await
        .unwrap();
    // Delivered to carol, not to bob (muted) and not to alice (sender).
    assert_eq!(outcome.delivery.delivered_sessions, 1);
    let (events, _) = f.router.drain(SessionId(2));
    assert!(events.is_empty());
    let (events, _) = f.router.drain(SessionId(3));
    assert_eq!(events.len(), 1);

    // Mute does not affect PMs (documented semantics).
    f.social.add_friend(f.bob, f.alice).await.unwrap();
    f.social
        .send_private_message(f.alice, "bob", "pm still works", false, None)
        .await
        .unwrap();
    let (events, _) = f.router.drain(SessionId(2));
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, nagoya_social::SocialEvent::PrivateMessage { .. }))
            .count(),
        1
    );
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, nagoya_social::SocialEvent::Notification { .. }))
            .count(),
        1
    );
}

#[tokio::test]
async fn private_channel_requires_invite() {
    let f = Fixture::new().await;
    let channel = f
        .social
        .create_channel("#staff", "staff only", ChannelKind::Private, false, true)
        .await
        .unwrap()
        .id;

    // Non-member cannot join, read or write.
    assert!(matches!(
        f.social.join_channel(f.alice, channel).await,
        Err(SocialError::Forbidden(_))
    ));
    let chan = f.social.find_channel_by_id(channel).await.unwrap().unwrap();
    assert!(matches!(
        f.social.check_read(f.alice, &chan).await,
        Err(SocialError::Forbidden(_))
    ));

    // A moderator invites Alice; then she can join, read and write.
    f.make_moderator(f.carol).await;
    f.social
        .invite_to_channel(f.carol, channel, f.alice, "staff")
        .await
        .unwrap();
    f.social.join_channel(f.alice, channel).await.unwrap();
    assert!(f.social.check_read(f.alice, &chan).await.is_ok());
    f.social
        .send_channel_message(f.alice, channel, "hello staff", false, None)
        .await
        .unwrap();

    // Non-moderators cannot invite.
    assert!(matches!(
        f.social
            .invite_to_channel(f.alice, channel, f.bob, "nope")
            .await,
        Err(SocialError::ModeratorRequired)
    ));
}

#[tokio::test]
async fn public_channel_write_requires_membership_by_default() {
    let f = Fixture::new().await;
    let channel = f.public_channel("#osu").await;
    // Reading is open, writing requires membership (default config).
    let chan = f.social.find_channel_by_id(channel).await.unwrap().unwrap();
    assert!(f.social.check_read(f.alice, &chan).await.is_ok());
    assert!(matches!(
        f.social.check_write(f.alice, &chan).await,
        Err(SocialError::Forbidden(_))
    ));
    assert!(matches!(
        f.social
            .send_channel_message(f.alice, channel, "hi", false, None)
            .await,
        Err(SocialError::Forbidden(_))
    ));
    f.social.join_channel(f.alice, channel).await.unwrap();
    f.social
        .send_channel_message(f.alice, channel, "hi", false, None)
        .await
        .unwrap();
}

#[tokio::test]
async fn message_length_and_empty_validation() {
    let f = Fixture::new().await;
    let channel = f.public_channel("#osu").await;
    f.social.join_channel(f.alice, channel).await.unwrap();

    assert!(matches!(
        f.social
            .send_channel_message(f.alice, channel, "   ", false, None)
            .await,
        Err(SocialError::Empty)
    ));
    let long = "x".repeat(2001);
    assert!(matches!(
        f.social
            .send_channel_message(f.alice, channel, &long, false, None)
            .await,
        Err(SocialError::TooLong { max: 2000 })
    ));
    // Exactly at the limit passes.
    let ok = "x".repeat(2000);
    f.social
        .send_channel_message(f.alice, channel, &ok, false, None)
        .await
        .unwrap();
}

#[tokio::test]
async fn message_rate_limit_is_enforced() {
    let config = SocialConfig {
        rate_capacity: 3,
        rate_refill_per_sec: 0.0, // no refill during the test
        ..SocialConfig::default()
    };
    let f = Fixture::with_config(config).await;
    let channel = f.public_channel("#osu").await;
    f.social.join_channel(f.alice, channel).await.unwrap();

    for _ in 0..3 {
        f.social
            .send_channel_message(f.alice, channel, "spam", false, None)
            .await
            .unwrap();
    }
    assert!(matches!(
        f.social
            .send_channel_message(f.alice, channel, "spam", false, None)
            .await,
        Err(SocialError::RateLimited(_))
    ));
    // The limit is per-user: bob is unaffected.
    f.social.join_channel(f.bob, channel).await.unwrap();
    f.social
        .send_channel_message(f.bob, channel, "hello", false, None)
        .await
        .unwrap();
}

#[tokio::test]
async fn client_uuid_makes_sends_idempotent() {
    let f = Fixture::new().await;
    let channel = f.public_channel("#osu").await;
    f.social.join_channel(f.alice, channel).await.unwrap();

    let first = f
        .social
        .send_channel_message(f.alice, channel, "hello", false, Some("uuid-1"))
        .await
        .unwrap();
    let second = f
        .social
        .send_channel_message(f.alice, channel, "hello", false, Some("uuid-1"))
        .await
        .unwrap();
    assert_eq!(first.message.id, second.message.id);

    // Only one message persisted.
    let history = f
        .social
        .history(f.alice, channel, 50, None, None)
        .await
        .unwrap();
    assert_eq!(history.len(), 1);
}

#[tokio::test]
async fn concurrent_duplicate_uuid_sends_persist_exactly_once() {
    let f = Fixture::new().await;
    let channel = f.public_channel("#osu").await;
    f.social.join_channel(f.alice, channel).await.unwrap();

    let mut handles = Vec::new();
    for _ in 0..8 {
        let social = f.social.clone();
        let alice = f.alice;
        handles.push(tokio::spawn(async move {
            social
                .send_channel_message(alice, channel, "hello", false, Some("uuid-race"))
                .await
        }));
    }
    let mut ids = Vec::new();
    for handle in handles {
        let outcome = handle.await.unwrap().unwrap();
        ids.push(outcome.message.id);
    }
    // All racers observed the same single message.
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 1);
    let history = f
        .social
        .history(f.alice, channel, 50, None, None)
        .await
        .unwrap();
    assert_eq!(history.len(), 1);
}

#[tokio::test]
async fn history_retention_is_enforced() {
    let config = SocialConfig {
        history_limit: 5,
        rate_capacity: 100,
        ..SocialConfig::default()
    };
    let f = Fixture::with_config(config).await;
    let channel = f.public_channel("#osu").await;
    f.social.join_channel(f.alice, channel).await.unwrap();

    for i in 0..10 {
        f.social
            .send_channel_message(f.alice, channel, &format!("msg {i}"), false, None)
            .await
            .unwrap();
    }
    let history = f
        .social
        .history(f.alice, channel, 50, None, None)
        .await
        .unwrap();
    assert_eq!(history.len(), 5);
    assert_eq!(history.last().unwrap().content, "msg 9");
    assert_eq!(history.first().unwrap().content, "msg 5");
}

#[tokio::test]
async fn history_since_and_until_paginate() {
    let f = Fixture::new().await;
    let channel = f.public_channel("#osu").await;
    f.social.join_channel(f.alice, channel).await.unwrap();
    let mut ids = Vec::new();
    for i in 0..5 {
        let outcome = f
            .social
            .send_channel_message(f.alice, channel, &format!("msg {i}"), false, None)
            .await
            .unwrap();
        ids.push(outcome.message.id);
    }
    // since: messages after ids[1]
    let after = f
        .social
        .history(f.alice, channel, 50, Some(ids[1]), None)
        .await
        .unwrap();
    assert_eq!(after.len(), 3);
    assert_eq!(after[0].id, ids[2]);
    // until: messages before ids[3]
    let before = f
        .social
        .history(f.alice, channel, 50, None, Some(ids[3]))
        .await
        .unwrap();
    assert_eq!(before.len(), 3);
    assert_eq!(before.last().unwrap().id, ids[2]);
    // limit clamps to the newest N
    let limited = f
        .social
        .history(f.alice, channel, 2, None, None)
        .await
        .unwrap();
    assert_eq!(limited.len(), 2);
    assert_eq!(limited[1].id, ids[4]);
}

#[tokio::test]
async fn offline_recipients_are_reported_and_history_preserves_messages() {
    let f = Fixture::new().await;
    let channel = f.public_channel("#osu").await;
    f.social.join_channel(f.alice, channel).await.unwrap();
    f.social.join_channel(f.bob, channel).await.unwrap();
    // Bob has no online session.
    let outcome = f
        .social
        .send_channel_message(f.alice, channel, "while you were out", false, None)
        .await
        .unwrap();
    assert_eq!(outcome.delivery.offline_users, vec![f.bob]);
    // Bob reads it from history on reconnect.
    let history = f
        .social
        .history(f.bob, channel, 50, None, None)
        .await
        .unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].content, "while you were out");
}

#[tokio::test]
async fn reports_lifecycle_and_moderator_enforcement() {
    let f = Fixture::new().await;
    // Anyone can file a report.
    let report = f
        .social
        .report(f.alice, f.bob, "spamming in chat", None)
        .await
        .unwrap();
    assert_eq!(report.status, ReportStatus::Open);

    // Non-moderators cannot list or resolve reports.
    assert!(matches!(
        f.social.list_reports(f.alice, None, 10).await,
        Err(SocialError::ModeratorRequired)
    ));
    assert!(matches!(
        f.social
            .resolve_report(f.alice, report.id, ReportStatus::Resolved, "ok")
            .await,
        Err(SocialError::ModeratorRequired)
    ));

    f.make_moderator(f.carol).await;
    let open = f
        .social
        .list_reports(f.carol, Some(ReportStatus::Open), 10)
        .await
        .unwrap();
    assert_eq!(open.len(), 1);

    let resolved = f
        .social
        .resolve_report(
            f.carol,
            report.id,
            ReportStatus::Resolved,
            "warned the user",
        )
        .await
        .unwrap();
    assert_eq!(resolved.status, ReportStatus::Resolved);
    assert_eq!(resolved.resolved_by, Some(f.carol));

    // Already-resolved reports cannot be resolved again.
    assert!(matches!(
        f.social
            .resolve_report(f.carol, report.id, ReportStatus::Dismissed, "again")
            .await,
        Err(SocialError::NotFound)
    ));
}

#[tokio::test]
async fn report_rate_limit_is_enforced() {
    let config = SocialConfig {
        report_capacity: 2,
        report_refill_per_sec: 0.0,
        ..SocialConfig::default()
    };
    let f = Fixture::with_config(config).await;
    f.social.report(f.alice, f.bob, "one", None).await.unwrap();
    f.social.report(f.alice, f.bob, "two", None).await.unwrap();
    assert!(matches!(
        f.social.report(f.alice, f.bob, "three", None).await,
        Err(SocialError::RateLimited(_))
    ));
}

#[tokio::test]
async fn silence_blocks_sending_until_expiry() {
    let f = Fixture::new().await;
    f.make_moderator(f.carol).await;
    let channel = f.public_channel("#osu").await;
    f.social.join_channel(f.alice, channel).await.unwrap();

    // Non-moderators cannot silence.
    assert!(matches!(
        f.social.silence_user(f.alice, f.bob, 60, "nope").await,
        Err(SocialError::ModeratorRequired)
    ));

    let action = f
        .social
        .silence_user(f.carol, f.alice, 3600, "chat abuse")
        .await
        .unwrap();
    assert_eq!(action.kind, nagoya_social::ModerationActionKind::Silence);

    // Silenced user cannot write...
    assert!(matches!(
        f.social
            .send_channel_message(f.alice, channel, "hello?", false, None)
            .await,
        Err(SocialError::Silenced(_))
    ));
    // ...but can still read.
    let chan = f.social.find_channel_by_id(channel).await.unwrap().unwrap();
    assert!(f.social.check_read(f.alice, &chan).await.is_ok());

    // PMs to a silenced target are rejected with TargetSilenced (sent by
    // the unsilenced moderator; the target must have friended the sender
    // under the friend-only DM default).
    f.social.add_friend(f.bob, f.carol).await.unwrap();
    f.social
        .silence_user(f.carol, f.bob, 3600, "abuse")
        .await
        .unwrap();
    assert!(matches!(
        f.social
            .send_private_message(f.carol, "bob", "hi", false, None)
            .await,
        Err(SocialError::TargetSilenced)
    ));

    // Unsilence restores writing; the audit log records both actions.
    f.social
        .unsilence_user(f.carol, f.alice, "appeal accepted")
        .await
        .unwrap();
    f.social
        .send_channel_message(f.alice, channel, "hello?", false, None)
        .await
        .unwrap();
    let actions = f
        .social
        .list_moderation_actions(f.carol, Some(f.alice), 10)
        .await
        .unwrap();
    assert_eq!(actions.len(), 2);
    assert_eq!(
        actions[0].kind,
        nagoya_social::ModerationActionKind::Unsilence
    );
    assert_eq!(
        actions[1].kind,
        nagoya_social::ModerationActionKind::Silence
    );
}

#[tokio::test]
async fn expired_silence_does_not_block() {
    let f = Fixture::new().await;
    f.make_moderator(f.carol).await;
    let channel = f.public_channel("#osu").await;
    f.social.join_channel(f.alice, channel).await.unwrap();
    // Silence that expired in the past.
    use nagoya_social::SocialRepository;
    f.storage
        .set_silence(&nagoya_social::Silence {
            user_id: f.alice,
            expires_at: nagoya_domain::Timestamp::now().add_seconds(-10),
            reason: "old".to_owned(),
            moderated_by: f.carol,
            created_at: nagoya_domain::Timestamp::now().add_seconds(-20),
        })
        .await
        .unwrap();
    f.social
        .send_channel_message(f.alice, channel, "hello", false, None)
        .await
        .unwrap();
}

#[tokio::test]
async fn restricted_users_are_treated_as_nonexistent() {
    let f = Fixture::new().await;
    f.make_moderator(f.carol).await;
    f.social
        .set_restricted(f.carol, f.bob, true, "chargeback fraud")
        .await
        .unwrap();

    // PM to a restricted user: NotFound (not Blocked/Forbidden).
    assert!(matches!(
        f.social
            .send_private_message(f.alice, "bob", "hi", false, None)
            .await,
        Err(SocialError::NotFound)
    ));
    // Friending a restricted user: NotFound.
    assert!(matches!(
        f.social.add_friend(f.alice, f.bob).await,
        Err(SocialError::NotFound)
    ));
    // The restricted user cannot chat.
    let channel = f.public_channel("#osu").await;
    assert!(matches!(
        f.social.join_channel(f.bob, channel).await,
        Err(SocialError::Forbidden(_))
    ));
}

#[tokio::test]
async fn kick_from_channel_removes_membership_and_notifies() {
    let f = Fixture::new().await;
    f.make_moderator(f.carol).await;
    let channel = f.public_channel("#osu").await;
    f.social.join_channel(f.alice, channel).await.unwrap();
    f.router.register_session(SessionId(1), f.alice);

    f.social
        .kick_from_channel(f.carol, f.alice, channel, "rule violation")
        .await
        .unwrap();
    assert!(f
        .social
        .find_membership(channel, f.alice)
        .await
        .unwrap()
        .is_none());
    // The kicked user's session was notified.
    let (events, _) = f.router.drain(SessionId(1));
    assert_eq!(events.len(), 1);
    // And can no longer write.
    assert!(matches!(
        f.social
            .send_channel_message(f.alice, channel, "hi", false, None)
            .await,
        Err(SocialError::Forbidden(_))
    ));
}

#[tokio::test]
async fn moderated_channel_rejects_non_moderator_writes() {
    let f = Fixture::new().await;
    let channel = f
        .social
        .create_channel(
            "#announce",
            "announcements",
            ChannelKind::Public,
            true,
            true,
        )
        .await
        .unwrap()
        .id;
    f.social.join_channel(f.alice, channel).await.unwrap();
    assert!(matches!(
        f.social
            .send_channel_message(f.alice, channel, "hi", false, None)
            .await,
        Err(SocialError::Forbidden(_))
    ));
    f.make_moderator(f.carol).await;
    f.social.join_channel(f.carol, channel).await.unwrap();
    f.social
        .send_channel_message(f.carol, channel, "announcement", false, None)
        .await
        .unwrap();
}

#[tokio::test]
async fn revoke_sessions_marks_all_user_sessions_revoked() {
    let f = Fixture::new().await;
    f.make_moderator(f.carol).await;
    use nagoya_core::SessionRepository;
    use nagoya_domain::{ClientKind, Timestamp};
    let new_session = |user: UserId, token: &str| nagoya_core::NewSession {
        user_id: user,
        client_kind: ClientKind::Stable {
            version: "b2024".to_owned(),
        },
        token_digest: nagoya_auth::TokenDigest::of(token),
        refresh_token_digest: None,
        created_at: Timestamp::now(),
        expires_at: Timestamp::now().add_seconds(3600),
    };
    f.storage
        .create_session(&new_session(f.alice, "token-a"))
        .await
        .unwrap();
    f.storage
        .create_session(&new_session(f.alice, "token-b"))
        .await
        .unwrap();

    let revoked = f
        .social
        .revoke_sessions(f.carol, f.alice, "compromised account")
        .await
        .unwrap();
    assert_eq!(revoked, 2);
}

#[tokio::test]
async fn concurrent_friend_adds_are_idempotent() {
    let f = Fixture::new().await;
    let mut handles = Vec::new();
    for _ in 0..8 {
        let social = f.social.clone();
        let (a, b) = (f.alice, f.bob);
        handles.push(tokio::spawn(async move { social.add_friend(a, b).await }));
    }
    let mut added = 0;
    for handle in handles {
        if handle.await.unwrap().unwrap() {
            added += 1;
        }
    }
    assert_eq!(added, 1);
    assert_eq!(f.social.list_friends(f.alice).await.unwrap().len(), 1);
}

#[tokio::test]
async fn history_filters_blocked_and_muted_senders() {
    let f = Fixture::new().await;
    let channel = f.public_channel("#osu").await;
    f.social.join_channel(f.alice, channel).await.unwrap();
    f.social.join_channel(f.bob, channel).await.unwrap();
    f.social.join_channel(f.carol, channel).await.unwrap();

    f.social
        .send_channel_message(f.alice, channel, "from alice", false, None)
        .await
        .unwrap();
    f.social
        .send_channel_message(f.carol, channel, "from carol", false, None)
        .await
        .unwrap();

    // Bob blocks Alice and mutes Carol: his history shows neither.
    f.social.block(f.bob, f.alice).await.unwrap();
    f.social.mute(f.bob, f.carol).await.unwrap();
    let history = f
        .social
        .history(f.bob, channel, 50, None, None)
        .await
        .unwrap();
    assert!(history.is_empty());

    // Alice's own history still shows everything (filters are
    // per-recipient).
    let history = f
        .social
        .history(f.alice, channel, 50, None, None)
        .await
        .unwrap();
    assert_eq!(history.len(), 2);
}

#[tokio::test]
async fn mark_channel_read_is_monotonic_and_membership_gated() {
    let f = Fixture::new().await;
    let channel = f.public_channel("#readonly").await;
    f.social.join_channel(f.alice, channel).await.unwrap();

    let msg1 = f
        .social
        .send_channel_message(f.alice, channel, "one", false, None)
        .await
        .unwrap()
        .message
        .id;
    let msg2 = f
        .social
        .send_channel_message(f.alice, channel, "two", false, None)
        .await
        .unwrap()
        .message
        .id;

    // Member marks read: persisted on the membership.
    f.social
        .mark_channel_read(f.alice, channel, msg2)
        .await
        .unwrap();
    let membership = f
        .storage
        .find_membership(channel, f.alice)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(membership.last_read_message_id, Some(msg2));

    // Monotonic: an older marker never moves the state backwards
    // (osu-web UserChannel.markAsRead GREATEST semantics).
    f.social
        .mark_channel_read(f.alice, channel, msg1)
        .await
        .unwrap();
    let membership = f
        .storage
        .find_membership(channel, f.alice)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(membership.last_read_message_id, Some(msg2));

    // A newer marker advances it.
    let msg3 = f
        .social
        .send_channel_message(f.alice, channel, "three", false, None)
        .await
        .unwrap()
        .message
        .id;
    f.social
        .mark_channel_read(f.alice, channel, msg3)
        .await
        .unwrap();
    let membership = f
        .storage
        .find_membership(channel, f.alice)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(membership.last_read_message_id, Some(msg3));

    // Non-member: osu-web firstOrFail → NotFound.
    let err = f
        .social
        .mark_channel_read(f.bob, channel, msg3)
        .await
        .unwrap_err();
    assert!(matches!(err, SocialError::NotFound));

    // Unknown channel.
    let err = f
        .social
        .mark_channel_read(f.alice, nagoya_social::ChannelId(999_999), msg3)
        .await
        .unwrap_err();
    assert!(matches!(err, SocialError::NotFound));
}

#[tokio::test]
async fn mark_channel_read_rejects_restricted_users() {
    let f = Fixture::new().await;
    let channel = f.public_channel("#restricted-read").await;
    f.social.join_channel(f.alice, channel).await.unwrap();
    let msg = f
        .social
        .send_channel_message(f.alice, channel, "hi", false, None)
        .await
        .unwrap()
        .message
        .id;

    // Restrict bob via the moderator path (alice is granted the
    // privilege through the fixture's bootstrap helper).
    f.make_moderator(f.alice).await;
    f.social
        .set_restricted(f.alice, f.bob, true, "test")
        .await
        .unwrap();
    f.social.join_channel(f.bob, channel).await.unwrap_err();

    let err = f
        .social
        .mark_channel_read(f.bob, channel, msg)
        .await
        .unwrap_err();
    assert!(
        matches!(err, SocialError::Forbidden(_)),
        "restricted users cannot update read state: {err:?}"
    );
}

// --- notifications (v0.6.0) ------------------------------------------------

#[tokio::test]
async fn notifications_persist_list_and_acknowledge() {
    let f = Fixture::new().await;
    let at = nagoya_domain::Timestamp::from_unix(1_000_000);

    // Create notifications for alice (one from bob as source).
    let n1 = f
        .social
        .notify_user(&nagoya_social::NewNotification {
            user_id: f.alice,
            name: "room_invite".to_owned(),
            object_type: Some("room".to_owned()),
            object_id: Some(42),
            source_user_id: Some(f.bob),
            details: "{\"room_name\":\"test\"}".to_owned(),
            idempotency_key: None,
            created_at: at,
        })
        .await
        .unwrap();
    let n2 = f
        .social
        .notify_user(&nagoya_social::NewNotification {
            user_id: f.alice,
            name: "report_resolved".to_owned(),
            object_type: Some("report".to_owned()),
            object_id: Some(7),
            source_user_id: None,
            details: "{}".to_owned(),
            idempotency_key: None,
            created_at: at,
        })
        .await
        .unwrap();
    assert!(!n1.is_read);
    assert_eq!(n1.source_user_id, Some(f.bob));

    // Unread count reflects both.
    assert_eq!(
        f.social.unread_notification_count(f.alice).await.unwrap(),
        2
    );
    assert_eq!(f.social.unread_notification_count(f.bob).await.unwrap(), 0);

    // Listing is newest-first and per-user.
    let list = f
        .social
        .list_notifications(f.alice, 10, false)
        .await
        .unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].id, n2.id);
    assert_eq!(list[1].id, n1.id);
    assert!(f
        .social
        .list_notifications(f.bob, 10, false)
        .await
        .unwrap()
        .is_empty());

    // Acknowledge one: idempotent, only the recipient's own rows.
    assert_eq!(
        f.social
            .mark_notifications_read(f.alice, &[n1.id])
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        f.social
            .mark_notifications_read(f.alice, &[n1.id])
            .await
            .unwrap(),
        0
    );
    // Bob cannot acknowledge alice's notification.
    assert_eq!(
        f.social
            .mark_notifications_read(f.bob, &[n2.id])
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        f.social.unread_notification_count(f.alice).await.unwrap(),
        1
    );

    // Unread-only listing.
    let unread = f
        .social
        .list_notifications(f.alice, 10, true)
        .await
        .unwrap();
    assert_eq!(unread.len(), 1);
    assert_eq!(unread[0].id, n2.id);

    // Mark all read.
    assert_eq!(
        f.social.mark_all_notifications_read(f.alice).await.unwrap(),
        1
    );
    assert_eq!(
        f.social.unread_notification_count(f.alice).await.unwrap(),
        0
    );

    // Persistence: a new service instance over the same storage sees
    // the notifications and their read state.
    let router2 = Arc::new(MessageRouter::new());
    let social2 = SocialService::new(
        f.storage.clone(),
        f.storage.clone(),
        router2,
        SocialConfig::default(),
    );
    let list2 = social2
        .list_notifications(f.alice, 10, false)
        .await
        .unwrap();
    assert_eq!(list2.len(), 2);
    assert!(list2.iter().all(|n| n.is_read));
}

#[tokio::test]
async fn notifications_reject_invalid_input_and_restricted_recipients() {
    let f = Fixture::new().await;
    let at = nagoya_domain::Timestamp::from_unix(1_000_000);

    let base = |user_id: UserId, name: &str, details: &str| nagoya_social::NewNotification {
        user_id,
        name: name.to_owned(),
        object_type: None,
        object_id: None,
        source_user_id: None,
        details: details.to_owned(),
        idempotency_key: None,
        created_at: at,
    };

    // Empty name rejected.
    assert!(f
        .social
        .notify_user(&base(f.alice, "", "{}"))
        .await
        .is_err());
    // Over-long details rejected.
    let long = "x".repeat(5000);
    assert!(matches!(
        f.social.notify_user(&base(f.alice, "n", &long)).await,
        Err(SocialError::TooLong { .. })
    ));
    // Unknown recipient rejected.
    assert!(matches!(
        f.social
            .notify_user(&base(UserId::new(999).unwrap(), "n", "{}"))
            .await,
        Err(SocialError::NotFound)
    ));
    // Restricted recipient treated as nonexistent.
    nagoya_social::SocialRepository::set_user_restricted(&*f.storage, f.carol, true)
        .await
        .unwrap();
    let stored = f.storage.find_user_by_id(f.carol).await.unwrap().unwrap();
    assert!(stored.user.restricted);
    assert!(matches!(
        f.social.notify_user(&base(f.carol, "n", "{}")).await,
        Err(SocialError::NotFound)
    ));
}

#[tokio::test]
async fn notification_creation_is_idempotent_on_the_caller_key() {
    let f = Fixture::new().await;
    let at = nagoya_domain::Timestamp::from_unix(1_000_000);
    let base = |user_id: UserId, key: Option<&str>| nagoya_social::NewNotification {
        user_id,
        name: "room_invite".to_owned(),
        object_type: None,
        object_id: None,
        source_user_id: None,
        details: "{}".to_owned(),
        idempotency_key: key.map(str::to_owned),
        created_at: at,
    };

    // A retry with the same (recipient, key) returns the original row
    // instead of duplicating it.
    let first = f
        .social
        .notify_user(&base(f.alice, Some("invite-42")))
        .await
        .unwrap();
    let retry = f
        .social
        .notify_user(&base(f.alice, Some("invite-42")))
        .await
        .unwrap();
    assert_eq!(retry.id, first.id);
    assert_eq!(
        f.social
            .list_notifications(f.alice, 10, false)
            .await
            .unwrap()
            .len(),
        1
    );

    // Uniqueness is recipient-scoped: the same key for another user
    // creates a separate notification.
    let other = f
        .social
        .notify_user(&base(f.bob, Some("invite-42")))
        .await
        .unwrap();
    assert_ne!(other.id, first.id);

    // A different key creates a new row; callers that pass no key keep
    // the original (duplicating) behavior.
    let second = f
        .social
        .notify_user(&base(f.alice, Some("invite-43")))
        .await
        .unwrap();
    assert_ne!(second.id, first.id);
    f.social.notify_user(&base(f.alice, None)).await.unwrap();
    f.social.notify_user(&base(f.alice, None)).await.unwrap();
    assert_eq!(
        f.social
            .list_notifications(f.alice, 10, false)
            .await
            .unwrap()
            .len(),
        4
    );

    // The key itself is bounded.
    assert!(matches!(
        f.social.notify_user(&base(f.alice, Some(""))).await,
        Err(SocialError::Forbidden(_))
    ));
    let long = "x".repeat(129);
    assert!(matches!(
        f.social.notify_user(&base(f.alice, Some(&long))).await,
        Err(SocialError::Forbidden(_))
    ));
}

#[tokio::test]
async fn notification_retention_prune_keeps_the_newest() {
    let f = Fixture::new().await;
    let at = nagoya_domain::Timestamp::from_unix(1_000_000);
    let mut ids = Vec::new();
    for i in 0..5 {
        let n = f
            .social
            .notify_user(&nagoya_social::NewNotification {
                user_id: f.alice,
                name: format!("n{i}"),
                object_type: None,
                object_id: None,
                source_user_id: None,
                details: "{}".to_owned(),
                idempotency_key: Some(format!("k{i}")),
                created_at: at,
            })
            .await
            .unwrap();
        ids.push(n.id);
    }

    // Pruning keeps the newest N rows and reports the removed count.
    let removed = nagoya_social::SocialRepository::prune_notifications(&*f.storage, f.alice, 2)
        .await
        .unwrap();
    assert_eq!(removed, 3);
    let list = f
        .social
        .list_notifications(f.alice, 10, false)
        .await
        .unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].id, ids[4]);
    assert_eq!(list[1].id, ids[3]);

    // Idempotent once within the bound; other users are untouched.
    assert_eq!(
        nagoya_social::SocialRepository::prune_notifications(&*f.storage, f.alice, 2)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        nagoya_social::SocialRepository::prune_notifications(&*f.storage, f.bob, 0)
            .await
            .unwrap(),
        0
    );

    // The idempotency index no longer points at pruned rows, so a
    // retry with a pruned row's key creates a fresh notification.
    let retried = f
        .social
        .notify_user(&nagoya_social::NewNotification {
            user_id: f.alice,
            name: "n0".to_owned(),
            object_type: None,
            object_id: None,
            source_user_id: None,
            details: "{}".to_owned(),
            idempotency_key: Some("k0".to_owned()),
            created_at: at,
        })
        .await
        .unwrap();
    assert_ne!(retried.id, ids[0]);
    assert_eq!(
        f.social
            .list_notifications(f.alice, 10, false)
            .await
            .unwrap()
            .len(),
        3
    );
}

#[tokio::test]
async fn notifications_treat_restricted_users_as_nonexistent() {
    let f = Fixture::new().await;
    let at = nagoya_domain::Timestamp::from_unix(1_000_000);
    let base = |user_id: UserId, source: Option<UserId>| nagoya_social::NewNotification {
        user_id,
        name: "room_invite".to_owned(),
        object_type: None,
        object_id: None,
        source_user_id: source,
        details: "{}".to_owned(),
        idempotency_key: None,
        created_at: at,
    };

    // A notification stored while carol was still unrestricted.
    let n = f
        .social
        .notify_user(&base(f.carol, Some(f.bob)))
        .await
        .unwrap();

    // Once restricted, carol is treated as nonexistent (ADR-0008) by
    // every notification read/ack path.
    nagoya_social::SocialRepository::set_user_restricted(&*f.storage, f.carol, true)
        .await
        .unwrap();
    assert!(matches!(
        f.social.list_notifications(f.carol, 10, false).await,
        Err(SocialError::NotFound)
    ));
    assert!(matches!(
        f.social.unread_notification_count(f.carol).await,
        Err(SocialError::NotFound)
    ));
    assert!(matches!(
        f.social.mark_notifications_read(f.carol, &[n.id]).await,
        Err(SocialError::NotFound)
    ));
    assert!(matches!(
        f.social.mark_all_notifications_read(f.carol).await,
        Err(SocialError::NotFound)
    ));
    // The stored row itself is untouched (still unread).
    assert_eq!(
        nagoya_social::SocialRepository::unread_notification_count(&*f.storage, f.carol)
            .await
            .unwrap(),
        1
    );

    // A restricted source is omitted exactly like an unknown one.
    nagoya_social::SocialRepository::set_user_restricted(&*f.storage, f.bob, true)
        .await
        .unwrap();
    let created = f
        .social
        .notify_user(&base(f.alice, Some(f.bob)))
        .await
        .unwrap();
    assert_eq!(created.source_user_id, None);
}

#[tokio::test]
async fn notifications_validate_details_as_a_json_object() {
    let f = Fixture::new().await;
    let at = nagoya_domain::Timestamp::from_unix(1_000_000);
    let base = |details: &str| nagoya_social::NewNotification {
        user_id: f.alice,
        name: "n".to_owned(),
        object_type: None,
        object_id: None,
        source_user_id: None,
        details: details.to_owned(),
        idempotency_key: None,
        created_at: at,
    };

    // Anything that is not a JSON object is rejected with the typed
    // error (gateways embed details verbatim; the client model types
    // it as an object).
    for bad in ["", "not json", "[1,2,3]", "42", "\"text\"", "null"] {
        assert!(
            matches!(
                f.social.notify_user(&base(bad)).await,
                Err(SocialError::InvalidNotificationDetails)
            ),
            "details {bad:?} must be rejected"
        );
    }
    // JSON objects of any shape are accepted.
    for good in ["{}", "{\"room_name\":\"lounge\"}", "{\"a\":{\"b\":[1,2]}}"] {
        assert!(
            f.social.notify_user(&base(good)).await.is_ok(),
            "details {good:?} must be accepted"
        );
    }
}

#[tokio::test]
async fn pm_message_generates_channel_message_notification_with_dedup() {
    let f = Fixture::new().await;
    f.social.add_friend(f.bob, f.alice).await.unwrap();
    let long = "x".repeat(60);
    let outcome = f
        .social
        .send_private_message(f.alice, "bob", &long, false, Some("pm-notify-1"))
        .await
        .unwrap();
    let list = f.social.list_notifications(f.bob, 10, false).await.unwrap();
    assert_eq!(list.len(), 1);
    let n = &list[0];
    assert_eq!(n.name, "channel_message");
    assert_eq!(n.object_type.as_deref(), Some("channel"));
    assert_eq!(n.object_id, Some(outcome.channel.id.0 as i64));
    assert_eq!(n.source_user_id, Some(f.alice));
    assert!(!n.is_read);
    let details: serde_json::Value = serde_json::from_str(&n.details).unwrap();
    assert_eq!(details["title"].as_str().unwrap().chars().count(), 36);
    assert!(details["title"].as_str().unwrap().ends_with("..."));
    assert_eq!(details["type"].as_str(), Some("pm"));
    assert_eq!(details["username"].as_str(), Some("alice"));
    assert_eq!(
        details["cover_url"].as_str(),
        Some(format!("https://a.ppy.sh/{}", f.alice.get()).as_str())
    );
    // No notification for the sender.
    assert!(f
        .social
        .list_notifications(f.alice, 10, false)
        .await
        .unwrap()
        .is_empty());

    // Idempotent retry with the same client UUID does not duplicate the
    // notification row.
    f.social
        .send_private_message(f.alice, "bob", &long, false, Some("pm-notify-1"))
        .await
        .unwrap();
    assert_eq!(
        f.social
            .list_notifications(f.bob, 10, false)
            .await
            .unwrap()
            .len(),
        1
    );

    // A second distinct message creates a second notification.
    f.social
        .send_private_message(f.alice, "bob", "short", false, None)
        .await
        .unwrap();
    let list = f.social.list_notifications(f.bob, 10, false).await.unwrap();
    assert_eq!(list.len(), 2);
    let newest: serde_json::Value = serde_json::from_str(&list[0].details).unwrap();
    assert_eq!(newest["title"].as_str(), Some("short"));
}

#[tokio::test]
async fn public_channel_mention_generates_channel_mention_notification() {
    let f = Fixture::new().await;
    let channel = f.public_channel("#mention").await;
    f.social.join_channel(f.alice, channel).await.unwrap();
    f.social.join_channel(f.bob, channel).await.unwrap();
    f.social
        .send_channel_message(f.alice, channel, "hello @bob check this", false, None)
        .await
        .unwrap();
    let list = f.social.list_notifications(f.bob, 10, false).await.unwrap();
    assert_eq!(list.len(), 1);
    let n = &list[0];
    assert_eq!(n.name, "channel_mention");
    assert_eq!(n.object_type.as_deref(), Some("channel"));
    assert_eq!(n.object_id, Some(channel.0 as i64));
    assert_eq!(n.source_user_id, Some(f.alice));
    let details: serde_json::Value = serde_json::from_str(&n.details).unwrap();
    assert_eq!(details["type"].as_str(), Some("public"));
    assert_eq!(details["name"].as_str(), Some("#mention"));
    assert_eq!(details["username"].as_str(), Some("alice"));
    assert!(details["message_id"].as_u64().is_some());
    assert_eq!(details["title"].as_str(), Some("hello @bob check this"));
    assert!(f
        .social
        .list_notifications(f.alice, 10, false)
        .await
        .unwrap()
        .is_empty());

    // Mentioning yourself, an unknown user, a command, or a private
    // channel message does not create notifications.
    f.social
        .send_channel_message(f.alice, channel, "@alice self", false, None)
        .await
        .unwrap();
    f.social
        .send_channel_message(f.alice, channel, "@nobody here", false, None)
        .await
        .unwrap();
    f.social
        .send_channel_message(f.alice, channel, "!command @bob", false, None)
        .await
        .unwrap();
    assert_eq!(
        f.social
            .list_notifications(f.bob, 10, false)
            .await
            .unwrap()
            .len(),
        1
    );
}
