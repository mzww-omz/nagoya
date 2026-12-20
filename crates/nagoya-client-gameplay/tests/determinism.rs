//! Partition/frame-rate independence tests (gameplay-verification.md §4.3
//! V-FPS-01; gameplay-engine.md §13 G03/G14; determinism contract §8.4).
//!
//! The same scripted input trace is run with `advance_to` partitioned every
//! 1 ms / 8 ms / 16 ms / 33 ms, as one single jump, and with irregular
//! steps; all runs must produce identical canonical event logs, identical
//! `canonical_hash`es and identical summaries. A replay-style test records a
//! full session script and replays it twice.
//!
//! Expected values are hand-derived (see the trace comment); cross-run
//! equality is the primary assertion.

mod common;

use common::*;
use nagoya_client_gameplay::{
    CanonicalEvent, HitResult, JudgementProfile, Session, SessionControl, SessionSummary,
};
use nagoya_client_input::LogicalPosition;

const END: i64 = 6_000_000_000;

/// Advance targets every `step_ms` milliseconds up to `end` (inclusive).
fn step_targets(step_ms: i64, end: i64) -> Vec<i64> {
    let step = step_ms * 1_000_000;
    let mut targets = Vec::new();
    let mut t = step;
    while t < end {
        targets.push(t);
        t += step;
    }
    targets.push(end);
    targets
}

/// Irregular advance targets (millisecond pattern) up to `end`.
fn irregular_targets(end: i64) -> Vec<i64> {
    let pattern = [1i64, 7, 3, 64, 2, 129, 5, 31, 400, 13];
    let mut targets = Vec::new();
    let mut t = 0i64;
    let mut i = 0usize;
    while t < end {
        t += pattern[i % pattern.len()] * 1_000_000;
        i += 1;
        if t < end {
            targets.push(t);
        }
    }
    targets.push(end);
    targets
}

/// The shared demo trace: six circles, overlapping pair, a hit, an ok, two
/// auto-misses (one after a no-op press outside the radius), 1 ms
/// press+release pairs.
///
/// Circles (file order = id order), OD 5 native (windows 50/100/150 ms):
/// ```text
/// id 0: (256,192) @ 1 s     id 1: (128,96) @ 2 s     id 2: (128,96) @ 2 s
/// id 3: (384,288) @ 3 s     id 4: (64,64)  @ 4 s     id 5: (448,320) @ 5 s
/// ```
/// Hand-derived outcome: c0 Great@1s (err 0), c1 Great@2s (err 0; canonical
/// (time,id) order picks id 1 before id 2), c2 Great@2s+1ms (err +1 ms),
/// c3 Ok@3s+60ms (err +60 ms), c4 Miss@4.15s (expiry), c5 Miss@5.15s
/// (expiry; the press at 5 s at (0,0) is outside the radius → no-op).
/// counts [3,1,0,2], max_combo 4, score 300+300+300+100 = 1000 (no combo
/// reaches 10, so no bonus), accuracy (3000+333)/6 = 555 pm, one ComboBreak
/// (c4, combo was 4), Passed at the last judgement time 5.15 s.
fn trace_circles() -> Vec<(i32, i32, i64)> {
    vec![
        (256, 192, 1_000_000_000),
        (128, 96, 2_000_000_000),
        (128, 96, 2_000_000_000),
        (384, 288, 3_000_000_000),
        (64, 64, 4_000_000_000),
        (448, 320, 5_000_000_000),
    ]
}

fn trace_inputs(generation: u64) -> Vec<nagoya_client_input::InputEvent> {
    let pos = |x: i32, y: i32| LogicalPosition::from_units(x * 256, y * 256);
    vec![
        press(0, generation, 1_000_000_000, pos(256, 192)),
        release(1, generation, 1_001_000_000), // 1 ms press+release (G03)
        press(2, generation, 2_000_000_000, pos(128, 96)),
        press(3, generation, 2_001_000_000, pos(128, 96)), // err +1 ms
        release(4, generation, 2_002_000_000),
        cursor_move(5, generation, 2_500_000_000, pos(384, 288)),
        press(6, generation, 3_060_000_000, pos(384, 288)), // err +60 ms
        press(7, generation, 5_000_000_000, pos(0, 0)),     // outside every radius → no-op
        release(8, generation, 5_001_000_000),
    ]
}

struct RunResult {
    events: Vec<CanonicalEvent>,
    hash: [u8; 32],
    summary: SessionSummary,
}

fn run_trace(targets: &[i64]) -> RunResult {
    let playable = compile(OD, &trace_circles(), JudgementProfile::Native);
    let mut session = Session::new(playable, identity_clock(), 1, 64);
    for event in trace_inputs(1) {
        session.submit_input(&event).expect("submit");
    }
    for &t in targets {
        session.advance_to(t);
    }
    RunResult {
        events: session.take_events(),
        hash: session.canonical_hash(),
        summary: session.summary().expect("session must be terminal"),
    }
}

#[test]
fn g03_one_ms_press_release_detected_at_every_render_schedule() {
    // One circle at 10 s; a press at 10 s and a release 1 ms later. Every
    // render schedule must detect exactly one Great judgement with error 0.
    let circles = [(CENTER_PX.0, CENTER_PX.1, T)];
    let inputs = [press(0, 1, T, center()), release(1, 1, T + 1_000_000)];
    let end = T + 200_000_000;
    let schedules: Vec<Vec<i64>> = vec![
        step_targets(1, end),
        step_targets(8, end),
        step_targets(16, end),
        step_targets(33, end),
        vec![end],
        irregular_targets(end),
    ];
    let mut hashes = Vec::new();
    for targets in &schedules {
        let playable = compile(OD, &circles, JudgementProfile::Native);
        let mut session = Session::new(playable, identity_clock(), 1, 8);
        for event in &inputs {
            session.submit_input(event).expect("submit");
        }
        for &t in targets {
            session.advance_to(t);
        }
        let events = session.take_events();
        let js = judgements(&events);
        assert_eq!(js.len(), 1, "exactly one judgement at every schedule");
        let (object_id, result, error_ns, time_ns) = judgement_fields(&js[0]);
        assert_eq!(
            (object_id, result, error_ns, time_ns),
            (0, HitResult::Great, 0, T)
        );
        hashes.push(session.canonical_hash());
    }
    for hash in &hashes[1..] {
        assert_eq!(
            hash, &hashes[0],
            "identical canonical hash at every schedule"
        );
    }
}

#[test]
fn v_fps_01_partition_invariance_across_six_schedules() {
    let schedules: Vec<Vec<i64>> = vec![
        step_targets(1, END),
        step_targets(8, END),
        step_targets(16, END),
        step_targets(33, END),
        vec![END], // one single jump
        irregular_targets(END),
    ];
    let runs: Vec<RunResult> = schedules.iter().map(|t| run_trace(t)).collect();
    let first = &runs[0];
    for run in &runs[1..] {
        assert_eq!(run.events, first.events, "identical canonical event log");
        assert_eq!(run.hash, first.hash, "identical canonical hash");
        assert_eq!(run.summary, first.summary, "identical summary");
    }
    // Hand-derived expectations (see trace_circles doc comment).
    let summary = &first.summary;
    assert_eq!(
        summary.outcome,
        nagoya_client_gameplay::SessionState::Passed
    );
    assert_eq!(summary.counts, [3, 1, 0, 2]);
    assert_eq!(summary.max_combo, 4);
    assert_eq!(summary.score, 1000);
    assert_eq!(
        summary.accuracy_pm, 555,
        "(3000 + 333) / 6 = 555 (integer division)"
    );
    assert_eq!(summary.event_count, 14);
    assert_eq!(summary.generation, 1);
    assert_eq!(summary.canonical_hash, first.hash);

    let js = judgements(&first.events);
    let fields: Vec<(u32, HitResult, i64, i64)> = js.iter().map(judgement_fields).collect();
    assert_eq!(
        fields,
        [
            (0, HitResult::Great, 0, 1_000_000_000),
            (1, HitResult::Great, 0, 2_000_000_000),
            (2, HitResult::Great, 1_000_000, 2_001_000_000),
            (3, HitResult::Ok, 60_000_000, 3_060_000_000),
            (4, HitResult::Miss, 0, 4_150_000_000),
            (5, HitResult::Miss, 0, 5_150_000_000),
        ]
    );
    // Exactly one ComboBreak (c4 broke a combo of 4; c5 missed at combo 0).
    let breaks = combo_breaks(&first.events);
    assert_eq!(breaks.len(), 1);
    assert!(matches!(
        breaks[0],
        CanonicalEvent::ComboBreak {
            object_id: 4,
            time_ns: 4_150_000_000,
            ..
        }
    ));
    // One hitsound per judgement (binding contract).
    assert_eq!(hitsounds(&first.events).len(), js.len());
}

#[test]
fn v_fps_01_partition_invariance_with_pause_resume() {
    // Three circles at 1 s / 3 s / 5 s, each pressed exactly on time. The
    // script pauses at the shared logical time 2 s (a target present in
    // every partition), holds the pause across some no-op advances, resumes,
    // and continues. All partitions must produce identical logs.
    let circles = [
        (256, 192, 1_000_000_000),
        (128, 96, 3_000_000_000),
        (384, 288, 5_000_000_000),
    ];
    let inputs = [
        press(
            0,
            1,
            1_000_000_000,
            LogicalPosition::from_units(256 * 256, 192 * 256),
        ),
        press(
            1,
            1,
            3_000_000_000,
            LogicalPosition::from_units(128 * 256, 96 * 256),
        ),
        press(
            2,
            1,
            5_000_000_000,
            LogicalPosition::from_units(384 * 256, 288 * 256),
        ),
    ];
    let pause_at = 2_000_000_000i64;
    let schedules: Vec<Vec<i64>> = vec![
        step_targets(1, END),
        step_targets(8, END),
        step_targets(16, END),
        vec![pause_at, END], // single jump through the pause point
        vec![
            1_000_000,
            900_000_000,
            pause_at,
            2_100_000_000,
            3_333_000_000,
            4_000_000_000,
            5_500_000_000,
            END,
        ],
    ];
    let mut results = Vec::new();
    for targets in &schedules {
        let playable = compile(OD, &circles, JudgementProfile::Native);
        let mut session = Session::new(playable, identity_clock(), 1, 8);
        for event in &inputs {
            session.submit_input(event).expect("submit");
        }
        for &t in targets {
            let _emitted = session.advance_to(t);
            if t == pause_at {
                session.control(SessionControl::Pause).expect("pause");
                // Advances while paused are no-ops and emit nothing.
                assert!(session.advance_to(t + 500_000_000).is_empty());
                assert!(session.advance_to(t + 900_000_000).is_empty());
                session.control(SessionControl::Resume).expect("resume");
            }
        }
        results.push((
            session.take_events(),
            session.canonical_hash(),
            session.summary().expect("terminal"),
        ));
    }
    let first = &results[0];
    for run in &results[1..] {
        assert_eq!(&run.0, &first.0, "identical event log across partitions");
        assert_eq!(
            &run.1, &first.1,
            "identical canonical hash across partitions"
        );
        assert_eq!(&run.2, &first.2, "identical summary across partitions");
    }
    // Hand-derived log: three Greats at 1/3/5 s, pause+resume controls at
    // 2 s, Passed at the last judgement time (5 s).
    let events = &first.0;
    let js = judgements(events);
    let fields: Vec<(u32, HitResult, i64, i64)> = js.iter().map(judgement_fields).collect();
    assert_eq!(
        fields,
        [
            (0, HitResult::Great, 0, 1_000_000_000),
            (1, HitResult::Great, 0, 3_000_000_000),
            (2, HitResult::Great, 0, 5_000_000_000),
        ]
    );
    let controls: Vec<&CanonicalEvent> = events
        .iter()
        .filter(|e| matches!(e, CanonicalEvent::Control { .. }))
        .collect();
    assert_eq!(controls.len(), 2);
    assert!(matches!(
        controls[0],
        CanonicalEvent::Control {
            control: SessionControl::Pause,
            time_ns: 2_000_000_000,
            ..
        }
    ));
    assert!(matches!(
        controls[1],
        CanonicalEvent::Control {
            control: SessionControl::Resume,
            time_ns: 2_000_000_000,
            ..
        }
    ));
    assert_eq!(
        first.2.outcome,
        nagoya_client_gameplay::SessionState::Passed
    );
    assert_eq!(first.2.counts, [3, 0, 0, 0]);
    assert_eq!(first.2.score, 900);
}

/// A fixed full-session script used for the replay-style determinism test:
/// submit the shared trace, advance through explicit targets with a pause
/// at the shared logical time 2 s.
fn scripted_play(session: &mut Session, generation: u64) {
    for event in trace_inputs(generation) {
        session.submit_input(&event).expect("submit");
    }
    let targets = [
        1_000_000,
        900_000_000,
        2_000_000_000,
        2_100_000_000,
        3_333_000_000,
        4_000_000_000,
        5_500_000_000,
        END,
    ];
    for &t in &targets {
        session.advance_to(t);
        if t == 2_000_000_000 {
            session.control(SessionControl::Pause).expect("pause");
            session.advance_to(t + 250_000_000); // no-op while paused
            session.control(SessionControl::Resume).expect("resume");
        }
    }
}

#[test]
fn g14_replay_style_record_and_replay_twice_identical() {
    // Record a full session script, then replay it twice through fresh
    // sessions (same playable, clock map and generation): identical
    // canonical hashes, summaries and event logs (gameplay-engine.md §8.4,
    // §13 G14).
    let playable = compile(OD, &trace_circles(), JudgementProfile::Native);
    let mut first = Session::new(playable.clone(), identity_clock(), 7, 64);
    scripted_play(&mut first, 7);
    let mut second = Session::new(playable.clone(), identity_clock(), 7, 64);
    scripted_play(&mut second, 7);
    let mut third = Session::new(playable, identity_clock(), 7, 64);
    scripted_play(&mut third, 7);

    assert_eq!(first.canonical_hash(), second.canonical_hash());
    assert_eq!(second.canonical_hash(), third.canonical_hash());
    assert_eq!(first.summary(), second.summary());
    assert_eq!(second.summary(), third.summary());
    // take_events drains the tail, so collect each log exactly once.
    let events_first = first.take_events();
    let events_second = second.take_events();
    let events_third = third.take_events();
    assert_eq!(events_first, events_second);
    assert_eq!(events_second, events_third);
    // The replayed session is terminal and passed.
    assert_eq!(
        first.summary().expect("terminal").outcome,
        nagoya_client_gameplay::SessionState::Passed
    );
}
