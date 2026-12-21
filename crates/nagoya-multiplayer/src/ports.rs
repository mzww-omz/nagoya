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
use nagoya_domain::{
    BeatmapId, MatchResult, MatchScoreEntry, RoomChatMessage, RoomId, Ruleset, TeamMode,
    Timestamp, UserId, WinCondition,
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

/// Persistence port for durable multiplayer data: match results and
/// room chat history.
#[async_trait]
pub trait MultiplayerRepository: Send + Sync {
    /// Persist a match result together with its score entries,
    /// atomically (one transaction). The result ID is assigned by the
    /// adapter.
    async fn record_match_result(
        &self,
        new: &NewMatchResult,
    ) -> Result<MatchResult, StorageError>;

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
}
