//! The multiplayer application service: rooms, slots, host ownership,
//! settings and membership. Match lifecycle, chat, connection handling
//! and cleanup live in [`crate::match_ops`]' `impl MultiplayerService`.
//!
//! All business rules are enforced here, once, shared by every gateway
//! (project requirements §8, §11): no gateway duplicates permission
//! logic. The service is transport-independent — it knows nothing about
//! Bancho packets, Lazer JSON or SignalR.
//!
//! Concurrency rules (§5): repository calls are awaited without holding
//! the room-state lock; the lock is held only for short in-memory
//! mutations, and events are delivered after unlocking. No lock is held
//! across a network or database operation.
//!
//! State machines (authoritative documentation:
//! `docs/protocol/multiplayer.md`, ADR-0016):
//!
//! - Room: `Open → Closed` (delete, empty cleanup, max-age cleanup).
//! - Match: `Idle → Countdown → Playing → Results → Idle`, with
//!   `Countdown/Playing → Idle` via abort. Every transition is an
//!   explicit method call with an injected [`Timestamp`].
//! - Slot: `Open ↔ Locked`, `Open → Occupied → Open`; readiness
//!   `NotReady ↔ Ready → Playing → {Finished, Failed, Skipped, NoMap}`.
//!
//! Ephemeral vs durable: rooms (this service's `Inner`) are ephemeral;
//! match results and room chat history are durable via
//! [`MultiplayerRepository`]. A match result is persisted
//! transactionally with its entries when the match reaches `Results`;
//! if persistence fails the result is retained as pending and retried
//! by [`MultiplayerService::cleanup`].

use std::collections::HashMap;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use subtle::ConstantTimeEq;

use nagoya_core::{StorageError, UserRepository};
use nagoya_domain::{
    BeatmapId, MatchPhase, MatchResult, MatchScoreEntry, ModConfiguration, MultiplayerRoom,
    PlayerSlot, Readiness, RoomId, RoomSettings, RoomSettingsError, RoomSnapshot, RoomState,
    Ruleset, SlotIndex, SlotState, Team, Timestamp, User, UserId, WinCondition, MAX_SLOTS,
};

use crate::events::{NewRoomEvent, RoomEventType};
use crate::ports::{MultiplayerRepository, NewMatchResult};
use crate::router::{DeliveryReport, MultiplayerEvent, MultiplayerRouter};

/// Default room chat message length limit.
pub const DEFAULT_CHAT_MAX_LEN: usize = 500;

/// Configuration for [`MultiplayerService`].
#[derive(Debug, Clone)]
pub struct MultiplayerConfig {
    /// Maximum concurrently open rooms (bounded resource consumption).
    pub max_rooms: usize,
    /// Countdown between `start_match` and play beginning (seconds).
    pub countdown_seconds: i64,
    /// How long a disconnected player keeps their slot (seconds).
    pub reconnect_grace_seconds: i64,
    /// Maximum room age since last activity before cleanup closes it
    /// (seconds).
    pub max_room_age_seconds: i64,
    /// How long an empty room may exist before cleanup closes it
    /// (seconds). Empty rooms are normally closed immediately on
    /// leave/kick; this is a safety net.
    pub empty_room_ttl_seconds: i64,
    /// Whether match start requires every occupied slot to be ready and
    /// have the beatmap. Default `true` (Nagoya policy; the
    /// community-verified bancho.py reference does not enforce this —
    /// documented difference, ADR-0016).
    pub require_all_ready: bool,
    /// Maximum room chat message length in characters.
    pub chat_max_len: usize,
    /// Newest chat messages retained per room.
    pub chat_history_limit: u64,
    /// Room creation rate limit: bucket capacity / refill per second.
    pub create_capacity: u32,
    pub create_refill_per_sec: f64,
    /// Room join rate limit: bucket capacity / refill per second.
    pub join_capacity: u32,
    pub join_refill_per_sec: f64,
    /// Room chat rate limit: bucket capacity / refill per second.
    pub chat_capacity: u32,
    pub chat_refill_per_sec: f64,
    /// Invite rate limit: bucket capacity / refill per second.
    pub invite_capacity: u32,
    pub invite_refill_per_sec: f64,
    /// Maximum tracked rate-limit buckets across all users and kinds;
    /// the least-recently-used bucket is evicted beyond this bound
    /// (bounded resource consumption).
    pub max_rate_limit_buckets: usize,
}

impl Default for MultiplayerConfig {
    fn default() -> Self {
        Self {
            max_rooms: 256,
            countdown_seconds: 5,
            reconnect_grace_seconds: 60,
            max_room_age_seconds: 24 * 60 * 60,
            empty_room_ttl_seconds: 60,
            require_all_ready: true,
            chat_max_len: DEFAULT_CHAT_MAX_LEN,
            chat_history_limit: 200,
            create_capacity: 5,
            create_refill_per_sec: 0.1,
            join_capacity: 10,
            join_refill_per_sec: 1.0,
            chat_capacity: 10,
            chat_refill_per_sec: 5.0,
            invite_capacity: 10,
            invite_refill_per_sec: 0.5,
            max_rate_limit_buckets: 4096,
        }
    }
}

/// Service-level multiplayer errors. Gateways map these to
/// protocol-specific error responses.
#[derive(Debug, thiserror::Error)]
pub enum MultiplayerError {
    #[error("room (or user) not found")]
    NotFound,
    #[error("operation forbidden: {0}")]
    Forbidden(String),
    #[error("the room is closed")]
    RoomClosed,
    #[error("the room is full")]
    RoomFull,
    #[error("wrong room password")]
    WrongPassword,
    #[error("already in room {0}")]
    AlreadyInRoom(RoomId),
    #[error("not in this room")]
    NotInRoom,
    #[error("the operation requires the room host")]
    NotHost,
    #[error("the operation requires a moderator")]
    ModeratorRequired,
    #[error("invalid state transition: {0}")]
    InvalidTransition(&'static str),
    #[error("no beatmap selected")]
    NoBeatmapSelected,
    #[error("not all players are ready")]
    PlayersNotReady,
    #[error("invalid score report")]
    InvalidScore,
    #[error("message exceeds the {max} character limit")]
    TooLong { max: usize },
    #[error("message must not be empty")]
    Empty,
    #[error("rate limit exceeded; retry after {0:?}")]
    RateLimited(std::time::Duration),
    #[error("room capacity reached")]
    CapacityReached,
    #[error("Room has already ended.")]
    RoomEnded,
    #[error("You have reached the maximum number of tries allowed.")]
    MaxAttemptsReached,
    #[error("Room is no longer accepting scores.")]
    ScoreSubmissionClosed,
    #[error("retrieving events is only supported for realtime rooms")]
    EventsUnsupported,
    #[error("{0}")]
    ScoreSubmissionRejected(String),
    #[error(transparent)]
    Settings(#[from] RoomSettingsError),
    #[error(transparent)]
    Playlist(#[from] nagoya_domain::PlaylistError),
    #[error(transparent)]
    Storage(#[from] StorageError),
}

/// Discovery filter for [`MultiplayerService::list_rooms`].
#[derive(Debug, Clone, Default)]
pub struct RoomFilter {
    /// Only rooms of this ruleset.
    pub ruleset: Option<Ruleset>,
    /// Case-insensitive name substring.
    pub query: Option<String>,
    /// Maximum number of rooms returned (0 means the default of 50).
    pub limit: u32,
    /// Only rooms of this kind (realtime or playlist).
    pub kind: Option<nagoya_domain::RoomKind>,
}

/// The outcome of a successful join.
#[derive(Debug, Clone)]
pub struct JoinOutcome {
    pub room: MultiplayerRoom,
    pub slot: SlotIndex,
    pub delivery: DeliveryReport,
}

/// The outcome of a leave (or kick).
#[derive(Debug, Clone)]
pub struct LeaveOutcome {
    pub room_id: RoomId,
    /// The new host when ownership migrated.
    pub new_host: Option<UserId>,
    /// Whether the room was closed because it became empty.
    pub room_closed: bool,
    /// The finalized match result when the leave completed a play.
    pub match_result: Option<MatchResult>,
}

/// The outcome of a cleanup pass.
#[derive(Debug, Clone, Default)]
pub struct CleanupReport {
    pub closed_rooms: u32,
    pub removed_disconnected: u32,
    pub flushed_results: u32,
    pub failed_result_flushes: u32,
}

/// Rate-limit bucket kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum BucketKind {
    Create,
    Join,
    Chat,
    Invite,
}

/// A simple token bucket for rate limiting.
#[derive(Debug, Clone)]
pub(crate) struct TokenBucket {
    tokens: f64,
    last_refill: Instant,
}

impl TokenBucket {
    fn new(capacity: u32) -> Self {
        Self {
            tokens: f64::from(capacity),
            last_refill: Instant::now(),
        }
    }

    fn try_consume(
        &mut self,
        capacity: u32,
        refill_per_sec: f64,
    ) -> Result<(), std::time::Duration> {
        let elapsed = self.last_refill.elapsed().as_secs_f64();
        self.tokens = (self.tokens + elapsed * refill_per_sec).min(f64::from(capacity));
        self.last_refill = Instant::now();
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            Ok(())
        } else {
            let missing = 1.0 - self.tokens;
            Err(std::time::Duration::from_secs_f64(
                missing / refill_per_sec.max(f64::EPSILON),
            ))
        }
    }
}

/// Insert-or-get a rate-limit bucket, evicting the least-recently-used
/// entry when the map is at its bound (bounded resource consumption;
/// an evicted user simply starts over with a fresh bucket, which never
/// weakens the limit for tracked users).
fn bucket_for(
    buckets: &mut HashMap<(UserId, BucketKind), TokenBucket>,
    key: (UserId, BucketKind),
    capacity: u32,
    max_entries: usize,
) -> &mut TokenBucket {
    if !buckets.contains_key(&key) && buckets.len() >= max_entries {
        if let Some(oldest) = buckets
            .iter()
            .min_by_key(|(_, bucket)| bucket.last_refill)
            .map(|(key, _)| *key)
        {
            buckets.remove(&oldest);
        }
    }
    buckets
        .entry(key)
        .or_insert_with(|| TokenBucket::new(capacity))
}

#[derive(Debug, Default)]
pub(crate) struct Inner {
    pub(crate) rooms: HashMap<RoomId, MultiplayerRoom>,
    /// user ID -> room ID (one room per user, enforced on join).
    pub(crate) user_room: HashMap<UserId, RoomId>,
    /// Match results that reached `Results` but failed to persist;
    /// retried by [`MultiplayerService::cleanup`].
    pub(crate) pending_results: HashMap<RoomId, NewMatchResult>,
}

/// The multiplayer service. Authoritative room state is ephemeral and
/// in-memory; durable data goes through the repository port.
pub struct MultiplayerService {
    pub(crate) inner: Mutex<Inner>,
    pub(crate) repo: Arc<dyn MultiplayerRepository>,
    pub(crate) users: Arc<dyn UserRepository>,
    pub(crate) router: Arc<MultiplayerRouter>,
    pub(crate) config: MultiplayerConfig,
    pub(crate) next_room_id: AtomicU64,
    pub(crate) buckets: Mutex<HashMap<(UserId, BucketKind), TokenBucket>>,
    /// Invite authorization policy (v0.11.0); `None` keeps the
    /// pre-v0.11.0 behavior (any participant may invite any online
    /// user).
    pub(crate) invite_policy: Option<Arc<dyn crate::ports::InvitePolicy>>,
}

impl MultiplayerService {
    /// Create the service around its repository, user repository and
    /// event router.
    pub fn new(
        repo: Arc<dyn MultiplayerRepository>,
        users: Arc<dyn UserRepository>,
        router: Arc<MultiplayerRouter>,
        config: MultiplayerConfig,
    ) -> Self {
        Self {
            inner: Mutex::new(Inner::default()),
            repo,
            users,
            router,
            config,
            next_room_id: AtomicU64::new(1),
            buckets: Mutex::new(HashMap::new()),
            invite_policy: None,
        }
    }

    /// Attach the invite authorization policy (v0.11.0). Without it,
    /// any participant may invite any online user (pre-v0.11.0
    /// behavior).
    pub fn with_invite_policy(mut self, policy: Arc<dyn crate::ports::InvitePolicy>) -> Self {
        self.invite_policy = Some(policy);
        self
    }

    /// The event router (gateways register sessions and drain outboxes).
    pub fn router(&self) -> &Arc<MultiplayerRouter> {
        &self.router
    }

    /// The number of open rooms (diagnostics/tests).
    pub fn room_count(&self) -> usize {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.rooms.len()
    }

    /// The room a user is in, if any.
    pub fn user_room(&self, user_id: UserId) -> Option<RoomId> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.user_room.get(&user_id).copied()
    }

    // --- helpers -----------------------------------------------------

    pub(crate) async fn load_user(&self, user_id: UserId) -> Result<User, MultiplayerError> {
        match self.users.find_user_by_id(user_id).await? {
            Some(stored) if !stored.user.restricted => Ok(stored.user),
            _ => Err(MultiplayerError::NotFound),
        }
    }

    pub(crate) async fn is_moderator(&self, user_id: UserId) -> Result<bool, MultiplayerError> {
        Ok(self.load_user(user_id).await?.privileges.is_moderator())
    }

    pub(crate) fn check_rate(
        &self,
        user_id: UserId,
        kind: BucketKind,
    ) -> Result<(), MultiplayerError> {
        let (capacity, refill) = match kind {
            BucketKind::Create => (
                self.config.create_capacity,
                self.config.create_refill_per_sec,
            ),
            BucketKind::Join => (self.config.join_capacity, self.config.join_refill_per_sec),
            BucketKind::Chat => (self.config.chat_capacity, self.config.chat_refill_per_sec),
            BucketKind::Invite => (
                self.config.invite_capacity,
                self.config.invite_refill_per_sec,
            ),
        };
        let mut buckets = self.buckets.lock().unwrap_or_else(|e| e.into_inner());
        let bucket = bucket_for(
            &mut buckets,
            (user_id, kind),
            capacity,
            self.config.max_rate_limit_buckets,
        );
        bucket
            .try_consume(capacity, refill)
            .map_err(MultiplayerError::RateLimited)
    }

    /// Build the placement-ordered score entries for a finishing match.
    /// Includes the room's `forfeited` players (removed mid-play).
    /// Placements: players with a score first, by win-condition key
    /// descending, ties broken by lower slot index; players without a
    /// score follow, by slot index.
    pub(crate) fn build_entries(room: &MultiplayerRoom) -> Vec<MatchScoreEntry> {
        let condition: WinCondition = room.settings.win_condition;
        let raw: Vec<(SlotIndex, PlayerSlot)> = room
            .players()
            .into_iter()
            .map(|(i, p)| (i, p.clone()))
            .chain(room.forfeited.iter().cloned())
            .collect();
        let mut order: Vec<usize> = (0..raw.len()).collect();
        order.sort_by(|&a, &b| {
            let key = |idx: usize| raw[idx].1.live_score.map(|s| s.win_key(condition));
            match (key(a), key(b)) {
                (Some(ka), Some(kb)) => kb.total_cmp(&ka).then(raw[a].0.cmp(&raw[b].0)),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => raw[a].0.cmp(&raw[b].0),
            }
        });
        let mut entries = Vec::with_capacity(raw.len());
        for (placement, &idx) in order.iter().enumerate() {
            let (slot, player) = &raw[idx];
            entries.push(MatchScoreEntry {
                user_id: player.user_id,
                slot: *slot,
                team: player.team,
                mods: player.mods.clone(),
                score: player.live_score,
                readiness: player.readiness,
                placement: placement as u32 + 1,
            });
        }
        entries
    }

    /// Reset slot play state when returning to idle (after results or
    /// abort): readiness, live score and loaded flags reset; beatmap
    /// availability is kept.
    pub(crate) fn reset_slots_for_idle(room: &mut MultiplayerRoom) {
        for slot in room.slots.iter_mut() {
            if let SlotState::Occupied(player) = slot {
                if player.readiness != Readiness::NotReady {
                    player.readiness = Readiness::NotReady;
                }
                player.live_score = None;
                player.loaded = false;
            }
        }
        room.countdown = None;
        room.started_at = None;
        room.forfeited.clear();
        room.loading_released = false;
    }

    /// Reset all slots when the beatmap changes: readiness, beatmap
    /// availability, loaded flags and live scores are cleared.
    pub(crate) fn reset_slots_for_beatmap_change(room: &mut MultiplayerRoom) {
        for slot in room.slots.iter_mut() {
            if let SlotState::Occupied(player) = slot {
                player.readiness = Readiness::NotReady;
                player.has_beatmap = false;
                player.loaded = false;
                player.live_score = None;
            }
        }
        room.forfeited.clear();
    }

    // --- room lifecycle ----------------------------------------------

    /// Create a room. The creator becomes host and occupies slot 0.
    pub async fn create_room(
        &self,
        actor: UserId,
        settings: RoomSettings,
        now: Timestamp,
    ) -> Result<MultiplayerRoom, MultiplayerError> {
        // Degenerate case of creation with an initial playlist; the
        // shared path keeps one implementation of the creation rules.
        self.create_room_with_playlist(actor, settings, Vec::new(), now)
            .await
    }

    /// Delete a room. Host or moderator only. Participants are removed
    /// and notified; the room's chat history is deleted.
    pub async fn delete_room(
        &self,
        actor: UserId,
        room_id: RoomId,
        _now: Timestamp,
    ) -> Result<(), MultiplayerError> {
        let is_moderator = self.is_moderator(actor).await?;

        let (participants, name, room_kind) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room) = inner.rooms.get(&room_id) else {
                return Err(MultiplayerError::NotFound);
            };
            if room.host != actor && !is_moderator {
                return Err(MultiplayerError::NotHost);
            }
            let participants = room.participant_ids();
            let name = room.settings.name.clone();
            let room_kind = room.settings.kind;
            for user_id in &participants {
                inner.user_room.remove(user_id);
            }
            inner.rooms.remove(&room_id);
            inner.pending_results.remove(&room_id);
            (participants, name, room_kind)
        };
        self.repo.delete_room_chat(room_id).await?;
        if room_kind == nagoya_domain::RoomKind::Realtime {
            self.log_room_event(NewRoomEvent {
                room_id,
                event_type: RoomEventType::RoomDisbanded,
                playlist_item_id: None,
                user_id: Some(actor),
                detail: None,
                created_at: _now,
            })
            .await;
        }
        self.router.deliver(
            &participants,
            MultiplayerEvent::RoomClosed {
                room_id,
                name: name.clone(),
            },
        );
        self.router
            .deliver_lobby(MultiplayerEvent::RoomClosed { room_id, name });
        Ok(())
    }

    /// List discoverable rooms. Private (password-protected) rooms are
    /// visible only to their participants and moderators. Restricted
    /// users see an empty list (treated as nonexistent).
    pub async fn list_rooms(
        &self,
        actor: UserId,
        filter: &RoomFilter,
    ) -> Result<Vec<RoomSnapshot>, MultiplayerError> {
        let user = match self.users.find_user_by_id(actor).await? {
            Some(stored) => stored.user,
            None => return Err(MultiplayerError::NotFound),
        };
        if user.restricted {
            return Ok(Vec::new());
        }
        let is_moderator = user.privileges.is_moderator();
        Ok(self.list_rooms_inner(Some(actor), is_moderator, filter))
    }

    /// Room discovery for anonymous viewers: public rooms only
    /// (private rooms are hidden, matching the authenticated
    /// non-participant view).
    pub async fn list_rooms_anonymous(
        &self,
        filter: &RoomFilter,
    ) -> Result<Vec<RoomSnapshot>, MultiplayerError> {
        Ok(self.list_rooms_inner(None, false, filter))
    }

    /// The shared discovery implementation. `actor` is the viewing
    /// user (None for anonymous); private rooms are visible only to
    /// participants and moderators.
    fn list_rooms_inner(
        &self,
        actor: Option<UserId>,
        is_moderator: bool,
        filter: &RoomFilter,
    ) -> Vec<RoomSnapshot> {
        let query = filter.query.as_deref().map(str::to_lowercase);
        let limit = if filter.limit == 0 { 50 } else { filter.limit } as usize;

        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut rooms: Vec<RoomSnapshot> = inner
            .rooms
            .values()
            .filter(|room| room.state == RoomState::Open)
            .filter(|room| filter.ruleset.is_none_or(|r| room.settings.ruleset == r))
            .filter(|room| filter.kind.is_none_or(|k| room.settings.kind == k))
            .filter(|room| {
                query
                    .as_ref()
                    .is_none_or(|q| room.settings.name.to_lowercase().contains(q.as_str()))
            })
            .filter(|room| {
                !room.settings.is_private()
                    || is_moderator
                    || actor.is_some_and(|actor| room.slot_of(actor).is_some())
            })
            .map(|room| room.snapshot())
            .collect();
        rooms.sort_by_key(|snapshot| snapshot.id);
        rooms.truncate(limit);
        rooms
    }

    /// A room snapshot for discovery/details. Private rooms are hidden
    /// from non-participants (NotFound).
    pub async fn get_room(
        &self,
        actor: UserId,
        room_id: RoomId,
    ) -> Result<RoomSnapshot, MultiplayerError> {
        let is_moderator = self.is_moderator(actor).await?;
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let Some(room) = inner.rooms.get(&room_id) else {
            return Err(MultiplayerError::NotFound);
        };
        if room.settings.is_private() && !is_moderator && room.slot_of(actor).is_none() {
            return Err(MultiplayerError::NotFound);
        }
        Ok(room.snapshot())
    }

    /// A room snapshot for anonymous viewers: private rooms are hidden
    /// (NotFound), matching the authenticated non-participant view.
    pub async fn get_room_anonymous(
        &self,
        room_id: RoomId,
    ) -> Result<RoomSnapshot, MultiplayerError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let Some(room) = inner.rooms.get(&room_id) else {
            return Err(MultiplayerError::NotFound);
        };
        if room.settings.is_private() {
            return Err(MultiplayerError::NotFound);
        }
        Ok(room.snapshot())
    }

    /// A room view for anonymous viewers of public rooms (participants
    /// included; password redacted). Private rooms answer NotFound.
    pub async fn get_room_view_anonymous(
        &self,
        room_id: RoomId,
    ) -> Result<MultiplayerRoom, MultiplayerError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let Some(room) = inner.rooms.get(&room_id) else {
            return Err(MultiplayerError::NotFound);
        };
        if room.settings.is_private() {
            return Err(MultiplayerError::NotFound);
        }
        let mut view = room.clone();
        view.settings.password = None;
        Ok(view)
    }

    /// The full room state (slots included) for participants and
    /// moderators. Gateways render wire formats from this; the password
    /// is visible to participants per the community-verified stable
    /// behavior (bancho.py sends it to match members).
    pub async fn get_full_room(
        &self,
        actor: UserId,
        room_id: RoomId,
    ) -> Result<MultiplayerRoom, MultiplayerError> {
        let is_moderator = self.is_moderator(actor).await?;
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let Some(room) = inner.rooms.get(&room_id) else {
            return Err(MultiplayerError::NotFound);
        };
        if !is_moderator && room.slot_of(actor).is_none() {
            return Err(MultiplayerError::NotInRoom);
        }
        Ok(room.clone())
    }

    /// A room view for discovery/lobby listing (v0.6.0): full slot data
    /// for **public** rooms (participant identities are public, like
    /// presence; bancho.py shows them in the lobby), private rooms only
    /// for participants and moderators. The password is redacted for
    /// non-participants — gateways must not serialize it to them.
    pub async fn get_room_view(
        &self,
        actor: UserId,
        room_id: RoomId,
    ) -> Result<MultiplayerRoom, MultiplayerError> {
        let is_moderator = self.is_moderator(actor).await?;
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let Some(room) = inner.rooms.get(&room_id) else {
            return Err(MultiplayerError::NotFound);
        };
        let is_participant = room.slot_of(actor).is_some();
        if room.settings.is_private() && !is_moderator && !is_participant {
            return Err(MultiplayerError::NotFound);
        }
        let mut view = room.clone();
        if !is_participant && !is_moderator {
            view.settings.password = None;
        }
        Ok(view)
    }

    // --- membership ----------------------------------------------------

    /// Join a room into the first open slot. Password-protected rooms
    /// require the matching password (moderators bypass, matching the
    /// community-verified staff bypass). One room per user.
    pub async fn join_room(
        &self,
        actor: UserId,
        room_id: RoomId,
        password: Option<&str>,
        now: Timestamp,
    ) -> Result<JoinOutcome, MultiplayerError> {
        let user = self.load_user(actor).await?;
        let is_moderator = user.privileges.is_moderator();
        self.check_rate(actor, BucketKind::Join)?;

        let (room, slot, participants, snapshot, room_kind) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(existing) = inner.user_room.get(&actor) {
                return Err(MultiplayerError::AlreadyInRoom(*existing));
            }
            let Some(room) = inner.rooms.get_mut(&room_id) else {
                return Err(MultiplayerError::NotFound);
            };
            if room.state != RoomState::Open {
                return Err(MultiplayerError::RoomClosed);
            }
            if !room.phase.accepts_membership_changes() {
                return Err(MultiplayerError::InvalidTransition(
                    "cannot join during countdown or play",
                ));
            }
            if let Some(expected) = &room.settings.password {
                // Constant-time comparison (AGENTS.md §8): the password
                // check must not leak the expected value through timing.
                // A missing password never matches a set one.
                let matches = password.is_some_and(|provided| {
                    bool::from(provided.as_bytes().ct_eq(expected.as_bytes()))
                });
                if !is_moderator && !matches {
                    return Err(MultiplayerError::WrongPassword);
                }
            }
            let Some(slot) = room.first_open_slot() else {
                return Err(MultiplayerError::RoomFull);
            };
            room.slots[slot as usize] = SlotState::Occupied(PlayerSlot::new(actor));
            room.empty_since = None;
            room.last_activity = now;
            let participants = room.participant_ids();
            let snapshot = room.snapshot();
            let room_kind = room.settings.kind;
            let room_clone = room.clone();
            inner.user_room.insert(actor, room_id);
            (room_clone, slot, participants, snapshot, room_kind)
        };
        let delivery = self.router.deliver(
            &participants,
            MultiplayerEvent::PlayerJoined {
                room_id,
                user_id: actor,
                username: user.username.to_string(),
                slot,
            },
        );
        if !room.settings.is_private() {
            self.router
                .deliver_lobby(MultiplayerEvent::RoomUpdated { room: snapshot });
        }
        if room_kind == nagoya_domain::RoomKind::Realtime {
            self.log_room_event(NewRoomEvent {
                room_id,
                event_type: RoomEventType::PlayerJoined,
                playlist_item_id: None,
                user_id: Some(actor),
                detail: None,
                created_at: now,
            })
            .await;
        }
        Ok(JoinOutcome {
            room,
            slot,
            delivery,
        })
    }

    /// Leave a room. Host ownership migrates to the lowest-index
    /// remaining player; an empty room is closed immediately. Leaving
    /// during play forfeits: the player's entry is recorded as failed
    /// with their last live score, and the match finalizes when no
    /// non-terminal players remain. Leaving during the countdown is
    /// not a forfeit (ADR-0016 limits forfeit semantics to actual
    /// play).
    pub async fn leave_room(
        &self,
        actor: UserId,
        room_id: RoomId,
        now: Timestamp,
    ) -> Result<LeaveOutcome, MultiplayerError> {
        self.leave_room_with_kicker(actor, room_id, now, None).await
    }

    /// Shared leave/kick implementation. `kicked_by` selects the
    /// `player_kicked` event type (instead of `player_left`) and the
    /// `room_disbanded` actor when the room becomes empty.
    async fn leave_room_with_kicker(
        &self,
        actor: UserId,
        room_id: RoomId,
        now: Timestamp,
        kicked_by: Option<UserId>,
    ) -> Result<LeaveOutcome, MultiplayerError> {
        self.load_user(actor).await?;
        let (recipients, new_host, room_closed, name, slot_index, snapshot, forfeited, room_kind) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room) = inner.rooms.get_mut(&room_id) else {
                return Err(MultiplayerError::NotFound);
            };
            let Some(slot_index) = room.slot_of(actor) else {
                return Err(MultiplayerError::NotInRoom);
            };
            // Forfeit semantics apply to actual play only (ADR-0016
            // sections 5/9), not to the countdown.
            let in_play = room.phase == MatchPhase::Playing;
            let forfeited = if in_play {
                let player_data = match &room.slots[slot_index as usize] {
                    SlotState::Occupied(player) => Some(player.clone()),
                    _ => None,
                };
                if let Some(mut player) = player_data {
                    player.readiness = Readiness::Failed;
                    player.connected = false;
                    room.forfeited.push((slot_index, player));
                    true
                } else {
                    false
                }
            } else {
                false
            };
            room.slots[slot_index as usize] = SlotState::Open;
            room.last_activity = now;

            let mut new_host = None;
            if room.host == actor {
                if let Some(next) = room.next_host(Some(actor)) {
                    room.host = next;
                    new_host = Some(next);
                }
            }
            let mut recipients = room.participant_ids();
            recipients.push(actor);
            let name = room.settings.name.clone();
            let snapshot = room.snapshot();
            let room_kind = room.settings.kind;
            let room_closed = room.is_empty();
            if room_closed {
                room.state = RoomState::Closed;
                // Mark when the room became empty so the empty-room
                // TTL cleanup can close it (e.g. when a failed
                // finalization left the empty room behind). Cleared
                // on join.
                room.empty_since = Some(now);
            }
            inner.user_room.remove(&actor);
            // NOTE: room removal is deferred until after the
            // finalization attempt below — a final mid-play departure
            // must still persist its match result before the room is
            // removed.
            (
                recipients,
                new_host,
                room_closed,
                name,
                slot_index,
                snapshot,
                forfeited,
                room_kind,
            )
        };

        let mut outcome = LeaveOutcome {
            room_id,
            new_host,
            room_closed,
            match_result: None,
        };
        // A final mid-play departure finalizes from the retained
        // forfeit entries; attempt it BEFORE the room is removed.
        // On persistence failure the error propagates and the room
        // (now empty and closed) is left for cleanup, which retries
        // the pending result.
        if room_closed && forfeited {
            outcome.match_result = self.try_finalize(room_id, now).await?;
        }
        if room_closed {
            {
                let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                inner.rooms.remove(&room_id);
                inner.pending_results.remove(&room_id);
            }
            let _ = self.repo.delete_room_chat(room_id).await;
            self.router.deliver(
                &recipients,
                MultiplayerEvent::RoomClosed {
                    room_id,
                    name: name.clone(),
                },
            );
            self.router
                .deliver_lobby(MultiplayerEvent::RoomClosed { room_id, name });
            if room_kind == nagoya_domain::RoomKind::Realtime {
                self.log_room_event(NewRoomEvent {
                    room_id,
                    event_type: RoomEventType::RoomDisbanded,
                    playlist_item_id: None,
                    user_id: Some(kicked_by.unwrap_or(actor)),
                    detail: None,
                    created_at: now,
                })
                .await;
            }
            return Ok(outcome);
        }
        // Host transfer notification first, then the departure: the
        // research (docs/research/multiplayer/stable/host-migration.md)
        // requires the new host to receive the transfer packet (S50)
        // BEFORE the updated match snapshot (S26).
        if let Some(new_host) = new_host {
            self.router.deliver(
                &recipients,
                MultiplayerEvent::HostChanged {
                    room_id,
                    old_host: Some(actor),
                    new_host,
                },
            );
        }
        self.router.deliver(
            &recipients,
            MultiplayerEvent::PlayerLeft {
                room_id,
                user_id: actor,
                slot: slot_index,
            },
        );
        self.router
            .deliver_lobby(MultiplayerEvent::RoomUpdated { room: snapshot });
        if room_kind == nagoya_domain::RoomKind::Realtime {
            if let Some(new_host) = new_host {
                self.log_room_event(NewRoomEvent {
                    room_id,
                    event_type: RoomEventType::HostChanged,
                    playlist_item_id: None,
                    user_id: Some(new_host),
                    detail: None,
                    created_at: now,
                })
                .await;
            }
            self.log_room_event(NewRoomEvent {
                room_id,
                event_type: if kicked_by.is_some() {
                    RoomEventType::PlayerKicked
                } else {
                    RoomEventType::PlayerLeft
                },
                playlist_item_id: None,
                user_id: Some(actor),
                detail: None,
                created_at: now,
            })
            .await;
        }
        // A leave during play may complete the match (the forfeit entry
        // is retained on the room until finalization).
        if forfeited {
            outcome.match_result = self.try_finalize(room_id, now).await?;
            // A departure may leave every remaining playing slot
            // loaded: re-evaluate the loading barrier so survivors
            // are not left waiting on the departed player.
            if let Some(participants) = self.release_loading_barrier_if_met(room_id) {
                self.router.deliver(
                    &participants,
                    MultiplayerEvent::AllPlayersLoaded { room_id },
                );
            }
        }
        Ok(outcome)
    }

    /// Kick a player from a room. Host or moderator only. Semantics
    /// equal [`MultiplayerService::leave_room`] for the target plus a
    /// `Kicked` event delivered to the target.
    pub async fn kick_player(
        &self,
        actor: UserId,
        room_id: RoomId,
        target: UserId,
        now: Timestamp,
    ) -> Result<LeaveOutcome, MultiplayerError> {
        let is_moderator = self.is_moderator(actor).await?;
        let name = {
            let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room) = inner.rooms.get(&room_id) else {
                return Err(MultiplayerError::NotFound);
            };
            if room.host != actor && !is_moderator {
                return Err(MultiplayerError::NotHost);
            }
            if room.slot_of(target).is_none() {
                return Err(MultiplayerError::NotInRoom);
            }
            if target == actor && !is_moderator {
                return Err(MultiplayerError::Forbidden(
                    "the host cannot kick themselves; use leave".to_owned(),
                ));
            }
            room.settings.name.clone()
        };
        let outcome = self
            .leave_room_with_kicker(target, room_id, now, Some(actor))
            .await?;
        self.router
            .deliver(&[target], MultiplayerEvent::Kicked { room_id, name });
        Ok(outcome)
    }

    /// Transfer host ownership to another player in the room. Host only.
    pub async fn transfer_host(
        &self,
        actor: UserId,
        room_id: RoomId,
        target: UserId,
        now: Timestamp,
    ) -> Result<(), MultiplayerError> {
        self.load_user(actor).await?;
        let (participants, snapshot, room_kind) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room) = inner.rooms.get_mut(&room_id) else {
                return Err(MultiplayerError::NotFound);
            };
            if room.host != actor {
                return Err(MultiplayerError::NotHost);
            }
            if room.slot_of(target).is_none() {
                return Err(MultiplayerError::NotInRoom);
            }
            room.host = target;
            room.last_activity = now;
            let participants = room.participant_ids();
            let snapshot = room.snapshot();
            let room_kind = room.settings.kind;
            (participants, snapshot, room_kind)
        };
        self.router.deliver(
            &participants,
            MultiplayerEvent::HostChanged {
                room_id,
                old_host: Some(actor),
                new_host: target,
            },
        );
        self.router
            .deliver_lobby(MultiplayerEvent::RoomUpdated { room: snapshot });
        if room_kind == nagoya_domain::RoomKind::Realtime {
            self.log_room_event(NewRoomEvent {
                room_id,
                event_type: RoomEventType::HostChanged,
                playlist_item_id: None,
                user_id: Some(target),
                detail: None,
                created_at: now,
            })
            .await;
        }
        Ok(())
    }

    // --- slots ---------------------------------------------------------

    /// Lock or unlock a slot. Host only, idle phase. Occupied slots and
    /// the host's own slot cannot be locked.
    pub async fn set_slot_locked(
        &self,
        actor: UserId,
        room_id: RoomId,
        slot: SlotIndex,
        locked: bool,
        now: Timestamp,
    ) -> Result<(), MultiplayerError> {
        self.load_user(actor).await?;
        let (participants, snapshot) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room) = inner.rooms.get_mut(&room_id) else {
                return Err(MultiplayerError::NotFound);
            };
            if room.host != actor {
                return Err(MultiplayerError::NotHost);
            }
            if room.phase != MatchPhase::Idle {
                return Err(MultiplayerError::InvalidTransition(
                    "slot locking is only allowed while idle",
                ));
            }
            if slot as usize >= MAX_SLOTS {
                return Err(MultiplayerError::Forbidden("slot out of range".to_owned()));
            }
            match (&room.slots[slot as usize], locked) {
                (SlotState::Occupied(_), _) => {
                    return Err(MultiplayerError::Forbidden(
                        "cannot lock an occupied slot".to_owned(),
                    ))
                }
                (_, true) => {
                    if room.slot_of(actor) == Some(slot) {
                        return Err(MultiplayerError::Forbidden(
                            "cannot lock the host's own slot".to_owned(),
                        ));
                    }
                    room.slots[slot as usize] = SlotState::Locked;
                }
                (_, false) => {
                    room.slots[slot as usize] = SlotState::Open;
                }
            }
            room.last_activity = now;
            let participants = room.participant_ids();
            let snapshot = room.snapshot();
            (participants, snapshot)
        };
        self.router.deliver(
            &participants,
            MultiplayerEvent::SlotUpdated { room_id, slot },
        );
        self.router
            .deliver_lobby(MultiplayerEvent::RoomUpdated { room: snapshot });
        Ok(())
    }

    /// Move to another open slot. Idle phase only.
    pub async fn move_to_slot(
        &self,
        actor: UserId,
        room_id: RoomId,
        target_slot: SlotIndex,
        now: Timestamp,
    ) -> Result<(), MultiplayerError> {
        self.load_user(actor).await?;
        let (participants, from, snapshot) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room) = inner.rooms.get_mut(&room_id) else {
                return Err(MultiplayerError::NotFound);
            };
            if room.phase != MatchPhase::Idle {
                return Err(MultiplayerError::InvalidTransition(
                    "slot changes are only allowed while idle",
                ));
            }
            let Some(from) = room.slot_of(actor) else {
                return Err(MultiplayerError::NotInRoom);
            };
            if target_slot as usize >= MAX_SLOTS {
                return Err(MultiplayerError::Forbidden("slot out of range".to_owned()));
            }
            if from == target_slot {
                return Ok(());
            }
            if !room.slots[target_slot as usize].is_open() {
                return Err(MultiplayerError::Forbidden(
                    "target slot is not open".to_owned(),
                ));
            }
            let player = match std::mem::replace(&mut room.slots[from as usize], SlotState::Open) {
                SlotState::Occupied(player) => player,
                other => {
                    room.slots[from as usize] = other;
                    return Err(MultiplayerError::NotInRoom);
                }
            };
            room.slots[target_slot as usize] = SlotState::Occupied(player);
            room.last_activity = now;
            let participants = room.participant_ids();
            let snapshot = room.snapshot();
            (participants, from, snapshot)
        };
        self.router.deliver(
            &participants,
            MultiplayerEvent::SlotUpdated {
                room_id,
                slot: from,
            },
        );
        self.router.deliver(
            &participants,
            MultiplayerEvent::SlotUpdated {
                room_id,
                slot: target_slot,
            },
        );
        self.router
            .deliver_lobby(MultiplayerEvent::RoomUpdated { room: snapshot });
        Ok(())
    }

    /// Set the actor's ready state. Idle phase only.
    pub async fn set_ready(
        &self,
        actor: UserId,
        room_id: RoomId,
        ready: bool,
        now: Timestamp,
    ) -> Result<(), MultiplayerError> {
        self.load_user(actor).await?;
        let (participants, slot, snapshot) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room) = inner.rooms.get_mut(&room_id) else {
                return Err(MultiplayerError::NotFound);
            };
            if room.phase != MatchPhase::Idle {
                return Err(MultiplayerError::InvalidTransition(
                    "ready toggles are only allowed while idle",
                ));
            }
            let Some(slot) = room.slot_of(actor) else {
                return Err(MultiplayerError::NotInRoom);
            };
            let Some(player) = room.player_mut(actor) else {
                return Err(MultiplayerError::NotInRoom);
            };
            player.readiness = if ready {
                Readiness::Ready
            } else {
                Readiness::NotReady
            };
            room.last_activity = now;
            let participants = room.participant_ids();
            let snapshot = room.snapshot();
            (participants, slot, snapshot)
        };
        self.router.deliver(
            &participants,
            MultiplayerEvent::SlotUpdated { room_id, slot },
        );
        self.router
            .deliver_lobby(MultiplayerEvent::RoomUpdated { room: snapshot });
        Ok(())
    }

    /// Set mods. Freemod rooms: each player sets their own slot mods.
    /// Non-freemod rooms: the host sets the room-wide required mods.
    pub async fn set_mods(
        &self,
        actor: UserId,
        room_id: RoomId,
        mods: ModConfiguration,
        now: Timestamp,
    ) -> Result<(), MultiplayerError> {
        self.load_user(actor).await?;
        let (participants, slot, snapshot) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room) = inner.rooms.get_mut(&room_id) else {
                return Err(MultiplayerError::NotFound);
            };
            if room.phase != MatchPhase::Idle {
                return Err(MultiplayerError::InvalidTransition(
                    "mod changes are only allowed while idle",
                ));
            }
            let Some(slot) = room.slot_of(actor) else {
                return Err(MultiplayerError::NotInRoom);
            };
            if room.settings.freemod {
                let Some(player) = room.player_mut(actor) else {
                    return Err(MultiplayerError::NotInRoom);
                };
                player.mods = mods;
            } else {
                if room.host != actor {
                    return Err(MultiplayerError::NotHost);
                }
                room.settings.required_mods = mods.clone();
                for slot_state in room.slots.iter_mut() {
                    if let SlotState::Occupied(player) = slot_state {
                        player.mods = mods.clone();
                    }
                }
            }
            room.last_activity = now;
            let participants = room.participant_ids();
            let snapshot = room.snapshot();
            (participants, slot, snapshot)
        };
        self.router.deliver(
            &participants,
            MultiplayerEvent::SlotUpdated { room_id, slot },
        );
        self.router
            .deliver_lobby(MultiplayerEvent::RoomUpdated { room: snapshot });
        Ok(())
    }

    /// Set the actor's team. Only in team-vs-team rooms, idle phase.
    pub async fn set_team(
        &self,
        actor: UserId,
        room_id: RoomId,
        team: Team,
        now: Timestamp,
    ) -> Result<(), MultiplayerError> {
        self.load_user(actor).await?;
        let (participants, slot, snapshot) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room) = inner.rooms.get_mut(&room_id) else {
                return Err(MultiplayerError::NotFound);
            };
            if room.phase != MatchPhase::Idle {
                return Err(MultiplayerError::InvalidTransition(
                    "team changes are only allowed while idle",
                ));
            }
            if room.settings.team_mode != nagoya_domain::TeamMode::TeamVsTeam {
                return Err(MultiplayerError::Forbidden(
                    "teams are only used in team-vs-team rooms".to_owned(),
                ));
            }
            let Some(slot) = room.slot_of(actor) else {
                return Err(MultiplayerError::NotInRoom);
            };
            let Some(player) = room.player_mut(actor) else {
                return Err(MultiplayerError::NotInRoom);
            };
            player.team = team;
            room.last_activity = now;
            let participants = room.participant_ids();
            let snapshot = room.snapshot();
            (participants, slot, snapshot)
        };
        self.router.deliver(
            &participants,
            MultiplayerEvent::SlotUpdated { room_id, slot },
        );
        self.router
            .deliver_lobby(MultiplayerEvent::RoomUpdated { room: snapshot });
        Ok(())
    }

    /// Report beatmap availability. Setting availability resets the
    /// player's readiness (community-verified bancho.py behavior).
    pub async fn set_beatmap_available(
        &self,
        actor: UserId,
        room_id: RoomId,
        has_beatmap: bool,
        now: Timestamp,
    ) -> Result<(), MultiplayerError> {
        self.load_user(actor).await?;
        let (participants, slot, snapshot) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room) = inner.rooms.get_mut(&room_id) else {
                return Err(MultiplayerError::NotFound);
            };
            if room.phase != MatchPhase::Idle {
                return Err(MultiplayerError::InvalidTransition(
                    "beatmap availability changes are only allowed while idle",
                ));
            }
            let Some(slot) = room.slot_of(actor) else {
                return Err(MultiplayerError::NotInRoom);
            };
            let Some(player) = room.player_mut(actor) else {
                return Err(MultiplayerError::NotInRoom);
            };
            player.has_beatmap = has_beatmap;
            player.readiness = Readiness::NotReady;
            room.last_activity = now;
            let participants = room.participant_ids();
            let snapshot = room.snapshot();
            (participants, slot, snapshot)
        };
        self.router.deliver(
            &participants,
            MultiplayerEvent::SlotUpdated { room_id, slot },
        );
        self.router
            .deliver_lobby(MultiplayerEvent::RoomUpdated { room: snapshot });
        Ok(())
    }

    /// Mark the actor's client as having finished loading the beatmap.
    /// Playing phase only. When every playing slot has loaded, an
    /// `AllPlayersLoaded` event is delivered — once per round (a
    /// per-round released flag guards against duplicate release on
    /// repeated load reports).
    pub async fn set_loaded(
        &self,
        actor: UserId,
        room_id: RoomId,
        now: Timestamp,
    ) -> Result<(), MultiplayerError> {
        self.load_user(actor).await?;
        let (participants, slot, release) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room) = inner.rooms.get_mut(&room_id) else {
                return Err(MultiplayerError::NotFound);
            };
            if room.phase != MatchPhase::Playing {
                return Err(MultiplayerError::InvalidTransition(
                    "load completion is only accepted during play",
                ));
            }
            let Some(slot) = room.slot_of(actor) else {
                return Err(MultiplayerError::NotInRoom);
            };
            let Some(player) = room.player_mut(actor) else {
                return Err(MultiplayerError::NotInRoom);
            };
            if player.readiness != Readiness::Playing {
                return Err(MultiplayerError::InvalidTransition(
                    "only playing slots can complete loading",
                ));
            }
            player.loaded = true;
            room.last_activity = now;
            let all_loaded = room
                .players()
                .iter()
                .all(|(_, p)| p.readiness != Readiness::Playing || p.loaded);
            let release = all_loaded && !room.loading_released;
            if release {
                room.loading_released = true;
            }
            let participants = room.participant_ids();
            (participants, slot, release)
        };
        self.router.deliver(
            &participants,
            MultiplayerEvent::SlotUpdated { room_id, slot },
        );
        if release {
            self.router.deliver(
                &participants,
                MultiplayerEvent::AllPlayersLoaded { room_id },
            );
        }
        Ok(())
    }

    /// Re-evaluate the loading barrier after a departure (leave, kick
    /// or disconnect cleanup): when every remaining playing slot has
    /// loaded, release `AllPlayersLoaded` once for the round so the
    /// survivors are not left waiting on a departed player. Returns
    /// the participants to notify when the barrier was newly met.
    pub(crate) fn release_loading_barrier_if_met(&self, room_id: RoomId) -> Option<Vec<UserId>> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let room = inner.rooms.get_mut(&room_id)?;
        if room.phase != MatchPhase::Playing || room.loading_released {
            return None;
        }
        let players = room.players();
        let any_playing = players
            .iter()
            .any(|(_, p)| p.readiness == Readiness::Playing);
        let all_loaded = players
            .iter()
            .all(|(_, p)| p.readiness != Readiness::Playing || p.loaded);
        if !any_playing || !all_loaded {
            return None;
        }
        room.loading_released = true;
        Some(room.participant_ids())
    }

    // --- settings ------------------------------------------------------

    /// Select the room beatmap. Host only, idle phase. Changing the
    /// beatmap resets every slot's readiness and beatmap availability.
    pub async fn select_beatmap(
        &self,
        actor: UserId,
        room_id: RoomId,
        beatmap_id: Option<BeatmapId>,
        now: Timestamp,
    ) -> Result<(), MultiplayerError> {
        self.load_user(actor).await?;
        let (participants, snapshot) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room) = inner.rooms.get_mut(&room_id) else {
                return Err(MultiplayerError::NotFound);
            };
            if room.host != actor {
                return Err(MultiplayerError::NotHost);
            }
            if room.phase != MatchPhase::Idle {
                return Err(MultiplayerError::InvalidTransition(
                    "beatmap changes are only allowed while idle",
                ));
            }
            if room.settings.beatmap_id != beatmap_id {
                room.settings.beatmap_id = beatmap_id;
                Self::reset_slots_for_beatmap_change(room);
            }
            room.last_activity = now;
            let participants = room.participant_ids();
            let snapshot = room.snapshot();
            (participants, snapshot)
        };
        self.router.deliver(
            &participants,
            MultiplayerEvent::RoomUpdated {
                room: snapshot.clone(),
            },
        );
        self.router
            .deliver_lobby(MultiplayerEvent::RoomUpdated { room: snapshot });
        Ok(())
    }

    /// Update room settings (name, password, ruleset, team mode, win
    /// condition, freemod, required mods, beatmap). Host only, idle
    /// phase. A beatmap change resets slot readiness.
    pub async fn update_settings(
        &self,
        actor: UserId,
        room_id: RoomId,
        settings: RoomSettings,
        now: Timestamp,
    ) -> Result<(), MultiplayerError> {
        self.load_user(actor).await?;
        settings.validate()?;
        let (participants, snapshot) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room) = inner.rooms.get_mut(&room_id) else {
                return Err(MultiplayerError::NotFound);
            };
            if room.host != actor {
                return Err(MultiplayerError::NotHost);
            }
            if room.phase != MatchPhase::Idle {
                return Err(MultiplayerError::InvalidTransition(
                    "settings changes are only allowed while idle",
                ));
            }
            let beatmap_changed = room.settings.beatmap_id != settings.beatmap_id;
            room.settings = settings;
            if beatmap_changed {
                Self::reset_slots_for_beatmap_change(room);
            }
            room.last_activity = now;
            let participants = room.participant_ids();
            let snapshot = room.snapshot();
            (participants, snapshot)
        };
        self.router.deliver(
            &participants,
            MultiplayerEvent::RoomUpdated {
                room: snapshot.clone(),
            },
        );
        self.router
            .deliver_lobby(MultiplayerEvent::RoomUpdated { room: snapshot });
        Ok(())
    }

    /// Set or clear the room password. Host only, idle phase. The
    /// password is validated with the same rules as
    /// [`RoomSettings::validate`] (length bound and control-character
    /// rejection).
    pub async fn set_password(
        &self,
        actor: UserId,
        room_id: RoomId,
        password: Option<String>,
        now: Timestamp,
    ) -> Result<(), MultiplayerError> {
        self.load_user(actor).await?;
        RoomSettings::validate_password(password.as_deref())?;
        let (participants, snapshot) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room) = inner.rooms.get_mut(&room_id) else {
                return Err(MultiplayerError::NotFound);
            };
            if room.host != actor {
                return Err(MultiplayerError::NotHost);
            }
            if room.phase != MatchPhase::Idle {
                return Err(MultiplayerError::InvalidTransition(
                    "password changes are only allowed while idle",
                ));
            }
            room.settings.password = password;
            room.last_activity = now;
            let participants = room.participant_ids();
            let snapshot = room.snapshot();
            (participants, snapshot)
        };
        self.router.deliver(
            &participants,
            MultiplayerEvent::RoomUpdated {
                room: snapshot.clone(),
            },
        );
        // Password changes alter discoverability; notify the lobby.
        self.router
            .deliver_lobby(MultiplayerEvent::RoomUpdated { room: snapshot });
        Ok(())
    }

    /// Invite a user to the room. Any participant may invite; the target
    /// must be online and not restricted. Rate-limited.
    pub async fn invite_player(
        &self,
        actor: UserId,
        room_id: RoomId,
        target: UserId,
        _now: Timestamp,
    ) -> Result<(), MultiplayerError> {
        let actor_user = self.load_user(actor).await?;
        self.load_user(target).await?;
        self.check_rate(actor, BucketKind::Invite)?;
        let (name, is_participant) = {
            let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room) = inner.rooms.get(&room_id) else {
                return Err(MultiplayerError::NotFound);
            };
            (room.settings.name.clone(), room.slot_of(actor).is_some())
        };
        if !is_participant {
            return Err(MultiplayerError::NotInRoom);
        }
        if !self.router.is_online(target) {
            return Err(MultiplayerError::Forbidden(
                "the target is not online".to_owned(),
            ));
        }
        // v0.11.0: the target's invite permissions (and the
        // friendship graph behind them) gate the invitation.
        if let Some(policy) = &self.invite_policy {
            if !policy.allows_invite(actor, target).await {
                return Err(MultiplayerError::Forbidden(
                    "the target does not accept invitations from you".to_owned(),
                ));
            }
        }
        self.router.deliver(
            &[target],
            MultiplayerEvent::Invited {
                room_id,
                name,
                from: actor,
                from_name: actor_user.username.to_string(),
            },
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bucket_idle_for(seconds: u64) -> TokenBucket {
        TokenBucket {
            tokens: 0.0,
            last_refill: Instant::now() - std::time::Duration::from_secs(seconds),
        }
    }

    #[test]
    fn rate_limit_buckets_are_bounded_with_lru_eviction() {
        let alice = UserId::new(1).unwrap();
        let bob = UserId::new(2).unwrap();
        let carol = UserId::new(3).unwrap();
        let mut buckets: HashMap<(UserId, BucketKind), TokenBucket> = HashMap::new();
        buckets.insert((alice, BucketKind::Create), bucket_idle_for(30));
        buckets.insert((bob, BucketKind::Create), bucket_idle_for(20));

        // At the bound (2): inserting a new key evicts the
        // least-recently-used bucket (alice's).
        let _ = bucket_for(&mut buckets, (carol, BucketKind::Create), 5, 2);
        assert_eq!(buckets.len(), 2);
        assert!(!buckets.contains_key(&(alice, BucketKind::Create)));
        assert!(buckets.contains_key(&(bob, BucketKind::Create)));
        assert!(buckets.contains_key(&(carol, BucketKind::Create)));

        // Existing keys are never evicted.
        let _ = bucket_for(&mut buckets, (bob, BucketKind::Create), 5, 2);
        assert_eq!(buckets.len(), 2);
        assert!(buckets.contains_key(&(bob, BucketKind::Create)));
    }
}
