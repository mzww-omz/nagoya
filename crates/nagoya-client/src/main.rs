//! nagoya! client executable — original playable desktop client foundation.
//!
//! Commands:
//! - no arguments / `play` — launch the interactive original client GUI.
//! - `capture --screen <menu|songselect|skins|settings|import|gameplay|results>
//!   --out <file.png> [--width N] [--height N]` — headless GPU render capture
//!   through the same UI model (runtime evidence without a window server).
//! - `import <path>` — import a local `.osz` beatmap, `.osu` file, beatmap
//!   folder, `.osk` skin or skin folder.
//! - `selftest` — deterministic headless foundation self-test.
//! - `verify-replay <file.ngrp> --beatmap <file.osu> [--radius <px>]`.
//! - `help`.
//!
//! A `--data-dir <dir>` option (or `NAGOYA_CLIENT_DATA_DIR`) selects the
//! local library/skin/replay/replay root.

mod app;
mod capture;
mod gameplay;
mod library;
mod lifecycle;
mod selftest;
mod settings;
mod skin_runtime;
mod state;
mod ui;
mod verify_replay;

use std::path::PathBuf;

use lifecycle::{AppLifecycle, AppTransition};
use settings::ClientPaths;

const USAGE: &str = "\
nagoya! client

USAGE:
    nagoya-client [play] [--data-dir <dir>]
    nagoya-client capture --screen <name> --out <file.png> [--width N] [--height N] [--data-dir <dir>]
    nagoya-client import <path> [--data-dir <dir>]
    nagoya-client selftest [--emit <dir>]
    nagoya-client verify-replay <file.ngrp> --beatmap <file.osu> [--radius <px>]
    nagoya-client help

SCREENS:
    menu, songselect, skins, settings, import, gameplay, results
";

fn extract_data_dir(args: &[String]) -> (Vec<String>, Option<PathBuf>) {
    let mut rest = Vec::new();
    let mut data_dir = None;
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--data-dir" {
            if let Some(v) = args.get(i + 1) {
                data_dir = Some(PathBuf::from(v));
                i += 2;
                continue;
            }
        }
        rest.push(args[i].clone());
        i += 1;
    }
    (rest, data_dir)
}

fn resolve_paths(data_dir: Option<PathBuf>) -> ClientPaths {
    match data_dir {
        Some(root) => ClientPaths::from_root(root),
        None => ClientPaths::from_root(ClientPaths::default_root()),
    }
}

fn run_import(args: &[String], data_dir: Option<PathBuf>) -> i32 {
    let Some(path) = args.first() else {
        eprintln!("usage: nagoya-client import <path>");
        return 2;
    };
    let paths = resolve_paths(data_dir);
    if let Err(err) = paths.ensure_dirs() {
        eprintln!("cannot initialize data directories: {err}");
        return 2;
    }
    let p = std::path::Path::new(path);
    let ext = p
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let is_skin = ext == "osk" || (p.is_dir() && p.join("skin.ini").exists());
    if is_skin {
        match library::import_skin_path(p, &paths) {
            Ok(name) => {
                println!("skin imported: {name}");
                println!("stored at: {}", paths.skins_dir.display());
                0
            }
            Err(err) => {
                eprintln!("skin import failed: {err}");
                2
            }
        }
    } else {
        match library::import_beatmap_path(p, &paths) {
            Ok(summary) => {
                println!(
                    "imported {}: {} beatmap(s), {} file(s)",
                    summary.label, summary.beatmaps, summary.files
                );
                for d in summary.diagnostics {
                    println!("note: {d}");
                }
                println!("library: {}", paths.library_dir.display());
                0
            }
            Err(err) => {
                eprintln!("beatmap import failed: {err}");
                2
            }
        }
    }
}

fn main() {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    let (args, data_dir) = extract_data_dir(&raw_args);
    let command = args.first().map(String::as_str);

    let mut app = AppLifecycle::new();
    if let Err(e) = app.transition(AppTransition::BootComplete) {
        eprintln!("lifecycle error: {e}");
        std::process::exit(2);
    }

    let code = match command {
        Some("selftest") => run_command(&mut app, || {
            selftest::run(parse_emit(&args[1..]).as_deref())
        }),
        Some("verify-replay") => run_command(&mut app, || verify_replay::run(&args[1..])),
        Some("capture") => run_command(&mut app, || capture::run(&args[1..])),
        Some("import") => run_command(&mut app, || run_import(&args[1..], data_dir.clone())),
        Some("play") | None => {
            run_command(&mut app, || app::run_gui(resolve_paths(data_dir.clone())))
        }
        Some("help") | Some("--help") | Some("-h") => {
            print!("{USAGE}");
            0
        }
        Some(other) => {
            eprintln!("unknown command: {other}\n{USAGE}");
            2
        }
    };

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
