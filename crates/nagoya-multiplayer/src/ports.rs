//! Storage port for the multiplayer domain (hexagonal architecture,
//! ADR-0003). The trait is declared next to the service that consumes
//! it; adapters (in-memory, PostgreSQL) live in `nagoya-storage`.
//!
//! Only **durable** data crosses this port: persisted match results
//! (written transactionally with their score entries) and room chat
//! history. Authoritative room state is ephemeral and never touches
//! storage (see the crate documentation).

use async_trait::async_trait;
use nagoya_core::StorageError;

use crate::events::{NewRoomEvent, RoomEvent};
use nagoya_domain::{
    BeatmapId, MatchResult, MatchScoreEntry, RoomChatMessage, RoomId, RoomKind, Ruleset, ScoreId,
    TeamMode, Timestamp, UserId, WinCondition,
};

/// The data required to persist a match result. The ID is assigned by
/// the adapter. Entries are persisted in the same transaction.
#[derive(Debug, Clone)]
pub struct NewMatchResult {
    pub room_id: RoomId,
    pub room_name: String,
    pub ruleset: Ruleset,
    pub beatmap_id: Option<BeatmapId>,
    pub team_mode: TeamMode,
    pub win_condition: WinCondition,
    pub started_at: Timestamp,
    pub ended_at: Timestamp,
    pub entries: Vec<MatchScoreEntry>,
}

/// The data required to persist a room chat message. The ID is assigned
/// by the adapter.
#[derive(Debug, Clone)]
pub struct NewRoomChatMessage {
    pub room_id: RoomId,
    pub sender_id: UserId,
    pub content: String,
    pub sent_at: Timestamp,
}

/// A pending or completed room-score token link (v0.7.0 follow-up).
///
/// One row per room score token, keyed by the core `score_tokens` id.
/// `score_id` and the score fields are `None` until the token is
/// completed. The room kind is captured at token creation so high-score
/// rules (playlist rooms ignore failed scores) remain stable even if the
/// ephemeral room is later closed.
#[derive(Debug, Clone, PartialEq)]
pub struct RoomScoreLink {
    pub token_id: u64,
    pub room_id: RoomId,
    pub playlist_item_id: u64,
    pub user_id: UserId,
    pub beatmap_id: BeatmapId,
    pub ruleset: Ruleset,
    pub room_kind: RoomKind,
    pub created_at: Timestamp,
    pub score_id: Option<ScoreId>,
    pub passed: Option<bool>,
    pub accuracy: Option<f64>,
    pub total_score: Option<i64>,
    pub submitted_at: Option<Timestamp>,
}

/// The data required to register a room score attempt and link the core
/// score token to a room playlist item.
#[derive(Debug, Clone)]
pub struct NewRoomScoreAttempt {
    pub token_id: u64,
    pub room_id: RoomId,
    pub playlist_item_id: u64,
    pub user_id: UserId,
    pub beatmap_id: BeatmapId,
    pub ruleset: Ruleset,
    pub room_kind: RoomKind,
    pub created_at: Timestamp,
}

/// Per-user high score / attempt row for one playlist item.
#[derive(Debug, Clone, PartialEq)]
pub struct PlaylistHighScore {
    pub room_id: RoomId,
    pub playlist_item_id: u64,
    pub user_id: UserId,
    pub score_id: Option<ScoreId>,
    pub accuracy: f64,
    pub total_score: i64,
    pub attempts: u32,
    pub updated_at: Timestamp,
}

/// Persistence port for durable multiplayer data: match results and
/// room chat history.
#[async_trait]
pub trait MultiplayerRepository: Send + Sync {
    /// Persist a match result together with its score entries,
    /// atomically (one transaction). The result ID is assigned by the
    /// adapter.
    async fn record_match_result(&self, new: &NewMatchResult) -> Result<MatchResult, StorageError>;

    /// Find a match result by ID, with its entries ordered by placement.
    async fn find_match_result(&self, id: u64) -> Result<Option<MatchResult>, StorageError>;

    /// The match results played in a room, newest first, capped at
    /// `limit`.
    async fn list_room_match_results(
        &self,
        room_id: RoomId,
        limit: u32,
    ) -> Result<Vec<MatchResult>, StorageError>;

    /// The match results a user participated in, newest first, capped at
    /// `limit`.
    async fn list_user_match_results(
        &self,
        user_id: UserId,
        limit: u32,
    ) -> Result<Vec<MatchResult>, StorageError>;

    /// Persist a room chat message, assigning the next message ID.
    async fn add_room_chat_message(
        &self,
        new: &NewRoomChatMessage,
    ) -> Result<RoomChatMessage, StorageError>;

    /// Messages of a room, ordered by ID ascending. `since` excludes the
    /// given ID (messages after it). `limit` caps the result count.
    async fn room_chat_messages(
        &self,
        room_id: RoomId,
        limit: u32,
        since: Option<u64>,
    ) -> Result<Vec<RoomChatMessage>, StorageError>;

    /// Delete the oldest messages of a room beyond the newest `keep`.
    /// Returns the number removed (retention enforcement).
    async fn prune_room_chat(&self, room_id: RoomId, keep: u64) -> Result<u64, StorageError>;

    /// Delete all chat messages of a room (room deletion cleanup).
    /// Returns the number removed.
    async fn delete_room_chat(&self, room_id: RoomId) -> Result<u64, StorageError>;

    // --- room playlist scores (v0.7.0 follow-up) ---

    /// Register a room score attempt: atomically check the optional
    /// room-wide and playlist-item attempt limits, increment the
    /// per-user/item attempt counter, and insert the pending token link.
    /// Returns `Ok(false)` when a limit would be exceeded (nothing is
    /// persisted in that case).
    async fn create_room_score_attempt(
        &self,
        new: &NewRoomScoreAttempt,
        item_max_attempts: Option<u32>,
        room_max_attempts: Option<u32>,
    ) -> Result<bool, StorageError>;

    /// Find a room score token link by its core score token id.
    async fn find_room_score_link(
        &self,
        token_id: u64,
    ) -> Result<Option<RoomScoreLink>, StorageError>;

    /// Complete a room score token link idempotently: fills the score
    /// fields, updates the per-user playlist high score when the score
    /// qualifies (strictly higher total_score; failed scores are ignored
    /// for playlist rooms), and returns the completed link. Repeating the
    /// call with the same token returns the already stored link.
    async fn complete_room_score_link(
        &self,
        token_id: u64,
        score_id: ScoreId,
        passed: bool,
        accuracy: f64,
        total_score: i64,
        submitted_at: Timestamp,
    ) -> Result<RoomScoreLink, StorageError>;

    /// All playlist score link rows of a room (pending and completed).
    async fn room_score_links(&self, room_id: RoomId) -> Result<Vec<RoomScoreLink>, StorageError>;

    /// All per-user playlist high-score / attempt rows of a room.
    async fn room_high_scores(
        &self,
        room_id: RoomId,
    ) -> Result<Vec<PlaylistHighScore>, StorageError>;

    // --- durable room events (v0.7.0 follow-up) ---

    /// Append a room event, assigning the next monotonically increasing
    /// id. Events are returned in insertion/id order.
    async fn add_room_event(&self, new: &NewRoomEvent) -> Result<RoomEvent, StorageError>;

    /// Query a room's events with osu-web `RoomsController@events`
    /// pagination semantics (`after` takes precedence over `before`;
    /// results are returned in ascending id order).
    async fn room_events(
        &self,
        room_id: RoomId,
        query: &crate::events::RoomEventQuery,
    ) -> Result<Vec<RoomEvent>, StorageError>;

    /// `(MIN(id), MAX(id))` of a room's events, or `(0, 0)` when none.
    async fn room_event_bounds(&self, room_id: RoomId) -> Result<(u64, u64), StorageError>;

    /// Latest `game_started` event for a playlist item (for the
    /// playlist item `details` include in the events response).
    async fn room_playlist_game_started_event(
        &self,
        room_id: RoomId,
        playlist_item_id: u64,
    ) -> Result<Option<RoomEvent>, StorageError>;
}

/// Invite authorization policy (v0.11.0). Declared next to the
/// service that consumes it (ADR-0003); the composition root
/// implements it over the social friendship graph and the
/// preference service, so `nagoya-multiplayer` keeps no dependency
/// on `nagoya-social`.
#[async_trait]
pub trait InvitePolicy: Send + Sync {
    /// Whether `actor` may invite `target` to a multiplayer room.
    async fn allows_invite(&self, actor: UserId, target: UserId) -> bool;
}
