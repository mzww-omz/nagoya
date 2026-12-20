//! G00-style judgement-boundary tests (gameplay-engine.md §13 G00,
//! gameplay-verification.md §4.1 V-TIME-01 synthetic boundary matrix).
//!
//! Fixture: one circle at `T = 10 s`, cursor exactly on the circle, presses
//! at signed errors `-w-ε, -w, -w+ε, -ε, 0, +ε, +w-ε, +w, +w+ε` for every
//! window `w` (GREAT/OK/MEH), with `ε = 1000 ns`, for OD 0/5/8/10 and both
//! profiles. Auto-miss after the MEH window is tested separately.
//!
//! Every expected value below is hand-derived from the spec:
//! - windows: gameplay-engine.md §3.3 table (native nominal
//!   `80−6·OD / 140−8·OD / 200−10·OD` ms; lazer-reference `Floor(x)−0.5` ms);
//! - acceptance: `abs(error) <= window`, boundary inclusive (binding
//!   contract; [OBSERVED-REF] lazer `HitWindows.ResultFor` uses `<=`);
//! - a press outside the MEH window has no candidate and is a no-op, so the
//!   circle later auto-misses at its expiry `T + meh`.
//!
//! The expectation table is uniform across all OD/profile combinations
//! because ε = 1000 ns is far smaller than every window (≥ 19.5 ms) and
//! every inter-window gap (≥ 40 ms) in the matrix:
//!
//! ```text
//! offsets:  [-(w+ε),  -w,  -w+ε,  -ε,    0,    +ε,   +w-ε,  +w,   +(w+ε)]
//! expected: [RN,      R,   R,     Great, Great, Great, R,     R,    RN    ]
//! ```
//!
//! where `R` is the window's own result and `RN` the next looser result
//! (GREAT→OK, OK→MEH, MEH→none: outside MEH there is no candidate).

mod common;

use common::*;
use nagoya_client_gameplay::{CanonicalEvent, HitResult, JudgementProfile, Session, SessionState};
use nagoya_client_input::buttons;

/// Hand-derived windows (ns) per OD: `(od, great, ok, meh)`.
/// Native: gameplay-engine.md §3.3 nominal table.
const NATIVE_WINDOWS: [(f64, i64, i64, i64); 4] = [
    (0.0, 80_000_000, 140_000_000, 200_000_000),
    (5.0, 50_000_000, 100_000_000, 150_000_000),
    (8.0, 32_000_000, 76_000_000, 120_000_000),
    (10.0, 20_000_000, 60_000_000, 100_000_000),
];
/// Hand-derived LazerReference windows (ns): `Floor(x) − 0.5` ms.
const LAZER_WINDOWS: [(f64, i64, i64, i64); 4] = [
    (0.0, 79_500_000, 139_500_000, 199_500_000),
    (5.0, 49_500_000, 99_500_000, 149_500_000),
    (8.0, 31_500_000, 75_500_000, 119_500_000),
    (10.0, 19_500_000, 59_500_000, 99_500_000),
];

/// Runs one press at `T + offset_ns` against a fresh one-circle session and
/// returns the full canonical event log (advanced past the expiry so any
/// auto-miss is included).
fn run_press(profile: JudgementProfile, od: f64, offset_ns: i64) -> Vec<CanonicalEvent> {
    let playable = compile(od, &[(CENTER_PX.0, CENTER_PX.1, T)], profile);
    let meh_ns = playable.windows.meh_ns;
    let mut session = Session::new(playable, identity_clock(), 1, 8);
    session
        .submit_input(&press(0, 1, T + offset_ns, center()))
        .expect("submit should be accepted");
    // Advance 1 ms past the expiry deadline so an unjudged circle auto-misses.
    session.advance_to(T + meh_ns + 1_000_000);
    session.take_events()
}

fn check_case(
    profile: JudgementProfile,
    od: f64,
    window_name: &str,
    offset_ns: i64,
    expected: Option<HitResult>,
    meh_ns: i64,
) {
    let events = run_press(profile, od, offset_ns);
    let js = judgements(&events);
    // Exactly one hitsound per judgement (binding contract).
    assert_eq!(
        hitsounds(&events).len(),
        js.len(),
        "profile={profile:?} od={od} window={window_name} offset={offset_ns}: hitsound count"
    );
    match expected {
        Some(result) => {
            assert_eq!(
                js.len(),
                1,
                "profile={profile:?} od={od} window={window_name} offset={offset_ns}: expected exactly one judgement"
            );
            let (object_id, actual, error_ns, time_ns) = judgement_fields(&js[0]);
            assert_eq!(object_id, 0);
            assert_eq!(
                actual, result,
                "profile={profile:?} od={od} window={window_name} offset={offset_ns}"
            );
            assert_eq!(
                error_ns, offset_ns,
                "signed error must equal the press offset"
            );
            assert_eq!(
                time_ns,
                T + offset_ns,
                "hit judgements carry the press time"
            );
            // The press position and buttons are recorded.
            match &js[0] {
                CanonicalEvent::Judgement {
                    position, buttons, ..
                } => {
                    assert_eq!(*position, center());
                    assert_eq!(*buttons, buttons::PRIMARY);
                }
                _ => unreachable!(),
            }
        }
        None => {
            // No candidate: the press is a no-op and the circle auto-misses
            // at its expiry deadline with the documented conventions.
            assert_eq!(
                js.len(),
                1,
                "profile={profile:?} od={od} window={window_name} offset={offset_ns}: expected only the auto-miss"
            );
            let (object_id, actual, error_ns, time_ns) = judgement_fields(&js[0]);
            assert_eq!(object_id, 0);
            assert_eq!(actual, HitResult::Miss);
            assert_eq!(error_ns, 0, "auto-miss carries error_ns = 0");
            assert_eq!(time_ns, T + meh_ns, "auto-miss carries the expiry deadline");
        }
    }
}

#[test]
fn g00_boundary_matrix_native_and_lazer() {
    for (profile, table) in [
        (JudgementProfile::Native, &NATIVE_WINDOWS[..]),
        (JudgementProfile::LazerReference, &LAZER_WINDOWS[..]),
    ] {
        for &(od, great, ok, meh) in table {
            let windows = [great, ok, meh];
            let results = [HitResult::Great, HitResult::Ok, HitResult::Meh];
            // Next-looser result per window; MEH has none (outside → no-op).
            let next_looser = [Some(HitResult::Ok), Some(HitResult::Meh), None];
            for w in 0..3 {
                let window = windows[w];
                let r = results[w];
                let rn = next_looser[w];
                let name = ["great", "ok", "meh"][w];
                let offsets = [
                    -(window + EPS),
                    -window,
                    -window + EPS,
                    -EPS,
                    0,
                    EPS,
                    window - EPS,
                    window,
                    window + EPS,
                ];
                let expected = [
                    rn,
                    Some(r),
                    Some(r),
                    Some(HitResult::Great),
                    Some(HitResult::Great),
                    Some(HitResult::Great),
                    Some(r),
                    Some(r),
                    rn,
                ];
                for (offset, exp) in offsets.iter().zip(expected.iter()) {
                    check_case(profile, od, name, *offset, *exp, meh);
                }
            }
        }
    }
}

#[test]
fn g00_auto_miss_boundary_is_strictly_after_meh_window() {
    // OD 5 native: meh = 150 ms (hand-derived). The auto-miss condition is
    // `time_ns + meh_ns < t` (strict): at exactly the expiry the circle is
    // still hittable, one nanosecond later it misses.
    let playable = compile(
        OD,
        &[(CENTER_PX.0, CENTER_PX.1, T)],
        JudgementProfile::Native,
    );
    let meh_ns = playable.windows.meh_ns;
    assert_eq!(meh_ns, 150_000_000);
    let expiry = T + meh_ns;

    let mut session = Session::new(playable, identity_clock(), 1, 8);
    assert!(
        session.advance_to(expiry - 1).is_empty(),
        "before expiry: no events"
    );
    assert!(
        session.advance_to(expiry).is_empty(),
        "exactly at expiry: still hittable, no miss"
    );
    let events = session.advance_to(expiry + 1);
    // Hand-derived log: Miss judgement at the expiry, its hitsound, then the
    // Passed outcome (all judged, time now past the last judgement time).
    assert_eq!(events.len(), 3);
    let (object_id, result, error_ns, time_ns) = judgement_fields(&events[0]);
    assert_eq!(
        (object_id, result, error_ns, time_ns),
        (0, HitResult::Miss, 0, expiry)
    );
    assert!(matches!(
        events[1],
        CanonicalEvent::Hitsound { time_ns, .. } if time_ns == expiry
    ));
    assert!(matches!(
        events[2],
        CanonicalEvent::Outcome {
            outcome: SessionState::Passed,
            time_ns,
            ..
        } if time_ns == expiry
    ));
}

#[test]
fn g00_press_at_exactly_expiry_is_still_accepted() {
    // Counterpart of the strict auto-miss: a press at exactly
    // `time_ns + meh_ns` has `abs(error) == meh_ns <= meh_ns` (boundary
    // inclusive) and must be judged Meh, not missed.
    let playable = compile(
        OD,
        &[(CENTER_PX.0, CENTER_PX.1, T)],
        JudgementProfile::Native,
    );
    let meh_ns = playable.windows.meh_ns;
    let expiry = T + meh_ns;

    let mut session = Session::new(playable, identity_clock(), 1, 8);
    session
        .submit_input(&press(0, 1, expiry, center()))
        .expect("submit");
    let events = session.advance_to(expiry);
    let js = judgements(&events);
    assert_eq!(js.len(), 1);
    let (_, result, error_ns, time_ns) = judgement_fields(&js[0]);
    assert_eq!(
        result,
        HitResult::Meh,
        "boundary inclusive at the MEH window"
    );
    assert_eq!(error_ns, meh_ns);
    assert_eq!(time_ns, expiry);
    // No auto-miss and no second result may follow: the circle is judged.
    let later = session.advance_to(expiry + 1_000_000);
    assert!(
        judgements(&later).is_empty(),
        "a judged circle must never produce a second result"
    );
}

#[test]
fn g00_lazer_reference_discriminator_od5_great_at_49_75ms() {
    // gameplay-verification.md §4.1 discriminating reference case: OD 5
    // GREAT at signed error +49.75 ms is outside pinned lazer's 49.5 ms
    // window but inside the native 50 ms window. (Synthetic discriminator,
    // not an observed stable result.)
    let offset = 49_750_000i64;

    let native_events = run_press(JudgementProfile::Native, 5.0, offset);
    let native_js = judgements(&native_events);
    assert_eq!(native_js.len(), 1);
    assert_eq!(judgement_fields(&native_js[0]).1, HitResult::Great);

    let lazer_events = run_press(JudgementProfile::LazerReference, 5.0, offset);
    let lazer_js = judgements(&lazer_events);
    assert_eq!(lazer_js.len(), 1);
    assert_eq!(judgement_fields(&lazer_js[0]).1, HitResult::Ok);
}
