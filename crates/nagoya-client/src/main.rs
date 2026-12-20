//! nagoya! client executable — foundation milestone.
//!
//! This binary owns all wiring (ADR-0015, same pattern as
//! `nagoya-server`). The foundation milestone ships a **headless**
//! diagnostic application because the development environment has no
//! GPU/audio/display: the interactive desktop shell (windowing, wgpu
//! backend, OS input backends, real audio output — roadmap phases 1–2
//! and 8–9) is explicitly deferred and tracked as a gap, not silently
//! omitted.
//!
//! Commands:
//!
//! - `nagoya-client selftest` — deterministic headless self-test:
//!   loads original generated test content (default skin + synthetic
//!   beatmap), plays a scripted rhythm sequence at several render
//!   schedules, verifies partition invariance, records and verifies a
//!   native replay, switches skins, runs the headless render pipeline,
//!   and prints timing diagnostics. Exit code 0 iff every check passes.
//! - `nagoya-client verify-replay <file.ngrp> --beatmap <file.osu>
//!   [--radius <px>]` — decode and verify a native replay against a
//!   .osu beatmap.
//!
//! All behavior is [PROPOSED] native Nagoya behavior; no
//! stable-compatibility claim is made (ADR-0006).

mod lifecycle;
mod selftest;
mod verify_replay;

use lifecycle::{AppLifecycle, AppTransition};

const USAGE: &str = "\
nagoya! client (foundation milestone)

USAGE:
    nagoya-client selftest
    nagoya-client verify-replay <file.ngrp> --beatmap <file.osu> [--radius <px>]
    nagoya-client help

COMMANDS:
    selftest        Headless deterministic self-test with timing diagnostics.
                    Exit code 0 iff all checks pass. With --emit <dir>,
                    also writes the generated beatmap (.osu) and recorded
                    replay (.ngrp) for use with verify-replay.
    verify-replay   Decode and verify a native NGRP replay against a .osu
                    beatmap. Limitation: NGRP v1 does not store the clock
                    map or circle radius; verification assumes the identity
                    clock map and --radius (default 64 px), and refuses if
                    the compiled playable hash does not match the replay.
    help            Show this message.
";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut app = AppLifecycle::new();

    // Booting → Ready: subsystem initialization. In this headless
    // milestone there is nothing to initialize beyond the lifecycle
    // itself; the interactive shell will initialize window/audio/input
    // here (deferred, see crate docs).
    if let Err(e) = app.transition(AppTransition::BootComplete) {
        eprintln!("lifecycle error: {e}");
        std::process::exit(2);
    }

    let code = match args.first().map(String::as_str) {
        Some("selftest") => {
            let emit = parse_emit(&args[1..]);
            run_command(&mut app, || selftest::run(emit.as_deref()))
        }
        Some("verify-replay") => run_command(&mut app, || verify_replay::run(&args[1..])),
        Some("help") | Some("--help") | Some("-h") | None => {
            print!("{USAGE}");
            0
        }
        Some(other) => {
            eprintln!("unknown command: {other}\n{USAGE}");
            2
        }
    };

    // Ready → Shutdown (terminal state).
    if app.state() == lifecycle::AppState::Ready {
        if let Err(e) = app.transition(AppTransition::Shutdown) {
            eprintln!("lifecycle error: {e}");
            std::process::exit(2);
        }
    }
    std::process::exit(code);
}

fn run_command(app: &mut AppLifecycle, command: impl FnOnce() -> i32) -> i32 {
    if let Err(e) = app.transition(AppTransition::Start) {
        eprintln!("lifecycle error: {e}");
        return 2;
    }
    let code = command();
    if let Err(e) = app.transition(AppTransition::Finish) {
        eprintln!("lifecycle error: {e}");
        return 2;
    }
    code
}

/// Parses an optional `--emit <dir>` flag from selftest arguments.
fn parse_emit(args: &[String]) -> Option<String> {
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--emit" {
            return args.get(i + 1).cloned();
        }
        i += 1;
    }
    None
}
