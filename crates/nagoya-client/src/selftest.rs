//! Headless deterministic self-test for the nagoya! client foundation.
//!
//! [PROPOSED] milestone verification vehicle (gameplay-verification.md
//! §4.3/§4.7 V-FPS-01/V-REP-01 style procedures, executed headless
//! because this environment has no GPU/audio/display). The self-test:
//!
//! 1. generates ORIGINAL test content in code — the synthesized default
//!    skin and a synthetic 16-circle .osu beatmap (no third-party
//!    assets, AGENTS.md §12);
//! 2. plays a scripted input trace (15 pressed circles with known
//!    signed errors, 1 deliberately missed circle) through the
//!    deterministic Session at four render schedules (8/16/33 ms steps
//!    and one single jump) and asserts identical canonical hashes and
//!    summaries — partition/frame-rate invariance;
//! 3. records a native NGRP replay, round-trips it through
//!    encode/decode, plays it back twice, verifies it, and confirms
//!    tampering is detected;
//! 4. switches skins through the generation-based SkinManager and
//!    asserts old-package handle isolation, plus default-skin
//!    completeness over the required registry elements;
//! 5. runs the headless render pipeline (snapshot → skin-mapped draw
//!    commands → RecordingRenderer) twice and asserts byte-identical
//!    frames;
//! 6. prints timing diagnostics (per-judgement signed errors, counts,
//!    score, accuracy, hashes).
//!
//! Expected values are derived from the fixture design (documented
//! next to each check), not captured from the implementation.
//! Exit code 0 iff every check passes.

use std::sync::Arc;

use nagoya_client_beatmap::{Beatmap, ParseLimits};
use nagoya_client_gameplay::{
    compile_osu, CanonicalEvent, HitResult, JudgementProfile, PlayableBeatmap, Session,
    SessionState, SessionSummary,
};
use nagoya_client_input::{buttons, InputEvent, InputKind, LogicalPosition};
use nagoya_client_platform::{ClockMap, LinearClockMap, ManualClock, MonotonicClock};
use nagoya_client_render::{DrawCommand, FramePacer, RecordingRenderer, Renderer, SnapshotMapper};
use nagoya_client_replay::NativeReplay;
use nagoya_client_skin::config::SkinConfig;
use nagoya_client_skin::default_skin::DefaultSkin;
use nagoya_client_skin::fixtures;
use nagoya_client_skin::manager::SkinManager;
use nagoya_client_skin::registry::{iter_assets, AssetId, Category};
use nagoya_client_skin::resolver::{LookupStatus, ResolutionPolicy, Resolver, SkinProvider};
use nagoya_domain::Ruleset;

/// Number of circles in the original synthetic beatmap.
const CIRCLE_COUNT: usize = 16;
/// First circle time (ms on the beatmap timeline).
const FIRST_MS: i64 = 2_000;
/// Spacing between circles (ms).
const SPACING_MS: i64 = 500;
/// Circle index that is deliberately never pressed (exercises auto-miss,
/// combo break and health drain).
const SKIPPED: usize = 7;
/// Circle radius passed to `compile_osu` (px). Callers choose the radius
/// explicitly so tests stay independent (ADR-0015 contract).
const RADIUS_PX: f64 = 64.0;
/// Session generation used by the scripted run.
const GENERATION: u64 = 1;
/// Advance past this beatmap time (ms) to complete the session.
const END_MS: i64 = FIRST_MS + (CIRCLE_COUNT as i64 - 1) * SPACING_MS + 1_000;

/// Original circle positions (osu! pixels, 512×384 playfield): eight
/// points on a 100 px ring around the playfield center, repeated.
const POSITIONS: [(i32, i32); 8] = [
    (256, 92),
    (326, 122),
    (356, 192),
    (326, 262),
    (256, 292),
    (186, 262),
    (156, 192),
    (186, 122),
];

/// Circle i's time in ns.
fn circle_time_ns(i: usize) -> i64 {
    (FIRST_MS + i as i64 * SPACING_MS) * 1_000_000
}

/// Scripted signed press error for circle i (ms): pattern −6/−3/0/+3/+6,
/// all well inside the OD 5 GREAT half-window (50 ms), so every pressed
/// circle must judge GREAT. Derived from the fixture design.
fn press_error_ms(i: usize) -> i64 {
    (i as i64 % 5 - 2) * 3
}

/// Builds the original synthetic .osu text (v14, mode 0, OD 5).
fn original_beatmap_text() -> String {
    let mut text = String::from(
        "osu file format v14\n\
         \n\
         [General]\n\
         AudioFilename: original-selftest.wav\n\
         Mode: 0\n\
         \n\
         [Metadata]\n\
         Title:Original Selftest Sequence\n\
         Artist:nagoya! fixtures\n\
         Creator:nagoya! selftest\n\
         Version:Foundation\n\
         \n\
         [Difficulty]\n\
         HPDrainRate:5\n\
         CircleSize:4\n\
         OverallDifficulty:5\n\
         ApproachRate:5\n\
         SliderMultiplier:1.4\n\
         SliderTickRate:1\n\
         \n\
         [TimingPoints]\n\
         0,500,4,2,0,100,1,0\n\
         \n\
         [HitObjects]\n",
    );
    for i in 0..CIRCLE_COUNT {
        let (x, y) = POSITIONS[i % POSITIONS.len()];
        let time_ms = FIRST_MS + i as i64 * SPACING_MS;
        text.push_str(&format!("{x},{y},{time_ms},1,0\n"));
    }
    text
}

/// The scripted input trace: press+release per circle except
/// [`SKIPPED`], cursor exactly on each circle center, PRIMARY button.
/// Timestamps are monotonic-domain ns; the identity clock map makes
/// them equal to beatmap ns.
fn scripted_inputs() -> Vec<InputEvent> {
    let mut inputs = Vec::new();
    let mut seq = 0u64;
    for i in 0..CIRCLE_COUNT {
        if i == SKIPPED {
            continue;
        }
        let (x, y) = POSITIONS[i % POSITIONS.len()];
        let pos = LogicalPosition::from_px(x as f64, y as f64);
        let press_ns = circle_time_ns(i) + press_error_ms(i) * 1_000_000;
        inputs.push(InputEvent::synthetic(
            seq,
            GENERATION,
            InputKind::Press,
            press_ns,
            Some(pos),
            buttons::PRIMARY,
        ));
        seq += 1;
        inputs.push(InputEvent::synthetic(
            seq,
            GENERATION,
            InputKind::Release,
            press_ns + 40_000_000,
            Some(pos),
            0,
        ));
        seq += 1;
    }
    inputs
}

/// One scripted run at a given render schedule.
struct RunOutcome {
    hash: [u8; 32],
    summary: SessionSummary,
    judgements: Vec<(u32, HitResult, i64)>,
    frames: Vec<Vec<DrawCommand>>,
}

#[allow(clippy::too_many_arguments)]
fn run_schedule(
    playable: &PlayableBeatmap,
    clock: &Arc<dyn ClockMap>,
    inputs: &[InputEvent],
    step_ms: Option<i64>,
    capture_times_ns: &[i64],
    resolver: &Resolver<'_>,
    config: &SkinConfig,
    mapper: &mut SnapshotMapper,
) -> RunOutcome {
    let mut session = Session::new(playable.clone(), clock.clone(), GENERATION, 4096);
    for ev in inputs {
        session
            .submit_input(ev)
            .expect("scripted inputs must be accepted");
    }

    let end_ns = END_MS * 1_000_000;
    let targets: Vec<i64> = match step_ms {
        Some(step) => {
            let step_ns = step * 1_000_000;
            let mut t = step_ns;
            let mut v = Vec::new();
            while t < end_ns {
                v.push(t);
                t += step_ns;
            }
            v.push(end_ns);
            v
        }
        None => vec![end_ns],
    };

    let mut frames: Vec<Vec<DrawCommand>> = Vec::new();
    let mut prev = 0i64;
    let mut capture_idx = 0usize;
    for target in targets {
        session.advance_to(target);
        // Capture render snapshots for presentation times crossed by
        // this advance step (presentation only; never re-judges).
        while capture_idx < capture_times_ns.len() && capture_times_ns[capture_idx] <= target {
            let t = capture_times_ns[capture_idx];
            if t > prev {
                let snapshot = session.render_snapshot(t);
                let commands = mapper.map(&snapshot, resolver, config);
                frames.push(commands);
            }
            capture_idx += 1;
        }
        prev = target;
    }

    let events = session.take_events();
    let judgements = events
        .iter()
        .filter_map(|e| match e {
            CanonicalEvent::Judgement {
                object_id,
                result,
                error_ns,
                ..
            } => Some((*object_id, *result, *error_ns)),
            _ => None,
        })
        .collect();
    let summary = session.summary().expect("session must be complete");
    let hash = session.canonical_hash();
    RunOutcome {
        hash,
        summary,
        judgements,
        frames,
    }
}

fn hex(hash: &[u8; 32]) -> String {
    hash.iter().map(|b| format!("{b:02x}")).collect()
}

/// Runs the self-test. Returns the process exit code.
///
/// With `emit_dir`, also writes the generated original beatmap
/// (`selftest.osu`) and the recorded native replay (`selftest.ngrp`)
/// into that directory so `verify-replay` can be exercised end-to-end.
pub fn run(emit_dir: Option<&str>) -> i32 {
    let mut checks: Vec<(&'static str, bool)> = Vec::new();
    println!("nagoya! client selftest (foundation milestone, headless)");
    println!("all behavior [PROPOSED] native; no stable-compatibility claim (ADR-0006)");
    println!();

    // --- 1. Original test content ------------------------------------
    let beatmap = Beatmap::parse(&original_beatmap_text(), &ParseLimits::default())
        .expect("original beatmap must parse");
    let playable = compile_osu(&beatmap, JudgementProfile::Native, RADIUS_PX)
        .expect("original beatmap must compile");
    let clock: Arc<dyn ClockMap> = Arc::new(LinearClockMap::identity());
    let inputs = scripted_inputs();
    println!(
        "content: {} circles (OD 5, radius {RADIUS_PX} px), {} scripted input events, playable hash {}",
        playable.circles.len(),
        inputs.len(),
        &hex(&playable.hash)[..16]
    );
    checks.push((
        "content compiles (16 circles)",
        playable.circles.len() == CIRCLE_COUNT,
    ));

    // Headless render pipeline fixtures (used by every schedule run).
    let skin = DefaultSkin::generate();
    let resolver = Resolver::new(
        vec![&skin as &dyn SkinProvider],
        ResolutionPolicy::HighResolution,
    );
    let config = SkinConfig::default();

    // --- 2. Partition/frame-rate invariance ---------------------------
    // Presentation times captured during each run (ms → ns).
    let capture_times_ns: Vec<i64> = [FIRST_MS - 500, FIRST_MS, FIRST_MS + 5 * SPACING_MS]
        .iter()
        .map(|ms| ms * 1_000_000)
        .collect();

    let mut runs = Vec::new();
    for step in [Some(8), Some(16), Some(33), None] {
        let mut mapper = SnapshotMapper::new();
        runs.push(run_schedule(
            &playable,
            &clock,
            &inputs,
            step,
            &capture_times_ns,
            &resolver,
            &config,
            &mut mapper,
        ));
    }
    let first = &runs[0];
    let invariance = runs
        .iter()
        .all(|r| r.hash == first.hash && r.summary == first.summary);
    checks.push(("partition invariance across 4 render schedules", invariance));
    println!(
        "invariance: 4 schedules (8/16/33 ms steps, single jump) identical hash: {}",
        if invariance { "PASS" } else { "FAIL" }
    );
    println!("canonical hash: {}", hex(&first.hash));

    // Expected outcome derived from the fixture design: 15 pressed
    // circles all within the GREAT window (errors −6..+6 ms vs the
    // 50 ms OD-5 GREAT half-window), 1 deliberately missed circle.
    let summary = &first.summary;
    let outcome_ok = summary.outcome == SessionState::Passed && summary.counts == [15, 0, 0, 1];
    checks.push(("outcome Passed with counts [15,0,0,1]", outcome_ok));
    println!(
        "outcome: {:?} counts[great,ok,meh,miss]={:?} max_combo={} score={} accuracy={}pm events={}",
        summary.outcome,
        summary.counts,
        summary.max_combo,
        summary.score,
        summary.accuracy_pm,
        summary.event_count
    );

    // --- 3. Timing diagnostics ----------------------------------------
    println!();
    println!("timing diagnostics (signed hit error per judgement):");
    for (object_id, result, error_ns) in &first.judgements {
        println!(
            "  circle {:2}: {:5} error {:+.3} ms",
            object_id,
            format!("{result:?}"),
            *error_ns as f64 / 1_000_000.0
        );
    }
    let errors_match_design = first.judgements.iter().all(|(id, result, error_ns)| {
        let i = *id as usize;
        if i == SKIPPED {
            *result == HitResult::Miss
        } else {
            *result == HitResult::Great && *error_ns == press_error_ms(i) * 1_000_000
        }
    }) && first.judgements.len() == CIRCLE_COUNT;
    checks.push(("judgement errors match fixture design", errors_match_design));

    // --- 4. Native replay record/verify -------------------------------
    println!();
    let replay = NativeReplay {
        ruleset: Ruleset::Osu,
        profile: JudgementProfile::Native,
        playable_hash: playable.hash,
        engine_version: format!("nagoya-client {}", env!("CARGO_PKG_VERSION")),
        generation: GENERATION,
        inputs: inputs.clone(),
        controls: Vec::new(),
        expected_canonical_hash: first.hash,
        summary: first.summary.clone(),
    };
    let bytes = replay.encode();
    let decoded = NativeReplay::decode(&bytes).expect("own encoding must decode");
    let roundtrip = decoded == replay;
    checks.push(("replay encode/decode roundtrip", roundtrip));

    let verify1 = decoded.verify(playable.clone(), clock.clone());
    let verify2 = decoded.verify(playable.clone(), clock.clone());
    checks.push(("replay verifies on two playbacks", verify1 && verify2));

    if let Some(dir) = emit_dir {
        if let Err(e) = std::fs::create_dir_all(dir) {
            eprintln!("cannot create emit directory {dir}: {e}");
            return 2;
        }
        let osu_path = format!("{dir}/selftest.osu");
        let ngrp_path = format!("{dir}/selftest.ngrp");
        if let Err(e) = std::fs::write(&osu_path, original_beatmap_text()) {
            eprintln!("cannot write {osu_path}: {e}");
            return 2;
        }
        if let Err(e) = std::fs::write(&ngrp_path, &bytes) {
            eprintln!("cannot write {ngrp_path}: {e}");
            return 2;
        }
        println!("emitted: {osu_path} and {ngrp_path} (try: nagoya-client verify-replay {ngrp_path} --beatmap {osu_path})");
    }

    let mut tampered = decoded.clone();
    tampered.inputs[0].timestamp_ns += 1_000_000; // +1 ms
    let tamper_detected = !tampered.verify(playable.clone(), clock.clone());
    checks.push(("replay tampering (+1 ms) detected", tamper_detected));
    println!(
        "replay: {} bytes, roundtrip {}, verify {} / {}, tamper detect {}",
        bytes.len(),
        if roundtrip { "PASS" } else { "FAIL" },
        if verify1 { "PASS" } else { "FAIL" },
        if verify2 { "PASS" } else { "FAIL" },
        if tamper_detected { "PASS" } else { "FAIL" }
    );

    // --- 5. Skin switching and default completeness --------------------
    println!();
    let default_pkg = skin.to_package();
    let mut manager = SkinManager::new(default_pkg);
    let gen1 = manager.generation();
    let (pkg1, _) = manager.current();
    let hitcircle = AssetId::new(Ruleset::Osu, Category::Gameplay, "hitcircle");
    let resolver1 = Resolver::new(
        vec![&*pkg1 as &dyn SkinProvider],
        ResolutionPolicy::HighResolution,
    );
    let lookup1 = resolver1.resolve_texture(&hitcircle);
    let default_resolves = lookup1.status == LookupStatus::Found;
    checks.push(("default skin resolves hitcircle", default_resolves));

    let old_pkg = pkg1.clone();
    let gen2 = manager.select(fixtures::f03_user_sd_and_hd());
    let (pkg2, _) = manager.current();
    let resolver2 = Resolver::new(
        vec![&*pkg2 as &dyn SkinProvider],
        ResolutionPolicy::HighResolution,
    );
    let marker = AssetId::new(Ruleset::Osu, Category::Gameplay, "marker");
    let lookup2 = resolver2.resolve_texture(&marker);
    // F03a expectation (skin-compatibility.md §5.2): HD preferred at
    // scale denominator 2 under HighResolution.
    let hd_selected = lookup2.status == LookupStatus::Found
        && lookup2.scale_denominator == 2
        && lookup2
            .candidate
            .as_deref()
            .map(|c| c.ends_with("@2x.png"))
            .unwrap_or(false);
    checks.push(("skin switch selects HD marker at scale 2", hd_selected));

    let resolver_old = Resolver::new(
        vec![&*old_pkg as &dyn SkinProvider],
        ResolutionPolicy::HighResolution,
    );
    let old_still_valid = resolver_old.resolve_texture(&hitcircle).status == LookupStatus::Found;
    // SkinManager starts at generation 0; each select increments it.
    let generations_ok = gen2 == gen1 + 1 && old_still_valid;
    checks.push((
        "generation switching isolates old package handles",
        generations_ok,
    ));
    println!(
        "skins: generation {gen1} -> {gen2}, default hitcircle {}, switched marker {} (scale {}), old handle valid {}",
        if default_resolves { "Found" } else { "MISSING" },
        lookup2.candidate.as_deref().unwrap_or("<none>"),
        lookup2.scale_denominator,
        if old_still_valid { "yes" } else { "NO" }
    );

    // Default-skin completeness over required (non-optional,
    // non-sound) registry elements — milestone exit criterion
    // (skin-compatibility.md §9).
    let resolver_default = Resolver::new(
        vec![&skin as &dyn SkinProvider],
        ResolutionPolicy::HighResolution,
    );
    let mut missing: Vec<String> = Vec::new();
    let mut required = 0usize;
    for info in iter_assets() {
        if info.optional || matches!(info.id.category, Category::Sound) {
            continue;
        }
        required += 1;
        if resolver_default.resolve_texture(&info.id).status == LookupStatus::Missing {
            missing.push(info.id.name.clone());
        }
    }
    let complete = missing.is_empty();
    checks.push(("default skin covers all required elements", complete));
    println!(
        "default skin completeness: {required} required elements, {} missing{}",
        missing.len(),
        if missing.is_empty() {
            String::new()
        } else {
            format!(": {}", missing.join(", "))
        }
    );

    // --- 6. Headless render pipeline determinism -----------------------
    println!();
    let mut mapper_a = SnapshotMapper::new();
    let run_a = run_schedule(
        &playable,
        &clock,
        &inputs,
        Some(16),
        &capture_times_ns,
        &resolver,
        &config,
        &mut mapper_a,
    );
    let mut mapper_b = SnapshotMapper::new();
    let run_b = run_schedule(
        &playable,
        &clock,
        &inputs,
        Some(16),
        &capture_times_ns,
        &resolver,
        &config,
        &mut mapper_b,
    );
    let frames_identical = run_a.frames == run_b.frames;
    checks.push((
        "render pipeline deterministic across runs",
        frames_identical,
    ));

    let mut recorder = RecordingRenderer::new();
    for frame in &run_a.frames {
        recorder.submit(frame);
        recorder.present();
    }
    println!(
        "render: {} frames, {} commands, skipped {} / suppressed {} textures, deterministic {}",
        recorder.frame_count(),
        recorder.total_command_count(),
        mapper_a.skipped_texture_count(),
        mapper_a.suppressed_texture_count(),
        if frames_identical { "PASS" } else { "FAIL" }
    );

    // --- 7. Audio correlation + hitsound scheduling smoke --------------
    println!();
    // Piecewise correlation: identity segment, then a seek starts a new
    // segment (never smoothing across the discontinuity).
    let mut correlation =
        nagoya_client_audio::ClockCorrelation::new(nagoya_client_audio::CorrelationSegment {
            id: 1,
            anchor_monotonic_ns: 0,
            anchor_beatmap_ns: 0,
            rate_ppm: 1_000_000,
            offset_ns: 0,
        });
    let before_seek = correlation.to_beatmap_ns(5_000_000_000);
    correlation.start_segment(nagoya_client_audio::CorrelationSegment {
        id: 2,
        anchor_monotonic_ns: 5_000_000_000,
        anchor_beatmap_ns: 2_000_000_000, // seek backwards
        rate_ppm: 1_000_000,
        offset_ns: 0,
    });
    let after_seek = correlation.to_beatmap_ns(5_000_000_000);
    let correlation_ok = before_seek == 5_000_000_000
        && after_seek == 2_000_000_000
        && correlation.segment_count() == 2;
    checks.push(("clock correlation segment switch on seek", correlation_ok));

    // Bounded sample-frame scheduler: schedule three commands, drain
    // due frames, confirm canonical ordering and voice accounting.
    let mut scheduler = nagoya_client_audio::SampleFrameScheduler::new(8, 4);
    for (event_id, due) in [(3u64, 480i64), (1, 240), (2, 240)] {
        scheduler
            .schedule(nagoya_client_audio::HitsoundCommand {
                event_id,
                sample_id: 0x5eed,
                due_sample_frame: due,
                volume_pm: 1000,
                balance_pm: 0,
                rate_ppm: 1_000_000,
                generation: GENERATION,
                trigger_kind: nagoya_client_audio::TriggerKind::PlayerHit,
            })
            .expect("scheduler has capacity");
    }
    let due = scheduler.due_up_to(240);
    let order_ok = due.len() == 2 && due[0].event_id == 1 && due[1].event_id == 2;
    let stopped = scheduler.stop_generation(GENERATION);
    let scheduler_ok = order_ok && due.len() == 2 && stopped >= 1;
    checks.push((
        "hitsound scheduler ordering and generation stop",
        scheduler_ok,
    ));
    println!(
        "audio: correlation segments {} (seek {} -> {} ns), scheduler due-at-240 order {:?}, stopped {stop} voices",
        correlation.segment_count(),
        before_seek,
        after_seek,
        due.iter().map(|c| c.event_id).collect::<Vec<_>>(),
        stop = stopped
    );

    // --- 8. Frame pacer smoke ------------------------------------------
    // FramePacer returns the smallest grid deadline strictly greater
    // than now (documented semantics): at now=0 the first 144 fps
    // deadline is 6_944_444 ns; it is still the answer at now=5 ms
    // (grid not yet crossed); after crossing it, the next is
    // 13_888_888 ns. Expectations derived from the 144 fps interval
    // (1e9/144 = 6_944_444.4… ns, floored per the pacer's documented
    // grid rule).
    let mut pacer = FramePacer::new(144);
    let mut clock_manual = ManualClock::new(0);
    let d1 = pacer.next_deadline_ns(clock_manual.now_ns());
    clock_manual.advance_by(5_000_000);
    let d_same = pacer.next_deadline_ns(clock_manual.now_ns());
    clock_manual.advance_by(2_000_000); // now = 7 ms, past the first deadline
    let d2 = pacer.next_deadline_ns(clock_manual.now_ns());
    let pacer_ok =
        d1 == 6_944_444 && d_same == d1 && d2 == 13_888_888 && pacer.interval_ns() == 6_944_444;
    checks.push(("frame pacer 144 fps grid", pacer_ok));
    println!(
        "pacer: 144 fps interval {} ns, deadlines {d1} -> {d_same} -> {d2}",
        pacer.interval_ns()
    );

    // --- Summary --------------------------------------------------------
    println!();
    let failed: Vec<&&str> = checks
        .iter()
        .filter(|(_, ok)| !ok)
        .map(|(n, _)| n)
        .collect();
    for (name, ok) in &checks {
        println!("{} {name}", if *ok { "PASS" } else { "FAIL" });
    }
    println!();
    if failed.is_empty() {
        println!("SELFTEST: ALL {} CHECKS PASSED", checks.len());
        0
    } else {
        println!("SELFTEST: {} CHECK(S) FAILED: {:?}", failed.len(), failed);
        1
    }
}
