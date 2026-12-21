//! Original Nagoya client UI: layout, hit testing and command generation.
//!
//! Design identity: compact editorial panels, strong stroke typography,
//! indigo/amber palette, dense keyboard-first lists. All layout, styling
//! and text are original; user/beatmap skins are consumed inside gameplay
//! sprites and preview panels, never by copying another client's shell.

use nagoya_client_gameplay::CircleVisualState;
use nagoya_client_motion::OverlayState;
use nagoya_client_render::SnapshotMapper;
use nagoya_client_render::{DrawCommand, TextAnchor, TextureHandle};
use nagoya_client_skin::registry::AssetId;

use crate::skin_runtime::{cursor_id, hitcircle_id};
use crate::state::{ClientState, Screen};

// Palette (original Nagoya identity).
pub const BG: [u8; 4] = [11, 16, 24, 255];
pub const BG_2: [u8; 4] = [15, 22, 34, 255];
pub const PANEL: [u8; 4] = [18, 27, 42, 255];
pub const PANEL_HI: [u8; 4] = [26, 39, 60, 255];
pub const BORDER: [u8; 4] = [44, 61, 86, 255];
pub const TEXT: [u8; 4] = [238, 243, 250, 255];
pub const MUTED: [u8; 4] = [140, 156, 180, 255];
pub const ACCENT: [u8; 4] = [242, 184, 75, 255];
pub const CYAN: [u8; 4] = [92, 200, 215, 255];
pub const DANGER: [u8; 4] = [228, 92, 104, 255];
pub const SUCCESS: [u8; 4] = [122, 214, 154, 255];

// Stable interaction target identifiers.
pub const T_MENU_PLAY: u64 = 100;
pub const T_MENU_IMPORT: u64 = 101;
pub const T_MENU_SKINS: u64 = 102;
pub const T_MENU_SETTINGS: u64 = 103;
pub const T_MENU_QUIT: u64 = 104;
pub const T_SONGSELECT_BACK: u64 = 200;
pub const T_SONGSELECT_PLAY: u64 = 201;
pub const T_SKINS_BACK: u64 = 210;
pub const T_SKINS_ROW_BASE: u64 = 3000;
pub const T_SETTINGS_BACK: u64 = 220;
pub const T_SETTINGS_ROW_BASE: u64 = 4000;
pub const T_IMPORT_BACK: u64 = 230;
pub const T_IMPORT_GO: u64 = 231;
pub const T_PAUSE_RESUME: u64 = 500;
pub const T_PAUSE_RETRY: u64 = 501;
pub const T_PAUSE_QUIT: u64 = 502;
pub const T_PAUSE_RELOAD_SKIN: u64 = 503;
pub const T_RESULTS_RETRY: u64 = 600;
pub const T_RESULTS_SONGSELECT: u64 = 601;
pub const T_RESULTS_MAIN: u64 = 602;
pub const T_SONG_ROW_BASE: u64 = 1000;

/// One clickable rectangle in design/logical pixels.
#[derive(Debug, Clone, Copy)]
pub struct HitRect {
    /// Target id.
    pub id: u64,
    /// Left edge.
    pub x: f32,
    /// Top edge.
    pub y: f32,
    /// Width.
    pub w: f32,
    /// Height.
    pub h: f32,
}

impl HitRect {
    fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

/// Geometry for the gameplay playfield.
pub fn playfield_rect(width: f32, height: f32) -> (f32, f32, f32, f32) {
    let top = 86.0;
    let bottom = 64.0;
    let avail_w = (width - 96.0).max(200.0);
    let avail_h = (height - top - bottom).max(150.0);
    let play_h = avail_h.min(avail_w * 3.0 / 4.0);
    let play_w = play_h * 4.0 / 3.0;
    let x = (width - play_w) / 2.0;
    let y = top + (avail_h - play_h) / 2.0;
    (x, y, play_w, play_h)
}

/// Number of visible rows in the song list for a viewport.
pub fn song_visible_rows(height: f32) -> usize {
    (((height - 176.0 - 76.0) / 56.0).floor() as isize).max(1) as usize
}

/// Computes the song list scroll start so `selected` is visible.
pub fn song_scroll_start(selected: usize, total: usize, visible: usize, hint: usize) -> usize {
    let max_start = total.saturating_sub(visible);
    let mut start = hint.min(max_start);
    if selected < start {
        start = selected;
    } else if selected >= start + visible {
        start = selected + 1 - visible;
    }
    start.min(max_start)
}

fn settings_rows() -> usize {
    12
}

/// Returns clickable target rectangles for the current state/viewport.
pub fn hit_rects(state: &ClientState, width: f32, height: f32) -> Vec<HitRect> {
    let mut out = Vec::new();
    match state.screen {
        Screen::MainMenu => {
            let (x, _, w) = main_menu_list_geometry(width);
            let y0 = 236.0;
            for i in 0..5 {
                let y = y0 + i as f32 * 68.0;
                let id = [
                    T_MENU_PLAY,
                    T_MENU_IMPORT,
                    T_MENU_SKINS,
                    T_MENU_SETTINGS,
                    T_MENU_QUIT,
                ][i];
                out.push(HitRect {
                    id,
                    x,
                    y,
                    w,
                    h: 58.0,
                });
            }
        }
        Screen::SongSelect => {
            let list_x = 64.0;
            let list_w = (width * 0.54).max(360.0);
            let list_y = 176.0;
            let visible = song_visible_rows(height);
            let filtered = state.filtered_song_indices();
            let start = song_scroll_start(
                state.selected_visible_index(&filtered),
                filtered.len(),
                visible,
                state.song_scroll,
            );
            for (row, song_idx) in filtered.iter().enumerate().skip(start).take(visible) {
                let y = list_y + (row - start) as f32 * 56.0;
                out.push(HitRect {
                    id: T_SONG_ROW_BASE + *song_idx as u64,
                    x: list_x,
                    y,
                    w: list_w,
                    h: 52.0,
                });
            }
            // Footer back button.
            out.push(HitRect {
                id: T_SONGSELECT_BACK,
                x: 64.0,
                y: height - 86.0,
                w: 150.0,
                h: 34.0,
            });
            // Detail panel play button.
            let panel_x = list_x + list_w + 28.0;
            let panel_w = (width - panel_x - 64.0).max(260.0);
            out.push(HitRect {
                id: T_SONGSELECT_PLAY,
                x: panel_x + 24.0,
                y: height - 126.0,
                w: panel_w - 48.0,
                h: 50.0,
            });
        }
        Screen::Skins => {
            let list_w = (width * 0.42).max(280.0);
            let x = 64.0;
            let y0 = 168.0;
            let row_h = 50.0;
            let max_rows = (((height - y0 - 90.0) / row_h).floor() as isize).max(1) as usize;
            for (i, _) in state.skins.iter().enumerate().take(max_rows) {
                out.push(HitRect {
                    id: T_SKINS_ROW_BASE + i as u64,
                    x,
                    y: y0 + i as f32 * row_h,
                    w: list_w,
                    h: 44.0,
                });
            }
            out.push(HitRect {
                id: T_SKINS_BACK,
                x: 64.0,
                y: height - 86.0,
                w: 150.0,
                h: 34.0,
            });
        }
        Screen::Settings => {
            let x = 64.0;
            let w = (width * 0.68).clamp(420.0, 860.0);
            let y0 = 152.0;
            let row_h = 34.0;
            for i in 0..settings_rows() {
                out.push(HitRect {
                    id: T_SETTINGS_ROW_BASE + i as u64,
                    x,
                    y: y0 + i as f32 * row_h,
                    w,
                    h: 31.0,
                });
            }
            out.push(HitRect {
                id: T_SETTINGS_BACK,
                x: 64.0,
                y: height - 86.0,
                w: 150.0,
                h: 34.0,
            });
        }
        Screen::Import => {
            out.push(HitRect {
                id: T_IMPORT_GO,
                x: 64.0,
                y: 244.0,
                w: 180.0,
                h: 42.0,
            });
            out.push(HitRect {
                id: T_IMPORT_BACK,
                x: 64.0,
                y: height - 86.0,
                w: 150.0,
                h: 34.0,
            });
        }
        Screen::Gameplay => {
            if state
                .gameplay
                .as_ref()
                .map(|g| g.is_paused())
                .unwrap_or(false)
            {
                let (px, py, pw, ph) = pause_panel_rect(width, height);
                let bx = px + 24.0;
                let bw = pw - 48.0;
                for i in 0..4usize {
                    out.push(HitRect {
                        id: T_PAUSE_RESUME + i as u64,
                        x: bx,
                        y: py + ph - 248.0 + i as f32 * 54.0,
                        w: bw,
                        h: 44.0,
                    });
                }
            }
        }
        Screen::Results => {
            let bx = width / 2.0 - 330.0;
            let y = height - 122.0;
            out.push(HitRect {
                id: T_RESULTS_RETRY,
                x: bx,
                y,
                w: 200.0,
                h: 46.0,
            });
            out.push(HitRect {
                id: T_RESULTS_SONGSELECT,
                x: bx + 220.0,
                y,
                w: 200.0,
                h: 46.0,
            });
            out.push(HitRect {
                id: T_RESULTS_MAIN,
                x: bx + 440.0,
                y,
                w: 200.0,
                h: 46.0,
            });
        }
    }
    out
}

/// Returns the target id under a design-space point, if any.
pub fn hit_test(state: &ClientState, width: f32, height: f32, x: f32, y: f32) -> Option<u64> {
    // Top-most modal targets take priority (pause overlay).
    let rects = hit_rects(state, width, height);
    rects
        .into_iter()
        .rev()
        .find(|r| r.contains(x, y))
        .map(|r| r.id)
}

fn main_menu_list_geometry(width: f32) -> (f32, f32, f32) {
    let x = 72.0;
    let w = (width * 0.4).clamp(300.0, 430.0);
    (x, 236.0, w)
}

fn pause_panel_rect(width: f32, height: f32) -> (f32, f32, f32, f32) {
    let pw = 420.0f32.min(width - 80.0);
    let ph = 420.0f32.min(height - 100.0);
    ((width - pw) / 2.0, (height - ph) / 2.0, pw, ph)
}

fn rect(cmds: &mut Vec<DrawCommand>, x: f32, y: f32, w: f32, h: f32, c: [u8; 4]) {
    if w > 0.0 && h > 0.0 {
        cmds.push(DrawCommand::rect(x, y, w, h, c));
    }
}

fn panel(cmds: &mut Vec<DrawCommand>, x: f32, y: f32, w: f32, h: f32, fill: [u8; 4]) {
    rect(cmds, x, y, w, h, fill);
    // Top accent hairline + border lines (original flat editorial style).
    rect(cmds, x, y, w, 1.0, BORDER);
    rect(cmds, x, y + h - 1.0, w, 1.0, BORDER);
    rect(cmds, x, y, 1.0, h, BORDER);
    rect(cmds, x + w - 1.0, y, 1.0, h, BORDER);
}

fn draw_text(
    cmds: &mut Vec<DrawCommand>,
    text: &str,
    x: f32,
    y: f32,
    size: f32,
    tint: [u8; 4],
    anchor: TextAnchor,
) {
    if text.is_empty() || size <= 0.0 {
        return;
    }
    let line_height = size * 1.28;
    for (line_index, line) in text.split('\n').enumerate() {
        if line.is_empty() {
            continue;
        }
        cmds.push(DrawCommand::Text {
            text: line.to_string(),
            x_px: f64::from(x),
            y_px: f64::from(y + line_index as f32 * line_height),
            size_px: f64::from(size),
            anchor,
            tint,
        });
    }
}

fn chip_width(label: &str) -> f32 {
    (label.chars().count() as f32 * (11.0 * 5.0 / 6.0) + 18.0).max(36.0)
}

fn chip(cmds: &mut Vec<DrawCommand>, label: &str, x: f32, y: f32, fg: [u8; 4]) {
    let w = chip_width(label);
    rect(cmds, x, y, w, 22.0, PANEL_HI);
    rect(cmds, x, y, 2.0, 22.0, fg);
    draw_text(cmds, label, x + 9.0, y + 6.0, 11.0, fg, TextAnchor::Left);
}

fn header(cmds: &mut Vec<DrawCommand>, width: f32, title: &str, subtitle: &str) {
    rect(cmds, 0.0, 0.0, width, 72.0, BG_2);
    rect(cmds, 0.0, 72.0, width, 1.0, BORDER);
    draw_text(cmds, "NAGOYA", 64.0, 22.0, 24.0, ACCENT, TextAnchor::Left);
    rect(cmds, 64.0, 52.0, 116.0, 2.0, ACCENT);
    draw_text(cmds, title, 224.0, 18.0, 22.0, TEXT, TextAnchor::Left);
    draw_text(cmds, subtitle, 224.0, 46.0, 10.0, MUTED, TextAnchor::Left);
}

fn footer(cmds: &mut Vec<DrawCommand>, width: f32, height: f32, hints: &str) {
    rect(cmds, 0.0, height - 38.0, width, 38.0, BG_2);
    rect(cmds, 0.0, height - 38.0, width, 1.0, BORDER);
    draw_text(
        cmds,
        hints,
        64.0,
        height - 24.0,
        11.0,
        MUTED,
        TextAnchor::Left,
    );
}

fn button(
    cmds: &mut Vec<DrawCommand>,
    r: (f32, f32, f32, f32),
    label: &str,
    primary: bool,
    focused: bool,
) {
    let (x, y, w, h) = r;
    let fill = if primary {
        if focused {
            [252, 198, 96, 255]
        } else {
            ACCENT
        }
    } else if focused {
        PANEL_HI
    } else {
        PANEL
    };
    rect(cmds, x, y, w, h, fill);
    rect(
        cmds,
        x,
        y,
        w,
        1.0,
        if primary {
            [255, 224, 150, 255]
        } else {
            BORDER
        },
    );
    let fg = if primary { [20, 18, 12, 255] } else { TEXT };
    draw_text(
        cmds,
        label,
        x + w / 2.0,
        y + (h - 11.0) / 2.0,
        14.0,
        fg,
        TextAnchor::Center,
    );
    if focused && !primary {
        rect(cmds, x, y, 3.0, h, ACCENT);
    }
}

fn bar(cmds: &mut Vec<DrawCommand>, x: f32, y: f32, w: f32, h: f32, fraction: f32, tint: [u8; 4]) {
    rect(cmds, x, y, w, h, PANEL_HI);
    rect(cmds, x, y, w * fraction.clamp(0.0, 1.0), h, tint);
}

fn texture_scale(desired_px: f32, authored_px: f32, handle: &TextureHandle) -> f32 {
    desired_px / (authored_px * handle.scale_denominator.max(1) as f32)
}

/// Renders the whole UI command stream deterministically for the given
/// design-space viewport and wall time.
pub fn render_ui(
    state: &mut ClientState,
    width: f32,
    height: f32,
    now_ns: i64,
) -> Vec<DrawCommand> {
    let mut cmds = Vec::with_capacity(256);
    cmds.push(DrawCommand::Clear {
        r: BG[0],
        g: BG[1],
        b: BG[2],
        a: 255,
    });
    let motion = state.motion.snapshot(now_ns);
    match state.screen {
        Screen::MainMenu => draw_main_menu(state, &mut cmds, width, height, now_ns),
        Screen::SongSelect => draw_song_select(state, &mut cmds, width, height, now_ns),
        Screen::Skins => draw_skins(state, &mut cmds, width, height, now_ns),
        Screen::Settings => draw_settings(state, &mut cmds, width, height, now_ns),
        Screen::Import => draw_import(state, &mut cmds, width, height, now_ns),
        Screen::Gameplay => draw_gameplay(state, &mut cmds, width, height, now_ns, &motion),
        Screen::Results => draw_results(state, &mut cmds, width, height, now_ns),
    }
    // Screen transition wash driven by the shared motion core.
    if state.motion.screen_state() != nagoya_client_motion::ScreenState::Active {
        let wash = ((1.0 - motion.screen.visibility.clamp(0.0, 1.0)) * 170.0).round() as u8;
        if wash > 0 {
            rect(
                &mut cmds,
                0.0,
                0.0,
                width,
                height,
                [BG[0], BG[1], BG[2], wash],
            );
        }
    }
    // Deferred skin reload pending indicator (visible until song select).
    if state.pending_skin_reload {
        let label = "SKIN RELOAD PENDING — RETURNS AT SONG SELECT";
        let w = label.chars().count() as f32 * 7.2 + 26.0;
        let x = width - w - 24.0;
        rect(&mut cmds, x, 82.0, w, 26.0, [52, 40, 16, 255]);
        rect(&mut cmds, x, 82.0, 3.0, 26.0, ACCENT);
        draw_text(
            &mut cmds,
            label,
            x + 12.0,
            90.0,
            11.0,
            ACCENT,
            TextAnchor::Left,
        );
    }
    cmds
}

fn draw_main_menu(
    state: &mut ClientState,
    cmds: &mut Vec<DrawCommand>,
    width: f32,
    height: f32,
    _now: i64,
) {
    // Subtle vertical accent rail.
    rect(cmds, 28.0, 0.0, 2.0, height, [30, 44, 66, 255]);
    rect(cmds, 28.0, 120.0, 2.0, 180.0, ACCENT);

    header(
        cmds,
        width,
        "MAIN MENU",
        "ORIGINAL RHYTHM CLIENT // FOUNDATION",
    );
    // Status chips top-right.
    let audio_ok = state.audio.is_some();
    let labels = [
        if audio_ok {
            "AUDIO ONLINE".to_string()
        } else {
            "AUDIO DEGRADED".to_string()
        },
        format!("SKIN {}", state.skin.selected().to_uppercase()),
        format!("{} SONGS", state.songs.len()),
    ];
    let colors = [if audio_ok { SUCCESS } else { DANGER }, CYAN, MUTED];
    let total_w: f32 = labels.iter().map(|l| chip_width(l) + 8.0).sum();
    let mut chip_x = (width - 24.0 - total_w + 8.0).max(224.0);
    for ((label, color), _) in labels.iter().zip(colors.iter()).zip(0..3) {
        chip(cmds, label, chip_x, 18.0, *color);
        chip_x += chip_width(label) + 8.0;
    }

    draw_text(
        cmds,
        "RHYTHM,\nUNCOMPROMISED.",
        72.0,
        108.0,
        34.0,
        TEXT,
        TextAnchor::Left,
    );
    draw_text(
        cmds,
        "COMPACT, INDEPENDENT OSU!-FORMAT CLIENT.",
        72.0,
        202.0,
        11.0,
        MUTED,
        TextAnchor::Left,
    );

    let (x, _, w) = main_menu_list_geometry(width);
    let y0 = 236.0;
    let items = [
        ("PLAY", "Local song library & gameplay", "ENTER"),
        ("IMPORT", "Add .osz beatmaps or .osk skins", "I"),
        ("SKINS", "Switch community skin packages", "K"),
        ("SETTINGS", "Audio, motion & accessibility", "O"),
        ("QUIT", "Close the client gracefully", "ESC"),
    ];
    let focused = state.interaction.focused();
    for (i, (label, desc, key)) in items.iter().enumerate() {
        let y = y0 + i as f32 * 68.0;
        let id = [
            T_MENU_PLAY,
            T_MENU_IMPORT,
            T_MENU_SKINS,
            T_MENU_SETTINGS,
            T_MENU_QUIT,
        ][i];
        let is_focus = focused == Some(id);
        let is_hover = state.interaction.hovered() == Some(id);
        rect(
            cmds,
            x,
            y,
            w,
            58.0,
            if is_focus {
                PANEL_HI
            } else if is_hover {
                PANEL
            } else {
                BG_2
            },
        );
        rect(
            cmds,
            x,
            y,
            if is_focus { 5.0 } else { 2.0 },
            58.0,
            if is_focus { ACCENT } else { BORDER },
        );
        draw_text(
            cmds,
            label,
            x + 22.0,
            y + 12.0,
            20.0,
            if is_focus { ACCENT } else { TEXT },
            TextAnchor::Left,
        );
        draw_text(
            cmds,
            desc,
            x + 22.0,
            y + 38.0,
            10.0,
            MUTED,
            TextAnchor::Left,
        );
        draw_text(
            cmds,
            key,
            x + w - 16.0,
            y + 21.0,
            10.0,
            MUTED,
            TextAnchor::Right,
        );
    }

    // Right information panel.
    let panel_x = (x + w + 48.0).min(width - 420.0).max(x + w + 24.0);
    let panel_w = (width - panel_x - 64.0).max(280.0);
    let panel_y = 130.0;
    let panel_h = (height - panel_y - 76.0).max(260.0);
    panel(cmds, panel_x, panel_y, panel_w, panel_h, PANEL);
    draw_text(
        cmds,
        "CLIENT STATUS",
        panel_x + 22.0,
        panel_y + 18.0,
        12.0,
        ACCENT,
        TextAnchor::Left,
    );
    rect(cmds, panel_x + 22.0, panel_y + 38.0, 60.0, 1.0, ACCENT);

    let info = state.skin.info();
    let lines: Vec<(String, String)> = vec![
        (
            "LIBRARY".into(),
            format!(
                "{} playable maps",
                state.songs.iter().filter(|s| s.playable()).count()
            ),
        ),
        (
            "SKIN".into(),
            format!(
                "{} // v{} // {}",
                info.selected,
                info.version.as_str(),
                info.profile
            ),
        ),
        ("CHAIN".into(), info.chain.join(" → ")),
        (
            "AUDIO".into(),
            match (&state.audio_error, state.audio.is_some()) {
                (_, true) => format!(
                    "device online{}",
                    state
                        .audio
                        .as_ref()
                        .map(|a| format!(" // {}", a.device_name()))
                        .unwrap_or_default()
                ),
                (Some(err), false) => format!("unavailable — {err}"),
                (None, false) => "unavailable — silent mode".to_string(),
            },
        ),
        (
            "MOTION".into(),
            format!(
                "{:?} // {:?}",
                state.motion_config.profile, state.motion_config.reduced_motion
            ),
        ),
        (
            "FRAME".into(),
            format!(
                "{:.1} FPS // p50 {:.2} ms // p99 {:.2} ms",
                state.telemetry.fps, state.telemetry.p50_ms, state.telemetry.p99_ms
            ),
        ),
        (
            "GPU".into(),
            if state.telemetry.adapter.is_empty() {
                "headless/unknown".to_string()
            } else {
                format!(
                    "{} // {} draws",
                    state.telemetry.adapter, state.telemetry.draw_calls
                )
            },
        ),
    ];
    let mut ly = panel_y + 58.0;
    for (k, v) in lines {
        if ly + 42.0 > panel_y + panel_h - 16.0 {
            break;
        }
        draw_text(cmds, &k, panel_x + 22.0, ly, 10.0, MUTED, TextAnchor::Left);
        draw_text(
            cmds,
            &truncate(&v, ((panel_w - 44.0) / 7.2) as usize),
            panel_x + 22.0,
            ly + 15.0,
            12.0,
            TEXT,
            TextAnchor::Left,
        );
        ly += 42.0;
    }

    if let Some(result) = &state.last_result {
        let by = panel_y + panel_h - 92.0;
        rect(cmds, panel_x + 18.0, by, panel_w - 36.0, 70.0, BG_2);
        rect(
            cmds,
            panel_x + 18.0,
            by,
            3.0,
            70.0,
            if result.outcome == nagoya_client_gameplay::SessionState::Passed {
                SUCCESS
            } else {
                DANGER
            },
        );
        draw_text(
            cmds,
            "LAST ATTEMPT",
            panel_x + 32.0,
            by + 10.0,
            10.0,
            MUTED,
            TextAnchor::Left,
        );
        draw_text(
            cmds,
            &result.song_title,
            panel_x + 32.0,
            by + 25.0,
            12.0,
            TEXT,
            TextAnchor::Left,
        );
        draw_text(
            cmds,
            &format!(
                "{:?} // {} // score {}",
                result.outcome, result.grade, result.score
            ),
            panel_x + 32.0,
            by + 45.0,
            11.0,
            if result.outcome == nagoya_client_gameplay::SessionState::Passed {
                SUCCESS
            } else {
                ACCENT
            },
            TextAnchor::Left,
        );
    }
    if !state.status_message.is_empty() {
        let color = if state.status_is_error {
            DANGER
        } else {
            SUCCESS
        };
        draw_text(
            cmds,
            &state.status_message,
            72.0,
            height - 62.0,
            11.0,
            color,
            TextAnchor::Left,
        );
    }
    footer(
        cmds,
        width,
        height,
        "↑↓ NAVIGATE   ENTER SELECT   ESC BACK/EXIT   DROP .OSZ/.OSK TO IMPORT",
    );
}

fn draw_song_select(
    state: &mut ClientState,
    cmds: &mut Vec<DrawCommand>,
    width: f32,
    height: f32,
    _now: i64,
) {
    header(
        cmds,
        width,
        "SONG SELECT",
        "LOCAL LIBRARY // ORIGINAL DIAGNOSTIC + USER IMPORTS",
    );
    let list_x = 64.0;
    let list_w = (width * 0.54).max(360.0);
    let list_y = 176.0;
    // Search bar.
    rect(cmds, 64.0, 96.0, width - 128.0, 46.0, PANEL);
    rect(cmds, 64.0, 141.0, width - 128.0, 1.0, BORDER);
    rect(
        cmds,
        64.0,
        141.0,
        ((state.search.chars().count() as f32 * 14.0) + 110.0).min(width - 128.0),
        2.0,
        CYAN,
    );
    draw_text(cmds, "SEARCH", 78.0, 113.0, 11.0, CYAN, TextAnchor::Left);
    draw_text(
        cmds,
        &format!("{}_", state.search),
        150.0,
        110.0,
        16.0,
        if state.search.is_empty() { MUTED } else { TEXT },
        TextAnchor::Left,
    );
    let filtered = state.filtered_song_indices();
    let visible = song_visible_rows(height);
    let sel_vis = state.selected_visible_index(&filtered);
    let start = song_scroll_start(sel_vis, filtered.len(), visible, state.song_scroll);
    state.song_scroll = start;
    panel(cmds, list_x, list_y, list_w, height - list_y - 76.0, BG_2);
    cmds.push(DrawCommand::PushClip {
        x_px: f64::from(list_x + 8.0),
        y_px: f64::from(list_y + 8.0),
        width_px: f64::from(list_w - 16.0),
        height_px: f64::from(height - list_y - 92.0),
    });
    let hovered = state.interaction.hovered();
    for (row, song_idx) in filtered.iter().enumerate().skip(start).take(visible) {
        let y = list_y + 8.0 + (row - start) as f32 * 56.0;
        let selected = *song_idx == state.selected_song;
        let hover = hovered == Some(T_SONG_ROW_BASE + *song_idx as u64);
        let fill = if selected {
            PANEL_HI
        } else if hover {
            PANEL
        } else {
            BG_2
        };
        rect(cmds, list_x + 10.0, y, list_w - 20.0, 52.0, fill);
        if selected {
            rect(cmds, list_x + 10.0, y, 4.0, 52.0, ACCENT);
        }
        if let Some(song) = state.songs.get(*song_idx) {
            draw_text(
                cmds,
                &truncate(&song.title, 34),
                list_x + 26.0,
                y + 9.0,
                15.0,
                TEXT,
                TextAnchor::Left,
            );
            draw_text(
                cmds,
                &truncate(&format!("{} — {}", song.artist, song.version), 52),
                list_x + 26.0,
                y + 30.0,
                10.0,
                MUTED,
                TextAnchor::Left,
            );
            let status = if song.playable() {
                format!("{} CIRCLES", song.circles)
            } else {
                "UNSUPPORTED OBJECTS".into()
            };
            draw_text(
                cmds,
                &status,
                list_x + list_w - 24.0,
                y + 10.0,
                10.0,
                if song.playable() { CYAN } else { DANGER },
                TextAnchor::Right,
            );
            draw_text(
                cmds,
                &format!(
                    "{}:{:02}",
                    song.length_ms / 1000 / 60,
                    (song.length_ms / 1000) % 60
                ),
                list_x + list_w - 24.0,
                y + 29.0,
                11.0,
                MUTED,
                TextAnchor::Right,
            );
        }
    }
    cmds.push(DrawCommand::PopClip);
    if filtered.is_empty() {
        draw_text(
            cmds,
            "NO MATCHING MAPS",
            list_x + 30.0,
            list_y + 60.0,
            14.0,
            MUTED,
            TextAnchor::Left,
        );
    }
    draw_text(
        cmds,
        &format!("{}/{} MAPS", filtered.len(), state.songs.len()),
        list_x + 14.0,
        height - 88.0,
        10.0,
        MUTED,
        TextAnchor::Left,
    );
    // Scroll indicator.
    if filtered.len() > visible {
        let total_h = (height - list_y - 92.0).max(1.0);
        let thumb_h = (total_h * visible as f32 / filtered.len() as f32).max(24.0);
        let thumb_y = list_y
            + 8.0
            + (total_h - thumb_h) * (start as f32 / (filtered.len() - visible).max(1) as f32);
        rect(cmds, list_x + list_w - 8.0, thumb_y, 3.0, thumb_h, CYAN);
    }

    // Detail panel.
    let panel_x = list_x + list_w + 28.0;
    let panel_w = (width - panel_x - 64.0).max(260.0);
    let panel_y = 160.0;
    let panel_h = (height - panel_y - 76.0).max(240.0);
    panel(cmds, panel_x, panel_y, panel_w, panel_h, PANEL);
    if let Some(song) = state.songs.get(state.selected_song) {
        draw_text(
            cmds,
            "SELECTED MAP",
            panel_x + 24.0,
            panel_y + 20.0,
            11.0,
            ACCENT,
            TextAnchor::Left,
        );
        rect(cmds, panel_x + 24.0, panel_y + 38.0, 52.0, 1.0, ACCENT);
        draw_text(
            cmds,
            &truncate(
                &song.title,
                (((panel_w - 48.0) / (22.0 * 5.0 / 6.0)).floor() as usize).max(12),
            ),
            panel_x + 24.0,
            panel_y + 58.0,
            22.0,
            TEXT,
            TextAnchor::Left,
        );
        draw_text(
            cmds,
            &truncate(&song.artist, 40),
            panel_x + 24.0,
            panel_y + 92.0,
            13.0,
            MUTED,
            TextAnchor::Left,
        );
        draw_text(
            cmds,
            &format!("MAPPED BY {}", truncate(&song.creator, 28).to_uppercase()),
            panel_x + 24.0,
            panel_y + 116.0,
            10.0,
            MUTED,
            TextAnchor::Left,
        );
        let diff_y = panel_y + 148.0;
        chip(
            cmds,
            &format!("{}★", song.version.to_uppercase()),
            panel_x + 24.0,
            diff_y,
            CYAN,
        );
        chip(
            cmds,
            &format!("OD {:.1}", song.od),
            panel_x + 150.0,
            diff_y,
            ACCENT,
        );
        chip(
            cmds,
            &format!("CS {:.1}", song.cs),
            panel_x + 240.0,
            diff_y,
            ACCENT,
        );
        let stats = [
            (
                "OBJECTS",
                format!("{} circles / {} other", song.circles, song.non_circles),
            ),
            (
                "LENGTH",
                format!(
                    "{}:{:02}",
                    song.length_ms / 1000 / 60,
                    (song.length_ms / 1000) % 60
                ),
            ),
            (
                "MODE",
                if song.mode == 0 {
                    "osu!standard".into()
                } else {
                    format!("mode {}", song.mode)
                },
            ),
            ("AUDIO", song.audio_filename.clone()),
        ];
        let mut sy = diff_y + 46.0;
        for (k, v) in stats {
            draw_text(cmds, k, panel_x + 24.0, sy, 10.0, MUTED, TextAnchor::Left);
            draw_text(
                cmds,
                &truncate(&v, ((panel_w - 48.0) / 7.4) as usize),
                panel_x + 24.0,
                sy + 14.0,
                12.0,
                TEXT,
                TextAnchor::Left,
            );
            sy += 38.0;
        }
        if !song.playable() {
            rect(
                cmds,
                panel_x + 20.0,
                sy,
                panel_w - 40.0,
                46.0,
                [54, 24, 28, 255],
            );
            draw_text(
                cmds,
                "THIS MAP CONTAINS SLIDERS/SPINNERS NOT YET COMPILED",
                panel_x + 30.0,
                sy + 17.0,
                10.0,
                DANGER,
                TextAnchor::Left,
            );
        } else {
            draw_text(
                cmds,
                &format!("SKIN CHAIN: {}", state.skin.info().chain.join(" > ")),
                panel_x + 24.0,
                panel_y + panel_h - 150.0,
                10.0,
                MUTED,
                TextAnchor::Left,
            );
        }
        let pb = (panel_x + 24.0, height - 126.0, panel_w - 48.0, 50.0);
        button(
            cmds,
            pb,
            if song.playable() {
                "PLAY MAP   [ENTER]"
            } else {
                "UNPLAYABLE"
            },
            song.playable(),
            state.interaction.focused() == Some(T_SONGSELECT_PLAY),
        );
    }
    button(
        cmds,
        (64.0, height - 86.0, 150.0, 34.0),
        "BACK  [ESC]",
        false,
        state.interaction.focused() == Some(T_SONGSELECT_BACK),
    );
    if !state.status_message.is_empty() {
        let color = if state.status_is_error {
            DANGER
        } else {
            SUCCESS
        };
        draw_text(
            cmds,
            &state.status_message,
            230.0,
            height - 46.0,
            11.0,
            color,
            TextAnchor::Left,
        );
    }
    footer(
        cmds,
        width,
        height,
        "TYPE TO SEARCH   ↑↓ SELECT   ENTER PLAY   BACKSPACE CLEAR   ESC BACK",
    );
}

fn draw_skins(
    state: &mut ClientState,
    cmds: &mut Vec<DrawCommand>,
    width: f32,
    height: f32,
    _now: i64,
) {
    header(
        cmds,
        width,
        "SKINS",
        "COMMUNITY PACKAGES VIA COMPATIBILITY CONTRACTS // ORIGINAL DEFAULT",
    );
    let list_x = 64.0;
    let list_w = (width * 0.42).max(280.0);
    let y0 = 168.0;
    let row_h = 50.0;
    let max_rows = (((height - y0 - 90.0) / row_h).floor() as isize).max(1) as usize;
    panel(cmds, list_x, 98.0, list_w, height - 98.0 - 76.0, BG_2);
    draw_text(
        cmds,
        "AVAILABLE SKINS",
        list_x + 18.0,
        112.0,
        11.0,
        ACCENT,
        TextAnchor::Left,
    );
    let focused = state.interaction.focused();
    for (i, name) in state.skins.iter().enumerate().take(max_rows) {
        let y = y0 + i as f32 * row_h;
        let id = T_SKINS_ROW_BASE + i as u64;
        let active = *name == state.settings.selected_skin;
        let sel = state.selected_skin_index == i;
        let fill = if sel || focused == Some(id) {
            PANEL_HI
        } else {
            PANEL
        };
        rect(cmds, list_x + 12.0, y, list_w - 24.0, 44.0, fill);
        if sel {
            rect(cmds, list_x + 12.0, y, 4.0, 44.0, ACCENT);
        }
        let display = if name == "default" {
            "ORIGINAL DEFAULT (GENERATED)"
        } else {
            name.as_str()
        };
        draw_text(
            cmds,
            &truncate(display, 34),
            list_x + 28.0,
            y + 9.0,
            13.0,
            TEXT,
            TextAnchor::Left,
        );
        draw_text(
            cmds,
            if active {
                "ACTIVE"
            } else if name == "default" {
                "BUILT-IN"
            } else {
                "IMPORTED"
            },
            list_x + 28.0,
            y + 27.0,
            9.0,
            if active { SUCCESS } else { MUTED },
            TextAnchor::Left,
        );
    }
    // Preview panel.
    let panel_x = list_x + list_w + 28.0;
    let panel_w = (width - panel_x - 64.0).max(280.0);
    let panel_y = 98.0;
    let panel_h = height - panel_y - 76.0;
    panel(cmds, panel_x, panel_y, panel_w, panel_h, PANEL);
    draw_text(
        cmds,
        "ACTIVE SKIN",
        panel_x + 24.0,
        panel_y + 18.0,
        11.0,
        ACCENT,
        TextAnchor::Left,
    );
    let info = state.skin.info();
    draw_text(
        cmds,
        &truncate(&info.selected, 32),
        panel_x + 24.0,
        panel_y + 40.0,
        20.0,
        TEXT,
        TextAnchor::Left,
    );
    draw_text(
        cmds,
        &format!(
            "v{} // {} // gen {} // {} colours // {} diagnostics",
            info.version.as_str(),
            info.profile,
            state.skin.generation(),
            info.combo_colors,
            info.diagnostics
        ),
        panel_x + 24.0,
        panel_y + 70.0,
        11.0,
        MUTED,
        TextAnchor::Left,
    );
    draw_text(
        cmds,
        &format!("SPINNER FAMILY: {:?}", state.skin.spinner_style()),
        panel_x + 24.0,
        panel_y + 86.0,
        10.0,
        MUTED,
        TextAnchor::Left,
    );
    // Live texture preview from the actual resolver/GPU texture source.
    let preview_x = panel_x + panel_w / 2.0;
    let preview_y = panel_y + 210.0f32.min(panel_h * 0.44);
    rect(
        cmds,
        panel_x + 22.0,
        preview_y - 96.0,
        panel_w - 44.0,
        192.0,
        BG_2,
    );
    if let Some(circle) = state.skin.texture_handle_for(&hitcircle_id()) {
        let scale = texture_scale(132.0, 128.0, &circle);
        cmds.push(DrawCommand::Sprite {
            texture: circle,
            x_px: f64::from(preview_x),
            y_px: f64::from(preview_y),
            scale: f64::from(scale),
            rotation_rad: 0.0,
            tint: [242, 184, 75, 255],
        });
    }
    if let Some(approach) = state.skin.texture_handle_for(&AssetId::new(
        nagoya_domain::Ruleset::Osu,
        nagoya_client_skin::registry::Category::Gameplay,
        "approachcircle",
    )) {
        let scale = texture_scale(176.0, 128.0, &approach);
        cmds.push(DrawCommand::Sprite {
            texture: approach,
            x_px: f64::from(preview_x),
            y_px: f64::from(preview_y),
            scale: f64::from(scale),
            rotation_rad: 0.0,
            tint: [92, 200, 215, 200],
        });
    }
    if let Some(cursor) = state.skin.texture_handle_for(&cursor_id()) {
        let scale = texture_scale(48.0, 64.0, &cursor);
        cmds.push(DrawCommand::Sprite {
            texture: cursor,
            x_px: f64::from(preview_x + 120.0),
            y_px: f64::from(preview_y + 70.0),
            scale: f64::from(scale),
            rotation_rad: 0.0,
            tint: [255, 255, 255, 255],
        });
    }
    // Combo colour swatches.
    let mut sx = panel_x + 24.0;
    let sy = preview_y + 116.0;
    draw_text(
        cmds,
        "COMBO PALETTE",
        panel_x + 24.0,
        sy - 22.0,
        10.0,
        MUTED,
        TextAnchor::Left,
    );
    for i in 0..8 {
        let c = nagoya_client_skin::config::combo_color(state.skin.config(), i);
        if i >= 4 && c == nagoya_client_skin::config::combo_color(state.skin.config(), i % 4) {
            // Still draw all available configured slots; simple deterministic bar.
        }
        let _ = c;
        let color = [c.r, c.g, c.b, 255];
        rect(cmds, sx, sy, 28.0, 14.0, color);
        sx += 34.0;
        if sx + 28.0 > panel_x + panel_w - 24.0 {
            break;
        }
    }
    let stats = state.skin.cache_stats();
    let mut diag_vec: Vec<String> = state.skin.diagnostics().to_vec();
    diag_vec.extend(state.skin.beatmap_diagnostics().into_iter().take(2));
    let diag_text = if diag_vec.is_empty() {
        "No warnings in active skin configuration.".to_string()
    } else {
        diag_vec.join(" | ")
    };
    draw_text(
        cmds,
        &truncate(&diag_text, ((panel_w - 48.0) / 6.8) as usize),
        panel_x + 24.0,
        sy + 34.0,
        10.0,
        if state.skin.diagnostics().is_empty() {
            MUTED
        } else {
            ACCENT
        },
        TextAnchor::Left,
    );
    draw_text(
        cmds,
        &format!(
            "CACHE: tex hit {} / miss {} // decode hit {} / miss {} // gpu {}",
            stats.texture_hits,
            stats.texture_misses,
            stats.decode_hits,
            stats.decode_misses,
            state.telemetry.gpu_uploads
        ),
        panel_x + 24.0,
        panel_y + panel_h - 34.0,
        10.0,
        MUTED,
        TextAnchor::Left,
    );
    if !state.status_message.is_empty() {
        let color = if state.status_is_error {
            DANGER
        } else {
            SUCCESS
        };
        draw_text(
            cmds,
            &state.status_message,
            64.0,
            height - 64.0,
            11.0,
            color,
            TextAnchor::Left,
        );
    }
    button(
        cmds,
        (64.0, height - 86.0, 150.0, 34.0),
        "BACK  [ESC]",
        false,
        state.interaction.focused() == Some(T_SKINS_BACK),
    );
    footer(
        cmds,
        width,
        height,
        "↑↓ SELECT SKIN   ENTER APPLY (ATOMIC SWITCH)   ESC BACK   DROP .OSK TO IMPORT",
    );
}

fn setting_labels(state: &ClientState) -> Vec<(String, String, f32)> {
    let s = &state.settings;
    let profile_cycle = s.skin_profile.to_uppercase();
    vec![
        (
            "MASTER VOLUME".into(),
            format!("{:>3}%", (s.master_volume * 100.0).round()),
            s.master_volume,
        ),
        (
            "MUSIC VOLUME".into(),
            format!("{:>3}%", (s.music_volume * 100.0).round()),
            s.music_volume,
        ),
        (
            "EFFECTS VOLUME".into(),
            format!("{:>3}%", (s.effects_volume * 100.0).round()),
            s.effects_volume,
        ),
        (
            "AUDIO OFFSET".into(),
            format!("{:+} ms", s.audio_offset_ms),
            ((s.audio_offset_ms + 250) as f32 / 500.0).clamp(0.0, 1.0),
        ),
        (
            "UI SCALE".into(),
            format!("{:.2}×", s.ui_scale),
            ((s.ui_scale - 0.75) / 1.25).clamp(0.0, 1.0),
        ),
        (
            "SKIN RESOLUTION".into(),
            if s.high_resolution {
                "HD PREFERRED (@2x)".into()
            } else {
                "SD ONLY".into()
            },
            if s.high_resolution { 1.0 } else { 0.0 },
        ),
        (
            "BEATMAP SKIN TEXTURES".into(),
            if s.beatmap_skins {
                "ON".into()
            } else {
                "OFF".into()
            },
            if s.beatmap_skins { 1.0 } else { 0.0 },
        ),
        (
            "BEATMAP COLOURS".into(),
            if s.beatmap_colours {
                "ON".into()
            } else {
                "OFF".into()
            },
            if s.beatmap_colours { 1.0 } else { 0.0 },
        ),
        (
            "BEATMAP HITSOUNDS".into(),
            if s.beatmap_hitsounds {
                "ON".into()
            } else {
                "OFF".into()
            },
            if s.beatmap_hitsounds { 1.0 } else { 0.0 },
        ),
        ("SKIN PROFILE".into(), profile_cycle, 0.0),
        (
            "MOTION PROFILE".into(),
            format!("{:?}", state.motion_config.profile).to_uppercase(),
            0.0,
        ),
        (
            "REDUCED MOTION / FLASH".into(),
            format!(
                "{:?} / {}",
                state.motion_config.reduced_motion,
                if state.motion_config.flash_suppression {
                    "SUPPRESS"
                } else {
                    "ALLOW"
                }
            ),
            0.0,
        ),
    ]
}

fn draw_settings(
    state: &mut ClientState,
    cmds: &mut Vec<DrawCommand>,
    width: f32,
    height: f32,
    _now: i64,
) {
    header(
        cmds,
        width,
        "SETTINGS",
        "PERSISTED ATOMICALLY // LIVE-APPLIED WHERE SAFE",
    );
    let x = 64.0;
    let w = (width * 0.68).clamp(420.0, 860.0);
    let y0 = 152.0;
    let row_h = 34.0;
    let rows = setting_labels(state);
    let focused = state.interaction.focused();
    panel(
        cmds,
        x - 12.0,
        108.0,
        w + 24.0,
        height - 108.0 - 76.0,
        PANEL,
    );
    for (i, (label, value, fraction)) in rows.iter().enumerate().take(settings_rows()) {
        let y = y0 + i as f32 * row_h;
        let id = T_SETTINGS_ROW_BASE + i as u64;
        let sel = focused == Some(id) || state.settings_index == i;
        if sel {
            rect(cmds, x, y, w, 31.0, PANEL_HI);
            rect(cmds, x, y, 3.0, 31.0, ACCENT);
        }
        draw_text(
            cmds,
            label,
            x + 14.0,
            y + 10.0,
            12.0,
            if sel { TEXT } else { MUTED },
            TextAnchor::Left,
        );
        if i < 5 {
            let bar_x = x + w * 0.52;
            let bar_w = w * 0.22;
            bar(
                cmds,
                bar_x,
                y + 13.0,
                bar_w,
                6.0,
                *fraction,
                if sel { ACCENT } else { CYAN },
            );
        }
        draw_text(
            cmds,
            value,
            x + w - 16.0,
            y + 9.0,
            12.0,
            if sel { ACCENT } else { TEXT },
            TextAnchor::Right,
        );
    }
    draw_text(
        cmds,
        &truncate(
            &format!(
                "DATA DIR: {} // MOTION {} // AUDIO {}",
                state.paths.root.display(),
                format!("{:?}", state.motion_config.profile).to_uppercase(),
                if state.audio.is_some() {
                    "ONLINE"
                } else {
                    "DEGRADED"
                }
            ),
            ((width - 300.0) / 6.0) as usize,
        ),
        230.0,
        height - 78.0,
        10.0,
        MUTED,
        TextAnchor::Left,
    );
    button(
        cmds,
        (64.0, height - 86.0, 150.0, 34.0),
        "BACK  [ESC]",
        false,
        focused == Some(T_SETTINGS_BACK),
    );
    footer(
        cmds,
        width,
        height,
        "↑↓ SELECT   ←→ ADJUST   ENTER CYCLE/TOGGLE   ESC BACK   CHANGES SAVE AUTOMATICALLY",
    );
}

fn draw_import(
    state: &mut ClientState,
    cmds: &mut Vec<DrawCommand>,
    width: f32,
    height: f32,
    _now: i64,
) {
    header(
        cmds,
        width,
        "IMPORT",
        "LOCAL USER CONTENT // .OSZ BEATMAPS, .OSU FILES, .OSK SKINS",
    );
    let x = 64.0;
    let w = (width - 128.0).max(400.0);
    draw_text(
        cmds,
        "DROP A .OSZ BEATMAP, .OSU FILE OR .OSK SKIN ANYWHERE IN THIS WINDOW,",
        x,
        112.0,
        13.0,
        TEXT,
        TextAnchor::Left,
    );
    draw_text(
        cmds,
        "OR TYPE ITS LOCAL FILE/FOLDER PATH BELOW.",
        x,
        132.0,
        13.0,
        MUTED,
        TextAnchor::Left,
    );
    draw_text(cmds, "PATH", x, 166.0, 10.0, CYAN, TextAnchor::Left);
    rect(cmds, x, 182.0, w, 48.0, PANEL);
    rect(cmds, x, 230.0, w, 1.0, BORDER);
    rect(
        cmds,
        x,
        230.0,
        (state.import_input.chars().count() as f32 * 8.5 + 20.0).min(w),
        2.0,
        CYAN,
    );
    draw_text(
        cmds,
        &format!(
            "{}_",
            truncate(&state.import_input, ((w - 32.0) / 8.5) as usize)
        ),
        x + 14.0,
        197.0,
        14.0,
        TEXT,
        TextAnchor::Left,
    );
    button(
        cmds,
        (64.0, 244.0, 180.0, 42.0),
        "IMPORT  [ENTER]",
        true,
        state.interaction.focused() == Some(T_IMPORT_GO),
    );
    // Recent status / diagnostics.
    let panel_y = 316.0;
    let panel_h = (height - panel_y - 82.0).max(120.0);
    panel(cmds, x, panel_y, w, panel_h, PANEL);
    draw_text(
        cmds,
        "IMPORT REPORT",
        x + 20.0,
        panel_y + 16.0,
        11.0,
        ACCENT,
        TextAnchor::Left,
    );
    let color = if state.status_is_error {
        DANGER
    } else {
        SUCCESS
    };
    draw_text(
        cmds,
        &truncate(&state.status_message, ((w - 40.0) / 7.0) as usize),
        x + 20.0,
        panel_y + 44.0,
        12.0,
        color,
        TextAnchor::Left,
    );
    // Startup/load warnings stay visible on the import report screen.
    for (i, warning) in state.warnings.iter().take(2).enumerate() {
        draw_text(
            cmds,
            &truncate(warning, ((w - 40.0) / 7.0) as usize),
            x + 20.0,
            panel_y + 64.0 + i as f32 * 16.0,
            10.0,
            ACCENT,
            TextAnchor::Left,
        );
    }
    let info = vec![
        format!(
            "LIBRARY: {} songs ({} playable)",
            state.songs.len(),
            state.songs.iter().filter(|s| s.playable()).count()
        ),
        format!(
            "SKINS: {} available // active {}",
            state.skins.len(),
            state.skin.selected()
        ),
        format!("STORE: {}", state.paths.library_dir.display()),
        "SAFETY: bounded ZIP extraction, path traversal/symlink/bomb rejection,".to_string(),
        "corrupt assets diagnosed, original assets never redistributed.".to_string(),
    ];
    let mut ly = panel_y + 78.0;
    for line in info {
        if ly > panel_y + panel_h - 16.0 {
            break;
        }
        draw_text(
            cmds,
            &truncate(&line, ((w - 40.0) / 7.0) as usize),
            x + 20.0,
            ly,
            10.0,
            MUTED,
            TextAnchor::Left,
        );
        ly += 18.0;
    }
    for (i, diag) in state.library_diagnostics.iter().take(3).enumerate() {
        draw_text(
            cmds,
            &truncate(diag, ((w - 40.0) / 7.0) as usize),
            x + 20.0,
            panel_y + 78.0 + (i as f32 + 5.0) * 18.0,
            10.0,
            DANGER,
            TextAnchor::Left,
        );
    }
    button(
        cmds,
        (64.0, height - 86.0, 150.0, 34.0),
        "BACK  [ESC]",
        false,
        state.interaction.focused() == Some(T_IMPORT_BACK),
    );
    footer(
        cmds,
        width,
        height,
        "TYPE PATH   ENTER IMPORT   BACKSPACE DELETE   ESC BACK",
    );
}

#[allow(clippy::too_many_lines)]
fn draw_gameplay(
    state: &mut ClientState,
    cmds: &mut Vec<DrawCommand>,
    width: f32,
    height: f32,
    now_ns: i64,
    motion: &nagoya_client_motion::MotionSnapshot,
) {
    let Some(gp) = state.gameplay.as_ref() else {
        draw_text(
            cmds,
            "NO ACTIVE SESSION",
            64.0,
            120.0,
            18.0,
            DANGER,
            TextAnchor::Left,
        );
        return;
    };
    let (px, py, pw, ph) = playfield_rect(width, height);
    // Top HUD.
    rect(cmds, 0.0, 0.0, width, 72.0, BG_2);
    rect(cmds, 0.0, 72.0, width, 1.0, BORDER);
    draw_text(cmds, "NAGOYA", 44.0, 18.0, 20.0, ACCENT, TextAnchor::Left);
    draw_text(
        cmds,
        &truncate(&gp.song.title, 34).to_uppercase(),
        44.0,
        44.0,
        10.0,
        MUTED,
        TextAnchor::Left,
    );
    let snapshot = gp.render_snapshot(now_ns);
    // Score/accuracy/combo.
    draw_text(
        cmds,
        "SCORE",
        width / 2.0 - 170.0,
        16.0,
        10.0,
        MUTED,
        TextAnchor::Center,
    );
    draw_text(
        cmds,
        &format!("{:08}", snapshot.score),
        width / 2.0 - 170.0,
        34.0,
        22.0,
        TEXT,
        TextAnchor::Center,
    );
    let accuracy_pm = state.hud_accuracy_pm();
    draw_text(
        cmds,
        "ACCURACY",
        width / 2.0,
        16.0,
        10.0,
        MUTED,
        TextAnchor::Center,
    );
    draw_text(
        cmds,
        &format!("{:.2}%", f64::from(accuracy_pm) / 10.0),
        width / 2.0,
        34.0,
        22.0,
        CYAN,
        TextAnchor::Center,
    );
    draw_text(
        cmds,
        "COMBO",
        width / 2.0 + 170.0,
        16.0,
        10.0,
        MUTED,
        TextAnchor::Center,
    );
    draw_text(
        cmds,
        &format!("{}x", snapshot.combo),
        width / 2.0 + 170.0,
        34.0,
        22.0,
        if snapshot.combo > 0 { ACCENT } else { MUTED },
        TextAnchor::Center,
    );
    // Audio status chip.
    let audio_label = if state.audio.is_some() {
        "AUDIO ONLINE"
    } else {
        "AUDIO OFFLINE"
    };
    chip(
        cmds,
        audio_label,
        width - 168.0,
        18.0,
        if state.audio.is_some() {
            SUCCESS
        } else {
            DANGER
        },
    );

    // Playfield frame.
    panel(cmds, px - 8.0, py - 8.0, pw + 16.0, ph + 16.0, BG_2);
    rect(cmds, px, py, pw, ph, [12, 17, 26, 255]);
    // Subtle grid lines (original composition aid, low contrast).
    for i in 1..4 {
        let gx = px + pw * i as f32 / 4.0;
        rect(cmds, gx, py, 1.0, ph, [20, 29, 43, 255]);
    }
    for i in 1..3 {
        let gy = py + ph * i as f32 / 3.0;
        rect(cmds, px, gy, pw, 1.0, [20, 29, 43, 255]);
    }

    // Gameplay sprites from the active skin through the deterministic mapper.
    let cfg = state.skin.config().clone();
    let presentation_time = gp.beatmap_time_at(now_ns);
    let obj_times: Vec<i64> = gp.playable.circles.iter().map(|c| c.time_ns).collect();
    let mut visible_snapshot = snapshot.clone();
    visible_snapshot.circles = snapshot
        .circles
        .iter()
        .enumerate()
        .filter_map(|(i, c)| {
            let obj_t = *obj_times.get(i)?;
            let show = match c.state {
                CircleVisualState::Pending => {
                    presentation_time >= obj_t - 1_500_000_000
                        && presentation_time <= obj_t + 180_000_000
                }
                CircleVisualState::Hit => presentation_time <= obj_t + 230_000_000,
                CircleVisualState::Missed => presentation_time <= obj_t + 260_000_000,
            };
            if show {
                Some(*c)
            } else {
                None
            }
        })
        .collect();
    let mut mapper = SnapshotMapper::new();
    let mapped = mapper.map(&visible_snapshot, state.skin.resolver(), &cfg);
    let scale = pw / 512.0;
    cmds.push(DrawCommand::PushTransform {
        translate_x: f64::from(px),
        translate_y: f64::from(py),
        scale: f64::from(scale),
        rotation_rad: 0.0,
    });
    for cmd in mapped {
        if !matches!(cmd, DrawCommand::Clear { .. }) {
            cmds.push(cmd);
        }
    }
    // Cursor sprite from skin (or fallback diamond).
    if let Some(cursor) = state.skin.texture_handle_for(&cursor_id()) {
        let base_scale = texture_scale(34.0, 64.0, &cursor) * motion.cursor_scale as f32;
        cmds.push(DrawCommand::Sprite {
            texture: cursor,
            x_px: gp.cursor_px.0,
            y_px: gp.cursor_px.1,
            scale: f64::from(base_scale),
            rotation_rad: 0.0,
            tint: [255, 255, 255, 255],
        });
    }
    cmds.push(DrawCommand::PopTransform);

    // Judgement popups from motion core (scaled text over playfield top).
    for (_id, label, popup_scale, alpha) in &motion.popups {
        let a = (alpha * 255.0).round().clamp(0.0, 255.0) as u8;
        draw_text(
            cmds,
            label,
            px + pw / 2.0,
            py + ph * 0.22,
            22.0 * *popup_scale as f32,
            [255, 224, 120, a],
            TextAnchor::Center,
        );
    }
    // Hitsound/debug indicator subtle.
    let total = gp.playable.circles.len() as u32;
    let judged: u32 = state.hud_counts.iter().sum();
    let progress = if total > 0 {
        judged as f32 / total as f32
    } else {
        0.0
    };
    bar(cmds, px, height - 46.0, pw, 5.0, progress, ACCENT);
    draw_text(
        cmds,
        &format!("{} / {} OBJECTS", judged, total),
        px,
        height - 34.0,
        10.0,
        MUTED,
        TextAnchor::Left,
    );
    draw_text(
        cmds,
        &format!(
            "SKIN {} // {} HIT // {}",
            state.skin.selected().to_uppercase(),
            state
                .gameplay
                .as_ref()
                .and_then(|g| g.last_hitsound_info().map(str::to_string))
                .unwrap_or_else(|| "waiting".into())
                .to_uppercase(),
            gp.audio_status.to_uppercase()
        ),
        px + pw,
        height - 34.0,
        10.0,
        MUTED,
        TextAnchor::Right,
    );

    // Pause overlay driven by the shared motion overlay machine.
    let paused = state
        .gameplay
        .as_ref()
        .map(|g| g.is_paused())
        .unwrap_or(false);
    if let Some((_, _, opacity)) = motion
        .overlays
        .iter()
        .find(|(id, st, _)| *id == 1 && *st != OverlayState::Closed)
        .copied()
    {
        rect(
            cmds,
            0.0,
            72.0,
            width,
            height - 72.0,
            [4, 7, 12, (opacity * 210.0).round().clamp(0.0, 230.0) as u8],
        );
        let (bx, by, bw, bh) = pause_panel_rect(width, height);
        let scaled_h = bh * (0.92 + 0.08 * opacity as f32);
        let by = by + (bh - scaled_h) / 2.0;
        panel(cmds, bx, by, bw, scaled_h, PANEL);
        rect(cmds, bx, by, bw, 4.0, ACCENT);
        draw_text(
            cmds,
            if state.auto_paused {
                "AUTO-PAUSED"
            } else {
                "PAUSED"
            },
            bx + bw / 2.0,
            by + 26.0,
            26.0,
            ACCENT,
            TextAnchor::Center,
        );
        draw_text(
            cmds,
            if state.auto_paused {
                "FOCUS LOST — INPUT CLEARED"
            } else {
                "SESSION FROZEN // INPUT RELEASED"
            },
            bx + bw / 2.0,
            by + 60.0,
            10.0,
            MUTED,
            TextAnchor::Center,
        );
        let focused = state.interaction.focused();
        let buttons = [
            (T_PAUSE_RESUME, "RESUME   [ESC]"),
            (T_PAUSE_RETRY, "RETRY ATTEMPT"),
            (T_PAUSE_QUIT, "QUIT TO RESULTS"),
            (T_PAUSE_RELOAD_SKIN, "RELOAD SKIN (DEFER)"),
        ];
        for (i, (id, label)) in buttons.iter().enumerate() {
            let y = by + scaled_h - 248.0 + i as f32 * 54.0;
            button(
                cmds,
                (bx + 24.0, y, bw - 48.0, 44.0),
                label,
                i == 0,
                focused == Some(*id),
            );
        }
        if paused {
            draw_text(
                cmds,
                "CTRL+ALT+SHIFT+S QUEUES A DEFERRED SKIN RELOAD",
                bx + bw / 2.0,
                by + scaled_h - 18.0,
                9.0,
                MUTED,
                TextAnchor::Center,
            );
        }
    }
}

fn draw_results(
    state: &mut ClientState,
    cmds: &mut Vec<DrawCommand>,
    width: f32,
    height: f32,
    _now: i64,
) {
    header(
        cmds,
        width,
        "RESULTS",
        "DETERMINISTIC SESSION SUMMARY // NATIVE REPLAY VERIFIED",
    );
    let Some(result) = state.last_result.clone() else {
        draw_text(
            cmds,
            "NO RESULT AVAILABLE",
            64.0,
            120.0,
            16.0,
            MUTED,
            TextAnchor::Left,
        );
        return;
    };
    let passed = result.outcome == nagoya_client_gameplay::SessionState::Passed;
    let cx = width / 2.0;
    let panel_w = 860.0f32.min(width - 96.0);
    let px = cx - panel_w / 2.0;
    let py = 100.0;
    panel(cmds, px, py, panel_w, height - py - 138.0, PANEL);
    rect(
        cmds,
        px,
        py,
        panel_w,
        4.0,
        if passed { SUCCESS } else { DANGER },
    );
    draw_text(
        cmds,
        &truncate(&result.song_title, 46),
        cx,
        py + 26.0,
        22.0,
        TEXT,
        TextAnchor::Center,
    );
    draw_text(
        cmds,
        &format!(
            "{} // {:?} // NATIVE PROFILE",
            result.song_version, result.outcome
        ),
        cx,
        py + 58.0,
        11.0,
        MUTED,
        TextAnchor::Center,
    );
    // Grade block.
    let grade_color = if passed { ACCENT } else { DANGER };
    rect(cmds, cx - 58.0, py + 86.0, 116.0, 116.0, BG_2);
    rect(cmds, cx - 58.0, py + 86.0, 116.0, 3.0, grade_color);
    draw_text(
        cmds,
        &result.grade,
        cx,
        py + 110.0,
        64.0,
        grade_color,
        TextAnchor::Center,
    );
    draw_text(
        cmds,
        "SCORE",
        cx,
        py + 222.0,
        11.0,
        MUTED,
        TextAnchor::Center,
    );
    draw_text(
        cmds,
        &format!("{:09}", result.score),
        cx,
        py + 242.0,
        34.0,
        TEXT,
        TextAnchor::Center,
    );
    draw_text(
        cmds,
        &format!(
            "ACCURACY {:.2}%   //   MAX COMBO {}x   //   CANONICAL {}",
            f64::from(result.accuracy_pm) / 10.0,
            result.max_combo,
            &result.canonical_hash_hex[..16]
        ),
        cx,
        py + 292.0,
        11.0,
        CYAN,
        TextAnchor::Center,
    );
    // Counts.
    let labels = ["GREAT", "OK", "MEH", "MISS"];
    let colors = [SUCCESS, CYAN, ACCENT, DANGER];
    let box_w = (panel_w - 100.0) / 4.0;
    for i in 0..4 {
        let bx = px + 28.0 + i as f32 * box_w;
        let by = py + 330.0;
        rect(cmds, bx, by, box_w - 14.0, 78.0, BG_2);
        rect(cmds, bx, by, box_w - 14.0, 2.0, colors[i]);
        draw_text(
            cmds,
            labels[i],
            bx + (box_w - 14.0) / 2.0,
            by + 14.0,
            10.0,
            MUTED,
            TextAnchor::Center,
        );
        draw_text(
            cmds,
            &result.counts[i].to_string(),
            bx + (box_w - 14.0) / 2.0,
            by + 34.0,
            26.0,
            colors[i],
            TextAnchor::Center,
        );
    }
    // Replay verification row.
    let replay_y = py + 432.0;
    let verified = result.replay_verified == Some(true);
    rect(cmds, px + 28.0, replay_y, panel_w - 56.0, 56.0, BG_2);
    rect(
        cmds,
        px + 28.0,
        replay_y,
        3.0,
        56.0,
        if verified { SUCCESS } else { DANGER },
    );
    draw_text(
        cmds,
        if verified {
            "NATIVE REPLAY VERIFIED — CANONICAL HASH MATCH"
        } else {
            "REPLAY NOT VERIFIED OR UNAVAILABLE"
        },
        px + 44.0,
        replay_y + 12.0,
        12.0,
        if verified { SUCCESS } else { DANGER },
        TextAnchor::Left,
    );
    draw_text(
        cmds,
        &format!(
            "{}   //   {} judgements",
            result
                .replay_path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "not saved".into()),
            result.event_count
        ),
        px + 44.0,
        replay_y + 32.0,
        10.0,
        MUTED,
        TextAnchor::Left,
    );
    // Toast/last input error if session Invalid.
    if result.outcome == nagoya_client_gameplay::SessionState::Invalid {
        draw_text(
            cmds,
            "SESSION INVALIDATED BY INPUT QUEUE OVERFLOW — NOT SUBMITTABLE",
            cx,
            py + 500.0,
            11.0,
            DANGER,
            TextAnchor::Center,
        );
    }
    let bx = width / 2.0 - 330.0;
    let y = height - 122.0;
    let focused = state.interaction.focused();
    button(
        cmds,
        (bx, y, 200.0, 46.0),
        "RETRY  [R]",
        true,
        focused == Some(T_RESULTS_RETRY),
    );
    button(
        cmds,
        (bx + 220.0, y, 200.0, 46.0),
        "SONG SELECT",
        false,
        focused == Some(T_RESULTS_SONGSELECT),
    );
    button(
        cmds,
        (bx + 440.0, y, 200.0, 46.0),
        "MAIN MENU",
        false,
        focused == Some(T_RESULTS_MAIN),
    );
    footer(
        cmds,
        width,
        height,
        "←→ SELECT   ENTER ACTIVATE   R RETRY   ESC SONG SELECT",
    );
}

fn truncate(s: &str, max_chars: usize) -> String {
    let max_chars = max_chars.max(4);
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(3)).collect();
        out.push_str("...");
        out
    }
}
