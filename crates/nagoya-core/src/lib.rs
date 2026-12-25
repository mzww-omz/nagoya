//! # nagoya-core
//!
//! Application services and storage ports for Nagoya (ADR-0001, ADR-0003).
//!
//! - **Ports** ([`ports`]): repository traits declared next to the services
//!   that use them. Implementations live in `nagoya-storage`.
//! - **Services**: [`AccountService`] (registration, authentication),
//!   [`SessionService`] (login, resolution, revocation, expiry) and
//!   [`PresenceService`] (ephemeral online state with bounded per-session
//!   event queues).
//!
//! This crate depends only on `nagoya-domain` and `nagoya-auth`. It knows
//! nothing about Bancho packets, HTTP or database technologies — gateways
//! translate protocol traffic into these service calls, and business logic
//! is never duplicated between gateways.

mod accounts;
mod favourites;
mod media;
mod news;
mod preferences;
mod presence;
mod rank_history;
mod ranking;
mod replays;
mod scores;
mod sessions;

pub mod ports;

pub use accounts::{AccountService, AuthError, AuthRateLimit, RegisterError};
pub use favourites::{FavouriteError, FavouriteService};
pub use media::{extract_cover_from_archive, MediaConfig, MediaError, MediaService};
pub use news::{
    slugify, year_start_unix, NewNewsPost, NewsError, NewsPost, NewsService, UpdateNewsPost,
};
pub use ports::{
    FavouriteRepository, GlobalRankingSort, MediaBlobStore, MediaRepository, NewScoreToken,
    NewSession, NewUser, NewsRepository, PlayerExtraStatistics, PlayerGradeCounts,
    PreferenceRepository, RankHistoryRepository, ReplayBlobStore, ScoreRecord, ScoreRepository,
    ScoreToken, ScoreTokenRepository, ScoreTokenState, ScoreTotals, SessionRepository, StatsUpdate,
    StorageError, StoredReplay, StoredUser, TokenConsumeResult, UserRepository, UserScoreKind,
    UserScoresQuery,
};
pub use preferences::PreferenceService;
pub use presence::{PresenceEvent, PresenceService, StatusCommand, MAXQUEUED_EVENTS};
pub use rank_history::{RankHistoryConfig, RankHistoryError, RankHistoryService};
pub use ranking::{LeaderboardEntry, RankingError, RankingService, RecalculateReport};
pub use replays::{ReplayError, ReplayService, MAX_REPLAY_BYTES};
pub use scores::{ScoreService, SubmitError, SubmitOutcome};
pub use sessions::{SessionError, SessionService};
