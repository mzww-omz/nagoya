//! Headless GPU capture command: renders an actual client screen through the
//! same state/UI code path to a PNG and prints runtime diagnostics.
//!
//! Example:
//! `nagoya-client capture --screen gameplay --out target/menu.png`

use std::path::PathBuf;

use nagoya_client_render::gpu::GpuRenderer;
use nagoya_client_skin::image::encode_png_rgba;

use crate::settings::ClientPaths;
use crate::state::{ClientKey, ClientState, KeyMods, Screen};

/// Parses and runs the capture command. Returns process exit code.
pub fn run(args: &[String]) -> i32 {
    let mut out = PathBuf::from("nagoya-capture.png");
    let mut screen = "menu".to_string();
    let mut width = 1280u32;
    let mut height = 800u32;
    let mut data_dir: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--out" => {
                i += 1;
                if let Some(v) = args.get(i) {
                    out = PathBuf::from(v);
                } else {
                    eprintln!("--out requires a path");
                    return 2;
                }
            }
            "--screen" => {
                i += 1;
                screen = args.get(i).cloned().unwrap_or_else(|| "menu".into());
            }
            "--width" => {
                i += 1;
                width = args.get(i).and_then(|v| v.parse().ok()).unwrap_or(1280);
            }
            "--height" => {
                i += 1;
                height = args.get(i).and_then(|v| v.parse().ok()).unwrap_or(800);
            }
            "--data-dir" => {
                i += 1;
                data_dir = args.get(i).map(PathBuf::from);
            }
            other => {
                eprintln!("unknown capture option: {other}");
                return 2;
            }
        }
        i += 1;
    }
    let width = width.clamp(320, 3840);
    let height = height.clamp(240, 2160);
    let paths = match data_dir {
        Some(root) => ClientPaths::from_root(root),
        None => ClientPaths::from_root(ClientPaths::default_root()),
    };
    let mut state = ClientState::new(paths, false);
    state.set_viewport(width as f32, height as f32);
    let mut gpu = match GpuRenderer::new_headless(width, height) {
        Ok(g) => g,
        Err(err) => {
            eprintln!("GPU unavailable for capture: {err}");
            return 2;
        }
    };
    state.set_adapter_label(gpu.adapter_label());
    gpu.set_logical_viewport(width as f32, height as f32, 1.0);
    println!("adapter: {}", gpu.adapter_label());

    // Drive the state into the requested screen using the same methods as
    // the interactive event loop.
    let now = match screen.as_str() {
        "menu" | "main" | "mainmenu" => 400_000_000,
        "songselect" | "songs" => {
            state.set_screen(Screen::SongSelect, 0);
            400_000_000
        }
        "skins" => {
            state.set_screen(Screen::Skins, 0);
            400_000_000
        }
        "settings" => {
            state.set_screen(Screen::Settings, 0);
            400_000_000
        }
        "import" => {
            state.set_screen(Screen::Import, 0);
            400_000_000
        }
        "gameplay" | "play" => {
            state.set_screen(Screen::SongSelect, 0);
            state.on_key(ClientKey::Enter, true, false, KeyMods::default(), 0);
            if !simulate_attempt(&mut state, 0, 3, 2_700_000_000) {
                eprintln!("could not start gameplay capture (no playable song)");
                return 2;
            }
            2_700_000_000
        }
        "results" => {
            state.set_screen(Screen::SongSelect, 0);
            state.on_key(ClientKey::Enter, true, false, KeyMods::default(), 0);
            if !simulate_attempt(&mut state, 0, 20, 13_000_000_000) {
                eprintln!("could not start gameplay capture for results");
                return 2;
            }
            13_200_000_000
        }
        other => {
            eprintln!(
                "unknown screen '{other}' (menu|songselect|skins|settings|import|gameplay|results)"
            );
            return 2;
        }
    };
    state.tick(now);
    let commands = crate::ui::render_ui(&mut state, width as f32, height as f32, now);
    let stats = match gpu.render(&commands, &mut state.skin) {
        Ok(s) => s,
        Err(err) => {
            eprintln!("GPU render failed: {err}");
            return 2;
        }
    };
    let (w, h, rgba) = match gpu.readback_rgba() {
        Ok(v) => v,
        Err(err) => {
            eprintln!("GPU readback failed: {err}");
            return 2;
        }
    };
    let png = encode_png_rgba(w, h, &rgba);
    if let Some(parent) = out.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(parent);
        }
    }
    if let Err(err) = std::fs::write(&out, &png) {
        eprintln!("cannot write {}: {err}", out.display());
        return 2;
    }
    println!(
        "captured screen={} size={}x{} commands={} draw_calls={} vertices={} uploads={} cache_hits={} cache_misses={} png_bytes={} path={}",
        screen,
        w,
        h,
        commands.len(),
        stats.draw_calls,
        stats.vertices,
        stats.uploads.uploads,
        stats.uploads.cache_hits,
        stats.uploads.cache_misses,
        png.len(),
        out.display()
    );
    let skin_stats = state.skin.cache_stats();
    println!(
        "skin_cache decode_hit={} decode_miss={} texture_hit={} texture_miss={} evictions={}",
        skin_stats.decode_hits,
        skin_stats.decode_misses,
        skin_stats.texture_hits,
        skin_stats.texture_misses,
        skin_stats.evictions
    );
    // Second frame for cache hit evidence.
    let _ = gpu.render(&commands, &mut state.skin);
    let stats2 = gpu.last_frame_stats().cloned();
    if let Some(s) = stats2 {
        println!(
            "second_frame draw_calls={} cache_hits={} cache_misses={}",
            s.draw_calls, s.uploads.cache_hits, s.uploads.cache_misses
        );
    }
    0
}

/// Simulates gameplay with presses at each circle time (zero error), up to
/// `max_circles` and wall time `until_ns`. Returns true if gameplay started.
fn simulate_attempt(
    state: &mut ClientState,
    start_ns: i64,
    max_circles: usize,
    until_ns: i64,
) -> bool {
    if state.gameplay.is_none() {
        return false;
    }
    let circles: Vec<(i64, f64, f64)> = state
        .gameplay
        .as_ref()
        .map(|g| {
            g.playable
                .circles
                .iter()
                .map(|c| (c.time_ns, c.x as f64 / 256.0, c.y as f64 / 256.0))
                .collect()
        })
        .unwrap_or_default();
    let offset = state.gameplay.as_ref().map(|g| g.offset_ns).unwrap_or(0);
    let mut next_circle = 0usize;
    let mut pressed_count = 0usize;
    let mut last_press_t: Option<i64> = None;
    let mut t = start_ns;
    while t <= until_ns {
        if let Some(lp) = last_press_t {
            if t >= lp + 8_000_000 {
                state.on_key(ClientKey::Z, false, false, KeyMods::default(), t);
                last_press_t = None;
            }
        }
        if next_circle < circles.len() && pressed_count < max_circles {
            let (ctime, cx, cy) = circles[next_circle];
            let wall_c = ctime + offset;
            if t + 32_000_000 >= wall_c {
                if let Some(gp) = state.gameplay.as_mut() {
                    gp.cursor_px = (cx, cy);
                }
            }
            if t >= wall_c {
                state.on_key(ClientKey::Z, true, false, KeyMods::default(), t);
                pressed_count += 1;
                next_circle += 1;
                last_press_t = Some(t);
            }
        }
        state.tick(t);
        if state.screen == Screen::Results {
            break;
        }
        t += 8_000_000;
    }
    if let Some(lp) = last_press_t {
        state.on_key(
            ClientKey::Z,
            false,
            false,
            KeyMods::default(),
            lp + 16_000_000,
        );
    }
    state.tick(until_ns.max(t - 8_000_000));
    true
}
