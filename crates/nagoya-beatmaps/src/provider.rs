//! Provider ports and lookup errors.

use async_trait::async_trait;
use nagoya_domain::{BeatmapId, BeatmapMetadata};
use thiserror::Error;

/// Beatmap lookup failure with explicit unknown/unavailable states.
///
/// Callers must be able to distinguish "this beatmap does not exist"
/// from "the upstream source could not be reached", so the two are
/// separate variants rather than one stringly-typed error.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum BeatmapLookupError {
    /// The provider definitively knows no such beatmap.
    #[error("beatmap is unknown")]
    Unknown,
    /// The provider could not answer (network error, rate limited,
    /// upstream failure). The beatmap may still exist; retry later or
    /// serve stale cache.
    #[error("beatmap provider unavailable: {0}")]
    Unavailable(String),
}

/// Metadata provider port: resolves official beatmap metadata.
///
/// Implementations: the official osu! API (feature `official-api`), the
/// deterministic [`crate::MockProvider`] for tests, and the wrapping
/// providers in this crate (caching, rate limiting, retry).
#[async_trait]
pub trait BeatmapProvider: Send + Sync {
    /// Resolve a beatmap by its official difficulty ID.
    async fn beatmap_by_id(&self, id: BeatmapId) -> Result<BeatmapMetadata, BeatmapLookupError>;

    /// Resolve a beatmap by the MD5 checksum of its .osu file (the
    /// identifier clients report at score submission time).
    async fn beatmap_by_md5(&self, md5: &str) -> Result<BeatmapMetadata, BeatmapLookupError>;
}

/// .osu file content provider port.
///
/// Performance calculation needs the actual beatmap file. Files must
/// come from permitted sources (the official API/website for the
/// operator's own use); Nagoya never redistributes beatmap archives.
#[async_trait]
pub trait BeatmapFileProvider: Send + Sync {
    /// Fetch the .osu file content for a known beatmap.
    async fn file_for(&self, beatmap: &BeatmapMetadata) -> Result<Vec<u8>, BeatmapLookupError>;
}

#[async_trait]
impl<P> BeatmapProvider for std::sync::Arc<P>
where
    P: BeatmapProvider + ?Sized,
{
    async fn beatmap_by_id(&self, id: BeatmapId) -> Result<BeatmapMetadata, BeatmapLookupError> {
        (**self).beatmap_by_id(id).await
    }

    async fn beatmap_by_md5(&self, md5: &str) -> Result<BeatmapMetadata, BeatmapLookupError> {
        (**self).beatmap_by_md5(md5).await
    }
}

#[async_trait]
impl<P> BeatmapFileProvider for std::sync::Arc<P>
where
    P: BeatmapFileProvider + ?Sized,
{
    async fn file_for(&self, beatmap: &BeatmapMetadata) -> Result<Vec<u8>, BeatmapLookupError> {
        (**self).file_for(beatmap).await
    }
}
