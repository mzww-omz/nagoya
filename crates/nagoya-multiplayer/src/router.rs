//! Transport-independent multiplayer event routing with bounded
//! per-session queues.
//!
//! The router holds **only** ephemeral delivery state: which sessions
//! are online and their bounded outboxes. Room state, permission checks
//! and rate limiting live in [`crate::MultiplayerService`]; the router
//! never performs network or database operations, and never holds its
//! lock across an await point (all methods are synchronous).
//!
//! Delivery semantics mirror the social router (ADR-0008): online
//! recipients get one FIFO event per session; outboxes are bounded at
//! [`MAX_QUEUED_EVENTS`] with drop-oldest + counting; offline recipients
//! are reported in [`DeliveryReport::offline_users`]; chat message IDs
//! are never queued twice in one outbox.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use nagoya_domain::SlotScore;
use nagoya_domain::{
    MatchResult, PlaylistItem, Readiness, RoomChatMessage, RoomId, RoomSnapshot, SlotIndex,
    Timestamp, UserId,
};

/// Maximum events queued per session before the oldest are dropped.
pub const MAX_QUEUED_EVENTS: usize = 256;

/// A notification hook invoked (outside the router lock) after an event
/// was queued into a session's outbox. Gateways use it to wake a
/// push-based forwarder task (e.g. the lazer SignalR hub) without
/// polling; the router itself stays runtime-agnostic.
pub type NotifyHook = Arc<dyn Fn() + Send + Sync>;

/// A domain multiplayer event delivered to a session's outbox. Gateways
/// translate these into protocol-specific packets/JSON/hub invocations.
#[derive(Debug, Clone, PartialEq)]
pub enum MultiplayerEvent {
    /// A new room was created (delivered to lobby watchers).
    RoomCreated { room: RoomSnapshot },
    /// A room was closed (deleted or cleaned up).
    RoomClosed { room_id: RoomId, name: String },
    /// Room settings/beatmap/host changed; participants re-read the room.
    RoomUpdated { room: RoomSnapshot },
    /// A player joined a room.
    PlayerJoined {
        room_id: RoomId,
        user_id: UserId,
        username: String,
        slot: SlotIndex,
    },
    /// A player left (or was kicked from) a room.
    PlayerLeft {
        room_id: RoomId,
        user_id: UserId,
        slot: SlotIndex,
    },
    /// Host ownership migrated.
    HostChanged {
        room_id: RoomId,
        old_host: Option<UserId>,
        new_host: UserId,
    },
    /// A slot changed (ready/mods/team/lock/load/beatmap-availability);
    /// participants re-read the room for details.
    SlotUpdated { room_id: RoomId, slot: SlotIndex },
    /// The host started the match; the countdown is running.
    MatchCountdownStarted {
        room_id: RoomId,
        starts_at: Timestamp,
        countdown_id: u32,
    },
    /// A countdown was stopped before it elapsed.
    MatchCountdownStopped {
        room_id: RoomId,
        countdown_id: u32,
    },
    /// Play began (countdown elapsed).
    MatchStarted {
        room_id: RoomId,
        started_at: Timestamp,
    },
    /// Every playing slot finished loading the beatmap.
    AllPlayersLoaded { room_id: RoomId },
    /// The host aborted the countdown or play.
    MatchAborted { room_id: RoomId },
    /// A live score update during play.
    ScoreUpdated {
        room_id: RoomId,
        user_id: UserId,
        score: SlotScore,
    },
    /// A player reached a terminal play state.
    PlayerFinished {
        room_id: RoomId,
        user_id: UserId,
        readiness: Readiness,
    },
    /// All players reached terminal states; the result was persisted.
    MatchCompleted {
        room_id: RoomId,
        result: MatchResult,
    },
    /// The host returned the room to the lobby (results -> idle).
    ReturnedToLobby { room_id: RoomId },
    /// A room chat message.
    ChatMessage {
        message: RoomChatMessage,
        sender_name: String,
    },
    /// The recipient was kicked from a room.
    Kicked { room_id: RoomId, name: String },
    /// The recipient was invited to a room.
    Invited {
        room_id: RoomId,
        name: String,
        from: UserId,
        from_name: String,
    },
    /// A playlist item was added to a room.
    PlaylistItemAdded {
        room_id: RoomId,
        item: PlaylistItem,
    },
    /// A playlist item changed.
    PlaylistItemChanged {
        room_id: RoomId,
        item: PlaylistItem,
    },
    /// A playlist item was removed from a room.
    PlaylistItemRemoved {
        room_id: RoomId,
        item_id: u64,
    },
    /// A player rolled a random number in the room.
    Rolled {
        room_id: RoomId,
        user_id: UserId,
        max: u32,
        result: u32,
    },
}

impl MultiplayerEvent {
    /// The chat message ID for dedup purposes, when the event carries one.
    fn message_id(&self) -> Option<u64> {
        match self {
            Self::ChatMessage { message, .. } => Some(message.id),
            _ => None,
        }
    }
}

/// The outcome of a delivery attempt.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeliveryReport {
    /// Number of session outboxes the event was enqueued into.
    pub delivered_sessions: usize,
    /// Recipient users with no online session.
    pub offline_users: Vec<UserId>,
    /// Events dropped because recipient outboxes were full.
    pub dropped_queued: u64,
}

#[derive(Debug, Default)]
struct Outbox {
    queue: VecDeque<MultiplayerEvent>,
    dropped: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Push {
    Queued,
    Duplicate,
    QueuedWithDrop,
}

impl Outbox {
    fn push(&mut self, event: MultiplayerEvent) -> Push {
        if let Some(id) = event.message_id() {
            if self.queue.iter().any(|e| e.message_id() == Some(id)) {
                return Push::Duplicate;
            }
        }
        let mut result = Push::Queued;
        if self.queue.len() >= MAX_QUEUED_EVENTS {
            self.queue.pop_front();
            self.dropped = self.dropped.saturating_add(1);
            result = Push::QueuedWithDrop;
        }
        self.queue.push_back(event);
        result
    }
}

#[derive(Default)]
struct Inner {
    /// user ID -> session ID -> outbox
    by_user: HashMap<UserId, HashMap<nagoya_domain::SessionId, Outbox>>,
    /// session ID -> user ID (disconnect cleanup index)
    session_user: HashMap<nagoya_domain::SessionId, UserId>,
    /// Sessions watching room discovery (the stable `#lobby` /
    /// lazer room list). Bounded by the number of online sessions.
    lobby_watchers: HashMap<nagoya_domain::SessionId, UserId>,
    /// Optional wake-up hooks for push-based gateway forwarders.
    session_hooks: HashMap<nagoya_domain::SessionId, NotifyHook>,
}

/// The multiplayer event router. All state is ephemeral and in-memory.
#[derive(Default)]
pub struct MultiplayerRouter {
    inner: Mutex<Inner>,
}

impl MultiplayerRouter {
    /// Create an empty router.
    pub fn new() -> Self {
        Self::default()
    }

    /// Register an online session for a user (login / reconnect).
    pub fn register_session(&self, session_id: nagoya_domain::SessionId, user_id: UserId) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner
            .by_user
            .entry(user_id)
            .or_default()
            .entry(session_id)
            .or_default();
        inner.session_user.insert(session_id, user_id);
    }

    /// Register an online session together with a wake-up hook that is
    /// invoked (outside the router lock) whenever an event is queued
    /// into this session's outbox.
    pub fn register_session_with_hook(
        &self,
        session_id: nagoya_domain::SessionId,
        user_id: UserId,
        hook: NotifyHook,
    ) {
        self.register_session(session_id, user_id);
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.session_hooks.insert(session_id, hook);
    }

    /// Remove a session and its outbox (logout / disconnect cleanup).
    pub fn unregister_session(&self, session_id: nagoya_domain::SessionId) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.lobby_watchers.remove(&session_id);
        inner.session_hooks.remove(&session_id);
        if let Some(user_id) = inner.session_user.remove(&session_id) {
            if let Some(sessions) = inner.by_user.get_mut(&user_id) {
                sessions.remove(&session_id);
                if sessions.is_empty() {
                    inner.by_user.remove(&user_id);
                }
            }
        }
    }

    /// Mark a session as watching room discovery (lobby). Discovery
    /// events ([`MultiplayerEvent::RoomCreated`]/`RoomClosed`/public
    /// `RoomUpdated`) are delivered to watchers.
    pub fn watch_lobby(&self, session_id: nagoya_domain::SessionId, user_id: UserId) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.lobby_watchers.insert(session_id, user_id);
    }

    /// Stop watching room discovery.
    pub fn unwatch_lobby(&self, session_id: nagoya_domain::SessionId) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.lobby_watchers.remove(&session_id);
    }

    /// Enqueue a discovery event into the outboxes of all online lobby
    /// watchers (deduplicated per user: one copy per user, not per
    /// session, to bound lobby fanout).
    pub fn deliver_lobby(&self, event: MultiplayerEvent) -> DeliveryReport {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let inner = &mut *guard;
        let watchers: Vec<UserId> = inner.lobby_watchers.values().copied().collect();
        let mut report = DeliveryReport::default();
        let mut seen = std::collections::HashSet::new();
        let mut notified_sessions: Vec<nagoya_domain::SessionId> = Vec::new();
        for user_id in watchers {
            if !seen.insert(user_id) {
                continue;
            }
            match inner.by_user.get_mut(&user_id) {
                Some(sessions) if !sessions.is_empty() => {
                    for (session_id, outbox) in sessions.iter_mut() {
                        match outbox.push(event.clone()) {
                            Push::Queued => {
                                report.delivered_sessions += 1;
                                notified_sessions.push(*session_id);
                            }
                            Push::QueuedWithDrop => {
                                report.delivered_sessions += 1;
                                report.dropped_queued = report.dropped_queued.saturating_add(1);
                                notified_sessions.push(*session_id);
                            }
                            Push::Duplicate => {}
                        }
                    }
                }
                _ => report.offline_users.push(user_id),
            }
        }
        let hooks: Vec<NotifyHook> = notified_sessions
            .iter()
            .filter_map(|session_id| inner.session_hooks.get(session_id).cloned())
            .collect();
        drop(guard);
        for hook in hooks {
            hook();
        }
        report
    }

    /// Whether a user has at least one online session.
    pub fn is_online(&self, user_id: UserId) -> bool {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.by_user.contains_key(&user_id)
    }

    /// Enqueue an event into the outboxes of all online sessions of
    /// `recipients`.
    pub fn deliver(&self, recipients: &[UserId], event: MultiplayerEvent) -> DeliveryReport {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let inner = &mut *guard;
        let mut report = DeliveryReport::default();
        let mut notified_sessions: Vec<nagoya_domain::SessionId> = Vec::new();
        for user_id in recipients {
            match inner.by_user.get_mut(user_id) {
                Some(sessions) if !sessions.is_empty() => {
                    for (session_id, outbox) in sessions.iter_mut() {
                        match outbox.push(event.clone()) {
                            Push::Queued => {
                                report.delivered_sessions += 1;
                                notified_sessions.push(*session_id);
                            }
                            Push::QueuedWithDrop => {
                                report.delivered_sessions += 1;
                                report.dropped_queued = report.dropped_queued.saturating_add(1);
                                notified_sessions.push(*session_id);
                            }
                            Push::Duplicate => {}
                        }
                    }
                }
                _ => report.offline_users.push(*user_id),
            }
        }
        let hooks: Vec<NotifyHook> = notified_sessions
            .iter()
            .filter_map(|session_id| inner.session_hooks.get(session_id).cloned())
            .collect();
        drop(guard);
        for hook in hooks {
            hook();
        }
        report
    }

    /// Drain a session's outbox (gateway polling). Returns the queued
    /// events in FIFO order and the drop count since the last drain.
    pub fn drain(&self, session_id: nagoya_domain::SessionId) -> (Vec<MultiplayerEvent>, u64) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let Some(user_id) = inner.session_user.get(&session_id).copied() else {
            return (Vec::new(), 0);
        };
        let Some(sessions) = inner.by_user.get_mut(&user_id) else {
            return (Vec::new(), 0);
        };
        let Some(outbox) = sessions.get_mut(&session_id) else {
            return (Vec::new(), 0);
        };
        let dropped = std::mem::take(&mut outbox.dropped);
        let events: Vec<_> = outbox.queue.drain(..).collect();
        (events, dropped)
    }

    /// The number of queued events for a session (diagnostics/tests).
    pub fn queued_count(&self, session_id: nagoya_domain::SessionId) -> usize {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner
            .session_user
            .get(&session_id)
            .and_then(|user_id| inner.by_user.get(user_id))
            .and_then(|sessions| sessions.get(&session_id))
            .map(|outbox| outbox.queue.len())
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nagoya_domain::{RoomId, SessionId, Timestamp};

    fn uid(id: i32) -> UserId {
        UserId::new(id).unwrap()
    }

    fn chat(id: u64, room: u64, sender: i32) -> MultiplayerEvent {
        MultiplayerEvent::ChatMessage {
            message: RoomChatMessage {
                id,
                room_id: RoomId(room),
                sender_id: uid(sender),
                content: "hello".to_owned(),
                sent_at: Timestamp::from_unix(1000),
            },
            sender_name: "alice".to_owned(),
        }
    }

    #[test]
    fn deliver_reaches_all_online_sessions() {
        let router = MultiplayerRouter::new();
        router.register_session(SessionId(1), uid(10));
        router.register_session(SessionId(2), uid(10));
        router.register_session(SessionId(3), uid(11));
        let report = router.deliver(
            &[uid(10), uid(11)],
            MultiplayerEvent::MatchAborted { room_id: RoomId(1) },
        );
        assert_eq!(report.delivered_sessions, 3);
        assert!(report.offline_users.is_empty());
        assert_eq!(router.queued_count(SessionId(1)), 1);
        assert_eq!(router.queued_count(SessionId(2)), 1);
    }

    #[test]
    fn offline_recipients_are_reported() {
        let router = MultiplayerRouter::new();
        router.register_session(SessionId(1), uid(10));
        let report = router.deliver(
            &[uid(10), uid(11)],
            MultiplayerEvent::MatchAborted { room_id: RoomId(1) },
        );
        assert_eq!(report.delivered_sessions, 1);
        assert_eq!(report.offline_users, vec![uid(11)]);
    }

    #[test]
    fn outbox_is_bounded_and_drops_are_counted() {
        let router = MultiplayerRouter::new();
        router.register_session(SessionId(1), uid(10));
        for i in 0..(MAX_QUEUED_EVENTS as u64 + 50) {
            router.deliver(&[uid(10)], chat(i, 1, 99));
        }
        assert_eq!(router.queued_count(SessionId(1)), MAX_QUEUED_EVENTS);
        let (events, dropped) = router.drain(SessionId(1));
        assert_eq!(events.len(), MAX_QUEUED_EVENTS);
        assert_eq!(dropped, 50);
    }

    #[test]
    fn duplicate_chat_message_ids_are_not_queued_twice() {
        let router = MultiplayerRouter::new();
        router.register_session(SessionId(1), uid(10));
        router.deliver(&[uid(10)], chat(7, 1, 99));
        router.deliver(&[uid(10)], chat(7, 1, 99));
        assert_eq!(router.queued_count(SessionId(1)), 1);
    }

    #[test]
    fn unregister_cleans_up_session_state() {
        let router = MultiplayerRouter::new();
        router.register_session(SessionId(1), uid(10));
        router.deliver(&[uid(10)], chat(1, 1, 99));
        router.unregister_session(SessionId(1));
        assert!(!router.is_online(uid(10)));
        assert_eq!(router.queued_count(SessionId(1)), 0);
    }
}
