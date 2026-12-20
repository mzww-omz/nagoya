//! G01-style rate-scaling tests (gameplay-engine.md §13 G01, §3.1/§3.2).
//!
//! DT (rate_ppm 1_500_000) and HT (750_000) are expressed through
//! `LinearClockMap`; the session maps each input's monotonic timestamp to a
//! beatmap time exactly once and judges the beatmap-domain error against the
//! beatmap-domain windows. These tests pin that there is no double rate
//! scaling: the recorded `error_ns` is the beatmap-domain error, and a press
//! whose beatmap-domain error sits exactly on a window boundary is judged by
//! that boundary even though its real-time error is scaled by the rate.
//!
//! All expected values are hand-derived:
//! - `LinearClockMap::to_beatmap_ns(m) = round_half_away(m * rate_ppm /
//!   1_000_000)` (anchors 0, offset 0), exact for the chosen timestamps;
//! - OD 5 native windows: 50 / 100 / 150 ms; OD 5.5 native GREAT: 47 ms
//!   (80 − 6×5.5, exact in f64).

mod common;

use common::*;
use nagoya_client_gameplay::{HitResult, JudgementProfile, Session};

/// Runs one press at monotonic `m` through `clock` against a fresh
/// one-circle session at `T` and returns the single judgement's fields.
fn run_rate_press(
    clock: std::sync::Arc<dyn nagoya_client_platform::ClockMap>,
    od: f64,
    m: i64,
) -> (HitResult, i64) {
    let playable = compile(
        od,
        &[(CENTER_PX.0, CENTER_PX.1, T)],
        JudgementProfile::Native,
    );
    let meh_ns = playable.windows.meh_ns;
    let mut session = Session::new(playable, clock, 1, 8);
    session
        .submit_input(&press(0, 1, m, center()))
        .expect("submit");
    // Advance past both the mapped press time and the expiry.
    let events = session.advance_to(T + meh_ns + 1_000_000_000);
    let js = judgements(&events);
    assert_eq!(js.len(), 1, "expected exactly one judgement");
    let (_, result, error_ns, _) = judgement_fields(&js[0]);
    (result, error_ns)
}

#[test]
fn g01_double_time_maps_real_time_to_scaled_beatmap_error() {
    // DT 1.5×: monotonic 6_700_000_000 ns → beatmap
    // round(6.7e9 × 1_500_000 / 1_000_000) = 10_050_000_000 ns → error
    // +50 ms against the circle at T = 10 s.
    // OD 5 native GREAT window is 50 ms (beatmap domain) → boundary Great.
    // Had the rate been applied twice (window ÷ 1.5 ≈ 33.3 ms), the result
    // would be Ok; asserting Great pins single scaling.
    let (result, error_ns) = run_rate_press(rate_clock(1_500_000), OD, 6_700_000_000);
    assert_eq!(
        result,
        HitResult::Great,
        "boundary inclusive at +50 ms beatmap error"
    );
    assert_eq!(
        error_ns, 50_000_000,
        "recorded error is the beatmap-domain error, not the real-domain 33.33 ms"
    );
}

#[test]
fn g01_half_time_maps_real_time_to_scaled_beatmap_error() {
    // HT 0.75×: monotonic 13_400_000_000 ns → beatmap
    // 13.4e9 × 750_000 / 1_000_000 = 10_050_000_000 ns → error +50 ms.
    // Real-time error is 50 / 0.75 ≈ 66.67 ms; the judgement uses the
    // beatmap-domain 50 ms against the 50 ms GREAT window → Great.
    let (result, error_ns) = run_rate_press(rate_clock(750_000), OD, 13_400_000_000);
    assert_eq!(result, HitResult::Great);
    assert_eq!(error_ns, 50_000_000);
}

#[test]
fn g01_negative_error_through_dt_hits_ok_boundary() {
    // DT: monotonic 6_600_000_000 → beatmap 9_900_000_000 → error −100 ms.
    // OD 5 native OK window is 100 ms → boundary inclusive → Ok.
    let (result, error_ns) = run_rate_press(rate_clock(1_500_000), OD, 6_600_000_000);
    assert_eq!(result, HitResult::Ok);
    assert_eq!(error_ns, -100_000_000);
}

#[test]
fn g01_fractional_od_with_dt() {
    // OD 5.5 native GREAT = 80 − 6×5.5 = 47 ms (exact in f64).
    // DT: monotonic 6_698_000_000 → beatmap 10_047_000_000 → error +47 ms
    // → boundary Great.
    let (result, error_ns) = run_rate_press(rate_clock(1_500_000), 5.5, 6_698_000_000);
    assert_eq!(result, HitResult::Great);
    assert_eq!(error_ns, 47_000_000);
}

#[test]
fn g01_same_real_time_press_scales_beatmap_error_exactly_once() {
    // The same monotonic timestamp maps to different beatmap errors under
    // different rates; the session applies the rate exactly once (inside the
    // clock map) and never again.
    let m = T; // monotonic 10 s
               // Identity: beatmap 10 s → error 0 → Great.
    let (result, error_ns) = run_rate_press(identity_clock(), OD, m);
    assert_eq!((result, error_ns), (HitResult::Great, 0));
    // DT: beatmap 15 s → error +5 s, far outside the 150 ms MEH window → no
    // candidate; the press is a no-op and the circle auto-misses.
    let playable = compile(
        OD,
        &[(CENTER_PX.0, CENTER_PX.1, T)],
        JudgementProfile::Native,
    );
    let meh_ns = playable.windows.meh_ns;
    let mut session = Session::new(playable, rate_clock(1_500_000), 1, 8);
    session
        .submit_input(&press(0, 1, m, center()))
        .expect("submit");
    // Advance past the mapped press time (15 s under DT) and the expiry.
    let events = session.advance_to(20_000_000_000);
    let js = judgements(&events);
    assert_eq!(js.len(), 1, "only the auto-miss may appear");
    let (_, result, error_ns, time_ns) = judgement_fields(&js[0]);
    assert_eq!(result, HitResult::Miss);
    assert_eq!(error_ns, 0);
    assert_eq!(time_ns, T + meh_ns);
}
