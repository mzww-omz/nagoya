//! Piecewise monotonic↔beatmap clock correlation.
//!
//! Implements the correlation rules of `docs/research/client/gameplay-engine.md`
//! §3.1–§3.2 on top of the platform's integer-only [`LinearClockMap`].

use nagoya_client_platform::{BeatmapNanos, ClockMap, LinearClockMap, MonotonicNanos};

/// One linear correlation segment between the monotonic (`M`) and
/// beatmap (`B`) clock domains.
///
/// ```text
/// B(m) = anchor_beatmap_ns
///      + round_half_away((m - anchor_monotonic_ns) * rate_ppm / 1_000_000)
///      - offset_ns
/// ```
///
/// - `rate_ppm` is parts-per-million: `1_000_000` = 1.0×, `1_500_000` =
///   Double Time, `750_000` = Half Time ([OBSERVED-REF] pinned ppy/osu
///   `ModDoubleTime.SpeedChange = 1.5`, `ModHalfTime.SpeedChange = 0.75`).
///   Must be positive; [`ClockCorrelation`] rejects non-positive rates.
/// - `offset_ns` is the composed judgement offset already expressed in
///   the beatmap domain. A **positive** offset is subtracted from the
///   mapped beatmap time, shifting judgement earlier ([PROPOSED]
///   audio-timing.md §3, gameplay-engine.md §3.2 rule 4). Real-time
///   offset components must be multiplied by the rate before composition
///   (gameplay-engine.md §3.1); that composition happens at the caller,
///   not in this type.
///
/// All arithmetic is integer (i128 intermediate, round half away from
/// zero) via `nagoya_client_platform`, so a segment is a pure,
/// host-independent function of its fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CorrelationSegment {
    /// Segment identifier. [PROPOSED] gameplay-engine.md §3.2 rule 5:
    /// callers should assign strictly increasing ids within a session so
    /// the id can be logged with every judgement; the correlation itself
    /// does not enforce ordering.
    pub id: u64,
    /// Monotonic timestamp correlated with `anchor_beatmap_ns`.
    pub anchor_monotonic_ns: MonotonicNanos,
    /// Beatmap position correlated with `anchor_monotonic_ns`.
    pub anchor_beatmap_ns: BeatmapNanos,
    /// Playback rate in parts-per-million (must be positive).
    pub rate_ppm: i32,
    /// Composed judgement offset in beatmap nanoseconds (subtracted).
    pub offset_ns: i64,
}

/// Piecewise monotonic→beatmap correlation.
///
/// [PROPOSED] gameplay-engine.md §3.2 rule 3: a new segment MUST be
/// started after a seek, pause, rate change, device change, or detected
/// discontinuity, and the mapping must **never smooth across segments**.
/// The **latest** segment answers every query — including queries for
/// timestamps before that segment's anchor, which are answered by linear
/// extrapolation of the latest segment, never by an older segment.
///
/// Pause/resume is expressed as a new segment started at resume time
/// whose `anchor_beatmap_ns` is the frozen beatmap position (during
/// pause `M` continues but `B` remains fixed, gameplay-engine.md §3.2
/// rule 6); a zero-rate "paused" segment is not representable because
/// rates must be positive.
///
/// Implementation note: only the current segment is retained, plus a
/// count of all segments started. Historical segments are deliberately
/// **not** stored — queries must never consult them (never smooth across
/// segments), and retaining them would grow without bound with every
/// pause/seek (AGENTS.md §5). [`ClockCorrelation::segment_count`]
/// reports how many segments have been started in total.
#[derive(Debug, Clone)]
pub struct ClockCorrelation {
    current: CorrelationSegment,
    segment_count: usize,
}

impl ClockCorrelation {
    /// Creates a correlation whose first (current) segment is `segment`.
    ///
    /// # Panics
    ///
    /// Panics if `segment.rate_ppm <= 0`, matching
    /// `nagoya_client_platform::LinearClockMap::new`.
    pub fn new(segment: CorrelationSegment) -> Self {
        assert!(segment.rate_ppm > 0, "rate_ppm must be positive");
        Self {
            current: segment,
            segment_count: 1,
        }
    }

    /// Starts a new segment, replacing the current one. All subsequent
    /// queries are answered by the new segment only; the previous segment
    /// is never consulted again (no smoothing across the boundary).
    ///
    /// # Panics
    ///
    /// Panics if `segment.rate_ppm <= 0`.
    pub fn start_segment(&mut self, segment: CorrelationSegment) {
        assert!(segment.rate_ppm > 0, "rate_ppm must be positive");
        self.current = segment;
        self.segment_count = self.segment_count.saturating_add(1);
    }

    /// Total number of segments started so far, including the initial
    /// segment passed to [`ClockCorrelation::new`].
    pub fn segment_count(&self) -> usize {
        self.segment_count
    }

    /// Identifier of the segment that currently answers queries.
    pub fn current_segment_id(&self) -> u64 {
        self.current.id
    }

    /// The segment that currently answers queries.
    ///
    /// Provided so callers can log the active segment's rate and offset
    /// components with every judgement in debug/telemetry builds
    /// ([PROPOSED] gameplay-engine.md §3.2 rule 5).
    pub fn current_segment(&self) -> &CorrelationSegment {
        &self.current
    }

    /// The current segment viewed as a platform linear map. All query
    /// math delegates to `nagoya_client_platform::LinearClockMap`, which
    /// uses i128 intermediates and the platform `round_ratio_half_away`
    /// helper.
    fn current_linear_map(&self) -> LinearClockMap {
        LinearClockMap::new(
            self.current.anchor_monotonic_ns,
            self.current.anchor_beatmap_ns,
            self.current.rate_ppm,
            self.current.offset_ns,
        )
    }
}

impl ClockMap for ClockCorrelation {
    /// Beatmap time for a monotonic timestamp, computed from the latest
    /// segment only (extrapolating backwards before its anchor).
    fn to_beatmap_ns(&self, monotonic_ns: MonotonicNanos) -> BeatmapNanos {
        self.current_linear_map().to_beatmap_ns(monotonic_ns)
    }

    /// Monotonic time for a beatmap position, computed from the latest
    /// segment only.
    fn to_monotonic_ns(&self, beatmap_ns: BeatmapNanos) -> MonotonicNanos {
        self.current_linear_map().to_monotonic_ns(beatmap_ns)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const M: i64 = 1_000_000_000; // 1 s in ns, convenient anchor scale

    fn seg(
        id: u64,
        anchor_m: i64,
        anchor_b: i64,
        rate_ppm: i32,
        offset_ns: i64,
    ) -> CorrelationSegment {
        CorrelationSegment {
            id,
            anchor_monotonic_ns: anchor_m,
            anchor_beatmap_ns: anchor_b,
            rate_ppm,
            offset_ns,
        }
    }

    #[test]
    fn anchor_maps_to_anchor_minus_offset() {
        // Derived from the segment formula: at m == anchor_m the scaled
        // delta is 0, so B = anchor_b - offset_ns.
        let c = ClockCorrelation::new(seg(1, M, 2 * M, 1_000_000, 3_000_000));
        assert_eq!(c.to_beatmap_ns(M), 2 * M - 3_000_000);
    }

    #[test]
    fn positive_offset_subtracts_shifting_judgement_earlier() {
        // [PROPOSED] audio-timing.md §3 / gameplay-engine.md §3.2 rule 4:
        // a positive offset is subtracted from the mapped beatmap time.
        let c = ClockCorrelation::new(seg(1, 0, 0, 1_000_000, 5_000_000));
        assert_eq!(c.to_beatmap_ns(100_000_000), 95_000_000);
        // A negative offset adds.
        let c = ClockCorrelation::new(seg(1, 0, 0, 1_000_000, -5_000_000));
        assert_eq!(c.to_beatmap_ns(100_000_000), 105_000_000);
        // Inverse direction: to_monotonic_ns adds the offset back.
        let c = ClockCorrelation::new(seg(1, 0, 0, 1_000_000, 5_000_000));
        assert_eq!(c.to_monotonic_ns(95_000_000), 100_000_000);
    }

    #[test]
    fn double_time_rate_mapping_is_exact() {
        // DT 1.5x: 1 s of real time advances the beatmap exactly 1.5 s.
        let c = ClockCorrelation::new(seg(1, 0, 0, 1_500_000, 0));
        assert_eq!(c.to_beatmap_ns(M), 1_500_000_000);
        assert_eq!(c.to_beatmap_ns(2 * M), 3_000_000_000);
        // Half-away-from-zero rounding on fractional nanoseconds:
        // 1 ns * 1.5 = 1.5 -> 2; 3 ns * 1.5 = 4.5 -> 5; -1 ns -> -2.
        assert_eq!(c.to_beatmap_ns(1), 2);
        assert_eq!(c.to_beatmap_ns(3), 5);
        assert_eq!(c.to_beatmap_ns(-1), -2);
    }

    #[test]
    fn half_time_rate_mapping_is_exact() {
        // HT 0.75x: 1 s of real time advances the beatmap exactly 0.75 s.
        let c = ClockCorrelation::new(seg(1, 0, 0, 750_000, 0));
        assert_eq!(c.to_beatmap_ns(M), 750_000_000);
        // 1 ns * 0.75 = 0.75 -> 1; 2 ns * 0.75 = 1.5 -> 2; -1 ns -> -1.
        assert_eq!(c.to_beatmap_ns(1), 1);
        assert_eq!(c.to_beatmap_ns(2), 2);
        assert_eq!(c.to_beatmap_ns(-1), -1);
    }

    #[test]
    fn inverse_direction_roundtrips_within_one_ns() {
        let c = ClockCorrelation::new(seg(1, M, 2 * M, 1_500_000, 3_000));
        for m in [0i64, M, M + 123_456_789, -50_000, 10 * M] {
            let b = c.to_beatmap_ns(m);
            let back = c.to_monotonic_ns(b);
            assert!((back - m).abs() <= 1, "m={m} b={b} back={back}");
        }
    }

    #[test]
    fn seek_starts_new_segment_and_latest_segment_answers_all_queries() {
        // Segment 1: identity anchored at (0, 0).
        let mut c = ClockCorrelation::new(seg(1, 0, 0, 1_000_000, 0));
        assert_eq!(c.to_beatmap_ns(M), M);

        // Seek: at monotonic 10 s the beatmap jumps to 5 s.
        c.start_segment(seg(2, 10 * M, 5 * M, 1_000_000, 0));
        assert_eq!(c.segment_count(), 2);
        assert_eq!(c.current_segment_id(), 2);

        // At and after the new anchor the new segment applies.
        assert_eq!(c.to_beatmap_ns(10 * M), 5 * M);
        assert_eq!(c.to_beatmap_ns(11 * M), 6 * M);

        // Before the new anchor the LATEST segment still answers (linear
        // extrapolation), never the old segment and never a smoothed
        // blend: 5 s + (0 - 10 s) * 1.0 = -5 s, where the old segment
        // would have answered 0.
        assert_eq!(c.to_beatmap_ns(0), -5 * M);
        assert_eq!(c.to_beatmap_ns(9 * M), 4 * M);
    }

    #[test]
    fn rate_change_starts_new_segment() {
        let mut c = ClockCorrelation::new(seg(1, 0, 0, 1_000_000, 0));
        assert_eq!(c.to_beatmap_ns(M), M);

        // Rate change to DT at monotonic 2 s, beatmap position 2 s.
        c.start_segment(seg(2, 2 * M, 2 * M, 1_500_000, 0));
        assert_eq!(c.current_segment_id(), 2);
        // After the anchor, deltas scale by 1.5.
        assert_eq!(c.to_beatmap_ns(3 * M), 2 * M + 1_500_000_000);
        // Before the anchor, the DT segment extrapolates backwards:
        // 2 s + (1 s - 2 s) * 1.5 = 0.5 s (old segment would say 1 s).
        assert_eq!(c.to_beatmap_ns(M), 500_000_000);
    }

    #[test]
    fn pause_resume_freezes_beatmap_position_via_new_segment() {
        // Playing at 1.0x from (0, 0); pause at monotonic 10 s (beatmap
        // 10 s). During pause M continues but B stays fixed
        // (gameplay-engine.md §3.2 rule 6). Resume at monotonic 20 s with
        // the frozen beatmap position as the new anchor.
        let mut c = ClockCorrelation::new(seg(1, 0, 0, 1_000_000, 0));
        assert_eq!(c.to_beatmap_ns(10 * M), 10 * M);

        c.start_segment(seg(2, 20 * M, 10 * M, 1_000_000, 0));
        // At resume the beatmap continues from the frozen 10 s, not from
        // the 20 s the monotonic clock would imply.
        assert_eq!(c.to_beatmap_ns(20 * M), 10 * M);
        assert_eq!(c.to_beatmap_ns(21 * M), 11 * M);
        assert_eq!(c.segment_count(), 2);
    }

    #[test]
    fn segment_count_and_ids_track_started_segments() {
        let mut c = ClockCorrelation::new(seg(7, 0, 0, 1_000_000, 0));
        assert_eq!(c.segment_count(), 1);
        assert_eq!(c.current_segment_id(), 7);
        for id in 8..12 {
            c.start_segment(seg(id, 0, 0, 1_000_000, 0));
        }
        assert_eq!(c.segment_count(), 5);
        assert_eq!(c.current_segment_id(), 11);
        assert_eq!(c.current_segment().id, 11);
    }

    #[test]
    fn queries_are_pure_functions_of_the_current_segment() {
        let c = ClockCorrelation::new(seg(1, 7, 11, 999_983, 13));
        let a = c.to_beatmap_ns(1_234_567_890);
        let b = c.to_beatmap_ns(1_234_567_890);
        assert_eq!(a, b);
        let a = c.to_monotonic_ns(1_234_567_890);
        let b = c.to_monotonic_ns(1_234_567_890);
        assert_eq!(a, b);
    }

    #[test]
    #[should_panic(expected = "rate_ppm must be positive")]
    fn zero_rate_segment_is_rejected() {
        let _ = ClockCorrelation::new(seg(1, 0, 0, 0, 0));
    }

    #[test]
    #[should_panic(expected = "rate_ppm must be positive")]
    fn negative_rate_segment_is_rejected_on_start() {
        let mut c = ClockCorrelation::new(seg(1, 0, 0, 1_000_000, 0));
        c.start_segment(seg(2, 0, 0, -1, 0));
    }
}
