//! Provider ports and lookup errors.

use async_trait::async_trait;
use nagoya_domain::{
    BeatmapId, BeatmapMetadata, BeatmapSetMetadata, BeatmapStatus, BeatmapsetId, Ruleset,
};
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

/// A beatmapset search request (lazer `SearchBeatmapSetsRequest`
/// subset Nagoya honors: text query, ruleset, status category and
/// featured-artist filters, pagination). Filters the server cannot
/// honor honestly are rejected by the gateway (fail-closed empty
/// results) rather than silently ignored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BeatmapSearchQuery {
    /// Free-text query matched against title, artist, creator and
    /// tags (case-insensitive substring).
    pub query: String,
    /// Optional ruleset filter (lazer `mode` parameter).
    pub ruleset: Option<Ruleset>,
    /// Optional status filter (lazer `s` category parameter, mapped
    /// by the gateway to the statuses it honestly represents).
    pub statuses: Option<Vec<BeatmapStatus>>,
    /// Optional featured-artist filter (lazer `c=featured_artists`).
    pub featured_artist: Option<bool>,
    /// Optional restriction to an explicit set of beatmapset IDs
    /// (v0.5.0; the lazer `s=favourites` search filter passes the
    /// caller's favourite set IDs). Providers MUST honor this filter
    /// (applied after the other matchers); `None` means no restriction.
    /// An empty list matches nothing.
    pub set_ids: Option<Vec<BeatmapsetId>>,
    /// Maximum number of sets to return (bounded by the provider).
    pub limit: usize,
    /// Offset into the result list (cursor pagination).
    pub offset: usize,
}

/// A page of beatmapset search results.
#[derive(Debug, Clone, PartialEq)]
pub struct BeatmapSearchResult {
    /// The matching sets (at most `limit`).
    pub sets: Vec<BeatmapSetMetadata>,
    /// The total number of matching sets (before pagination).
    pub total: usize,
}

/// Beatmapset-level provider port: search, set details and archive
/// download for the lazer discovery endpoints (v0.4.0).
///
/// Implementations: the operator-configured local directory provider
/// ([`crate::LocalDirectoryProvider`]) and the deterministic mock
/// ([`crate::MockSetProvider`]). The official API does not expose a
/// set-search mirror Nagoya may redistribute from, so no official
/// implementation exists — operators serve their own authorized
/// content.
#[async_trait]
pub trait BeatmapSetProvider: Send + Sync {
    /// Search beatmapsets.
    async fn search(
        &self,
        query: &BeatmapSearchQuery,
    ) -> Result<BeatmapSearchResult, BeatmapLookupError>;

    /// Resolve a beatmapset by its official set ID.
    async fn set_by_id(&self, id: BeatmapsetId) -> Result<BeatmapSetMetadata, BeatmapLookupError>;

    /// The downloadable archive (.osz) for a set, assembled from the
    /// provider's own content files.
    async fn download(&self, id: BeatmapsetId) -> Result<Vec<u8>, BeatmapLookupError>;

    /// Resolve a difficulty by its canonical client filename
    /// (`Artist - Title (Creator) [Version].osu`), used by the osu!stable
    /// `osu-getbeatmapinfo.php` contract (bancho.py @ `f10c03a3`
    /// `BeatmapInfoService.fetch_beatmap_info` looks maps up by the
    /// filename stored in the client's local database). Providers that
    /// cannot resolve filenames return `Ok(None)` — an honest "unknown".
    async fn beatmap_by_filename(
        &self,
        _filename: &str,
    ) -> Result<Option<BeatmapMetadata>, BeatmapLookupError> {
        Ok(None)
    }
}

#[async_trait]
impl<P> BeatmapSetProvider for std::sync::Arc<P>
where
    P: BeatmapSetProvider + ?Sized,
{
    async fn search(
        &self,
        query: &BeatmapSearchQuery,
    ) -> Result<BeatmapSearchResult, BeatmapLookupError> {
        (**self).search(query).await
    }

    async fn set_by_id(&self, id: BeatmapsetId) -> Result<BeatmapSetMetadata, BeatmapLookupError> {
        (**self).set_by_id(id).await
    }

    async fn download(&self, id: BeatmapsetId) -> Result<Vec<u8>, BeatmapLookupError> {
        (**self).download(id).await
    }

    async fn beatmap_by_filename(
        &self,
        filename: &str,
    ) -> Result<Option<BeatmapMetadata>, BeatmapLookupError> {
        (**self).beatmap_by_filename(filename).await
    }
}
