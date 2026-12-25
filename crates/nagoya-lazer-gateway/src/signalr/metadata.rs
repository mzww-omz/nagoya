//! The lazer **metadata hub** — presence and status contracts.
//!
//! Server contract mapped from the primary references (ppy/osu @
//! `88a1332` `OnlineMetadataClient.cs` / `IMetadataServer.cs` /
//! `IMetadataClient.cs`; ppy/osu-server-spectator @ `69129dd`
//! `Hubs/Metadata/MetadataHub.cs` + `MetadataClientState.cs`):
//!
//! Client → server methods (all expect completions):
//! `GetChangesSince(queueId)` → `BeatmapUpdates`, `UpdateActivity`,
//! `UpdateStatus`, `BeginWatchingUserPresence`,
//! `EndWatchingUserPresence`, `RefreshFriends`,
//! `BeginWatchingMultiplayerRoom(id)` → stats array,
//! `EndWatchingMultiplayerRoom(id)`.
//!
//! Server → client events: `UserPresenceUpdated(userId, presence?)`,
//! `FriendPresenceUpdated(userId, presence?)`, `DailyChallengeUpdated`,
//! `ServerShuttingDown`.
//!
//! MessagePack shapes (MessagePack-CSharp `[MessagePackObject]` with
//! integer keys serialize as arrays; `[Union]` types as
//! `[unionKey, value]` — the client's `SignalRUnionWorkaroundResolver`
//! makes every `UserActivity` argument arrive in union form):
//!
//! - `UserPresence` = `[activity?, status?]`; `UserStatus` =
//!   0 Offline / 1 DoNotDisturb / 2 Online (nil when unset).
//! - `UserActivity` = `[unionKey, fields]` with keys 11–52 (see
//!   [`ACTIVITY_UNION_KEYS`]); the hub stores the union value verbatim
//!   and re-emits it, so every activity type round-trips without the
//!   server modeling each one.
//! - `BeatmapUpdates` = `[[setIds...], lastQueueId]`.
//! - `DailyChallengeInfo` = `[roomId]`; Nagoya has no daily
//!   challenge, so `DailyChallengeUpdated` always carries nil.
//!
//! Semantics mirror `MetadataHub.cs`: on connect the server sends
//! `DailyChallengeUpdated` and online friend presences;
//! `BeginWatchingUserPresence` replays all non-offline states to the
//! caller; `UpdateStatus` always broadcasts (including the offline
//! transition); disconnect broadcasts a nil presence for visible
//! users. Multiplayer room watching (`BeginWatchingMultiplayerRoom`)
//! returns an empty stats array: Nagoya has multiplayer rooms (v0.6.0+)
//! but does not track per-playlist-item play statistics, so no stats
//! can be honored — an empty array is the honest answer (no fabricated
//! statistics).

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use nagoya_core::{PresenceEvent, PresenceService};
use nagoya_domain::UserId;
use nagoya_signalr::hub::{ConnectionContext, Hub, HubError, Invocation};
use nagoya_signalr::protocol::CompletionResult;
use nagoya_signalr::Value;
use nagoya_social::SocialService;
use tracing::debug;

/// The `UserStatus` enum values (ppy/osu `UserStatus.cs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UserStatus {
    /// 0 — the user appears offline.
    Offline,
    /// 1 — do not disturb (visible).
    DoNotDisturb,
    /// 2 — online (visible).
    Online,
}

impl UserStatus {
    fn from_i64(value: i64) -> Option<Self> {
        match value {
            0 => Some(Self::Offline),
            1 => Some(Self::DoNotDisturb),
            2 => Some(Self::Online),
            _ => None,
        }
    }

    fn as_i64(self) -> i64 {
        match self {
            Self::Offline => 0,
            Self::DoNotDisturb => 1,
            Self::Online => 2,
        }
    }

    /// Whether presence is broadcast to other users
    /// (`MetadataHub.shouldBroadcastPresenceToOtherUsers`).
    fn is_visible(self) -> bool {
        matches!(self, Self::DoNotDisturb | Self::Online)
    }
}

/// The `UserActivity` union keys (ppy/osu `UserActivity.cs`).
pub const ACTIVITY_UNION_KEYS: &[i64] = &[11, 12, 13, 14, 21, 22, 23, 24, 31, 41, 42, 43, 51, 52];

#[derive(Debug)]
struct ConnectionState {
    ctx: ConnectionContext,
    user_id: UserId,
    /// The activity union value `[key, fields]`, verbatim.
    activity: Option<Value>,
    status: Option<UserStatus>,
    watching_presence: bool,
    friend_ids: Vec<UserId>,
}

impl ConnectionState {
    /// `MetadataClientState.ToUserPresence()`: nil when the status is
    /// unset or Offline, otherwise `[activity?, status]`.
    fn to_presence(&self) -> Value {
        match self.status {
            None => Value::Nil,
            Some(UserStatus::Offline) => Value::Nil,
            Some(status) => Value::Array(vec![
                self.activity.clone().unwrap_or(Value::Nil),
                Value::Int(status.as_i64()),
            ]),
        }
    }

    fn should_broadcast(&self) -> bool {
        self.status.map(UserStatus::is_visible).unwrap_or(false)
    }
}

#[derive(Debug, Default)]
struct RegistryInner {
    connections: HashMap<String, ConnectionState>,
}

/// Cross-connection metadata hub state: every live connection, its
/// presence and its watcher groups. When a shared [`PresenceService`]
/// is attached (v0.4.3), non-Lazer (osu!stable) sessions are also
/// bridged into Lazer presence updates and watches so both clients see
/// each other online.
#[derive(Debug, Default)]
pub struct MetadataRegistry {
    inner: Mutex<RegistryInner>,
    presence: Option<Arc<PresenceService>>,
}

impl MetadataRegistry {
    /// Create an empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Attach the shared presence service so stable sessions are
    /// visible to Lazer presence watchers and friends.
    pub fn with_presence(mut self, presence: Arc<PresenceService>) -> Self {
        self.presence = Some(presence);
        self
    }

    fn has_connection_for(&self, user_id: UserId) -> bool {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner
            .connections
            .values()
            .any(|state| state.user_id == user_id)
    }

    /// Bridge one presence transition from the shared presence service.
    /// Users with a live Lazer metadata connection are driven by their
    /// own metadata hub state; stable-only sessions are represented as
    /// an online Lazer presence (or nil on logout) and broadcast to
    /// watchers and friends.
    pub fn on_presence_event(&self, event: &PresenceEvent, presence: &PresenceService) {
        let (user_id, value) = match event {
            PresenceEvent::UserJoined(id) | PresenceEvent::PresenceUpdated(id) => {
                let Some(snapshot) = presence.get(*id) else {
                    return;
                };
                (*id, external_presence_value(&snapshot))
            }
            PresenceEvent::UserLeft(id) => (*id, Value::Nil),
            PresenceEvent::StatsUpdated(_) => return,
        };
        if self.has_connection_for(user_id) {
            return;
        }
        self.broadcast_presence(user_id, value);
    }

    /// Number of live connections (diagnostics/tests).
    pub fn connection_count(&self) -> usize {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .connections
            .len()
    }

    /// Broadcast a presence update for `user_id` to every watcher:
    /// global presence watchers receive `UserPresenceUpdated`,
    /// connections holding the user as a friend receive
    /// `FriendPresenceUpdated` (`MetadataHub.broadcastUserPresenceUpdate`).
    fn broadcast_presence(&self, user_id: UserId, presence: Value) {
        let targets: Vec<(ConnectionContext, bool)> = {
            let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner
                .connections
                .values()
                .filter(|state| state.user_id != user_id || state.watching_presence)
                .map(|state| (state.ctx.clone(), state.watching_presence))
                .collect()
        };
        // Friend watcher targets need the friend list; re-read under
        // the lock to keep one consistent snapshot.
        let friend_targets: Vec<ConnectionContext> = {
            let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner
                .connections
                .values()
                .filter(|state| state.friend_ids.contains(&user_id))
                .map(|state| state.ctx.clone())
                .collect()
        };
        for (ctx, watching) in targets {
            if watching {
                let _ = ctx.send_invocation(
                    "UserPresenceUpdated",
                    vec![Value::Int(user_id.get() as i64), presence.clone()],
                );
            }
        }
        for ctx in friend_targets {
            let _ = ctx.send_invocation(
                "FriendPresenceUpdated",
                vec![Value::Int(user_id.get() as i64), presence.clone()],
            );
        }
    }
}

/// Map a non-Lazer (stable) presence snapshot onto the Lazer metadata
/// `UserPresence` wire shape `[activity?, status]` (OSU-5). Activity is
/// left nil (stable's activity model does not map losslessly); status is
/// Online (2).
fn external_presence_value(_presence: &nagoya_domain::Presence) -> Value {
    Value::Array(vec![Value::Nil, Value::Int(UserStatus::Online.as_i64())])
}

/// The per-connection metadata hub implementation.
pub struct MetadataHub {
    registry: Arc<MetadataRegistry>,
    user_id: UserId,
    social: Option<Arc<SocialService>>,
}

impl MetadataHub {
    /// Create the hub for one authenticated connection.
    pub fn new(
        registry: Arc<MetadataRegistry>,
        user_id: UserId,
        social: Option<Arc<SocialService>>,
    ) -> Self {
        Self {
            registry,
            user_id,
            social,
        }
    }

    async fn load_friend_ids(&self) -> Vec<UserId> {
        match &self.social {
            Some(social) => social
                .list_friends(self.user_id)
                .await
                .map(|entries| {
                    entries
                        .into_iter()
                        .map(|entry| entry.user_id)
                        .filter(|id| *id != self.user_id)
                        .collect()
                })
                .unwrap_or_else(|err| {
                    debug!(%err, "friend list lookup failed for metadata hub");
                    Vec::new()
                }),
            None => Vec::new(),
        }
    }

    /// `MetadataHub.refreshFriends`: reload the friend list and deliver
    /// the presence of newly added online friends to the caller.
    async fn refresh_friends(&self, ctx: &ConnectionContext) {
        let new_ids = self.load_friend_ids().await;
        let (old_ids, mut presences) = {
            let mut inner = self
                .registry
                .inner
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let Some(state) = inner.connections.get_mut(&ctx.connection_id) else {
                return;
            };
            let old_ids = std::mem::replace(&mut state.friend_ids, new_ids.clone());
            let presences: Vec<(UserId, Value)> = new_ids
                .iter()
                .filter(|id| !old_ids.contains(id))
                .filter_map(|friend_id| {
                    inner
                        .connections
                        .values()
                        .find(|other| other.user_id == *friend_id && other.should_broadcast())
                        .map(|other| (*friend_id, other.to_presence()))
                })
                .collect();
            (old_ids, presences)
        };
        let _ = old_ids;
        if let Some(presence_service) = &self.registry.presence {
            let already: HashSet<UserId> = presences.iter().map(|(id, _)| *id).collect();
            for friend_id in &new_ids {
                if already.contains(friend_id) {
                    continue;
                }
                if let Some(snapshot) = presence_service.get(*friend_id) {
                    presences.push((*friend_id, external_presence_value(&snapshot)));
                }
            }
        }
        for (friend_id, presence) in presences {
            let _ = ctx.send_invocation(
                "FriendPresenceUpdated",
                vec![Value::Int(friend_id.get() as i64), presence],
            );
        }
    }
}

#[async_trait]
impl Hub for MetadataHub {
    async fn on_connected(&self, ctx: &ConnectionContext) -> Result<(), HubError> {
        let friend_ids = self.load_friend_ids().await;
        {
            let mut inner = self
                .registry
                .inner
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            // A reconnecting client may present a new connection for
            // the same user; states are per-connection, mirroring
            // osu-server-spectator's EntityStore semantics.
            inner.connections.insert(
                ctx.connection_id.clone(),
                ConnectionState {
                    ctx: ctx.clone(),
                    user_id: self.user_id,
                    activity: None,
                    status: None,
                    watching_presence: false,
                    friend_ids,
                },
            );
        }
        // On connect: the daily challenge (none exists → nil) and the
        // online friend presences.
        ctx.send_invocation("DailyChallengeUpdated", vec![Value::Nil])?;
        self.refresh_friends(ctx).await;
        Ok(())
    }

    async fn invoke(&self, ctx: &ConnectionContext, invocation: &Invocation) -> CompletionResult {
        let args = invocation.arguments.as_slice();
        match invocation.target.as_str() {
            "GetChangesSince" => {
                // Nagoya has no beatmap-status queue: no updates have
                // ever occurred, so the honest answer is an empty set
                // with the caller's queue id echoed back.
                let queue_id = args.first().and_then(Value::as_i64).unwrap_or(0);
                CompletionResult::Value(Value::Array(vec![
                    Value::Array(vec![]),
                    Value::Int(queue_id),
                ]))
            }
            "UpdateActivity" => {
                let activity = match args.first() {
                    None | Some(Value::Nil) => None,
                    Some(value @ Value::Array(items)) => {
                        let valid = items.len() == 2
                            && items[0]
                                .as_i64()
                                .map(|key| ACTIVITY_UNION_KEYS.contains(&key))
                                .unwrap_or(false);
                        if !valid {
                            return CompletionResult::Error(
                                "malformed UserActivity union value".to_owned(),
                            );
                        }
                        Some(value.clone())
                    }
                    Some(_) => {
                        return CompletionResult::Error(
                            "malformed UserActivity argument".to_owned(),
                        )
                    }
                };
                let presence = {
                    let mut inner = self
                        .registry
                        .inner
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    let Some(state) = inner.connections.get_mut(&ctx.connection_id) else {
                        return CompletionResult::Error("unknown connection state".to_owned());
                    };
                    if state.activity.is_none() && activity.is_none() {
                        return CompletionResult::Void;
                    }
                    state.activity = activity;
                    state.to_presence()
                };
                let should_broadcast = {
                    let inner = self
                        .registry
                        .inner
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    inner
                        .connections
                        .get(&ctx.connection_id)
                        .map(ConnectionState::should_broadcast)
                        .unwrap_or(false)
                };
                if should_broadcast {
                    self.registry
                        .broadcast_presence(self.user_id, presence.clone());
                }
                let _ = ctx.send_invocation(
                    "UserPresenceUpdated",
                    vec![Value::Int(self.user_id.get() as i64), presence],
                );
                CompletionResult::Void
            }
            "UpdateStatus" => {
                let status = match args.first() {
                    None | Some(Value::Nil) => None,
                    Some(value) => match value.as_i64().and_then(UserStatus::from_i64) {
                        Some(status) => Some(status),
                        None => {
                            return CompletionResult::Error("invalid UserStatus value".to_owned())
                        }
                    },
                };
                let (presence, changed) = {
                    let mut inner = self
                        .registry
                        .inner
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    let Some(state) = inner.connections.get_mut(&ctx.connection_id) else {
                        return CompletionResult::Error("unknown connection state".to_owned());
                    };
                    if state.status == status {
                        return CompletionResult::Void;
                    }
                    state.status = status;
                    (state.to_presence(), true)
                };
                let _ = changed;
                // Status updates always broadcast — including the
                // offline transition, so watchers learn the user
                // appeared offline (`MetadataHub.UpdateStatus`).
                self.registry
                    .broadcast_presence(self.user_id, presence.clone());
                let _ = ctx.send_invocation(
                    "UserPresenceUpdated",
                    vec![Value::Int(self.user_id.get() as i64), presence],
                );
                CompletionResult::Void
            }
            "BeginWatchingUserPresence" => {
                let mut replays: Vec<(UserId, Value)> = {
                    let mut inner = self
                        .registry
                        .inner
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    let Some(state) = inner.connections.get_mut(&ctx.connection_id) else {
                        return CompletionResult::Error("unknown connection state".to_owned());
                    };
                    state.watching_presence = true;
                    inner
                        .connections
                        .values()
                        .filter(|other| other.status != Some(UserStatus::Offline))
                        .map(|other| (other.user_id, other.to_presence()))
                        .collect()
                };
                if let Some(presence_service) = &self.registry.presence {
                    let registered: HashSet<UserId> = replays.iter().map(|(id, _)| *id).collect();
                    for snapshot in presence_service.online_users() {
                        if registered.contains(&snapshot.user_id) {
                            continue;
                        }
                        replays.push((snapshot.user_id, external_presence_value(&snapshot)));
                    }
                }
                for (user_id, presence) in replays {
                    let _ = ctx.send_invocation(
                        "UserPresenceUpdated",
                        vec![Value::Int(user_id.get() as i64), presence],
                    );
                }
                CompletionResult::Void
            }
            "EndWatchingUserPresence" => {
                let mut inner = self
                    .registry
                    .inner
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                if let Some(state) = inner.connections.get_mut(&ctx.connection_id) {
                    state.watching_presence = false;
                }
                CompletionResult::Void
            }
            "RefreshFriends" => {
                self.refresh_friends(ctx).await;
                CompletionResult::Void
            }
            "BeginWatchingMultiplayerRoom" => {
                // Per-playlist-item statistics are not tracked by
                // Nagoya's multiplayer service; the honest stats array
                // is empty (no fabricated distributions). Rooms
                // themselves exist since v0.6.0.
                CompletionResult::Value(Value::Array(vec![]))
            }
            "EndWatchingMultiplayerRoom" => CompletionResult::Void,
            other => CompletionResult::Error(format!("unknown hub method '{other}'")),
        }
    }

    async fn on_disconnected(&self, ctx: &ConnectionContext) {
        let state = {
            let mut inner = self
                .registry
                .inner
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            inner.connections.remove(&ctx.connection_id)
        };
        if let Some(state) = state {
            // Visible users broadcast a nil presence so watchers learn
            // they went offline (`MetadataHub.CleanUpState`).
            if state.should_broadcast() {
                self.registry.broadcast_presence(self.user_id, Value::Nil);
            }
        }
    }

    async fn on_shutdown(&self, ctx: &ConnectionContext) {
        let _ = ctx.send_invocation("ServerShuttingDown", vec![]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nagoya_signalr::hub::{test_context, HubConfig, TestOutbox};

    fn context(connection_id: &str) -> (ConnectionContext, TestOutbox) {
        test_context(connection_id, HubConfig::default())
    }

    fn user(id: i32) -> UserId {
        UserId::new_trusted(id)
    }

    /// Decode every drained frame into hub messages.
    fn messages(outbox: &TestOutbox) -> Vec<nagoya_signalr::HubMessage> {
        outbox
            .drain()
            .iter()
            .map(|frame| {
                let (_, prefix) = nagoya_signalr::framing::decode_len(frame).unwrap();
                nagoya_signalr::HubMessage::parse(
                    &frame[prefix..],
                    &nagoya_signalr::msgpack::DecodeLimits::default(),
                )
                .unwrap()
            })
            .collect()
    }

    fn invocations_named<'a>(
        messages: &'a [nagoya_signalr::HubMessage],
        name: &str,
    ) -> Vec<&'a [Value]> {
        messages
            .iter()
            .filter_map(|m| match m {
                nagoya_signalr::HubMessage::Invocation {
                    target, arguments, ..
                } if target == name => Some(arguments.as_slice()),
                _ => None,
            })
            .collect()
    }

    #[tokio::test]
    async fn presence_lifecycle_broadcasts_to_watchers() {
        let registry = Arc::new(MetadataRegistry::new());
        let (ctx_a, _out_a) = context("conn-a");
        let (ctx_b, out_b) = context("conn-b");

        let hub_a = MetadataHub::new(registry.clone(), user(1), None);
        let hub_b = MetadataHub::new(registry.clone(), user(2), None);
        hub_a.on_connected(&ctx_a).await.unwrap();
        hub_b.on_connected(&ctx_b).await.unwrap();
        assert_eq!(registry.connection_count(), 2);

        // B watches presence; A goes online with an activity.
        let result = hub_b
            .invoke(
                &ctx_b,
                &Invocation {
                    invocation_id: Some("1".to_owned()),
                    target: "BeginWatchingUserPresence".to_owned(),
                    arguments: vec![],
                },
            )
            .await;
        assert_eq!(result, CompletionResult::Void);

        let activity = Value::Array(vec![Value::Int(12), Value::Array(vec![])]);
        hub_a
            .invoke(
                &ctx_a,
                &Invocation {
                    invocation_id: Some("2".to_owned()),
                    target: "UpdateActivity".to_owned(),
                    arguments: vec![activity.clone()],
                },
            )
            .await;
        hub_a
            .invoke(
                &ctx_a,
                &Invocation {
                    invocation_id: Some("3".to_owned()),
                    target: "UpdateStatus".to_owned(),
                    arguments: vec![Value::Int(2)],
                },
            )
            .await;

        // B must have received UserPresenceUpdated for user 1 with the
        // activity and Online status.
        let msgs = messages(&out_b);
        let updates = invocations_named(&msgs, "UserPresenceUpdated");
        assert!(
            updates.iter().any(|args| {
                args[0].as_i64() == Some(1)
                    && args[1] == Value::Array(vec![activity.clone(), Value::Int(2)])
            }),
            "expected a presence update for user 1, got {updates:?}"
        );

        // A disconnects while visible → watchers get a nil presence.
        hub_a.on_disconnected(&ctx_a).await;
        assert_eq!(registry.connection_count(), 1);
        let msgs = messages(&out_b);
        let updates = invocations_named(&msgs, "UserPresenceUpdated");
        let last = updates.last().unwrap();
        assert_eq!(last[0].as_i64(), Some(1));
        assert!(last[1].is_nil());
    }

    #[tokio::test]
    async fn offline_status_broadcasts_nil_presence() {
        let registry = Arc::new(MetadataRegistry::new());
        let (ctx_a, _out_a) = context("conn-a");
        let (ctx_b, out_b) = context("conn-b");
        let hub_a = MetadataHub::new(registry.clone(), user(1), None);
        let hub_b = MetadataHub::new(registry.clone(), user(2), None);
        hub_a.on_connected(&ctx_a).await.unwrap();
        hub_b.on_connected(&ctx_b).await.unwrap();

        hub_b
            .invoke(
                &ctx_b,
                &Invocation {
                    invocation_id: None,
                    target: "BeginWatchingUserPresence".to_owned(),
                    arguments: vec![],
                },
            )
            .await;
        hub_a
            .invoke(
                &ctx_a,
                &Invocation {
                    invocation_id: None,
                    target: "UpdateStatus".to_owned(),
                    arguments: vec![Value::Int(2)],
                },
            )
            .await;
        // Appear offline: watchers must learn about it (nil presence).
        hub_a
            .invoke(
                &ctx_a,
                &Invocation {
                    invocation_id: None,
                    target: "UpdateStatus".to_owned(),
                    arguments: vec![Value::Int(0)],
                },
            )
            .await;

        let msgs = messages(&out_b);
        let updates = invocations_named(&msgs, "UserPresenceUpdated");
        let last = updates.last().unwrap();
        assert_eq!(last[0].as_i64(), Some(1));
        assert!(last[1].is_nil(), "offline must broadcast nil presence");
    }

    #[tokio::test]
    async fn begin_watching_replays_non_offline_states() {
        let registry = Arc::new(MetadataRegistry::new());
        let (ctx_a, _out_a) = context("conn-a");
        let (ctx_b, out_b) = context("conn-b");
        let hub_a = MetadataHub::new(registry.clone(), user(1), None);
        let hub_b = MetadataHub::new(registry.clone(), user(2), None);
        hub_a.on_connected(&ctx_a).await.unwrap();
        hub_b.on_connected(&ctx_b).await.unwrap();

        // A online; B connects later and begins watching: the replay
        // must include A's presence.
        hub_a
            .invoke(
                &ctx_a,
                &Invocation {
                    invocation_id: None,
                    target: "UpdateStatus".to_owned(),
                    arguments: vec![Value::Int(2)],
                },
            )
            .await;
        hub_b
            .invoke(
                &ctx_b,
                &Invocation {
                    invocation_id: None,
                    target: "BeginWatchingUserPresence".to_owned(),
                    arguments: vec![],
                },
            )
            .await;

        let msgs = messages(&out_b);
        let updates = invocations_named(&msgs, "UserPresenceUpdated");
        assert!(
            updates
                .iter()
                .any(|args| args[0].as_i64() == Some(1) && !args[1].is_nil()),
            "expected a replayed presence for user 1, got {updates:?}"
        );
    }

    #[tokio::test]
    async fn stable_presence_is_bridged_to_lazer_watchers() {
        let presence = Arc::new(PresenceService::new());
        let stable_user = nagoya_domain::User {
            id: user(3),
            username: nagoya_domain::Username::new("labstable").unwrap(),
            credential_kind: nagoya_domain::CredentialKind::StableMd5Hex,
            privileges: nagoya_domain::ClientPrivileges::player(),
            restricted: false,
            country_code: None,
            avatar_media_id: None,
            profile_cover_media_id: None,
            created_at: nagoya_domain::Timestamp::from_unix(1_700_000_000),
        };
        let stable_session = nagoya_domain::SessionId(99);
        presence.sign_in(
            stable_session,
            &stable_user,
            &nagoya_domain::ClientKind::Stable {
                version: "b20261118.1".to_owned(),
            },
        );

        let registry = Arc::new(MetadataRegistry::new().with_presence(presence.clone()));
        let (ctx, out) = context("conn-lazer");
        let hub = MetadataHub::new(registry.clone(), user(5), None);
        hub.on_connected(&ctx).await.unwrap();
        hub.invoke(
            &ctx,
            &Invocation {
                invocation_id: None,
                target: "BeginWatchingUserPresence".to_owned(),
                arguments: vec![],
            },
        )
        .await;

        // Replay includes the stable-only user as an online Lazer presence.
        let msgs = messages(&out);
        let updates = invocations_named(&msgs, "UserPresenceUpdated");
        assert!(
            updates.iter().any(|args| {
                args[0].as_i64() == Some(3)
                    && args[1] == Value::Array(vec![Value::Nil, Value::Int(2)])
            }),
            "expected replayed stable presence for user 3, got {updates:?}"
        );

        // Live stable logout transition produces a nil presence event.
        presence.sign_out(stable_session, stable_user.id);
        registry.on_presence_event(&PresenceEvent::UserLeft(stable_user.id), &presence);
        let msgs = messages(&out);
        let updates = invocations_named(&msgs, "UserPresenceUpdated");
        let last = updates.last().expect("logout presence update");
        assert_eq!(last[0].as_i64(), Some(3));
        assert!(last[1].is_nil(), "stable logout must clear presence");
    }

    #[tokio::test]
    async fn invalid_inputs_are_rejected_with_errors() {
        let registry = Arc::new(MetadataRegistry::new());
        let (ctx, _out) = context("conn-x");
        let hub = MetadataHub::new(registry, user(1), None);
        hub.on_connected(&ctx).await.unwrap();

        let bad_status = hub
            .invoke(
                &ctx,
                &Invocation {
                    invocation_id: Some("1".to_owned()),
                    target: "UpdateStatus".to_owned(),
                    arguments: vec![Value::Int(9)],
                },
            )
            .await;
        assert!(matches!(bad_status, CompletionResult::Error(_)));

        let bad_activity = hub
            .invoke(
                &ctx,
                &Invocation {
                    invocation_id: Some("2".to_owned()),
                    target: "UpdateActivity".to_owned(),
                    arguments: vec![Value::Array(vec![Value::Int(99), Value::Array(vec![])])],
                },
            )
            .await;
        assert!(matches!(bad_activity, CompletionResult::Error(_)));

        let unknown = hub
            .invoke(
                &ctx,
                &Invocation {
                    invocation_id: Some("3".to_owned()),
                    target: "NotAMethod".to_owned(),
                    arguments: vec![],
                },
            )
            .await;
        assert!(matches!(unknown, CompletionResult::Error(_)));

        let changes = hub
            .invoke(
                &ctx,
                &Invocation {
                    invocation_id: Some("4".to_owned()),
                    target: "GetChangesSince".to_owned(),
                    arguments: vec![Value::Int(42)],
                },
            )
            .await;
        assert_eq!(
            changes,
            CompletionResult::Value(Value::Array(vec![Value::Array(vec![]), Value::Int(42)]))
        );

        let room_stats = hub
            .invoke(
                &ctx,
                &Invocation {
                    invocation_id: Some("5".to_owned()),
                    target: "BeginWatchingMultiplayerRoom".to_owned(),
                    arguments: vec![Value::Int(7)],
                },
            )
            .await;
        assert_eq!(room_stats, CompletionResult::Value(Value::Array(vec![])));
    }
}
