//! # nagoya-client-platform
//!
//! Clock abstractions for the nagoya! client: monotonic real-time clocks
//! and pure monotonic↔beatmap clock maps.
//!
//! Evidence and design contract: `docs/research/client/audio-timing.md`
//! §1–§3 and `docs/research/client/gameplay-engine.md` §3 define four
//! clock domains — monotonic real time (`M`, integer nanoseconds), audio
//! sample frames (`A`), beatmap timeline (`B`, milliseconds in the
//! research documents, represented here as integer nanoseconds), and
//! render time (`R`, never authoritative for judgement).
//!
//! Rules implemented here:
//!
//! - All gameplay-relevant time is integer nanoseconds ([PROPOSED]
//!   gameplay-engine.md §8.2: integer nanoseconds avoid accumulated float
//!   delta error and host locale dependence).
//! - [`ClockMap`] implementations are pure functions of their stored
//!   parameters so that identical inputs always produce identical
//!   beatmap times (determinism contract, gameplay-engine.md §8.4).
//! - Rate is expressed in parts-per-million (`i32`) so DT (1.5×) and HT
//!   (0.75×) are exact integers and no float enters hashed state.
//!
//! This crate depends only on `std` (ADR-0001 style dependency rule).

use std::sync::Arc;
use std::time::Instant;

/// Monotonic real time in nanoseconds from an arbitrary epoch.
pub type MonotonicNanos = i64;

/// Beatmap timeline position in nanoseconds.
///
/// The research documents express beatmap time in milliseconds
/// (`gameplay-engine.md` §3.1 domain `B`); the engine stores it as
/// integer nanoseconds so that sub-millisecond judgement boundaries
/// (e.g. lazer-reference `Floor(x) − 0.5` windows) are exact.
pub type BeatmapNanos = i64;

/// A monotonic real-time clock.
///
/// Implementations must be monotonic: repeated calls never return a
/// smaller value. Wall-clock (`SystemTime`) sources are explicitly not
/// acceptable here.
pub trait MonotonicClock: Send + Sync {
    /// Nanoseconds since an arbitrary, implementation-defined epoch.
    fn now_ns(&self) -> MonotonicNanos;
}

/// Monotonic clock backed by [`std::time::Instant`]
/// (`CLOCK_MONOTONIC`/`QPC`/`mach_absolute_time` semantics per platform).
#[derive(Debug)]
pub struct StdMonotonicClock {
    epoch: Instant,
}

impl StdMonotonicClock {
    /// Creates a clock whose epoch is the moment of construction.
    pub fn new() -> Self {
        Self {
            epoch: Instant::now(),
        }
    }
}

impl Default for StdMonotonicClock {
    fn default() -> Self {
        Self::new()
    }
}

impl MonotonicClock for StdMonotonicClock {
    fn now_ns(&self) -> MonotonicNanos {
        // Saturating: an Instant duration beyond i64::MAX ns (~292 years)
        // is not representable; saturate rather than wrap.
        self.epoch.elapsed().as_nanos().min(i64::MAX as u128) as MonotonicNanos
    }
}

/// A manually advanced clock for deterministic tests.
///
/// [PROPOSED] test utility: lets tests inject exact timestamps without
/// depending on host timing.
#[derive(Debug, Clone)]
pub struct ManualClock {
    now_ns: MonotonicNanos,
}

impl ManualClock {
    /// Creates a clock reading `start_ns`.
    pub fn new(start_ns: MonotonicNanos) -> Self {
        Self { now_ns: start_ns }
    }

    /// Advances the clock by `delta_ns` (may be negative for
    /// discontinuity tests; the clock itself does not enforce
    /// monotonicity — callers testing monotonic sources should not
    /// advance backwards).
    pub fn advance_by(&mut self, delta_ns: i64) {
        self.now_ns = self.now_ns.saturating_add(delta_ns);
    }

    /// Sets the clock to an absolute reading.
    pub fn set_ns(&mut self, now_ns: MonotonicNanos) {
        self.now_ns = now_ns;
    }
}

impl MonotonicClock for ManualClock {
    fn now_ns(&self) -> MonotonicNanos {
        self.now_ns
    }
}

/// A shared clock handle.
pub type SharedClock = Arc<dyn MonotonicClock>;

/// Round half away from zero on an i128 ratio, deterministically.
///
/// Used by all fixed-point conversions in the client so that rounding
/// never depends on float behavior.
pub fn round_ratio_half_away(numerator: i128, denominator: i128) -> i64 {
    debug_assert!(denominator > 0);
    let q = numerator / denominator;
    let r = numerator % denominator;
    // |2r| >= denominator means the fraction is at least half.
    if r.saturating_mul(2).abs() >= denominator {
        if numerator >= 0 {
            (q + 1) as i64
        } else {
            (q - 1) as i64
        }
    } else {
        q as i64
    }
}

/// Maps monotonic (real) time to beatmap time and back.
///
/// [PROPOSED] gameplay-engine.md §3.1: at constant playback rate `r`
/// with drift scale near 1, `B(m) = B0 + r·s·(m − m0) − O_B`. This trait
/// is that correlation contract; implementations must be pure functions
/// of stored parameters (no interior mutability that changes results
/// between identical calls) so replays and tests are deterministic.
pub trait ClockMap: Send + Sync {
    /// Beatmap time corresponding to a monotonic timestamp.
    fn to_beatmap_ns(&self, monotonic_ns: MonotonicNanos) -> BeatmapNanos;
    /// Monotonic time corresponding to a beatmap position.
    fn to_monotonic_ns(&self, beatmap_ns: BeatmapNanos) -> MonotonicNanos;
}

/// A linear clock map with integer rate and offset.
///
/// ```text
/// beatmap_ns = anchor_beatmap_ns
///            + round((monotonic_ns − anchor_monotonic_ns) · rate_ppm / 1_000_000)
///            − offset_ns
/// ```
///
/// - `rate_ppm` is parts-per-million: `1_000_000` = 1.0×, `1_500_000` =
///   Double Time, `750_000` = Half Time ([OBSERVED-REF] pinned ppy/osu
///   `ModDoubleTime.SpeedChange = 1.5`, `ModHalfTime.SpeedChange = 0.75`).
/// - `offset_ns` is the composed judgement offset in the beatmap domain;
///   a positive Nagoya offset is subtracted from the mapped input time,
///   shifting judgement earlier ([PROPOSED] audio-timing.md §3,
///   gameplay-engine.md §3.2 rule 4).
/// - All arithmetic is integer (i128 intermediate) with round
///   half-away-from-zero, so results are bit-identical on every host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinearClockMap {
    /// Monotonic timestamp correlated with `anchor_beatmap_ns`.
    pub anchor_monotonic_ns: MonotonicNanos,
    /// Beatmap position correlated with `anchor_monotonic_ns`.
    pub anchor_beatmap_ns: BeatmapNanos,
    /// Playback rate in parts-per-million.
    pub rate_ppm: i32,
    /// Composed judgement offset in beatmap nanoseconds (subtracted).
    pub offset_ns: i64,
}

impl LinearClockMap {
    /// Creates a linear map. `rate_ppm` must be positive.
    pub fn new(
        anchor_monotonic_ns: MonotonicNanos,
        anchor_beatmap_ns: BeatmapNanos,
        rate_ppm: i32,
        offset_ns: i64,
    ) -> Self {
        assert!(rate_ppm > 0, "rate_ppm must be positive");
        Self {
            anchor_monotonic_ns,
            anchor_beatmap_ns,
            rate_ppm,
            offset_ns,
        }
    }

    /// Identity map at 1.0× with no offset, anchored at zero.
    pub fn identity() -> Self {
        Self::new(0, 0, 1_000_000, 0)
    }
}

impl ClockMap for LinearClockMap {
    fn to_beatmap_ns(&self, monotonic_ns: MonotonicNanos) -> BeatmapNanos {
        let delta = (monotonic_ns as i128) - (self.anchor_monotonic_ns as i128);
        let scaled = round_ratio_half_away(delta * (self.rate_ppm as i128), 1_000_000);
        (self.anchor_beatmap_ns as i128)
            .saturating_add(scaled as i128)
            .saturating_sub(self.offset_ns as i128) as i64
    }

    fn to_monotonic_ns(&self, beatmap_ns: BeatmapNanos) -> MonotonicNanos {
        // Inverse of to_beatmap_ns: m = m0 + (B + O − B0) · 1_000_000 / rate.
        let delta =
            (beatmap_ns as i128) + (self.offset_ns as i128) - (self.anchor_beatmap_ns as i128);
        let scaled = round_ratio_half_away(delta * 1_000_000, self.rate_ppm as i128);
        (self.anchor_monotonic_ns as i128).saturating_add(scaled as i128) as i64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_clock_advances_and_sets() {
        let mut clock = ManualClock::new(1_000);
        assert_eq!(clock.now_ns(), 1_000);
        clock.advance_by(500);
        assert_eq!(clock.now_ns(), 1_500);
        clock.set_ns(42);
        assert_eq!(clock.now_ns(), 42);
    }

    #[test]
    fn std_clock_is_monotonic() {
        let clock = StdMonotonicClock::new();
        let a = clock.now_ns();
        let b = clock.now_ns();
        assert!(b >= a);
    }

    #[test]
    fn identity_map_roundtrips() {
        let map = LinearClockMap::identity();
        for m in [-5_000_000_000i64, 0, 1, 123_456_789, 9_999_999_999] {
            assert_eq!(map.to_beatmap_ns(m), m);
            assert_eq!(map.to_monotonic_ns(m), m);
        }
    }

    #[test]
    fn double_time_scales_deltas() {
        // DT 1.5×: 1000 ms of real time advances the beatmap 1500 ms.
        let map = LinearClockMap::new(0, 0, 1_500_000, 0);
        assert_eq!(map.to_beatmap_ns(1_000_000_000), 1_500_000_000);
        // Half Time 0.75×.
        let ht = LinearClockMap::new(0, 0, 750_000, 0);
        assert_eq!(ht.to_beatmap_ns(1_000_000_000), 750_000_000);
    }

    #[test]
    fn positive_offset_shifts_judgement_earlier() {
        // A positive offset is subtracted from the mapped beatmap time.
        let map = LinearClockMap::new(0, 0, 1_000_000, 5_000_000);
        assert_eq!(map.to_beatmap_ns(100_000_000), 95_000_000);
    }

    #[test]
    fn inverse_is_consistent() {
        let map = LinearClockMap::new(1_000_000, 2_000_000, 1_500_000, 3_000);
        for m in [0i64, 1_000_000, 123_456_789, -50_000] {
            let b = map.to_beatmap_ns(m);
            let back = map.to_monotonic_ns(b);
            // Round-trip within one nanosecond of rounding error.
            assert!((back - m).abs() <= 1, "m={m} b={b} back={back}");
        }
    }

    #[test]
    fn rounding_is_half_away_from_zero() {
        assert_eq!(round_ratio_half_away(1, 2), 1);
        assert_eq!(round_ratio_half_away(-1, 2), -1);
        assert_eq!(round_ratio_half_away(3, 2), 2);
        assert_eq!(round_ratio_half_away(-3, 2), -2);
        assert_eq!(round_ratio_half_away(1, 3), 0);
        assert_eq!(round_ratio_half_away(2, 3), 1);
        assert_eq!(round_ratio_half_away(-2, 3), -1);
    }

    #[test]
    fn map_is_deterministic_across_calls() {
        let map = LinearClockMap::new(7, 11, 999_983, 13);
        let a = map.to_beatmap_ns(1_234_567_890);
        let b = map.to_beatmap_ns(1_234_567_890);
        assert_eq!(a, b);
    }
}
