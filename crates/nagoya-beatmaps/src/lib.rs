//! # nagoya-beatmaps
//!
//! Beatmap metadata for Nagoya. The official osu! beatmap ecosystem remains
//! authoritative: Nagoya mirrors official beatmap/beatmapset identifiers,
//! checksums, mapper attribution and ranking statuses, and never mints its
//! own IDs or approves maps itself (project requirements §11).
//!
//! This crate provides:
//!
//! - [`BeatmapProvider`]: the port through which the rest of the server
//!   resolves beatmap metadata, with explicit
//!   [`BeatmapLookupError::Unknown`] (definitively not found) versus
//!   [`BeatmapLookupError::Unavailable`] (provider error, rate limited)
//!   states.
//! - [`BeatmapFileProvider`]: the port for .osu file content from
//!   permitted sources (needed for server-side performance calculation).
//!   Nagoya never redistributes beatmap archives.
//! - [`MockProvider`]: a deterministic provider for offline tests.
//! - [`BeatmapCache`] + [`MemoryBeatmapCache`] + [`CachingProvider`]:
//!   persistent metadata caching with TTL and stale-if-error serving.
//! - [`RateLimitedProvider`] + [`RetryingProvider`]: client-side rate
//!   limiting and bounded retry with backoff for upstream APIs.
//!
//! The official-API implementation lives behind the `official-api`
//! feature; storage adapters for [`BeatmapCache`] live in
//! `nagoya-storage`.

mod cache;
mod caching;
mod chain;
mod local;
mod mock;
#[cfg(feature = "official-api")]
mod official;
mod provider;
mod rate_limit;
mod sync;

pub use cache::{BeatmapCache, BeatmapCacheError, CachedBeatmap, MemoryBeatmapCache};
pub use caching::CachingProvider;
pub use chain::{
    ChainMember, ProviderCapabilities, ProviderChain, DEFAULT_ATTEMPT_TIMEOUT,
    DEFAULT_MAX_ARCHIVE_BYTES,
};
pub use local::{LocalDirectoryProvider, LocalProviderError};
pub use mock::{MockFileProvider, MockProvider, MockSetProvider};
#[cfg(feature = "official-api")]
pub use official::{
    OfficialApiFileProvider, OfficialApiProvider, DEFAULT_BASE_URL, DEFAULT_FILE_BASE_URL,
};
pub use provider::{
    BeatmapFileProvider, BeatmapLookupError, BeatmapProvider, BeatmapSearchQuery,
    BeatmapSearchResult, BeatmapSearchSort, BeatmapSetProvider,
};
pub use rate_limit::{RateLimitedProvider, RetryingProvider};
pub use sync::{sync_stale_entries, SyncReport};
