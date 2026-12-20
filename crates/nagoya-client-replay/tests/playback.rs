//! Playback/verify integration tests: recording → encode → decode → playback
//! → verify, determinism across advance partitions, and tamper detection.
//!
//! Every expected summary value below is hand-derived from the binding
//! native simulation semantics (gameplay-engine.md §5/§6 and the client
//! contract): OD 5 native windows are 50/100/150 ms; score is
//! Great=300/Ok=100/Meh=50/Miss=0 plus bonus `base*(combo/10)/4` (combo
//! taken after the increment; all traces here stay below combo 10, so no
//! bonus); accuracy weights are 1000/333/167/0 per-mille with integer
//! division; each judgement emits a Judgement + Hitsound event, a miss with
//! non-zero combo adds a ComboBreak, and a terminal outcome adds one Outcome
//! event. Nothing is captured from the implementation under test.

mod common;

use std::sync::Arc;

use common::*;
use nagoya_client_gameplay::{JudgementProfile, PlayableBeatmap, SessionControl, SessionState};
use nagoya_client_platform::ClockMap;
use nagoya_client_replay::NativeReplay;
use nagoya_domain::Ruleset;

/// The standard five-circle trace: press errors 0 ms (Great), +50 ms (Great,
/// boundary inclusive), +80 ms (Ok), +120 ms (Meh), and one unpressed circle
/// (auto-miss at expiry 5.15 s).
fn main_circles() -> [(i32, i32, i64); 5] {
    [
        (CENTER_PX.0, CENTER_PX.1, SECOND),
        (CENTER_PX.0, CENTER_PX.1, 2 * SECOND),
        (CENTER_PX.0, CENTER_PX.1, 3 * SECOND),
        (CENTER_PX.0, CENTER_PX.1, 4 * SECOND),
        (CENTER_PX.0, CENTER_PX.1, 5 * SECOND),
    ]
}

fn main_replay() -> (PlayableBeatmap, Arc<dyn ClockMap>, NativeReplay) {
    let playable = compile(OD, &main_circles(), JudgementProfile::Native);
    let clock = identity_clock();
    let inputs = vec![
        cursor_move(0, GENERATION, SECOND / 2, center()),
        press(1, GENERATION, SECOND, center()),
        release(2, GENERATION, SECOND + SECOND / 10),
        press(3, GENERATION, 2 * SECOND + SECOND / 20, center()),
        press(4, GENERATION, 3 * SECOND + 80 * SECOND / 1000, center()),
        press(5, GENERATION, 4 * SECOND + 120 * SECOND / 1000, center()),
    ];
    let replay = record(
        &playable,
        clock.clone(),
        GENERATION,
        inputs,
        Vec::new(),
        6 * SECOND,
    );
    (playable, clock, replay)
}

/// Three-circle trace with a Pause at 1.5 s and a Resume issued at 2.5 s
/// (which takes effect at the frozen logical time 1.5 s): c0 Great @1 s,
/// c1 auto-miss @2.15 s after the resume, c2 Great @3 s, Passed @3 s.
fn pause_replay() -> (PlayableBeatmap, Arc<dyn ClockMap>, NativeReplay) {
    let playable = compile(
        OD,
        &[
            (CENTER_PX.0, CENTER_PX.1, SECOND),
            (CENTER_PX.0, CENTER_PX.1, 2 * SECOND),
            (CENTER_PX.0, CENTER_PX.1, 3 * SECOND),
        ],
        JudgementProfile::Native,
    );
    let clock = identity_clock();
    let inputs = vec![
        press(0, GENERATION, SECOND, center()),
        press(1, GENERATION, 3 * SECOND, center()),
    ];
    let controls = vec![
        (SECOND + SECOND / 2, SessionControl::Pause),
        (2 * SECOND + SECOND / 2, SessionControl::Resume),
    ];
    let replay = record(
        &playable,
        clock.clone(),
        GENERATION,
        inputs,
        controls,
        4 * SECOND,
    );
    (playable, clock, replay)
}

/// Two-circle trace ended by a Quit at 1.5 s: c0 Great @1 s, c1 never
/// judged (playback must not force judgement results).
fn quit_replay() -> (PlayableBeatmap, Arc<dyn ClockMap>, NativeReplay) {
    let playable = compile(
        OD,
        &[
            (CENTER_PX.0, CENTER_PX.1, SECOND),
            (CENTER_PX.0, CENTER_PX.1, 2 * SECOND),
        ],
        JudgementProfile::Native,
    );
    let clock = identity_clock();
    let inputs = vec![press(0, GENERATION, SECOND, center())];
    let controls = vec![(SECOND + SECOND / 2, SessionControl::Quit)];
    let replay = record(
        &playable,
        clock.clone(),
        GENERATION,
        inputs,
        controls,
        3 * SECOND,
    );
    (playable, clock, replay)
}

#[test]
fn recorded_summary_matches_hand_derived_values() {
    let (_, _, replay) = main_replay();
    // Hand-derived: counts [great, ok, meh, miss] = [2, 1, 1, 1];
    // max_combo 4 (reset by the final miss); score 300+300+100+50+0 = 750
    // (no combo bonus below combo 10); accuracy (1000+1000+333+167+0)/5 =
    // 500 pm; events: 5 judgements × (Judgement+Hitsound) + 1 ComboBreak
    // (combo 4 at the miss) + 1 Outcome = 12; outcome Passed.
    assert_eq!(replay.summary.outcome, SessionState::Passed);
    assert_eq!(replay.summary.counts, [2, 1, 1, 1]);
    assert_eq!(replay.summary.max_combo, 4);
    assert_eq!(replay.summary.score, 750);
    assert_eq!(replay.summary.accuracy_pm, 500);
    assert_eq!(replay.summary.event_count, 12);
    assert_eq!(replay.summary.generation, GENERATION);
    assert_eq!(
        replay.expected_canonical_hash,
        replay.summary.canonical_hash
    );
    assert_eq!(replay.ruleset, Ruleset::Osu);
    assert_eq!(replay.profile, JudgementProfile::Native);
    assert_eq!(replay.engine_version, ENGINE_VERSION);
    assert_eq!(replay.generation, GENERATION);
    assert_eq!(replay.inputs.len(), 6);
    assert!(replay.controls.is_empty());
}

#[test]
fn encode_decode_roundtrip_preserves_the_recording() {
    let (_, _, replay) = main_replay();
    let bytes = replay.encode();
    let decoded = NativeReplay::decode(&bytes).expect("recording must decode");
    assert_eq!(decoded, replay);
    // Encoding is deterministic: re-encoding yields identical bytes.
    assert_eq!(decoded.encode(), bytes);
}

#[test]
fn playback_reproduces_the_identical_hash_and_summary() {
    let (playable, clock, replay) = main_replay();
    let summary = replay.playback(playable.clone(), clock.clone());
    assert_eq!(summary, replay.summary);
    assert_eq!(summary.canonical_hash, replay.expected_canonical_hash);
}

#[test]
fn verify_accepts_the_recording() {
    let (playable, clock, replay) = main_replay();
    assert!(replay.verify(playable.clone(), clock.clone()));
    // The decoded form verifies identically.
    let decoded = NativeReplay::decode(&replay.encode()).expect("decode");
    assert!(decoded.verify(playable, clock));
}

#[test]
fn verify_rejects_a_tampered_input_timestamp() {
    let (playable, clock, replay) = main_replay();

    // Subtle tamper: +1 ns on the first press. The judgement stays Great
    // (same counts) but error_ns is part of the canonical hash.
    let mut subtle = replay.clone();
    subtle.inputs[1].timestamp_ns += 1;
    assert!(!subtle.verify(playable.clone(), clock.clone()));
    let summary = subtle.playback(playable.clone(), clock.clone());
    assert_eq!(summary.counts, replay.summary.counts);
    assert_ne!(summary.canonical_hash, replay.expected_canonical_hash);

    // Coarse tamper: +200 ms on the second press moves it outside the meh
    // window (150 ms); that circle auto-misses and the counts change.
    // Hand-derived tampered counts: c0 Great, c1 Miss, c2 Ok, c3 Meh,
    // c4 Miss → [1, 1, 1, 2].
    let mut coarse = replay.clone();
    coarse.inputs[3].timestamp_ns += 200 * SECOND / 1000;
    assert!(!coarse.verify(playable.clone(), clock.clone()));
    let summary = coarse.playback(playable.clone(), clock.clone());
    assert_eq!(summary.counts, [1, 1, 1, 2]);
    assert_ne!(summary.canonical_hash, replay.expected_canonical_hash);
}

#[test]
fn verify_rejects_wrong_playable_and_stale_generation_inputs() {
    let (playable, clock, replay) = main_replay();

    // A different compiled beatmap (different OD → different windows and
    // playable hash) must not verify.
    let other = compile(8.0, &main_circles(), JudgementProfile::Native);
    assert!(!replay.verify(other, clock.clone()));

    // Inputs tagged with a different session generation are rejected by the
    // fresh session and skipped, so the hash diverges.
    let mut stale = replay.clone();
    stale.inputs[1].session_generation = GENERATION + 1;
    assert!(!stale.verify(playable.clone(), clock.clone()));
}

#[test]
fn playback_is_deterministic_across_runs_and_advance_partitions() {
    let (playable, clock, replay) = main_replay();
    // Two playbacks of the same recording are identical.
    let a = replay.playback(playable.clone(), clock.clone());
    let b = replay.playback(playable.clone(), clock.clone());
    assert_eq!(a, b);
    // A third partition — fixed 8 ms advance steps instead of playback's
    // single final jump (and different from the recorder's per-item
    // advances + 1 ms steps) — reproduces the same summary and hash
    // (gameplay-engine.md §8.4 frame-rate independence).
    let stepped = drive_stepped(
        &playable,
        clock.clone(),
        GENERATION,
        &replay.inputs,
        &replay.controls,
        6 * SECOND,
        8 * SECOND / 1000,
    );
    assert_eq!(stepped, replay.summary);
    assert_eq!(stepped.canonical_hash, replay.expected_canonical_hash);
}

#[test]
fn pause_resume_trace_roundtrips_and_verifies() {
    let (playable, clock, replay) = pause_replay();
    // Hand-derived: c0 Great @1 s (combo 1); Pause @1.5 s; Resume takes
    // effect at the frozen logical time 1.5 s; c1 auto-misses @2.15 s
    // (expiry 2 s + 150 ms; combo break since combo was 1); c2 Great @3 s
    // (combo 1); Passed @3 s once time advances past it.
    // counts [2, 0, 0, 1]; max_combo 1; score 300+0+300 = 600; accuracy
    // (1000+0+1000)/3 = 666 pm; events: J,H (c0) + Control(Pause) +
    // Control(Resume) + J,H,ComboBreak (c1) + J,H (c2) + Outcome = 10.
    assert_eq!(replay.summary.outcome, SessionState::Passed);
    assert_eq!(replay.summary.counts, [2, 0, 0, 1]);
    assert_eq!(replay.summary.max_combo, 1);
    assert_eq!(replay.summary.score, 600);
    assert_eq!(replay.summary.accuracy_pm, 666);
    assert_eq!(replay.summary.event_count, 10);

    let decoded = NativeReplay::decode(&replay.encode()).expect("decode");
    assert_eq!(decoded, replay);
    let summary = replay.playback(playable.clone(), clock.clone());
    assert_eq!(summary, replay.summary);
    assert!(replay.verify(playable.clone(), clock.clone()));

    // Determinism across partitions holds for control traces too.
    let stepped = drive_stepped(
        &playable,
        clock.clone(),
        GENERATION,
        &replay.inputs,
        &replay.controls,
        4 * SECOND,
        8 * SECOND / 1000,
    );
    assert_eq!(stepped, replay.summary);
}

#[test]
fn quit_trace_terminates_without_forcing_judgements() {
    let (playable, clock, replay) = quit_replay();
    // Hand-derived: c0 Great @1 s (J, H); Quit @1.5 s (Control + Outcome);
    // c1 is NEVER judged — playback feeds inputs through the normal path and
    // never forces results, and the terminal session stops simulating.
    // counts [1, 0, 0, 0]; max_combo 1; score 300; accuracy 1000/1 = 1000 pm;
    // events: J, H, Control, Outcome = 4; outcome Quit.
    assert_eq!(replay.summary.outcome, SessionState::Quit);
    assert_eq!(replay.summary.counts, [1, 0, 0, 0]);
    assert_eq!(replay.summary.max_combo, 1);
    assert_eq!(replay.summary.score, 300);
    assert_eq!(replay.summary.accuracy_pm, 1000);
    assert_eq!(replay.summary.event_count, 4);

    assert_eq!(
        NativeReplay::decode(&replay.encode()).expect("decode"),
        replay
    );
    let summary = replay.playback(playable.clone(), clock.clone());
    assert_eq!(summary, replay.summary);
    assert!(replay.verify(playable, clock));
}

#[test]
fn playback_maps_monotonic_timestamps_through_the_clock() {
    // DT 1.5×: monotonic 2 s → beatmap 3 s and monotonic 4 s → beatmap 6 s
    // (exact: 2e9 × 1.5 = 3e9). The replay stores monotonic timestamps; the
    // clock map applied at playback places them on the beatmap timeline.
    let playable = compile(
        OD,
        &[
            (CENTER_PX.0, CENTER_PX.1, 3 * SECOND),
            (CENTER_PX.0, CENTER_PX.1, 6 * SECOND),
        ],
        JudgementProfile::Native,
    );
    let clock = rate_clock(1_500_000);
    let inputs = vec![
        press(0, GENERATION, 2 * SECOND, center()),
        press(1, GENERATION, 4 * SECOND, center()),
    ];
    let replay = record(
        &playable,
        clock.clone(),
        GENERATION,
        inputs,
        Vec::new(),
        7 * SECOND,
    );
    // Hand-derived: two Greats (error 0), combo 2, score 600, accuracy
    // 1000 pm, events 2×(J,H) + Outcome = 5, Passed @6 s.
    assert_eq!(replay.summary.outcome, SessionState::Passed);
    assert_eq!(replay.summary.counts, [2, 0, 0, 0]);
    assert_eq!(replay.summary.max_combo, 2);
    assert_eq!(replay.summary.score, 600);
    assert_eq!(replay.summary.accuracy_pm, 1000);
    assert_eq!(replay.summary.event_count, 5);

    let summary = replay.playback(playable.clone(), clock.clone());
    assert_eq!(summary, replay.summary);
    assert!(replay.verify(playable.clone(), clock.clone()));

    // The same recording against a different clock map maps the timestamps
    // elsewhere and must not verify.
    assert!(!replay.verify(playable, identity_clock()));
}
