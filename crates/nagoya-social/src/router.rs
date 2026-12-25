//! Transport-independent message routing with bounded per-session
//! queues (milestone requirement §5).
//!
//! The router holds **only** ephemeral delivery state: which sessions
//! are online and their bounded outboxes. Persistence, permission
//! checks and rate limiting live in [`crate::SocialService`]; the
//! router never performs network or database operations, and never
//! holds its lock across an await point (all methods are synchronous
//! and hold the mutex only for in-memory queue manipulation).
//!
//! Delivery semantics (explicit, documented in `docs/compatibility.md`):
//!
//! - **Online recipients**: the event is enqueued once per session in
//!   FIFO order; the gateway drains the outbox on its next poll/pull.
//! - **Bounded queues**: when a session's outbox is full, the oldest
//!   event is dropped and the drop is counted (slow-consumer handling);
//!   the gateway can log/notify on a non-zero drop count.
//! - **Offline recipients**: nothing is enqueued; the sender's service
//!   call reports them in [`DeliveryReport::offline_users`]. The
//!   message remains in persistent history (where enabled) and is
//!   visible on the recipient's next history fetch.
//! - **Duplicate prevention**: an outbox never queues the same message
//!   ID twice, and the service deduplicates client UUIDs before
//!   routing, so a retried send cannot produce duplicate deliveries.
//! - **Ordering**: events are queued in the order `deliver_*` was
//!   called; message IDs are monotonic per channel, giving deterministic
//!   ordering for history and live delivery.

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

use nagoya_domain::{SessionId, UserId};

use crate::types::{ChannelId, ChatMessage, Notification, NotificationId};

/// Maximum events queued per session before the oldest are dropped.
/// Bounded resource consumption (project requirements §11).
pub const MAX_QUEUED_EVENTS: usize = 256;

/// A domain social event delivered to a session's outbox. Gateways
/// translate these into protocol-specific packets/JSON.
#[derive(Debug, Clone, PartialEq)]
pub enum SocialEvent {
    /// A channel message for a channel the recipient has joined.
    ChannelMessage {
        message: ChatMessage,
        channel_name: String,
        sender_name: String,
    },
    /// A direct message. `partner_id`/`partner_name` identify the
    /// conversation partner from the recipient's perspective.
    PrivateMessage {
        message: ChatMessage,
        partner_id: UserId,
        partner_name: String,
        sender_name: String,
    },
    /// A moderator kicked the recipient from a channel.
    KickedFromChannel {
        channel_id: ChannelId,
        channel_name: String,
    },
    /// A channel's member count changed (join/part/kick); gateways
    /// re-send channel info to affected clients.
    ChannelInfoUpdated {
        channel_id: ChannelId,
        name: String,
        topic: String,
        member_count: u64,
    },
    /// A user joined a channel. Delivered to the joining user's own
    /// sessions so gateways can push protocol-specific join events
    /// (lazer `chat.channel.join`, which populates the client's
    /// socket-side channel map; ppy/osu @ 88a1332 WebSocketChatClient).
    ChannelJoined {
        channel: crate::types::SocialChannel,
    },
    /// A persistent personal notification was created for this user
    /// (`NewPrivateNotificationEvent`, lazer notifications WebSocket
    /// `new` event). Gateways deliver the stored notification payload;
    /// it is also available through the REST bundle (reconnect catch-up).
    Notification { notification: Notification },
    /// A friend relationship was added by this user. Delivered to the
    /// acting user's own sessions so every connected client (browser
    /// realtime socket, additional tabs) converges on the same friend
    /// list without polling (v0.11.0).
    FriendAdded {
        friend_id: UserId,
        friend_name: String,
    },
    /// A friend relationship was removed by this user (v0.11.0; see
    /// [`SocialEvent::FriendAdded`]).
    FriendRemoved { friend_id: UserId },
    /// Notifications were marked read (one or all). Delivered to the
    /// acting user's sessions so other connected clients update read
    /// state and the unread count without polling (v0.11.0). Gateways
    /// with their own read-state flow (the lazer client) ignore it.
    NotificationsRead {
        ids: Vec<u64>,
        unread_count: u64,
    },
}

impl SocialEvent {
    /// The dedup key for queue de-duplication (kind tag + id), when the
    /// event carries one.
    fn dedup_key(&self) -> Option<(u8, u64)> {
        match self {
            Self::ChannelMessage { message, .. } | Self::PrivateMessage { message, .. } => {
                Some((0, message.id.0))
            }
            Self::Notification { notification } => Some((1, notification.id.0)),
            Self::KickedFromChannel { .. }
            | Self::ChannelInfoUpdated { .. }
            | Self::ChannelJoined { .. }
            | Self::FriendAdded { .. }
            | Self::FriendRemoved { .. }
            | Self::NotificationsRead { .. } => None,
        }
    }
}

/// The outcome of a delivery attempt.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeliveryReport {
    /// Number of session outboxes the event was enqueued into.
    pub delivered_sessions: usize,
    /// Recipient users with no online session (message waits in
    /// persistent history where enabled).
    pub offline_users: Vec<UserId>,
    /// Events dropped because recipient outboxes were full
    /// (slow consumers).
    pub dropped_queued: u64,
}

/// Bounded memory of recently delivered notification IDs per session
/// outbox, so an idempotent notification-creation retry cannot push the
/// same notification event twice to an online listener.
const SEEN_NOTIFICATIONS_LIMIT: usize = 128;

#[derive(Debug, Default)]
struct Outbox {
    queue: VecDeque<SocialEvent>,
    /// Cumulative drops since the last drain (gateway warning signal).
    dropped: u64,
    /// Recently delivered notification IDs (bounded).
    seen_notifications: VecDeque<NotificationId>,
}

/// The result of pushing one event into an outbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Push {
    Queued,
    /// Same message ID already queued (duplicate delivery prevented).
    Duplicate,
    /// Queued, but the oldest event was dropped to make room.
    QueuedWithDrop,
}

impl Outbox {
    fn push(&mut self, event: SocialEvent) -> Push {
        // Duplicate delivery prevention: never queue the same message /
        // notification ID twice in one outbox.
        if let Some(id) = event.dedup_key() {
            if self.queue.iter().any(|e| e.dedup_key() == Some(id)) {
                return Push::Duplicate;
            }
        }
        if let SocialEvent::Notification { notification } = &event {
            if self.seen_notifications.contains(&notification.id) {
                return Push::Duplicate;
            }
        }
        let mut result = Push::Queued;
        if self.queue.len() >= MAX_QUEUED_EVENTS {
            self.queue.pop_front();
            self.dropped = self.dropped.saturating_add(1);
            result = Push::QueuedWithDrop;
        }
        if let SocialEvent::Notification { notification } = &event {
            if self.seen_notifications.len() >= SEEN_NOTIFICATIONS_LIMIT {
                self.seen_notifications.pop_front();
            }
            self.seen_notifications.push_back(notification.id);
        }
        self.queue.push_back(event);
        result
    }
}

#[derive(Debug, Default)]
struct Inner {
    /// user ID -> session ID -> outbox
    by_user: HashMap<UserId, HashMap<SessionId, Outbox>>,
    /// session ID -> user ID (disconnect cleanup index)
    session_user: HashMap<SessionId, UserId>,
}

/// The message router. All state is ephemeral and in-memory.
#[derive(Debug, Default)]
pub struct MessageRouter {
    inner: Mutex<Inner>,
}

impl MessageRouter {
    /// Create an empty router.
    pub fn new() -> Self {
        Self::default()
    }

    /// Register an online session for a user (login / reconnect).
    pub fn register_session(&self, session_id: SessionId, user_id: UserId) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner
            .by_user
            .entry(user_id)
            .or_default()
            .entry(session_id)
            .or_default();
        inner.session_user.insert(session_id, user_id);
    }

    /// Remove a session and its outbox (logout / disconnect cleanup).
    /// Queued but undelivered events are discarded with the session.
    pub fn unregister_session(&self, session_id: SessionId) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(user_id) = inner.session_user.remove(&session_id) {
            if let Some(sessions) = inner.by_user.get_mut(&user_id) {
                sessions.remove(&session_id);
                if sessions.is_empty() {
                    inner.by_user.remove(&user_id);
                }
            }
        }
    }

    /// Whether a user has at least one online session.
    pub fn is_online(&self, user_id: UserId) -> bool {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.by_user.contains_key(&user_id)
    }

    /// Enqueue a channel message into the outboxes of all online
    /// sessions of `recipients`.
    pub fn deliver_channel_message(
        &self,
        message: &ChatMessage,
        channel_name: &str,
        sender_name: &str,
        recipients: &[UserId],
    ) -> DeliveryReport {
        let event = SocialEvent::ChannelMessage {
            message: message.clone(),
            channel_name: channel_name.to_owned(),
            sender_name: sender_name.to_owned(),
        };
        self.fanout(recipients, event)
    }

    /// Enqueue a private message into the outboxes of all online
    /// sessions of the `target` (the sender does not receive a server
    /// copy, matching the community-verified stable behavior; the
    /// sender's client renders its own message locally).
    pub fn deliver_private_message(
        &self,
        message: &ChatMessage,
        sender_id: UserId,
        sender_name: &str,
        target: UserId,
    ) -> DeliveryReport {
        let event = SocialEvent::PrivateMessage {
            message: message.clone(),
            partner_id: sender_id,
            partner_name: sender_name.to_owned(),
            sender_name: sender_name.to_owned(),
        };
        self.fanout(&[target], event)
    }

    /// Notify a user's sessions that they were kicked from a channel.
    pub fn deliver_kick(
        &self,
        target: UserId,
        channel_id: ChannelId,
        channel_name: &str,
    ) -> DeliveryReport {
        let event = SocialEvent::KickedFromChannel {
            channel_id,
            channel_name: channel_name.to_owned(),
        };
        self.fanout(&[target], event)
    }

    /// Notify members that a channel's info (member count) changed.
    pub fn deliver_channel_info(
        &self,
        channel_id: ChannelId,
        name: &str,
        topic: &str,
        member_count: u64,
        recipients: &[UserId],
    ) -> DeliveryReport {
        let event = SocialEvent::ChannelInfoUpdated {
            channel_id,
            name: name.to_owned(),
            topic: topic.to_owned(),
            member_count,
        };
        self.fanout(recipients, event)
    }

    /// Notify the joining user's sessions that they joined a channel
    /// (lazer `chat.channel.join` socket event; see
    /// [`SocialEvent::ChannelJoined`]).
    pub fn deliver_channel_joined(
        &self,
        channel: &crate::types::SocialChannel,
        user_id: UserId,
    ) -> DeliveryReport {
        let event = SocialEvent::ChannelJoined {
            channel: channel.clone(),
        };
        self.fanout(&[user_id], event)
    }

    /// Enqueue a persistent notification event into the recipient's
    /// online sessions (`NewPrivateNotificationEvent`).
    pub fn deliver_notification(
        &self,
        user_id: UserId,
        notification: Notification,
    ) -> DeliveryReport {
        self.fanout(&[user_id], SocialEvent::Notification { notification })
    }

    /// Notify a user's own sessions that they added a friend (v0.11.0).
    pub fn deliver_friend_added(
        &self,
        user_id: UserId,
        friend_id: UserId,
        friend_name: &str,
    ) -> DeliveryReport {
        self.fanout(
            &[user_id],
            SocialEvent::FriendAdded {
                friend_id,
                friend_name: friend_name.to_owned(),
            },
        )
    }

    /// Notify a user's own sessions that they removed a friend (v0.11.0).
    pub fn deliver_friend_removed(&self, user_id: UserId, friend_id: UserId) -> DeliveryReport {
        self.fanout(&[user_id], SocialEvent::FriendRemoved { friend_id })
    }

    /// Notify a user's own sessions that notifications were marked read
    /// (v0.11.0). `ids` lists the acknowledged notification IDs (empty
    /// for mark-all); `unread_count` is the authoritative remaining
    /// unread count after the update.
    pub fn deliver_notifications_read(
        &self,
        user_id: UserId,
        ids: Vec<u64>,
        unread_count: u64,
    ) -> DeliveryReport {
        self.fanout(
            &[user_id],
            SocialEvent::NotificationsRead { ids, unread_count },
        )
    }

    /// Re-insert events at the front of a session's outbox in their
    /// original order (used by the notifications socket to defer chat
    /// events until `chat.start` while delivering notification events
    /// immediately).
    pub fn requeue_front(&self, session_id: SessionId, events: Vec<SocialEvent>) {
        if events.is_empty() {
            return;
        }
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let Some(user_id) = inner.session_user.get(&session_id).copied() else {
            return;
        };
        let Some(outbox) = inner
            .by_user
            .get_mut(&user_id)
            .and_then(|sessions| sessions.get_mut(&session_id))
        else {
            return;
        };
        for event in events.into_iter().rev() {
            outbox.queue.push_front(event);
        }
        while outbox.queue.len() > MAX_QUEUED_EVENTS {
            outbox.queue.pop_front();
            outbox.dropped = outbox.dropped.saturating_add(1);
        }
    }

    fn fanout(&self, recipients: &[UserId], event: SocialEvent) -> DeliveryReport {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut report = DeliveryReport::default();
        for user_id in recipients {
            match inner.by_user.get_mut(user_id) {
                Some(sessions) if !sessions.is_empty() => {
                    for outbox in sessions.values_mut() {
                        match outbox.push(event.clone()) {
                            Push::Queued => report.delivered_sessions += 1,
                            Push::QueuedWithDrop => {
                                report.delivered_sessions += 1;
                                report.dropped_queued = report.dropped_queued.saturating_add(1);
                            }
                            Push::Duplicate => {}
                        }
                    }
                }
                _ => report.offline_users.push(*user_id),
            }
        }
        report
    }

    /// Drain a session's outbox (gateway polling). Returns the queued
    /// events in FIFO order and the number of events dropped due to the
    /// bounded queue since the last drain.
    pub fn drain(&self, session_id: SessionId) -> (Vec<SocialEvent>, u64) {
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
    pub fn queued_count(&self, session_id: SessionId) -> usize {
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
    use crate::types::{ChannelId, MessageId};
    use nagoya_domain::Timestamp;

    fn msg(id: u64, sender: i32) -> ChatMessage {
        ChatMessage {
            id: MessageId(id),
            channel_id: ChannelId(1),
            sender_id: UserId::new(sender).unwrap(),
            content: "hello".to_owned(),
            is_action: false,
            client_uuid: None,
            sent_at: Timestamp::now(),
        }
    }

    fn uid(id: i32) -> UserId {
        UserId::new(id).unwrap()
    }

    #[test]
    fn deliver_reaches_all_online_sessions_of_recipients() {
        let router = MessageRouter::new();
        router.register_session(SessionId(1), uid(10));
        router.register_session(SessionId(2), uid(10)); // second session of same user
        router.register_session(SessionId(3), uid(11));

        let report =
            router.deliver_channel_message(&msg(1, 99), "#osu", "sender", &[uid(10), uid(11)]);
        assert_eq!(report.delivered_sessions, 3);
        assert!(report.offline_users.is_empty());

        let (events, dropped) = router.drain(SessionId(1));
        assert_eq!(events.len(), 1);
        assert_eq!(dropped, 0);
        let (events, _) = router.drain(SessionId(2));
        assert_eq!(events.len(), 1);
    }

    #[test]
    fn offline_recipients_are_reported() {
        let router = MessageRouter::new();
        router.register_session(SessionId(1), uid(10));
        let report = router.deliver_channel_message(&msg(1, 99), "#osu", "s", &[uid(10), uid(11)]);
        assert_eq!(report.delivered_sessions, 1);
        assert_eq!(report.offline_users, vec![uid(11)]);
    }

    #[test]
    fn outbox_is_bounded_and_drops_are_counted() {
        let router = MessageRouter::new();
        router.register_session(SessionId(1), uid(10));
        for i in 0..(MAX_QUEUED_EVENTS as u64 + 50) {
            router.deliver_channel_message(&msg(i, 99), "#osu", "s", &[uid(10)]);
        }
        assert_eq!(router.queued_count(SessionId(1)), MAX_QUEUED_EVENTS);
        let (events, dropped) = router.drain(SessionId(1));
        assert_eq!(events.len(), MAX_QUEUED_EVENTS);
        assert_eq!(dropped, 50);
        // FIFO: the oldest 50 were dropped, so the first queued event
        // is message ID 50.
        match &events[0] {
            SocialEvent::ChannelMessage { message, .. } => assert_eq!(message.id, MessageId(50)),
            other => panic!("unexpected event: {other:?}"),
        }
    }

    #[test]
    fn duplicate_message_ids_are_not_queued_twice() {
        let router = MessageRouter::new();
        router.register_session(SessionId(1), uid(10));
        router.deliver_channel_message(&msg(7, 99), "#osu", "s", &[uid(10)]);
        router.deliver_channel_message(&msg(7, 99), "#osu", "s", &[uid(10)]);
        assert_eq!(router.queued_count(SessionId(1)), 1);
    }

    #[test]
    fn unregister_cleans_up_session_state() {
        let router = MessageRouter::new();
        router.register_session(SessionId(1), uid(10));
        router.deliver_channel_message(&msg(1, 99), "#osu", "s", &[uid(10)]);
        router.unregister_session(SessionId(1));
        assert!(!router.is_online(uid(10)));
        assert_eq!(router.queued_count(SessionId(1)), 0);
        let (events, _) = router.drain(SessionId(1));
        assert!(events.is_empty());
        // Delivering to the now-offline user reports them offline.
        let report = router.deliver_channel_message(&msg(2, 99), "#osu", "s", &[uid(10)]);
        assert_eq!(report.offline_users, vec![uid(10)]);
    }

    #[test]
    fn private_message_goes_only_to_target_sessions() {
        let router = MessageRouter::new();
        router.register_session(SessionId(1), uid(10)); // sender
        router.register_session(SessionId(2), uid(11)); // target
        let report = router.deliver_private_message(&msg(1, 10), uid(10), "alice", uid(11));
        assert_eq!(report.delivered_sessions, 1);
        assert_eq!(router.queued_count(SessionId(1)), 0); // no sender echo
        let (events, _) = router.drain(SessionId(2));
        match &events[0] {
            SocialEvent::PrivateMessage {
                partner_id,
                partner_name,
                ..
            } => {
                assert_eq!(*partner_id, uid(10));
                assert_eq!(partner_name, "alice");
            }
            other => panic!("unexpected event: {other:?}"),
        }
    }
}
