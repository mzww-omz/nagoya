//! Storage ports (hexagonal architecture, ADR-0003).
//!
//! Traits are declared here, next to the services that consume them;
//! adapters (in-memory, PostgreSQL) live in `nagoya-storage`.

use async_trait::async_trait;
use nagoya_auth::TokenDigest;
use nagoya_domain::{
    ClientKind, CredentialKind, PlayerSession, SessionId, SessionState, Timestamp, User, UserId,
};
use thiserror::Error;

/// Errors returned by storage adapters.
#[derive(Debug, Error)]
pub enum StorageError {
    #[error("a user with that name already exists")]
    DuplicateUsername,
    #[error("a score with that submission key already exists")]
    DuplicateSubmission,
    #[error("a message with that client UUID already exists")]
    DuplicateMessage,
    #[error("storage operation failed: {0}")]
    Other(String),
}

/// A user record together with its stored credential hash.
#[derive(Debug, Clone)]
pub struct StoredUser {
    pub user: User,
    /// PHC-format Argon2id hash of the credential string.
    pub credential_hash: String,
}

/// The data required to create a user. The ID is assigned by the adapter.
#[derive(Debug, Clone)]
pub struct NewUser {
    pub username: String,
    pub credential_kind: CredentialKind,
    pub credential_hash: String,
    pub created_at: Timestamp,
}

/// The data required to create a session. The ID is assigned by the
/// adapter. Only token digests are stored, never bearer tokens.
#[derive(Debug, Clone)]
pub struct NewSession {
    pub user_id: UserId,
    pub client_kind: ClientKind,
    pub token_digest: TokenDigest,
    /// OAuth refresh token digest (lazer gateway); `None` for stable
    /// Bancho sessions.
    pub refresh_token_digest: Option<TokenDigest>,
    pub created_at: Timestamp,
    pub expires_at: Timestamp,
}

/// Persistence port for user accounts.
#[async_trait]
pub trait UserRepository: Send + Sync {
    /// Create a user, assigning the next user ID.
    ///
    /// Returns [`StorageError::DuplicateUsername`] if the name is taken
    /// (case-insensitive comparison is the adapter's responsibility).
    async fn create_user(&self, new: &NewUser) -> Result<StoredUser, StorageError>;

    /// Find a user by exact username.
    async fn find_user_by_name(&self, username: &str) -> Result<Option<StoredUser>, StorageError>;

    /// Find a user by ID.
    async fn find_user_by_id(&self, id: UserId) -> Result<Option<StoredUser>, StorageError>;
}

/// Persistence port for player sessions.
#[async_trait]
pub trait SessionRepository: Send + Sync {
    /// Create a session, assigning the next session ID.
    async fn create_session(&self, new: &NewSession) -> Result<PlayerSession, StorageError>;

    /// Find a session by its access token digest.
    async fn find_session_by_digest(
        &self,
        digest: &TokenDigest,
    ) -> Result<Option<PlayerSession>, StorageError>;

    /// Find a session by its OAuth refresh token digest (lazer gateway).
    async fn find_session_by_refresh_digest(
        &self,
        digest: &TokenDigest,
    ) -> Result<Option<PlayerSession>, StorageError>;

    /// Rotate a session's token digests (OAuth refresh flow) and extend
    /// its expiry. The session ID and user stay the same.
    ///
    /// Compare-and-swap: the rotation only applies while the session is
    /// active and its current refresh token digest still equals
    /// `expected_refresh_digest` (the digest the client presented).
    /// Returns `Ok(false)` when the session no longer matches — another
    /// rotation won the race (concurrent refresh-token use) or the session
    /// was revoked meanwhile — and the caller must not issue tokens.
    async fn rotate_session_tokens(
        &self,
        id: SessionId,
        expected_refresh_digest: Option<TokenDigest>,
        access_digest: TokenDigest,
        refresh_digest: Option<TokenDigest>,
        expires_at: Timestamp,
    ) -> Result<bool, StorageError>;

    /// Update the last-seen timestamp.
    async fn touch_session(&self, id: SessionId, at: Timestamp) -> Result<(), StorageError>;

    /// Transition a session's state (revocation, expiry).
    async fn set_session_state(
        &self,
        id: SessionId,
        state: SessionState,
    ) -> Result<(), StorageError>;

    /// Delete sessions expired before `now`. Returns the number removed.
    async fn delete_expired_sessions(&self, now: Timestamp) -> Result<u64, StorageError>;
}

/// The statistics effects of a recorded score, applied in the same
/// transaction as the score insert.
#[derive(Debug, Clone)]
pub struct StatsUpdate {
    pub user_id: UserId,
    pub ruleset: nagoya_domain::Ruleset,
    pub category: nagoya_domain::RankingCategory,
    pub partition: nagoya_domain::RankingPartition,
    pub play_count_delta: i64,
    pub pass_count_delta: i64,
    /// Total score of competitive scores only.
    pub ranked_score_delta: i64,
    /// Total score of all accepted scores.
    pub total_score_delta: i64,
    /// Recomputed weighted totals when the score is competitive
    /// Vanilla with calculated pp; the adapter also refreshes the
    /// player's global rank within the bucket.
    pub weighted_pp: Option<f64>,
    pub weighted_accuracy: Option<f64>,
}

/// A score submission to record atomically with its statistics effects.
#[derive(Debug, Clone)]
pub struct ScoreRecord {
    /// The score to store. `id` is assigned by the adapter; pass
    /// `ScoreId(0)` as a placeholder.
    pub score: nagoya_domain::Score,
    pub stats: StatsUpdate,
}

/// Persistence port for scores, leaderboards and player statistics.
///
/// `record_submission` is the transactional boundary: the score insert
/// and its statistics effects succeed or fail together.
#[async_trait]
pub trait ScoreRepository: Send + Sync {
    /// Atomically insert the score and apply the statistics update.
    ///
    /// Returns [`StorageError::DuplicateSubmission`] when the (user,
    /// submission key) pair already exists — the idempotency guarantee.
    async fn record_submission(
        &self,
        record: &ScoreRecord,
    ) -> Result<nagoya_domain::Score, StorageError>;

    /// Find a score by its idempotency key.
    async fn find_by_submission_key(
        &self,
        user_id: UserId,
        key: &str,
    ) -> Result<Option<nagoya_domain::Score>, StorageError>;

    /// Find a score by ID.
    async fn find_score(
        &self,
        id: nagoya_domain::ScoreId,
    ) -> Result<Option<nagoya_domain::Score>, StorageError>;

    /// Competitive scores on a beatmap in a bucket, ordered by the
    /// category policy ([`nagoya_ranking::compare_scores`]), paginated.
    async fn leaderboard(
        &self,
        query: &nagoya_ranking::LeaderboardQuery,
    ) -> Result<nagoya_ranking::Page<nagoya_domain::Score>, StorageError>;

    /// The player's best competitive score on a beatmap in a bucket.
    async fn player_best(
        &self,
        user_id: UserId,
        beatmap_id: nagoya_domain::BeatmapId,
        ruleset: nagoya_domain::Ruleset,
        category: nagoya_domain::RankingCategory,
        partition: nagoya_domain::RankingPartition,
    ) -> Result<Option<nagoya_domain::Score>, StorageError>;

    /// The player's best competitive scores in a bucket, best first,
    /// limited (input to global aggregation).
    async fn player_bests(
        &self,
        user_id: UserId,
        ruleset: nagoya_domain::Ruleset,
        category: nagoya_domain::RankingCategory,
        partition: nagoya_domain::RankingPartition,
        limit: u32,
    ) -> Result<Vec<nagoya_domain::Score>, StorageError>;

    /// The player's statistics in a bucket.
    async fn player_statistics(
        &self,
        user_id: UserId,
        ruleset: nagoya_domain::Ruleset,
        category: nagoya_domain::RankingCategory,
        partition: nagoya_domain::RankingPartition,
    ) -> Result<Option<nagoya_domain::PlayerStatistics>, StorageError>;

    /// The global ranking within a bucket: players with a weighted pp
    /// total, ordered by weighted pp descending (ties by user ID),
    /// paginated.
    async fn global_ranking(
        &self,
        ruleset: nagoya_domain::Ruleset,
        category: nagoya_domain::RankingCategory,
        partition: nagoya_domain::RankingPartition,
        page: nagoya_ranking::PageRequest,
    ) -> Result<nagoya_ranking::Page<nagoya_domain::PlayerStatistics>, StorageError>;
}
