//! Storage ports (hexagonal architecture, ADR-0003).
//!
//! Traits are declared here, next to the services that consume them;
//! adapters (in-memory, PostgreSQL) live in `nagoya-storage`.

use async_trait::async_trait;
use nagoya_auth::TokenDigest;
use nagoya_domain::{
    BeatmapId, BeatmapsetId, ClientKind, CredentialKind, ImageFormat, MediaAsset, MediaId,
    MediaVariant, NewMediaAsset, PlayerSession, RankingCategory, RankingPartition, Ruleset,
    ScoreId, SessionId, SessionState, Timestamp, User, UserId,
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

    /// Search users by a case-insensitive username substring (lazer
    /// `SearchUsersRequest`, v0.5.0). Returns the matching users and the
    /// total number of matches (before pagination). Ordering is
    /// deterministic: exact match first, then prefix matches, then
    /// remaining substring matches, each group by username ascending
    /// (case-insensitive) and user ID. Restricted accounts are excluded
    /// by the adapter (they are treated as nonexistent, project policy).
    async fn search_users(
        &self,
        query: &str,
        limit: u32,
        offset: u32,
    ) -> Result<(Vec<User>, u64), StorageError>;

    /// Update a user's credential hash (v0.9.0: password change).
    /// Returns `Ok(false)` when the user does not exist.
    async fn update_credential(
        &self,
        user_id: UserId,
        credential_hash: &str,
    ) -> Result<bool, StorageError>;

    /// Set a user's country code (v0.9.0: optional user-controlled
    /// ISO 3166-1 alpha-2). `None` clears the country. Returns `Ok(false)`
    /// when the user does not exist.
    async fn set_country(
        &self,
        user_id: UserId,
        country: Option<nagoya_domain::CountryCode>,
    ) -> Result<bool, StorageError>;

    /// Set or clear a user's avatar media reference (v0.10.0).
    async fn set_avatar_media(
        &self,
        user_id: UserId,
        media_id: Option<MediaId>,
    ) -> Result<bool, StorageError>;

    /// Set or clear a user's profile cover media reference (v0.10.0).
    async fn set_profile_cover_media(
        &self,
        user_id: UserId,
        media_id: Option<MediaId>,
    ) -> Result<bool, StorageError>;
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

    /// List all sessions belonging to a user (any state), newest first
    /// (v0.9.0: web session management UI). Bounded by `limit`.
    async fn list_sessions_by_user(
        &self,
        user_id: UserId,
        limit: u32,
    ) -> Result<Vec<PlayerSession>, StorageError>;

    /// Revoke all active sessions of a user. Returns the number revoked
    /// (v0.9.0: logout-all / admin session revocation).
    async fn revoke_all_user_sessions(&self, user_id: UserId) -> Result<u64, StorageError>;

    /// Find a session by its ID (v0.9.1: ownership-checked session
    /// revocation without scanning the user's session list).
    async fn find_session_by_id(
        &self,
        id: SessionId,
    ) -> Result<Option<PlayerSession>, StorageError>;

    /// Revoke all active sessions of a user except `keep`. Returns the
    /// number revoked (v0.9.1: password change must invalidate every
    /// other session, not just the newest page of the session list).
    async fn revoke_all_user_sessions_except(
        &self,
        user_id: UserId,
        keep: SessionId,
    ) -> Result<u64, StorageError>;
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

/// Aggregate counters over all of a user's accepted scores in a
/// ranking bucket (input to full-ranking recalculation).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ScoreTotals {
    pub play_count: i64,
    pub pass_count: i64,
    /// Sum of total_score over competitive scores.
    pub ranked_score: i64,
    /// Sum of total_score over all accepted scores.
    pub total_score: i64,
}

/// The outcome of storing a replay blob.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredReplay {
    /// Opaque storage key (derived from the score id; never
    /// client-controlled path components).
    pub storage_key: String,
    /// MD5 of the stored payload (integrity verification).
    pub md5: String,
    /// Payload size in bytes.
    pub size: u64,
}

/// Blob storage for replay payloads (v0.4.1, transport-independent).
///
/// The replay *service* (nagoya-core) orchestrates validation and
/// metadata; this port only moves bytes. Adapters: local filesystem
/// (nagoya-storage) — object storage can be added without touching the
/// service or gateways.
#[async_trait]
pub trait ReplayBlobStore: Send + Sync {
    /// Atomically store a replay payload for a score. The write must be
    /// atomic (temp file + rename or equivalent): readers never observe
    /// partial payloads. Returns the storage key and checksum.
    ///
    /// Rejects payloads above the adapter's size limit.
    async fn put_replay(
        &self,
        score_id: nagoya_domain::ScoreId,
        format: nagoya_domain::ReplayFormat,
        bytes: &[u8],
    ) -> Result<StoredReplay, StorageError>;

    /// Read a replay payload by storage key, verifying it against the
    /// expected MD5 checksum. `Ok(None)` when the blob does not exist
    /// or fails the checksum (integrity failures are reported as
    /// absent — corrupt payloads are never served).
    async fn get_replay(
        &self,
        key: &str,
        expected_md5: &str,
    ) -> Result<Option<Vec<u8>>, StorageError>;

    /// Whether the blob exists and is readable.
    async fn replay_exists(&self, key: &str) -> Result<bool, StorageError>;

    /// Delete a replay blob (cleanup of orphaned uploads). Returns
    /// whether a blob was removed.
    async fn delete_replay(&self, key: &str) -> Result<bool, StorageError>;
}

/// The kind of a per-user score listing (lazer `ScoreType`,
/// `GetUserScoresRequest`; osu-web `UsersController@scores`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UserScoreKind {
    /// The user's best competitive score per beatmap, best first
    /// (osu-web `best`).
    Best,
    /// The user's most recent scores, newest first (osu-web `recent`).
    Recent,
    /// The user's best score per beatmap where that score currently
    /// holds leaderboard position 1 (osu-web `firsts`).
    Firsts,
    /// The user's pinned scores in pin display order (osu-web `pinned`).
    Pinned,
}

impl UserScoreKind {
    /// Parse the lazer wire name (`best`, `recent`, `firsts`, `pinned`).
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "best" => Some(Self::Best),
            "recent" => Some(Self::Recent),
            "firsts" => Some(Self::Firsts),
            "pinned" => Some(Self::Pinned),
            _ => None,
        }
    }
}

/// A per-user score listing query (v0.5.0).
#[derive(Debug, Clone, Copy)]
pub struct UserScoresQuery {
    pub user_id: UserId,
    pub ruleset: Ruleset,
    pub category: RankingCategory,
    pub partition: RankingPartition,
    pub kind: UserScoreKind,
    /// Include failed (not passed) scores (lazer `include_fails`).
    /// Only meaningful for [`UserScoreKind::Recent`]; the other kinds
    /// are competitive-only by definition.
    pub include_fails: bool,
    pub page: nagoya_ranking::PageRequest,
}

/// The sort column of a global ranking listing (v0.5.0; osu-web
/// `RankingController@index` `sort` parameter: `performance` orders by
/// pp, `score` by ranked score).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlobalRankingSort {
    /// Weighted pp descending, ties by user ID (osu-web `performance`).
    Performance,
    /// Ranked score descending, ties by user ID (osu-web `score`).
    Score,
}

impl GlobalRankingSort {
    /// Parse the osu-web sort name.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "performance" => Some(Self::Performance),
            "score" => Some(Self::Score),
            _ => None,
        }
    }
}

/// Persistence port for scores, leaderboards and player statistics.
///
/// `record_submission` is the transactional boundary: the score insert
/// and its statistics effects succeed or fail together.
/// Grade counts across all eligible scores in a ranking bucket
/// (v0.10.0 — computed from stored scores, never from a best/latest sample).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PlayerGradeCounts {
    pub ss: u64,
    pub s: u64,
    pub a: u64,
    pub b: u64,
    pub c: u64,
    pub d: u64,
    pub f: u64,
}

impl PlayerGradeCounts {
    pub fn record(&mut self, grade: nagoya_domain::Grade) {
        use nagoya_domain::Grade;
        match grade {
            Grade::X | Grade::XH => self.ss += 1,
            Grade::S | Grade::SH => self.s += 1,
            Grade::A => self.a += 1,
            Grade::B => self.b += 1,
            Grade::C => self.c += 1,
            Grade::D => self.d += 1,
            Grade::F | Grade::N => self.f += 1,
        }
    }
}

/// Extra per-player statistics derived from stored scores (bounded,
/// all-scores aggregation — not a latest/best sample).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlayerExtraStatistics {
    pub grade_counts: PlayerGradeCounts,
    pub maximum_combo: Option<u32>,
}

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

    /// The player's best competitive score on a beatmap in a bucket
    /// together with its 1-based position in the full leaderboard
    /// ordering (stable legacy leaderboard personal best, v0.4.2).
    async fn player_best_with_rank(
        &self,
        user_id: UserId,
        beatmap_id: nagoya_domain::BeatmapId,
        ruleset: nagoya_domain::Ruleset,
        category: nagoya_domain::RankingCategory,
        partition: nagoya_domain::RankingPartition,
    ) -> Result<Option<(nagoya_domain::Score, u32)>, StorageError>;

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

    /// The global ranking within a bucket with an explicit sort column
    /// (v0.5.0, lazer `GET /api/v2/rankings/{mode}/{type}`). Both sorts
    /// consider players with a weighted pp total (mirroring osu-web's
    /// `rank_score > 0` filter); the default implementation supports
    /// only [`GlobalRankingSort::Performance`] through
    /// [`ScoreRepository::global_ranking`].
    async fn global_ranking_sorted(
        &self,
        ruleset: nagoya_domain::Ruleset,
        category: nagoya_domain::RankingCategory,
        partition: nagoya_domain::RankingPartition,
        sort: GlobalRankingSort,
        page: nagoya_ranking::PageRequest,
    ) -> Result<nagoya_ranking::Page<nagoya_domain::PlayerStatistics>, StorageError> {
        match sort {
            GlobalRankingSort::Performance => {
                self.global_ranking(ruleset, category, partition, page)
                    .await
            }
            GlobalRankingSort::Score => Err(StorageError::Other(
                "score-sorted global ranking is not supported by this adapter".to_owned(),
            )),
        }
    }

    /// The global ranking within a bucket filtered to users who selected
    /// the given country code (v0.9.1: storage-level pushdown of the
    /// country filter, so pagination, totals and positions are computed
    /// within the filtered set rather than post-filtering a global
    /// page). Restricted users are excluded, mirroring the social
    /// semantics (ADR-0008). Semantics: entries keep their stored
    /// `global_rank`; the position within the country ranking is the
    /// 1-based index in this ordering (`page.offset + index + 1`).
    async fn global_ranking_sorted_in_country(
        &self,
        ruleset: nagoya_domain::Ruleset,
        category: nagoya_domain::RankingCategory,
        partition: nagoya_domain::RankingPartition,
        sort: GlobalRankingSort,
        country: nagoya_domain::CountryCode,
        page: nagoya_ranking::PageRequest,
    ) -> Result<nagoya_ranking::Page<nagoya_domain::PlayerStatistics>, StorageError>;

    /// All user IDs with at least one accepted score in a bucket
    /// (input to full-ranking recalculation), sorted ascending.
    async fn users_with_scores(
        &self,
        ruleset: nagoya_domain::Ruleset,
        category: nagoya_domain::RankingCategory,
        partition: nagoya_domain::RankingPartition,
    ) -> Result<Vec<UserId>, StorageError>;

    /// Aggregate counters over all of a user's accepted scores in a
    /// bucket (input to full-ranking recalculation).
    async fn user_score_totals(
        &self,
        user_id: UserId,
        ruleset: nagoya_domain::Ruleset,
        category: nagoya_domain::RankingCategory,
        partition: nagoya_domain::RankingPartition,
    ) -> Result<ScoreTotals, StorageError>;

    /// All-scores grade counts + maximum combo for one player bucket
    /// (v0.10.0). Does not sample best/recent lists.
    async fn player_extra_statistics(
        &self,
        user_id: UserId,
        ruleset: nagoya_domain::Ruleset,
        category: nagoya_domain::RankingCategory,
        partition: nagoya_domain::RankingPartition,
    ) -> Result<PlayerExtraStatistics, StorageError>;

    /// Country-filtered performance rank for one player (v0.10.0):
    /// matches the `?country=XX` performance ranking semantics; `None`
    /// when the user has no country, is restricted, or is unranked.
    async fn country_rank(
        &self,
        user_id: UserId,
        ruleset: nagoya_domain::Ruleset,
        category: nagoya_domain::RankingCategory,
        partition: nagoya_domain::RankingPartition,
    ) -> Result<Option<u32>, StorageError>;

    /// All player statistics for a bucket (rank-history snapshots,
    /// v0.10.0), ordered by performance rank (weighted pp desc, user id asc).
    async fn all_player_statistics(
        &self,
        ruleset: nagoya_domain::Ruleset,
        category: nagoya_domain::RankingCategory,
        partition: nagoya_domain::RankingPartition,
    ) -> Result<Vec<nagoya_domain::PlayerStatistics>, StorageError>;

    /// Transactionally replace every statistics row of a bucket with
    /// `rows` (full-ranking recalculation, v0.4.1). The rows carry
    /// their final global ranks; the replacement is all-or-nothing so
    /// a failed recalculation never leaves a partially rebuilt bucket.
    async fn replace_bucket_statistics(
        &self,
        ruleset: nagoya_domain::Ruleset,
        category: nagoya_domain::RankingCategory,
        partition: nagoya_domain::RankingPartition,
        rows: &[nagoya_domain::PlayerStatistics],
    ) -> Result<(), StorageError>;

    /// Attach replay metadata to a stored score (v0.4.1). Called only
    /// after the blob was durably stored and checksummed, so
    /// `score.replay.is_some()` always implies a blob existed at attach
    /// time. Returns `Ok(false)` when the score does not exist.
    async fn set_score_replay(
        &self,
        score_id: nagoya_domain::ScoreId,
        replay: &nagoya_domain::ReplayReference,
    ) -> Result<bool, StorageError>;

    /// Clear a score's replay metadata (v0.4.1) — used to re-synchronize
    /// records when the blob is found missing (orphaned metadata).
    /// Returns `Ok(false)` when the score does not exist.
    async fn clear_score_replay(
        &self,
        score_id: nagoya_domain::ScoreId,
    ) -> Result<bool, StorageError>;

    /// A per-user score listing (v0.5.0): best / recent / firsts /
    /// pinned, paginated, deterministically ordered. Semantics per
    /// [`UserScoreKind`]; `Best`/`Firsts`/`Pinned` consider competitive
    /// scores only, `Recent` considers all accepted scores of the user
    /// in the bucket (failed ones only when `include_fails`).
    async fn user_scores(
        &self,
        query: &UserScoresQuery,
    ) -> Result<nagoya_ranking::Page<nagoya_domain::Score>, StorageError>;

    /// Pin or unpin a score for a user (v0.5.0, lazer
    /// `PUT/DELETE /api/v2/score-pins/{score}`). Authorization: only the
    /// score's owner may pin it — the adapter verifies the (user, score)
    /// pair and returns `Ok(false)` when the score does not exist or
    /// belongs to another user. Pinning is idempotent.
    async fn set_score_pinned(
        &self,
        user_id: UserId,
        score_id: nagoya_domain::ScoreId,
        pinned: bool,
    ) -> Result<bool, StorageError>;

    /// Whether the user has pinned the score (v0.5.0; feeds
    /// `current_user_attributes.pin` in score JSON).
    async fn score_pinned(
        &self,
        user_id: UserId,
        score_id: nagoya_domain::ScoreId,
    ) -> Result<bool, StorageError>;

    /// The 1-based position of a competitive score on its own beatmap
    /// leaderboard (v0.5.0; feeds `rank_global` in score details).
    /// Returns `Ok(None)` when the score does not exist or is not
    /// competitive (unranked scores have no leaderboard position).
    async fn score_position(
        &self,
        score_id: nagoya_domain::ScoreId,
    ) -> Result<Option<u32>, StorageError>;
}

/// Persistence port for beatmapset favourites (v0.5.0).
///
/// Favourites are per-user marks on beatmapset IDs; the beatmap content
/// itself comes from the configured providers, so this port stores only
/// the (user, set) relationship. Adapters: in-memory and PostgreSQL
/// (migration 0011).
#[async_trait]
pub trait FavouriteRepository: Send + Sync {
    /// Mark or unmark a beatmapset as favoured by the user. Idempotent.
    async fn set_favourite(
        &self,
        user_id: UserId,
        set_id: BeatmapsetId,
        favourite: bool,
    ) -> Result<(), StorageError>;

    /// Whether the user has favoured the beatmapset.
    async fn is_favourite(
        &self,
        user_id: UserId,
        set_id: BeatmapsetId,
    ) -> Result<bool, StorageError>;

    /// All beatmapset IDs the user has favoured, ascending (input to
    /// the `s=favourites` search filter and `has_favourited`).
    async fn favourite_set_ids(&self, user_id: UserId) -> Result<Vec<BeatmapsetId>, StorageError>;

    /// The user's favoured beatmapset IDs, oldest-favourited first,
    /// paginated (lazer `GET /api/v2/me/beatmapset-favourites` is
    /// unpaginated; the page port bounds operator-facing listings).
    async fn favourites_page(
        &self,
        user_id: UserId,
        page: nagoya_ranking::PageRequest,
    ) -> Result<nagoya_ranking::Page<BeatmapsetId>, StorageError>;

    /// The number of users that favoured a beatmapset (feeds
    /// `favourite_count` in set JSON).
    async fn favourite_count(&self, set_id: BeatmapsetId) -> Result<u64, StorageError>;
}

/// Persistence port for news posts (v0.8.0).
///
/// News posts are operator-published announcements served by
/// `GET /api/v2/news` and the web platform. Adapters: in-memory and
/// PostgreSQL (migration 0017).
#[async_trait]
pub trait NewsRepository: Send + Sync {
    /// Insert a visible post; the adapter assigns the ID. Duplicate slugs
    /// are rejected by the adapter (unique constraint).
    async fn create_news_post(
        &self,
        new: &crate::news::NewNewsPost,
    ) -> Result<crate::news::NewsPost, StorageError>;

    /// Insert a post with an explicit visibility state (v0.10.0 drafts).
    async fn create_news_post_with_visibility(
        &self,
        new: &crate::news::NewNewsPost,
        visible: bool,
    ) -> Result<crate::news::NewsPost, StorageError>;

    /// Find a post by ID (visible or hidden; callers filter).
    async fn find_news_post(&self, id: u64) -> Result<Option<crate::news::NewsPost>, StorageError>;

    /// Save editable fields of an existing post (slug/title/body/timestamps/
    /// visibility/artwork). Returns the updated post, or `None` when missing.
    async fn save_news_post(
        &self,
        post: &crate::news::NewsPost,
    ) -> Result<Option<crate::news::NewsPost>, StorageError>;

    /// All posts including drafts, newest first, bounded and cursor-paged
    /// (moderator management, v0.10.0).
    async fn list_all_news(
        &self,
        limit: u32,
        before: Option<(i64, u64)>,
    ) -> Result<Vec<crate::news::NewsPost>, StorageError>;

    /// Permanently remove a post (v0.10.0). Returns whether it existed.
    async fn delete_news_post(&self, id: u64) -> Result<bool, StorageError>;

    /// Visible posts, newest first ((published_at, id) descending).
    /// `published_range` is an optional half-open unix-seconds range
    /// (year filter); `before` is an exclusive (published_at, id)
    /// cursor; `limit` caps the result count.
    async fn list_visible_news(
        &self,
        published_range: Option<(i64, i64)>,
        limit: u32,
        before: Option<(i64, u64)>,
    ) -> Result<Vec<crate::news::NewsPost>, StorageError>;

    /// Distinct publish years of visible posts, descending.
    async fn news_years(&self) -> Result<Vec<i64>, StorageError>;
}

/// The lifecycle state of a pending score submission token.
///
/// Explicit states (v0.4.1): a token is created `Pending`, transitions
/// to `Consumed` exactly once when its score is recorded (atomic
/// compare-and-swap), and to `Expired` when its lifetime passes.
/// Pending tokens survive process restarts when the PostgreSQL adapter
/// is used, so a client retry after a restart can still submit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScoreTokenState {
    Pending,
    Consumed,
    Expired,
}

impl ScoreTokenState {
    /// Stable storage name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Consumed => "consumed",
            Self::Expired => "expired",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "pending" => Some(Self::Pending),
            "consumed" => Some(Self::Consumed),
            "expired" => Some(Self::Expired),
            _ => None,
        }
    }
}

/// A pending score submission token (the idempotency key of a solo
/// score submission).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScoreToken {
    pub id: u64,
    pub user_id: UserId,
    pub beatmap_id: BeatmapId,
    pub ruleset: Ruleset,
    pub state: ScoreTokenState,
    pub created_at: Timestamp,
    pub expires_at: Timestamp,
    /// The score that consumed the token, once consumed.
    pub score_id: Option<ScoreId>,
}

impl ScoreToken {
    /// True when the token can still accept a submission at `now`.
    pub fn is_live(&self, now: Timestamp) -> bool {
        self.state == ScoreTokenState::Pending && now.unix() < self.expires_at.unix()
    }
}

/// The data required to create a score token. The ID is assigned by
/// the adapter (within the client's signed 64-bit range).
#[derive(Debug, Clone)]
pub struct NewScoreToken {
    pub user_id: UserId,
    pub beatmap_id: BeatmapId,
    pub ruleset: Ruleset,
    pub created_at: Timestamp,
    pub expires_at: Timestamp,
}

/// The outcome of an atomic token consumption.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenConsumeResult {
    /// The compare-and-swap won: the token transitioned from pending
    /// to consumed by this score.
    Consumed,
    /// The token was already consumed; `score_id` names the consuming
    /// score (a concurrent retry of the same submission, or a replay).
    AlreadyConsumed { score_id: ScoreId },
    /// The token is not pending (unknown or expired).
    NotPending,
}

/// Persistence port for pending score submission tokens (v0.4.1).
///
/// Replaces the v0.4.0 in-memory-only token store: tokens are bound to
/// account, beatmap and ruleset, expire explicitly, transition
/// atomically, and — with the PostgreSQL adapter — survive process
/// restarts so interrupted submissions can be retried safely.
#[async_trait]
pub trait ScoreTokenRepository: Send + Sync {
    /// Create a pending token, assigning its ID. IDs stay within the
    /// client's signed 64-bit range (ppy/osu `APIScoreToken.ID` is a
    /// signed long; larger ids overflow its reader).
    async fn create_token(&self, new: &NewScoreToken) -> Result<ScoreToken, StorageError>;

    /// Find a token by ID, whatever its state (callers check
    /// [`ScoreToken::is_live`]).
    async fn find_token(&self, id: u64) -> Result<Option<ScoreToken>, StorageError>;

    /// Atomically transition a pending token to consumed by `score_id`.
    ///
    /// Compare-and-swap: exactly one concurrent caller observes
    /// [`TokenConsumeResult::Consumed`]; losers observe
    /// `AlreadyConsumed` (and must return the originally stored score)
    /// or `NotPending`.
    async fn consume_token(
        &self,
        id: u64,
        score_id: ScoreId,
    ) -> Result<TokenConsumeResult, StorageError>;

    /// Mark pending tokens whose expiry passed as expired. Returns the
    /// number transitioned. Correctness never depends on this cleanup
    /// (callers check `expires_at`); it bounds storage growth.
    async fn expire_tokens(&self, now: Timestamp) -> Result<u64, StorageError>;
}

/// Persistence port for typed media metadata and references (v0.10.0).
///
/// Blob bytes live behind [`MediaBlobStore`]; this port records asset
/// metadata, ownership and the references from users, beatmap sets and
/// news posts. Adapters: in-memory and PostgreSQL (migration 0019).
#[async_trait]
pub trait MediaRepository: Send + Sync {
    /// Record a new asset and assign its stable ID.
    async fn create_media_asset(&self, new: &NewMediaAsset) -> Result<MediaAsset, StorageError>;

    /// Find one media asset by ID.
    async fn find_media_asset(&self, id: MediaId) -> Result<Option<MediaAsset>, StorageError>;

    /// Delete a media asset metadata row. Returns `true` when a row was
    /// removed.
    async fn delete_media_asset(&self, id: MediaId) -> Result<bool, StorageError>;

    /// Number of live references to an asset across users, beatmap sets
    /// and news posts. Used before deletion and by orphan cleanup.
    async fn media_reference_count(&self, id: MediaId) -> Result<u64, StorageError>;

    /// Unreferenced assets created at or before `older_than`, oldest
    /// first, capped at `limit` (orphan cleanup / bounded sweep).
    async fn list_unreferenced_media(
        &self,
        older_than: Timestamp,
        limit: u32,
    ) -> Result<Vec<MediaAsset>, StorageError>;

    /// Current cover asset for a beatmapset, when attached.
    async fn get_beatmap_cover(&self, beatmapset_id: u64) -> Result<Option<MediaId>, StorageError>;

    /// Batch cover lookup for search/list rendering.
    async fn get_beatmap_covers(
        &self,
        beatmapset_ids: &[u64],
    ) -> Result<std::collections::HashMap<u64, MediaId>, StorageError>;

    /// Stored media usage of one owner: (asset count, total bytes).
    /// v0.11.0 quota accounting.
    async fn user_media_usage(&self, owner_id: UserId) -> Result<(u64, u64), StorageError>;

    /// Global stored media usage: (asset count, total bytes).
    /// v0.11.0 quota accounting.
    async fn total_media_usage(&self) -> Result<(u64, u64), StorageError>;

    /// The heaviest media owners: (user id, asset count, bytes),
    /// descending by bytes, capped at `limit` (v0.11.0 operator
    /// visibility).
    async fn list_media_usage_by_owner(
        &self,
        limit: u32,
    ) -> Result<Vec<(UserId, u64, u64)>, StorageError>;

    /// Attach or replace a beatmapset cover reference. Returns the previous
    /// media ID when one existed.
    async fn set_beatmap_cover(
        &self,
        beatmapset_id: u64,
        media_id: MediaId,
        updated_at: Timestamp,
    ) -> Result<Option<MediaId>, StorageError>;

    /// Remove a beatmapset cover reference, returning the previous media ID.
    async fn remove_beatmap_cover(
        &self,
        beatmapset_id: u64,
    ) -> Result<Option<MediaId>, StorageError>;
}

/// Blob storage for media variants (v0.10.0). Filesystem adapter in
/// `nagoya-storage`; object storage can implement the same port without
/// touching the media service or gateways.
#[async_trait]
pub trait MediaBlobStore: Send + Sync {
    /// Atomically store a variant blob. Keys are derived from the media ID,
    /// variant and format — never from client filenames.
    async fn put_media_blob(
        &self,
        id: MediaId,
        variant: MediaVariant,
        format: ImageFormat,
        bytes: &[u8],
    ) -> Result<(), StorageError>;

    /// Read a variant blob, or `Ok(None)` when absent.
    async fn get_media_blob(
        &self,
        id: MediaId,
        variant: MediaVariant,
        format: ImageFormat,
    ) -> Result<Option<Vec<u8>>, StorageError>;

    /// Remove every stored variant blob for an asset.
    async fn delete_media_blobs(&self, id: MediaId) -> Result<(), StorageError>;
}

/// Persistence port for historical ranking snapshots (v0.10.0,
/// migration 0020). Bounded retention + indexed per-user queries; both
/// memory and PostgreSQL adapters implement it.
#[async_trait]
pub trait RankHistoryRepository: Send + Sync {
    /// Insert a batch of snapshot points idempotently (duplicate
    /// user/ruleset/category/partition/recorded_at rows are ignored).
    /// Returns the number of newly inserted rows.
    async fn record_rank_history(
        &self,
        points: &[nagoya_domain::RankHistoryPoint],
    ) -> Result<u64, StorageError>;

    /// Newest-first history for one user/ruleset bucket, optionally only
    /// points at/after `since` (unix seconds), capped at `limit`.
    async fn list_rank_history(
        &self,
        user_id: UserId,
        ruleset: nagoya_domain::Ruleset,
        category: nagoya_domain::RankingCategory,
        partition: nagoya_domain::RankingPartition,
        since: Option<i64>,
        limit: u32,
    ) -> Result<Vec<nagoya_domain::RankHistoryPoint>, StorageError>;

    /// Delete snapshots older than `before`. Returns rows removed.
    async fn prune_rank_history(&self, before: Timestamp) -> Result<u64, StorageError>;
}

/// Per-user notification and privacy preferences (v0.11.0, Nagoya
/// extension). Adapters return [`UserPreferences::default`] for users
/// without a stored row, so upgrades are behavior-preserving.
/// Adapters: in-memory and PostgreSQL (migration 0021).
#[async_trait]
pub trait PreferenceRepository: Send + Sync {
    /// The user's preferences, or the behavior-preserving defaults
    /// when no row exists.
    async fn get_preferences(
        &self,
        user_id: UserId,
    ) -> Result<nagoya_domain::UserPreferences, StorageError>;

    /// Upsert the user's preferences.
    async fn set_preferences(
        &self,
        user_id: UserId,
        preferences: &nagoya_domain::UserPreferences,
        updated_at: Timestamp,
    ) -> Result<(), StorageError>;
}
