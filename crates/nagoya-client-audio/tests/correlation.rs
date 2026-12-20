//! Integration tests for the public correlation API, exercised through
//! the `nagoya_client_platform::ClockMap` trait exactly as downstream
//! crates (e.g. the gameplay session) will use it.
//!
//! All expected values are derived by hand from the segment formula in
//! `docs/research/client/gameplay-engine.md` §3.1 and the offset rule in
//! §3.2 rule 4 — never captured from the implementation under test.

use nagoya_client_audio::{ClockCorrelation, CorrelationSegment};
use nagoya_client_platform::ClockMap;

const SECOND: i64 = 1_000_000_000;

fn segment(
    id: u64,
    anchor_monotonic_ns: i64,
    anchor_beatmap_ns: i64,
    rate_ppm: i32,
    offset_ns: i64,
) -> CorrelationSegment {
    CorrelationSegment {
        id,
        anchor_monotonic_ns,
        anchor_beatmap_ns,
        rate_ppm,
        offset_ns,
    }
}

#[test]
fn correlation_works_through_the_clock_map_trait_object() {
    // Downstream crates hold the correlation as a dyn ClockMap.
    let correlation = ClockCorrelation::new(segment(1, 0, 0, 1_000_000, 0));
    let map: &dyn ClockMap = &correlation;
    assert_eq!(map.to_beatmap_ns(5 * SECOND), 5 * SECOND);
    assert_eq!(map.to_monotonic_ns(5 * SECOND), 5 * SECOND);
}

#[test]
fn dt_and_ht_rate_mapping_is_exact_through_the_public_api() {
    // [OBSERVED-REF] pinned ppy/osu: DT speed change 1.5, HT 0.75.
    // 2 s of real time at DT advances the beatmap exactly 3 s; at HT
    // exactly 1.5 s. Integer ppm rates make this exact.
    let dt = ClockCorrelation::new(segment(1, 0, 0, 1_500_000, 0));
    assert_eq!(dt.to_beatmap_ns(2 * SECOND), 3 * SECOND);
    let ht = ClockCorrelation::new(segment(1, 0, 0, 750_000, 0));
    assert_eq!(ht.to_beatmap_ns(2 * SECOND), 1_500_000_000);

    // Inverse: 3 s of beatmap time at DT occupies exactly 2 s real.
    assert_eq!(dt.to_monotonic_ns(3 * SECOND), 2 * SECOND);
    assert_eq!(ht.to_monotonic_ns(1_500_000_000), 2 * SECOND);
}

#[test]
fn positive_offset_subtracts_from_mapped_beatmap_time() {
    // [PROPOSED] gameplay-engine.md §3.2 rule 4 / audio-timing.md §3:
    // positive offset shifts judgement earlier (subtracted).
    let c = ClockCorrelation::new(segment(1, 0, 0, 1_000_000, 25 * SECOND));
    assert_eq!(c.to_beatmap_ns(100 * SECOND), 75 * SECOND);
    // The inverse map adds the offset back.
    assert_eq!(c.to_monotonic_ns(75 * SECOND), 100 * SECOND);
}

#[test]
fn seek_pause_and_rate_change_each_start_a_new_segment() {
    let mut c = ClockCorrelation::new(segment(1, 0, 0, 1_000_000, 0));
    assert_eq!(c.segment_count(), 1);
    assert_eq!(c.current_segment_id(), 1);

    // Seek: beatmap jumps from 10 s to 30 s at monotonic 10 s.
    c.start_segment(segment(2, 10 * SECOND, 30 * SECOND, 1_000_000, 0));
    assert_eq!(c.segment_count(), 2);
    assert_eq!(c.current_segment_id(), 2);
    assert_eq!(c.to_beatmap_ns(10 * SECOND), 30 * SECOND);

    // Pause/resume: frozen at beatmap 35 s (monotonic 15 s), resumed at
    // monotonic 60 s. B stays fixed during pause (§3.2 rule 6).
    c.start_segment(segment(3, 60 * SECOND, 35 * SECOND, 1_000_000, 0));
    assert_eq!(c.to_beatmap_ns(60 * SECOND), 35 * SECOND);
    assert_eq!(c.to_beatmap_ns(61 * SECOND), 36 * SECOND);

    // Rate change to DT at monotonic 70 s, beatmap 46 s.
    c.start_segment(segment(4, 70 * SECOND, 46 * SECOND, 1_500_000, 0));
    assert_eq!(c.segment_count(), 4);
    assert_eq!(c.current_segment_id(), 4);
    assert_eq!(c.to_beatmap_ns(72 * SECOND), 46 * SECOND + 3 * SECOND);
}

#[test]
fn latest_segment_answers_queries_before_its_anchor_without_smoothing() {
    let mut c = ClockCorrelation::new(segment(1, 0, 0, 1_000_000, 0));
    // Discontinuity: new segment anchored at (10 s, 100 s).
    c.start_segment(segment(2, 10 * SECOND, 100 * SECOND, 1_000_000, 0));

    // A query before the new anchor is answered by extrapolating the
    // LATEST segment: 100 s + (5 s - 10 s) * 1.0 = 95 s. The old segment
    // would have answered 5 s; a smoothed map would answer something in
    // between. Neither is allowed (§3.2 rule 3).
    assert_eq!(c.to_beatmap_ns(5 * SECOND), 95 * SECOND);
    // And after the anchor the new segment applies directly.
    assert_eq!(c.to_beatmap_ns(12 * SECOND), 102 * SECOND);
}

#[test]
fn correlation_is_deterministic_across_repeated_queries() {
    let c = ClockCorrelation::new(segment(1, 7 * SECOND, 11 * SECOND, 999_983, 13));
    let first: Vec<i64> = (0..1000).map(|i| c.to_beatmap_ns(i * 1_000_003)).collect();
    let second: Vec<i64> = (0..1000).map(|i| c.to_beatmap_ns(i * 1_000_003)).collect();
    assert_eq!(first, second);
}
