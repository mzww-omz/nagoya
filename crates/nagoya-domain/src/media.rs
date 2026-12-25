//! Typed user media metadata (v0.10.0).
//!
//! Media blobs live in a separate blob store (filesystem, optionally object
//! storage); metadata and ownership/reference state live in storage. Media
//! identifiers are server-assigned numeric IDs; user-supplied filenames are
//! never used as storage paths or URLs.

use crate::ids::UserId;
use crate::time::Timestamp;

/// Stable server-assigned media identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MediaId(pub u64);

impl MediaId {
    pub const fn get(self) -> u64 {
        self.0
    }
}

impl std::fmt::Display for MediaId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// What a media asset is used for. The kind constrains upload dimensions,
/// thumbnail size and which authorization path may attach it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MediaKind {
    Avatar,
    ProfileCover,
    BeatmapCover,
    NewsArtwork,
}

impl MediaKind {
    pub const ALL: [Self; 4] = [
        Self::Avatar,
        Self::ProfileCover,
        Self::BeatmapCover,
        Self::NewsArtwork,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Avatar => "avatar",
            Self::ProfileCover => "profile_cover",
            Self::BeatmapCover => "beatmap_cover",
            Self::NewsArtwork => "news_artwork",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "avatar" => Some(Self::Avatar),
            "profile_cover" => Some(Self::ProfileCover),
            "beatmap_cover" => Some(Self::BeatmapCover),
            "news_artwork" => Some(Self::NewsArtwork),
            _ => None,
        }
    }

    /// Maximum stored (normalized original) edge and thumbnail edge.
    pub const fn dimensions(self) -> (u32, u32, u32) {
        match self {
            Self::Avatar => (512, 512, 128),
            Self::ProfileCover => (1600, 1200, 640),
            Self::BeatmapCover => (1024, 1024, 256),
            Self::NewsArtwork => (1600, 1200, 640),
        }
    }
}

/// Normalized stored image format. Metadata is stripped by re-encoding;
/// only widely supported JPEG/PNG outputs are produced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ImageFormat {
    Jpeg,
    Png,
}

impl ImageFormat {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Jpeg => "jpeg",
            Self::Png => "png",
        }
    }

    pub const fn mime(self) -> &'static str {
        match self {
            Self::Jpeg => "image/jpeg",
            Self::Png => "image/png",
        }
    }

    pub const fn extension(self) -> &'static str {
        match self {
            Self::Jpeg => "jpg",
            Self::Png => "png",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "jpeg" => Some(Self::Jpeg),
            "png" => Some(Self::Png),
            _ => None,
        }
    }
}

/// Stored image variants. IDs are immutable and never reused, so variant
/// URLs can be cached immutably.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MediaVariant {
    Original,
    Thumb,
}

impl MediaVariant {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Original => "original",
            Self::Thumb => "thumb",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "original" => Some(Self::Original),
            "thumb" => Some(Self::Thumb),
            _ => None,
        }
    }
}

/// Persisted metadata of one media asset. The stored blobs are referenced
/// deterministically from `id` + `variant` + `format`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaAsset {
    pub id: MediaId,
    /// Owner who uploaded the media (internal pipeline media may be None).
    pub owner_id: Option<UserId>,
    pub kind: MediaKind,
    pub format: ImageFormat,
    pub width: u32,
    pub height: u32,
    /// Byte size of the normalized `original` blob.
    pub byte_size: u64,
    /// SHA-256 hex digest of the normalized `original` blob.
    pub sha256: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A request to record a new media asset; the adapter assigns the ID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewMediaAsset {
    pub owner_id: Option<UserId>,
    pub kind: MediaKind,
    pub format: ImageFormat,
    pub width: u32,
    pub height: u32,
    pub byte_size: u64,
    pub sha256: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
