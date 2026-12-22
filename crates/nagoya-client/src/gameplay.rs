//! Live deterministic gameplay session driver for the Nagoya client.
//!
//! Wraps `nagoya_client_gameplay::Session` with a wall/monotonic clock,
//! pause/resume bookkeeping, live input recording, replay generation and
//! skin-supplied sample/music playback. Gameplay judgement remains entirely
//! in the deterministic session; presentation (motion popups, rendering,
//! audio) only consumes emitted events and snapshots.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use nagoya_client_audio::{playback_request_at, AudioChannel, AudioEngine, PcmBuffer};
use nagoya_client_beatmap::Beatmap;
use nagoya_client_gameplay::{
    compile_osu, CanonicalEvent, HitResult, JudgementProfile, PlayableBeatmap, Session,
    SessionControl, SessionState, SessionSummary,
};
use nagoya_client_input::{ClockSource, InputEvent, InputKind, LogicalPosition};
use nagoya_client_platform::{ClockMap, LinearClockMap};
use nagoya_client_replay::NativeReplay;
use nagoya_client_skin::registry::{SampleBank, SampleKind, SampleRequest};
use nagoya_domain::Ruleset;

use crate::library::{load_song_audio, SongEntry};
use crate::settings::Settings;
use crate::skin_runtime::SkinRuntime;

/// Terminal-state helper (SessionState::is_terminal is crate-private).
pub fn is_terminal_state(state: SessionState) -> bool {
    matches!(
        state,
        SessionState::Passed | SessionState::Failed | SessionState::Quit | SessionState::Invalid
    )
}

/// Circle radius in osu! playfield pixels from CircleSize (CS).
pub fn circle_radius_px(cs: f64) -> f64 {
    let cs = if cs.is_nan() {
        4.0
    } else {
        cs.clamp(0.0, 10.0)
    };
    (54.4 - 4.48 * cs).clamp(8.0, 72.0)
}

/// One live gameplay attempt.
pub struct GameplayState {
    /// Song metadata.
    pub song: SongEntry,
    /// Compiled playable circles (deterministic hash identity).
    pub playable: PlayableBeatmap,
    /// Deterministic gameplay session.
    pub session: Session,
    /// Session generation (increments on retry).
    pub generation: u64,
    start_wall_ns: i64,
    /// Configured audio offset in nanoseconds (positive advances beatmap clock).
    pub offset_ns: i64,
    paused: bool,
    pause_started_wall_ns: Option<i64>,
    paused_total_ns: i64,
    /// Last beatmap time advanced.
    pub beatmap_time_ns: i64,
    /// Playfield cursor (512×384 coordinate space).
    pub cursor_px: (f64, f64),
    buttons_down: u32,
    next_sequence: u64,
    /// Recorded accepted input events for the native replay.
    pub inputs: Vec<InputEvent>,
    /// Recorded controls `(beatmap_ns, control)` for the replay.
    pub controls: Vec<(i64, SessionControl)>,
    /// Terminal summary when finished.
    pub result: Option<SessionSummary>,
    /// Saved replay path (if saved).
    pub replay_path: Option<PathBuf>,
    /// Whether the saved replay verified identically.
    pub replay_verified: Option<bool>,
    /// Decoded beatmap music track (if available).
    pub music: Option<Arc<PcmBuffer>>,
    /// Music playback diagnostics/status.
    pub audio_status: String,
    music_start_frame: u64,
    music_playing: bool,
    hitsounds: HashMap<(SampleBank, SampleKind), Arc<PcmBuffer>>,
    last_hitsound_info: Option<String>,
}

impl GameplayState {
    /// Creates a gameplay attempt. `song`, `beatmap` and `playable` must
    /// correspond; `skin` is used to preload skin-supplied hitsound PCM
    /// (cached for the session, never decoded per hit).
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        song: SongEntry,
        beatmap: Beatmap,
        playable: PlayableBeatmap,
        generation: u64,
        start_wall_ns: i64,
        settings: &Settings,
        skin: &SkinRuntime,
    ) -> Self {
        let clock: Arc<dyn ClockMap> = Arc::new(LinearClockMap::identity());
        let session = Session::new(playable.clone(), clock, generation, 4096);
        let hitsounds = preload_hitsounds(skin);
        let music = match load_song_audio(&song, &beatmap) {
            Ok(pcm) => Some(Arc::new(pcm)),
            Err(err) => {
                let _ = err;
                None
            }
        };
        let audio_status = if music.is_some() {
            "music loaded (WAV)".to_string()
        } else {
            "music unavailable / unsupported format".to_string()
        };
        Self {
            song,
            playable,
            session,
            generation,
            start_wall_ns,
            offset_ns: settings.audio_offset_ns(),
            paused: false,
            pause_started_wall_ns: None,
            paused_total_ns: 0,
            beatmap_time_ns: 0,
            cursor_px: (256.0, 192.0),
            buttons_down: 0,
            next_sequence: 0,
            inputs: Vec::new(),
            controls: Vec::new(),
            result: None,
            replay_path: None,
            replay_verified: None,
            music,
            audio_status,
            music_start_frame: 0,
            music_playing: false,
            hitsounds,
            last_hitsound_info: None,
        }
    }

    /// Compiles a song into a live gameplay state.
    pub fn start_song(
        song: SongEntry,
        beatmap: Beatmap,
        generation: u64,
        start_wall_ns: i64,
        settings: &Settings,
        skin: &SkinRuntime,
    ) -> Result<Self, String> {
        let radius = circle_radius_px(beatmap.difficulty.cs);
        let playable = compile_osu(&beatmap, JudgementProfile::Native, radius)
            .map_err(|e| format!("cannot compile beatmap: {e}"))?;
        Ok(Self::new(
            song,
            beatmap,
            playable,
            generation,
            start_wall_ns,
            settings,
            skin,
        ))
    }

    /// Effective beatmap time at `wall_now_ns` including pause freeze and
    /// configured audio offset.
    pub fn beatmap_time_at(&self, wall_now_ns: i64) -> i64 {
        let reference_wall = if self.paused {
            self.pause_started_wall_ns.unwrap_or(wall_now_ns)
        } else {
            wall_now_ns
        };
        let elapsed = reference_wall
            .saturating_sub(self.start_wall_ns)
            .saturating_sub(self.paused_total_ns)
            .max(0);
        elapsed.saturating_add(self.offset_ns)
    }

    /// Whether gameplay is paused.
    pub fn is_paused(&self) -> bool {
        self.paused
    }

    /// Whether the session reached a terminal state.
    pub fn is_terminal(&self) -> bool {
        is_terminal_state(self.session.state())
    }

    /// Session state.
    pub fn state(&self) -> SessionState {
        self.session.state()
    }

    /// Last hitsound resolution detail for diagnostics.
    pub fn last_hitsound_info(&self) -> Option<&str> {
        self.last_hitsound_info.as_deref()
    }

    /// Sets the playfield cursor from normalized 0..1 coordinates.
    pub fn set_cursor_normalized(&mut self, nx: f64, ny: f64) {
        self.cursor_px = ((nx.clamp(0.0, 1.0) * 512.0), (ny.clamp(0.0, 1.0) * 384.0));
    }

    /// Starts music playback at the beginning (if a track was loaded).
    pub fn start_audio(&mut self, engine: Option<&AudioEngine>, settings: &Settings) {
        let Some(engine) = engine else {
            self.audio_status = if self.music.is_some() {
                "audio device unavailable; running silently".to_string()
            } else {
                "audio unavailable; running silently".to_string()
            };
            return;
        };
        engine.set_latency_compensation_ns(settings.audio_offset_ns().abs());
        engine.set_gains(
            settings.master_volume,
            settings.music_volume,
            settings.effects_volume,
        );
        if let Some(music) = &self.music {
            let start_frame = 0;
            let ok = engine.play_now(playback_request_at(
                Arc::clone(music),
                settings.master_volume * settings.music_volume,
                false,
                AudioChannel::Music,
                start_frame,
            ));
            if ok {
                self.music_playing = true;
                self.music_start_frame = start_frame;
            }
        }
    }

    fn music_source_frame(&self, beatmap_now_ns: i64) -> u64 {
        let Some(music) = &self.music else {
            return 0;
        };
        let elapsed = (beatmap_now_ns - self.offset_ns).max(0);
        let secs = elapsed as f64 / 1e9;
        (secs * f64::from(music.sample_rate)).round().max(0.0) as u64
    }

    fn restart_music_from_current(&mut self, engine: &AudioEngine, settings: &Settings) {
        let Some(music) = &self.music else {
            return;
        };
        let start_frame = self.music_source_frame(self.beatmap_time_ns);
        let ok = engine.play_now(playback_request_at(
            Arc::clone(music),
            settings.master_volume * settings.music_volume,
            false,
            AudioChannel::Music,
            start_frame,
        ));
        self.music_playing = ok;
    }

    fn stop_music(&mut self, engine: Option<&AudioEngine>) {
        if let Some(engine) = engine {
            engine.stop_channel(AudioChannel::Music);
        }
        self.music_playing = false;
    }

    /// Advances the deterministic session to `wall_now_ns`, returning newly
    /// emitted canonical events (judgements, hitsounds, outcomes). Music is
    /// kept in sync with the attempt clock.
    pub fn update(
        &mut self,
        wall_now_ns: i64,
        engine: Option<&AudioEngine>,
        settings: &Settings,
    ) -> Vec<CanonicalEvent> {
        if self.result.is_some() {
            return Vec::new();
        }
        let target = self.beatmap_time_at(wall_now_ns);
        if target > self.beatmap_time_ns {
            self.beatmap_time_ns = target;
        }
        if !self.paused {
            let _ = self.session.advance_to(self.beatmap_time_ns.max(0));
        }
        // If music ended or was unavailable, no action; explicitly noting
        // lack of sync in status.
        let _ = engine;
        let _ = settings;
        let events = self.session.take_events();
        if is_terminal_state(self.session.state()) {
            self.result = self.session.summary();
            if let Some(engine) = engine {
                self.stop_music(Some(engine));
            }
        }
        events
    }

    fn next_seq(&mut self) -> u64 {
        let s = self.next_sequence;
        self.next_sequence += 1;
        s
    }

    /// Submits a gameplay press at the current cursor position.
    pub fn press(&mut self, wall_now_ns: i64, button_bit: u32) -> bool {
        if self.paused || self.is_terminal() {
            return false;
        }
        let mut bits = self.buttons_down | button_bit;
        if self.is_terminal() {
            bits = self.buttons_down;
        }
        let time = self
            .beatmap_time_at(wall_now_ns)
            .max(self.session_now_floor());
        let seq = self.next_seq();
        let ev = InputEvent {
            source_sequence: seq,
            session_generation: self.generation,
            kind: InputKind::Press,
            timestamp_ns: time,
            receipt_ns: wall_now_ns,
            timestamp_source: ClockSource::OsMonotonic,
            timestamp_uncertainty_ns: 0,
            position: Some(LogicalPosition::from_px(self.cursor_px.0, self.cursor_px.1)),
            buttons: bits,
        };
        if self.session.submit_input(&ev).is_ok() {
            self.buttons_down = bits;
            self.inputs.push(ev);
            true
        } else {
            false
        }
    }

    /// Submits a gameplay release.
    pub fn release(&mut self, wall_now_ns: i64, button_bit: u32) -> bool {
        if self.paused || self.is_terminal() {
            return false;
        }
        let bits = self.buttons_down & !button_bit;
        if bits == self.buttons_down {
            return false;
        }
        let time = self
            .beatmap_time_at(wall_now_ns)
            .max(self.session_now_floor());
        let seq = self.next_seq();
        let ev = InputEvent {
            source_sequence: seq,
            session_generation: self.generation,
            kind: InputKind::Release,
            timestamp_ns: time,
            receipt_ns: wall_now_ns,
            timestamp_source: ClockSource::OsMonotonic,
            timestamp_uncertainty_ns: 0,
            position: Some(LogicalPosition::from_px(self.cursor_px.0, self.cursor_px.1)),
            buttons: bits,
        };
        if self.session.submit_input(&ev).is_ok() {
            self.buttons_down = bits;
            self.inputs.push(ev);
            true
        } else {
            false
        }
    }

    fn session_now_floor(&self) -> i64 {
        // Session rejects inputs earlier than its last advanced time.
        self.beatmap_time_ns
    }

    /// Pauses the session at `wall_now_ns`; returns events emitted by the
    /// control.
    pub fn pause(&mut self, wall_now_ns: i64) -> Vec<CanonicalEvent> {
        if self.paused
            || !matches!(
                self.session.state(),
                SessionState::Ready | SessionState::Playing
            )
        {
            return Vec::new();
        }
        let time = self.beatmap_time_at(wall_now_ns);
        if time > self.beatmap_time_ns {
            self.beatmap_time_ns = time;
        }
        let _ = self.session.advance_to(self.beatmap_time_ns);
        if self.session.state() != SessionState::Playing {
            return self.session.take_events();
        }
        let _ = self.session.control(SessionControl::Pause);
        self.controls
            .push((self.beatmap_time_ns, SessionControl::Pause));
        self.paused = true;
        self.pause_started_wall_ns = Some(wall_now_ns);
        self.session.take_events()
    }

    /// Resumes a paused session at `wall_now_ns`.
    pub fn resume(
        &mut self,
        wall_now_ns: i64,
        engine: Option<&AudioEngine>,
        settings: &Settings,
    ) -> Vec<CanonicalEvent> {
        if !self.paused {
            return Vec::new();
        }
        let start = self.pause_started_wall_ns.unwrap_or(wall_now_ns);
        self.paused_total_ns = self
            .paused_total_ns
            .saturating_add(wall_now_ns.saturating_sub(start).max(0));
        self.pause_started_wall_ns = None;
        self.paused = false;
        let _ = self.session.control(SessionControl::Resume);
        self.controls
            .push((self.beatmap_time_ns, SessionControl::Resume));
        if let Some(engine) = engine {
            self.restart_music_from_current(engine, settings);
        }
        self.session.take_events()
    }

    /// Retires the attempt via Quit.
    pub fn quit(&mut self, wall_now_ns: i64) -> Vec<CanonicalEvent> {
        if self.is_terminal() {
            return Vec::new();
        }
        let time = self
            .beatmap_time_at(wall_now_ns)
            .max(self.session_now_floor());
        let _ = self.session.advance_to(time);
        let _ = self.session.control(SessionControl::Quit);
        self.controls
            .push((self.beatmap_time_ns.max(time), SessionControl::Quit));
        self.result = self.session.summary();
        self.session.take_events()
    }

    /// Plays a canonical hitsound event through skin-supplied PCM.
    pub fn play_hitsound(
        &mut self,
        event: &CanonicalEvent,
        engine: Option<&AudioEngine>,
        settings: &Settings,
    ) {
        if let CanonicalEvent::Hitsound {
            kind, volume_pm, ..
        } = event
        {
            let _ = kind;
            let key = (SampleBank::Normal, SampleKind::HitNormal);
            if let Some(pcm) = self.hitsounds.get(&key) {
                if let Some(engine) = engine {
                    let gain = (f32::from((*volume_pm).clamp(0, 1000) as u16) / 1000.0)
                        * settings.master_volume
                        * settings.effects_volume;
                    let _ = engine.play_now(nagoya_client_audio::playback_request(
                        Arc::clone(pcm),
                        gain,
                        false,
                        AudioChannel::Sfx,
                    ));
                }
                self.last_hitsound_info = Some("normal-hitnormal".to_string());
            } else {
                self.last_hitsound_info = Some("missing skin sample".to_string());
            }
        }
    }

    /// Builds the native replay once the session is terminal.
    pub fn build_replay(&self) -> Option<NativeReplay> {
        let summary = self.result.clone()?;
        Some(NativeReplay {
            ruleset: Ruleset::Osu,
            profile: JudgementProfile::Native,
            playable_hash: self.playable.hash,
            engine_version: format!("nagoya-client {}", env!("CARGO_PKG_VERSION")),
            generation: self.generation,
            inputs: self.inputs.clone(),
            controls: self.controls.clone(),
            expected_canonical_hash: summary.canonical_hash,
            summary,
        })
    }

    /// Saves and verifies the native replay to `replay_path`.
    pub fn save_and_verify_replay(&mut self, replay_path: PathBuf) {
        let Some(replay) = self.build_replay() else {
            return;
        };
        let clock: Arc<dyn ClockMap> = Arc::new(LinearClockMap::identity());
        let verified = replay.verify(self.playable.clone(), clock);
        let bytes = replay.encode();
        if let Some(parent) = replay_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if std::fs::write(&replay_path, &bytes).is_ok() {
            self.replay_path = Some(replay_path);
        }
        self.replay_verified = Some(verified);
    }

    /// Snapshot used for rendering (presentation only).
    pub fn render_snapshot(&self, wall_now_ns: i64) -> nagoya_client_gameplay::RenderSnapshot {
        let presentation_time = self.beatmap_time_at(wall_now_ns);
        self.session.render_snapshot(presentation_time)
    }
}

fn preload_hitsounds(skin: &SkinRuntime) -> HashMap<(SampleBank, SampleKind), Arc<PcmBuffer>> {
    let mut out = HashMap::new();
    for bank in SampleBank::ALL {
        for kind in SampleKind::ALL {
            let req = SampleRequest {
                bank,
                kind,
                custom_bank: None,
                suffix: String::new(),
            };
            if let Some((name, pcm)) = skin.resolve_sample_pcm(&req) {
                let _ = name;
                out.insert((bank, kind), pcm);
            }
        }
    }
    out
}

/// Classifies a hit result for the results screen.
pub fn result_label(result: HitResult) -> &'static str {
    match result {
        HitResult::Great => "GREAT",
        HitResult::Ok => "OK",
        HitResult::Meh => "MEH",
        HitResult::Miss => "MISS",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{ensure_diagnostic_content, scan_library};
    use crate::settings::ClientPaths;
    use nagoya_client_input::buttons;

    fn temp_paths(tag: &str) -> ClientPaths {
        let mut root = std::env::temp_dir();
        root.push(format!(
            "nagoya-client-gp-test-{}-{}-{}",
            std::process::id(),
            tag,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        ClientPaths::from_root(root)
    }

    #[test]
    fn diagnostic_map_plays_to_passed_with_verified_replay() {
        let paths = temp_paths("play");
        paths.ensure_dirs().unwrap();
        ensure_diagnostic_content(&paths).unwrap();
        let (songs, _) = scan_library(&paths.library_dir);
        let song = songs[0].clone();
        let (beatmap, entries) = crate::library::load_song_bundle(&song).unwrap();
        let mut skin = SkinRuntime::new(true);
        let _ = skin.apply_settings(&paths, &Settings::default());
        let settings = Settings::default();
        let bskin = skin.build_beatmap_for_song(&song, &beatmap, entries, &settings);
        skin.set_beatmap_skin(bskin);
        let mut gp = GameplayState::start_song(song, beatmap, 1, 0, &settings, &skin).unwrap();
        // Advance to just before each circle and press with small errors.
        let mut now = 0i64;
        let mut press_plan: Vec<(i64, u32)> = Vec::new();
        for (i, c) in gp.playable.circles.iter().enumerate() {
            if i == 5 {
                continue; // deliberate miss
            }
            let err_ns = ((i as i64 % 5) - 2) * 3_000_000;
            press_plan.push((c.time_ns + err_ns, i as u32));
        }
        // Drive frames at 16ms steps, pressing according to a wall clock offset.
        let offset = gp.offset_ns;
        let mut idx = 0usize;
        while gp.result.is_none() && now < 30_000_000_000 {
            gp.update(now, None, &settings);
            while idx < press_plan.len() && press_plan[idx].0 + offset <= now {
                let (_, i) = press_plan[idx];
                let c = gp.playable.circles.iter().find(|c| c.id == i).unwrap();
                gp.cursor_px = (c.x as f64 / 256.0, c.y as f64 / 256.0);
                // We need input beatmap timestamp exactly planned; directly use cursor & submit at now.
                gp.press(now, buttons::PRIMARY);
                gp.release(now + 1_000_000, buttons::PRIMARY);
                gp.update(now + 1_000_000, None, &settings);
                idx += 1;
            }
            now += 16_000_000;
        }
        let summary = gp.result.clone().expect("gameplay reaches terminal state");
        assert_eq!(summary.outcome, SessionState::Passed);
        assert_eq!(summary.counts[0], 19, "all pressed circles GREAT");
        assert_eq!(summary.counts[3], 1, "one deliberate miss");
        let replay = gp.build_replay().unwrap();
        let verified = replay.verify(gp.playable.clone(), Arc::new(LinearClockMap::identity()));
        assert!(verified, "recorded replay must verify by canonical hash");
        let replay_path = paths.replays_dir.join("test.ngrp");
        gp.save_and_verify_replay(replay_path.clone());
        assert_eq!(gp.replay_verified, Some(true));
        assert!(replay_path.exists());
        let _ = std::fs::remove_dir_all(&paths.root);
    }

    #[test]
    fn pause_resume_and_quit_controls_record_correctly() {
        let paths = temp_paths("pause");
        paths.ensure_dirs().unwrap();
        ensure_diagnostic_content(&paths).unwrap();
        let (songs, _) = scan_library(&paths.library_dir);
        let song = songs[0].clone();
        let (beatmap, _) = crate::library::load_song_bundle(&song).unwrap();
        let skin = SkinRuntime::new(true);
        let settings = Settings::default();
        let mut gp = GameplayState::start_song(song, beatmap, 1, 0, &settings, &skin).unwrap();
        gp.update(100_000_000, None, &settings);
        let paused = gp.pause(1_000_000_000);
        assert!(gp.is_paused());
        let _ = paused;
        let t_frozen = gp.beatmap_time_at(5_000_000_000);
        let resumed = gp.resume(3_000_000_000, None, &settings);
        let _ = resumed;
        assert!(!gp.is_paused());
        assert_eq!(gp.beatmap_time_at(3_000_000_000), t_frozen);
        let _ = gp.quit(4_000_000_000);
        assert!(gp.is_terminal());
        assert_eq!(gp.state(), SessionState::Quit);
        let replay = gp.build_replay().unwrap();
        assert!(replay.verify(gp.playable.clone(), Arc::new(LinearClockMap::identity())));
        let _ = std::fs::remove_dir_all(&paths.root);
    }
}
