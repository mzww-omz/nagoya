//! Cache-aside wrapping provider with TTL and stale-if-error serving.

use std::time::Duration;

use async_trait::async_trait;
use nagoya_domain::{BeatmapId, BeatmapMetadata, Timestamp};
use tracing::warn;

use crate::cache::{BeatmapCache, CachedBeatmap};
use crate::provider::{BeatmapLookupError, BeatmapProvider};

/// A [`BeatmapProvider`] that caches metadata from an inner provider.
///
/// Behavior:
///
/// - Fresh cache entries (younger than `ttl`) are served without
///   touching the inner provider.
/// - Stale entries are refreshed from the inner provider on access.
/// - When the inner provider is **unavailable**, a stale entry is served
///   anyway (stale-if-error) so transient upstream outages do not break
///   score submission; when no entry exists at all, the unavailability
///   is propagated.
/// - [`BeatmapLookupError::Unknown`] is propagated immediately and is
///   not negatively cached (a beatmap may be ranked later).
pub struct CachingProvider<P, C> {
    inner: P,
    cache: C,
    ttl: Duration,
}

impl<P, C> CachingProvider<P, C> {
    /// Wrap `inner` with the given cache and entry TTL.
    pub fn new(inner: P, cache: C, ttl: Duration) -> Self {
        Self { inner, cache, ttl }
    }

    /// Access the wrapped provider.
    pub fn inner(&self) -> &P {
        &self.inner
    }

    /// Access the cache.
    pub fn cache(&self) -> &C {
        &self.cache
    }

    fn is_fresh(&self, entry: &CachedBeatmap, now: Timestamp) -> bool {
        now.unix() - entry.cached_at.unix() < self.ttl.as_secs() as i64
    }
}

#[async_trait]
impl<P, C> BeatmapProvider for CachingProvider<P, C>
where
    P: BeatmapProvider,
    C: BeatmapCache,
{
    async fn beatmap_by_id(&self, id: BeatmapId) -> Result<BeatmapMetadata, BeatmapLookupError> {
        let now = Timestamp::now();
        let cached = self
            .cache
            .get_by_id(id)
            .await
            .map_err(|e| BeatmapLookupError::Unavailable(e.to_string()))?;
        if let Some(entry) = &cached {
            if self.is_fresh(entry, now) {
                return Ok(entry.metadata.clone());
            }
        }
        match self.inner.beatmap_by_id(id).await {
            Ok(metadata) => {
                self.store(metadata.clone()).await;
                Ok(metadata)
            }
            Err(BeatmapLookupError::Unknown) => Err(BeatmapLookupError::Unknown),
            Err(BeatmapLookupError::Unavailable(message)) => {
                if let Some(entry) = cached {
                    warn!(%id, %message, "beatmap provider unavailable; serving stale cache entry");
                    return Ok(entry.metadata);
                }
                Err(BeatmapLookupError::Unavailable(message))
            }
        }
    }

    async fn beatmap_by_md5(&self, md5: &str) -> Result<BeatmapMetadata, BeatmapLookupError> {
        let now = Timestamp::now();
        let cached = self
            .cache
            .get_by_md5(md5)
            .await
            .map_err(|e| BeatmapLookupError::Unavailable(e.to_string()))?;
        if let Some(entry) = &cached {
            if self.is_fresh(entry, now) {
                return Ok(entry.metadata.clone());
            }
        }
        match self.inner.beatmap_by_md5(md5).await {
            Ok(metadata) => {
                self.store(metadata.clone()).await;
                Ok(metadata)
            }
            Err(BeatmapLookupError::Unknown) => Err(BeatmapLookupError::Unknown),
            Err(BeatmapLookupError::Unavailable(message)) => {
                if let Some(entry) = cached {
                    warn!(%md5, %message, "beatmap provider unavailable; serving stale cache entry");
                    return Ok(entry.metadata);
                }
                Err(BeatmapLookupError::Unavailable(message))
            }
        }
    }
}

impl<P, C> CachingProvider<P, C>
where
    C: BeatmapCache,
{
    async fn store(&self, metadata: BeatmapMetadata) {
        if let Err(err) = self
            .cache
            .put(&CachedBeatmap {
                metadata,
                cached_at: Timestamp::now(),
            })
            .await
        {
            warn!(%err, "failed to write beatmap cache entry");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cache::MemoryBeatmapCache;
    use crate::mock::MockProvider;
    use nagoya_domain::{BeatmapStatus, BeatmapsetId, Ruleset};
    use std::sync::Arc;

    const MD5: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    fn sample(id: u64, md5: &str) -> BeatmapMetadata {
        BeatmapMetadata {
            beatmap_id: BeatmapId::new_trusted(id),
            beatmapset_id: BeatmapsetId::new_trusted(1),
            md5: md5.to_owned(),
            status: BeatmapStatus::Ranked,
            ruleset: Ruleset::Osu,
            mapper: "mapper".to_owned(),
            title: "title".to_owned(),
            artist: "artist".to_owned(),
            version: "Extra".to_owned(),
            difficulty_rating: 5.0,
            hp_drain: 5.0,
            circle_size: 4.0,
            overall_difficulty: 8.0,
            approach_rate: 9.0,
            bpm: 120.0,
            hit_length_ms: 58_000,
            total_length_ms: 61_000,
            count_circles: 40,
            count_sliders: 0,
            count_spinners: 0,
            last_updated: Some(Timestamp::from_unix(1_700_000_000)),
            ranked_date: None,
        }
    }

    fn caching(
        mock: Arc<MockProvider>,
        ttl: Duration,
    ) -> CachingProvider<Arc<MockProvider>, MemoryBeatmapCache> {
        CachingProvider::new(mock, MemoryBeatmapCache::new(), ttl)
    }

    #[tokio::test]
    async fn fresh_entries_are_served_from_cache() {
        let mock = Arc::new(MockProvider::new(vec![sample(75, MD5)]));
        let caching = caching(mock.clone(), Duration::from_secs(3600));
        let id = BeatmapId::new_trusted(75);

        // First lookup hits the inner provider and populates the cache.
        caching.beatmap_by_id(id).await.unwrap();
        assert_eq!(mock.call_counts().by_id, 1);

        // Second lookup is served from the cache.
        caching.beatmap_by_id(id).await.unwrap();
        assert_eq!(mock.call_counts().by_id, 1);

        // The store indexed the entry by MD5 as well.
        caching.beatmap_by_md5(MD5).await.unwrap();
        assert_eq!(mock.call_counts().by_md5, 0);
    }

    #[tokio::test]
    async fn stale_entries_are_refreshed_from_the_provider() {
        let mock = Arc::new(MockProvider::new(vec![sample(75, MD5)]));
        let caching = caching(mock.clone(), Duration::ZERO);
        let id = BeatmapId::new_trusted(75);

        caching.beatmap_by_id(id).await.unwrap();
        caching.beatmap_by_id(id).await.unwrap();
        assert_eq!(mock.call_counts().by_id, 2, "zero TTL always refreshes");
    }

    #[tokio::test]
    async fn stale_if_error_serves_stale_entries_when_provider_fails() {
        let mock = Arc::new(MockProvider::new(vec![sample(75, MD5)]));
        let caching = caching(mock.clone(), Duration::ZERO);
        let id = BeatmapId::new_trusted(75);

        caching.beatmap_by_id(id).await.unwrap();
        mock.set_failure(Some("upstream down".to_owned()));

        // Stale entry exists: served despite the outage.
        let metadata = caching.beatmap_by_id(id).await.unwrap();
        assert_eq!(metadata.beatmap_id, id);

        // No entry for this ID: unavailability propagates.
        assert_eq!(
            caching.beatmap_by_id(BeatmapId::new_trusted(999)).await,
            Err(BeatmapLookupError::Unavailable("upstream down".to_owned()))
        );
    }

    #[tokio::test]
    async fn unknown_is_propagated_and_not_negatively_cached() {
        let mock = Arc::new(MockProvider::new(vec![]));
        let caching = caching(mock.clone(), Duration::from_secs(3600));
        let id = BeatmapId::new_trusted(75);

        assert_eq!(
            caching.beatmap_by_id(id).await,
            Err(BeatmapLookupError::Unknown)
        );
        // The beatmap appears upstream later (e.g. newly ranked): the
        // next lookup must succeed because Unknown was not cached.
        mock.insert(sample(75, MD5));
        assert!(caching.beatmap_by_id(id).await.is_ok());
    }
}
