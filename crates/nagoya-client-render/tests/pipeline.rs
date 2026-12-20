//! Full-pipeline integration test: generated .osu fixture → parse →
//! compile → Session with a scripted input trace → render snapshots at
//! several presentation times → `snapshot_to_commands` with the default
//! skin resolver → RecordingRenderer. The whole pipeline runs twice and
//! must produce byte-identical recorded frames.
//!
//! All expected values below are derived from the binding specs (gameplay
//! native semantics, the render crate's documented mapping formulas, the
//! default skin's SD-only completeness), never captured from the code
//! under test.

use std::sync::Arc;

use nagoya_client_beatmap::{Beatmap, ParseLimits};
use nagoya_client_gameplay::{
    compile_osu, CircleVisualState, JudgementProfile, Session, SessionState,
};
use nagoya_client_input::{buttons, InputEvent, InputKind, LogicalPosition};
use nagoya_client_platform::{ClockMap, LinearClockMap};
use nagoya_client_render::{
    snapshot_to_commands, DrawCommand, RecordingRenderer, Renderer, APPROACH_MAX_SCALE,
    APPROACH_MIN_SCALE, CLEAR_COLOR, HIT_TINT, MISS_TINT,
};
use nagoya_client_skin::config::{Rgba, SkinConfig};
use nagoya_client_skin::default_skin::{DefaultSkin, DEFAULT_SKIN_PROVIDER_NAME};
use nagoya_client_skin::resolver::{ResolutionPolicy, Resolver};

/// A small original circle-only beatmap generated in code (no binary
/// assets): five circles at 500 ms intervals on a horizontal line, OD 5
/// (native windows: great 50 ms, ok 100 ms, meh 150 ms).
const FIXTURE_OSU: &str = "osu file format v14\n\
     \n\
     [General]\n\
     Mode: 0\n\
     \n\
     [Metadata]\n\
     Title:Render Pipeline Fixture\n\
     Artist:nagoya!\n\
     Creator:nagoya!\n\
     Version:pipeline\n\
     \n\
     [Difficulty]\n\
     HPDrainRate:5\n\
     CircleSize:4\n\
     OverallDifficulty:5\n\
     ApproachRate:5\n\
     SliderMultiplier:1.4\n\
     SliderTickRate:1\n\
     \n\
     [HitObjects]\n\
     64,64,1000,1,0\n\
     128,64,1500,1,0\n\
     192,64,2000,1,0\n\
     256,64,2500,1,0\n\
     320,64,3000,1,0\n";

/// Circle x positions in osu! pixels, in file order.
const CIRCLE_X_PX: [i32; 5] = [64, 128, 192, 256, 320];
/// Circle times in beatmap nanoseconds (decimal ms parsed exactly).
const CIRCLE_TIME_NS: [i64; 5] = [
    1_000_000_000,
    1_500_000_000,
    2_000_000_000,
    2_500_000_000,
    3_000_000_000,
];
/// The fixed placeholder approach horizon compiled into gameplay
/// snapshots ([PROPOSED] 1.5 s, gameplay session docs).
const APPROACH_NS: i64 = 1_500_000_000;

/// One scripted run of the whole pipeline. Returns the recorded frames
/// and the session's canonical hash.
fn run_pipeline() -> (Vec<Vec<DrawCommand>>, [u8; 32]) {
    let beatmap = Beatmap::parse(FIXTURE_OSU, &ParseLimits::default()).expect("fixture parses");
    let playable = compile_osu(&beatmap, JudgementProfile::Native, 64.0).expect("fixture compiles");
    assert_eq!(playable.circles.len(), 5);

    let clock: Arc<dyn ClockMap> = Arc::new(LinearClockMap::identity());
    let mut session = Session::new(playable, clock, 0, 64);

    // Scripted input trace (identity clock map: timestamp == beatmap time):
    // Great presses exactly on circles 0, 1 and 3, centered on the circle;
    // circles 2 and 4 are never pressed and auto-miss at time + 150 ms.
    let presses: [(i64, i32); 3] = [
        (CIRCLE_TIME_NS[0], CIRCLE_X_PX[0]),
        (CIRCLE_TIME_NS[1], CIRCLE_X_PX[1]),
        (CIRCLE_TIME_NS[3], CIRCLE_X_PX[3]),
    ];
    for (seq, (time_ns, x_px)) in presses.iter().enumerate() {
        let ev = InputEvent::synthetic(
            seq as u64,
            0,
            InputKind::Press,
            *time_ns,
            Some(LogicalPosition::from_units(x_px * 256, 64 * 256)),
            buttons::PRIMARY,
        );
        session.submit_input(&ev).expect("scripted input accepted");
    }

    let skin = DefaultSkin::generate();
    let resolver = Resolver::new(vec![&skin], ResolutionPolicy::HighResolution);
    // Explicit non-white combo color so the pending/approach tints can
    // never collide with the documented HIT_TINT (white, alpha 128) in the
    // assertions below (the skin crate's default list starts with white).
    let mut config = SkinConfig::default();
    config.combo_colors[0] = Some(Rgba {
        r: 0,
        g: 200,
        b: 255,
        a: 255,
    });
    let mut renderer = RecordingRenderer::new();

    // (advance_to, snapshot presentation time) schedule. Expected command
    // counts per frame are derived in the assertions below.
    let schedule: [(i64, i64); 5] = [
        (500_000_000, 400_000_000),
        (1_200_000_000, 1_100_000_000),
        (1_600_000_000, 1_550_000_000),
        (2_600_000_000, 2_550_000_000),
        (4_000_000_000, 3_900_000_000),
    ];

    for (advance_ns, presentation_ns) in schedule {
        session.advance_to(advance_ns);
        let snapshot = session.render_snapshot(presentation_ns);
        let commands = snapshot_to_commands(&snapshot, &resolver, &config);
        renderer.submit(&commands);
        renderer.present();
    }

    (renderer.frames.clone(), session.canonical_hash())
}

/// Expected approach progress (per-mille) for a pending circle, derived
/// from the gameplay session's documented placeholder formula:
/// `clamp((t - (time_ns - APPROACH_NS)) * 1000 / APPROACH_NS, 0, 1000)`.
fn expected_approach_pm(time_ns: i64, presentation_ns: i64) -> i32 {
    let start = (time_ns - APPROACH_NS) as i128;
    let elapsed = presentation_ns as i128 - start;
    (elapsed * 1000 / APPROACH_NS as i128).clamp(0, 1000) as i32
}

/// Sprites of one recorded frame, in order.
fn sprites(frame: &[DrawCommand]) -> Vec<&DrawCommand> {
    frame
        .iter()
        .filter(|c| matches!(c, DrawCommand::Sprite { .. }))
        .collect()
}

fn sprite_parts(command: &DrawCommand) -> (&str, f64, f64, f64, [u8; 4]) {
    match command {
        DrawCommand::Sprite {
            texture,
            x_px,
            y_px,
            scale,
            tint,
            ..
        } => (texture.candidate.as_str(), *x_px, *y_px, *scale, *tint),
        other => panic!("expected a sprite, got {other:?}"),
    }
}

#[test]
fn full_pipeline_is_deterministic_across_two_runs() {
    let (frames_a, hash_a) = run_pipeline();
    let (frames_b, hash_b) = run_pipeline();
    assert_eq!(hash_a, hash_b, "gameplay canonical hash must be stable");
    assert_eq!(frames_a, frames_b, "recorded frames must be identical");
    assert_eq!(frames_a.len(), 5, "one recorded frame per presentation");
}

#[test]
fn every_frame_starts_with_the_documented_clear() {
    let (frames, _) = run_pipeline();
    for frame in &frames {
        assert!(
            matches!(
                frame.first(),
                Some(DrawCommand::Clear { r, g, b, a })
                    if [*r, *g, *b, *a] == CLEAR_COLOR
            ),
            "frame must start with the documented clear color"
        );
    }
}

#[test]
fn frame_command_counts_match_the_derived_expectations() {
    let (frames, _) = run_pipeline();

    // Frame 0 @ 400 ms: nothing judged yet; all five circles pending with
    // approach progress < 1000 -> approach sprite + body each: 1 + 5*2.
    assert_eq!(frames[0].len(), 1 + 5 * 2);

    // Frame 1 @ 1100 ms: circle 0 hit (advance to 1200 ms drained the
    // press at 1000 ms); circles 1-4 pending, all with progress < 1000:
    // 1 + 1 + 4*2.
    assert_eq!(frames[1].len(), 1 + 1 + 4 * 2);

    // Frame 2 @ 1550 ms: circles 0,1 hit; 2,3,4 pending with progress
    // < 1000 (circle 2: (2000-1500)=500 start, elapsed 1050 -> 700):
    // 1 + 2 + 3*2.
    assert_eq!(frames[2].len(), 1 + 2 + 3 * 2);

    // Frame 3 @ 2550 ms: circles 0,1,3 hit; circle 2 missed (auto-miss at
    // 2150 ms during the advance to 2500 ms); circle 4 pending with
    // progress (2550-1500)*1000/1500 = 700 < 1000 -> approach + body:
    // 1 + 3 + 1 + 2.
    assert_eq!(frames[3].len(), 1 + 3 + 1 + 2);

    // Frame 4 @ 3900 ms: all circles judged (circle 4 auto-missed at
    // 3150 ms); session Passed: 1 + 5 bodies, no approach circles.
    assert_eq!(frames[4].len(), 1 + 5);
}

#[test]
fn visual_states_map_to_distinct_documented_commands() {
    let (frames, _) = run_pipeline();

    // Frame 1: exactly one hit circle -> one HIT_TINT body sprite.
    let hit_tints: Vec<[u8; 4]> = sprites(&frames[1])
        .iter()
        .filter_map(|c| match c {
            DrawCommand::Sprite { tint, .. } if *tint == HIT_TINT => Some(*tint),
            _ => None,
        })
        .collect();
    assert_eq!(hit_tints.len(), 1, "circle 0 is the only judged hit");

    // Frame 3: three HIT_TINT bodies (circles 0,1,3) and one MISS_TINT
    // body (circle 2); the tints are distinct documented commands.
    let tints: Vec<[u8; 4]> = sprites(&frames[3])
        .iter()
        .filter_map(|c| match c {
            DrawCommand::Sprite { tint, .. } => Some(*tint),
            _ => None,
        })
        .collect();
    assert_eq!(
        tints.iter().filter(|t| **t == HIT_TINT).count(),
        3,
        "circles 0, 1, 3 hit: {tints:?}"
    );
    assert_eq!(
        tints.iter().filter(|t| **t == MISS_TINT).count(),
        1,
        "circle 2 missed: {tints:?}"
    );
    assert_ne!(HIT_TINT, MISS_TINT);

    // Frame 4: three hits and two misses, no approach circles remain.
    let tints: Vec<[u8; 4]> = sprites(&frames[4])
        .iter()
        .filter_map(|c| match c {
            DrawCommand::Sprite { tint, .. } => Some(*tint),
            _ => None,
        })
        .collect();
    assert_eq!(tints.iter().filter(|t| **t == HIT_TINT).count(), 3);
    assert_eq!(tints.iter().filter(|t| **t == MISS_TINT).count(), 2);
    assert!(
        sprites(&frames[4])
            .iter()
            .all(|c| sprite_parts(c).0 == "hitcircle.png"),
        "no approach circles once every circle is judged"
    );
}

#[test]
fn default_skin_resolution_and_geometry_match_the_documented_formulas() {
    let (frames, _) = run_pipeline();

    // Frame 0 @ 400 ms, circle 0 (x = 64 px, time 1000 ms):
    // approach progress = (400 - (1000 - 1500)) * 1000 / 1500 = 600 pm.
    assert_eq!(expected_approach_pm(CIRCLE_TIME_NS[0], 400_000_000), 600);
    // Documented approach factor: MAX - (MAX - MIN) * 600/1000 = 4 - 1.8.
    let expected_factor =
        APPROACH_MAX_SCALE - (APPROACH_MAX_SCALE - APPROACH_MIN_SCALE) * 600.0 / 1000.0;
    // Default skin is SD-only: base scale = 64 px / (64 px * 1) = 1.0.
    let expected_scale = 1.0 * expected_factor;

    // Command order per pending circle: approach sprite, then body.
    let first = sprites(&frames[0])[0];
    let (candidate, x_px, y_px, scale, tint) = sprite_parts(first);
    assert_eq!(candidate, "approachcircle.png");
    assert_eq!(x_px, 64.0);
    assert_eq!(y_px, 64.0);
    assert!(
        (scale - expected_scale).abs() <= 1e-12,
        "approach scale {scale} != documented {expected_scale}"
    );
    // Default config has no combo colors -> the skin crate's documented
    // default list; the approach tint carries APPROACH_TINT_ALPHA. (The
    // pipeline uses an explicit combo color (0, 200, 255); only circle
    // index 0 is configured, so every ordinal maps to it.)
    assert_eq!(
        tint,
        [0, 200, 255, nagoya_client_render::APPROACH_TINT_ALPHA]
    );

    let second = sprites(&frames[0])[1];
    let (candidate, x_px, y_px, scale, tint) = sprite_parts(second);
    assert_eq!(candidate, "hitcircle.png");
    assert_eq!((x_px, y_px), (64.0, 64.0));
    assert_eq!(scale, 1.0, "SD body at reference radius draws at scale 1");
    assert_eq!(
        tint,
        [0, 200, 255, 255],
        "pending body: combo color, opaque"
    );

    // Every resolved texture comes from the default skin provider, so the
    // documented package-hash derivation is SHA-256 over the provider
    // label; verify one handle end-to-end.
    match &frames[0][1] {
        DrawCommand::Sprite { texture, .. } => {
            let mut h = nagoya_client_resources::hash::HashEncoder::new();
            h.write_str(DEFAULT_SKIN_PROVIDER_NAME);
            assert_eq!(texture.package_hash, h.finish());
            assert_eq!(texture.scale_denominator, 1, "default skin is SD-only");
        }
        other => panic!("expected a sprite, got {other:?}"),
    }
}

#[test]
fn snapshot_states_at_each_presentation_time_match_gameplay_semantics() {
    // Re-derive the snapshot states independently of the render mapping:
    // circle 0 hit at 1000 ms, circle 1 at 1500 ms, circle 2 auto-missed
    // at 2150 ms, circle 3 hit at 2500 ms, circle 4 auto-missed at
    // 3150 ms; the session passes once advanced past 3150 ms.
    let beatmap = Beatmap::parse(FIXTURE_OSU, &ParseLimits::default()).expect("fixture parses");
    let playable = compile_osu(&beatmap, JudgementProfile::Native, 64.0).expect("compiles");
    let clock: Arc<dyn ClockMap> = Arc::new(LinearClockMap::identity());
    let mut session = Session::new(playable, clock, 0, 64);
    for (seq, (time_ns, x_px)) in [
        (CIRCLE_TIME_NS[0], CIRCLE_X_PX[0]),
        (CIRCLE_TIME_NS[1], CIRCLE_X_PX[1]),
        (CIRCLE_TIME_NS[3], CIRCLE_X_PX[3]),
    ]
    .iter()
    .enumerate()
    {
        let ev = InputEvent::synthetic(
            seq as u64,
            0,
            InputKind::Press,
            *time_ns,
            Some(LogicalPosition::from_units(x_px * 256, 64 * 256)),
            buttons::PRIMARY,
        );
        session.submit_input(&ev).expect("input accepted");
    }

    session.advance_to(1_200_000_000);
    let snap = session.render_snapshot(1_100_000_000);
    assert_eq!(snap.circles[0].state, CircleVisualState::Hit);
    assert_eq!(snap.circles[1].state, CircleVisualState::Pending);
    // Documented placeholder approach formula (gameplay session docs).
    assert_eq!(snap.circles[1].approach_progress_pm, 733);

    session.advance_to(2_600_000_000);
    let snap = session.render_snapshot(2_550_000_000);
    assert_eq!(snap.circles[2].state, CircleVisualState::Missed);
    assert_eq!(snap.circles[3].state, CircleVisualState::Hit);
    assert_eq!(snap.circles[4].state, CircleVisualState::Pending);

    session.advance_to(4_000_000_000);
    let snap = session.render_snapshot(3_900_000_000);
    assert_eq!(snap.circles[4].state, CircleVisualState::Missed);
    assert_eq!(snap.state, SessionState::Passed);
    let summary = session.summary().expect("terminal session has a summary");
    assert_eq!(
        summary.counts,
        [3, 0, 0, 2],
        "three greats, two auto-misses"
    );
}
