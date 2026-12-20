//! Byte-bounded LRU cache.
//!
//! [PROPOSED] skinning.md §10.3: parsed configuration, encoded images,
//! GPU textures, decoded PCM and lookup plans are cached separately;
//! "caches are byte-bounded and LRU-evicted", and all keys include
//! content hashes so stale entries are unreachable even before
//! eviction (skinning.md §10.2).
//!
//! This implementation favors auditable simplicity over raw
//! throughput: a `HashMap` plus a monotonic use tick, evicting the
//! least-recently-used entry by scan. Cache sizes in the client
//! foundation are modest (bounded import buffers, decoded fixtures);
//! a intrusive-list optimization can replace the scan later without
//! changing the contract.

use std::collections::HashMap;

/// A cache key: a namespace plus a content hash.
///
/// The content hash makes stale entries unreachable after a package or
/// generation change ([PROPOSED] skinning.md §10.2–10.3).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CacheKey {
    /// Cache namespace (e.g. "skin-config", "pcm", "lookup-plan").
    pub namespace: String,
    /// Content hash of the cached value's inputs.
    pub hash: [u8; 32],
}

impl CacheKey {
    /// Creates a key.
    pub fn new(namespace: &str, hash: [u8; 32]) -> Self {
        Self {
            namespace: namespace.to_string(),
            hash,
        }
    }
}

/// The result of [`ByteBoundedLruCache::insert`].
#[derive(Debug, PartialEq, Eq)]
pub enum InsertOutcome<V> {
    /// The value was inserted under a new key.
    Inserted,
    /// The value replaced an existing entry under the same key; the
    /// old value is returned.
    Replaced(V),
    /// The value itself exceeds the total budget; it is returned
    /// uninserted and the cache is unchanged.
    ExceedsBudget(V),
}

struct Entry<V> {
    value: V,
    bytes: usize,
    tick: u64,
}
/// A byte-bounded least-recently-used cache.
///
/// Invariants:
/// - `total_bytes()` never exceeds the configured budget after any
///   successful insert;
/// - `get` promotes the entry to most-recently-used;
/// - evictions are counted and observable.
pub struct ByteBoundedLruCache<V> {
    capacity_bytes: usize,
    total_bytes: usize,
    tick: u64,
    evictions: u64,
    entries: HashMap<CacheKey, Entry<V>>,
}

impl<V> ByteBoundedLruCache<V> {
    /// Creates an empty cache with the given byte budget.
    pub fn new(capacity_bytes: usize) -> Self {
        Self {
            capacity_bytes,
            total_bytes: 0,
            tick: 0,
            evictions: 0,
            entries: HashMap::new(),
        }
    }

    /// Returns the value for `key`, promoting it to most-recently-used.
    pub fn get(&mut self, key: &CacheKey) -> Option<&V> {
        self.tick = self.tick.wrapping_add(1);
        let tick = self.tick;
        self.entries.get_mut(key).map(|e| {
            e.tick = tick;
            &e.value
        })
    }

    /// Whether the key is present (does not promote).
    pub fn contains(&self, key: &CacheKey) -> bool {
        self.entries.contains_key(key)
    }

    /// Inserts a value accounting `value_bytes` against the budget.
    ///
    /// Evicts least-recently-used entries until the new value fits.
    /// If the value alone exceeds the whole budget it is returned via
    /// [`InsertOutcome::ExceedsBudget`] and nothing changes.
    pub fn insert(&mut self, key: CacheKey, value: V, value_bytes: usize) -> InsertOutcome<V> {
        if value_bytes > self.capacity_bytes {
            return InsertOutcome::ExceedsBudget(value);
        }
        self.tick = self.tick.wrapping_add(1);
        let tick = self.tick;

        let replaced = self.entries.remove(&key).map(|old| {
            self.total_bytes -= old.bytes;
            old.value
        });

        while self.total_bytes + value_bytes > self.capacity_bytes {
            // Evict the least-recently-used entry.
            let lru_key = self
                .entries
                .iter()
                .min_by_key(|(_, e)| e.tick)
                .map(|(k, _)| k.clone());
            match lru_key {
                Some(k) => {
                    if let Some(old) = self.entries.remove(&k) {
                        self.total_bytes -= old.bytes;
                        self.evictions = self.evictions.saturating_add(1);
                    }
                }
                None => break,
            }
        }

        self.total_bytes += value_bytes;
        self.entries.insert(
            key,
            Entry {
                value,
                bytes: value_bytes,
                tick,
            },
        );
        match replaced {
            Some(old) => InsertOutcome::Replaced(old),
            None => InsertOutcome::Inserted,
        }
    }

    /// Number of entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the cache is empty.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Total accounted bytes; never exceeds the budget.
    pub fn total_bytes(&self) -> usize {
        self.total_bytes
    }

    /// The configured byte budget.
    pub fn capacity_bytes(&self) -> usize {
        self.capacity_bytes
    }

    /// Number of LRU evictions performed.
    pub fn eviction_count(&self) -> u64 {
        self.evictions
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hash::sha256;

    fn key(n: u8) -> CacheKey {
        CacheKey::new("test", sha256(&[n]))
    }

    #[test]
    fn budget_is_never_exceeded() {
        let mut cache: ByteBoundedLruCache<Vec<u8>> = ByteBoundedLruCache::new(100);
        for i in 0..10u8 {
            let outcome = cache.insert(key(i), vec![i; 30], 30);
            assert_eq!(outcome, InsertOutcome::Inserted);
            assert!(cache.total_bytes() <= 100);
        }
        // 3 entries of 30 bytes fit; the rest were evicted.
        assert_eq!(cache.len(), 3);
        assert_eq!(cache.total_bytes(), 90);
        assert_eq!(cache.eviction_count(), 7);
    }

    #[test]
    fn lru_eviction_order_is_correct() {
        let mut cache: ByteBoundedLruCache<u8> = ByteBoundedLruCache::new(30);
        cache.insert(key(1), 1, 10);
        cache.insert(key(2), 2, 10);
        cache.insert(key(3), 3, 10);
        // Touch key(1) so key(2) becomes LRU.
        assert_eq!(cache.get(&key(1)), Some(&1));
        cache.insert(key(4), 4, 10);
        assert!(cache.contains(&key(1)));
        assert!(!cache.contains(&key(2)));
        assert!(cache.contains(&key(3)));
        assert!(cache.contains(&key(4)));
    }

    #[test]
    fn oversized_value_is_returned_uninserted() {
        let mut cache: ByteBoundedLruCache<u8> = ByteBoundedLruCache::new(10);
        let outcome = cache.insert(key(1), 7, 11);
        assert_eq!(outcome, InsertOutcome::ExceedsBudget(7));
        assert!(cache.is_empty());
        assert_eq!(cache.total_bytes(), 0);
    }

    #[test]
    fn replace_returns_old_value_and_updates_accounting() {
        let mut cache: ByteBoundedLruCache<u8> = ByteBoundedLruCache::new(100);
        cache.insert(key(1), 1, 10);
        let outcome = cache.insert(key(1), 2, 20);
        assert_eq!(outcome, InsertOutcome::Replaced(1));
        assert_eq!(cache.total_bytes(), 20);
        assert_eq!(cache.get(&key(1)), Some(&2));
    }

    #[test]
    fn distinct_namespaces_do_not_collide() {
        let mut cache: ByteBoundedLruCache<u8> = ByteBoundedLruCache::new(100);
        let h = sha256(b"same");
        cache.insert(CacheKey::new("a", h), 1, 10);
        cache.insert(CacheKey::new("b", h), 2, 10);
        assert_eq!(cache.len(), 2);
        assert_eq!(cache.get(&CacheKey::new("a", h)), Some(&1));
        assert_eq!(cache.get(&CacheKey::new("b", h)), Some(&2));
    }

    #[test]
    fn get_promotes_recency() {
        let mut cache: ByteBoundedLruCache<u8> = ByteBoundedLruCache::new(20);
        cache.insert(key(1), 1, 10);
        cache.insert(key(2), 2, 10);
        cache.get(&key(1));
        cache.get(&key(1));
        cache.insert(key(3), 3, 10);
        assert!(cache.contains(&key(1)));
        assert!(!cache.contains(&key(2)));
    }
}
