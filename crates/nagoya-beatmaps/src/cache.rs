//! The metadata cache port and an in-memory implementation.

use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use nagoya_domain::{BeatmapId, BeatmapMetadata, Timestamp};
use thiserror::Error;

/// A cache entry: metadata plus when it was cached.
#[derive(Debug, Clone, PartialEq)]
pub struct CachedBeatmap {
    pub metadata: BeatmapMetadata,
    /// When this entry was written to the cache.
    pub cached_at: Timestamp,
}

/// Cache storage failures.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum BeatmapCacheError {
    #[error("beatmap cache failure: {0}")]
    Other(String),
}

/// Persistence port for cached beatmap metadata.
///
/// Implementations live here (in-memory) and in `nagoya-storage`
/// (PostgreSQL). Entries are indexed by both beatmap ID and file MD5.
#[async_trait]
pub trait BeatmapCache: Send + Sync {
    /// Look up a cached entry by beatmap ID.
    async fn get_by_id(&self, id: BeatmapId) -> Result<Option<CachedBeatmap>, BeatmapCacheError>;

    /// Look up a cached entry by .osu file MD5.
    async fn get_by_md5(&self, md5: &str) -> Result<Option<CachedBeatmap>, BeatmapCacheError>;

    /// Insert or replace a cache entry (indexed by ID and MD5).
    async fn put(&self, entry: &CachedBeatmap) -> Result<(), BeatmapCacheError>;

    /// All cached entries (used by status synchronization).
    async fn all(&self) -> Result<Vec<CachedBeatmap>, BeatmapCacheError>;
}

#[async_trait]
impl<C> BeatmapCache for std::sync::Arc<C>
where
    C: BeatmapCache + ?Sized,
{
    async fn get_by_id(&self, id: BeatmapId) -> Result<Option<CachedBeatmap>, BeatmapCacheError> {
        (**self).get_by_id(id).await
    }

    async fn get_by_md5(&self, md5: &str) -> Result<Option<CachedBeatmap>, BeatmapCacheError> {
        (**self).get_by_md5(md5).await
    }

    async fn put(&self, entry: &CachedBeatmap) -> Result<(), BeatmapCacheError> {
        (**self).put(entry).await
    }

    async fn all(&self) -> Result<Vec<CachedBeatmap>, BeatmapCacheError> {
        (**self).all().await
    }
}

/// A deterministic in-memory [`BeatmapCache`].
#[derive(Debug, Default)]
pub struct MemoryBeatmapCache {
    inner: Mutex<Inner>,
}

#[derive(Debug, Default)]
struct Inner {
    by_id: HashMap<BeatmapId, CachedBeatmap>,
    by_md5: HashMap<String, BeatmapId>,
}

impl MemoryBeatmapCache {
    /// Create an empty cache.
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of cached entries (diagnostics/tests).
    pub fn len(&self) -> usize {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .by_id
            .len()
    }

    /// True when the cache is empty.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[async_trait]
impl BeatmapCache for MemoryBeatmapCache {
    async fn get_by_id(&self, id: BeatmapId) -> Result<Option<CachedBeatmap>, BeatmapCacheError> {
        Ok(self
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .by_id
            .get(&id)
            .cloned())
    }

    async fn get_by_md5(&self, md5: &str) -> Result<Option<CachedBeatmap>, BeatmapCacheError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        Ok(inner
            .by_md5
            .get(md5)
            .and_then(|id| inner.by_id.get(id))
            .cloned())
    }

    async fn put(&self, entry: &CachedBeatmap) -> Result<(), BeatmapCacheError> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        // Keep the MD5 index consistent when an entry is replaced.
        let previous_md5 = inner
            .by_id
            .get(&entry.metadata.beatmap_id)
            .map(|previous| previous.metadata.md5.clone());
        if let Some(previous_md5) = previous_md5 {
            if previous_md5 != entry.metadata.md5 {
                inner.by_md5.remove(&previous_md5);
            }
        }
        inner
            .by_md5
            .insert(entry.metadata.md5.clone(), entry.metadata.beatmap_id);
        inner.by_id.insert(entry.metadata.beatmap_id, entry.clone());
        Ok(())
    }

    async fn all(&self) -> Result<Vec<CachedBeatmap>, BeatmapCacheError> {
        Ok(self
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .by_id
            .values()
            .cloned()
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nagoya_domain::{BeatmapStatus, BeatmapsetId, Ruleset};

    fn sample(id: u64, md5: &str) -> BeatmapMetadata {
        BeatmapMetadata {
            beatmap_id: BeatmapId::new_trusted(id),
            beatmapset_id: BeatmapsetId::new_trusted(id / 10 + 1),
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
            ranked_date: Some(Timestamp::from_unix(1_600_000_000)),
        }
    }

    #[tokio::test]
    async fn memory_cache_indexes_by_id_and_md5() {
        let cache = MemoryBeatmapCache::new();
        assert!(cache.is_empty());
        let entry = CachedBeatmap {
            metadata: sample(75, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
            cached_at: Timestamp::now(),
        };
        cache.put(&entry).await.unwrap();
        assert_eq!(cache.len(), 1);

        let by_id = cache
            .get_by_id(BeatmapId::new_trusted(75))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(by_id.metadata.md5, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        let by_md5 = cache
            .get_by_md5("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(by_md5.metadata.beatmap_id.get(), 75);

        assert!(cache
            .get_by_id(BeatmapId::new_trusted(999))
            .await
            .unwrap()
            .is_none());
        assert!(cache.get_by_md5("bbbbb").await.unwrap().is_none());
        assert_eq!(cache.all().await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn replacing_an_entry_updates_the_md5_index() {
        let cache = MemoryBeatmapCache::new();
        cache
            .put(&CachedBeatmap {
                metadata: sample(75, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
                cached_at: Timestamp::now(),
            })
            .await
            .unwrap();
        // Same beatmap ID, new file revision (new MD5).
        cache
            .put(&CachedBeatmap {
                metadata: sample(75, "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"),
                cached_at: Timestamp::now(),
            })
            .await
            .unwrap();
        assert_eq!(cache.len(), 1);
        assert!(cache
            .get_by_md5("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
            .await
            .unwrap()
            .is_none());
        assert!(cache
            .get_by_md5("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb")
            .await
            .unwrap()
            .is_some());
    }
}
