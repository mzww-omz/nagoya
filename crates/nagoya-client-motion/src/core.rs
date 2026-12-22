//! Aggregated motion core with injectable wall-clock time and focus
//! freeze/complete policy (motion-system.md §3, §5, §11).

use nagoya_client_render::{DrawCommand, TextAnchor};

use crate::config::{MotionCategory, MotionConfig, ResumeOnFocus};
use crate::machines::{
    ComboBurstMachine, ComboBurstState, CursorMachine, CursorState, JudgementPopups, OverlayStack,
    OverlayState, ScreenMachine, ScreenState, SkinChangeOutcome, SkinSwitchMachine,
    SkinSwitchState, TransitionView,
};

/// Result of handling a focus-loss event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FocusLossOutcome {
    /// Gameplay should auto-pause immediately.
    pub auto_pause_gameplay: bool,
    /// Held key/cursor state was cleared without synthesizing a release click.
    pub held_state_cleared: bool,
}

/// Result of handling a focus-regain event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FocusGainOutcome {
    /// Always false: regaining focus never synthesizes a press.
    pub synthetic_press: bool,
    /// True when configured `resume_on_focus = complete` jumped animations.
    pub completed_instantly: bool,
}

/// Immutable presentation snapshot at one instant (deterministic).
#[derive(Debug, Clone, PartialEq)]
pub struct MotionSnapshot {
    /// Whether the application currently has focus.
    pub focused: bool,
    /// Gameplay auto-paused by focus loss.
    pub auto_paused: bool,
    /// Screen transition view.
    pub screen: TransitionView,
    /// Overlay stack entries `(id, state, progress)`.
    pub overlays: Vec<(u64, OverlayState, f64)>,
    /// Active popup entries `(id, result, scale, alpha)`.
    pub popups: Vec<(u64, String, f64, f64)>,
    /// Combo burst state.
    pub combo_state: ComboBurstState,
    /// Combo burst progress.
    pub combo_progress: f64,
    /// Cursor state.
    pub cursor_state: CursorState,
    /// Cursor scale.
    pub cursor_scale: f64,
    /// Skin switch state.
    pub skin_state: SkinSwitchState,
    /// Skin crossfade progress.
    pub skin_progress: f64,
    /// Visible skin layers (1 or 2).
    pub skin_layers: u8,
    /// Pending deferred skin-switch token, if any.
    pub pending_skin_token: Option<u64>,
}

/// The shared chrome motion core. Chrome animation only: no gameplay
/// judgement, audio or skin-element timing depends on this structure.
#[derive(Debug, Clone)]
pub struct MotionCore {
    config: MotionConfig,
    focused: bool,
    wall_now_ns: i64,
    motion_now_ns: i64,
    paused_total_ns: i64,
    pause_wall_ns: Option<i64>,
    auto_paused: bool,
    screen: ScreenMachine,
    overlays: OverlayStack,
    popups: JudgementPopups,
    combo: ComboBurstMachine,
    cursor: CursorMachine,
    skin: SkinSwitchMachine,
}

impl MotionCore {
    /// Creates a focused motion core at motion time 0.
    pub fn new(config: MotionConfig) -> Self {
        Self {
            config,
            focused: true,
            wall_now_ns: 0,
            motion_now_ns: 0,
            paused_total_ns: 0,
            pause_wall_ns: None,
            auto_paused: false,
            screen: ScreenMachine::new(),
            overlays: OverlayStack::default(),
            popups: JudgementPopups::new(),
            combo: ComboBurstMachine::new(),
            cursor: CursorMachine::new(),
            skin: SkinSwitchMachine::new(),
        }
    }

    /// Current configuration.
    pub fn config(&self) -> &MotionConfig {
        &self.config
    }

    /// Swaps the configuration atomically. In-flight animations retain their
    /// original assignment (config never switches curves mid-animation).
    pub fn set_config(&mut self, config: MotionConfig) {
        self.config = config;
    }

    /// Whether focus is currently held.
    pub fn focused(&self) -> bool {
        self.focused
    }

    /// Motion-domain current time (frozen while unfocused).
    pub fn motion_now_ns(&self) -> i64 {
        self.motion_now_ns
    }

    /// Advances wall-clock time, updating the motion clock unless frozen.
    pub fn advance_to(&mut self, wall_now_ns: i64) {
        if wall_now_ns < self.wall_now_ns {
            // Wall clocks are monotonic in contract; ignore backwards jumps.
            return;
        }
        self.wall_now_ns = wall_now_ns;
        if !self.focused {
            return;
        }
        self.motion_now_ns = wall_now_ns.saturating_sub(self.paused_total_ns);
        let now = self.motion_now_ns;
        let cfg = self.config.clone();
        self.screen.advance(now, &cfg);
        self.overlays.advance(now);
        self.popups.advance(now);
        self.combo.advance(now);
        self.cursor.advance(now);
        self.skin.advance(now);
    }

    /// Focus loss freezes the motion clock, auto-pauses gameplay and clears
    /// held-input state without emitting a synthetic release click.
    pub fn handle_focus_lost(&mut self, wall_now_ns: i64) -> FocusLossOutcome {
        self.advance_to(wall_now_ns);
        if !self.focused {
            return FocusLossOutcome {
                auto_pause_gameplay: self.auto_paused,
                held_state_cleared: false,
            };
        }
        self.focused = false;
        self.pause_wall_ns = Some(wall_now_ns);
        self.auto_paused = true;
        self.cursor.focus_lost(self.motion_now_ns);
        FocusLossOutcome {
            auto_pause_gameplay: true,
            held_state_cleared: true,
        }
    }

    /// Focus regain resumes (or completes) frozen motion; never synthesizes
    /// a press.
    pub fn handle_focus_gained(&mut self, wall_now_ns: i64) -> FocusGainOutcome {
        if self.focused {
            return FocusGainOutcome::default();
        }
        let pause_start = self.pause_wall_ns.take().unwrap_or(wall_now_ns);
        let paused = wall_now_ns.saturating_sub(pause_start).max(0);
        self.paused_total_ns = self.paused_total_ns.saturating_add(paused);
        self.focused = true;
        self.wall_now_ns = wall_now_ns;
        self.motion_now_ns = wall_now_ns.saturating_sub(self.paused_total_ns);
        let now = self.motion_now_ns;
        let mut completed = false;
        if self.config.resume_on_focus == ResumeOnFocus::CompleteInstantly {
            self.screen.complete(now);
            self.overlays.complete(now);
            self.popups.clear();
            self.combo.complete(now);
            self.cursor.complete(now);
            self.skin.complete(now);
            completed = true;
        }
        self.advance_to(wall_now_ns);
        FocusGainOutcome {
            synthetic_press: false,
            completed_instantly: completed,
        }
    }

    /// Whether gameplay is currently auto-paused by focus loss.
    pub fn auto_paused(&self) -> bool {
        self.auto_paused
    }

    /// Explicitly resumes gameplay (e.g. user chooses continue after focus
    /// loss).
    pub fn resume_gameplay(&mut self) {
        self.auto_paused = false;
    }

    fn cfg(&self) -> MotionConfig {
        self.config.clone()
    }

    /// Navigates to a screen (newest intent wins; interruptible).
    pub fn navigate_screen(&mut self, screen: u64, wall_now_ns: i64) {
        self.advance_to(wall_now_ns);
        let cfg = self.cfg();
        self.screen.navigate(screen, self.motion_now_ns, &cfg);
    }

    /// Opens an overlay on the stack.
    pub fn open_overlay(&mut self, id: u64, cancellable: bool, wall_now_ns: i64) -> u64 {
        self.advance_to(wall_now_ns);
        let cfg = self.cfg();
        self.overlays
            .open(id, cancellable, self.motion_now_ns, &cfg)
    }

    /// Instantly clears all overlays (attempt reset / results navigation).
    pub fn clear_overlays(&mut self) {
        self.overlays = OverlayStack::default();
    }

    /// Closes the topmost overlay if cancellable (Esc semantics).
    pub fn close_top_overlay(&mut self, wall_now_ns: i64) -> bool {
        self.advance_to(wall_now_ns);
        let cfg = self.cfg();
        self.overlays.close_top(self.motion_now_ns, &cfg)
    }

    /// Spawns judgement popup feedback.
    pub fn judgement(&mut self, result: &str, wall_now_ns: i64) -> u64 {
        self.advance_to(wall_now_ns);
        let cfg = self.cfg();
        self.popups.spawn(result, self.motion_now_ns, &cfg)
    }

    /// Feeds a combo change to the burst machine.
    pub fn combo_changed(&mut self, combo: u32, wall_now_ns: i64) -> bool {
        self.advance_to(wall_now_ns);
        let cfg = self.cfg();
        self.combo.combo_changed(combo, self.motion_now_ns, &cfg)
    }

    /// Breaks the combo, cancelling burst state.
    pub fn combo_broken(&mut self) {
        self.combo.combo_broken();
    }

    /// Cursor press (returns acknowledgement timestamp == input time).
    pub fn cursor_down(&mut self, wall_now_ns: i64) -> i64 {
        self.advance_to(wall_now_ns);
        let cfg = self.cfg();
        self.cursor.pointer_down(self.motion_now_ns, &cfg);
        wall_now_ns
    }

    /// Cursor release.
    pub fn cursor_up(&mut self, wall_now_ns: i64) {
        self.advance_to(wall_now_ns);
        let cfg = self.cfg();
        self.cursor.pointer_up(self.motion_now_ns, &cfg);
    }

    /// Requests a skin switch (deferred with a visible pending token during
    /// gameplay).
    pub fn request_skin_change(
        &mut self,
        wall_now_ns: i64,
        in_gameplay: bool,
    ) -> SkinChangeOutcome {
        self.advance_to(wall_now_ns);
        let cfg = self.cfg();
        self.skin.request(self.motion_now_ns, &cfg, in_gameplay)
    }

    /// Executes a deferred skin switch on return to song select.
    pub fn return_to_song_select(&mut self, wall_now_ns: i64) -> Option<u64> {
        self.advance_to(wall_now_ns);
        let cfg = self.cfg();
        self.skin.return_to_song_select(self.motion_now_ns, &cfg)
    }

    /// Current deterministic presentation snapshot, advancing the core.
    pub fn snapshot(&mut self, wall_now_ns: i64) -> MotionSnapshot {
        self.advance_to(wall_now_ns);
        let now = self.motion_now_ns;
        MotionSnapshot {
            focused: self.focused,
            auto_paused: self.auto_paused,
            screen: self.screen.view(now),
            overlays: self.overlays.snapshot(now),
            popups: self
                .popups
                .entries()
                .iter()
                .map(|p| (p.id, p.result.clone(), p.scale(now), p.alpha(now)))
                .collect(),
            combo_state: self.combo.state(),
            combo_progress: self.combo.progress(now),
            cursor_state: self.cursor.state(),
            cursor_scale: self.cursor.scale(now),
            skin_state: self.skin.state(),
            skin_progress: self.skin.progress(now),
            skin_layers: self.skin.layers(),
            pending_skin_token: self.skin.pending_token(),
        }
    }

    /// Produces a deterministic renderer command stream for the chrome
    /// snapshot. Tests compare byte-identical streams across frame rates;
    /// the real client composes its own richer UI from [`Self::snapshot`].
    pub fn render_commands(&mut self, wall_now_ns: i64) -> Vec<DrawCommand> {
        let s = self.snapshot(wall_now_ns);
        let mut out = Vec::new();
        out.push(DrawCommand::Clear {
            r: 8,
            g: 10,
            b: 18,
            a: 255,
        });
        // Screen fade wash (alpha decreases as visibility rises).
        let wash = ((1.0 - s.screen.visibility) * 140.0)
            .round()
            .clamp(0.0, 255.0) as u8;
        if wash > 0 {
            out.push(DrawCommand::Rect {
                x_px: 0.0,
                y_px: 0.0,
                width_px: 1024.0,
                height_px: 768.0,
                tint: [10, 14, 24, wash],
            });
        }
        // Overlay dim layer.
        for (id, _, p) in &s.overlays {
            let alpha = (p * 160.0).round().clamp(0.0, 255.0) as u8;
            if alpha > 0 {
                out.push(DrawCommand::Rect {
                    x_px: 0.0,
                    y_px: 0.0,
                    width_px: 1024.0,
                    height_px: 768.0,
                    tint: [0, 0, 0, alpha],
                });
                out.push(DrawCommand::Text {
                    text: format!("OVERLAY {id}"),
                    x_px: 512.0,
                    y_px: 340.0,
                    size_px: 24.0,
                    anchor: TextAnchor::Center,
                    tint: [235, 238, 245, 255],
                });
            }
        }
        // Cursor square scaled by press progress (fixed centre in this
        // headless chrome stream; real UI supplies pointer coordinates).
        let size = 14.0 * s.cursor_scale;
        out.push(DrawCommand::Rect {
            x_px: 512.0 - size / 2.0,
            y_px: 384.0 - size / 2.0,
            width_px: size,
            height_px: size,
            tint: [255, 255, 255, 230],
        });
        // Judgement popups.
        for (id, label, scale, alpha) in &s.popups {
            let a = (alpha * 255.0).round().clamp(0.0, 255.0) as u8;
            if a > 0 {
                out.push(DrawCommand::Text {
                    text: format!("{label} {id}"),
                    x_px: 512.0,
                    y_px: 260.0,
                    size_px: 20.0 * scale,
                    anchor: TextAnchor::Center,
                    tint: [255, 224, 120, a],
                });
            }
        }
        // Combo burst ring proxy.
        if s.combo_state == ComboBurstState::Bursting {
            let p = s.combo_progress;
            let size = 40.0 + 120.0 * p;
            out.push(DrawCommand::Rect {
                x_px: 512.0 - size / 2.0,
                y_px: 192.0 - size / 2.0,
                width_px: size,
                height_px: size,
                tint: [255, 190, 60, ((1.0 - p) * 180.0).round() as u8],
            });
        }
        // Skin crossfade progress bar (two-layer indicator).
        if s.skin_state == SkinSwitchState::Crossfading {
            out.push(DrawCommand::Rect {
                x_px: 24.0,
                y_px: 740.0,
                width_px: 240.0 * s.skin_progress,
                height_px: 4.0,
                tint: [90, 200, 255, 220],
            });
        }
        out
    }

    // Accessors used by richer UI composition and tests.
    /// Current screen transition view.
    pub fn screen_view(&self, wall_now_ns: i64) -> TransitionView {
        let motion_now = if self.focused {
            wall_now_ns.saturating_sub(self.paused_total_ns)
        } else {
            self.motion_now_ns
        };
        self.screen.view(motion_now)
    }

    /// Current module category assignment (for settings UI).
    pub fn effective_assignment(&self, category: MotionCategory) -> crate::config::CurveAssignment {
        self.config.effective(category)
    }

    /// Number of completed screen transitions (diagnostics).
    pub fn screen_completion_events(&self) -> u64 {
        self.screen.completion_events()
    }

    /// Number of popups evicted by the concurrency bound.
    pub fn popup_evictions(&self) -> u64 {
        self.popups.evicted_count()
    }

    /// Number of started combo bursts.
    pub fn combo_burst_count(&self) -> u64 {
        self.combo.burst_count()
    }

    /// Number of cursor press acknowledgements.
    pub fn cursor_press_count(&self) -> u64 {
        self.cursor.press_count()
    }

    /// Whether screen machine is in a given state.
    pub fn screen_state(&self) -> ScreenState {
        self.screen.view(self.motion_now_ns).state
    }
}
