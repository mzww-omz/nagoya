//! Bounded, generation/content-keyed caches for skin resolution.
//!
//! Addresses GAP-R21/R18: repeated hot-path lookups must not decode or
//! scan images again. All caches are byte-bounded LRU caches from
//! `nagoya-client-resources::cache`; keys include the provider content
//! hashes (or provider identity when a custom provider exposes no hash),
//! resolution policy, limits and skin version, so stale entries become
//! unreachable after a skin switch even before eviction.

use std::sync::Arc;

use nagoya_client_resources::cache::{ByteBoundedLruCache, CacheKey, InsertOutcome};

use crate::image::DecodedPng;
use crate::resolver::{AnimationLookup, SampleLookup, TextureLookup};

/// Instrumented cache hit/miss and budget counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CacheStats {
    /// Decoded image cache hits (including cached invalid outcomes).
    pub decode_hits: u64,
    /// Decoded image cache misses (decode attempted).
    pub decode_misses: u64,
    /// Texture lookup-plan cache hits.
    pub texture_hits: u64,
    /// Texture lookup-plan cache misses.
    pub texture_misses: u64,
    /// Animation lookup-plan cache hits.
    pub animation_hits: u64,
    /// Animation lookup-plan cache misses.
    pub animation_misses: u64,
    /// Sample lookup-plan cache hits.
    pub sample_hits: u64,
    /// Sample lookup-plan cache misses.
    pub sample_misses: u64,
    /// Total LRU evictions across caches.
    pub evictions: u64,
    /// Bytes currently accounted in the decoded image cache.
    pub decoded_bytes: usize,
    /// Entries currently in the decoded image cache.
    pub decoded_entries: usize,
    /// Entries currently in the texture-plan cache.
    pub texture_entries: usize,
    /// Entries currently in the animation-plan cache.
    pub animation_entries: usize,
    /// Entries currently in the sample-plan cache.
    pub sample_entries: usize,
}

/// Result of a bounded image decode stored in the decode cache
/// (negative results are cached too).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DecodeOutcome {
    Ok(Arc<DecodedPng>),
    Err(String),
}

/// Default decoded-image budget (64 MiB).
pub const DEFAULT_DECODED_CACHE_BYTES: usize = 64 * 1024 * 1024;
/// Default lookup-plan budget per plan namespace (2 MiB).
pub const DEFAULT_PLAN_CACHE_BYTES: usize = 2 * 1024 * 1024;

/// The cache set owned by a [`crate::resolver::Resolver`].
pub(crate) struct ResolverCaches {
    decoded: ByteBoundedLruCache<DecodeOutcome>,
    textures: ByteBoundedLruCache<TextureLookup>,
    animations: ByteBoundedLruCache<AnimationLookup>,
    samples: ByteBoundedLruCache<SampleLookup>,
    stats: CacheStats,
}

impl ResolverCaches {
    pub(crate) fn new(decoded_budget: usize, plan_budget: usize) -> Self {
        Self {
            decoded: ByteBoundedLruCache::new(decoded_budget),
            textures: ByteBoundedLruCache::new(plan_budget),
            animations: ByteBoundedLruCache::new(plan_budget),
            samples: ByteBoundedLruCache::new(plan_budget),
            stats: CacheStats::default(),
        }
    }

    fn sync_evictions(&mut self) {
        self.stats.evictions = self
            .decoded
            .eviction_count()
            .saturating_add(self.textures.eviction_count())
            .saturating_add(self.animations.eviction_count())
            .saturating_add(self.samples.eviction_count());
    }

    pub(crate) fn decoded_get(&mut self, key: &CacheKey) -> Option<DecodeOutcome> {
        if let Some(v) = self.decoded.get(key) {
            self.stats.decode_hits = self.stats.decode_hits.saturating_add(1);
            return Some(v.clone());
        }
        self.stats.decode_misses = self.stats.decode_misses.saturating_add(1);
        None
    }

    // The actual insertion path is explicit to keep pixel-sized accounting
    // without cloning the decoded buffer.
    pub(crate) fn store_decoded(&mut self, key: CacheKey, outcome: DecodeOutcome) {
        let bytes = match &outcome {
            DecodeOutcome::Ok(img) => img.rgba.len().saturating_add(128),
            DecodeOutcome::Err(msg) => msg.len().saturating_add(64),
        };
        match self.decoded.insert(key, outcome, bytes.max(64)) {
            InsertOutcome::Inserted
            | InsertOutcome::Replaced(_)
            | InsertOutcome::ExceedsBudget(_) => {}
        }
        self.sync_evictions();
    }

    pub(crate) fn texture_get(&mut self, key: &CacheKey) -> Option<TextureLookup> {
        if let Some(v) = self.textures.get(key) {
            self.stats.texture_hits = self.stats.texture_hits.saturating_add(1);
            return Some(v.clone());
        }
        self.stats.texture_misses = self.stats.texture_misses.saturating_add(1);
        None
    }

    pub(crate) fn texture_insert(&mut self, key: CacheKey, value: TextureLookup) {
        let bytes = texture_size(&value);
        let _ = self.textures.insert(key, value, bytes);
        self.sync_evictions();
    }

    pub(crate) fn animation_get(&mut self, key: &CacheKey) -> Option<AnimationLookup> {
        if let Some(v) = self.animations.get(key) {
            self.stats.animation_hits = self.stats.animation_hits.saturating_add(1);
            return Some(v.clone());
        }
        self.stats.animation_misses = self.stats.animation_misses.saturating_add(1);
        None
    }

    pub(crate) fn animation_insert(&mut self, key: CacheKey, value: AnimationLookup) {
        let bytes = animation_size(&value);
        let _ = self.animations.insert(key, value, bytes);
        self.sync_evictions();
    }

    pub(crate) fn sample_get(&mut self, key: &CacheKey) -> Option<SampleLookup> {
        if let Some(v) = self.samples.get(key) {
            self.stats.sample_hits = self.stats.sample_hits.saturating_add(1);
            return Some(v.clone());
        }
        self.stats.sample_misses = self.stats.sample_misses.saturating_add(1);
        None
    }

    pub(crate) fn sample_insert(&mut self, key: CacheKey, value: SampleLookup) {
        let bytes = sample_size(&value);
        let _ = self.samples.insert(key, value, bytes);
        self.sync_evictions();
    }

    pub(crate) fn stats(&self) -> CacheStats {
        let mut s = self.stats;
        s.evictions = self
            .decoded
            .eviction_count()
            .saturating_add(self.textures.eviction_count())
            .saturating_add(self.animations.eviction_count())
            .saturating_add(self.samples.eviction_count());
        s.decoded_bytes = self.decoded.total_bytes();
        s.decoded_entries = self.decoded.len();
        s.texture_entries = self.textures.len();
        s.animation_entries = self.animations.len();
        s.sample_entries = self.samples.len();
        s
    }

    pub(crate) fn clear(&mut self) {
        let capacity = self.decoded.capacity_bytes();
        let plan = self.textures.capacity_bytes();
        *self = Self::new(capacity, plan);
    }
}

fn texture_size(v: &TextureLookup) -> usize {
    let strings = v.provider.as_ref().map_or(0, String::len)
        + v.candidate.as_ref().map_or(0, String::len)
        + v.warnings.iter().map(String::len).sum::<usize>()
        + v.trace
            .iter()
            .map(|t| t.provider.len() + t.candidate.len() + t.reason.len() + 64)
            .sum::<usize>();
    128 + strings
}

fn animation_size(v: &AnimationLookup) -> usize {
    let strings = v.provider.as_ref().map_or(0, String::len)
        + v.frames.iter().map(|s| s.len() + 24).sum::<usize>()
        + v.warnings.iter().map(String::len).sum::<usize>()
        + v.trace
            .iter()
            .map(|t| t.provider.len() + t.candidate.len() + t.reason.len() + 64)
            .sum::<usize>();
    160 + strings
}

fn sample_size(v: &SampleLookup) -> usize {
    let strings = v.provider.as_ref().map_or(0, String::len)
        + v.candidate.as_ref().map_or(0, String::len)
        + v.warnings.iter().map(String::len).sum::<usize>()
        + v.trace
            .iter()
            .map(|t| t.provider.len() + t.candidate.len() + t.reason.len() + 64)
            .sum::<usize>();
    128 + strings
}

impl std::fmt::Debug for ResolverCaches {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ResolverCaches")
            .field("stats", &self.stats())
            .finish()
    }
}
