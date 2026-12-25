//! Deterministic mock providers for offline tests.

use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use nagoya_domain::{BeatmapId, BeatmapMetadata};

use crate::provider::{BeatmapFileProvider, BeatmapLookupError, BeatmapProvider};

/// Call counters for assertions in tests.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CallCounts {
    pub by_id: usize,
    pub by_md5: usize,
    pub files: usize,
}

/// A deterministic [`BeatmapProvider`] backed by a fixed map.
///
/// Lookups never perform I/O; failures are programmable per test via
/// [`MockProvider::set_failure`], and call counts are recorded for
/// cache-behavior assertions.
#[derive(Debug, Default)]
pub struct MockProvider {
    by_id: Mutex<HashMap<BeatmapId, BeatmapMetadata>>,
    by_md5: Mutex<HashMap<String, BeatmapId>>,
    failure: Mutex<Option<String>>,
    calls: Mutex<CallCounts>,
}

impl MockProvider {
    /// Create a mock provider from a fixed set of beatmaps.
    pub fn new(beatmaps: Vec<BeatmapMetadata>) -> Self {
        let provider = Self::default();
        for metadata in beatmaps {
            provider.insert(metadata);
        }
        provider
    }

    /// Insert or replace a beatmap.
    pub fn insert(&self, metadata: BeatmapMetadata) {
        self.by_md5
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(metadata.md5.clone(), metadata.beatmap_id);
        self.by_id
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(metadata.beatmap_id, metadata);
    }

    /// Make all lookups fail with `Unavailable(message)`; `None` restores
    /// normal behavior.
    pub fn set_failure(&self, message: Option<String>) {
        *self.failure.lock().unwrap_or_else(|e| e.into_inner()) = message;
    }

    /// The recorded call counts.
    pub fn call_counts(&self) -> CallCounts {
        *self.calls.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn check_failure(&self) -> Result<(), BeatmapLookupError> {
        match self
            .failure
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
        {
            Some(message) => Err(BeatmapLookupError::Unavailable(message)),
            None => Ok(()),
        }
    }
}

#[async_trait]
impl BeatmapProvider for MockProvider {
    async fn beatmap_by_id(&self, id: BeatmapId) -> Result<BeatmapMetadata, BeatmapLookupError> {
        self.calls.lock().unwrap_or_else(|e| e.into_inner()).by_id += 1;
        self.check_failure()?;
        self.by_id
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&id)
            .cloned()
            .ok_or(BeatmapLookupError::Unknown)
    }

    async fn beatmap_by_md5(&self, md5: &str) -> Result<BeatmapMetadata, BeatmapLookupError> {
        self.calls.lock().unwrap_or_else(|e| e.into_inner()).by_md5 += 1;
        self.check_failure()?;
        let id = {
            let by_md5 = self.by_md5.lock().unwrap_or_else(|e| e.into_inner());
            let Some(id) = by_md5.get(md5) else {
                return Err(BeatmapLookupError::Unknown);
            };
            *id
        };
        self.by_id
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&id)
            .cloned()
            .ok_or(BeatmapLookupError::Unknown)
    }
}

/// A deterministic [`BeatmapFileProvider`] serving fixed file contents.
#[derive(Debug, Default)]
pub struct MockFileProvider {
    files: Mutex<HashMap<BeatmapId, Vec<u8>>>,
    failure: Mutex<Option<String>>,
    calls: Mutex<CallCounts>,
}

impl MockFileProvider {
    /// Create a mock file provider from (beatmap ID, file content) pairs.
    pub fn new(files: Vec<(BeatmapId, Vec<u8>)>) -> Self {
        let provider = Self::default();
        for (id, content) in files {
            provider.insert(id, content);
        }
        provider
    }

    /// Insert or replace the file content for a beatmap.
    pub fn insert(&self, id: BeatmapId, content: Vec<u8>) {
        self.files
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id, content);
    }

    /// Make all lookups fail with `Unavailable(message)`; `None` restores
    /// normal behavior.
    pub fn set_failure(&self, message: Option<String>) {
        *self.failure.lock().unwrap_or_else(|e| e.into_inner()) = message;
    }

    /// The recorded call counts.
    pub fn call_counts(&self) -> CallCounts {
        *self.calls.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[async_trait]
impl BeatmapFileProvider for MockFileProvider {
    async fn file_for(&self, beatmap: &BeatmapMetadata) -> Result<Vec<u8>, BeatmapLookupError> {
        self.calls.lock().unwrap_or_else(|e| e.into_inner()).files += 1;
        if let Some(message) = self
            .failure
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
        {
            return Err(BeatmapLookupError::Unavailable(message));
        }
        self.files
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&beatmap.beatmap_id)
            .cloned()
            .ok_or(BeatmapLookupError::Unknown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nagoya_domain::{BeatmapStatus, BeatmapsetId, Ruleset, Timestamp};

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

    #[tokio::test]
    async fn mock_resolves_by_id_and_md5_and_counts_calls() {
        let provider = MockProvider::new(vec![
            sample(75, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
            sample(76, "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"),
        ]);

        let by_id = provider
            .beatmap_by_id(BeatmapId::new_trusted(75))
            .await
            .unwrap();
        assert_eq!(by_id.md5, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        let by_md5 = provider
            .beatmap_by_md5("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb")
            .await
            .unwrap();
        assert_eq!(by_md5.beatmap_id.get(), 76);

        assert_eq!(
            provider.beatmap_by_id(BeatmapId::new_trusted(999)).await,
            Err(BeatmapLookupError::Unknown)
        );
        assert_eq!(
            provider.beatmap_by_md5("cccc").await,
            Err(BeatmapLookupError::Unknown)
        );

        let counts = provider.call_counts();
        assert_eq!(counts.by_id, 2);
        assert_eq!(counts.by_md5, 2);
    }

    #[tokio::test]
    async fn mock_failure_is_programmable() {
        let provider = MockProvider::new(vec![sample(75, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")]);
        provider.set_failure(Some("upstream down".to_owned()));
        assert_eq!(
            provider.beatmap_by_id(BeatmapId::new_trusted(75)).await,
            Err(BeatmapLookupError::Unavailable("upstream down".to_owned()))
        );
        provider.set_failure(None);
        assert!(provider
            .beatmap_by_id(BeatmapId::new_trusted(75))
            .await
            .is_ok());
    }

    #[tokio::test]
    async fn mock_file_provider_serves_content() {
        let files = MockFileProvider::new(vec![(
            BeatmapId::new_trusted(75),
            b"osu file format v14".to_vec(),
        )]);
        let metadata = sample(75, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        let content = files.file_for(&metadata).await.unwrap();
        assert_eq!(content, b"osu file format v14");
        let unknown = sample(76, "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb");
        assert_eq!(
            files.file_for(&unknown).await,
            Err(BeatmapLookupError::Unknown)
        );
        assert_eq!(files.call_counts().files, 2);
    }
}

/// A deterministic [`BeatmapSetProvider`] backed by fixed sets
/// (v0.5.0). Search honors every [`BeatmapSearchQuery`] filter with
/// the same semantics as the local provider (case-insensitive
/// substring on title/artist/creator/tags, ruleset, statuses,
/// featured-artist and set-id restriction), ordered by set ID
/// ascending. Downloads return the configured archive bytes.
#[derive(Debug, Default)]
pub struct MockSetProvider {
    sets: Mutex<HashMap<nagoya_domain::BeatmapsetId, nagoya_domain::BeatmapSetMetadata>>,
    archives: Mutex<HashMap<nagoya_domain::BeatmapsetId, Vec<u8>>>,
    failure: Mutex<Option<String>>,
}

impl MockSetProvider {
    /// Create a mock set provider from fixed sets.
    pub fn new(sets: Vec<nagoya_domain::BeatmapSetMetadata>) -> Self {
        let provider = Self::default();
        for set in sets {
            provider
                .sets
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(set.beatmapset_id, set);
        }
        provider
    }

    /// Configure the archive bytes served for a set's download.
    pub fn set_archive(&self, id: nagoya_domain::BeatmapsetId, bytes: Vec<u8>) {
        self.archives
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id, bytes);
    }

    /// Make all operations fail with `Unavailable(message)`; `None`
    /// restores normal behavior.
    pub fn set_failure(&self, message: Option<String>) {
        *self.failure.lock().unwrap_or_else(|e| e.into_inner()) = message;
    }

    fn check_failure(&self) -> Result<(), BeatmapLookupError> {
        match self
            .failure
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
        {
            Some(message) => Err(BeatmapLookupError::Unavailable(message)),
            None => Ok(()),
        }
    }
}

#[async_trait]
impl crate::provider::BeatmapSetProvider for MockSetProvider {
    async fn search(
        &self,
        query: &crate::provider::BeatmapSearchQuery,
    ) -> Result<crate::provider::BeatmapSearchResult, BeatmapLookupError> {
        self.check_failure()?;
        let needle = query.query.to_ascii_lowercase();
        let sets = self.sets.lock().unwrap_or_else(|e| e.into_inner());
        let mut matched: Vec<nagoya_domain::BeatmapSetMetadata> = sets
            .values()
            .filter(|set| {
                if let Some(ruleset) = query.ruleset {
                    if !set.beatmaps.iter().any(|b| b.ruleset == ruleset) {
                        return false;
                    }
                }
                if let Some(statuses) = &query.statuses {
                    if !statuses.contains(&set.status) {
                        return false;
                    }
                }
                if let Some(featured) = query.featured_artist {
                    if set.featured_artist != featured {
                        return false;
                    }
                }
                if let Some(set_ids) = &query.set_ids {
                    if !set_ids.contains(&set.beatmapset_id) {
                        return false;
                    }
                }
                needle.is_empty()
                    || set.title.to_ascii_lowercase().contains(&needle)
                    || set.artist.to_ascii_lowercase().contains(&needle)
                    || set.creator.to_ascii_lowercase().contains(&needle)
                    || set
                        .tags
                        .iter()
                        .any(|tag| tag.to_ascii_lowercase().contains(&needle))
            })
            .cloned()
            .collect();
        matched.sort_by_key(|set| set.beatmapset_id.get());
        crate::provider::sort_beatmap_sets(&mut matched, query.sort);
        let total = matched.len();
        let limit = query.limit.clamp(1, 100);
        let sets_page = matched.into_iter().skip(query.offset).take(limit).collect();
        Ok(crate::provider::BeatmapSearchResult {
            sets: sets_page,
            total,
        })
    }

    async fn set_by_id(
        &self,
        id: nagoya_domain::BeatmapsetId,
    ) -> Result<nagoya_domain::BeatmapSetMetadata, BeatmapLookupError> {
        self.check_failure()?;
        self.sets
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&id)
            .cloned()
            .ok_or(BeatmapLookupError::Unknown)
    }

    async fn download(
        &self,
        id: nagoya_domain::BeatmapsetId,
    ) -> Result<Vec<u8>, BeatmapLookupError> {
        self.check_failure()?;
        if !self
            .sets
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains_key(&id)
        {
            return Err(BeatmapLookupError::Unknown);
        }
        Ok(self
            .archives
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&id)
            .cloned()
            .unwrap_or_default())
    }
}
