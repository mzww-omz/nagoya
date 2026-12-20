//! Scores, replays and performance attributes.
//!
//! Client-reported values and server-validated values are distinct fields
//! (project requirements §9). A client-provided pp value is never trusted:
//! `performance` is computed server-side and records the algorithm version
//! and normalized inputs so scores can be recalculated later (§12).

use crate::client::ClientKind;
use crate::ids::{BeatmapId, ScoreId, UserId};
use crate::judgement::LazerJudgementStats;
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

/// Judgement counts of a play, normalized across clients.
///
/// Stable reports n300/n100/n50/ngeki/nkatu/nmiss directly; lazer
/// statistics are mapped onto these at the gateway boundary
/// (great→n300, ok→n100, meh→n50, miss→n_miss; mania perfect→n_geki,
/// good→n_katu).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HitCounts {
    pub n300: u32,
    pub n100: u32,
    pub n50: u32,
    pub n_geki: u32,
    pub n_katu: u32,
    pub n_miss: u32,
}

impl HitCounts {
    /// Total counted judgements for a ruleset (geki/katu are separate
    /// judgements in mania and subsets elsewhere).
    pub fn total(&self, ruleset: Ruleset) -> u32 {
        match ruleset {
            Ruleset::Osu => self.n300 + self.n100 + self.n50 + self.n_miss,
            Ruleset::Taiko => self.n300 + self.n100 + self.n_miss,
            Ruleset::Catch => self.n300 + self.n100 + self.n50 + self.n_katu + self.n_miss,
            Ruleset::Mania => {
                self.n300 + self.n100 + self.n50 + self.n_geki + self.n_katu + self.n_miss
            }
        }
    }

    /// True when no judgements were counted at all.
    pub fn is_empty(&self, ruleset: Ruleset) -> bool {
        self.total(ruleset) == 0
    }
}

/// Where the authoritative accuracy value of a score came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccuracySource {
    /// Recomputed server-side from the judgement counts; cross-checked
    /// against the client-reported value when one was sent.
    ServerComputed,
    /// Taken from the client report because the mapped counts do not
    /// fully determine accuracy (lazer slider-tick scoring). Scores
    /// with this source are not competitive.
    ClientReported,
}

impl AccuracySource {
    /// Stable storage name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ServerComputed => "server_computed",
            Self::ClientReported => "client_reported",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "server_computed" => Some(Self::ServerComputed),
            "client_reported" => Some(Self::ClientReported),
            _ => None,
        }
    }
}

/// Why an accepted score is not competitive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnrankedReason {
    /// The play was not passed.
    FailedPlay,
    /// The beatmap's official status is not ranked-like.
    UnrankedBeatmap,
    /// Accuracy could not be verified server-side.
    AccuracyUnverified,
    /// The mods contain values outside the known sets.
    UnsupportedMods,
    /// Performance could not be calculated (file unavailable or
    /// calculation failed); the score is stored without pp.
    PerformanceUnavailable,
    /// The submitted judgement statistics are internally inconsistent
    /// (e.g. a passed play whose achieved and maximum judgement totals
    /// differ); the evidence is insufficient for competitive
    /// verification.
    InconsistentStatistics,
}

impl UnrankedReason {
    /// Stable storage name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::FailedPlay => "failed_play",
            Self::UnrankedBeatmap => "unranked_beatmap",
            Self::AccuracyUnverified => "accuracy_unverified",
            Self::UnsupportedMods => "unsupported_mods",
            Self::PerformanceUnavailable => "performance_unavailable",
            Self::InconsistentStatistics => "inconsistent_statistics",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "failed_play" => Some(Self::FailedPlay),
            "unranked_beatmap" => Some(Self::UnrankedBeatmap),
            "accuracy_unverified" => Some(Self::AccuracyUnverified),
            "unsupported_mods" => Some(Self::UnsupportedMods),
            "performance_unavailable" => Some(Self::PerformanceUnavailable),
            "inconsistent_statistics" => Some(Self::InconsistentStatistics),
            _ => None,
        }
    }
}

/// A submitted score.
///
/// Client-reported values and server-validated values are distinct
/// fields (project requirements §9). pp is always server-computed
/// ([`PerformanceAttributes`] records the algorithm version and input
/// digest for later recalculation); competitive state is explicit so
/// unverified scores are never classified as fully validated.
#[derive(Debug, Clone, PartialEq)]
pub struct Score {
    pub id: ScoreId,
    pub user_id: UserId,
    pub beatmap_id: BeatmapId,
    pub ruleset: Ruleset,
    /// The mods exactly as the client reported them.
    pub mods: ModConfiguration,
    pub ranking_category: RankingCategory,
    /// Which client submitted the score; stable and lazer scores are
    /// kept in separate ranking partitions (§9).
    pub client_kind: ClientKind,
    /// Idempotency key assigned by the gateway (stable: client online
    /// checksum; lazer: server score token). Unique per user.
    pub submission_key: String,
    /// Judgement counts.
    pub counts: HitCounts,
    /// The full lazer judgement statistics (achieved + maximum
    /// results), when the submission carried them. The authoritative
    /// evidence for server-side accuracy recomputation of lazer
    /// scores; `None` for stable submissions and lazer submissions
    /// without statistics.
    pub judgement_stats: Option<LazerJudgementStats>,
    pub grade: Grade,
    pub passed: bool,
    pub perfect: bool,
    /// Client-reported values (unvalidated):
    pub client_total_score: i64,
    pub client_accuracy: Option<f64>,
    pub client_max_combo: u32,
    /// Server-validated values:
    /// Authoritative accuracy in percent (0-100).
    pub accuracy_percent: f64,
    pub accuracy_source: AccuracySource,
    /// True when the score may enter competitive rankings.
    pub competitive: bool,
    pub unranked_reason: Option<UnrankedReason>,
    /// Server-computed performance attributes, present once calculated.
    pub performance: Option<PerformanceAttributes>,
    /// Replay reference, when the client supplied a replay.
    pub replay: Option<ReplayReference>,
    pub submitted_at: Timestamp,
}

/// A score grade (rank), mirroring the official grade enumeration
/// (bancho.py `app/objects/score.py` `Grade`; osu-web score ranks).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Grade {
    /// No grade (stable "N").
    N,
    F,
    D,
    C,
    B,
    A,
    S,
    /// Silver S (hidden/flashlight).
    SH,
    /// SS.
    X,
    /// Silver SS.
    XH,
}

impl Grade {
    /// Parse the stable submission grade string (case-insensitive:
    /// "xh", "x", "sh", "s", "a", "b", "c", "d", "f", "n").
    pub fn parse_stable(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "xh" => Some(Self::XH),
            "x" => Some(Self::X),
            "sh" => Some(Self::SH),
            "s" => Some(Self::S),
            "a" => Some(Self::A),
            "b" => Some(Self::B),
            "c" => Some(Self::C),
            "d" => Some(Self::D),
            "f" => Some(Self::F),
            "n" => Some(Self::N),
            _ => None,
        }
    }

    /// Parse the lazer JSON rank string ("XH", "X", "SH", "S", "A",
    /// "B", "C", "D", "F"; osu-web `Score` ranks).
    pub fn parse_lazer(s: &str) -> Option<Self> {
        match s {
            "XH" => Some(Self::XH),
            "X" => Some(Self::X),
            "SH" => Some(Self::SH),
            "S" => Some(Self::S),
            "A" => Some(Self::A),
            "B" => Some(Self::B),
            "C" => Some(Self::C),
            "D" => Some(Self::D),
            "F" => Some(Self::F),
            _ => None,
        }
    }

    /// The stable wire representation (lowercase).
    pub fn as_stable_str(self) -> &'static str {
        match self {
            Self::N => "n",
            Self::F => "f",
            Self::D => "d",
            Self::C => "c",
            Self::B => "b",
            Self::A => "a",
            Self::S => "s",
            Self::SH => "sh",
            Self::X => "x",
            Self::XH => "xh",
        }
    }

    /// The lazer JSON representation (uppercase).
    pub fn as_lazer_str(self) -> &'static str {
        match self {
            Self::N => "F",
            Self::F => "F",
            Self::D => "D",
            Self::C => "C",
            Self::B => "B",
            Self::A => "A",
            Self::S => "S",
            Self::SH => "SH",
            Self::X => "X",
            Self::XH => "XH",
        }
    }
}
