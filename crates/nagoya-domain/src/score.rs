//! Scores, replays and performance attributes.
//!
//! Client-reported values and server-validated values are distinct fields
//! (project requirements §9). A client-provided pp value is never trusted:
//! `performance` is computed server-side and records the algorithm version
//! and normalized inputs so scores can be recalculated later (§12).

use crate::client::ClientKind;
use crate::ids::{BeatmapId, ScoreId, UserId};
use crate::mods::ModConfiguration;
use crate::ranking::RankingCategory;
use crate::ruleset::Ruleset;
use crate::time::Timestamp;

/// The format of a stored replay, preserving the original client format
/// (project requirements §13: "Preserve original replay formats").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReplayFormat {
    /// osu!stable .osr binary replay.
    StableOsr,
    /// osu!lazer JSON-encoded replay frames.
    LazerJson,
}

/// A reference to stored replay data. The blob itself lives in object
/// storage or on disk; this type is the domain-level pointer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplayReference {
    pub score_id: ScoreId,
    pub format: ReplayFormat,
    /// Opaque storage key (object storage path or file name).
    pub storage_key: String,
    /// MD5 of the replay payload, for integrity verification.
    pub md5: String,
}

/// Server-computed performance attributes for a score.
#[derive(Debug, Clone, PartialEq)]
pub struct PerformanceAttributes {
    /// Computed performance points. Never client-provided.
    pub pp: f64,
    /// Identifier of the algorithm version used (e.g. the rosu-pp version
    /// and per-ruleset algorithm revision), so scores can be recalculated
    /// deterministically later.
    pub algorithm_version: String,
    /// Digest of the normalized calculation inputs (beatmap file hash,
    /// mods, accuracy, combo, ...), so recalculation can detect input
    /// drift.
    pub inputs_digest: String,
}

/// A submitted score.
#[derive(Debug, Clone, PartialEq)]
pub struct Score {
    pub id: ScoreId,
    pub user_id: UserId,
    pub beatmap_id: BeatmapId,
    pub ruleset: Ruleset,
    /// The mods exactly as the client reported them.
    pub mods: ModConfiguration,
    pub ranking_category: RankingCategory,
    /// Which client submitted the score; stable and lazer scoring semantics
    /// are kept distinct (§9).
    pub client_kind: ClientKind,
    /// Client-reported values (unvalidated):
    pub client_total_score: i64,
    pub client_accuracy: f32,
    pub client_max_combo: u32,
    pub client_mods_bits: u32,
    /// Server-validated values:
    pub validated: bool,
    /// Server-computed performance attributes, present once calculated.
    pub performance: Option<PerformanceAttributes>,
    pub submitted_at: Timestamp,
}
