//! Multiplayer service integration tests over the in-memory adapter.
//!
//! Exercises the shared multiplayer layer through the application
//! service: the complete room lifecycle, concurrent joins/leaves, host
//! disconnect and migration, unauthorized operations, invalid state
//! transitions, duplicate events, reconnect behavior, score collection,
//! match result consistency, room cleanup, private rooms and
//! passwords, slot operations, room chat and the pending-result retry
//! path — the rules both gateways rely on (project requirements §6,
//! §9, §12; ADR-0016).
//!
//! Evidence level: integration-tested with synthetic clients at the
//! service level; gateway-level tests live with the gateways.
//! Actual-client verification is tracked separately in
//! `docs/verification/actual-client-report.md`.

use std::sync::Arc;

use nagoya_core::{AccountService, AuthRateLimit, UserRepository};
use nagoya_domain::{
    BeatmapId, CredentialKind, ModConfiguration, RoomId, RoomSettings, SessionId, SlotScore, Team,
    TeamMode, Timestamp, UserId, WinCondition,
};
use nagoya_multiplayer::{
    MultiplayerConfig, MultiplayerError, MultiplayerRepository, MultiplayerRouter,
    MultiplayerService, NewMatchResult, RoomFilter,
};
use nagoya_storage::MemoryStorage;

const MD5_OF_PASSWORD: &str = "5f4dcc3b5aa765d61d8327deb882cf99";

struct Fixture {
    storage: Arc<MemoryStorage>,
    service: Arc<MultiplayerService>,
    router: Arc<MultiplayerRouter>,
    alice: UserId,
    bob: UserId,
    carol: UserId,
}

impl Fixture {
    async fn new() -> Self {
        Self::with_config(MultiplayerConfig::default()).await
    }

    async fn with_config(config: MultiplayerConfig) -> Self {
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
        let router = Arc::new(MultiplayerRouter::new());
        let service = Arc::new(MultiplayerService::new(
            storage.clone(),
            storage.clone(),
            router.clone(),
            config,
        ));
        Self {
            storage,
            service,
            router,
            alice,
            bob,
            carol,
        }
    }

    fn t(seconds: i64) -> Timestamp {
        Timestamp::from_unix(1_000_000 + seconds)
    }

    async fn make_moderator(&self, user: UserId) {
        // Bootstrapping: the first moderator is granted directly through
        // the repository (the CLI does the same under the admin token).
        let stored = self.storage.find_user_by_id(user).await.unwrap().unwrap();
        let mut privileges = stored.user.privileges;
        privileges.0 |= nagoya_domain::ClientPrivileges::MODERATOR;
        nagoya_social::SocialRepository::set_user_privileges(&*self.storage, user, privileges)
            .await
            .unwrap();
    }

    /// Create a room hosted by alice with a beatmap selected.
    async fn room_with_beatmap(&self) -> RoomId {
        let room = self
            .service
            .create_room(
                self.alice,
                RoomSettings::new("test room".to_owned()),
                Self::t(0),
            )
            .await
            .unwrap();
        self.service
            .select_beatmap(
                self.alice,
                room.id,
                Some(BeatmapId::new(75).unwrap()),
                Self::t(1),
            )
            .await
            .unwrap();
        room.id
    }

    /// Join bob, mark him ready with the beatmap.
    async fn join_ready(&self, room_id: RoomId, user: UserId, at: i64) {
        self.service
            .join_room(user, room_id, None, Self::t(at))
            .await
            .unwrap();
        self.service
            .set_beatmap_available(user, room_id, true, Self::t(at))
            .await
            .unwrap();
        self.service
            .set_ready(user, room_id, true, Self::t(at))
            .await
            .unwrap();
    }

    /// Drive a room to `Playing`: host + bob ready, start, begin play.
    async fn drive_to_playing(&self, room_id: RoomId) {
        self.service
            .set_beatmap_available(self.alice, room_id, true, Self::t(2))
            .await
            .unwrap();
        self.service
            .set_ready(self.alice, room_id, true, Self::t(2))
            .await
            .unwrap();
        self.join_ready(room_id, self.bob, 3).await;
        self.service
            .start_match(self.alice, room_id, Self::t(4))
            .await
            .unwrap();
        // Gateway-style immediate begin at the actual time.
        assert!(self.service.begin_play(room_id, Self::t(4)).await.unwrap());
    }

    fn score(total: u64, accuracy: f64) -> SlotScore {
        SlotScore {
            total_score: total,
            accuracy,
            max_combo: 100,
            combo: 100,
            misses: 0,
        }
    }
}

// --- complete room lifecycle -------------------------------------------

#[tokio::test]
async fn complete_room_lifecycle() {
    let f = Fixture::new().await;
    let room = f
        .service
        .create_room(
            f.alice,
            RoomSettings::new("lifecycle".to_owned()),
            Fixture::t(0),
        )
        .await
        .unwrap();
    assert_eq!(room.host, f.alice);
    assert_eq!(f.service.room_count(), 1);

    // Discovery lists the public room.
    let rooms = f
        .service
        .list_rooms(f.bob, &RoomFilter::default())
        .await
        .unwrap();
    assert_eq!(rooms.len(), 1);
    assert_eq!(rooms[0].name, "lifecycle");

    // Join, ready up, select beatmap, start, play, finish, results.
    let room_id = room.id;
    f.service
        .select_beatmap(
            f.alice,
            room_id,
            Some(BeatmapId::new(75).unwrap()),
            Fixture::t(1),
        )
        .await
        .unwrap();
    f.join_ready(room_id, f.bob, 2).await;
    f.service
        .set_beatmap_available(f.alice, room_id, true, Fixture::t(2))
        .await
        .unwrap();
    f.service
        .set_ready(f.alice, room_id, true, Fixture::t(2))
        .await
        .unwrap();

    let starts_at = f
        .service
        .start_match(f.alice, room_id, Fixture::t(3))
        .await
        .unwrap();
    assert_eq!(starts_at.unix(), Fixture::t(3).unix() + 5);
    // Gateway-style immediate begin at the actual time.
    assert!(f.service.begin_play(room_id, Fixture::t(3)).await.unwrap());

    // Scores during play.
    f.service
        .submit_score(
            f.alice,
            room_id,
            Fixture::score(500_000, 0.99),
            Fixture::t(10),
        )
        .await
        .unwrap();
    f.service
        .submit_score(
            f.bob,
            room_id,
            Fixture::score(400_000, 0.95),
            Fixture::t(10),
        )
        .await
        .unwrap();

    // Finishing both players finalizes the match with a persisted result.
    assert!(f
        .service
        .player_finished(f.alice, room_id, Fixture::t(11))
        .await
        .unwrap()
        .is_none());
    let result = f
        .service
        .player_finished(f.bob, room_id, Fixture::t(11))
        .await
        .unwrap()
        .expect("match finalizes when all players are terminal");
    assert_eq!(result.entries.len(), 2);
    assert_eq!(result.entries[0].user_id, f.alice);
    assert_eq!(result.entries[0].placement, 1);
    assert_eq!(result.entries[1].user_id, f.bob);
    assert_eq!(result.entries[1].placement, 2);

    // The result is durable.
    let stored = f.service.match_result(result.id).await.unwrap().unwrap();
    assert_eq!(stored.entries.len(), 2);
    let room_results = f.service.room_match_results(room_id, 10).await.unwrap();
    assert_eq!(room_results.len(), 1);

    // Return to lobby, then delete.
    f.service
        .return_to_lobby(f.alice, room_id, Fixture::t(12))
        .await
        .unwrap();
    let full = f.service.get_full_room(f.alice, room_id).await.unwrap();
    assert_eq!(full.phase, nagoya_domain::MatchPhase::Idle);
    f.service
        .delete_room(f.alice, room_id, Fixture::t(13))
        .await
        .unwrap();
    assert_eq!(f.service.room_count(), 0);
    assert!(f
        .service
        .list_rooms(f.bob, &RoomFilter::default())
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn concurrent_joins_and_leaves_are_consistent() {
    let f = Fixture::new().await;
    let room_id = f.room_with_beatmap().await;

    // Concurrent joins of bob and carol both succeed into distinct slots.
    let (r1, r2) = tokio::join!(
        f.service.join_room(f.bob, room_id, None, Fixture::t(1)),
        f.service.join_room(f.carol, room_id, None, Fixture::t(1)),
    );
    let j1 = r1.unwrap();
    let j2 = r2.unwrap();
    assert_ne!(j1.slot, j2.slot);
    let full = f.service.get_full_room(f.alice, room_id).await.unwrap();
    assert_eq!(full.player_count(), 3);

    // Concurrent leaves: both succeed; the room stays open (alice remains).
    let (l1, l2) = tokio::join!(
        f.service.leave_room(f.bob, room_id, Fixture::t(2)),
        f.service.leave_room(f.carol, room_id, Fixture::t(2)),
    );
    l1.unwrap();
    l2.unwrap();
    let full = f.service.get_full_room(f.alice, room_id).await.unwrap();
    assert_eq!(full.player_count(), 1);
    assert_eq!(full.host, f.alice);
    assert_eq!(f.service.user_room(f.bob), None);
    assert_eq!(f.service.user_room(f.carol), None);
}

#[tokio::test]
async fn one_room_per_user_is_enforced() {
    let f = Fixture::new().await;
    let room_a = f
        .service
        .create_room(f.alice, RoomSettings::new("a".to_owned()), Fixture::t(0))
        .await
        .unwrap()
        .id;
    let room_b = f
        .service
        .create_room(f.bob, RoomSettings::new("b".to_owned()), Fixture::t(0))
        .await
        .unwrap()
        .id;
    f.service
        .join_room(f.carol, room_a, None, Fixture::t(1))
        .await
        .unwrap();
    let err = f
        .service
        .join_room(f.carol, room_b, None, Fixture::t(1))
        .await
        .unwrap_err();
    assert!(matches!(err, MultiplayerError::AlreadyInRoom(id) if id == room_a));
}

// --- host migration -------------------------------------------------------

#[tokio::test]
async fn host_leave_migrates_to_lowest_index_player() {
    let f = Fixture::new().await;
    let room_id = f.room_with_beatmap().await;
    f.service
        .join_room(f.bob, room_id, None, Fixture::t(1))
        .await
        .unwrap();
    f.service
        .join_room(f.carol, room_id, None, Fixture::t(1))
        .await
        .unwrap();

    let outcome = f
        .service
        .leave_room(f.alice, room_id, Fixture::t(2))
        .await
        .unwrap();
    assert_eq!(outcome.new_host, Some(f.bob));
    assert!(!outcome.room_closed);
    let full = f.service.get_full_room(f.bob, room_id).await.unwrap();
    assert_eq!(full.host, f.bob);
}

#[tokio::test]
async fn host_disconnect_migrates_and_reconnect_restores_slot() {
    let f = Fixture::new().await;
    let room_id = f.room_with_beatmap().await;
    f.service
        .join_room(f.bob, room_id, None, Fixture::t(1))
        .await
        .unwrap();

    // Disconnect: slot kept, host migrates immediately.
    f.service
        .player_disconnected(f.alice, Fixture::t(2))
        .await
        .unwrap();
    let full = f.service.get_full_room(f.bob, room_id).await.unwrap();
    assert_eq!(full.host, f.bob);
    assert_eq!(full.player_count(), 2);
    let alice_slot = full.player(f.alice).unwrap();
    assert!(!alice_slot.connected);

    // Reconnect within the grace period: slot restored.
    f.service
        .player_reconnected(f.alice, Fixture::t(3))
        .await
        .unwrap();
    let full = f.service.get_full_room(f.alice, room_id).await.unwrap();
    assert!(full.player(f.alice).unwrap().connected);
    assert_eq!(full.player_count(), 2);
}

#[tokio::test]
async fn disconnected_player_removed_after_grace_by_cleanup() {
    let f = Fixture::with_config(MultiplayerConfig {
        reconnect_grace_seconds: 60,
        ..MultiplayerConfig::default()
    })
    .await;
    let room_id = f.room_with_beatmap().await;
    f.service
        .join_room(f.bob, room_id, None, Fixture::t(1))
        .await
        .unwrap();
    f.service
        .player_disconnected(f.bob, Fixture::t(2))
        .await
        .unwrap();

    // Within grace: cleanup keeps the slot.
    let report = f.service.cleanup(Fixture::t(30)).await.unwrap();
    assert_eq!(report.removed_disconnected, 0);
    assert_eq!(
        f.service
            .get_full_room(f.alice, room_id)
            .await
            .unwrap()
            .player_count(),
        2
    );

    // Past grace: cleanup removes the player.
    let report = f.service.cleanup(Fixture::t(2 + 61)).await.unwrap();
    assert_eq!(report.removed_disconnected, 1);
    assert_eq!(
        f.service
            .get_full_room(f.alice, room_id)
            .await
            .unwrap()
            .player_count(),
        1
    );
    assert_eq!(f.service.user_room(f.bob), None);
}

#[tokio::test]
async fn reconnect_after_the_grace_deadline_is_rejected() {
    let f = Fixture::with_config(MultiplayerConfig {
        reconnect_grace_seconds: 60,
        ..MultiplayerConfig::default()
    })
    .await;
    let room_id = f.room_with_beatmap().await;
    f.service
        .join_room(f.bob, room_id, None, Fixture::t(1))
        .await
        .unwrap();
    f.service
        .player_disconnected(f.bob, Fixture::t(2))
        .await
        .unwrap();

    // Within the grace period the reconnect succeeds.
    f.service
        .player_reconnected(f.bob, Fixture::t(2 + 59))
        .await
        .unwrap();
    let full = f.service.get_full_room(f.alice, room_id).await.unwrap();
    assert!(full.player(f.bob).unwrap().connected);

    // Past the deadline — with no intervening cleanup — the reconnect
    // is rejected and the slot stays disconnected for cleanup.
    f.service
        .player_disconnected(f.bob, Fixture::t(100))
        .await
        .unwrap();
    assert!(matches!(
        f.service
            .player_reconnected(f.bob, Fixture::t(100 + 60))
            .await,
        Err(MultiplayerError::InvalidTransition(_))
    ));
    let full = f.service.get_full_room(f.alice, room_id).await.unwrap();
    let bob = full.player(f.bob).unwrap();
    assert!(!bob.connected);
    assert!(bob.disconnected_at.is_some());

    // Cleanup still removes the expired slot afterwards.
    let report = f.service.cleanup(Fixture::t(100 + 61)).await.unwrap();
    assert_eq!(report.removed_disconnected, 1);
    assert_eq!(f.service.user_room(f.bob), None);
}

#[tokio::test]
async fn leaving_during_countdown_is_not_a_forfeit() {
    let f = Fixture::new().await;
    let room_id = f.room_with_beatmap().await;
    f.join_ready(room_id, f.bob, 1).await;
    f.service
        .set_beatmap_available(f.alice, room_id, true, Fixture::t(1))
        .await
        .unwrap();
    f.service
        .set_ready(f.alice, room_id, true, Fixture::t(1))
        .await
        .unwrap();
    f.service
        .start_match(f.alice, room_id, Fixture::t(2))
        .await
        .unwrap();

    // Bob leaves during the countdown: no forfeit entry, no result.
    let outcome = f
        .service
        .leave_room(f.bob, room_id, Fixture::t(3))
        .await
        .unwrap();
    assert!(outcome.match_result.is_none());
    let full = f.service.get_full_room(f.alice, room_id).await.unwrap();
    assert!(full.forfeited.is_empty());
    assert_eq!(full.phase, nagoya_domain::MatchPhase::Countdown);
    assert!(f
        .service
        .room_match_results(room_id, 10)
        .await
        .unwrap()
        .is_empty());

    // The countdown can still begin play with the remaining player.
    assert!(f.service.begin_play(room_id, Fixture::t(3)).await.unwrap());

    // A solo room whose only player leaves during the countdown closes
    // without persisting a result (the match never reached play).
    let solo = f
        .service
        .create_room(
            f.carol,
            RoomSettings::new("solo countdown".to_owned()),
            Fixture::t(4),
        )
        .await
        .unwrap()
        .id;
    f.service
        .select_beatmap(
            f.carol,
            solo,
            Some(BeatmapId::new(75).unwrap()),
            Fixture::t(4),
        )
        .await
        .unwrap();
    f.service
        .set_beatmap_available(f.carol, solo, true, Fixture::t(4))
        .await
        .unwrap();
    f.service
        .set_ready(f.carol, solo, true, Fixture::t(4))
        .await
        .unwrap();
    f.service
        .start_match(f.carol, solo, Fixture::t(5))
        .await
        .unwrap();
    let outcome = f
        .service
        .leave_room(f.carol, solo, Fixture::t(6))
        .await
        .unwrap();
    assert!(outcome.room_closed);
    assert!(outcome.match_result.is_none());
    assert!(f
        .service
        .room_match_results(solo, 10)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn last_player_leaving_closes_the_room() {
    let f = Fixture::new().await;
    let room_id = f
        .service
        .create_room(f.alice, RoomSettings::new("solo".to_owned()), Fixture::t(0))
        .await
        .unwrap()
        .id;
    let outcome = f
        .service
        .leave_room(f.alice, room_id, Fixture::t(1))
        .await
        .unwrap();
    assert!(outcome.room_closed);
    assert_eq!(f.service.room_count(), 0);
}

// --- authorization ---------------------------------------------------------

#[tokio::test]
async fn unauthorized_operations_are_rejected() {
    let f = Fixture::new().await;
    let room_id = f.room_with_beatmap().await;
    f.service
        .join_room(f.bob, room_id, None, Fixture::t(1))
        .await
        .unwrap();

    // Non-host cannot change settings, select beatmaps, start, kick or
    // transfer host.
    assert!(matches!(
        f.service
            .update_settings(
                f.bob,
                room_id,
                RoomSettings::new("hijack".to_owned()),
                Fixture::t(2)
            )
            .await,
        Err(MultiplayerError::NotHost)
    ));
    assert!(matches!(
        f.service
            .select_beatmap(
                f.bob,
                room_id,
                Some(BeatmapId::new(76).unwrap()),
                Fixture::t(2)
            )
            .await,
        Err(MultiplayerError::NotHost)
    ));
    assert!(matches!(
        f.service.start_match(f.bob, room_id, Fixture::t(2)).await,
        Err(MultiplayerError::NotHost)
    ));
    assert!(matches!(
        f.service
            .kick_player(f.bob, room_id, f.alice, Fixture::t(2))
            .await,
        Err(MultiplayerError::NotHost)
    ));
    assert!(matches!(
        f.service
            .transfer_host(f.bob, room_id, f.bob, Fixture::t(2))
            .await,
        Err(MultiplayerError::NotHost)
    ));
    assert!(matches!(
        f.service
            .set_slot_locked(f.bob, room_id, 5, true, Fixture::t(2))
            .await,
        Err(MultiplayerError::NotHost)
    ));

    // Non-participants cannot chat, read history or fetch the full room.
    assert!(matches!(
        f.service
            .send_chat(f.carol, room_id, "hello", Fixture::t(2))
            .await,
        Err(MultiplayerError::NotInRoom)
    ));
    assert!(matches!(
        f.service.chat_history(f.carol, room_id, 10, None).await,
        Err(MultiplayerError::NotInRoom)
    ));
    assert!(matches!(
        f.service.get_full_room(f.carol, room_id).await,
        Err(MultiplayerError::NotInRoom)
    ));

    // Players cannot submit scores for someone else / outside play.
    assert!(matches!(
        f.service
            .submit_score(f.carol, room_id, Fixture::score(1, 1.0), Fixture::t(2))
            .await,
        Err(MultiplayerError::NotInRoom)
    ));

    // A moderator can delete another user's room.
    f.make_moderator(f.carol).await;
    f.service
        .delete_room(f.carol, room_id, Fixture::t(3))
        .await
        .unwrap();
    assert_eq!(f.service.room_count(), 0);
}

#[tokio::test]
async fn private_rooms_are_hidden_and_password_protected() {
    let f = Fixture::new().await;
    let mut settings = RoomSettings::new("secret".to_owned());
    settings.password = Some("pw".to_owned());
    let room = f
        .service
        .create_room(f.alice, settings, Fixture::t(0))
        .await
        .unwrap();

    // Hidden from discovery for non-participants.
    assert!(f
        .service
        .list_rooms(f.bob, &RoomFilter::default())
        .await
        .unwrap()
        .is_empty());
    assert!(matches!(
        f.service.get_room(f.bob, room.id).await,
        Err(MultiplayerError::NotFound)
    ));

    // Wrong password rejected; correct password accepted.
    assert!(matches!(
        f.service
            .join_room(f.bob, room.id, Some("nope"), Fixture::t(1))
            .await,
        Err(MultiplayerError::WrongPassword)
    ));
    assert!(matches!(
        f.service
            .join_room(f.bob, room.id, None, Fixture::t(1))
            .await,
        Err(MultiplayerError::WrongPassword)
    ));
    f.service
        .join_room(f.bob, room.id, Some("pw"), Fixture::t(1))
        .await
        .unwrap();

    // Participants see the room in discovery.
    assert_eq!(
        f.service
            .list_rooms(f.bob, &RoomFilter::default())
            .await
            .unwrap()
            .len(),
        1
    );

    // Moderators bypass the password.
    f.make_moderator(f.carol).await;
    f.service
        .join_room(f.carol, room.id, None, Fixture::t(2))
        .await
        .unwrap();
}

#[tokio::test]
async fn set_password_applies_full_settings_validation() {
    let f = Fixture::new().await;
    let room_id = f
        .service
        .create_room(
            f.alice,
            RoomSettings::new("pw room".to_owned()),
            Fixture::t(0),
        )
        .await
        .unwrap()
        .id;

    // Control characters are rejected (previously only the length was
    // checked, bypassing RoomSettings::validate).
    assert!(matches!(
        f.service
            .set_password(f.alice, room_id, Some("a\u{0}b".to_owned()), Fixture::t(1))
            .await,
        Err(MultiplayerError::Settings(
            nagoya_domain::RoomSettingsError::ControlCharacters
        ))
    ));
    // The length bound is still enforced.
    assert!(matches!(
        f.service
            .set_password(f.alice, room_id, Some("p".repeat(65)), Fixture::t(1))
            .await,
        Err(MultiplayerError::Settings(
            nagoya_domain::RoomSettingsError::BadPasswordLength { .. }
        ))
    ));
    // A rejected password leaves the room unchanged.
    let full = f.service.get_full_room(f.alice, room_id).await.unwrap();
    assert_eq!(full.settings.password, None);

    // A valid password is accepted and protects the room.
    f.service
        .set_password(f.alice, room_id, Some("secret".to_owned()), Fixture::t(2))
        .await
        .unwrap();
    assert!(matches!(
        f.service
            .join_room(f.bob, room_id, Some("wrong"), Fixture::t(3))
            .await,
        Err(MultiplayerError::WrongPassword)
    ));
    f.service
        .join_room(f.bob, room_id, Some("secret"), Fixture::t(3))
        .await
        .unwrap();
}

// --- invalid state transitions ----------------------------------------------

#[tokio::test]
async fn invalid_state_transitions_are_rejected() {
    let f = Fixture::new().await;
    let room_id = f.room_with_beatmap().await;

    // Start without ready players.
    assert!(matches!(
        f.service.start_match(f.alice, room_id, Fixture::t(1)).await,
        Err(MultiplayerError::PlayersNotReady)
    ));

    // Start without a beatmap.
    let bare = f
        .service
        .create_room(f.bob, RoomSettings::new("bare".to_owned()), Fixture::t(0))
        .await
        .unwrap()
        .id;
    f.service
        .set_ready(f.bob, bare, true, Fixture::t(1))
        .await
        .unwrap();
    f.service
        .set_beatmap_available(f.bob, bare, true, Fixture::t(1))
        .await
        .unwrap();
    assert!(matches!(
        f.service.start_match(f.bob, bare, Fixture::t(2)).await,
        Err(MultiplayerError::NoBeatmapSelected)
    ));
    // Free bob again (one room per user).
    f.service
        .delete_room(f.bob, bare, Fixture::t(2))
        .await
        .unwrap();

    // Ready up and start; then membership and settings changes are
    // rejected during countdown/play.
    f.join_ready(room_id, f.bob, 2).await;
    f.service
        .set_beatmap_available(f.alice, room_id, true, Fixture::t(2))
        .await
        .unwrap();
    f.service
        .set_ready(f.alice, room_id, true, Fixture::t(2))
        .await
        .unwrap();
    f.service
        .start_match(f.alice, room_id, Fixture::t(3))
        .await
        .unwrap();
    // Double start rejected.
    assert!(matches!(
        f.service.start_match(f.alice, room_id, Fixture::t(3)).await,
        Err(MultiplayerError::InvalidTransition(_))
    ));
    // Join during countdown rejected.
    assert!(matches!(
        f.service
            .join_room(f.carol, room_id, None, Fixture::t(3))
            .await,
        Err(MultiplayerError::InvalidTransition(_))
    ));
    // Ready toggle during countdown rejected.
    assert!(matches!(
        f.service
            .set_ready(f.bob, room_id, false, Fixture::t(3))
            .await,
        Err(MultiplayerError::InvalidTransition(_))
    ));
    // Scores before play rejected.
    assert!(matches!(
        f.service
            .submit_score(f.alice, room_id, Fixture::score(1, 1.0), Fixture::t(3))
            .await,
        Err(MultiplayerError::InvalidTransition(_))
    ));

    assert!(f.service.begin_play(room_id, Fixture::t(3)).await.unwrap());
    // Join during play rejected.
    assert!(matches!(
        f.service
            .join_room(f.carol, room_id, None, Fixture::t(10))
            .await,
        Err(MultiplayerError::InvalidTransition(_))
    ));
    // Settings change during play rejected.
    assert!(matches!(
        f.service
            .update_settings(
                f.alice,
                room_id,
                RoomSettings::new("x".to_owned()),
                Fixture::t(10)
            )
            .await,
        Err(MultiplayerError::InvalidTransition(_))
    ));
    // Return to lobby before results rejected.
    assert!(matches!(
        f.service
            .return_to_lobby(f.alice, room_id, Fixture::t(10))
            .await,
        Err(MultiplayerError::InvalidTransition(_))
    ));
    // Terminal report from a non-playing slot rejected.
    assert!(matches!(
        f.service
            .player_finished(f.carol, room_id, Fixture::t(10))
            .await,
        Err(MultiplayerError::NotInRoom)
    ));
}

#[tokio::test]
async fn countdown_deadline_is_enforced_by_the_maintenance_tick() {
    let f = Fixture::new().await;
    let room_id = f.room_with_beatmap().await;
    f.join_ready(room_id, f.bob, 1).await;
    f.service
        .set_beatmap_available(f.alice, room_id, true, Fixture::t(1))
        .await
        .unwrap();
    f.service
        .set_ready(f.alice, room_id, true, Fixture::t(1))
        .await
        .unwrap();
    let starts_at = f
        .service
        .start_match(f.alice, room_id, Fixture::t(2))
        .await
        .unwrap();
    // Before the scheduled deadline the maintenance tick does not
    // begin play.
    assert_eq!(f.service.tick_countdowns(Fixture::t(2)).await.unwrap(), 0);
    assert_eq!(
        f.service
            .tick_countdowns(Timestamp::from_unix(starts_at.unix() - 1))
            .await
            .unwrap(),
        0
    );
    let full = f.service.get_full_room(f.alice, room_id).await.unwrap();
    assert_eq!(full.phase, nagoya_domain::MatchPhase::Countdown);
    // At the deadline play begins, stamped with the actual time.
    assert_eq!(f.service.tick_countdowns(starts_at).await.unwrap(), 1);
    let full = f.service.get_full_room(f.alice, room_id).await.unwrap();
    assert_eq!(full.phase, nagoya_domain::MatchPhase::Playing);
    assert_eq!(full.started_at, Some(starts_at));
    // Idempotent: no double transition.
    assert_eq!(f.service.tick_countdowns(starts_at).await.unwrap(), 0);
}

#[tokio::test]
async fn begin_play_records_the_actual_start_time() {
    let f = Fixture::new().await;
    let room_id = f.room_with_beatmap().await;
    f.join_ready(room_id, f.bob, 1).await;
    f.service
        .set_beatmap_available(f.alice, room_id, true, Fixture::t(1))
        .await
        .unwrap();
    f.service
        .set_ready(f.alice, room_id, true, Fixture::t(1))
        .await
        .unwrap();
    let starts_at = f
        .service
        .start_match(f.alice, room_id, Fixture::t(2))
        .await
        .unwrap();
    // The scheduled deadline is separate from the actual start.
    assert_eq!(starts_at.unix(), Fixture::t(2).unix() + 5);

    // Gateway-style immediate begin at the ACTUAL time (the stable
    // gateway used to pass the future deadline here, stamping
    // started_at in the future).
    assert!(f.service.begin_play(room_id, Fixture::t(2)).await.unwrap());
    let full = f.service.get_full_room(f.alice, room_id).await.unwrap();
    assert_eq!(full.started_at, Some(Fixture::t(2)));

    // A fast finish cannot record ended_at < started_at.
    f.service
        .submit_score(f.alice, room_id, Fixture::score(1000, 0.9), Fixture::t(3))
        .await
        .unwrap();
    f.service
        .submit_score(f.bob, room_id, Fixture::score(500, 0.8), Fixture::t(3))
        .await
        .unwrap();
    f.service
        .player_finished(f.alice, room_id, Fixture::t(3))
        .await
        .unwrap();
    let result = f
        .service
        .player_finished(f.bob, room_id, Fixture::t(3))
        .await
        .unwrap()
        .expect("match finalizes when all players are terminal");
    assert_eq!(result.started_at, Fixture::t(2));
    assert_eq!(result.ended_at, Fixture::t(3));
    assert!(result.started_at.unix() <= result.ended_at.unix());
}

#[tokio::test]
async fn player_no_map_validates_phase_before_mutating() {
    let f = Fixture::new().await;
    let room_id = f.room_with_beatmap().await;

    // Idle: accepted, clears beatmap availability.
    f.service
        .set_beatmap_available(f.alice, room_id, true, Fixture::t(1))
        .await
        .unwrap();
    f.service
        .player_no_map(f.alice, room_id, Fixture::t(1))
        .await
        .unwrap();
    let full = f.service.get_full_room(f.alice, room_id).await.unwrap();
    assert!(!full.player(f.alice).unwrap().has_beatmap);

    // Countdown: rejected without mutation.
    f.join_ready(room_id, f.bob, 2).await;
    f.service
        .set_beatmap_available(f.alice, room_id, true, Fixture::t(2))
        .await
        .unwrap();
    f.service
        .set_ready(f.alice, room_id, true, Fixture::t(2))
        .await
        .unwrap();
    f.service
        .start_match(f.alice, room_id, Fixture::t(3))
        .await
        .unwrap();
    assert!(matches!(
        f.service.player_no_map(f.bob, room_id, Fixture::t(3)).await,
        Err(MultiplayerError::InvalidTransition(_))
    ));
    let full = f.service.get_full_room(f.alice, room_id).await.unwrap();
    let bob = full.player(f.bob).unwrap();
    assert!(bob.has_beatmap);
    assert_eq!(bob.readiness, nagoya_domain::Readiness::Ready);

    // Playing: a terminal slot reporting no-map is rejected without
    // mutation (previously has_beatmap was cleared before validation).
    assert!(f.service.begin_play(room_id, Fixture::t(3)).await.unwrap());
    f.service
        .player_finished(f.alice, room_id, Fixture::t(4))
        .await
        .unwrap();
    assert!(matches!(
        f.service
            .player_no_map(f.alice, room_id, Fixture::t(4))
            .await,
        Err(MultiplayerError::InvalidTransition(_))
    ));
    let full = f.service.get_full_room(f.alice, room_id).await.unwrap();
    let alice = full.player(f.alice).unwrap();
    assert!(alice.has_beatmap);
    assert_eq!(alice.readiness, nagoya_domain::Readiness::Finished);

    // Playing: a playing slot becomes NoMap (terminal) and the match
    // finalizes once every slot is terminal.
    let result = f
        .service
        .player_no_map(f.bob, room_id, Fixture::t(5))
        .await
        .unwrap()
        .expect("match finalizes when all slots are terminal");
    assert_eq!(result.entries.len(), 2);
    let bob_entry = result.entries.iter().find(|e| e.user_id == f.bob).unwrap();
    assert_eq!(bob_entry.readiness, nagoya_domain::Readiness::NoMap);

    // Results: rejected without mutation.
    assert!(matches!(
        f.service
            .player_no_map(f.alice, room_id, Fixture::t(6))
            .await,
        Err(MultiplayerError::InvalidTransition(_))
    ));
    let full = f.service.get_full_room(f.alice, room_id).await.unwrap();
    assert_eq!(
        full.player(f.alice).unwrap().readiness,
        nagoya_domain::Readiness::Finished
    );
}

#[tokio::test]
async fn all_players_loaded_is_released_once_per_round() {
    let f = Fixture::new().await;
    let room_id = f.room_with_beatmap().await;
    f.drive_to_playing(room_id).await;
    f.router.register_session(SessionId(1), f.alice);
    f.router.register_session(SessionId(2), f.bob);

    f.service
        .set_loaded(f.alice, room_id, Fixture::t(10))
        .await
        .unwrap();
    f.service
        .set_loaded(f.bob, room_id, Fixture::t(10))
        .await
        .unwrap();
    let (events, _) = f.router.drain(SessionId(1));
    let releases = events
        .iter()
        .filter(|e| {
            matches!(
                e,
                nagoya_multiplayer::MultiplayerEvent::AllPlayersLoaded { .. }
            )
        })
        .count();
    assert_eq!(releases, 1);

    // A duplicate load report (C52) does not re-release the barrier.
    f.service
        .set_loaded(f.bob, room_id, Fixture::t(11))
        .await
        .unwrap();
    let (events, _) = f.router.drain(SessionId(1));
    let releases = events
        .iter()
        .filter(|e| {
            matches!(
                e,
                nagoya_multiplayer::MultiplayerEvent::AllPlayersLoaded { .. }
            )
        })
        .count();
    assert_eq!(releases, 0);
}

#[tokio::test]
async fn departure_reevaluates_the_loading_barrier() {
    let f = Fixture::new().await;
    let room_id = f.room_with_beatmap().await;
    // Three players: alice (host), bob and carol.
    f.join_ready(room_id, f.bob, 2).await;
    f.join_ready(room_id, f.carol, 2).await;
    f.service
        .set_beatmap_available(f.alice, room_id, true, Fixture::t(2))
        .await
        .unwrap();
    f.service
        .set_ready(f.alice, room_id, true, Fixture::t(2))
        .await
        .unwrap();
    f.service
        .start_match(f.alice, room_id, Fixture::t(3))
        .await
        .unwrap();
    assert!(f.service.begin_play(room_id, Fixture::t(3)).await.unwrap());
    f.router.register_session(SessionId(1), f.alice);
    f.router.register_session(SessionId(2), f.bob);

    // Alice and bob load; carol still waits, so no release yet.
    f.service
        .set_loaded(f.alice, room_id, Fixture::t(10))
        .await
        .unwrap();
    f.service
        .set_loaded(f.bob, room_id, Fixture::t(10))
        .await
        .unwrap();
    let (events, _) = f.router.drain(SessionId(1));
    assert!(!events.iter().any(|e| matches!(
        e,
        nagoya_multiplayer::MultiplayerEvent::AllPlayersLoaded { .. }
    )));

    // Carol departs mid-play: the survivors' barrier is re-evaluated
    // and released exactly once for both of them.
    f.service
        .leave_room(f.carol, room_id, Fixture::t(11))
        .await
        .unwrap();
    for session in [SessionId(1), SessionId(2)] {
        let (events, _) = f.router.drain(session);
        let releases = events
            .iter()
            .filter(|e| {
                matches!(
                    e,
                    nagoya_multiplayer::MultiplayerEvent::AllPlayersLoaded { .. }
                )
            })
            .count();
        assert_eq!(releases, 1, "session {session:?} gets one release");
    }

    // No duplicate release on further load reports.
    f.service
        .set_loaded(f.alice, room_id, Fixture::t(12))
        .await
        .unwrap();
    let (events, _) = f.router.drain(SessionId(1));
    assert!(!events.iter().any(|e| matches!(
        e,
        nagoya_multiplayer::MultiplayerEvent::AllPlayersLoaded { .. }
    )));
}

// --- duplicate events --------------------------------------------------------

#[tokio::test]
async fn duplicate_score_and_terminal_reports_are_idempotent() {
    let f = Fixture::new().await;
    let room_id = f.room_with_beatmap().await;
    f.drive_to_playing(room_id).await;

    f.router.register_session(SessionId(1), f.alice);
    f.router.register_session(SessionId(2), f.bob);

    // Duplicate exact score: accepted but no second event.
    f.service
        .submit_score(f.alice, room_id, Fixture::score(1000, 0.5), Fixture::t(10))
        .await
        .unwrap();
    f.service
        .submit_score(f.alice, room_id, Fixture::score(1000, 0.5), Fixture::t(10))
        .await
        .unwrap();
    let (events, _) = f.router.drain(SessionId(2));
    let score_events = events
        .iter()
        .filter(|e| matches!(e, nagoya_multiplayer::MultiplayerEvent::ScoreUpdated { .. }))
        .count();
    assert_eq!(score_events, 1);

    // Duplicate terminal report: idempotent, no double finalize.
    f.service
        .player_finished(f.alice, room_id, Fixture::t(11))
        .await
        .unwrap();
    f.service
        .player_finished(f.alice, room_id, Fixture::t(11))
        .await
        .unwrap();
    let result = f
        .service
        .player_finished(f.bob, room_id, Fixture::t(11))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(result.entries.len(), 2);
    // Exactly one persisted result.
    assert_eq!(
        f.service
            .room_match_results(room_id, 10)
            .await
            .unwrap()
            .len(),
        1
    );

    // Conflicting terminal state rejected.
    // (bob is already Finished; reporting Failed now is invalid.)
    // Note: phase is Results now, so this is an InvalidTransition.
    assert!(matches!(
        f.service
            .player_failed(f.bob, room_id, Fixture::t(12))
            .await,
        Err(MultiplayerError::InvalidTransition(_))
    ));
}

#[tokio::test]
async fn invalid_scores_are_rejected() {
    let f = Fixture::new().await;
    let room_id = f.room_with_beatmap().await;
    f.drive_to_playing(room_id).await;

    let nan = SlotScore {
        accuracy: f64::NAN,
        ..Fixture::score(1, 1.0)
    };
    assert!(matches!(
        f.service
            .submit_score(f.alice, room_id, nan, Fixture::t(10))
            .await,
        Err(MultiplayerError::InvalidScore)
    ));
    let over = SlotScore {
        accuracy: 1.5,
        ..Fixture::score(1, 1.0)
    };
    assert!(matches!(
        f.service
            .submit_score(f.alice, room_id, over, Fixture::t(10))
            .await,
        Err(MultiplayerError::InvalidScore)
    ));
}

// --- score collection and results ---------------------------------------------

#[tokio::test]
async fn placements_follow_the_win_condition() {
    let f = Fixture::new().await;
    let room_id = f.room_with_beatmap().await;
    // Accuracy win condition.
    let mut settings = RoomSettings::new("acc".to_owned());
    settings.win_condition = WinCondition::Accuracy;
    f.service
        .update_settings(f.alice, room_id, settings, Fixture::t(1))
        .await
        .unwrap();
    // Re-select beatmap after settings change (settings replaced it).
    f.service
        .select_beatmap(
            f.alice,
            room_id,
            Some(BeatmapId::new(75).unwrap()),
            Fixture::t(1),
        )
        .await
        .unwrap();
    f.drive_to_playing(room_id).await;

    // Bob has the higher score but lower accuracy; alice wins on accuracy.
    f.service
        .submit_score(
            f.alice,
            room_id,
            Fixture::score(100_000, 0.99),
            Fixture::t(10),
        )
        .await
        .unwrap();
    f.service
        .submit_score(
            f.bob,
            room_id,
            Fixture::score(900_000, 0.90),
            Fixture::t(10),
        )
        .await
        .unwrap();
    f.service
        .player_finished(f.alice, room_id, Fixture::t(11))
        .await
        .unwrap();
    let result = f
        .service
        .player_finished(f.bob, room_id, Fixture::t(11))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(result.entries[0].user_id, f.alice);
    assert_eq!(result.entries[1].user_id, f.bob);
}

#[tokio::test]
async fn leaving_mid_play_forfeits_and_finalizes() {
    let f = Fixture::new().await;
    let room_id = f.room_with_beatmap().await;
    f.drive_to_playing(room_id).await;

    f.service
        .submit_score(
            f.alice,
            room_id,
            Fixture::score(500_000, 0.99),
            Fixture::t(10),
        )
        .await
        .unwrap();
    f.service
        .submit_score(
            f.bob,
            room_id,
            Fixture::score(300_000, 0.90),
            Fixture::t(10),
        )
        .await
        .unwrap();

    // Bob leaves mid-play: forfeit retained on the room. Alice is still
    // playing, so the match does NOT finalize yet.
    let outcome = f
        .service
        .leave_room(f.bob, room_id, Fixture::t(11))
        .await
        .unwrap();
    assert!(outcome.match_result.is_none());
    assert_eq!(f.service.user_room(f.bob), None);

    // When alice finishes, the match finalizes with both entries:
    // bob's forfeit (Failed, with his last live score) is included.
    let result = f
        .service
        .player_finished(f.alice, room_id, Fixture::t(12))
        .await
        .unwrap()
        .expect("match finalizes when all remaining players are terminal");
    assert_eq!(result.entries.len(), 2);
    let bob_entry = result.entries.iter().find(|e| e.user_id == f.bob).unwrap();
    assert_eq!(bob_entry.readiness, nagoya_domain::Readiness::Failed);
    assert_eq!(bob_entry.score.unwrap().total_score, 300_000);
    let alice_entry = result
        .entries
        .iter()
        .find(|e| e.user_id == f.alice)
        .unwrap();
    assert_eq!(alice_entry.placement, 1);
    assert_eq!(bob_entry.placement, 2);
}

#[tokio::test]
async fn last_mid_play_departure_still_persists_the_result() {
    let f = Fixture::new().await;
    // Solo room: alice alone.
    let room_id = f
        .service
        .create_room(
            f.alice,
            RoomSettings::new("solo play".to_owned()),
            Fixture::t(0),
        )
        .await
        .unwrap()
        .id;
    f.service
        .select_beatmap(
            f.alice,
            room_id,
            Some(BeatmapId::new(75).unwrap()),
            Fixture::t(1),
        )
        .await
        .unwrap();
    f.service
        .set_beatmap_available(f.alice, room_id, true, Fixture::t(1))
        .await
        .unwrap();
    f.service
        .set_ready(f.alice, room_id, true, Fixture::t(1))
        .await
        .unwrap();
    f.service
        .start_match(f.alice, room_id, Fixture::t(2))
        .await
        .unwrap();
    assert!(f.service.begin_play(room_id, Fixture::t(2)).await.unwrap());
    f.service
        .submit_score(f.alice, room_id, Fixture::score(1000, 0.9), Fixture::t(3))
        .await
        .unwrap();

    // The final player leaves mid-play: the forfeit result is
    // persisted BEFORE the room is removed (previously the empty-room
    // early return skipped finalization entirely).
    let outcome = f
        .service
        .leave_room(f.alice, room_id, Fixture::t(4))
        .await
        .unwrap();
    assert!(outcome.room_closed);
    let result = outcome
        .match_result
        .expect("final mid-play departure persists a result");
    assert_eq!(result.entries.len(), 1);
    assert_eq!(result.entries[0].user_id, f.alice);
    assert_eq!(
        result.entries[0].readiness,
        nagoya_domain::Readiness::Failed
    );
    assert_eq!(result.entries[0].score.unwrap().total_score, 1000);
    assert!(result.started_at.unix() <= result.ended_at.unix());
    assert_eq!(f.service.room_count(), 0);

    // The result row is durable.
    let results = f.service.room_match_results(room_id, 10).await.unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].entries.len(), 1);
    let user_results = f.service.user_match_results(f.alice, 10).await.unwrap();
    assert_eq!(user_results.len(), 1);
}

#[tokio::test]
async fn abort_match_returns_to_idle_without_result() {
    let f = Fixture::new().await;
    let room_id = f.room_with_beatmap().await;
    f.drive_to_playing(room_id).await;
    f.service
        .abort_match(f.alice, room_id, Fixture::t(10))
        .await
        .unwrap();
    let full = f.service.get_full_room(f.alice, room_id).await.unwrap();
    assert_eq!(full.phase, nagoya_domain::MatchPhase::Idle);
    assert!(f
        .service
        .room_match_results(room_id, 10)
        .await
        .unwrap()
        .is_empty());
    // Players kept their slots.
    assert_eq!(full.player_count(), 2);
}

// --- room cleanup ---------------------------------------------------------------

#[tokio::test]
async fn cleanup_closes_rooms_idle_past_max_age() {
    let f = Fixture::with_config(MultiplayerConfig {
        max_room_age_seconds: 100,
        ..MultiplayerConfig::default()
    })
    .await;
    let room_id = f
        .service
        .create_room(f.alice, RoomSettings::new("old".to_owned()), Fixture::t(0))
        .await
        .unwrap()
        .id;
    let report = f.service.cleanup(Fixture::t(50)).await.unwrap();
    assert_eq!(report.closed_rooms, 0);
    let report = f.service.cleanup(Fixture::t(101)).await.unwrap();
    assert_eq!(report.closed_rooms, 1);
    assert_eq!(f.service.room_count(), 0);
    assert_eq!(f.service.user_room(f.alice), None);
    let _ = room_id;
}

#[tokio::test]
async fn room_capacity_is_bounded() {
    let f = Fixture::with_config(MultiplayerConfig {
        max_rooms: 2,
        create_capacity: 100,
        ..MultiplayerConfig::default()
    })
    .await;
    f.service
        .create_room(f.alice, RoomSettings::new("a".to_owned()), Fixture::t(0))
        .await
        .unwrap();
    f.service
        .create_room(f.bob, RoomSettings::new("b".to_owned()), Fixture::t(0))
        .await
        .unwrap();
    assert!(matches!(
        f.service
            .create_room(f.carol, RoomSettings::new("c".to_owned()), Fixture::t(0))
            .await,
        Err(MultiplayerError::CapacityReached)
    ));
}

// --- slots ----------------------------------------------------------------------

#[tokio::test]
async fn slot_lock_move_kick_and_transfer() {
    let f = Fixture::new().await;
    let room_id = f.room_with_beatmap().await;

    // Lock slot 5; carol cannot join into it (joins take the first open
    // slot, so lock slot 1 to force the effect).
    f.service
        .set_slot_locked(f.alice, room_id, 1, true, Fixture::t(1))
        .await
        .unwrap();
    let join = f
        .service
        .join_room(f.bob, room_id, None, Fixture::t(1))
        .await
        .unwrap();
    assert_eq!(join.slot, 2); // slot 1 is locked

    // Cannot lock an occupied slot or the host's own slot.
    assert!(matches!(
        f.service
            .set_slot_locked(f.alice, room_id, 0, true, Fixture::t(1))
            .await,
        Err(MultiplayerError::Forbidden(_))
    ));
    assert!(matches!(
        f.service
            .set_slot_locked(f.alice, room_id, 2, true, Fixture::t(1))
            .await,
        Err(MultiplayerError::Forbidden(_))
    ));

    // Move bob to slot 3.
    f.service
        .move_to_slot(f.bob, room_id, 3, Fixture::t(2))
        .await
        .unwrap();
    let full = f.service.get_full_room(f.alice, room_id).await.unwrap();
    assert_eq!(full.slot_of(f.bob), Some(3));
    // Move onto an occupied slot rejected.
    assert!(matches!(
        f.service
            .move_to_slot(f.bob, room_id, 0, Fixture::t(2))
            .await,
        Err(MultiplayerError::Forbidden(_))
    ));

    // Transfer host to bob.
    f.service
        .transfer_host(f.alice, room_id, f.bob, Fixture::t(3))
        .await
        .unwrap();
    assert_eq!(
        f.service
            .get_full_room(f.alice, room_id)
            .await
            .unwrap()
            .host,
        f.bob
    );

    // The new host kicks alice.
    f.service
        .kick_player(f.bob, room_id, f.alice, Fixture::t(4))
        .await
        .unwrap();
    assert_eq!(f.service.user_room(f.alice), None);
    assert_eq!(
        f.service
            .get_full_room(f.bob, room_id)
            .await
            .unwrap()
            .player_count(),
        1
    );
}

#[tokio::test]
async fn room_full_when_all_slots_occupied_or_locked() {
    let f = Fixture::with_config(MultiplayerConfig {
        join_capacity: 100,
        ..MultiplayerConfig::default()
    })
    .await;
    let room_id = f
        .service
        .create_room(f.alice, RoomSettings::new("full".to_owned()), Fixture::t(0))
        .await
        .unwrap()
        .id;
    // Lock every slot except 0 (host) and 1.
    for slot in 2..16u8 {
        f.service
            .set_slot_locked(f.alice, room_id, slot, true, Fixture::t(0))
            .await
            .unwrap();
    }
    f.service
        .join_room(f.bob, room_id, None, Fixture::t(1))
        .await
        .unwrap();
    assert!(matches!(
        f.service
            .join_room(f.carol, room_id, None, Fixture::t(1))
            .await,
        Err(MultiplayerError::RoomFull)
    ));
}

// --- chat ------------------------------------------------------------------------

#[tokio::test]
async fn room_chat_persists_delivers_and_prunes() {
    let f = Fixture::with_config(MultiplayerConfig {
        chat_history_limit: 3,
        chat_capacity: 100,
        ..MultiplayerConfig::default()
    })
    .await;
    let room_id = f.room_with_beatmap().await;
    f.service
        .join_room(f.bob, room_id, None, Fixture::t(1))
        .await
        .unwrap();
    f.router.register_session(SessionId(1), f.alice);
    f.router.register_session(SessionId(2), f.bob);

    for i in 0..5 {
        f.service
            .send_chat(f.alice, room_id, &format!("msg {i}"), Fixture::t(2 + i))
            .await
            .unwrap();
    }
    // Both participants received all five live events.
    let (events, _) = f.router.drain(SessionId(2));
    let chat_events = events
        .iter()
        .filter(|e| matches!(e, nagoya_multiplayer::MultiplayerEvent::ChatMessage { .. }))
        .count();
    assert_eq!(chat_events, 5);

    // History is pruned to the newest 3.
    let history = f
        .service
        .chat_history(f.bob, room_id, 10, None)
        .await
        .unwrap();
    assert_eq!(history.len(), 3);
    assert_eq!(history[0].content, "msg 2");
    assert_eq!(history[2].content, "msg 4");

    // Empty and over-long messages rejected.
    assert!(matches!(
        f.service
            .send_chat(f.alice, room_id, "   ", Fixture::t(10))
            .await,
        Err(MultiplayerError::Empty)
    ));
    let long = "x".repeat(501);
    assert!(matches!(
        f.service
            .send_chat(f.alice, room_id, &long, Fixture::t(10))
            .await,
        Err(MultiplayerError::TooLong { .. })
    ));
}

#[tokio::test]
async fn chat_history_survives_service_restart() {
    let f = Fixture::new().await;
    let room_id = f.room_with_beatmap().await;
    f.service
        .send_chat(f.alice, room_id, "persisted", Fixture::t(1))
        .await
        .unwrap();

    // A new service instance over the same storage sees the history.
    let router2 = Arc::new(MultiplayerRouter::new());
    let service2 = MultiplayerService::new(
        f.storage.clone(),
        f.storage.clone(),
        router2,
        MultiplayerConfig::default(),
    );
    // Room state is ephemeral: the room itself is gone after restart...
    assert!(matches!(
        service2.chat_history(f.alice, room_id, 10, None).await,
        Err(MultiplayerError::NotFound)
    ));
    // ...but the durable chat rows remain in the repository.
    let messages = f
        .storage
        .room_chat_messages(room_id, 10, None)
        .await
        .unwrap();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].content, "persisted");
}

// --- discovery filtering ----------------------------------------------------------

#[tokio::test]
async fn discovery_filters_by_ruleset_and_query() {
    let f = Fixture::with_config(MultiplayerConfig {
        create_capacity: 100,
        ..MultiplayerConfig::default()
    })
    .await;
    let mut s1 = RoomSettings::new("osu room".to_owned());
    s1.ruleset = nagoya_domain::Ruleset::Osu;
    let mut s2 = RoomSettings::new("mania room".to_owned());
    s2.ruleset = nagoya_domain::Ruleset::Mania;
    f.service
        .create_room(f.alice, s1, Fixture::t(0))
        .await
        .unwrap();
    f.service
        .create_room(f.bob, s2, Fixture::t(0))
        .await
        .unwrap();

    let all = f
        .service
        .list_rooms(f.carol, &RoomFilter::default())
        .await
        .unwrap();
    assert_eq!(all.len(), 2);

    let mania = f
        .service
        .list_rooms(
            f.carol,
            &RoomFilter {
                ruleset: Some(nagoya_domain::Ruleset::Mania),
                query: None,
                limit: 0,
                kind: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(mania.len(), 1);
    assert_eq!(mania[0].name, "mania room");

    let query = f
        .service
        .list_rooms(
            f.carol,
            &RoomFilter {
                ruleset: None,
                query: Some("OSU".to_owned()),
                limit: 0,
                kind: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(query.len(), 1);
    assert_eq!(query[0].name, "osu room");
}

// --- pending result retry -----------------------------------------------------------

/// A repository wrapper that fails the first `record_match_result`
/// call, to exercise the pending-result retry path.
struct FailOnceRepository {
    inner: Arc<MemoryStorage>,
    fail_next: std::sync::atomic::AtomicBool,
}

#[async_trait::async_trait]
impl MultiplayerRepository for FailOnceRepository {
    async fn record_match_result(
        &self,
        new: &NewMatchResult,
    ) -> Result<nagoya_domain::MatchResult, nagoya_core::StorageError> {
        if self
            .fail_next
            .swap(false, std::sync::atomic::Ordering::SeqCst)
        {
            return Err(nagoya_core::StorageError::Other(
                "injected failure".to_owned(),
            ));
        }
        self.inner.record_match_result(new).await
    }

    async fn find_match_result(
        &self,
        id: u64,
    ) -> Result<Option<nagoya_domain::MatchResult>, nagoya_core::StorageError> {
        self.inner.find_match_result(id).await
    }

    async fn list_room_match_results(
        &self,
        room_id: RoomId,
        limit: u32,
    ) -> Result<Vec<nagoya_domain::MatchResult>, nagoya_core::StorageError> {
        self.inner.list_room_match_results(room_id, limit).await
    }

    async fn list_user_match_results(
        &self,
        user_id: UserId,
        limit: u32,
    ) -> Result<Vec<nagoya_domain::MatchResult>, nagoya_core::StorageError> {
        self.inner.list_user_match_results(user_id, limit).await
    }

    async fn add_room_chat_message(
        &self,
        new: &nagoya_multiplayer::NewRoomChatMessage,
    ) -> Result<nagoya_domain::RoomChatMessage, nagoya_core::StorageError> {
        self.inner.add_room_chat_message(new).await
    }

    async fn room_chat_messages(
        &self,
        room_id: RoomId,
        limit: u32,
        since: Option<u64>,
    ) -> Result<Vec<nagoya_domain::RoomChatMessage>, nagoya_core::StorageError> {
        self.inner.room_chat_messages(room_id, limit, since).await
    }

    async fn prune_room_chat(
        &self,
        room_id: RoomId,
        keep: u64,
    ) -> Result<u64, nagoya_core::StorageError> {
        self.inner.prune_room_chat(room_id, keep).await
    }

    async fn delete_room_chat(&self, room_id: RoomId) -> Result<u64, nagoya_core::StorageError> {
        self.inner.delete_room_chat(room_id).await
    }

    async fn create_room_score_attempt(
        &self,
        new: &nagoya_multiplayer::NewRoomScoreAttempt,
        item_max_attempts: Option<u32>,
        room_max_attempts: Option<u32>,
    ) -> Result<bool, nagoya_core::StorageError> {
        self.inner
            .create_room_score_attempt(new, item_max_attempts, room_max_attempts)
            .await
    }

    async fn find_room_score_link(
        &self,
        token_id: u64,
    ) -> Result<Option<nagoya_multiplayer::RoomScoreLink>, nagoya_core::StorageError> {
        self.inner.find_room_score_link(token_id).await
    }

    async fn complete_room_score_link(
        &self,
        token_id: u64,
        score_id: nagoya_domain::ScoreId,
        passed: bool,
        accuracy: f64,
        total_score: i64,
        submitted_at: Timestamp,
    ) -> Result<nagoya_multiplayer::RoomScoreLink, nagoya_core::StorageError> {
        self.inner
            .complete_room_score_link(
                token_id,
                score_id,
                passed,
                accuracy,
                total_score,
                submitted_at,
            )
            .await
    }

    async fn room_score_links(
        &self,
        room_id: RoomId,
    ) -> Result<Vec<nagoya_multiplayer::RoomScoreLink>, nagoya_core::StorageError> {
        self.inner.room_score_links(room_id).await
    }

    async fn room_high_scores(
        &self,
        room_id: RoomId,
    ) -> Result<Vec<nagoya_multiplayer::PlaylistHighScore>, nagoya_core::StorageError> {
        self.inner.room_high_scores(room_id).await
    }

    async fn add_room_event(
        &self,
        new: &nagoya_multiplayer::NewRoomEvent,
    ) -> Result<nagoya_multiplayer::RoomEvent, nagoya_core::StorageError> {
        self.inner.add_room_event(new).await
    }

    async fn room_events(
        &self,
        room_id: RoomId,
        query: &nagoya_multiplayer::RoomEventQuery,
    ) -> Result<Vec<nagoya_multiplayer::RoomEvent>, nagoya_core::StorageError> {
        self.inner.room_events(room_id, query).await
    }

    async fn room_event_bounds(
        &self,
        room_id: RoomId,
    ) -> Result<(u64, u64), nagoya_core::StorageError> {
        self.inner.room_event_bounds(room_id).await
    }

    async fn room_playlist_game_started_event(
        &self,
        room_id: RoomId,
        playlist_item_id: u64,
    ) -> Result<Option<nagoya_multiplayer::RoomEvent>, nagoya_core::StorageError> {
        self.inner
            .room_playlist_game_started_event(room_id, playlist_item_id)
            .await
    }
}

#[tokio::test]
async fn failed_result_persistence_is_retained_and_retried_by_cleanup() {
    let storage = Arc::new(MemoryStorage::new());
    let accounts = AccountService::new(storage.clone(), AuthRateLimit::default());
    let alice = accounts
        .register("alice", MD5_OF_PASSWORD, CredentialKind::StableMd5Hex)
        .await
        .unwrap()
        .id;
    let repo = Arc::new(FailOnceRepository {
        inner: storage.clone(),
        fail_next: std::sync::atomic::AtomicBool::new(true),
    });
    let router = Arc::new(MultiplayerRouter::new());
    let service =
        MultiplayerService::new(repo, storage.clone(), router, MultiplayerConfig::default());

    let t = |s: i64| Timestamp::from_unix(1_000_000 + s);
    let room = service
        .create_room(alice, RoomSettings::new("retry".to_owned()), t(0))
        .await
        .unwrap();
    let room_id = room.id;
    service
        .select_beatmap(alice, room_id, Some(BeatmapId::new(75).unwrap()), t(1))
        .await
        .unwrap();
    service
        .set_beatmap_available(alice, room_id, true, t(1))
        .await
        .unwrap();
    service.set_ready(alice, room_id, true, t(1)).await.unwrap();
    service.start_match(alice, room_id, t(2)).await.unwrap();
    // Gateway-style immediate begin at the actual time.
    assert!(service.begin_play(room_id, t(2)).await.unwrap());
    service
        .submit_score(alice, room_id, Fixture::score(1000, 0.9), t(3))
        .await
        .unwrap();

    // The first persistence attempt fails: error returned, room in
    // Results, result retained as pending.
    let err = service
        .player_finished(alice, room_id, t(4))
        .await
        .unwrap_err();
    assert!(matches!(err, MultiplayerError::Storage(_)));
    let full = service.get_full_room(alice, room_id).await.unwrap();
    assert_eq!(full.phase, nagoya_domain::MatchPhase::Results);

    // Cleanup retries and flushes the pending result.
    let report = service.cleanup(t(5)).await.unwrap();
    assert_eq!(report.flushed_results, 1);
    assert_eq!(report.failed_result_flushes, 0);
    let results = service.room_match_results(room_id, 10).await.unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].entries.len(), 1);
}

// --- empty-room TTL cleanup ----------------------------------------------------

#[tokio::test]
async fn empty_room_ttl_cleanup_closes_a_room_left_empty() {
    let storage = Arc::new(MemoryStorage::new());
    let accounts = AccountService::new(storage.clone(), AuthRateLimit::default());
    let alice = accounts
        .register("alice", MD5_OF_PASSWORD, CredentialKind::StableMd5Hex)
        .await
        .unwrap()
        .id;
    let repo = Arc::new(FailOnceRepository {
        inner: storage.clone(),
        fail_next: std::sync::atomic::AtomicBool::new(true),
    });
    let router = Arc::new(MultiplayerRouter::new());
    let service =
        MultiplayerService::new(repo, storage.clone(), router, MultiplayerConfig::default());

    let t = |s: i64| Timestamp::from_unix(1_000_000 + s);
    let room = service
        .create_room(alice, RoomSettings::new("ttl".to_owned()), t(0))
        .await
        .unwrap();
    let room_id = room.id;
    service
        .select_beatmap(alice, room_id, Some(BeatmapId::new(75).unwrap()), t(1))
        .await
        .unwrap();
    service
        .set_beatmap_available(alice, room_id, true, t(1))
        .await
        .unwrap();
    service.set_ready(alice, room_id, true, t(1)).await.unwrap();
    service.start_match(alice, room_id, t(2)).await.unwrap();
    assert!(service.begin_play(room_id, t(2)).await.unwrap());
    service
        .submit_score(alice, room_id, Fixture::score(1000, 0.9), t(3))
        .await
        .unwrap();

    // The final mid-play departure fails to persist (injected
    // failure): the room is left empty and closed instead of removed,
    // with empty_since marking when it became empty.
    let err = service.leave_room(alice, room_id, t(4)).await.unwrap_err();
    assert!(matches!(err, MultiplayerError::Storage(_)));
    assert_eq!(service.room_count(), 1);
    let snapshot = service.get_room(alice, room_id).await.unwrap();
    assert_eq!(snapshot.state, nagoya_domain::RoomState::Closed);
    assert_eq!(snapshot.player_count, 0);

    // Before the empty TTL elapses, cleanup keeps the room (and
    // retries the pending result, which now succeeds).
    let report = service.cleanup(t(4 + 59)).await.unwrap();
    assert_eq!(report.closed_rooms, 0);
    assert_eq!(report.flushed_results, 1);
    assert_eq!(service.room_count(), 1);

    // At the TTL the empty-room cleanup closes the room.
    let report = service.cleanup(t(4 + 60)).await.unwrap();
    assert_eq!(report.closed_rooms, 1);
    assert_eq!(service.room_count(), 0);

    // The result was persisted by the retry.
    let results = service.room_match_results(room_id, 10).await.unwrap();
    assert_eq!(results.len(), 1);
}

#[tokio::test]
async fn invites_require_online_target_and_participant() {
    let f = Fixture::new().await;
    let room_id = f.room_with_beatmap().await;

    // Non-participant cannot invite.
    assert!(matches!(
        f.service
            .invite_player(f.carol, room_id, f.bob, Fixture::t(1))
            .await,
        Err(MultiplayerError::NotInRoom)
    ));
    // Offline target rejected.
    assert!(matches!(
        f.service
            .invite_player(f.alice, room_id, f.bob, Fixture::t(1))
            .await,
        Err(MultiplayerError::Forbidden(_))
    ));
    // Online target receives the invite event.
    f.router.register_session(SessionId(9), f.bob);
    f.service
        .invite_player(f.alice, room_id, f.bob, Fixture::t(1))
        .await
        .unwrap();
    let (events, _) = f.router.drain(SessionId(9));
    assert!(events
        .iter()
        .any(|e| matches!(e, nagoya_multiplayer::MultiplayerEvent::Invited { .. })));
}

// --- mods and teams -------------------------------------------------------------

#[tokio::test]
async fn freemod_and_team_settings_are_enforced() {
    let f = Fixture::new().await;
    let room_id = f.room_with_beatmap().await;

    // Non-freemod: only the host sets mods (room-wide).
    assert!(matches!(
        f.service
            .set_mods(
                f.alice,
                room_id,
                ModConfiguration::Stable { legacy_bits: 8 },
                Fixture::t(1)
            )
            .await,
        Ok(())
    ));
    f.service
        .join_room(f.bob, room_id, None, Fixture::t(1))
        .await
        .unwrap();
    assert!(matches!(
        f.service
            .set_mods(
                f.bob,
                room_id,
                ModConfiguration::Stable { legacy_bits: 4 },
                Fixture::t(1)
            )
            .await,
        Err(MultiplayerError::NotHost)
    ));

    // Teams rejected outside team-vs-team rooms.
    assert!(matches!(
        f.service
            .set_team(f.bob, room_id, Team::Blue, Fixture::t(1))
            .await,
        Err(MultiplayerError::Forbidden(_))
    ));

    // Enable team-vs-team + freemod; players set their own mods/teams.
    let mut settings = RoomSettings::new("test room".to_owned());
    settings.beatmap_id = Some(BeatmapId::new(75).unwrap());
    settings.team_mode = TeamMode::TeamVsTeam;
    settings.freemod = true;
    f.service
        .update_settings(f.alice, room_id, settings, Fixture::t(2))
        .await
        .unwrap();
    f.service
        .set_mods(
            f.bob,
            room_id,
            ModConfiguration::Lazer {
                acronyms: vec!["HD".to_owned()],
            },
            Fixture::t(2),
        )
        .await
        .unwrap();
    f.service
        .set_team(f.bob, room_id, Team::Blue, Fixture::t(2))
        .await
        .unwrap();
    let full = f.service.get_full_room(f.alice, room_id).await.unwrap();
    let bob = full.player(f.bob).unwrap();
    assert_eq!(bob.team, Team::Blue);
    assert_eq!(
        bob.mods,
        ModConfiguration::Lazer {
            acronyms: vec!["HD".to_owned()]
        }
    );
}
