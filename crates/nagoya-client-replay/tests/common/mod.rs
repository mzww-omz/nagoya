//! Shared helpers for the `nagoya-client-replay` integration tests.
//!
//! All expected values in these tests are hand-derived from the spec
//! formulas (gameplay-engine.md §3.3/§5/§6, the binding contract's native
//! simulation semantics, and the NGRP format documentation in
//! `nagoya-client-replay::codec`); nothing is captured from the
//! implementation under test (AGENTS.md §6, tests/README.md golden-fixture
//! policy).

use std::sync::Arc;

use nagoya_client_beatmap::{
    Beatmap, DifficultySection, GeneralSection, HitObject, MetadataSection,
};
use nagoya_client_gameplay::{
    compile_osu, JudgementProfile, PlayableBeatmap, Session, SessionControl, SessionSummary,
};
use nagoya_client_input::{buttons, InputEvent, InputKind, LogicalPosition};
use nagoya_client_platform::{ClockMap, LinearClockMap};
use nagoya_client_replay::NativeReplay;

/// Standard OD used by most tests (native windows: 50/100/150 ms).
pub const OD: f64 = 5.0;
/// Standard circle radius passed to `compile_osu`.
pub const RADIUS_PX: f64 = 64.0;
/// Standard test circle center in osu! pixels.
pub const CENTER_PX: (i32, i32) = (256, 192);
/// Standard session generation used by the recorded traces.
pub const GENERATION: u64 = 7;
/// Engine version string written into test recordings.
pub const ENGINE_VERSION: &str = "nagoya-client-replay-tests/1.0";
/// One second in nanoseconds.
pub const SECOND: i64 = 1_000_000_000;
/// Final-advance step used by the recorder (1 ms).
const RECORD_STEP_NS: i64 = 1_000_000;

/// Builds a mode-0 (osu!) beatmap with the given circles `(x_px, y_px, time_ns)`.
pub fn beatmap(od: f64, circles: &[(i32, i32, i64)]) -> Beatmap {
    Beatmap {
        format_version: 14,
        general: GeneralSection {
            audio_filename: String::new(),
            lead_in_ms: 0,
            countdown: 0,
            sample_set: "Normal".to_string(),
            stack_leniency: 0.0,
            mode: 0,
            letterbox: false,
            widescreen: false,
        },
        metadata: MetadataSection {
            title: String::new(),
            artist: String::new(),
            creator: String::new(),
            version: String::new(),
            source: String::new(),
            tags: String::new(),
            beatmap_id: -1,
            beatmapset_id: -1,
        },
        difficulty: DifficultySection {
            hp: 5.0,
            cs: 4.0,
            od,
            ar: 5.0,
            slider_multiplier: 1.4,
            slider_tick_rate: 1.0,
        },
        timing_points: Vec::new(),
        hit_objects: circles
            .iter()
            .map(|&(x, y, time_ns)| HitObject::Circle {
                x,
                y,
                time_ns,
                new_combo: false,
                combo_skip: 0,
            })
            .collect(),
        colours: Vec::new(),
    }
}

/// Compiles a standard test beatmap (radius 64 px).
pub fn compile(od: f64, circles: &[(i32, i32, i64)], profile: JudgementProfile) -> PlayableBeatmap {
    compile_osu(&beatmap(od, circles), profile, RADIUS_PX).expect("compile failed")
}

/// Identity clock map (monotonic ns == beatmap ns).
pub fn identity_clock() -> Arc<dyn ClockMap> {
    Arc::new(LinearClockMap::identity())
}

/// Linear clock map anchored at 0 with the given rate (1_500_000 = DT).
pub fn rate_clock(rate_ppm: i32) -> Arc<dyn ClockMap> {
    Arc::new(LinearClockMap::new(0, 0, rate_ppm, 0))
}

/// Center of the standard test circle in fixed-point 1/256-px units.
pub fn center() -> LogicalPosition {
    LogicalPosition::from_units(CENTER_PX.0 * 256, CENTER_PX.1 * 256)
}

/// A synthetic primary-button press at `timestamp_ns` (monotonic domain).
pub fn press(
    seq: u64,
    generation: u64,
    timestamp_ns: i64,
    position: LogicalPosition,
) -> InputEvent {
    InputEvent::synthetic(
        seq,
        generation,
        InputKind::Press,
        timestamp_ns,
        Some(position),
        buttons::PRIMARY,
    )
}

/// A synthetic button release.
pub fn release(seq: u64, generation: u64, timestamp_ns: i64) -> InputEvent {
    InputEvent::synthetic(seq, generation, InputKind::Release, timestamp_ns, None, 0)
}

/// A synthetic cursor move.
pub fn cursor_move(
    seq: u64,
    generation: u64,
    timestamp_ns: i64,
    position: LogicalPosition,
) -> InputEvent {
    InputEvent::synthetic(
        seq,
        generation,
        InputKind::CursorMove,
        timestamp_ns,
        Some(position),
        0,
    )
}

/// Records a trace into a [`NativeReplay`] using the gameplay crate's public
/// API, with a fine-grained advance partition (an advance per recorded item
/// plus 1 ms final steps) that deliberately differs from
/// [`NativeReplay::playback`]'s partition, so matching canonical hashes
/// demonstrate partition invariance (gameplay-engine.md §8.4).
///
/// `end_ns` is the final advance target on the beatmap timeline; it must be
/// past the last judgement time for a `Passed` outcome.
pub fn record(
    playable: &PlayableBeatmap,
    clock: Arc<dyn ClockMap>,
    generation: u64,
    inputs: Vec<InputEvent>,
    controls: Vec<(i64, SessionControl)>,
    end_ns: i64,
) -> NativeReplay {
    let times: Vec<i64> = inputs
        .iter()
        .map(|ev| clock.to_beatmap_ns(ev.timestamp_ns))
        .collect();
    assert!(
        times.windows(2).all(|w| w[0] <= w[1]),
        "recorded inputs must be non-decreasing in mapped beatmap time"
    );
    assert!(
        controls.windows(2).all(|w| w[0].0 <= w[1].0),
        "recorded controls must be non-decreasing in beatmap time"
    );
    // Merged item order: by beatmap time, inputs before controls at equal
    // times, stable within each list (both lists are non-decreasing).
    let mut items: Vec<(i64, bool, usize)> = Vec::with_capacity(inputs.len() + controls.len());
    for (i, &t) in times.iter().enumerate() {
        items.push((t, false, i));
    }
    for (i, &(t, _)) in controls.iter().enumerate() {
        items.push((t, true, i));
    }
    items.sort_by_key(|&(t, is_control, _)| (t, is_control));

    let mut session = Session::new(playable.clone(), clock, generation, 4096);
    for &(t, is_control, i) in &items {
        if is_control {
            session.advance_to(t);
            session
                .control(controls[i].1)
                .expect("recorded control must be accepted");
        } else {
            session
                .submit_input(&inputs[i])
                .expect("recorded input must be accepted");
            session.advance_to(t);
        }
    }
    // Fine-grained final partition: 1 ms steps up to end_ns.
    let mut t = 0;
    while t < end_ns {
        session.advance_to(t);
        t += RECORD_STEP_NS;
    }
    session.advance_to(end_ns);

    let summary = session
        .summary()
        .expect("recorded session must reach a terminal state");
    NativeReplay {
        ruleset: playable.ruleset,
        profile: playable.profile,
        playable_hash: playable.hash,
        engine_version: ENGINE_VERSION.to_string(),
        generation,
        inputs,
        controls,
        expected_canonical_hash: summary.canonical_hash,
        summary,
    }
}

/// Drives the same trace through a fresh session with a fixed-step advance
/// partition (all inputs submitted upfront, controls at their recorded
/// times, then `step_ns` advances up to `end_ns`), returning the summary.
/// Used to demonstrate determinism across `advance_to` partitions.
pub fn drive_stepped(
    playable: &PlayableBeatmap,
    clock: Arc<dyn ClockMap>,
    generation: u64,
    inputs: &[InputEvent],
    controls: &[(i64, SessionControl)],
    end_ns: i64,
    step_ns: i64,
) -> SessionSummary {
    let mut session = Session::new(playable.clone(), clock, generation, 4096);
    for ev in inputs {
        session.submit_input(ev).expect("input must be accepted");
    }
    for &(t, c) in controls {
        session.advance_to(t);
        session.control(c).expect("control must be accepted");
    }
    let mut t = 0;
    while t < end_ns {
        session.advance_to(t);
        t += step_ns;
    }
    session.advance_to(end_ns);
    session.summary().expect("driven session must be terminal")
}
