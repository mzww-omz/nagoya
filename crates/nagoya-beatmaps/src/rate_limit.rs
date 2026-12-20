//! Client-side rate limiting and bounded retry for upstream providers.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use nagoya_domain::{BeatmapId, BeatmapMetadata};

use crate::provider::{BeatmapLookupError, BeatmapProvider};

/// A token bucket rate limiter.
#[derive(Debug)]
struct TokenBucket {
    tokens: f64,
    capacity: f64,
    refill_per_sec: f64,
    last_refill: Instant,
}

impl TokenBucket {
    fn new(capacity: f64, refill_per_sec: f64) -> Self {
        Self {
            tokens: capacity,
            capacity,
            refill_per_sec,
            last_refill: Instant::now(),
        }
    }

    /// Try to consume one token.
    ///
    /// Returns `Ok(wait)` with the time the caller must sleep before the
    /// token is usable (zero when a token was available immediately), or
    /// `Err(wait)` when the required wait exceeds `max_wait`.
    fn acquire(&mut self, max_wait: Duration) -> Result<Duration, Duration> {
        let now = Instant::now();
        let elapsed = now.duration_since(self.last_refill).as_secs_f64();
        self.tokens = (self.tokens + elapsed * self.refill_per_sec).min(self.capacity);
        self.last_refill = now;
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            return Ok(Duration::ZERO);
        }
        if self.refill_per_sec <= 0.0 {
            return Err(Duration::from_secs(3600));
        }
        let wait = Duration::from_secs_f64((1.0 - self.tokens) / self.refill_per_sec);
        if wait > max_wait {
            return Err(wait);
        }
        // Reserve the incoming token for this caller: account for it now
        // so concurrent acquirers queue behind this one.
        self.tokens = 0.0;
        self.last_refill = now + wait;
        Ok(wait)
    }
}

/// A [`BeatmapProvider`] wrapper that rate-limits calls to the inner
/// provider with a token bucket.
///
/// When the bucket is empty the wrapper waits for a refill up to
/// `max_wait`; beyond that the call fails with
/// [`BeatmapLookupError::Unavailable`] so callers can back off (see
/// [`RetryingProvider`]).
pub struct RateLimitedProvider<P> {
    inner: P,
    bucket: Mutex<TokenBucket>,
    max_wait: Duration,
}

impl<P> RateLimitedProvider<P> {
    /// Wrap `inner` with a bucket of `capacity` tokens refilling at
    /// `refill_per_sec` tokens per second.
    pub fn new(inner: P, capacity: u32, refill_per_sec: f64, max_wait: Duration) -> Self {
        Self {
            inner,
            bucket: Mutex::new(TokenBucket::new(capacity as f64, refill_per_sec)),
            max_wait,
        }
    }

    async fn acquire(&self) -> Result<(), BeatmapLookupError> {
        let wait = {
            let mut bucket = self.bucket.lock().unwrap_or_else(|e| e.into_inner());
            bucket.acquire(self.max_wait)
        };
        match wait {
            Ok(wait) => {
                if !wait.is_zero() {
                    tokio::time::sleep(wait).await;
                }
                Ok(())
            }
            Err(wait) => Err(BeatmapLookupError::Unavailable(format!(
                "rate limit exceeded; retry after {wait:?}"
            ))),
        }
    }
}

#[async_trait]
impl<P: BeatmapProvider> BeatmapProvider for RateLimitedProvider<P> {
    async fn beatmap_by_id(&self, id: BeatmapId) -> Result<BeatmapMetadata, BeatmapLookupError> {
        self.acquire().await?;
        self.inner.beatmap_by_id(id).await
    }

    async fn beatmap_by_md5(&self, md5: &str) -> Result<BeatmapMetadata, BeatmapLookupError> {
        self.acquire().await?;
        self.inner.beatmap_by_md5(md5).await
    }
}

/// A [`BeatmapProvider`] wrapper that retries unavailable lookups with
/// exponential backoff.
///
/// [`BeatmapLookupError::Unknown`] is never retried (the answer is
/// definitive). At most `max_attempts` calls reach the inner provider;
/// the delay before attempt `n` is `base_delay * 2^(n-1)`.
pub struct RetryingProvider<P> {
    inner: P,
    max_attempts: u32,
    base_delay: Duration,
}

impl<P> RetryingProvider<P> {
    /// Wrap `inner` with bounded retry.
    ///
    /// `max_attempts` counts total attempts (1 = no retry).
    pub fn new(inner: P, max_attempts: u32, base_delay: Duration) -> Self {
        Self {
            inner,
            max_attempts: max_attempts.max(1),
            base_delay,
        }
    }

    fn backoff(&self, attempt: u32) -> Duration {
        self.base_delay
            .saturating_mul(2u32.saturating_pow(attempt.saturating_sub(1)))
    }
}

#[async_trait]
impl<P: BeatmapProvider> BeatmapProvider for RetryingProvider<P> {
    async fn beatmap_by_id(&self, id: BeatmapId) -> Result<BeatmapMetadata, BeatmapLookupError> {
        let mut attempt = 1u32;
        loop {
            match self.inner.beatmap_by_id(id).await {
                Err(BeatmapLookupError::Unavailable(_)) if attempt < self.max_attempts => {
                    tokio::time::sleep(self.backoff(attempt)).await;
                    attempt += 1;
                }
                other => return other,
            }
        }
    }

    async fn beatmap_by_md5(&self, md5: &str) -> Result<BeatmapMetadata, BeatmapLookupError> {
        let mut attempt = 1u32;
        loop {
            match self.inner.beatmap_by_md5(md5).await {
                Err(BeatmapLookupError::Unavailable(_)) if attempt < self.max_attempts => {
                    tokio::time::sleep(self.backoff(attempt)).await;
                    attempt += 1;
                }
                other => return other,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock::MockProvider;
    use nagoya_domain::{BeatmapStatus, BeatmapsetId, Ruleset, Timestamp};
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

    #[tokio::test]
    async fn rate_limiter_rejects_when_bucket_is_empty_and_no_wait_allowed() {
        let mock = Arc::new(MockProvider::new(vec![sample(75, MD5)]));
        // Capacity 1, no refill, no waiting: the second call fails fast.
        let limited = RateLimitedProvider::new(mock.clone(), 1, 0.0, Duration::ZERO);
        let id = BeatmapId::new_trusted(75);

        assert!(limited.beatmap_by_id(id).await.is_ok());
        assert!(matches!(
            limited.beatmap_by_id(id).await,
            Err(BeatmapLookupError::Unavailable(_))
        ));
        assert_eq!(
            mock.call_counts().by_id,
            1,
            "rejected call never reaches inner"
        );
    }

    #[tokio::test]
    async fn rate_limiter_waits_for_refill_within_max_wait() {
        let mock = Arc::new(MockProvider::new(vec![sample(75, MD5)]));
        // Capacity 1, refilling 50 tokens/sec, waiting up to 1s: the
        // second call waits ~20ms for a refill and then succeeds.
        let limited = RateLimitedProvider::new(mock.clone(), 1, 50.0, Duration::from_secs(1));
        let id = BeatmapId::new_trusted(75);

        assert!(limited.beatmap_by_id(id).await.is_ok());
        assert!(limited.beatmap_by_id(id).await.is_ok());
        assert_eq!(mock.call_counts().by_id, 2);
    }

    #[tokio::test]
    async fn retrying_provider_retries_unavailable_with_bounded_attempts() {
        let mock = Arc::new(MockProvider::new(vec![sample(75, MD5)]));
        mock.set_failure(Some("flaky".to_owned()));
        let retrying = RetryingProvider::new(mock.clone(), 3, Duration::ZERO);
        let id = BeatmapId::new_trusted(75);

        // Always failing: exactly max_attempts calls reach the inner.
        assert!(matches!(
            retrying.beatmap_by_id(id).await,
            Err(BeatmapLookupError::Unavailable(_))
        ));
        assert_eq!(mock.call_counts().by_id, 3);

        // Recovers once the provider heals.
        mock.set_failure(None);
        assert!(retrying.beatmap_by_id(id).await.is_ok());
    }

    #[tokio::test]
    async fn retrying_provider_never_retries_unknown() {
        let mock = Arc::new(MockProvider::new(vec![]));
        let retrying = RetryingProvider::new(mock.clone(), 5, Duration::ZERO);
        assert_eq!(
            retrying.beatmap_by_id(BeatmapId::new_trusted(75)).await,
            Err(BeatmapLookupError::Unknown)
        );
        assert_eq!(mock.call_counts().by_id, 1);
    }

    #[tokio::test]
    async fn retry_eventually_succeeds_after_transient_failures() {
        // A provider that fails twice then succeeds.
        struct FlakyProvider {
            inner: MockProvider,
            failures_left: Mutex<u32>,
        }
        #[async_trait]
        impl BeatmapProvider for FlakyProvider {
            async fn beatmap_by_id(
                &self,
                id: BeatmapId,
            ) -> Result<BeatmapMetadata, BeatmapLookupError> {
                let should_fail = {
                    let mut left = self.failures_left.lock().unwrap_or_else(|e| e.into_inner());
                    if *left > 0 {
                        *left -= 1;
                        true
                    } else {
                        false
                    }
                };
                if should_fail {
                    return Err(BeatmapLookupError::Unavailable("transient".to_owned()));
                }
                self.inner.beatmap_by_id(id).await
            }

            async fn beatmap_by_md5(
                &self,
                md5: &str,
            ) -> Result<BeatmapMetadata, BeatmapLookupError> {
                self.inner.beatmap_by_md5(md5).await
            }
        }

        let flaky = FlakyProvider {
            inner: MockProvider::new(vec![sample(75, MD5)]),
            failures_left: Mutex::new(2),
        };
        let retrying = RetryingProvider::new(flaky, 3, Duration::ZERO);
        let metadata = retrying
            .beatmap_by_id(BeatmapId::new_trusted(75))
            .await
            .unwrap();
        assert_eq!(metadata.beatmap_id.get(), 75);
    }
}
