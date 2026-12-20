//! `verify-replay` command: decode and verify a native NGRP replay
//! against a .osu beatmap.
//!
//! Documented limitations of NGRP v1 (tracked as milestone gaps):
//! the format does not store the clock map or the circle radius used
//! at compile time, so verification assumes the identity clock map
//! and `--radius` (default 64 px) and REFUSES (exit code 2) when the
//! compiled playable hash does not match the replay's recorded hash —
//! it never reports a false "verified".

use std::sync::Arc;

use nagoya_client_beatmap::{Beatmap, ParseLimits};
use nagoya_client_gameplay::compile_osu;
use nagoya_client_platform::{ClockMap, LinearClockMap};
use nagoya_client_replay::NativeReplay;

/// Runs the command. Returns the process exit code.
pub fn run(args: &[String]) -> i32 {
    let mut file: Option<&str> = None;
    let mut beatmap: Option<&str> = None;
    let mut radius_px: f64 = 64.0;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--beatmap" => {
                i += 1;
                beatmap = args.get(i).map(String::as_str);
            }
            "--radius" => {
                i += 1;
                match args.get(i).and_then(|v| v.parse::<f64>().ok()) {
                    Some(v) if v.is_finite() && v > 0.0 => radius_px = v,
                    _ => {
                        eprintln!("invalid --radius value");
                        return 2;
                    }
                }
            }
            other if other.starts_with('-') => {
                eprintln!("unknown option: {other}");
                return 2;
            }
            other => {
                if file.is_some() {
                    eprintln!("unexpected argument: {other}");
                    return 2;
                }
                file = Some(other);
            }
        }
        i += 1;
    }
    let (Some(file), Some(beatmap_path)) = (file, beatmap) else {
        eprintln!(
            "usage: nagoya-client verify-replay <file.ngrp> --beatmap <file.osu> [--radius <px>]"
        );
        return 2;
    };

    let replay_bytes = match std::fs::read(file) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("cannot read replay file {file}: {e}");
            return 2;
        }
    };
    let replay = match NativeReplay::decode(&replay_bytes) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("cannot decode replay: {e}");
            return 2;
        }
    };

    let beatmap_text = match std::fs::read_to_string(beatmap_path) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("cannot read beatmap {beatmap_path}: {e}");
            return 2;
        }
    };
    let beatmap = match Beatmap::parse(&beatmap_text, &ParseLimits::default()) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("cannot parse beatmap: {e}");
            return 2;
        }
    };
    let playable = match compile_osu(&beatmap, replay.profile, radius_px) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("cannot compile beatmap: {e}");
            return 2;
        }
    };

    if playable.hash != replay.playable_hash {
        eprintln!(
            "playable hash mismatch: the replay was recorded with different compile \
             parameters (NGRP v1 does not store the circle radius; try --radius). \
             Refusing to report a false verification."
        );
        return 2;
    }

    // NGRP v1 does not store the clock map; verification assumes the
    // identity map (documented limitation).
    let clock: Arc<dyn ClockMap> = Arc::new(LinearClockMap::identity());
    let summary = replay.playback(playable.clone(), clock.clone());
    let verified = replay.verify(playable, clock);

    println!("replay file:      {file}");
    println!("beatmap:          {beatmap_path}");
    println!("profile:          {:?}", replay.profile);
    println!("generation:       {}", replay.generation);
    println!("inputs:           {}", replay.inputs.len());
    println!("outcome:          {:?}", summary.outcome);
    println!(
        "counts:           [great,ok,meh,miss] = {:?}",
        summary.counts
    );
    println!("score:            {}", summary.score);
    println!("accuracy:         {} pm", summary.accuracy_pm);
    println!(
        "canonical hash:   {}",
        summary
            .canonical_hash
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    );
    if verified {
        println!("VERIFY: PASS (reproduced canonical hash matches the recording)");
        0
    } else {
        println!("VERIFY: FAIL (playback divergence detected)");
        1
    }
}
