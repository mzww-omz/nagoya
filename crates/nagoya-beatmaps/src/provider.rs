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

/// Supported honest beatmapset search sort orders (osu-web
/// `sortNames` subset backed by stored metadata).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BeatmapSearchSort {
    /// Set title, case-insensitive A–Z.
    Title,
    /// Artist name, case-insensitive A–Z.
    Artist,
    /// Mapper/creator name, case-insensitive A–Z.
    Creator,
    /// Highest star rating first.
    Difficulty,
    /// Most recently ranked first (unranked sets last).
    Ranked,
    /// Most recently updated first (sets without a timestamp last).
    Updated,
}

/// Sort matched beatmapset metadata in place. Ties fall back to set ID so
/// pagination is deterministic. `None` preserves provider default order.
pub(crate) fn sort_beatmap_sets(sets: &mut [BeatmapSetMetadata], sort: Option<BeatmapSearchSort>) {
    let Some(sort) = sort else { return };
    let lowercase = |value: &str| value.to_ascii_lowercase();
    sets.sort_by(|a, b| {
        let tie = || a.beatmapset_id.get().cmp(&b.beatmapset_id.get());
        match sort {
            BeatmapSearchSort::Title => {
                lowercase(&a.title).cmp(&lowercase(&b.title)).then_with(tie)
            }
            BeatmapSearchSort::Artist => lowercase(&a.artist)
                .cmp(&lowercase(&b.artist))
                .then_with(|| lowercase(&a.title).cmp(&lowercase(&b.title)))
                .then_with(tie),
            BeatmapSearchSort::Creator => lowercase(&a.creator)
                .cmp(&lowercase(&b.creator))
                .then_with(|| lowercase(&a.title).cmp(&lowercase(&b.title)))
                .then_with(tie),
            BeatmapSearchSort::Difficulty => {
                let max_stars = |set: &BeatmapSetMetadata| {
                    set.beatmaps
                        .iter()
                        .map(|beatmap| beatmap.difficulty_rating)
                        .fold(f64::NEG_INFINITY, f64::max)
                };
                max_stars(b)
                    .partial_cmp(&max_stars(a))
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(tie)
            }
            BeatmapSearchSort::Ranked => b
                .ranked_date
                .map(|ts| ts.unix())
                .cmp(&a.ranked_date.map(|ts| ts.unix()))
                .then_with(tie),
            BeatmapSearchSort::Updated => b
                .last_updated
                .map(|ts| ts.unix())
                .cmp(&a.last_updated.map(|ts| ts.unix()))
                .then_with(tie),
        }
    });
}

/// A beatmapset search request (lazer `SearchBeatmapSetsRequest`
/// subset Nagoya honors: text query, ruleset, status category,
/// featured-artist filters, supported sort order and pagination). Filters
/// the server cannot honor honestly are rejected by the gateway
/// (fail-closed empty results) rather than silently ignored.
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
    /// Optional honest sort order applied before pagination.
    pub sort: Option<BeatmapSearchSort>,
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

#[cfg(test)]
mod sort_tests {
    use super::{sort_beatmap_sets, BeatmapSearchSort};
    use nagoya_domain::{
        BeatmapId, BeatmapMetadata, BeatmapSetMetadata, BeatmapStatus, BeatmapsetId, Ruleset,
        Timestamp,
    };

    fn beatmap(id: u64, set_id: u64, stars: f64) -> BeatmapMetadata {
        BeatmapMetadata {
            beatmap_id: BeatmapId::new_trusted(id),
            beatmapset_id: BeatmapsetId::new_trusted(set_id),
            md5: "00000000000000000000000000000000".to_owned(),
            status: BeatmapStatus::Ranked,
            ruleset: Ruleset::Osu,
            mapper: "mapper".to_owned(),
            title: "title".to_owned(),
            artist: "artist".to_owned(),
            version: "Normal".to_owned(),
            difficulty_rating: stars,
            hp_drain: 5.0,
            circle_size: 4.0,
            overall_difficulty: 8.0,
            approach_rate: 9.0,
            bpm: 120.0,
            hit_length_ms: 60_000,
            total_length_ms: 65_000,
            count_circles: 100,
            count_sliders: 0,
            count_spinners: 0,
            last_updated: None,
            ranked_date: None,
        }
    }

    fn set(
        id: u64,
        title: &str,
        artist: &str,
        creator: &str,
        stars: f64,
        ranked: Option<i64>,
        updated: Option<i64>,
    ) -> BeatmapSetMetadata {
        BeatmapSetMetadata {
            beatmapset_id: BeatmapsetId::new_trusted(id),
            title: title.to_owned(),
            artist: artist.to_owned(),
            creator: creator.to_owned(),
            creator_user_id: None,
            status: BeatmapStatus::Ranked,
            bpm: 120.0,
            source: String::new(),
            tags: Vec::new(),
            featured_artist: false,
            has_video: false,
            has_storyboard: false,
            beatmaps: vec![beatmap(id * 10, id, stars)],
            last_updated: updated.map(Timestamp::from_unix),
            ranked_date: ranked.map(Timestamp::from_unix),
            submitted_date: None,
        }
    }

    fn ids(sets: &[BeatmapSetMetadata]) -> Vec<u64> {
        sets.iter().map(|set| set.beatmapset_id.get()).collect()
    }

    #[test]
    fn sorts_sets_deterministically_by_supported_keys() {
        let mut sets = vec![
            set(2, "Beta", "Zeta", "hana", 3.0, Some(100), Some(500)),
            set(1, "alpha", "Alpha", "kuro", 6.2, Some(300), None),
            set(3, "Gamma", "Alpha", "hana", 5.1, None, Some(700)),
        ];
        sort_beatmap_sets(&mut sets, Some(BeatmapSearchSort::Title));
        assert_eq!(ids(&sets), vec![1, 2, 3]);
        sort_beatmap_sets(&mut sets, Some(BeatmapSearchSort::Artist));
        assert_eq!(ids(&sets), vec![1, 3, 2]);
        sort_beatmap_sets(&mut sets, Some(BeatmapSearchSort::Creator));
        assert_eq!(ids(&sets), vec![2, 3, 1]);
        sort_beatmap_sets(&mut sets, Some(BeatmapSearchSort::Difficulty));
        assert_eq!(ids(&sets), vec![1, 3, 2]);
        sort_beatmap_sets(&mut sets, Some(BeatmapSearchSort::Ranked));
        assert_eq!(ids(&sets), vec![1, 2, 3]);
        sort_beatmap_sets(&mut sets, Some(BeatmapSearchSort::Updated));
        assert_eq!(ids(&sets), vec![3, 2, 1]);
        // Default order leaves the caller-owned order untouched.
        sort_beatmap_sets(&mut sets, None);
        assert_eq!(ids(&sets), vec![3, 2, 1]);
    }
}
