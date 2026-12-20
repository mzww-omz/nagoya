//! Session behaviour tests: G04 (overlapping candidates), G05 (radius
//! boundary), G10 (identical timestamps), G11 (pause/resume), G12 (retry
//! generations), G13 (focus loss), G19 (distinct outcomes), out-of-order
//! input, late presses, and hand-derived score/accuracy/health/combo
//! expectations.
//!
//! All expected values are hand-derived from the binding native semantics
//! (see the crate::session module docs); nothing is captured from the
//! implementation.

mod common;

use common::*;
use nagoya_client_gameplay::{
    CanonicalEvent, CircleVisualState, HitResult, JudgementProfile, Session, SessionControl,
    SessionError, SessionState,
};
use nagoya_client_input::LogicalPosition;

const MEH_OD5: i64 = 150_000_000; // OD 5 native MEH window, hand-derived.

fn one_circle_session(generation: u64) -> Session {
    let playable = compile(
        OD,
        &[(CENTER_PX.0, CENTER_PX.1, T)],
        JudgementProfile::Native,
    );
    Session::new(playable, identity_clock(), generation, 8)
}

// ---------------------------------------------------------------------------
// G04: two overlapping circles with equal start times.
// ---------------------------------------------------------------------------

#[test]
fn g04_overlapping_equal_start_times_canonical_candidate_order() {
    // Two circles at the same time and position; ids follow file order.
    let circles = [(CENTER_PX.0, CENTER_PX.1, T), (CENTER_PX.0, CENTER_PX.1, T)];
    let playable = compile(OD, &circles, JudgementProfile::Native);
    let mut session = Session::new(playable, identity_clock(), 1, 8);
    // Three presses at the same timestamp: the first two judge one circle
    // each in canonical (time_ns, id) order; the third is a no-op.
    for seq in 0..3 {
        session
            .submit_input(&press(seq, 1, T, center()))
            .expect("submit");
    }
    let events = session.advance_to(T + 200_000_000);
    let js = judgements(&events);
    assert_eq!(js.len(), 2, "each circle judged exactly once, no duplicate");
    let fields: Vec<(u32, HitResult, i64, i64)> = js.iter().map(judgement_fields).collect();
    assert_eq!(
        fields,
        [(0, HitResult::Great, 0, T), (1, HitResult::Great, 0, T),],
        "canonical candidate order is (time_ns, id)"
    );
    // Both judged → no auto-miss may appear later.
    let later = session.advance_to(T + 1_000_000_000);
    assert!(judgements(&later).is_empty());
}

// ---------------------------------------------------------------------------
// G05: cursor inside / outside / exactly on the radius (inclusive).
// ---------------------------------------------------------------------------

#[test]
fn g05_radius_boundary_is_inclusive() {
    // Circle center (256,192) px = (65536, 49152) units; radius 64 px =
    // 16384 units; r² = 268_435_456.
    let cx = 65_536;
    let cy = 49_152;
    let r = 16_384;
    let cases: [(&str, LogicalPosition, bool); 6] = [
        ("center", LogicalPosition::from_units(cx, cy), true),
        (
            "inside axis",
            LogicalPosition::from_units(cx + r - 1, cy),
            true,
        ),
        (
            "exactly on radius (x)",
            LogicalPosition::from_units(cx + r, cy),
            true,
        ),
        (
            "exactly on radius (y)",
            LogicalPosition::from_units(cx, cy + r),
            true,
        ),
        (
            "outside by 1 unit",
            LogicalPosition::from_units(cx + r + 1, cy),
            false,
        ),
        // Diagonal: 2×11585² = 268_424_450 <= r² (inside);
        // 2×11586² = 268_470_792 > r² (outside). Hand-computed.
        (
            "diagonal inside",
            LogicalPosition::from_units(cx + 11_585, cy + 11_585),
            true,
        ),
    ];
    for (name, position, expect_hit) in cases {
        let playable = compile(
            OD,
            &[(CENTER_PX.0, CENTER_PX.1, T)],
            JudgementProfile::Native,
        );
        let mut session = Session::new(playable, identity_clock(), 1, 8);
        session
            .submit_input(&press(0, 1, T, position))
            .expect("submit");
        let events = session.advance_to(T + MEH_OD5 + 1_000_000);
        let js = judgements(&events);
        if expect_hit {
            assert_eq!(js.len(), 1, "{name}: expected a hit");
            let (_, result, error_ns, time_ns) = judgement_fields(&js[0]);
            assert_eq!(
                (result, error_ns, time_ns),
                (HitResult::Great, 0, T),
                "{name}"
            );
        } else {
            // No candidate → press is a no-op; the circle auto-misses later.
            assert_eq!(js.len(), 1, "{name}: expected only the auto-miss");
            let (_, result, _, time_ns) = judgement_fields(&js[0]);
            assert_eq!((result, time_ns), (HitResult::Miss, T + MEH_OD5), "{name}");
        }
    }
    // Diagonal outside case (kept separate for the hand-computed comment).
    let playable = compile(
        OD,
        &[(CENTER_PX.0, CENTER_PX.1, T)],
        JudgementProfile::Native,
    );
    let mut session = Session::new(playable, identity_clock(), 1, 8);
    session
        .submit_input(&press(
            0,
            1,
            T,
            LogicalPosition::from_units(cx + 11_586, cy + 11_586),
        ))
        .expect("submit");
    let events = session.advance_to(T + MEH_OD5 + 1_000_000);
    let js = judgements(&events);
    assert_eq!(js.len(), 1);
    assert_eq!(
        judgement_fields(&js[0]).1,
        HitResult::Miss,
        "diagonal outside"
    );
}

// ---------------------------------------------------------------------------
// G10: multiple objects at identical timestamps.
// ---------------------------------------------------------------------------

#[test]
fn g10_identical_timestamps_are_stable_across_runs() {
    let circles = [
        (CENTER_PX.0, CENTER_PX.1, T),
        (CENTER_PX.0, CENTER_PX.1, T),
        (CENTER_PX.0, CENTER_PX.1, T),
    ];
    let run = || {
        let playable = compile(OD, &circles, JudgementProfile::Native);
        let mut session = Session::new(playable, identity_clock(), 1, 8);
        for seq in 0..3 {
            session
                .submit_input(&press(seq, 1, T, center()))
                .expect("submit");
        }
        session.advance_to(T + 200_000_000);
        (session.take_events(), session.canonical_hash())
    };
    let (events_a, hash_a) = run();
    let (events_b, hash_b) = run();
    assert_eq!(events_a, events_b, "repeated runs produce identical logs");
    assert_eq!(hash_a, hash_b, "repeated runs produce identical hashes");
    let fields: Vec<(u32, HitResult, i64, i64)> =
        judgements(&events_a).iter().map(judgement_fields).collect();
    assert_eq!(
        fields,
        [
            (0, HitResult::Great, 0, T),
            (1, HitResult::Great, 0, T),
            (2, HitResult::Great, 0, T),
        ],
        "canonical order (time_ns, id) is stable"
    );

    // Auto-miss order for untouched simultaneous circles is also canonical.
    let run_miss = || {
        let playable = compile(OD, &circles, JudgementProfile::Native);
        let mut session = Session::new(playable, identity_clock(), 1, 8);
        session.advance_to(T + MEH_OD5 + 1);
        (session.take_events(), session.canonical_hash())
    };
    let (miss_a, miss_hash_a) = run_miss();
    let (miss_b, miss_hash_b) = run_miss();
    assert_eq!(miss_a, miss_b);
    assert_eq!(miss_hash_a, miss_hash_b);
    let miss_fields: Vec<(u32, HitResult, i64, i64)> =
        judgements(&miss_a).iter().map(judgement_fields).collect();
    assert_eq!(
        miss_fields,
        [
            (0, HitResult::Miss, 0, T + MEH_OD5),
            (1, HitResult::Miss, 0, T + MEH_OD5),
            (2, HitResult::Miss, 0, T + MEH_OD5),
        ]
    );
}

// ---------------------------------------------------------------------------
// G11: pause immediately before / at / after a boundary; resume with keys
// held.
// ---------------------------------------------------------------------------

#[test]
fn g11_pause_after_boundary_press_judged() {
    // Boundary: GREAT window edge at T − 50 ms (OD 5 native, err −50 ms is
    // exactly on the inclusive boundary → Great).
    let boundary = T - 50_000_000;
    let mut session = one_circle_session(1);
    session
        .submit_input(&press(0, 1, boundary, center()))
        .expect("submit");
    let events = session.advance_to(boundary);
    assert_eq!(
        judgements(&events).len(),
        1,
        "press judged before the pause"
    );

    session.control(SessionControl::Pause).expect("pause");
    assert_eq!(session.state(), SessionState::Paused);
    assert!(
        session.advance_to(T + 1_000_000_000).is_empty(),
        "paused advances emit nothing"
    );
    session.control(SessionControl::Resume).expect("resume");
    let tail = session.advance_to(T + 200_000_000);
    // Completion: all judged and time now past the last judgement time.
    assert!(matches!(
        tail.last(),
        Some(CanonicalEvent::Outcome {
            outcome: SessionState::Passed,
            time_ns,
            ..
        }) if *time_ns == boundary
    ));
    let log = session.take_events();
    // Hand-derived full log.
    assert_eq!(log.len(), 5);
    assert!(matches!(
        log[0],
        CanonicalEvent::Judgement {
            result: HitResult::Great,
            error_ns: -50_000_000,
            time_ns,
            ..
        } if time_ns == boundary
    ));
    assert!(matches!(log[1], CanonicalEvent::Hitsound { time_ns, .. } if time_ns == boundary));
    assert!(matches!(
        log[2],
        CanonicalEvent::Control {
            control: SessionControl::Pause,
            time_ns,
            ..
        } if time_ns == boundary
    ));
    assert!(matches!(
        log[3],
        CanonicalEvent::Control {
            control: SessionControl::Resume,
            time_ns,
            ..
        } if time_ns == boundary
    ));
    assert!(matches!(
        log[4],
        CanonicalEvent::Outcome {
            outcome: SessionState::Passed,
            time_ns,
            ..
        } if time_ns == boundary
    ));
}

#[test]
fn g11_pause_before_boundary_rejects_paused_input_no_synthetic_press() {
    let boundary = T - 50_000_000;
    let pause_at = boundary - 1;
    let mut session = one_circle_session(1);
    session.advance_to(pause_at);
    session.control(SessionControl::Pause).expect("pause");
    // Gameplay input while paused is rejected.
    assert_eq!(
        session.submit_input(&press(0, 1, boundary, center())),
        Err(SessionError::NotPlaying)
    );
    // FocusGained does not auto-resume (and is rejected while paused).
    assert_eq!(
        session.submit_input(&focus_gained(1, 1, boundary)),
        Err(SessionError::NotPlaying)
    );
    assert!(session.advance_to(T).is_empty(), "no paused-time judgement");
    assert_eq!(session.state(), SessionState::Paused);
    session.control(SessionControl::Resume).expect("resume");
    // No synthetic press at resume: the log so far is only the two controls.
    let mut log = session.take_events();
    assert_eq!(log.len(), 2, "only pause/resume controls so far");
    // The untouched circle auto-misses at its expiry after resume.
    let tail = session.advance_to(T + 200_000_000);
    log.extend(tail);
    let js = judgements(&log);
    assert_eq!(js.len(), 1, "exactly one judgement: the auto-miss");
    let (_, result, error_ns, time_ns) = judgement_fields(&js[0]);
    assert_eq!(
        (result, error_ns, time_ns),
        (HitResult::Miss, 0, T + MEH_OD5)
    );
    // No judgement was emitted at the pause or resume time.
    assert!(log.iter().all(|e| match e {
        CanonicalEvent::Judgement { time_ns, .. } => *time_ns == T + MEH_OD5,
        _ => true,
    }));
}

#[test]
fn g11_queued_press_before_pause_is_judged_after_resume_at_its_own_time() {
    let boundary = T - 50_000_000;
    let pause_at = boundary - 1;

    let run = |extra_pause_advances: &[i64]| {
        let mut session = one_circle_session(1);
        session
            .submit_input(&press(0, 1, boundary, center()))
            .expect("submit");
        // Advance to just before the boundary: the press stays queued.
        assert!(session.advance_to(pause_at).is_empty());
        session.control(SessionControl::Pause).expect("pause");
        for &t in extra_pause_advances {
            assert!(
                session.advance_to(t).is_empty(),
                "paused advance is a no-op"
            );
        }
        session.control(SessionControl::Resume).expect("resume");
        session.advance_to(boundary);
        session.advance_to(T + 200_000_000);
        (session.take_events(), session.canonical_hash())
    };

    let (log_a, hash_a) = run(&[]);
    // Same trace with different pause durations (in advance-call terms).
    let (log_b, hash_b) = run(&[pause_at + 1, T, T + 500_000_000]);
    assert_eq!(log_a, log_b, "pause duration must not affect the log");
    assert_eq!(hash_a, hash_b, "pause duration must not affect the hash");

    // Hand-derived log: controls at the pause time, then the judgement at
    // its own logical time (the boundary), then Passed at that time.
    assert_eq!(log_a.len(), 5);
    assert!(matches!(
        log_a[0],
        CanonicalEvent::Control {
            control: SessionControl::Pause,
            time_ns,
            ..
        } if time_ns == pause_at
    ));
    assert!(matches!(
        log_a[1],
        CanonicalEvent::Control {
            control: SessionControl::Resume,
            time_ns,
            ..
        } if time_ns == pause_at
    ));
    let js = judgements(&log_a);
    assert_eq!(js.len(), 1);
    let (_, result, error_ns, time_ns) = judgement_fields(&js[0]);
    assert_eq!(
        (result, error_ns, time_ns),
        (HitResult::Great, -50_000_000, boundary),
        "judged at its own logical time after resume, not at resume time"
    );
}

#[test]
fn g11_resume_with_keys_held_then_fresh_press() {
    let pause_at = T - 50_000_001;
    let mut session = one_circle_session(1);
    session.advance_to(pause_at);
    session.control(SessionControl::Pause).expect("pause");
    // Key pressed while paused (held through the resume) is rejected.
    assert_eq!(
        session.submit_input(&press(0, 1, T - 50_000_000, center())),
        Err(SessionError::NotPlaying)
    );
    session.control(SessionControl::Resume).expect("resume");
    // No synthetic press exists at resume time...
    assert!(session
        .take_events()
        .iter()
        .all(|e| !matches!(e, CanonicalEvent::Judgement { .. })));
    // ...and a fresh press after resume is judged at its own time.
    let fresh = T - 40_000_000;
    session
        .submit_input(&press(1, 1, fresh, center()))
        .expect("submit after resume");
    let events = session.advance_to(fresh);
    let js = judgements(&events);
    assert_eq!(js.len(), 1);
    let (_, result, error_ns, time_ns) = judgement_fields(&js[0]);
    assert_eq!(
        (result, error_ns, time_ns),
        (HitResult::Great, -40_000_000, fresh)
    );
}

// ---------------------------------------------------------------------------
// G12: retry via a new session with generation + 1.
// ---------------------------------------------------------------------------

#[test]
fn g12_retry_new_generation_rejects_stale_input() {
    let playable = compile(
        OD,
        &[(CENTER_PX.0, CENTER_PX.1, T)],
        JudgementProfile::Native,
    );
    let playable_again = compile(
        OD,
        &[(CENTER_PX.0, CENTER_PX.1, T)],
        JudgementProfile::Native,
    );
    assert_eq!(
        playable.hash, playable_again.hash,
        "compilation is deterministic: identical playable hash"
    );

    let mut old = Session::new(playable.clone(), identity_clock(), 1, 8);
    let mut new = Session::new(playable.clone(), identity_clock(), 2, 8);

    // Cross-generation input is rejected in both directions.
    assert_eq!(
        old.submit_input(&press(0, 2, T, center())),
        Err(SessionError::StaleGeneration)
    );
    assert_eq!(
        new.submit_input(&press(0, 1, T, center())),
        Err(SessionError::StaleGeneration)
    );
    // Same-generation input is accepted.
    assert!(old.submit_input(&press(1, 1, T, center())).is_ok());
    assert!(new.submit_input(&press(1, 2, T, center())).is_ok());

    // "Initial hash identical" (gameplay-engine.md §12 acceptance table):
    // the retry reuses the identical immutable playable beatmap, and two
    // fresh sessions with the SAME generation have identical initial
    // canonical hashes. The canonical hash intentionally includes the
    // generation (binding contract), so different generations differ.
    let fresh_gen1_a = Session::new(playable.clone(), identity_clock(), 1, 8);
    let fresh_gen1_b = Session::new(playable.clone(), identity_clock(), 1, 8);
    let fresh_gen2 = Session::new(playable.clone(), identity_clock(), 2, 8);
    assert_eq!(fresh_gen1_a.canonical_hash(), fresh_gen1_b.canonical_hash());
    assert_ne!(fresh_gen1_a.canonical_hash(), fresh_gen2.canonical_hash());
    assert_eq!(fresh_gen1_a.canonical_hash(), {
        // A session that only queued input (no events yet) still hashes the
        // same initial state.
        let mut s = Session::new(playable.clone(), identity_clock(), 1, 8);
        s.submit_input(&press(0, 1, T, center())).expect("submit");
        s.canonical_hash()
    });

    // A Retry control retires the old attempt (documented [PROPOSED]
    // interpretation: Control::Retry event + Quit outcome; the caller starts
    // the new generation).
    old.advance_to(T - 1_000_000_000);
    old.control(SessionControl::Retry).expect("retry");
    assert_eq!(old.state(), SessionState::Quit);
    assert!(old.take_events().iter().any(|e| matches!(
        e,
        CanonicalEvent::Control {
            control: SessionControl::Retry,
            ..
        }
    )));
    assert_eq!(old.summary().expect("terminal").outcome, SessionState::Quit);
    assert_eq!(
        old.submit_input(&press(2, 1, T, center())),
        Err(SessionError::NotPlaying),
        "a retired session accepts no further input"
    );
}

// ---------------------------------------------------------------------------
// G13: focus loss auto-pauses.
// ---------------------------------------------------------------------------

#[test]
fn g13_focus_lost_auto_pauses_and_blocks_queued_input_until_resume() {
    let circles = [
        (CENTER_PX.0, CENTER_PX.1, 1_000_000_000),
        (CENTER_PX.0, CENTER_PX.1, 3_000_000_000),
    ];
    let playable = compile(OD, &circles, JudgementProfile::Native);
    let mut session = Session::new(playable, identity_clock(), 1, 8);
    session
        .submit_input(&press(0, 1, 1_000_000_000, center()))
        .expect("submit");
    session
        .submit_input(&focus_lost(1, 1, 2_000_000_000))
        .expect("submit");
    session
        .submit_input(&press(2, 1, 3_000_000_000, center()))
        .expect("submit");

    let events = session.advance_to(4_000_000_000);
    // The press at 1 s is judged; the focus loss at 2 s auto-pauses and
    // stops the drain, so the 3 s press stays queued.
    assert_eq!(session.state(), SessionState::Paused);
    let js = judgements(&events);
    assert_eq!(js.len(), 1);
    assert_eq!(judgement_fields(&js[0]).0, 0);
    assert!(events.iter().any(|e| matches!(
        e,
        CanonicalEvent::Control {
            control: SessionControl::Pause,
            time_ns: 2_000_000_000,
            ..
        }
    )));
    // Input while paused is rejected.
    assert_eq!(
        session.submit_input(&press(3, 1, 3_500_000_000, center())),
        Err(SessionError::NotPlaying)
    );

    session.control(SessionControl::Resume).expect("resume");
    let tail = session.advance_to(4_000_000_000);
    // The queued 3 s press is now judged at its own logical time.
    let js = judgements(&tail);
    assert_eq!(js.len(), 1);
    let (object_id, result, _, time_ns) = judgement_fields(&js[0]);
    assert_eq!(
        (object_id, result, time_ns),
        (1, HitResult::Great, 3_000_000_000)
    );
}

// ---------------------------------------------------------------------------
// G19: distinct outcomes.
// ---------------------------------------------------------------------------

#[test]
fn g19_pass_fail_quit_invalid_are_distinct() {
    // Pass: one circle, pressed on time.
    let mut passed = one_circle_session(1);
    passed
        .submit_input(&press(0, 1, T, center()))
        .expect("submit");
    passed.advance_to(T + 200_000_000);
    let pass_summary = passed.summary().expect("terminal");
    assert_eq!(pass_summary.outcome, SessionState::Passed);

    // Fail: 30 circles, no input. Health starts at 1000 pm and each miss
    // costs 40 pm, so the 25th miss (1000 − 25×40 = 0) fails the session;
    // the remaining 5 circles are never judged.
    let circles: Vec<(i32, i32, i64)> = (0..30i64)
        .map(|i| (CENTER_PX.0, CENTER_PX.1, T + i * 100_000_000))
        .collect();
    let playable = compile(OD, &circles, JudgementProfile::Native);
    let mut failed = Session::new(playable, identity_clock(), 1, 8);
    failed.advance_to(T + 30 * 100_000_000 + 200_000_000);
    let fail_events = failed.take_events();
    let fail_summary = failed.summary().expect("terminal");
    assert_eq!(fail_summary.outcome, SessionState::Failed);
    assert_eq!(fail_summary.counts, [0, 0, 0, 25]);
    assert_eq!(fail_summary.score, 0);
    assert_eq!(fail_summary.accuracy_pm, 0);
    assert_eq!(
        judgements(&fail_events).len(),
        25,
        "no judgements after failure"
    );
    let fail_outcomes = outcomes(&fail_events);
    assert_eq!(fail_outcomes.len(), 1, "outcome emitted exactly once");
    assert!(matches!(
        fail_outcomes[0],
        CanonicalEvent::Outcome {
            outcome: SessionState::Failed,
            time_ns,
            ..
        } if time_ns == T + 24 * 100_000_000 + MEH_OD5
    ));

    // Quit: control mid-play.
    let mut quit = one_circle_session(1);
    quit.advance_to(T - 1_000_000_000);
    quit.control(SessionControl::Quit).expect("quit");
    let quit_summary = quit.summary().expect("terminal");
    assert_eq!(quit_summary.outcome, SessionState::Quit);

    // Invalid: queue overflow (capacity 2, three inputs, no advance).
    let playable = compile(
        OD,
        &[(CENTER_PX.0, CENTER_PX.1, T)],
        JudgementProfile::Native,
    );
    let mut invalid = Session::new(playable, identity_clock(), 1, 2);
    invalid.advance_to(T - 1_000_000_000);
    assert!(invalid.submit_input(&press(0, 1, T, center())).is_ok());
    assert!(invalid
        .submit_input(&press(1, 1, T + 1_000_000, center()))
        .is_ok());
    assert_eq!(
        invalid.submit_input(&press(2, 1, T + 2_000_000, center())),
        Err(SessionError::QueueOverflow)
    );
    assert_eq!(invalid.state(), SessionState::Invalid);
    let invalid_summary = invalid.summary().expect("terminal");
    assert_eq!(
        invalid_summary.outcome,
        SessionState::Invalid,
        "summary marks the overflow"
    );
    assert!(invalid.take_events().iter().any(|e| matches!(
        e,
        CanonicalEvent::Outcome {
            outcome: SessionState::Invalid,
            ..
        }
    )));

    // All four outcomes are distinct.
    let all = [
        pass_summary.outcome,
        fail_summary.outcome,
        quit_summary.outcome,
        invalid_summary.outcome,
    ];
    for i in 0..all.len() {
        for j in (i + 1)..all.len() {
            assert_ne!(all[i], all[j], "outcomes must be distinct");
        }
    }
}

// ---------------------------------------------------------------------------
// Input ordering and late presses.
// ---------------------------------------------------------------------------

#[test]
fn out_of_order_input_is_rejected() {
    let mut session = one_circle_session(1);
    session
        .submit_input(&press(0, 1, T, center()))
        .expect("submit");
    assert_eq!(
        session.submit_input(&press(1, 1, T - 1, center())),
        Err(SessionError::OutOfOrderInput),
        "earlier beatmap time than a previous input"
    );
    // Equal timestamps are allowed (non-decreasing order).
    assert!(session.submit_input(&press(2, 1, T, center())).is_ok());

    // Input earlier than the current simulation time is also rejected.
    let mut session = one_circle_session(1);
    session.advance_to(T);
    assert_eq!(
        session.submit_input(&press(0, 1, T - 1, center())),
        Err(SessionError::OutOfOrderInput),
        "earlier than the simulation time"
    );
}

#[test]
fn late_press_after_auto_miss_creates_no_second_result() {
    // Two circles so the session is still Playing after the first auto-miss.
    let circles = [
        (CENTER_PX.0, CENTER_PX.1, T),
        (CENTER_PX.0, CENTER_PX.1, T + 1_000_000_000),
    ];
    let playable = compile(OD, &circles, JudgementProfile::Native);
    let mut session = Session::new(playable, identity_clock(), 1, 8);
    let expiry = T + MEH_OD5;
    let events = session.advance_to(expiry + 1);
    assert_eq!(judgements(&events).len(), 1, "auto-miss emitted");
    assert_eq!(session.state(), SessionState::Playing);
    // A press after the expiry is accepted (it is later than the
    // simulation time) but finds no candidate: the circle is already judged.
    session
        .submit_input(&press(0, 1, expiry + 2, center()))
        .expect("submit");
    let tail = session.advance_to(expiry + 3);
    assert!(
        judgements(&tail).is_empty(),
        "no second result for an already-judged circle"
    );
    assert_eq!(judgements(&session.take_events()).len(), 1);
}

// ---------------------------------------------------------------------------
// Hand-derived score / accuracy / health / combo expectations.
// ---------------------------------------------------------------------------

#[test]
fn native_score_combo_bonus_and_accuracy_hand_derived() {
    // 12 circles, each pressed exactly on time → 12 Greats.
    // Score: 12 × 300 base + bonus at combos 10, 11, 12:
    //   bonus = 300 × (combo / 10) / 4 = 300 × 1 / 4 = 75 each → 225.
    //   Total = 3600 + 225 = 3825. max_combo 12, accuracy 1000 pm.
    let circles: Vec<(i32, i32, i64)> = (0..12i64)
        .map(|i| (CENTER_PX.0, CENTER_PX.1, T + i * 100_000_000))
        .collect();
    let playable = compile(OD, &circles, JudgementProfile::Native);
    let mut session = Session::new(playable, identity_clock(), 1, 32);
    for i in 0..12u64 {
        session
            .submit_input(&press(i, 1, T + i as i64 * 100_000_000, center()))
            .expect("submit");
    }
    session.advance_to(T + 2_000_000_000);
    let summary = session.summary().expect("terminal");
    assert_eq!(summary.outcome, SessionState::Passed);
    assert_eq!(summary.counts, [12, 0, 0, 0]);
    assert_eq!(summary.max_combo, 12);
    assert_eq!(summary.score, 3825);
    assert_eq!(summary.accuracy_pm, 1000);
}

#[test]
fn native_mixed_results_hand_derived() {
    // 4 circles at T + i×100 ms. Presses: circle 0 on time (Great),
    // circle 1 at +75 ms (Ok: 50 < 75 <= 100), circle 2 at +120 ms
    // (Meh: 100 < 120 <= 150), circle 3 untouched (auto-miss at expiry).
    // Score = 300 + 100 + 50 + 0 = 450 (combos 1..3 earn no bonus).
    // Accuracy = (1000 + 333 + 167 + 0) / 4 = 1500 / 4 = 375 pm.
    // max_combo = 3; exactly one ComboBreak (the miss broke combo 3).
    let circles: Vec<(i32, i32, i64)> = (0..4i64)
        .map(|i| (CENTER_PX.0, CENTER_PX.1, T + i * 100_000_000))
        .collect();
    let playable = compile(OD, &circles, JudgementProfile::Native);
    let mut session = Session::new(playable, identity_clock(), 1, 8);
    session
        .submit_input(&press(0, 1, T, center()))
        .expect("submit");
    session
        .submit_input(&press(1, 1, T + 175_000_000, center()))
        .expect("submit");
    session
        .submit_input(&press(2, 1, T + 320_000_000, center()))
        .expect("submit");
    session.advance_to(T + 1_000_000_000);
    let events = session.take_events();
    let summary = session.summary().expect("terminal");
    assert_eq!(summary.outcome, SessionState::Passed);
    assert_eq!(summary.counts, [1, 1, 1, 1]);
    assert_eq!(summary.max_combo, 3);
    assert_eq!(summary.score, 450);
    assert_eq!(summary.accuracy_pm, 375);

    let fields: Vec<(u32, HitResult, i64, i64)> =
        judgements(&events).iter().map(judgement_fields).collect();
    assert_eq!(
        fields,
        [
            (0, HitResult::Great, 0, T),
            (1, HitResult::Ok, 75_000_000, T + 175_000_000),
            (2, HitResult::Meh, 120_000_000, T + 320_000_000),
            (3, HitResult::Miss, 0, T + 300_000_000 + MEH_OD5),
        ]
    );
    let breaks = combo_breaks(&events);
    assert_eq!(breaks.len(), 1, "one combo break (combo was 3)");
    assert!(matches!(
        breaks[0],
        CanonicalEvent::ComboBreak {
            object_id: 3,
            time_ns,
            ..
        } if time_ns == T + 300_000_000 + MEH_OD5
    ));
}

#[test]
fn combo_break_only_when_combo_nonzero() {
    // Two untouched circles: both miss at combo 0 → no ComboBreak events.
    let circles = [
        (CENTER_PX.0, CENTER_PX.1, T),
        (CENTER_PX.0, CENTER_PX.1, T + 100_000_000),
    ];
    let playable = compile(OD, &circles, JudgementProfile::Native);
    let mut session = Session::new(playable, identity_clock(), 1, 8);
    session.advance_to(T + 1_000_000_000);
    let events = session.take_events();
    assert_eq!(judgements(&events).len(), 2);
    assert!(combo_breaks(&events).is_empty());
}

// ---------------------------------------------------------------------------
// Snapshot / summary / event-drain surface.
// ---------------------------------------------------------------------------

#[test]
fn render_snapshot_is_presentation_only() {
    let circles = [
        (CENTER_PX.0, CENTER_PX.1, T),
        (CENTER_PX.0, CENTER_PX.1, T + 100_000_000),
    ];
    let playable = compile(OD, &circles, JudgementProfile::Native);
    let mut session = Session::new(playable, identity_clock(), 1, 8);
    session
        .submit_input(&press(0, 1, T, center()))
        .expect("submit");
    session.advance_to(T + 50_000_000);

    let hash_before = session.canonical_hash();
    let snap = session.render_snapshot(T + 50_000_000);
    assert_eq!(session.canonical_hash(), hash_before, "snapshot is pure");
    assert_eq!(snap.time_ns, T + 50_000_000);
    assert_eq!(snap.combo, 1);
    assert_eq!(snap.score, 300);
    assert_eq!(snap.state, SessionState::Playing);
    assert_eq!(snap.circles.len(), 2);
    assert_eq!(snap.circles[0].state, CircleVisualState::Hit);
    assert_eq!(snap.circles[0].approach_progress_pm, 1000);
    assert_eq!(snap.circles[1].state, CircleVisualState::Pending);
    // Hand-derived from the documented placeholder horizon (1.5 s):
    // elapsed = (T+50ms) − (T+100ms − 1500ms) = 1450 ms → 1450×1000/1500 = 966.
    assert_eq!(snap.circles[1].approach_progress_pm, 966);
    // Repeated snapshots are identical.
    assert_eq!(snap, session.render_snapshot(T + 50_000_000));
}

#[test]
fn summary_is_none_until_terminal_and_take_events_drains_the_tail() {
    let mut session = one_circle_session(1);
    assert_eq!(session.state(), SessionState::Ready);
    assert!(session.summary().is_none());
    session.advance_to(T - 1_000_000_000);
    assert_eq!(session.state(), SessionState::Playing);
    assert!(session.summary().is_none(), "not terminal yet");

    session
        .submit_input(&press(0, 1, T, center()))
        .expect("submit");
    let first = session.advance_to(T);
    assert_eq!(first.len(), 2, "judgement + hitsound");
    // take_events returns the same tail, then drains.
    assert_eq!(session.take_events(), first);
    assert!(session.take_events().is_empty());
    let second = session.advance_to(T + 200_000_000);
    assert_eq!(second.len(), 1, "only the Passed outcome");
    assert_eq!(session.take_events(), second);
    assert!(session.take_events().is_empty());
    assert!(session.summary().is_some());
}

#[test]
fn control_state_errors() {
    let mut session = one_circle_session(1);
    // Pause requires Playing.
    assert_eq!(
        session.control(SessionControl::Pause),
        Err(SessionError::InvalidState)
    );
    // Resume requires Paused.
    assert_eq!(
        session.control(SessionControl::Resume),
        Err(SessionError::InvalidState)
    );
    session.advance_to(T - 1_000_000_000);
    session.control(SessionControl::Pause).expect("pause");
    assert_eq!(
        session.control(SessionControl::Pause),
        Err(SessionError::InvalidState),
        "already paused"
    );
    session.control(SessionControl::Resume).expect("resume");
    session.control(SessionControl::Quit).expect("quit");
    assert_eq!(
        session.control(SessionControl::Quit),
        Err(SessionError::InvalidState),
        "terminal session rejects controls"
    );
}
