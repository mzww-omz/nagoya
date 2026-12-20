//! Official ranking-status synchronization.
//!
//! Cached metadata can go stale when the official ecosystem changes a
//! beatmap's ranking status (pending → ranked, qualified → ranked,
//! graveyarded, ...). This module re-fetches stale cache entries from
//! the upstream provider and updates the cache when the official
//! metadata changed, so competitive eligibility always follows the
//! official status.

use nagoya_domain::Timestamp;
use tracing::warn;

use crate::cache::BeatmapCache;
use crate::provider::{BeatmapLookupError, BeatmapProvider};

/// The outcome of one synchronization pass.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SyncReport {
    /// Stale entries examined.
    pub examined: usize,
    /// Entries whose official metadata changed and were re-cached.
    pub updated: usize,
    /// Entries still matching upstream.
    pub unchanged: usize,
    /// Entries that could not be re-fetched (unavailable upstream).
    pub failed: usize,
    /// Entries the upstream now reports as unknown.
    pub unknown: usize,
}

/// Re-fetch every cache entry cached before `stale_before` and update
/// changed metadata.
///
/// The provider should be the operator's rate-limited/retrying composition
/// of the official provider; this function performs one lookup per stale
/// entry and never retries itself. Cache write failures are logged and
/// counted as failures. Unknown upstream entries are counted but left in
/// the cache (a later pass may find them again; removal is an operator
/// decision).
pub async fn sync_stale_entries(
    provider: &dyn BeatmapProvider,
    cache: &dyn BeatmapCache,
    stale_before: Timestamp,
) -> SyncReport {
    let mut report = SyncReport::default();
    let entries = match cache.all().await {
        Ok(entries) => entries,
        Err(err) => {
            warn!(%err, "status synchronization could not read the cache");
            return report;
        }
    };
    for entry in entries {
        if entry.cached_at >= stale_before {
            continue;
        }
        report.examined += 1;
        match provider.beatmap_by_id(entry.metadata.beatmap_id).await {
            Ok(fresh) => {
                if fresh == entry.metadata {
                    report.unchanged += 1;
                } else if let Err(err) = cache
                    .put(&crate::cache::CachedBeatmap {
                        metadata: fresh,
                        cached_at: Timestamp::now(),
                    })
                    .await
                {
                    warn!(%err, "status synchronization cache write failed");
                    report.failed += 1;
                } else {
                    report.updated += 1;
                }
            }
            Err(BeatmapLookupError::Unknown) => report.unknown += 1,
            Err(BeatmapLookupError::Unavailable(message)) => {
                warn!(%message, "status synchronization lookup failed");
                report.failed += 1;
            }
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cache::MemoryBeatmapCache;
    use crate::mock::MockProvider;
    use nagoya_domain::{BeatmapId, BeatmapMetadata, BeatmapStatus, BeatmapsetId, Ruleset};
    use std::sync::Arc;

    const MD5: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    fn sample(id: u64, status: BeatmapStatus) -> BeatmapMetadata {
        BeatmapMetadata {
            beatmap_id: BeatmapId::new_trusted(id),
            beatmapset_id: BeatmapsetId::new_trusted(1),
            md5: MD5.to_owned(),
            status,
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

    #[tokio::test]
    async fn sync_updates_changed_statuses_and_reports() {
        let cache = MemoryBeatmapCache::new();
        let old = Timestamp::from_unix(1_000);
        // Two stale entries, one fresh entry.
        cache
            .put(&crate::cache::CachedBeatmap {
                metadata: sample(75, BeatmapStatus::Pending),
                cached_at: old,
            })
            .await
            .unwrap();
        cache
            .put(&crate::cache::CachedBeatmap {
                metadata: sample(76, BeatmapStatus::Ranked),
                cached_at: old,
            })
            .await
            .unwrap();
        cache
            .put(&crate::cache::CachedBeatmap {
                metadata: sample(77, BeatmapStatus::Pending),
                cached_at: Timestamp::from_unix(2_000),
            })
            .await
            .unwrap();

        // Upstream: 75 got ranked, 76 unchanged, 77 not yet stale.
        let provider = MockProvider::new(vec![
            sample(75, BeatmapStatus::Ranked),
            sample(76, BeatmapStatus::Ranked),
        ]);
        let report = sync_stale_entries(&provider, &cache, Timestamp::from_unix(1_500)).await;
        assert_eq!(
            report,
            SyncReport {
                examined: 2,
                updated: 1,
                unchanged: 1,
                failed: 0,
                unknown: 0,
            }
        );

        // The cache now reflects the official status.
        let updated = cache
            .get_by_id(BeatmapId::new_trusted(75))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(updated.metadata.status, BeatmapStatus::Ranked);
        // The fresh entry was not touched.
        let fresh = cache
            .get_by_id(BeatmapId::new_trusted(77))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(fresh.metadata.status, BeatmapStatus::Pending);
        assert_eq!(fresh.cached_at, Timestamp::from_unix(2_000));
    }

    #[tokio::test]
    async fn sync_counts_failures_and_unknowns() {
        let cache = MemoryBeatmapCache::new();
        let old = Timestamp::from_unix(1_000);
        for id in [75u64, 76, 77] {
            cache
                .put(&crate::cache::CachedBeatmap {
                    metadata: sample(id, BeatmapStatus::Pending),
                    cached_at: old,
                })
                .await
                .unwrap();
        }
        let provider = Arc::new(MockProvider::new(vec![sample(75, BeatmapStatus::Pending)]));
        provider.set_failure(Some("down".to_owned()));
        // 75 fails (unavailable), 76/77 unknown would need per-id control;
        // with the failure set, all lookups fail.
        let report =
            sync_stale_entries(provider.as_ref(), &cache, Timestamp::from_unix(1_500)).await;
        assert_eq!(report.examined, 3);
        assert_eq!(report.failed, 3);

        provider.set_failure(None);
        // Only 75 exists upstream now: 76/77 are unknown.
        let report =
            sync_stale_entries(provider.as_ref(), &cache, Timestamp::from_unix(1_500)).await;
        assert_eq!(report.examined, 3);
        assert_eq!(report.unchanged, 1);
        assert_eq!(report.unknown, 2);
    }
}
