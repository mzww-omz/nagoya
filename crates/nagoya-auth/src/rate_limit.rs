//! An in-memory, bounded token-bucket rate limiter for authentication
//! attempts (project requirements §10: authentication rate limiting).
//!
//! Bounded by construction: the tracker holds at most `max_entries` keys;
//! when full, the least-recently-seen entry is evicted to make room.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The result of a rate-limit check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateLimitDecision {
    /// Whether the attempt may proceed.
    pub allowed: bool,
    /// How long the caller should wait before retrying when rejected.
    pub retry_after: Duration,
}

#[derive(Debug, Clone, Copy)]
struct Bucket {
    tokens: f64,
    last_refill: Instant,
    last_seen: Instant,
}

/// A token-bucket rate limiter keyed by an arbitrary string (e.g. username
/// or IP address).
#[derive(Debug)]
pub struct RateLimiter {
    capacity: f64,
    refill_per_sec: f64,
    max_entries: usize,
    buckets: Mutex<HashMap<String, Bucket>>,
}

impl RateLimiter {
    /// Create a limiter allowing bursts of `capacity` attempts, refilling
    /// at `refill_per_sec` tokens per second, tracking at most
    /// `max_entries` distinct keys.
    pub fn new(capacity: u32, refill_per_sec: f64, max_entries: usize) -> Self {
        Self {
            capacity: f64::from(capacity),
            refill_per_sec,
            max_entries,
            buckets: Mutex::new(HashMap::new()),
        }
    }

    /// Check and consume one token for `key`.
    pub fn check(&self, key: &str) -> RateLimitDecision {
        let now = Instant::now();
        let mut buckets = self.buckets.lock().unwrap_or_else(|e| e.into_inner());

        if !buckets.contains_key(key) && buckets.len() >= self.max_entries {
            // Bounded memory: evict the least-recently-seen entry.
            if let Some(victim) = buckets
                .iter()
                .min_by_key(|(_, b)| b.last_seen)
                .map(|(k, _)| k.clone())
            {
                buckets.remove(&victim);
            }
        }

        let bucket = buckets.entry(key.to_owned()).or_insert(Bucket {
            tokens: self.capacity,
            last_refill: now,
            last_seen: now,
        });

        let elapsed = now.duration_since(bucket.last_refill).as_secs_f64();
        bucket.tokens = (bucket.tokens + elapsed * self.refill_per_sec).min(self.capacity);
        bucket.last_refill = now;
        bucket.last_seen = now;

        if bucket.tokens >= 1.0 {
            bucket.tokens -= 1.0;
            RateLimitDecision {
                allowed: true,
                retry_after: Duration::ZERO,
            }
        } else {
            let deficit = 1.0 - bucket.tokens;
            let wait = if self.refill_per_sec > 0.0 {
                Duration::from_secs_f64(deficit / self.refill_per_sec)
            } else {
                Duration::from_secs(3600)
            };
            RateLimitDecision {
                allowed: false,
                retry_after: wait,
            }
        }
    }

    /// Remove all tracked state for `key` (e.g. after a successful login).
    pub fn reset(&self, key: &str) {
        let mut buckets = self.buckets.lock().unwrap_or_else(|e| e.into_inner());
        buckets.remove(key);
    }

    /// Number of currently tracked keys (bounded by `max_entries`).
    pub fn tracked_keys(&self) -> usize {
        self.buckets
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bursts_are_allowed_then_limited() {
        let limiter = RateLimiter::new(3, 0.0, 16);
        assert!(limiter.check("user").allowed);
        assert!(limiter.check("user").allowed);
        assert!(limiter.check("user").allowed);
        let denied = limiter.check("user");
        assert!(!denied.allowed);
        assert!(denied.retry_after > Duration::ZERO);
    }

    #[test]
    fn keys_are_independent() {
        let limiter = RateLimiter::new(1, 0.0, 16);
        assert!(limiter.check("a").allowed);
        assert!(!limiter.check("a").allowed);
        assert!(limiter.check("b").allowed);
    }

    #[test]
    fn tokens_refill_over_time() {
        let limiter = RateLimiter::new(1, 100.0, 16);
        assert!(limiter.check("a").allowed);
        assert!(!limiter.check("a").allowed);
        std::thread::sleep(Duration::from_millis(20));
        assert!(limiter.check("a").allowed);
    }

    #[test]
    fn tracker_is_bounded() {
        let limiter = RateLimiter::new(1, 0.0, 4);
        for i in 0..100 {
            limiter.check(&format!("key-{i}"));
        }
        assert!(limiter.tracked_keys() <= 4);
    }

    #[test]
    fn reset_clears_state() {
        let limiter = RateLimiter::new(1, 0.0, 16);
        assert!(limiter.check("a").allowed);
        assert!(!limiter.check("a").allowed);
        limiter.reset("a");
        assert!(limiter.check("a").allowed);
    }
}
