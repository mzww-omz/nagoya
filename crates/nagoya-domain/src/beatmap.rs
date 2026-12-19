//! Beatmap identity and status.
//!
//! Nagoya follows the official beatmap ecosystem: official beatmap IDs,
//! beatmapset IDs, metadata, mapper attribution and ranking statuses
//! (project requirements §11). Nagoya never mints its own IDs and never
//! operates an independent ranking approval team.

use crate::ids::{BeatmapId, BeatmapsetId};

/// The identity of an official beatmap (difficulty).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BeatmapIdentity {
    pub beatmap_id: BeatmapId,
    pub beatmapset_id: BeatmapsetId,
    /// MD5 checksum of the .osu file, as reported by clients and verified
    /// against upstream metadata when available.
    pub md5: String,
}

/// Official beatmap ranking statuses (ppy/osu-web `Beatmapset` status
/// enumeration). Nagoya mirrors official statuses; it does not approve maps
/// itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BeatmapStatus {
    Graveyard,
    Wip,
    Pending,
    Ranked,
    Approved,
    Qualified,
    Loved,
}

impl BeatmapStatus {
    /// Official API status integer (osu-web convention).
    pub fn official_code(self) -> i32 {
        match self {
            Self::Graveyard => -2,
            Self::Wip => -1,
            Self::Pending => 0,
            Self::Ranked => 1,
            Self::Approved => 2,
            Self::Qualified => 3,
            Self::Loved => 4,
        }
    }

    pub fn from_official_code(code: i32) -> Option<Self> {
        match code {
            -2 => Some(Self::Graveyard),
            -1 => Some(Self::Wip),
            0 => Some(Self::Pending),
            1 => Some(Self::Ranked),
            2 => Some(Self::Approved),
            3 => Some(Self::Qualified),
            4 => Some(Self::Loved),
            _ => None,
        }
    }

    /// True when scores on this beatmap count toward ranked statistics.
    pub fn is_ranked_like(self) -> bool {
        matches!(
            self,
            Self::Ranked | Self::Approved | Self::Qualified | Self::Loved
        )
    }
}
