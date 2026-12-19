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

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "vanilla" => Some(Self::Vanilla),
            "relax" => Some(Self::Relax),
            "autopilot" => Some(Self::Autopilot),
            _ => None,
        }
    }
}
