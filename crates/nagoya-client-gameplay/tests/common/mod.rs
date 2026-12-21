//! Shared helpers for the `nagoya-client-gameplay` integration tests.
//!
//! All expected values in these tests are hand-derived from the spec
//! formulas (gameplay-engine.md §3.3/§5/§6 and the binding contract's
//! native semantics); nothing is captured from the implementation under
//! test (AGENTS.md §6, tests/README.md golden-fixture policy).
//!
// Reason for the allow: this module is compiled once per integration-test
// target and not every target uses every helper; `dead_code` is a rustc
// lint (not a clippy diagnostic) and the allowance is documented here per
// AGENTS.md §5.
#![allow(dead_code)]

use std::sync::Arc;

use nagoya_client_beatmap::{
    Beatmap, DifficultySection, GeneralSection, HitObject, MetadataSection,
};
use nagoya_client_gameplay::{
    compile_osu, CanonicalEvent, HitResult, JudgementProfile, PlayableBeatmap,
};
use nagoya_client_input::{buttons, InputEvent, InputKind, LogicalPosition};
use nagoya_client_platform::{ClockMap, LinearClockMap};

/// Circle time used by most tests: 10 s on the beatmap timeline.
pub const T: i64 = 10_000_000_000;
/// Standard test circle center in osu! pixels.
pub const CENTER_PX: (i32, i32) = (256, 192);
/// Standard circle radius passed to `compile_osu`.
pub const RADIUS_PX: f64 = 64.0;
/// Boundary-test epsilon: 1000 ns = 0.001 ms (gameplay-verification.md
/// §4.1 uses ε = 0.001 ms for exact synthetic native tests).
pub const EPS: i64 = 1_000;
/// Standard OD used by most tests.
pub const OD: f64 = 5.0;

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

/// Linear clock map anchored at 0 with the given rate (1_500_000 = DT,
/// 750_000 = HT).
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

/// A synthetic focus-lost event.
pub fn focus_lost(seq: u64, generation: u64, timestamp_ns: i64) -> InputEvent {
    InputEvent::synthetic(seq, generation, InputKind::FocusLost, timestamp_ns, None, 0)
}

/// A synthetic focus-gained event.
pub fn focus_gained(seq: u64, generation: u64, timestamp_ns: i64) -> InputEvent {
    InputEvent::synthetic(
        seq,
        generation,
        InputKind::FocusGained,
        timestamp_ns,
        None,
        0,
    )
}

/// All `Judgement` events in order.
pub fn judgements(events: &[CanonicalEvent]) -> Vec<CanonicalEvent> {
    events
        .iter()
        .filter(|e| matches!(e, CanonicalEvent::Judgement { .. }))
        .cloned()
        .collect()
}

/// All `Hitsound` events in order.
pub fn hitsounds(events: &[CanonicalEvent]) -> Vec<CanonicalEvent> {
    events
        .iter()
        .filter(|e| matches!(e, CanonicalEvent::Hitsound { .. }))
        .cloned()
        .collect()
}

/// All `ComboBreak` events in order.
pub fn combo_breaks(events: &[CanonicalEvent]) -> Vec<CanonicalEvent> {
    events
        .iter()
        .filter(|e| matches!(e, CanonicalEvent::ComboBreak { .. }))
        .cloned()
        .collect()
}

/// All `Outcome` events in order.
pub fn outcomes(events: &[CanonicalEvent]) -> Vec<CanonicalEvent> {
    events
        .iter()
        .filter(|e| matches!(e, CanonicalEvent::Outcome { .. }))
        .cloned()
        .collect()
}

/// `(object_id, result, error_ns, time_ns)` of a `Judgement` event.
pub fn judgement_fields(event: &CanonicalEvent) -> (u32, HitResult, i64, i64) {
    match event {
        CanonicalEvent::Judgement {
            object_id,
            result,
            error_ns,
            time_ns,
            ..
        } => (*object_id, *result, *error_ns, *time_ns),
        other => panic!("expected Judgement event, got {other:?}"),
    }
}
