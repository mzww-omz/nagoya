//! # nagoya-domain
//!
//! The transport-independent domain model of the Nagoya server.
//!
//! Rules (ADR-0001): this crate depends only on `std`. It knows nothing
//! about Bancho packets, HTTP, databases or async runtimes. Client-specific
//! wire representations are converted at the gateway boundaries; original
//! client representations (e.g. legacy mod bitmasks vs lazer mod acronyms)
//! are preserved in [`ModConfiguration`] rather than reduced to a single
//! legacy bitmask.

mod beatmap;
mod channel;
mod client;
mod country;
mod ids;
mod judgement;
mod media;
mod mods;
mod multiplayer;
mod preferences;
mod ranking;
mod ruleset;
mod score;
mod session;
mod time;
mod user;

pub use beatmap::{BeatmapIdentity, BeatmapMetadata, BeatmapSetMetadata, BeatmapStatus};
pub use channel::{Channel, PrivateConversation};
pub use client::{ClientKind, CredentialKind};
pub use country::CountryCode;
pub use ids::{
    BeatmapId, BeatmapsetId, RoomId, ScoreId, SessionId, UserId, Username, UsernameError,
};
pub use judgement::{JudgementResult, JudgementStatistics, LazerJudgementStats};
pub use media::{ImageFormat, MediaAsset, MediaId, MediaKind, MediaVariant, NewMediaAsset};
pub use mods::{legacy_bits, ModConfiguration};
pub use multiplayer::{
    MatchCountdown, MatchPhase, MatchResult, MatchScoreEntry, MultiplayerRoom, PlayerSlot,
    PlaylistError, PlaylistItem, QueueMode, Readiness, RoomChatMessage, RoomKind, RoomSettings,
    RoomSettingsError, RoomSnapshot, RoomState, SlotIndex, SlotScore, SlotState, Team, TeamMode,
    WinCondition, MAX_SLOTS,
};
pub use preferences::{
    InvitePermission, PmPermission, PresenceVisibility, UserPreferences, Visibility,
};
pub use ranking::{PlayerStatistics, RankHistoryPoint, RankingCategory, RankingPartition};
pub use ruleset::{GameMode, Ruleset};
pub use score::{
    AccuracySource, Grade, HitCounts, PerformanceAttributes, ReplayFormat, ReplayReference, Score,
    UnrankedReason,
};
pub use session::{PlayerSession, SessionState};
pub use time::Timestamp;
pub use user::{ClientPrivileges, Presence, User, UserAction, UserStats};
