//! Ephemeral presence state with bounded per-session event queues.
//!
//! Presence is **ephemeral** state (project requirements §9): it lives in
//! memory, is created at login and destroyed at logout. This service is
//! transport-agnostic — it emits domain [`PresenceEvent`]s which gateways
//! translate into protocol-specific packets. The core never sees Bancho
//! packet types (ADR-0001).

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

use tokio::sync::broadcast;

use nagoya_domain::{
    BeatmapId, ClientKind, ModConfiguration, Presence, RankingCategory, Ruleset, SessionId, User,
    UserAction, UserId, UserStats,
};

/// Maximum events queued per session before the oldest are dropped.
/// Bounded resource consumption (project requirements §17).
pub const MAXQUEUED_EVENTS: usize = 256;

/// A domain event about presence changes, delivered to other online
/// sessions' outboxes.
#[derive(Debug, Clone, PartialEq)]
pub enum PresenceEvent {
    /// A user came online (first session).
    UserJoined(UserId),
    /// A user went offline (last session ended).
    UserLeft(UserId),
    /// A user's status/presence changed.
    PresenceUpdated(UserId),
    /// A user's statistics changed.
    StatsUpdated(UserId),
}

/// A status update command, translated from client traffic by a gateway.
#[derive(Debug, Clone, PartialEq)]
pub struct StatusCommand {
    pub action: UserAction,
    pub info_text: String,
    pub map_md5: String,
    pub mods: ModConfiguration,
    pub ruleset: Ruleset,
    pub ranking_category: RankingCategory,
    pub map_id: Option<BeatmapId>,
}

#[derive(Debug)]
struct OnlineUser {
    presence: Presence,
    /// Per-session bounded outboxes.
    sessions: HashMap<SessionId, SessionOutbox>,
}

#[derive(Debug, Default)]
struct SessionOutbox {
    queue: VecDeque<PresenceEvent>,
    dropped: u64,
}

impl SessionOutbox {
    fn push(&mut self, event: PresenceEvent) {
        if self.queue.len() >= MAXQUEUED_EVENTS {
            self.queue.pop_front();
            self.dropped = self.dropped.saturating_add(1);
        }
        self.queue.push_back(event);
    }
}

#[derive(Debug, Default)]
struct Inner {
    online: HashMap<UserId, OnlineUser>,
}

/// The presence service. All state is in-memory and ephemeral.
#[derive(Debug)]
pub struct PresenceService {
    inner: Mutex<Inner>,
    /// Broadcast channel for transport-independent presence observers
    /// (v0.4.3: the Lazer metadata hub bridges stable presence through
    /// this channel). Bounded; slow observers observe `Lagged` and
    /// resynchronize from `online_users` (the stable session outboxes
    /// remain authoritative for Bancho poll delivery).
    events: broadcast::Sender<PresenceEvent>,
}

impl Default for PresenceService {
    fn default() -> Self {
        let (events, _receiver) = broadcast::channel(MAXQUEUED_EVENTS);
        Self {
            inner: Mutex::default(),
            events,
        }
    }
}

impl PresenceService {
    /// Create an empty presence service.
    pub fn new() -> Self {
        Self::default()
    }

    /// Subscribe to presence transitions for cross-gateway presence
    /// bridges (e.g., the Lazer metadata hub). Events are broadcast
    /// beyond the per-session Bancho outboxes; subscribers that lag
    /// resynchronize from [`PresenceService::online_users`].
    pub fn subscribe(&self) -> broadcast::Receiver<PresenceEvent> {
        self.events.subscribe()
    }

    /// Mark a session as online. Returns the user's presence snapshot.
    ///
    /// On a user's first session, `UserJoined` is broadcast to all other
    /// online sessions.
    pub fn sign_in(&self, session_id: SessionId, user: &User, _client: &ClientKind) -> Presence {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let entry = inner.online.entry(user.id).or_insert_with(|| OnlineUser {
            presence: Presence::new(user, Ruleset::Osu),
            sessions: HashMap::new(),
        });
        let first_session = entry.sessions.is_empty();
        entry.sessions.entry(session_id).or_default();
        let presence = entry.presence.clone();

        if first_session {
            let event = PresenceEvent::UserJoined(user.id);
            broadcast(&mut inner, user.id, event.clone());
            let _ = self.events.send(event);
        }
        presence
    }

    /// Mark a session as offline. When the user's last session ends,
    /// `UserLeft` is broadcast and the presence record is removed.
    pub fn sign_out(&self, session_id: SessionId, user_id: UserId) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut last_session = false;
        if let Some(entry) = inner.online.get_mut(&user_id) {
            entry.sessions.remove(&session_id);
            last_session = entry.sessions.is_empty();
        }
        if last_session {
            inner.online.remove(&user_id);
            let event = PresenceEvent::UserLeft(user_id);
            broadcast(&mut inner, user_id, event.clone());
            let _ = self.events.send(event);
        }
    }

    /// Apply a status update command and broadcast `PresenceUpdated` to
    /// all other online sessions.
    pub fn update_status(&self, user_id: UserId, command: &StatusCommand) -> Option<Presence> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let entry = inner.online.get_mut(&user_id)?;
        entry.presence.action = command.action;
        entry.presence.info_text = command.info_text.clone();
        entry.presence.map_md5 = command.map_md5.clone();
        entry.presence.mods = command.mods.clone();
        entry.presence.ruleset = command.ruleset;
        entry.presence.map_id = command.map_id;
        let snapshot = entry.presence.clone();
        let event = PresenceEvent::PresenceUpdated(user_id);
        broadcast(&mut inner, user_id, event.clone());
        let _ = self.events.send(event);
        Some(snapshot)
    }

    /// Update a user's displayed statistics and broadcast `StatsUpdated`.
    pub fn update_stats(&self, user_id: UserId, stats: UserStats) -> bool {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let Some(entry) = inner.online.get_mut(&user_id) else {
            return false;
        };
        entry.presence.stats = stats;
        let event = PresenceEvent::StatsUpdated(user_id);
        broadcast(&mut inner, user_id, event.clone());
        let _ = self.events.send(event);
        true
    }

    /// True when `session_id` is currently tracked as an online session of
    /// `user_id` (used by the gateway to restore persisted sessions after
    /// an in-memory restart without broadcasting a duplicate join).
    pub fn has_session(&self, user_id: UserId, session_id: SessionId) -> bool {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner
            .online
            .get(&user_id)
            .is_some_and(|entry| entry.sessions.contains_key(&session_id))
    }

    /// Snapshot of a user's presence, if online.
    pub fn get(&self, user_id: UserId) -> Option<Presence> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.online.get(&user_id).map(|e| e.presence.clone())
    }

    /// Snapshots of all online users (used to build login responses).
    pub fn online_users(&self) -> Vec<Presence> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.online.values().map(|e| e.presence.clone()).collect()
    }

    /// Number of online users.
    pub fn online_count(&self) -> usize {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.online.len()
    }

    /// Drain the event outbox of one session (gateway polling).
    ///
    /// Returns the queued events and the number of events dropped due to
    /// the bounded queue since the last drain.
    pub fn drain_events(&self, session_id: SessionId) -> (Vec<PresenceEvent>, u64) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        for entry in inner.online.values_mut() {
            if let Some(outbox) = entry.sessions.get_mut(&session_id) {
                let dropped = std::mem::take(&mut outbox.dropped);
                let events: Vec<_> = outbox.queue.drain(..).collect();
                return (events, dropped);
            }
        }
        (Vec::new(), 0)
    }
}

/// Enqueue an event into every online session except those of `actor`.
fn broadcast(inner: &mut Inner, actor: UserId, event: PresenceEvent) {
    for (user_id, entry) in inner.online.iter_mut() {
        if *user_id == actor {
            continue;
        }
        for outbox in entry.sessions.values_mut() {
            outbox.push(event.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nagoya_domain::{ClientPrivileges, CredentialKind, Timestamp, Username};

    fn user(id: i32, name: &str) -> User {
        User {
            id: UserId::new(id).unwrap(),
            username: Username::new(name).unwrap(),
            credential_kind: CredentialKind::StableMd5Hex,
            privileges: ClientPrivileges::player(),
            restricted: false,
            country_code: None,
            avatar_media_id: None,
            profile_cover_media_id: None,
            created_at: Timestamp::now(),
        }
    }

    fn cmd() -> StatusCommand {
        StatusCommand {
            action: UserAction::Playing,
            info_text: "playing".to_owned(),
            map_md5: "deadbeef".to_owned(),
            mods: ModConfiguration::stable_nomod(),
            ruleset: Ruleset::Osu,
            ranking_category: RankingCategory::Vanilla,
            map_id: BeatmapId::new(75),
        }
    }

    #[test]
    fn join_leave_broadcasts_to_others() {
        let svc = PresenceService::new();
        let alice = user(10, "alice");
        let bob = user(11, "bob");
        svc.sign_in(
            SessionId(1),
            &alice,
            &ClientKind::Stable {
                version: "b2024".to_owned(),
            },
        );
        svc.sign_in(
            SessionId(2),
            &bob,
            &ClientKind::Stable {
                version: "b2024".to_owned(),
            },
        );

        // Bob's outbox saw Alice join? No: Alice joined before Bob was
        // online. Alice's outbox sees Bob join.
        let (events, _) = svc.drain_events(SessionId(1));
        assert_eq!(events, vec![PresenceEvent::UserJoined(bob.id)]);

        svc.sign_out(SessionId(2), bob.id);
        let (events, _) = svc.drain_events(SessionId(1));
        assert_eq!(events, vec![PresenceEvent::UserLeft(bob.id)]);
        assert_eq!(svc.online_count(), 1);
    }

    #[test]
    fn status_updates_broadcast_and_apply() {
        let svc = PresenceService::new();
        let alice = user(10, "alice");
        let bob = user(11, "bob");
        svc.sign_in(
            SessionId(1),
            &alice,
            &ClientKind::Stable {
                version: "b2024".to_owned(),
            },
        );
        svc.sign_in(
            SessionId(2),
            &bob,
            &ClientKind::Stable {
                version: "b2024".to_owned(),
            },
        );
        svc.drain_events(SessionId(1));
        svc.drain_events(SessionId(2));

        let snapshot = svc.update_status(alice.id, &cmd()).unwrap();
        assert_eq!(snapshot.action, UserAction::Playing);
        assert_eq!(snapshot.map_id, BeatmapId::new(75));

        let (events, _) = svc.drain_events(SessionId(2));
        assert_eq!(events, vec![PresenceEvent::PresenceUpdated(alice.id)]);
        // The actor's own outbox does not receive the event.
        let (events, _) = svc.drain_events(SessionId(1));
        assert!(events.is_empty());
    }

    #[test]
    fn outbox_is_bounded() {
        let svc = PresenceService::new();
        let alice = user(10, "alice");
        let bob = user(11, "bob");
        svc.sign_in(
            SessionId(1),
            &alice,
            &ClientKind::Stable {
                version: "b2024".to_owned(),
            },
        );
        svc.sign_in(
            SessionId(2),
            &bob,
            &ClientKind::Stable {
                version: "b2024".to_owned(),
            },
        );
        svc.drain_events(SessionId(2));

        for _ in 0..(MAXQUEUED_EVENTS + 50) {
            svc.update_status(alice.id, &cmd());
        }
        let (events, dropped) = svc.drain_events(SessionId(2));
        assert_eq!(events.len(), MAXQUEUED_EVENTS);
        assert_eq!(dropped, 50);
    }

    #[test]
    fn has_session_tracks_each_session() {
        let svc = PresenceService::new();
        let alice = user(10, "alice");
        let kind = ClientKind::Stable {
            version: "b2024".to_owned(),
        };
        svc.sign_in(SessionId(1), &alice, &kind);
        assert!(svc.has_session(alice.id, SessionId(1)));
        assert!(!svc.has_session(alice.id, SessionId(2)));
        svc.sign_in(SessionId(2), &alice, &kind);
        assert!(svc.has_session(alice.id, SessionId(2)));
        svc.sign_out(SessionId(1), alice.id);
        assert!(!svc.has_session(alice.id, SessionId(1)));
        assert!(svc.has_session(alice.id, SessionId(2)));
    }

    #[test]
    fn multiple_sessions_keep_user_online_until_last_leaves() {
        let svc = PresenceService::new();
        let alice = user(10, "alice");
        let bob = user(11, "bob");
        let kind = ClientKind::Stable {
            version: "b2024".to_owned(),
        };
        svc.sign_in(SessionId(1), &alice, &kind);
        svc.sign_in(SessionId(2), &alice, &kind);
        svc.sign_in(SessionId(3), &bob, &kind);
        svc.drain_events(SessionId(3));

        svc.sign_out(SessionId(1), alice.id);
        // Alice still has session 2: no UserLeft broadcast.
        let (events, _) = svc.drain_events(SessionId(3));
        assert!(events.is_empty());
        assert_eq!(svc.online_count(), 2);

        svc.sign_out(SessionId(2), alice.id);
        let (events, _) = svc.drain_events(SessionId(3));
        assert_eq!(events, vec![PresenceEvent::UserLeft(alice.id)]);
        assert_eq!(svc.online_count(), 1);
    }
}
