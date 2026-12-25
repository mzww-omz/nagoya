//! Ranking categories.
//!
//! Vanilla, Relax and Autopilot are independent competitive categories
//! (project requirements §2, §12). Relax/Autopilot performance policies are
//! separate and must never affect Vanilla rankings.

/// The competitive category a score belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RankingCategory {
    /// Standard gameplay with no automation mods.
    Vanilla,
    /// Relax (auto-aim / relax mod) gameplay.
    Relax,
    /// Autopilot (auto-play with user tapping) gameplay.
    Autopilot,
}

impl RankingCategory {
    pub const ALL: [RankingCategory; 3] = [Self::Vanilla, Self::Relax, Self::Autopilot];

    /// Stable storage/API name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Vanilla => "vanilla",
            Self::Relax => "relax",
            Self::Autopilot => "autopilot",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "vanilla" => Some(Self::Vanilla),
            "relax" => Some(Self::Relax),
            "autopilot" => Some(Self::Autopilot),
            _ => None,
        }
    }
}

/// The client partition of a competitive ranking.
///
/// Stable and Lazer scoring semantics are not demonstrably comparable,
/// so scores are ranked in separate partitions until a fair common
/// policy is established (project requirements §7). The partition
/// derives from the submitting client kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RankingPartition {
    /// osu!stable submissions.
    Stable,
    /// osu!lazer submissions.
    Lazer,
}

impl RankingPartition {
    pub const ALL: [RankingPartition; 2] = [Self::Stable, Self::Lazer];

    /// The partition of a client kind.
    pub fn of(client_kind: &crate::client::ClientKind) -> Self {
        match client_kind {
            crate::client::ClientKind::Stable { .. } => Self::Stable,
            crate::client::ClientKind::Lazer { .. } => Self::Lazer,
        }
    }

    /// Stable storage/API name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Lazer => "lazer",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "stable" => Some(Self::Stable),
            "lazer" => Some(Self::Lazer),
            _ => None,
        }
    }
}

impl RankingCategory {
    /// The rulesets this category is enabled for (documented policy;
    /// evidence in `nagoya-scoring::mods`).
    ///
    /// - Vanilla: all four standard rulesets.
    /// - Relax: osu!, taiko, catch (stable semantics; bancho.py removes
    ///   Relax for mania only).
    /// - Autopilot: osu! only (bancho.py `OSU_SPECIFIC_MODS`).
    pub fn supported_rulesets(self) -> &'static [crate::ruleset::Ruleset] {
        use crate::ruleset::Ruleset;
        match self {
            Self::Vanilla => &Ruleset::ALL,
            Self::Relax => &[Ruleset::Osu, Ruleset::Taiko, Ruleset::Catch],
            Self::Autopilot => &[Ruleset::Osu],
        }
    }

    /// True when this category is enabled for the ruleset.
    pub fn supports(self, ruleset: crate::ruleset::Ruleset) -> bool {
        self.supported_rulesets().contains(&ruleset)
    }
}

/// A player's competitive statistics within one
/// (ruleset, category, partition) bucket.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerStatistics {
    pub user_id: crate::ids::UserId,
    pub ruleset: crate::ruleset::Ruleset,
    pub category: RankingCategory,
    pub partition: RankingPartition,
    pub play_count: i64,
    pub pass_count: i64,
    /// Sum of total scores of competitive scores.
    pub ranked_score: i64,
    /// Sum of total scores of all accepted scores.
    pub total_score: i64,
    /// Weighted performance total (Vanilla category; 0 otherwise).
    pub weighted_pp: f64,
    /// Weighted accuracy percentage (0-100).
    pub weighted_accuracy: f64,
    /// Global rank within the (ruleset, category, partition) bucket;
    /// `None` when unranked.
    pub global_rank: Option<u32>,
    pub updated_at: crate::time::Timestamp,
}

/// One persisted historical ranking snapshot for a player in a bucket
/// (v0.10.0). Snapshots are only recorded from the moment collection starts;
/// no values are fabricated for earlier periods.
#[derive(Debug, Clone, PartialEq)]
pub struct RankHistoryPoint {
    pub user_id: crate::ids::UserId,
    pub ruleset: crate::ruleset::Ruleset,
    pub category: RankingCategory,
    pub partition: RankingPartition,
    /// Snapshot instant (unix seconds, aligned to the configured cadence).
    pub recorded_at: crate::time::Timestamp,
    /// 1-based global rank at snapshot time (only ranked players are stored).
    pub global_rank: u32,
    pub pp: f64,
    pub ranked_score: i64,
    /// Weighted accuracy percentage (0-100).
    pub accuracy: f64,
}
