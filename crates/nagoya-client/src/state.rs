//! Client application state: screens, library, skins, settings, gameplay,
//! audio and shared motion/interaction integration.

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;

use nagoya_client_audio::AudioEngine;
use nagoya_client_gameplay::{CanonicalEvent, HitResult, SessionState};
use nagoya_client_input::interaction::{
    FeedbackKind, InteractionConfig, InteractionRouter, UiAction, UiEvent,
};
use nagoya_client_motion::persistence::MotionConfigStore;
use nagoya_client_motion::{FrontendProfile, MotionConfig, MotionCore, ReducedMotion};
use nagoya_client_render::{FrameTimeRecorder, GpuFrameStats};

use crate::gameplay::{is_terminal_state, result_label, GameplayState};
use crate::library::{
    ensure_diagnostic_content, import_beatmap_path, import_skin_path, list_available_skins,
    load_song_bundle, scan_library, SongEntry,
};
use crate::settings::{load_settings, next_skin_profile, save_settings, ClientPaths, Settings};
use crate::skin_runtime::SkinRuntime;
use crate::ui;

/// Top-level screens of the original client.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Screen {
    /// Main menu.
    MainMenu,
    /// Song library/selection.
    SongSelect,
    /// Skin selector/preview.
    Skins,
    /// Settings/accessibility/audio.
    Settings,
    /// Local content import.
    Import,
    /// Gameplay.
    Gameplay,
    /// Results.
    Results,
}

impl Screen {
    /// Stable numeric id for motion transitions.
    pub fn motion_id(self) -> u64 {
        match self {
            Screen::MainMenu => 1,
            Screen::SongSelect => 2,
            Screen::Skins => 3,
            Screen::Settings => 4,
            Screen::Import => 5,
            Screen::Gameplay => 6,
            Screen::Results => 7,
        }
    }
}

/// Keyboard keys understood by the client shell.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ClientKey {
    /// Up arrow.
    Up,
    /// Down arrow.
    Down,
    /// Left arrow.
    Left,
    /// Right arrow.
    Right,
    /// Enter/Return.
    Enter,
    /// Escape.
    Escape,
    /// Backspace.
    Backspace,
    /// Tab.
    Tab,
    /// Printable character.
    Char(char),
    /// Z gameplay key.
    Z,
    /// X gameplay key.
    X,
    /// Space bar.
    Space,
}

/// Modifier state snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct KeyMods {
    /// Control key held.
    pub control: bool,
    /// Alt/Option key held.
    pub alt: bool,
    /// Shift key held.
    pub shift: bool,
    /// Super/Command key held.
    pub super_key: bool,
}

/// UI performance telemetry shown in menus/diagnostics.
#[derive(Debug, Clone, Default)]
pub struct UiTelemetry {
    /// Smoothed frames per second.
    pub fps: f32,
    /// Median frame time in ms.
    pub p50_ms: f64,
    /// p99 frame time in ms.
    pub p99_ms: f64,
    /// Last frame GPU draw calls.
    pub draw_calls: u32,
    /// Last frame triangle vertices.
    pub vertices: u64,
    /// Cumulative GPU texture uploads.
    pub gpu_uploads: u64,
    /// Adapter label.
    pub adapter: String,
    /// Last frame commands output by UI.
    pub commands: usize,
}

/// Snapshot of a completed attempt for the results screen.
#[derive(Debug, Clone, PartialEq)]
pub struct ResultsData {
    /// Song title.
    pub song_title: String,
    /// Difficulty name.
    pub song_version: String,
    /// Terminal outcome.
    pub outcome: SessionState,
    /// `[great, ok, meh, miss]`.
    pub counts: [u32; 4],
    /// Maximum combo.
    pub max_combo: u32,
    /// Native score.
    pub score: u64,
    /// Accuracy per-mille.
    pub accuracy_pm: u32,
    /// Original grade letter.
    pub grade: String,
    /// Canonical session hash hex.
    pub canonical_hash_hex: String,
    /// Canonical event count.
    pub event_count: u64,
    /// Saved replay path.
    pub replay_path: Option<PathBuf>,
    /// Whether replay verification succeeded.
    pub replay_verified: Option<bool>,
}

/// The full application model (independent of window/GPU handles).
pub struct ClientState {
    /// Managed data paths.
    pub paths: ClientPaths,
    /// Persistent settings.
    pub settings: Settings,
    /// Motion configuration (persisted separately).
    pub motion_config: MotionConfig,
    /// Motion store (preserves unknown keys).
    pub motion_store: MotionConfigStore,
    /// Shared chrome motion core.
    pub motion: MotionCore,
    /// Shared interaction/focus/feedback router.
    pub interaction: InteractionRouter,
    /// Skin runtime (resolver chain + decode cache).
    pub skin: SkinRuntime,
    /// Scanned local songs (sorted).
    pub songs: Vec<SongEntry>,
    /// Library scan/import diagnostics.
    pub library_diagnostics: Vec<String>,
    /// Selected song index into `songs`.
    pub selected_song: usize,
    /// Song search query.
    pub search: String,
    /// Song list scroll hint.
    pub song_scroll: usize,
    /// Available skins (`default` + imported).
    pub skins: Vec<String>,
    /// Selected skin index.
    pub selected_skin_index: usize,
    /// Current screen.
    pub screen: Screen,
    /// Focused settings row index.
    pub settings_index: usize,
    /// Import path input buffer.
    pub import_input: String,
    /// Status line message.
    pub status_message: String,
    /// Whether status line is an error.
    pub status_is_error: bool,
    /// Startup warnings.
    pub warnings: Vec<String>,
    /// Active gameplay attempt.
    pub gameplay: Option<GameplayState>,
    /// Audio device engine (None in degraded mode).
    pub audio: Option<AudioEngine>,
    /// Audio device failure message.
    pub audio_error: Option<String>,
    /// Last completed attempt result.
    pub last_result: Option<ResultsData>,
    /// Skin reload request deferred until song select.
    pub pending_skin_reload: bool,
    /// Pending deferred token from motion machine.
    pub pending_skin_token: Option<u64>,
    /// Whether the current pause was caused by focus loss.
    pub auto_paused: bool,
    /// Frame-time recorder (perceptual telemetry).
    pub frame_recorder: FrameTimeRecorder,
    /// UI telemetry.
    pub telemetry: UiTelemetry,
    /// Design-space viewport (width, height).
    pub viewport: (f32, f32),
    /// Last pointer position in design space.
    pub pointer: (f32, f32),
    /// Event sequence counter for UI events.
    ui_event_seq: u64,
    /// HUD judgement counts for the current attempt.
    pub hud_counts: [u32; 4],
    /// Next gameplay generation.
    next_generation: u64,
    /// Held gameplay keys/actions.
    held_game_keys: HashSet<GameKey>,
    /// Set when the client should exit the event loop.
    pub exit_requested: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum GameKey {
    Z,
    X,
    Space,
    MousePrimary,
}

impl ClientState {
    /// Initializes client state from disk, generating original diagnostic
    /// content on first run and starting audio when enabled.
    pub fn new(paths: ClientPaths, enable_audio: bool) -> Self {
        let _ = paths.ensure_dirs();
        let (mut settings, mut warnings) = load_settings(&paths.settings_file);
        settings.normalize();

        let mut motion_store = MotionConfigStore::new(&paths.motion_file);
        let motion_config = match motion_store.load() {
            Ok(cfg) => {
                warnings.extend(motion_store.warnings().iter().cloned());
                cfg
            }
            Err(err) => {
                warnings.push(format!("motion config load failed ({err}); defaults used"));
                MotionConfig::default()
            }
        };

        if let Err(err) = ensure_diagnostic_content(&paths) {
            warnings.push(format!("diagnostic content generation failed: {err}"));
        }
        let (songs, library_diagnostics) = scan_library(&paths.library_dir);
        let skins = list_available_skins(&paths);
        let selected_song = songs
            .iter()
            .position(|s| s.id == settings.last_song)
            .unwrap_or(0);
        let selected_skin_index = skins
            .iter()
            .position(|s| s == &settings.selected_skin)
            .unwrap_or(0);

        let mut skin = SkinRuntime::new(settings.high_resolution);
        warnings.extend(skin.apply_settings(&paths, &settings));

        let (audio, audio_error) = if enable_audio {
            match AudioEngine::start() {
                Ok(engine) => {
                    engine.set_latency_compensation_ns(settings.audio_offset_ns().abs());
                    engine.set_gains(
                        settings.master_volume,
                        settings.music_volume,
                        settings.effects_volume,
                    );
                    (Some(engine), None)
                }
                Err(err) => (None, Some(err.to_string())),
            }
        } else {
            (None, None)
        };

        let mut motion = MotionCore::new(motion_config.clone());
        motion.navigate_screen(Screen::MainMenu.motion_id(), 0);
        let mut state = Self {
            paths,
            settings,
            motion_config,
            motion_store,
            motion,
            interaction: InteractionRouter::new(InteractionConfig::default()),
            skin,
            songs,
            library_diagnostics,
            selected_song,
            search: String::new(),
            song_scroll: 0,
            skins,
            selected_skin_index,
            screen: Screen::MainMenu,
            settings_index: 0,
            import_input: String::new(),
            status_message: String::new(),
            status_is_error: false,
            warnings,
            gameplay: None,
            audio,
            audio_error,
            last_result: None,
            pending_skin_reload: false,
            pending_skin_token: None,
            auto_paused: false,
            frame_recorder: FrameTimeRecorder::new(600),
            telemetry: UiTelemetry::default(),
            viewport: (1280.0, 800.0),
            pointer: (0.0, 0.0),
            ui_event_seq: 1,
            hud_counts: [0; 4],
            next_generation: 1,
            held_game_keys: HashSet::new(),
            exit_requested: false,
        };
        state.configure_router_for_screen(0);
        state.sync_skin_list();
        state.configure_router_for_screen(0);
        state
    }

    /// Records a completed frame's duration and GPU stats.
    pub fn record_frame(
        &mut self,
        elapsed: Duration,
        target: Duration,
        gpu: Option<&GpuFrameStats>,
        commands: usize,
    ) {
        self.frame_recorder.record(elapsed, target);
        let summary = self.frame_recorder.summary();
        self.telemetry.p50_ms = summary.p50_ns as f64 / 1_000_000.0;
        self.telemetry.p99_ms = summary.p99_ns as f64 / 1_000_000.0;
        if summary.mean_ns > 0 {
            self.telemetry.fps = (1_000_000_000.0 / summary.mean_ns as f64) as f32;
        }
        self.telemetry.commands = commands;
        if let Some(stats) = gpu {
            self.telemetry.draw_calls = stats.draw_calls;
            self.telemetry.vertices = stats.vertices;
            self.telemetry.gpu_uploads = stats.uploads.uploads;
        }
    }

    /// Sets the design-space viewport size (physical / scale / ui_scale).
    pub fn set_viewport(&mut self, width: f32, height: f32) {
        self.viewport = (width.max(320.0), height.max(240.0));
    }

    /// Updates GPU adapter label in telemetry.
    pub fn set_adapter_label(&mut self, label: &str) {
        self.telemetry.adapter = label.to_string();
    }

    fn next_ui_event(&mut self, action: UiAction, timestamp_ns: i64) -> UiEvent {
        let id = self.ui_event_seq;
        self.ui_event_seq += 1;
        UiEvent {
            source_event_id: id,
            timestamp_ns,
            action,
        }
    }

    fn configure_router_for_screen(&mut self, now_ns: i64) {
        let mut targets: Vec<u64> = Vec::new();
        let mut focus: Option<u64> = None;
        match self.screen {
            Screen::MainMenu => {
                targets = vec![
                    ui::T_MENU_PLAY,
                    ui::T_MENU_IMPORT,
                    ui::T_MENU_SKINS,
                    ui::T_MENU_SETTINGS,
                    ui::T_MENU_QUIT,
                ];
                focus = Some(ui::T_MENU_PLAY);
            }
            Screen::SongSelect => {
                targets = vec![ui::T_SONGSELECT_PLAY, ui::T_SONGSELECT_BACK];
                focus = Some(ui::T_SONGSELECT_PLAY);
            }
            Screen::Skins => {
                for i in 0..self.skins.len() {
                    targets.push(ui::T_SKINS_ROW_BASE + i as u64);
                }
                targets.push(ui::T_SKINS_BACK);
                focus = Some(ui::T_SKINS_ROW_BASE + self.selected_skin_index as u64);
            }
            Screen::Settings => {
                for i in 0..12 {
                    targets.push(ui::T_SETTINGS_ROW_BASE + i as u64);
                }
                targets.push(ui::T_SETTINGS_BACK);
                focus = Some(ui::T_SETTINGS_ROW_BASE + self.settings_index as u64);
            }
            Screen::Import => {
                targets = vec![ui::T_IMPORT_GO, ui::T_IMPORT_BACK];
                focus = Some(ui::T_IMPORT_GO);
            }
            Screen::Gameplay => {
                let paused = self
                    .gameplay
                    .as_ref()
                    .map(|g| g.is_paused())
                    .unwrap_or(false);
                if paused {
                    let target = self.router_modal_targets();
                    targets = target;
                    focus = Some(ui::T_PAUSE_RESUME);
                }
            }
            Screen::Results => {
                targets = vec![
                    ui::T_RESULTS_RETRY,
                    ui::T_RESULTS_SONGSELECT,
                    ui::T_RESULTS_MAIN,
                ];
                focus = Some(ui::T_RESULTS_RETRY);
            }
        }
        // Reset router cleanly on screen/modal transitions; keep config.
        self.interaction = InteractionRouter::new(InteractionConfig::default());
        self.interaction.set_targets(targets);
        self.interaction.set_focus(focus);
        let _ = now_ns;
    }

    fn router_modal_targets(&self) -> Vec<u64> {
        vec![
            ui::T_PAUSE_RESUME,
            ui::T_PAUSE_RETRY,
            ui::T_PAUSE_QUIT,
            ui::T_PAUSE_RELOAD_SKIN,
        ]
    }

    fn sync_focus_indices(&mut self) {
        match self.screen {
            Screen::Skins => {
                if let Some(f) = self.interaction.focused() {
                    if (ui::T_SKINS_ROW_BASE..ui::T_SKINS_ROW_BASE + self.skins.len() as u64)
                        .contains(&f)
                    {
                        self.selected_skin_index = (f - ui::T_SKINS_ROW_BASE) as usize;
                    }
                }
            }
            Screen::Settings => {
                if let Some(f) = self.interaction.focused() {
                    if (ui::T_SETTINGS_ROW_BASE..ui::T_SETTINGS_ROW_BASE + 12).contains(&f) {
                        self.settings_index = (f - ui::T_SETTINGS_ROW_BASE) as usize;
                    }
                }
            }
            _ => {}
        }
    }

    /// Changes screens through the shared motion transition machine.
    pub fn set_screen(&mut self, screen: Screen, now_ns: i64) {
        let applying_boundary = screen == Screen::SongSelect && self.pending_skin_reload;
        if applying_boundary {
            self.complete_deferred_skin_reload(now_ns);
        }
        self.screen = screen;
        self.motion.navigate_screen(screen.motion_id(), now_ns);
        self.configure_router_for_screen(now_ns);
        if screen != Screen::Import && !applying_boundary && !self.status_is_error {
            // keep import/reload status; clear transient status when navigating normally
            self.status_message.clear();
        }
        if screen == Screen::Skins {
            self.sync_skin_list();
            self.selected_skin_index = self
                .skins
                .iter()
                .position(|s| s == &self.settings.selected_skin)
                .unwrap_or(0);
            self.configure_router_for_screen(now_ns);
        }
        if screen == Screen::SongSelect && !self.songs.is_empty() {
            let filtered = self.filtered_song_indices();
            if !filtered.contains(&self.selected_song) {
                self.selected_song = filtered.first().copied().unwrap_or(0);
            }
        }
    }

    fn sync_skin_list(&mut self) {
        self.skins = list_available_skins(&self.paths);
        if self.skins.is_empty() {
            self.skins.push("default".to_string());
        }
        if self.selected_skin_index >= self.skins.len() {
            self.selected_skin_index = 0;
        }
        if let Some(pos) = self
            .skins
            .iter()
            .position(|s| s == &self.settings.selected_skin)
        {
            // Active skin position is kept separately from list selection.
            let _ = pos;
        }
    }

    /// Song indices matching the current search query.
    pub fn filtered_song_indices(&self) -> Vec<usize> {
        let q = self.search.trim().to_lowercase();
        if q.is_empty() {
            return (0..self.songs.len()).collect();
        }
        self.songs
            .iter()
            .enumerate()
            .filter(|(_, s)| {
                s.title.to_lowercase().contains(&q)
                    || s.artist.to_lowercase().contains(&q)
                    || s.creator.to_lowercase().contains(&q)
                    || s.version.to_lowercase().contains(&q)
                    || s.id.to_lowercase().contains(&q)
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// Position of the selected song in the filtered list.
    pub fn selected_visible_index(&self, filtered: &[usize]) -> usize {
        filtered
            .iter()
            .position(|i| *i == self.selected_song)
            .unwrap_or(0)
    }

    fn move_song_selection(&mut self, delta: i32) {
        let filtered = self.filtered_song_indices();
        if filtered.is_empty() {
            return;
        }
        let pos = self.selected_visible_index(&filtered);
        let next = (pos as i32 + delta).clamp(0, filtered.len() as i32 - 1) as usize;
        self.selected_song = filtered[next];
    }

    /// Accuracy per-mille from current HUD counts.
    pub fn hud_accuracy_pm(&self) -> u32 {
        let judged: u64 = self.hud_counts.iter().map(|&c| u64::from(c)).sum();
        if judged == 0 {
            return 1000;
        }
        let weighted = u64::from(self.hud_counts[0]) * 1000
            + u64::from(self.hud_counts[1]) * 333
            + u64::from(self.hud_counts[2]) * 167;
        (weighted / judged) as u32
    }

    fn classify_grade(outcome: SessionState, accuracy_pm: u32, counts: [u32; 4]) -> String {
        let grade = match outcome {
            SessionState::Passed => {
                if counts[1] == 0 && counts[2] == 0 && counts[3] == 0 {
                    if accuracy_pm >= 1000 {
                        "SS"
                    } else {
                        "S"
                    }
                } else if accuracy_pm >= 950 {
                    "S"
                } else if accuracy_pm >= 900 {
                    "A"
                } else if accuracy_pm >= 800 {
                    "B"
                } else if accuracy_pm >= 700 {
                    "C"
                } else {
                    "D"
                }
            }
            SessionState::Failed => "F",
            SessionState::Quit => "Q",
            SessionState::Invalid => "X",
            _ => "-",
        };
        grade.to_string()
    }

    fn popup_for_result(&mut self, result: HitResult, now_ns: i64) {
        let idx = match result {
            HitResult::Great => 0,
            HitResult::Ok => 1,
            HitResult::Meh => 2,
            HitResult::Miss => 3,
        };
        self.hud_counts[idx] = self.hud_counts[idx].saturating_add(1);
        self.motion.judgement(result_label(result), now_ns);
    }

    fn process_game_events(&mut self, events: Vec<CanonicalEvent>, now_ns: i64) {
        let mut terminal = false;
        for event in events {
            match &event {
                CanonicalEvent::Judgement { result, .. } => {
                    self.popup_for_result(*result, now_ns);
                    let label = result_label(*result);
                    if self.screen == Screen::Gameplay {
                        self.status_message = format!("LAST: {label}");
                        self.status_is_error = false;
                    }
                }
                CanonicalEvent::Hitsound { .. } => {
                    let engine = self.audio.as_ref();
                    let settings = self.settings.clone();
                    if let Some(gp) = self.gameplay.as_mut() {
                        gp.play_hitsound(&event, engine, &settings);
                    }
                }
                CanonicalEvent::Outcome { outcome, .. } if is_terminal_state(*outcome) => {
                    terminal = true;
                }
                _ => {}
            }
        }
        if terminal {
            self.finish_attempt(now_ns);
        }
    }

    fn finish_attempt(&mut self, now_ns: i64) {
        if self.screen != Screen::Gameplay {
            return;
        }
        let Some(gp) = self.gameplay.as_mut() else {
            return;
        };
        let Some(summary) = gp.result.clone().or_else(|| gp.session.summary()) else {
            return;
        };
        // Stop music and persist replay.
        if let Some(engine) = &self.audio {
            engine.stop_channel(nagoya_client_audio::AudioChannel::Music);
        }
        let replay_tag = format!(
            "{}-g{}",
            crate::library::sanitize_replay_name(&gp.song.id),
            gp.generation
        );
        let replay_path = self.paths.replays_dir.join(format!("{replay_tag}.ngrp"));
        gp.save_and_verify_replay(replay_path.clone());
        let data = ResultsData {
            song_title: gp.song.display_title(),
            song_version: gp.song.version.clone(),
            outcome: summary.outcome,
            counts: summary.counts,
            max_combo: summary.max_combo,
            score: summary.score,
            accuracy_pm: summary.accuracy_pm,
            grade: Self::classify_grade(summary.outcome, summary.accuracy_pm, summary.counts),
            canonical_hash_hex: summary
                .canonical_hash
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect(),
            event_count: summary.event_count,
            replay_path: gp.replay_path.clone().or(Some(replay_path)),
            replay_verified: gp.replay_verified,
        };
        self.last_result = Some(data);
        self.settings.last_song = gp.song.id.clone();
        let _ = save_settings(&self.paths.settings_file, &self.settings);
        self.gameplay = None;
        self.auto_paused = false;
        self.motion.clear_overlays();
        self.screen = Screen::Results;
        self.motion
            .navigate_screen(Screen::Results.motion_id(), now_ns);
        self.configure_router_for_screen(now_ns);
        self.status_message.clear();
        self.status_is_error = false;
    }

    /// Advances time-based systems and the active gameplay session.
    pub fn tick(&mut self, now_ns: i64) {
        self.motion.advance_to(now_ns);
        if self.screen == Screen::Gameplay {
            let mut events = Vec::new();
            if let Some(gp) = self.gameplay.as_mut() {
                events = gp.update(now_ns, self.audio.as_ref(), &self.settings);
            }
            if !events.is_empty() {
                self.process_game_events(events, now_ns);
            }
            if self.screen == Screen::Gameplay {
                let finished = self
                    .gameplay
                    .as_ref()
                    .map(|g| g.result.is_some())
                    .unwrap_or(false);
                if finished {
                    self.finish_attempt(now_ns);
                }
            }
        }
    }

    fn start_selected_song(&mut self, now_ns: i64) {
        let Some(song) = self.songs.get(self.selected_song).cloned() else {
            self.status_message = "No songs in library. Import a beatmap first.".into();
            self.status_is_error = true;
            return;
        };
        if !song.playable() {
            self.status_message =
                "This map contains sliders/spinners not yet compiled by the gameplay engine."
                    .into();
            self.status_is_error = true;
            return;
        }
        let (beatmap, entries) = match load_song_bundle(&song) {
            Ok(v) => v,
            Err(err) => {
                self.status_message = err;
                self.status_is_error = true;
                return;
            }
        };
        let bskin = self
            .skin
            .build_beatmap_for_song(&song, &beatmap, entries, &self.settings);
        self.skin.set_beatmap_skin(bskin);
        let generation = self.next_generation;
        self.next_generation += 1;
        match GameplayState::start_song(
            song.clone(),
            beatmap,
            generation,
            now_ns,
            &self.settings,
            &self.skin,
        ) {
            Ok(mut gp) => {
                gp.start_audio(self.audio.as_ref(), &self.settings);
                self.gameplay = Some(gp);
                self.hud_counts = [0; 4];
                self.held_game_keys.clear();
                self.auto_paused = false;
                self.pending_skin_reload = false;
                self.pending_skin_token = None;
                self.settings.last_song = song.id.clone();
                let _ = save_settings(&self.paths.settings_file, &self.settings);
                self.screen = Screen::Gameplay;
                self.motion.clear_overlays();
                self.motion
                    .navigate_screen(Screen::Gameplay.motion_id(), now_ns);
                self.configure_router_for_screen(now_ns);
                self.status_message.clear();
                self.status_is_error = false;
            }
            Err(err) => {
                self.status_message = err;
                self.status_is_error = true;
            }
        }
    }

    fn pause_gameplay(&mut self, now_ns: i64, auto_paused: bool) {
        let Some(gp) = self.gameplay.as_mut() else {
            return;
        };
        if gp.is_paused() || gp.is_terminal() || self.screen != Screen::Gameplay {
            return;
        }
        let events = gp.pause(now_ns);
        self.held_game_keys.clear();
        if let Some(engine) = &self.audio {
            engine.stop_channel(nagoya_client_audio::AudioChannel::Music);
        }
        self.auto_paused = auto_paused;
        self.motion.open_overlay(1, true, now_ns);
        self.configure_pause_modal(now_ns);
        if !events.is_empty() {
            self.process_game_events(events, now_ns);
        }
    }

    fn configure_pause_modal(&mut self, now_ns: i64) {
        let targets = self.router_modal_targets();
        self.interaction = InteractionRouter::new(InteractionConfig::default());
        let event = self.next_ui_event(UiAction::KeyCancel, now_ns);
        let _ = self.interaction.open_modal(900, targets, true, &event);
        self.interaction.set_focus(Some(ui::T_PAUSE_RESUME));
    }

    fn resume_gameplay(&mut self, now_ns: i64) {
        let paused = self
            .gameplay
            .as_ref()
            .map(|g| g.is_paused())
            .unwrap_or(false);
        if !paused {
            return;
        }
        self.motion.close_top_overlay(now_ns);
        self.interaction = InteractionRouter::new(InteractionConfig::default());
        let events = if let Some(gp) = self.gameplay.as_mut() {
            gp.resume(now_ns, self.audio.as_ref(), &self.settings)
        } else {
            Vec::new()
        };
        self.auto_paused = false;
        if !events.is_empty() {
            self.process_game_events(events, now_ns);
        }
    }

    fn quit_gameplay_to_results(&mut self, now_ns: i64) {
        let events = if let Some(gp) = self.gameplay.as_mut() {
            gp.quit(now_ns)
        } else {
            Vec::new()
        };
        if let Some(engine) = &self.audio {
            engine.stop_channel(nagoya_client_audio::AudioChannel::Music);
        }
        self.auto_paused = false;
        self.motion.clear_overlays();
        if !events.is_empty() {
            self.process_game_events(events, now_ns);
        }
        if self.screen == Screen::Gameplay {
            // Ensure results even if no Outcome event was produced.
            if let Some(gp) = self.gameplay.as_mut() {
                gp.result = gp.session.summary();
            }
            self.finish_attempt(now_ns);
        }
    }

    fn request_skin_reload(&mut self, now_ns: i64) {
        if self.screen != Screen::Gameplay {
            self.reload_active_skin(now_ns);
            return;
        }
        let outcome = self.motion.request_skin_change(now_ns, true);
        match outcome {
            nagoya_client_motion::machines::SkinChangeOutcome::Deferred(token)
            | nagoya_client_motion::machines::SkinChangeOutcome::Coalesced(token) => {
                self.pending_skin_reload = true;
                self.pending_skin_token = Some(token);
                self.status_message =
                    "Skin reload deferred until song select (pending indicator visible)".into();
                self.status_is_error = false;
            }
            nagoya_client_motion::machines::SkinChangeOutcome::Started => {
                // Not expected during gameplay, fall back to deferred flag.
                self.pending_skin_reload = true;
            }
        }
    }

    fn complete_deferred_skin_reload(&mut self, now_ns: i64) {
        if !self.pending_skin_reload {
            return;
        }
        self.pending_skin_reload = false;
        let token = self.motion.return_to_song_select(now_ns);
        self.pending_skin_token = token;
        self.reload_active_skin(now_ns);
        self.status_message = "Skin reload applied at song select boundary".into();
        self.status_is_error = false;
    }

    fn reload_active_skin(&mut self, _now_ns: i64) {
        let warnings = self.skin.apply_settings(&self.paths, &self.settings);
        if warnings.is_empty() {
            self.status_message = format!("Skin '{}' loaded", self.skin.selected());
            self.status_is_error = false;
        } else {
            self.status_message = warnings.join(" | ");
            self.status_is_error = true;
        }
        self.sync_skin_list();
        self.selected_skin_index = self
            .skins
            .iter()
            .position(|s| s == &self.settings.selected_skin)
            .unwrap_or(0);
    }

    fn apply_selected_skin(&mut self, now_ns: i64) {
        let Some(name) = self.skins.get(self.selected_skin_index).cloned() else {
            return;
        };
        if self.screen == Screen::Gameplay {
            self.request_skin_reload(now_ns);
            return;
        }
        self.settings.selected_skin = name;
        let _ = save_settings(&self.paths.settings_file, &self.settings);
        self.reload_active_skin(now_ns);
        self.configure_router_for_screen(now_ns);
        if self.screen == Screen::Skins {
            self.interaction
                .set_focus(Some(ui::T_SKINS_ROW_BASE + self.selected_skin_index as u64));
        }
    }

    fn import_from_input(&mut self, now_ns: i64) {
        let trimmed = self.import_input.trim().to_string();
        if trimmed.is_empty() {
            self.status_message = "Enter a local file or folder path to import.".into();
            self.status_is_error = true;
            return;
        }
        self.import_path(std::path::Path::new(&trimmed), now_ns);
    }

    /// Imports a dropped/typed beatmap or skin path.
    pub fn import_path(&mut self, path: &std::path::Path, now_ns: i64) {
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let is_skin = ext == "osk"
            || (path.is_dir()
                && std::fs::metadata(path).map(|m| m.is_dir()).unwrap_or(false)
                && path.join("skin.ini").exists());
        if is_skin {
            match import_skin_path(path, &self.paths) {
                Ok(stored) => {
                    self.sync_skin_list();
                    self.status_message = format!("Skin imported: {stored}");
                    self.status_is_error = false;
                    self.configure_router_for_screen(now_ns);
                }
                Err(err) => {
                    self.status_message = format!("Skin import failed: {err}");
                    self.status_is_error = true;
                }
            }
            return;
        }
        match import_beatmap_path(path, &self.paths) {
            Ok(summary) => {
                let (songs, diagnostics) = scan_library(&self.paths.library_dir);
                self.songs = songs;
                self.library_diagnostics = diagnostics;
                self.status_message = format!(
                    "Imported {} ({} beatmap(s), {} file(s)){}",
                    summary.label,
                    summary.beatmaps,
                    summary.files,
                    if summary.diagnostics.is_empty() {
                        String::new()
                    } else {
                        format!(" — {}", summary.diagnostics.join("; "))
                    }
                );
                self.status_is_error = false;
                if let Some(pos) = self
                    .songs
                    .iter()
                    .position(|s| s.id.contains(&summary.label))
                {
                    self.selected_song = pos;
                } else if self.selected_song >= self.songs.len() {
                    self.selected_song = 0;
                }
                if self.screen == Screen::Import {
                    // stay and show report; sync targets unchanged
                }
                self.configure_router_for_screen(now_ns);
            }
            Err(err) => {
                self.status_message = format!("Import failed: {err}");
                self.status_is_error = true;
            }
        }
    }

    fn adjust_setting(&mut self, index: usize, delta: i32, now_ns: i64) {
        let d = delta as f32;
        let mut push_skin = false;
        let mut push_motion = false;
        let mut push_audio = false;
        match index {
            0 => {
                self.settings.master_volume =
                    (self.settings.master_volume + d * 0.05).clamp(0.0, 1.0);
                push_audio = true;
            }
            1 => {
                self.settings.music_volume =
                    (self.settings.music_volume + d * 0.05).clamp(0.0, 1.0);
                push_audio = true;
            }
            2 => {
                self.settings.effects_volume =
                    (self.settings.effects_volume + d * 0.05).clamp(0.0, 1.0);
                push_audio = true;
            }
            3 => {
                self.settings.audio_offset_ms =
                    (self.settings.audio_offset_ms + delta * 5).clamp(-250, 250);
                push_audio = true;
            }
            4 => {
                self.settings.ui_scale = (self.settings.ui_scale + d * 0.05).clamp(0.75, 2.0);
            }
            5 => {
                self.settings.high_resolution = !self.settings.high_resolution;
                push_skin = true;
            }
            6 => self.settings.beatmap_skins = !self.settings.beatmap_skins,
            7 => self.settings.beatmap_colours = !self.settings.beatmap_colours,
            8 => self.settings.beatmap_hitsounds = !self.settings.beatmap_hitsounds,
            9 => {
                self.settings.skin_profile =
                    next_skin_profile(&self.settings.skin_profile).to_string();
                push_skin = true;
            }
            10 => {
                self.motion_config.profile = match self.motion_config.profile {
                    FrontendProfile::Modern => FrontendProfile::OldSkool,
                    FrontendProfile::OldSkool => FrontendProfile::Modern,
                };
                push_motion = true;
            }
            11 => {
                if delta >= 0 {
                    self.motion_config.reduced_motion = match self.motion_config.reduced_motion {
                        ReducedMotion::Full => ReducedMotion::Reduced,
                        ReducedMotion::Reduced => ReducedMotion::None,
                        ReducedMotion::None => ReducedMotion::Full,
                    };
                } else {
                    self.motion_config.flash_suppression = !self.motion_config.flash_suppression;
                }
                push_motion = true;
            }
            _ => return,
        }
        self.settings.normalize();
        let _ = save_settings(&self.paths.settings_file, &self.settings);
        if push_audio {
            if let Some(engine) = &self.audio {
                engine.set_gains(
                    self.settings.master_volume,
                    self.settings.music_volume,
                    self.settings.effects_volume,
                );
                engine.set_latency_compensation_ns(self.settings.audio_offset_ns().abs());
            }
        }
        if push_skin {
            self.reload_active_skin(now_ns);
        }
        if push_motion {
            self.motion.set_config(self.motion_config.clone());
            let _ = self.motion_store.save(&self.motion_config);
        }
        self.status_message = format!(
            "Setting updated // frame {:.2} ms p50",
            self.telemetry.p50_ms
        );
        self.status_is_error = false;
    }

    /// Handles pointer movement in design-space coordinates.
    pub fn pointer_moved(&mut self, x: f32, y: f32, now_ns: i64) {
        self.pointer = (x, y);
        if self.screen == Screen::Gameplay {
            let paused = self
                .gameplay
                .as_ref()
                .map(|g| g.is_paused())
                .unwrap_or(false);
            if !paused {
                let (px, py, pw, ph) = ui::playfield_rect(self.viewport.0, self.viewport.1);
                let nx = f64::from((x - px) / pw.max(1.0));
                let ny = f64::from((y - py) / ph.max(1.0));
                if let Some(gp) = self.gameplay.as_mut() {
                    gp.set_cursor_normalized(nx, ny);
                }
            }
        }
        let target = ui::hit_test(self, self.viewport.0, self.viewport.1, x, y);
        if self.interaction.hovered() != target {
            let event = self.next_ui_event(UiAction::PointerMove { target }, now_ns);
            let feedback = self.interaction.handle(&event);
            self.process_feedback(feedback, now_ns);
        }
    }

    /// Handles primary pointer press in design-space coordinates.
    pub fn pointer_down(&mut self, x: f32, y: f32, now_ns: i64) {
        self.pointer = (x, y);
        if self.screen == Screen::Gameplay {
            let paused = self
                .gameplay
                .as_ref()
                .map(|g| g.is_paused())
                .unwrap_or(false);
            if !paused {
                let (px, py, pw, ph) = ui::playfield_rect(self.viewport.0, self.viewport.1);
                if x >= px && x <= px + pw && y >= py && y <= py + ph {
                    let nx = f64::from((x - px) / pw.max(1.0));
                    let ny = f64::from((y - py) / ph.max(1.0));
                    if let Some(gp) = self.gameplay.as_mut() {
                        gp.set_cursor_normalized(nx, ny);
                    }
                    self.game_key_down(GameKey::MousePrimary, now_ns);
                    return;
                }
            }
        }
        if let Some(target) = ui::hit_test(self, self.viewport.0, self.viewport.1, x, y) {
            let event = self.next_ui_event(UiAction::PointerDown { target }, now_ns);
            let feedback = self.interaction.handle(&event);
            self.process_feedback(feedback, now_ns);
        }
    }

    /// Handles primary pointer release in design-space coordinates.
    pub fn pointer_up(&mut self, x: f32, y: f32, now_ns: i64) {
        self.pointer = (x, y);
        if self.screen == Screen::Gameplay {
            let paused = self
                .gameplay
                .as_ref()
                .map(|g| g.is_paused())
                .unwrap_or(false);
            if !paused && self.held_game_keys.contains(&GameKey::MousePrimary) {
                self.game_key_up(GameKey::MousePrimary, now_ns);
                return;
            }
        }
        let target = ui::hit_test(self, self.viewport.0, self.viewport.1, x, y).unwrap_or(0);
        let event = self.next_ui_event(UiAction::PointerUp { target }, now_ns);
        let feedback = self.interaction.handle(&event);
        self.process_feedback(feedback, now_ns);
    }

    fn process_feedback(&mut self, feedback: Vec<nagoya_client_input::FeedbackEvent>, now_ns: i64) {
        for event in feedback {
            match event.kind {
                FeedbackKind::Activate => {
                    if let Some(target) = event.target {
                        self.activate_target(target, now_ns);
                    }
                }
                FeedbackKind::Cancel => {
                    // Modal cancellation via router handled by caller/Esc.
                }
                _ => {}
            }
        }
        self.sync_focus_indices();
    }

    fn router_key_activate(&mut self, now_ns: i64) {
        let down = self.next_ui_event(
            UiAction::KeyActivate {
                pressed: true,
                repeat: false,
            },
            now_ns,
        );
        let feedback = self.interaction.handle(&down);
        self.process_feedback(feedback, now_ns);
        let up = self.next_ui_event(
            UiAction::KeyActivate {
                pressed: false,
                repeat: false,
            },
            now_ns,
        );
        let feedback = self.interaction.handle(&up);
        self.process_feedback(feedback, now_ns);
    }

    fn router_key_navigate(&mut self, forward: bool, repeat: bool, now_ns: i64) {
        let event = self.next_ui_event(UiAction::KeyNavigate { forward, repeat }, now_ns);
        let feedback = self.interaction.handle(&event);
        self.process_feedback(feedback, now_ns);
    }

    fn activate_target(&mut self, target: u64, now_ns: i64) {
        match target {
            ui::T_MENU_PLAY => self.set_screen(Screen::SongSelect, now_ns),
            ui::T_MENU_IMPORT => self.set_screen(Screen::Import, now_ns),
            ui::T_MENU_SKINS => self.set_screen(Screen::Skins, now_ns),
            ui::T_MENU_SETTINGS => self.set_screen(Screen::Settings, now_ns),
            ui::T_MENU_QUIT => {
                let _ = save_settings(&self.paths.settings_file, &self.settings);
                self.exit_requested = true;
            }
            ui::T_SONGSELECT_BACK => self.set_screen(Screen::MainMenu, now_ns),
            ui::T_SONGSELECT_PLAY => self.start_selected_song(now_ns),
            ui::T_SKINS_BACK => self.set_screen(Screen::MainMenu, now_ns),
            ui::T_SETTINGS_BACK => self.set_screen(Screen::MainMenu, now_ns),
            ui::T_IMPORT_BACK => self.set_screen(Screen::MainMenu, now_ns),
            ui::T_IMPORT_GO => self.import_from_input(now_ns),
            ui::T_PAUSE_RESUME => self.resume_gameplay(now_ns),
            ui::T_PAUSE_RETRY => {
                self.motion.clear_overlays();
                self.auto_paused = false;
                let _ = save_settings(&self.paths.settings_file, &self.settings);
                self.start_selected_song(now_ns);
            }
            ui::T_PAUSE_QUIT => self.quit_gameplay_to_results(now_ns),
            ui::T_PAUSE_RELOAD_SKIN => self.request_skin_reload(now_ns),
            ui::T_RESULTS_RETRY => {
                self.motion.clear_overlays();
                self.start_selected_song(now_ns);
            }
            ui::T_RESULTS_SONGSELECT => self.set_screen(Screen::SongSelect, now_ns),
            ui::T_RESULTS_MAIN => self.set_screen(Screen::MainMenu, now_ns),
            t if (ui::T_SONG_ROW_BASE..ui::T_SONG_ROW_BASE + self.songs.len() as u64)
                .contains(&t) =>
            {
                self.selected_song = (t - ui::T_SONG_ROW_BASE) as usize;
            }
            t if (ui::T_SKINS_ROW_BASE..ui::T_SKINS_ROW_BASE + self.skins.len() as u64)
                .contains(&t) =>
            {
                self.selected_skin_index = (t - ui::T_SKINS_ROW_BASE) as usize;
                self.apply_selected_skin(now_ns);
            }
            t if (ui::T_SETTINGS_ROW_BASE..ui::T_SETTINGS_ROW_BASE + 12).contains(&t) => {
                let index = (t - ui::T_SETTINGS_ROW_BASE) as usize;
                self.settings_index = index;
                self.adjust_setting(index, 1, now_ns);
            }
            _ => {}
        }
    }

    fn game_key_down(&mut self, key: GameKey, now_ns: i64) {
        if self.held_game_keys.contains(&key) {
            return;
        }
        let paused = self
            .gameplay
            .as_ref()
            .map(|g| g.is_paused())
            .unwrap_or(true);
        let terminal = self
            .gameplay
            .as_ref()
            .map(|g| g.is_terminal())
            .unwrap_or(true);
        if paused || terminal {
            return;
        }
        self.held_game_keys.insert(key);
        let bit = match key {
            GameKey::X => nagoya_client_input::buttons::SECONDARY,
            _ => nagoya_client_input::buttons::PRIMARY,
        };
        if let Some(gp) = self.gameplay.as_mut() {
            gp.press(now_ns, bit);
        }
    }

    fn game_key_up(&mut self, key: GameKey, now_ns: i64) {
        if !self.held_game_keys.remove(&key) {
            return;
        }
        let bit = match key {
            GameKey::X => nagoya_client_input::buttons::SECONDARY,
            _ => nagoya_client_input::buttons::PRIMARY,
        };
        // Only release the button bit if no other held game key uses it.
        let still_held = self.held_game_keys.iter().any(|k| {
            let b = match k {
                GameKey::X => nagoya_client_input::buttons::SECONDARY,
                _ => nagoya_client_input::buttons::PRIMARY,
            };
            b == bit
        });
        if !still_held {
            if let Some(gp) = self.gameplay.as_mut() {
                gp.release(now_ns, bit);
            }
        }
    }

    /// Processes a keyboard key edge. Returns true when handled.
    pub fn on_key(
        &mut self,
        key: ClientKey,
        pressed: bool,
        repeat: bool,
        mods: KeyMods,
        now_ns: i64,
    ) -> bool {
        if !pressed {
            if self.screen == Screen::Gameplay {
                match key {
                    ClientKey::Z => self.game_key_up(GameKey::Z, now_ns),
                    ClientKey::X => self.game_key_up(GameKey::X, now_ns),
                    ClientKey::Space => self.game_key_up(GameKey::Space, now_ns),
                    _ => {}
                }
            }
            return false;
        }
        // Global deferred skin reload shortcut (legacy-compatible chord).
        if mods.control && mods.alt && mods.shift {
            if let ClientKey::Char(c) = key {
                if c.eq_ignore_ascii_case(&'s') {
                    self.request_skin_reload(now_ns);
                    return true;
                }
            }
        }
        match self.screen {
            Screen::Gameplay => self.on_gameplay_key(key, repeat, now_ns),
            Screen::MainMenu => self.on_main_menu_key(key, repeat, mods, now_ns),
            Screen::SongSelect => self.on_song_select_key(key, repeat, mods, now_ns),
            Screen::Skins => self.on_skins_key(key, repeat, mods, now_ns),
            Screen::Settings => self.on_settings_key(key, repeat, mods, now_ns),
            Screen::Import => self.on_import_key(key, repeat, mods, now_ns),
            Screen::Results => self.on_results_key(key, repeat, mods, now_ns),
        }
    }

    fn on_gameplay_key(&mut self, key: ClientKey, repeat: bool, now_ns: i64) -> bool {
        let paused = self
            .gameplay
            .as_ref()
            .map(|g| g.is_paused())
            .unwrap_or(false);
        if paused {
            match key {
                ClientKey::Escape => {
                    self.resume_gameplay(now_ns);
                    true
                }
                ClientKey::Up => {
                    self.router_key_navigate(false, repeat, now_ns);
                    true
                }
                ClientKey::Down => {
                    self.router_key_navigate(true, repeat, now_ns);
                    true
                }
                ClientKey::Enter => {
                    self.router_key_activate(now_ns);
                    true
                }
                _ => false,
            }
        } else {
            match key {
                ClientKey::Escape => {
                    self.pause_gameplay(now_ns, false);
                    true
                }
                ClientKey::Z => {
                    if !repeat {
                        self.game_key_down(GameKey::Z, now_ns);
                    }
                    true
                }
                ClientKey::X => {
                    if !repeat {
                        self.game_key_down(GameKey::X, now_ns);
                    }
                    true
                }
                ClientKey::Space => {
                    if !repeat {
                        self.game_key_down(GameKey::Space, now_ns);
                    }
                    true
                }
                _ => false,
            }
        }
    }

    fn on_main_menu_key(
        &mut self,
        key: ClientKey,
        repeat: bool,
        mods: KeyMods,
        now_ns: i64,
    ) -> bool {
        match key {
            ClientKey::Up => {
                self.router_key_navigate(false, repeat, now_ns);
                true
            }
            ClientKey::Down => {
                self.router_key_navigate(true, repeat, now_ns);
                true
            }
            ClientKey::Enter => {
                if !repeat {
                    self.router_key_activate(now_ns);
                }
                true
            }
            ClientKey::Escape => {
                // First Esc focuses Quit; second Esc exits.
                if self.interaction.focused() == Some(ui::T_MENU_QUIT) {
                    let _ = save_settings(&self.paths.settings_file, &self.settings);
                    self.exit_requested = true;
                } else {
                    self.interaction.set_focus(Some(ui::T_MENU_QUIT));
                }
                true
            }
            ClientKey::Char(c) if !mods.control && !mods.alt && !mods.super_key => {
                match c.to_ascii_lowercase() {
                    'p' => self.set_screen(Screen::SongSelect, now_ns),
                    'i' => self.set_screen(Screen::Import, now_ns),
                    'k' => self.set_screen(Screen::Skins, now_ns),
                    'o' => self.set_screen(Screen::Settings, now_ns),
                    'q' => {
                        let _ = save_settings(&self.paths.settings_file, &self.settings);
                        self.exit_requested = true;
                    }
                    _ => {}
                }
                true
            }
            _ => false,
        }
    }

    fn on_song_select_key(
        &mut self,
        key: ClientKey,
        repeat: bool,
        mods: KeyMods,
        now_ns: i64,
    ) -> bool {
        match key {
            ClientKey::Up => {
                self.move_song_selection(-1);
                true
            }
            ClientKey::Down => {
                self.move_song_selection(1);
                true
            }
            ClientKey::Enter => {
                if !repeat {
                    self.start_selected_song(now_ns);
                }
                true
            }
            ClientKey::Backspace => {
                self.search.pop();
                self.reset_song_selection_if_needed();
                true
            }
            ClientKey::Escape => {
                if !self.search.is_empty() {
                    self.search.clear();
                    self.reset_song_selection_if_needed();
                } else {
                    self.set_screen(Screen::MainMenu, now_ns);
                }
                true
            }
            ClientKey::Char(c) if !mods.control && !mods.alt && !mods.super_key => {
                if !c.is_control() {
                    self.search.push(c);
                    self.reset_song_selection_if_needed();
                }
                true
            }
            ClientKey::Space if !mods.control && !mods.alt && !mods.super_key => {
                self.search.push(' ');
                self.reset_song_selection_if_needed();
                true
            }
            _ => false,
        }
    }

    fn reset_song_selection_if_needed(&mut self) {
        let filtered = self.filtered_song_indices();
        if !filtered.contains(&self.selected_song) {
            self.selected_song = filtered.first().copied().unwrap_or(0);
        }
        self.song_scroll = 0;
    }

    fn on_skins_key(&mut self, key: ClientKey, repeat: bool, mods: KeyMods, now_ns: i64) -> bool {
        match key {
            ClientKey::Up | ClientKey::Left => {
                self.router_key_navigate(false, repeat, now_ns);
                true
            }
            ClientKey::Down | ClientKey::Right => {
                self.router_key_navigate(true, repeat, now_ns);
                true
            }
            ClientKey::Enter => {
                if !repeat {
                    self.router_key_activate(now_ns);
                }
                true
            }
            ClientKey::Escape => {
                self.set_screen(Screen::MainMenu, now_ns);
                true
            }
            _ => {
                let _ = mods;
                false
            }
        }
    }

    fn on_settings_key(
        &mut self,
        key: ClientKey,
        repeat: bool,
        mods: KeyMods,
        now_ns: i64,
    ) -> bool {
        match key {
            ClientKey::Up => {
                self.router_key_navigate(false, repeat, now_ns);
                true
            }
            ClientKey::Down => {
                self.router_key_navigate(true, repeat, now_ns);
                true
            }
            ClientKey::Left => {
                if self.interaction.focused() != Some(ui::T_SETTINGS_BACK)
                    && self.settings_index < 12
                {
                    self.adjust_setting(self.settings_index, -1, now_ns);
                }
                true
            }
            ClientKey::Right => {
                if self.interaction.focused() != Some(ui::T_SETTINGS_BACK)
                    && self.settings_index < 12
                {
                    self.adjust_setting(self.settings_index, 1, now_ns);
                }
                true
            }
            ClientKey::Enter => {
                if self.interaction.focused() == Some(ui::T_SETTINGS_BACK) {
                    self.router_key_activate(now_ns);
                } else if self.settings_index < 12 {
                    self.adjust_setting(self.settings_index, 1, now_ns);
                }
                true
            }
            ClientKey::Escape => {
                self.set_screen(Screen::MainMenu, now_ns);
                true
            }
            _ => {
                let _ = mods;
                false
            }
        }
    }

    fn on_import_key(&mut self, key: ClientKey, repeat: bool, mods: KeyMods, now_ns: i64) -> bool {
        match key {
            ClientKey::Enter => {
                if !repeat {
                    self.import_from_input(now_ns);
                }
                true
            }
            ClientKey::Backspace => {
                self.import_input.pop();
                true
            }
            ClientKey::Escape => {
                if !self.import_input.is_empty() {
                    self.import_input.clear();
                } else {
                    self.set_screen(Screen::MainMenu, now_ns);
                }
                true
            }
            ClientKey::Char(c) if !mods.control && !mods.alt && !mods.super_key => {
                if !c.is_control() {
                    self.import_input.push(c);
                }
                true
            }
            ClientKey::Space if !mods.control && !mods.alt && !mods.super_key => {
                self.import_input.push(' ');
                true
            }
            _ => false,
        }
    }

    fn on_results_key(&mut self, key: ClientKey, repeat: bool, mods: KeyMods, now_ns: i64) -> bool {
        match key {
            ClientKey::Left | ClientKey::Up => {
                self.router_key_navigate(false, repeat, now_ns);
                true
            }
            ClientKey::Right | ClientKey::Down => {
                self.router_key_navigate(true, repeat, now_ns);
                true
            }
            ClientKey::Enter => {
                if !repeat {
                    self.router_key_activate(now_ns);
                }
                true
            }
            ClientKey::Escape => {
                self.set_screen(Screen::SongSelect, now_ns);
                true
            }
            ClientKey::Char(c) if c.eq_ignore_ascii_case(&'r') => {
                if !repeat {
                    self.motion.clear_overlays();
                    self.start_selected_song(now_ns);
                }
                true
            }
            _ => {
                let _ = mods;
                false
            }
        }
    }

    /// Focus loss: freeze motion clock, clear held inputs, auto-pause
    /// gameplay and stop music.
    pub fn on_focus_lost(&mut self, now_ns: i64) {
        let outcome = self.motion.handle_focus_lost(now_ns);
        let event = self.next_ui_event(UiAction::FocusLost, now_ns);
        let feedback = self.interaction.handle(&event);
        self.process_feedback(feedback, now_ns);
        if outcome.auto_pause_gameplay {
            let playing = self
                .gameplay
                .as_ref()
                .map(|g| g.state() == SessionState::Playing && !g.is_paused())
                .unwrap_or(false);
            if playing {
                self.pause_gameplay(now_ns, true);
            } else if let Some(engine) = &self.audio {
                engine.stop_channel(nagoya_client_audio::AudioChannel::Music);
            }
        }
        self.held_game_keys.clear();
    }

    /// Focus regain: resume/complete motion per config; never synthesizes a
    /// press. Gameplay remains auto-paused until the user resumes.
    pub fn on_focus_gained(&mut self, now_ns: i64) {
        let _ = self.motion.handle_focus_gained(now_ns);
        let event = self.next_ui_event(UiAction::FocusGained, now_ns);
        let feedback = self.interaction.handle(&event);
        self.process_feedback(feedback, now_ns);
    }

    /// Handles window resize/drag-drop import from the OS event loop.
    pub fn on_dropped_file(&mut self, path: PathBuf, now_ns: i64) {
        self.import_path(&path, now_ns);
    }

    /// Current gameplay pause status (tests/diagnostics).
    #[cfg(test)]
    pub fn gameplay_paused(&self) -> bool {
        self.gameplay
            .as_ref()
            .map(|g| g.is_paused())
            .unwrap_or(false)
    }

    /// Saves all persistent state before exit.
    pub fn persist_all(&mut self) {
        let _ = save_settings(&self.paths.settings_file, &self.settings);
        let _ = self.motion_store.save(&self.motion_config);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nagoya_client_skin::config::SkinVersion;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_paths(tag: &str) -> ClientPaths {
        let mut root = std::env::temp_dir();
        root.push(format!(
            "nagoya-client-state-test-{}-{}-{}",
            std::process::id(),
            tag,
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        ClientPaths::from_root(root)
    }

    fn setup_no_audio() -> ClientPaths {
        let paths = temp_paths("state");
        let _ = ClientState::new(paths.clone(), false);
        paths
    }

    fn drive_diagnostic_to_results(state: &mut ClientState, max_circles: usize, until_ns: i64) {
        let circles: Vec<(i64, f64, f64)> = state
            .gameplay
            .as_ref()
            .unwrap()
            .playable
            .circles
            .iter()
            .map(|c| (c.time_ns, c.x as f64 / 256.0, c.y as f64 / 256.0))
            .collect();
        let offset = state.gameplay.as_ref().unwrap().offset_ns;
        let mut next = 0usize;
        let mut presses = 0usize;
        let mut last_press: Option<i64> = None;
        let mut t = 0i64;
        while t <= until_ns && state.screen == Screen::Gameplay {
            if let Some(lp) = last_press {
                if t >= lp + 8_000_000 {
                    state.on_key(ClientKey::Z, false, false, KeyMods::default(), t);
                    last_press = None;
                }
            }
            if next < circles.len() && presses < max_circles {
                let (ct, cx, cy) = circles[next];
                let wc = ct + offset;
                if t + 32_000_000 >= wc {
                    state.gameplay.as_mut().unwrap().cursor_px = (cx, cy);
                }
                if t >= wc {
                    state.on_key(ClientKey::Z, true, false, KeyMods::default(), t);
                    last_press = Some(t);
                    next += 1;
                    presses += 1;
                }
            }
            state.tick(t);
            t += 8_000_000;
        }
        if state.screen == Screen::Gameplay {
            state.tick(t + 2_000_000_000);
        }
    }

    #[test]
    fn full_original_diagnostic_flow_to_results_and_replay() {
        let paths = setup_no_audio();
        let mut state = ClientState::new(paths.clone(), false);
        assert_eq!(state.screen, Screen::MainMenu);
        assert_eq!(state.songs.len(), 1);
        assert!(state.songs[0].playable());
        assert_eq!(state.skin.selected(), "default");
        // Menu keyboard activation (router).
        state.on_key(ClientKey::Enter, true, false, KeyMods::default(), 0);
        assert_eq!(state.screen, Screen::SongSelect);
        // Enter starts the selected diagnostic song.
        state.on_key(ClientKey::Enter, true, false, KeyMods::default(), 0);
        assert_eq!(state.screen, Screen::Gameplay);
        assert!(state.gameplay.is_some());
        drive_diagnostic_to_results(&mut state, 20, 14_000_000_000);
        assert_eq!(state.screen, Screen::Results);
        let result = state.last_result.as_ref().expect("results data");
        assert_eq!(result.outcome, SessionState::Passed);
        assert_eq!(result.counts, [20, 0, 0, 0]);
        assert_eq!(result.grade, "SS");
        assert_eq!(result.replay_verified, Some(true));
        assert!(result
            .replay_path
            .as_ref()
            .map(|p| p.exists())
            .unwrap_or(false));
        // Results -> retry button activation via router (focused default Retry).
        let before_gen = state.next_generation;
        state.on_key(
            ClientKey::Enter,
            true,
            false,
            KeyMods::default(),
            15_000_000_000,
        );
        assert_eq!(state.screen, Screen::Gameplay);
        assert_eq!(state.gameplay.as_ref().unwrap().generation, before_gen);
        // Pause -> Quit to Results.
        state.on_key(
            ClientKey::Escape,
            true,
            false,
            KeyMods::default(),
            15_100_000_000,
        );
        assert!(state.gameplay_paused());
        // Move focus Resume -> Retry -> Quit (two Down) then Enter.
        state.on_key(
            ClientKey::Down,
            true,
            false,
            KeyMods::default(),
            15_200_000_000,
        );
        state.on_key(
            ClientKey::Down,
            true,
            false,
            KeyMods::default(),
            15_210_000_000,
        );
        state.on_key(
            ClientKey::Enter,
            true,
            false,
            KeyMods::default(),
            15_220_000_000,
        );
        assert_eq!(state.screen, Screen::Results);
        assert_eq!(
            state.last_result.as_ref().unwrap().outcome,
            SessionState::Quit
        );
        let _ = std::fs::remove_dir_all(&paths.root);
    }

    #[test]
    fn focus_loss_pauses_and_never_auto_resumes_and_deferred_reload_boundary() {
        let paths = setup_no_audio();
        let mut state = ClientState::new(paths.clone(), false);
        state.on_key(ClientKey::Enter, true, false, KeyMods::default(), 0);
        state.on_key(ClientKey::Enter, true, false, KeyMods::default(), 0);
        state.tick(300_000_000);
        state.on_focus_lost(1_000_000_000);
        assert!(state.gameplay_paused());
        assert!(state.auto_paused);
        assert!(
            state
                .motion
                .snapshot(1_000_000_000)
                .overlays
                .iter()
                .any(|(id, state, _)| *id == 1
                    && *state != nagoya_client_motion::OverlayState::Closed)
        );
        let beatmap_before = state
            .gameplay
            .as_ref()
            .unwrap()
            .beatmap_time_at(5_000_000_000);
        state.on_focus_gained(3_000_000_000);
        assert!(state.gameplay_paused(), "regain must not auto-resume");
        assert_eq!(
            state
                .gameplay
                .as_ref()
                .unwrap()
                .beatmap_time_at(5_000_000_000),
            beatmap_before
        );
        // Resume from pause overlay with Esc.
        state.on_key(
            ClientKey::Escape,
            true,
            false,
            KeyMods::default(),
            3_100_000_000,
        );
        assert!(!state.gameplay_paused());
        assert!(!state.auto_paused);
        // Request deferred skin reload during gameplay.
        let mods = KeyMods {
            control: true,
            alt: true,
            shift: true,
            super_key: false,
        };
        state.on_key(ClientKey::Char('S'), true, false, mods, 3_200_000_000);
        assert!(state.pending_skin_reload);
        assert!(state.pending_skin_token.is_some());
        assert!(state
            .motion
            .snapshot(3_200_000_000)
            .pending_skin_token
            .is_some());
        // Quit to results: pending still visible until return to song select.
        state.on_key(
            ClientKey::Escape,
            true,
            false,
            KeyMods::default(),
            3_300_000_000,
        );
        state.on_key(
            ClientKey::Down,
            true,
            false,
            KeyMods::default(),
            3_310_000_000,
        );
        state.on_key(
            ClientKey::Down,
            true,
            false,
            KeyMods::default(),
            3_320_000_000,
        );
        state.on_key(
            ClientKey::Enter,
            true,
            false,
            KeyMods::default(),
            3_330_000_000,
        );
        assert_eq!(state.screen, Screen::Results);
        assert!(state.pending_skin_reload);
        // Return to song select executes boundary.
        state.on_key(
            ClientKey::Escape,
            true,
            false,
            KeyMods::default(),
            4_000_000_000,
        );
        assert_eq!(state.screen, Screen::SongSelect);
        assert!(!state.pending_skin_reload);
        assert!(state.status_message.contains("reload"));
        let _ = std::fs::remove_dir_all(&paths.root);
    }

    #[test]
    fn settings_adjust_persist_and_restore() {
        let paths = setup_no_audio();
        let mut state = ClientState::new(paths.clone(), false);
        assert_eq!(state.screen, Screen::MainMenu);
        state.on_key(ClientKey::Char('o'), true, false, KeyMods::default(), 0);
        assert_eq!(state.screen, Screen::Settings);
        // Master volume row focused by default; Right raises 5%.
        let before = state.settings.master_volume;
        state.on_key(ClientKey::Right, true, false, KeyMods::default(), 10);
        assert!((state.settings.master_volume - (before + 0.05).min(1.0)).abs() < 1e-4);
        // Down -> Music, etc. Move to audio offset (row 3) and adjust.
        for _ in 0..3 {
            state.on_key(ClientKey::Down, true, false, KeyMods::default(), 20);
        }
        assert_eq!(state.settings_index, 3);
        state.on_key(ClientKey::Right, true, false, KeyMods::default(), 30);
        assert_eq!(state.settings.audio_offset_ms, 5);
        // Move to motion profile (row 10).
        for _ in 0..7 {
            state.on_key(ClientKey::Down, true, false, KeyMods::default(), 40);
        }
        assert_eq!(state.settings_index, 10);
        state.on_key(ClientKey::Right, true, false, KeyMods::default(), 50);
        assert_eq!(state.motion_config.profile, FrontendProfile::OldSkool);
        // Reload from disk: settings and motion config persisted.
        let mut restored = ClientState::new(paths.clone(), false);
        assert!((restored.settings.master_volume - state.settings.master_volume).abs() < 1e-4);
        assert_eq!(restored.settings.audio_offset_ms, 5);
        assert_eq!(restored.motion_config.profile, FrontendProfile::OldSkool);
        // Continue cycling reduced motion to None.
        restored.settings_index = 11;
        restored.adjust_setting(11, 1, 60);
        assert_eq!(
            restored.motion_config.reduced_motion,
            ReducedMotion::Reduced
        );
        restored.adjust_setting(11, 1, 61);
        assert_eq!(restored.motion_config.reduced_motion, ReducedMotion::None);
        // Restore config persisted in memory store.
        let reloaded = ClientState::new(paths.clone(), false);
        assert_eq!(reloaded.motion_config.reduced_motion, ReducedMotion::None);
        let _ = std::fs::remove_dir_all(&paths.root);
    }

    #[test]
    fn skin_import_switch_generation_stress_and_preview_assets() {
        let paths = setup_no_audio();
        let mut state = ClientState::new(paths.clone(), false);
        // Create a valid original skin folder and import it via state.
        let src = paths.root.join("source-skin");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(
            src.join("skin.ini"),
            "[General]\nVersion: 2.6\nName: Original Test Skin\n[Colours]\nCombo1: 10,20,30\nCombo2: 200,100,50\n",
        )
        .unwrap();
        std::fs::write(
            src.join("hitcircle.png"),
            nagoya_client_skin::fixtures::marker_sd_png(),
        )
        .unwrap();
        state.import_path(&src, 0);
        assert!(!state.status_is_error, "{}", state.status_message);
        let stored = state
            .skins
            .iter()
            .find(|s| s.starts_with("source-skin-"))
            .cloned()
            .expect("imported skin listed");
        state.set_screen(Screen::Skins, 0);
        let idx = state.skins.iter().position(|s| s == &stored).unwrap();
        state.selected_skin_index = idx;
        let gen_before = state.skin.generation();
        state.apply_selected_skin(100);
        assert_eq!(state.skin.selected(), stored);
        assert_eq!(state.skin.config().resolved_version, SkinVersion::V2_6);
        assert!(state.skin.generation() > gen_before);
        assert!(state
            .skin
            .texture_handle_for(&crate::skin_runtime::hitcircle_id())
            .is_some());
        // Stress switch back and forth 20 times: every switch increments
        // generation and resolves without panic/state mixing.
        let mut gens = Vec::new();
        for i in 0..20 {
            if i % 2 == 0 {
                state.selected_skin_index = 0; // default
            } else {
                state.selected_skin_index = idx;
            }
            state.apply_selected_skin(200 + i as i64);
            gens.push(state.skin.generation());
        }
        assert!(gens.windows(2).all(|w| w[1] > w[0]));
        assert_eq!(state.skin.selected(), stored);
        let _ = std::fs::remove_dir_all(&paths.root);
    }

    #[test]
    fn search_filter_and_import_error_states_are_explicit() {
        let paths = setup_no_audio();
        let mut state = ClientState::new(paths.clone(), false);
        state.set_screen(Screen::SongSelect, 0);
        for ch in "pulse".chars() {
            state.on_key(ClientKey::Char(ch), true, false, KeyMods::default(), 0);
        }
        assert_eq!(state.search, "pulse");
        assert_eq!(state.filtered_song_indices().len(), 1);
        for ch in "zzz".chars() {
            state.on_key(ClientKey::Char(ch), true, false, KeyMods::default(), 0);
        }
        assert_eq!(state.filtered_song_indices().len(), 0);
        // Backspace clears chars and restores matches.
        for _ in 0..6 {
            state.on_key(ClientKey::Backspace, true, false, KeyMods::default(), 0);
        }
        assert_eq!(state.filtered_song_indices().len(), 1);
        // Esc clears nonempty search first, then back to menu.
        state.on_key(ClientKey::Char('x'), true, false, KeyMods::default(), 0);
        state.on_key(ClientKey::Escape, true, false, KeyMods::default(), 0);
        assert_eq!(state.search, "");
        assert_eq!(state.screen, Screen::SongSelect);
        state.on_key(ClientKey::Escape, true, false, KeyMods::default(), 0);
        assert_eq!(state.screen, Screen::MainMenu);
        // Import invalid path surfaces explicit error.
        state.on_key(ClientKey::Char('i'), true, false, KeyMods::default(), 0);
        assert_eq!(state.screen, Screen::Import);
        for ch in "/no/such/file.osz".chars() {
            state.on_key(ClientKey::Char(ch), true, false, KeyMods::default(), 0);
        }
        state.on_key(ClientKey::Enter, true, false, KeyMods::default(), 0);
        assert!(state.status_is_error);
        assert!(state.status_message.contains("failed") || state.status_message.contains("cannot"));
        let _ = std::fs::remove_dir_all(&paths.root);
    }
}
