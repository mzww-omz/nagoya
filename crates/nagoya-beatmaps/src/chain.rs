//! Priority-ordered provider chain with capability discovery, per-attempt
//! timeouts, bounded downloads and graceful failure (v0.5.0).
//!
//! Operators can configure multiple interchangeable beatmap providers
//! (`NAGOYA_BEATMAP_PROVIDERS`, docs/self-hosting.md); the chain tries
//! them in priority order and answers from the first member that
//! succeeds. Semantics per call:
//!
//! - The first `Ok` wins.
//! - [`BeatmapLookupError::Unknown`] from one member does not stop the
//!   chain — another provider may know the content.
//! - [`BeatmapLookupError::Unavailable`] (including per-attempt
//!   timeouts) is remembered and the chain continues; when no member
//!   succeeds, any unavailability wins over unknown (the content may
//!   exist but could not be verified — answering "unknown" would be
//!   dishonest).
//! - Downloads are bounded: archives above `max_archive_bytes` are
//!   rejected even when a member produced them.
//!
//! Capability discovery: [`ChainMember::capabilities`] derives the
//! member's capabilities from the ports it implements;
//! [`ProviderChain::capabilities`] reports every member and
//! [`ProviderChain::aggregate_capabilities`] the union. No third-party
//! mirror is hardcoded into the domain layer — members are constructed
//! by the operator-facing wiring in `nagoya-server`.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use nagoya_domain::{BeatmapId, BeatmapMetadata, BeatmapSetMetadata, BeatmapsetId};
use tracing::debug;

use crate::provider::{
    BeatmapFileProvider, BeatmapLookupError, BeatmapProvider, BeatmapSearchQuery,
    BeatmapSearchResult, BeatmapSetProvider,
};

/// The capabilities a chain member declares (v0.5.0), derived from the
/// ports it implements.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ProviderCapabilities {
    /// Resolves beatmap metadata ([`BeatmapProvider`]).
    pub metadata: bool,
    /// Serves .osu file content ([`BeatmapFileProvider`]).
    pub files: bool,
    /// Serves beatmapsets: search, details and archive download
    /// ([`BeatmapSetProvider`]).
    pub sets: bool,
}

/// One member of a [`ProviderChain`]: a named provider with any subset
/// of the three ports.
pub struct ChainMember {
    name: String,
    metadata: Option<Arc<dyn BeatmapProvider>>,
    files: Option<Arc<dyn BeatmapFileProvider>>,
    sets: Option<Arc<dyn BeatmapSetProvider>>,
}

impl ChainMember {
    /// Create a member with no ports (add ports with the `with_*`
    /// builders).
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            metadata: None,
            files: None,
            sets: None,
        }
    }

    /// Attach the metadata port.
    pub fn with_metadata(mut self, provider: Arc<dyn BeatmapProvider>) -> Self {
        self.metadata = Some(provider);
        self
    }

    /// Attach the file port.
    pub fn with_files(mut self, provider: Arc<dyn BeatmapFileProvider>) -> Self {
        self.files = Some(provider);
        self
    }

    /// Attach the beatmapset port (search, details, download).
    pub fn with_sets(mut self, provider: Arc<dyn BeatmapSetProvider>) -> Self {
        self.sets = Some(provider);
        self
    }

    /// The member's name (operator-configured identifier).
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The member's capabilities, derived from the ports it implements.
    pub fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            metadata: self.metadata.is_some(),
            files: self.files.is_some(),
            sets: self.sets.is_some(),
        }
    }
}

/// A priority-ordered chain of beatmap providers implementing all
/// three ports (v0.5.0).
pub struct ProviderChain {
    members: Vec<ChainMember>,
    timeout: Duration,
    max_archive_bytes: usize,
}

/// The default per-attempt timeout (operator-configurable at
/// construction).
pub const DEFAULT_ATTEMPT_TIMEOUT: Duration = Duration::from_secs(10);
/// The default archive download bound (64 MiB, matching the local
/// provider's own bound).
pub const DEFAULT_MAX_ARCHIVE_BYTES: usize = 64 * 1024 * 1024;

impl ProviderChain {
    /// Create a chain over `members` in priority order (first = highest
    /// priority), with a per-attempt timeout.
    pub fn new(members: Vec<ChainMember>, timeout: Duration) -> Self {
        Self {
            members,
            timeout,
            max_archive_bytes: DEFAULT_MAX_ARCHIVE_BYTES,
        }
    }

    /// Set the archive download bound.
    pub fn with_max_archive_bytes(mut self, max: usize) -> Self {
        self.max_archive_bytes = max;
        self
    }

    /// The members in priority order.
    pub fn members(&self) -> &[ChainMember] {
        &self.members
    }

    /// Every member's name and capabilities, in priority order.
    pub fn capabilities(&self) -> Vec<(&str, ProviderCapabilities)> {
        self.members
            .iter()
            .map(|member| (member.name(), member.capabilities()))
            .collect()
    }

    /// The union of all member capabilities.
    pub fn aggregate_capabilities(&self) -> ProviderCapabilities {
        self.members
            .iter()
            .fold(ProviderCapabilities::default(), |mut acc, member| {
                let caps = member.capabilities();
                acc.metadata |= caps.metadata;
                acc.files |= caps.files;
                acc.sets |= caps.sets;
                acc
            })
    }
}

/// Each port implementation below follows the same pattern: try every
/// member declaring that port in priority order under the per-attempt
/// timeout; the first `Ok` wins; `Unknown` continues the chain; any
/// `Unavailable` (including timeouts) is remembered and wins over
/// unknown when no member succeeds.
#[async_trait]
impl BeatmapProvider for ProviderChain {
    async fn beatmap_by_id(&self, id: BeatmapId) -> Result<BeatmapMetadata, BeatmapLookupError> {
        let mut unavailable: Option<String> = None;
        for member in &self.members {
            let Some(provider) = member.metadata.clone() else {
                continue;
            };
            match tokio::time::timeout(self.timeout, provider.beatmap_by_id(id)).await {
                Ok(Ok(metadata)) => return Ok(metadata),
                Ok(Err(BeatmapLookupError::Unknown)) => {}
                Ok(Err(BeatmapLookupError::Unavailable(message))) => {
                    debug!(member = %member.name, %message, "chain member unavailable");
                    unavailable.get_or_insert(message);
                }
                Err(_) => {
                    debug!(member = %member.name, "chain member timed out");
                    unavailable.get_or_insert_with(|| "attempt timed out".to_owned());
                }
            }
        }
        match unavailable {
            Some(message) => Err(BeatmapLookupError::Unavailable(message)),
            None => Err(BeatmapLookupError::Unknown),
        }
    }

    async fn beatmap_by_md5(&self, md5: &str) -> Result<BeatmapMetadata, BeatmapLookupError> {
        let mut unavailable: Option<String> = None;
        for member in &self.members {
            let Some(provider) = member.metadata.clone() else {
                continue;
            };
            match tokio::time::timeout(self.timeout, provider.beatmap_by_md5(md5)).await {
                Ok(Ok(metadata)) => return Ok(metadata),
                Ok(Err(BeatmapLookupError::Unknown)) => {}
                Ok(Err(BeatmapLookupError::Unavailable(message))) => {
                    debug!(member = %member.name, %message, "chain member unavailable");
                    unavailable.get_or_insert(message);
                }
                Err(_) => {
                    debug!(member = %member.name, "chain member timed out");
                    unavailable.get_or_insert_with(|| "attempt timed out".to_owned());
                }
            }
        }
        match unavailable {
            Some(message) => Err(BeatmapLookupError::Unavailable(message)),
            None => Err(BeatmapLookupError::Unknown),
        }
    }
}

#[async_trait]
impl BeatmapFileProvider for ProviderChain {
    async fn file_for(&self, beatmap: &BeatmapMetadata) -> Result<Vec<u8>, BeatmapLookupError> {
        let mut unavailable: Option<String> = None;
        for member in &self.members {
            let Some(provider) = member.files.clone() else {
                continue;
            };
            match tokio::time::timeout(self.timeout, provider.file_for(beatmap)).await {
                Ok(Ok(bytes)) => return Ok(bytes),
                Ok(Err(BeatmapLookupError::Unknown)) => {}
                Ok(Err(BeatmapLookupError::Unavailable(message))) => {
                    debug!(member = %member.name, %message, "chain member unavailable");
                    unavailable.get_or_insert(message);
                }
                Err(_) => {
                    debug!(member = %member.name, "chain member timed out");
                    unavailable.get_or_insert_with(|| "attempt timed out".to_owned());
                }
            }
        }
        match unavailable {
            Some(message) => Err(BeatmapLookupError::Unavailable(message)),
            None => Err(BeatmapLookupError::Unknown),
        }
    }
}

#[async_trait]
impl BeatmapSetProvider for ProviderChain {
    async fn search(
        &self,
        query: &BeatmapSearchQuery,
    ) -> Result<BeatmapSearchResult, BeatmapLookupError> {
        let mut unavailable: Option<String> = None;
        for member in &self.members {
            let Some(provider) = member.sets.clone() else {
                continue;
            };
            match tokio::time::timeout(self.timeout, provider.search(query)).await {
                Ok(Ok(result)) => return Ok(result),
                Ok(Err(BeatmapLookupError::Unknown)) => {}
                Ok(Err(BeatmapLookupError::Unavailable(message))) => {
                    debug!(member = %member.name, %message, "chain member unavailable");
                    unavailable.get_or_insert(message);
                }
                Err(_) => {
                    debug!(member = %member.name, "chain member timed out");
                    unavailable.get_or_insert_with(|| "attempt timed out".to_owned());
                }
            }
        }
        match unavailable {
            Some(message) => Err(BeatmapLookupError::Unavailable(message)),
            None => Err(BeatmapLookupError::Unknown),
        }
    }

    async fn set_by_id(&self, id: BeatmapsetId) -> Result<BeatmapSetMetadata, BeatmapLookupError> {
        let mut unavailable: Option<String> = None;
        for member in &self.members {
            let Some(provider) = member.sets.clone() else {
                continue;
            };
            match tokio::time::timeout(self.timeout, provider.set_by_id(id)).await {
                Ok(Ok(set)) => return Ok(set),
                Ok(Err(BeatmapLookupError::Unknown)) => {}
                Ok(Err(BeatmapLookupError::Unavailable(message))) => {
                    debug!(member = %member.name, %message, "chain member unavailable");
                    unavailable.get_or_insert(message);
                }
                Err(_) => {
                    debug!(member = %member.name, "chain member timed out");
                    unavailable.get_or_insert_with(|| "attempt timed out".to_owned());
                }
            }
        }
        match unavailable {
            Some(message) => Err(BeatmapLookupError::Unavailable(message)),
            None => Err(BeatmapLookupError::Unknown),
        }
    }

    async fn download(&self, id: BeatmapsetId) -> Result<Vec<u8>, BeatmapLookupError> {
        let mut unavailable: Option<String> = None;
        for member in &self.members {
            let Some(provider) = member.sets.clone() else {
                continue;
            };
            match tokio::time::timeout(self.timeout, provider.download(id)).await {
                Ok(Ok(bytes)) => {
                    // Bounded downloads: reject oversized archives even
                    // when a member produced them.
                    if bytes.len() > self.max_archive_bytes {
                        return Err(BeatmapLookupError::Unavailable(format!(
                            "archive exceeds the {} byte bound",
                            self.max_archive_bytes
                        )));
                    }
                    return Ok(bytes);
                }
                Ok(Err(BeatmapLookupError::Unknown)) => {}
                Ok(Err(BeatmapLookupError::Unavailable(message))) => {
                    debug!(member = %member.name, %message, "chain member unavailable");
                    unavailable.get_or_insert(message);
                }
                Err(_) => {
                    debug!(member = %member.name, "chain member timed out");
                    unavailable.get_or_insert_with(|| "attempt timed out".to_owned());
                }
            }
        }
        match unavailable {
            Some(message) => Err(BeatmapLookupError::Unavailable(message)),
            None => Err(BeatmapLookupError::Unknown),
        }
    }

    async fn beatmap_by_filename(
        &self,
        filename: &str,
    ) -> Result<Option<BeatmapMetadata>, BeatmapLookupError> {
        let mut unavailable: Option<String> = None;
        for member in &self.members {
            let Some(provider) = member.sets.clone() else {
                continue;
            };
            match tokio::time::timeout(self.timeout, provider.beatmap_by_filename(filename)).await {
                Ok(Ok(Some(metadata))) => return Ok(Some(metadata)),
                Ok(Ok(None)) => {}
                Ok(Err(BeatmapLookupError::Unknown)) => {}
                Ok(Err(BeatmapLookupError::Unavailable(message))) => {
                    debug!(member = %member.name, %message, "chain member unavailable");
                    unavailable.get_or_insert(message);
                }
                Err(_) => {
                    debug!(member = %member.name, "chain member timed out");
                    unavailable.get_or_insert_with(|| "attempt timed out".to_owned());
                }
            }
        }
        match unavailable {
            Some(message) => Err(BeatmapLookupError::Unavailable(message)),
            None => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock::{MockProvider, MockSetProvider};
    use nagoya_domain::{BeatmapStatus, Ruleset, Timestamp};

    fn metadata(id: u64) -> BeatmapMetadata {
        BeatmapMetadata {
            beatmap_id: BeatmapId::new_trusted(id),
            beatmapset_id: BeatmapsetId::new_trusted(1),
            md5: format!("{id:032x}"),
            status: BeatmapStatus::Ranked,
            ruleset: Ruleset::Osu,
            mapper: "m".to_owned(),
            title: "t".to_owned(),
            artist: "a".to_owned(),
            version: "v".to_owned(),
            difficulty_rating: 1.0,
            hp_drain: 5.0,
            circle_size: 4.0,
            overall_difficulty: 8.0,
            approach_rate: 9.0,
            bpm: 120.0,
            hit_length_ms: 1000,
            total_length_ms: 1000,
            count_circles: 1,
            count_sliders: 0,
            count_spinners: 0,
            last_updated: None,
            ranked_date: None,
        }
    }

    fn set(id: u64) -> BeatmapSetMetadata {
        BeatmapSetMetadata {
            beatmapset_id: BeatmapsetId::new_trusted(id),
            title: "t".to_owned(),
            artist: "a".to_owned(),
            creator: "m".to_owned(),
            creator_user_id: None,
            status: BeatmapStatus::Ranked,
            bpm: 120.0,
            source: String::new(),
            tags: Vec::new(),
            featured_artist: false,
            has_video: false,
            has_storyboard: false,
            beatmaps: vec![metadata(id * 10)],
            last_updated: None,
            ranked_date: None,
            submitted_date: Some(Timestamp::from_unix(1)),
        }
    }

    fn query() -> BeatmapSearchQuery {
        BeatmapSearchQuery {
            query: String::new(),
            ruleset: None,
            statuses: None,
            featured_artist: None,
            set_ids: None,
            sort: None,
            limit: 50,
            offset: 0,
        }
    }

    #[tokio::test]
    async fn first_success_wins_in_priority_order() {
        let high = Arc::new(MockProvider::new(vec![metadata(1)]));
        let low = Arc::new(MockProvider::new(vec![metadata(1), metadata(2)]));
        let chain = ProviderChain::new(
            vec![
                ChainMember::new("high").with_metadata(high),
                ChainMember::new("low").with_metadata(low),
            ],
            Duration::from_secs(5),
        );
        // Known to the high-priority member: answered there.
        let found = chain
            .beatmap_by_id(BeatmapId::new_trusted(1))
            .await
            .unwrap();
        assert_eq!(found.beatmap_id.get(), 1);
        // Unknown to the high member but known to the low one: the
        // chain continues past Unknown.
        let found = chain
            .beatmap_by_id(BeatmapId::new_trusted(2))
            .await
            .unwrap();
        assert_eq!(found.beatmap_id.get(), 2);
        // Unknown everywhere.
        assert_eq!(
            chain.beatmap_by_id(BeatmapId::new_trusted(99)).await,
            Err(BeatmapLookupError::Unknown)
        );
    }

    #[tokio::test]
    async fn unavailability_wins_over_unknown() {
        let failing = Arc::new(MockProvider::new(vec![]));
        failing.set_failure(Some("upstream down".to_owned()));
        let empty = Arc::new(MockProvider::new(vec![]));
        let chain = ProviderChain::new(
            vec![
                ChainMember::new("failing").with_metadata(failing),
                ChainMember::new("empty").with_metadata(empty),
            ],
            Duration::from_secs(5),
        );
        // One member unavailable, the other unknown: the answer is
        // Unavailable (the content may exist but could not be
        // verified), never a dishonest Unknown.
        match chain.beatmap_by_id(BeatmapId::new_trusted(1)).await {
            Err(BeatmapLookupError::Unavailable(message)) => {
                assert!(message.contains("upstream down"))
            }
            other => panic!("expected Unavailable, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn slow_members_time_out_and_the_chain_continues() {
        struct Slow;
        #[async_trait]
        impl BeatmapProvider for Slow {
            async fn beatmap_by_id(
                &self,
                _id: BeatmapId,
            ) -> Result<BeatmapMetadata, BeatmapLookupError> {
                tokio::time::sleep(Duration::from_secs(60)).await;
                Err(BeatmapLookupError::Unknown)
            }
            async fn beatmap_by_md5(
                &self,
                _md5: &str,
            ) -> Result<BeatmapMetadata, BeatmapLookupError> {
                Err(BeatmapLookupError::Unknown)
            }
        }
        let fast = Arc::new(MockProvider::new(vec![metadata(7)]));
        let chain = ProviderChain::new(
            vec![
                ChainMember::new("slow").with_metadata(Arc::new(Slow)),
                ChainMember::new("fast").with_metadata(fast),
            ],
            Duration::from_millis(50),
        );
        let start = std::time::Instant::now();
        let found = chain
            .beatmap_by_id(BeatmapId::new_trusted(7))
            .await
            .unwrap();
        assert_eq!(found.beatmap_id.get(), 7);
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "the timed-out member must not block the chain"
        );
    }

    #[tokio::test]
    async fn capabilities_are_discovered_from_ports() {
        let member = ChainMember::new("full")
            .with_metadata(Arc::new(MockProvider::new(vec![])))
            .with_sets(Arc::new(MockSetProvider::new(vec![])));
        let caps = member.capabilities();
        assert!(caps.metadata);
        assert!(!caps.files);
        assert!(caps.sets);

        let chain = ProviderChain::new(
            vec![
                member,
                ChainMember::new("files-only")
                    .with_files(Arc::new(crate::mock::MockFileProvider::new(vec![]))),
            ],
            Duration::from_secs(5),
        );
        let listed = chain.capabilities();
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].0, "full");
        let aggregate = chain.aggregate_capabilities();
        assert!(aggregate.metadata && aggregate.files && aggregate.sets);
    }

    #[tokio::test]
    async fn downloads_are_bounded() {
        let sets = Arc::new(MockSetProvider::new(vec![set(1)]));
        sets.set_archive(BeatmapsetId::new_trusted(1), vec![0u8; 1024]);
        let chain = ProviderChain::new(
            vec![ChainMember::new("sets").with_sets(sets)],
            Duration::from_secs(5),
        )
        .with_max_archive_bytes(100);
        match chain.download(BeatmapsetId::new_trusted(1)).await {
            Err(BeatmapLookupError::Unavailable(message)) => {
                assert!(message.contains("bound"))
            }
            other => panic!("expected bounded download rejection, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn set_search_falls_through_to_lower_priority_members() {
        let high = Arc::new(MockSetProvider::new(vec![]));
        let low = Arc::new(MockSetProvider::new(vec![set(5)]));
        let chain = ProviderChain::new(
            vec![
                ChainMember::new("high").with_sets(high),
                ChainMember::new("low").with_sets(low),
            ],
            Duration::from_secs(5),
        );
        // The high member answers with an empty result (a valid
        // answer): the first Ok wins, even when empty.
        let result = chain.search(&query()).await.unwrap();
        assert_eq!(result.total, 0);
        // Set details fall through Unknown to the lower member.
        let found = chain.set_by_id(BeatmapsetId::new_trusted(5)).await.unwrap();
        assert_eq!(found.beatmapset_id.get(), 5);
    }
}
