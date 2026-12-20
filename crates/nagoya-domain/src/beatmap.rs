//! Beatmap identity and status.
//!
//! Nagoya follows the official beatmap ecosystem: official beatmap IDs,
//! beatmapset IDs, metadata, mapper attribution and ranking statuses
//! (project requirements §11). Nagoya never mints its own IDs and never
//! operates an independent ranking approval team.

use crate::ids::{BeatmapId, BeatmapsetId, UserId};
use crate::ruleset::Ruleset;
use crate::time::Timestamp;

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

/// Official beatmap metadata as mirrored from the official ecosystem.
///
/// Nagoya never mints its own beatmap identities: every field here
/// originates from the official API (or an operator-approved equivalent
/// source) and is cached with its revision timestamps so stale entries
/// can be detected and re-synchronized (`nagoya-beatmaps`).
#[derive(Debug, Clone, PartialEq)]
pub struct BeatmapMetadata {
    /// Official difficulty-level beatmap ID.
    pub beatmap_id: BeatmapId,
    /// Official beatmapset ID.
    pub beatmapset_id: BeatmapsetId,
    /// MD5 checksum of the .osu file (lowercase hex), as reported by
    /// clients and verified against upstream metadata.
    pub md5: String,
    /// Official ranking status.
    pub status: BeatmapStatus,
    /// The ruleset this difficulty belongs to.
    pub ruleset: Ruleset,
    /// Mapper (creator) username, for attribution.
    pub mapper: String,
    /// Song title.
    pub title: String,
    /// Song artist.
    pub artist: String,
    /// Difficulty name (e.g. "Extra").
    pub version: String,
    /// Official star rating as listed by the API (informational; Nagoya
    /// recomputes difficulty itself for performance calculation).
    pub difficulty_rating: f64,
    /// HP drain rate (0-10) from the beatmap's [Difficulty] section.
    /// The lazer client renders this on set panels (APIBeatmap.DrainRate
    /// is non-nullable, so omitting it displays 0).
    pub hp_drain: f32,
    /// Circle size (0-10) from the beatmap's [Difficulty] section.
    pub circle_size: f32,
    /// Overall difficulty (0-10) from the beatmap's [Difficulty] section.
    pub overall_difficulty: f32,
    /// Approach rate (0-10) from the beatmap's [Difficulty] section.
    pub approach_rate: f32,
    /// Beats per minute, derived from the map's timing points (the
    /// most common uninherited beat length). Display metadata — the
    /// lazer set page renders it (APIBeatmap.BPM).
    pub bpm: f64,
    /// Drain time in milliseconds: first hit object start to last hit
    /// object end. Display metadata (APIBeatmap.HitLength).
    pub hit_length_ms: u64,
    /// Total map time in milliseconds: zero to the last hit object
    /// end (audio lead-out is not included). Display metadata
    /// (APIBeatmap.Length via `total_length`).
    pub total_length_ms: u64,
    /// Number of hit circles, from the [HitObjects] type flags.
    pub count_circles: u32,
    /// Number of sliders, from the [HitObjects] type flags.
    pub count_sliders: u32,
    /// Number of spinners, from the [HitObjects] type flags.
    pub count_spinners: u32,
    /// Official `last_updated` timestamp — the revision marker used to
    /// detect stale cached metadata.
    pub last_updated: Option<Timestamp>,
    /// Official ranked/approved date, when the status implies one.
    pub ranked_date: Option<Timestamp>,
}

impl BeatmapMetadata {
    /// True when scores on this beatmap count toward ranked statistics.
    pub fn is_ranked_like(&self) -> bool {
        self.status.is_ranked_like()
    }
}

/// Beatmapset-level metadata for the lazer discovery endpoints
/// (v0.4.0): search, set details and archive download.
///
/// Like [`BeatmapMetadata`], every field originates from the official
/// ecosystem or an operator-approved content source (the local
/// directory provider reads operator-declared `set.json` files); Nagoya
/// never mints identities itself. Fields the server cannot honor
/// honestly are simply absent from the type — gateways omit them from
/// responses and clients default them.
#[derive(Debug, Clone, PartialEq)]
pub struct BeatmapSetMetadata {
    /// Official beatmapset ID.
    pub beatmapset_id: BeatmapsetId,
    /// Song title.
    pub title: String,
    /// Song artist.
    pub artist: String,
    /// Mapper (creator) username, for attribution.
    pub creator: String,
    /// The creator's user ID, when the creator is a local account.
    pub creator_user_id: Option<UserId>,
    /// Official ranking status (operator-declared for local content).
    pub status: BeatmapStatus,
    /// Beats per minute (informational).
    pub bpm: f64,
    /// Source of the song (e.g. the game/anime it originates from).
    pub source: String,
    /// Search tags.
    pub tags: Vec<String>,
    /// Whether the set is by a featured artist (operator-declared for
    /// local content; mirrors the official featured-artist listing).
    pub featured_artist: bool,
    /// Whether the set contains a video.
    pub has_video: bool,
    /// Whether the set contains a storyboard.
    pub has_storyboard: bool,
    /// The difficulties in this set.
    pub beatmaps: Vec<BeatmapMetadata>,
    /// Official `last_updated` timestamp, when known.
    pub last_updated: Option<Timestamp>,
    /// Official ranked/approved date, when the status implies one.
    pub ranked_date: Option<Timestamp>,
    /// Official submission date, when known.
    pub submitted_date: Option<Timestamp>,
}

impl BeatmapSetMetadata {
    /// True when every difficulty in the set is ranked-like.
    pub fn is_ranked_like(&self) -> bool {
        self.status.is_ranked_like()
    }
}
