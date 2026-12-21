//! Time-based, interruptible motion state machines (motion-system.md §4,
//! §11). All evaluations are pure functions of wall-clock timestamps;
//! frame count never enters any machine.

use crate::config::{CurveAssignment, MotionCategory, MotionConfig};
use crate::curve::CurveId;

const NS_PER_MS: i64 = 1_000_000;

#[derive(Debug, Clone, Copy)]
struct Anim {
    start_ns: i64,
    duration_ms: u32,
    curve: CurveId,
    step_count: Option<u8>,
    from: f64,
    to: f64,
}

impl Anim {
    fn instant(value: f64, now: i64) -> Self {
        Self {
            start_ns: now,
            duration_ms: 0,
            curve: CurveId::Linear,
            step_count: None,
            from: value,
            to: value,
        }
    }

    fn new(from: f64, to: f64, start_ns: i64, assignment: CurveAssignment) -> Self {
        Self {
            start_ns,
            duration_ms: assignment.duration_ms,
            curve: assignment.curve,
            step_count: assignment.step_count,
            from,
            to,
        }
    }

    fn duration_ns(&self) -> i64 {
        i64::from(self.duration_ms) * NS_PER_MS
    }

    fn done(&self, now: i64) -> bool {
        now - self.start_ns >= self.duration_ns()
    }

    fn value(&self, now: i64) -> f64 {
        if self.duration_ms == 0 {
            return self.to;
        }
        let elapsed = (now - self.start_ns).max(0) as f64 / NS_PER_MS as f64;
        let t = (elapsed / f64::from(self.duration_ms)).clamp(0.0, 1.0);
        let p = match self.curve {
            CurveId::StepRetro => CurveId::step_retro(t, self.step_count.unwrap_or(6)),
            other => other.evaluate(t, f64::from(self.duration_ms)),
        };
        let value = self.from + (self.to - self.from) * p;
        if self.curve == CurveId::Settle {
            // Bounded overshoot guarantee (≤10%).
            let max = self.to.max(self.from) + (self.to - self.from).abs() * 0.10;
            value.clamp(
                self.to.min(self.from) - (self.to - self.from).abs() * 0.001,
                max,
            )
        } else {
            value
        }
    }
}

// ---------------------------------------------------------------------------
// Screen transition machine (§4.1)
// ---------------------------------------------------------------------------

/// State of the screen transition machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenState {
    /// No screen shown yet.
    Idle,
    /// Target screen entering.
    Entering,
    /// Screen stable/active.
    Active,
    /// Leaving the current screen toward a pending target.
    Exiting,
    /// An in-flight transition was interrupted; reversing from current progress.
    Interrupted,
}

/// Presentation view of a screen transition.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TransitionView {
    /// Machine state.
    pub state: ScreenState,
    /// Stable current screen id (last fully active target).
    pub current: Option<u64>,
    /// Target screen id of the current/pending transition.
    pub target: Option<u64>,
    /// Visibility of the target screen in `0..=1` (enter progress).
    pub visibility: f64,
    /// Total number of interrupted transitions (diagnostic).
    pub interrupted_count: u64,
}

/// Interruptible screen transition machine.
#[derive(Debug, Clone)]
pub struct ScreenMachine {
    state: ScreenState,
    current: Option<u64>,
    target: Option<u64>,
    pending_target: Option<u64>,
    anim: Anim,
    interrupted_count: u64,
    completion_events: u64,
}

impl Default for ScreenMachine {
    fn default() -> Self {
        Self::new()
    }
}

impl ScreenMachine {
    /// Creates an idle machine.
    pub fn new() -> Self {
        Self {
            state: ScreenState::Idle,
            current: None,
            target: None,
            pending_target: None,
            anim: Anim::instant(0.0, 0),
            interrupted_count: 0,
            completion_events: 0,
        }
    }

    /// Requests navigation to `screen`, interrupting any in-flight
    /// transition from the current visual progress (newest intent wins).
    pub fn navigate(&mut self, screen: u64, now: i64, config: &MotionConfig) {
        self.advance(now, config);
        if self.state == ScreenState::Active && self.current == Some(screen) {
            return;
        }
        if self.state == ScreenState::Idle {
            self.current = None;
            self.target = Some(screen);
            self.pending_target = None;
            let assignment = config.effective(MotionCategory::ScreenEnter);
            if assignment.duration_ms == 0 {
                self.current = Some(screen);
                self.anim = Anim::instant(1.0, now);
                self.state = ScreenState::Active;
                self.completion_events += 1;
            } else {
                self.anim = Anim::new(0.0, 1.0, now, assignment);
                self.state = ScreenState::Entering;
            }
            return;
        }
        if self.state == ScreenState::Active {
            let previous = self.current;
            self.current = previous;
            self.target = Some(screen);
            self.pending_target = Some(screen);
            let assignment = config.effective(MotionCategory::ScreenExit);
            if assignment.duration_ms == 0 {
                // Instant: cut to target.
                self.current = Some(screen);
                self.target = Some(screen);
                self.pending_target = None;
                self.anim = Anim::instant(1.0, now);
                self.state = ScreenState::Active;
                self.completion_events += 1;
            } else {
                self.anim = Anim::new(1.0, 0.0, now, assignment);
                self.state = ScreenState::Exiting;
            }
            return;
        }
        // Interrupt an in-flight transition: newest intent wins, reverse
        // from current visual progress (never jump back to 0).
        let p = self.anim.value(now).clamp(0.0, 1.0);
        self.interrupted_count += 1;
        self.pending_target = Some(screen);
        self.target = Some(screen);
        let base = config.effective(MotionCategory::ScreenExit);
        let scale = if self.state == ScreenState::Exiting {
            p
        } else {
            1.0 - p
        };
        let mut assignment = base;
        assignment.duration_ms = (f64::from(base.duration_ms) * scale).round().max(0.0) as u32;
        if assignment.duration_ms == 0 {
            // Immediate reverse to 0 then enter target (still two phases).
            self.anim = Anim::instant(0.0, now);
            self.current = None;
        } else {
            self.anim = Anim::new(p, 0.0, now, assignment);
        }
        self.state = ScreenState::Interrupted;
        self.advance(now, config);
    }

    /// Advances phase transitions at `now`.
    pub fn advance(&mut self, now: i64, config: &MotionConfig) {
        match self.state {
            ScreenState::Entering => {
                if self.anim.done(now) {
                    self.current = self.target;
                    self.pending_target = None;
                    self.anim = Anim::instant(1.0, now);
                    self.state = ScreenState::Active;
                    self.completion_events += 1;
                }
            }
            ScreenState::Exiting | ScreenState::Interrupted => {
                if self.anim.done(now) {
                    // Screen content became fully hidden at the exact
                    // boundary; start entering the newest pending target from
                    // that timestamp so long frame jumps land at true f(t).
                    let boundary = self.anim.start_ns.saturating_add(self.anim.duration_ns());
                    let next = self.pending_target.or(self.target);
                    self.target = next;
                    let assignment = config.effective(MotionCategory::ScreenEnter);
                    if assignment.duration_ms == 0 {
                        self.current = next;
                        self.pending_target = None;
                        self.anim = Anim::instant(1.0, now);
                        self.state = ScreenState::Active;
                        self.completion_events += 1;
                    } else {
                        self.anim = Anim::new(0.0, 1.0, boundary, assignment);
                        self.state = ScreenState::Entering;
                        if self.anim.done(now) {
                            self.advance(now, config);
                        }
                    }
                }
            }
            ScreenState::Idle | ScreenState::Active => {}
        }
    }

    /// Completes any in-flight animation immediately (focus `complete` policy).
    pub fn complete(&mut self, now: i64) {
        match self.state {
            ScreenState::Entering => {
                self.current = self.target;
                self.pending_target = None;
                self.anim = Anim::instant(1.0, now);
                self.state = ScreenState::Active;
                self.completion_events += 1;
            }
            ScreenState::Exiting | ScreenState::Interrupted => {
                let next = self.pending_target.or(self.target);
                self.current = next;
                self.target = next;
                self.pending_target = None;
                self.anim = Anim::instant(1.0, now);
                self.state = ScreenState::Active;
                self.completion_events += 1;
            }
            _ => {}
        }
    }

    /// Current presentation view.
    pub fn view(&self, now: i64) -> TransitionView {
        let visibility = match self.state {
            ScreenState::Idle => 0.0,
            ScreenState::Active => 1.0,
            _ => self.anim.value(now).clamp(0.0, 1.0),
        };
        TransitionView {
            state: self.state,
            current: self.current,
            target: self.target.or(self.pending_target),
            visibility,
            interrupted_count: self.interrupted_count,
        }
    }

    /// Number of completed transitions (diagnostic; stale completions are
    /// never emitted after a cancel).
    pub fn completion_events(&self) -> u64 {
        self.completion_events
    }
}

// ---------------------------------------------------------------------------
// Overlay machine + bounded stack (§4.2)
// ---------------------------------------------------------------------------

/// State of an overlay instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayState {
    /// Fully closed.
    Closed,
    /// Opening.
    Opening,
    /// Fully open.
    Open,
    /// Closing.
    Closing,
}

/// One overlay instance with open/close reversal.
#[derive(Debug, Clone)]
pub struct Overlay {
    /// Stable overlay id.
    pub id: u64,
    /// Whether Esc/back may close it.
    pub cancellable: bool,
    state: OverlayState,
    anim: Anim,
}

impl Overlay {
    fn new(id: u64, cancellable: bool, now: i64, config: &MotionConfig) -> Self {
        let mut overlay = Self {
            id,
            cancellable,
            state: OverlayState::Closed,
            anim: Anim::instant(0.0, now),
        };
        overlay.open(now, config);
        overlay
    }

    /// Opens (or reverses close) from current progress.
    pub fn open(&mut self, now: i64, config: &MotionConfig) {
        match self.state {
            OverlayState::Open => return,
            OverlayState::Opening => return,
            OverlayState::Closed => {
                let p = self.anim.value(now).clamp(0.0, 1.0);
                let mut a = config.effective(MotionCategory::OverlayOpen);
                a.duration_ms = (f64::from(a.duration_ms) * (1.0 - p)).round().max(0.0) as u32;
                self.anim = Anim::new(p, 1.0, now, a);
                self.state = if a.duration_ms == 0 {
                    OverlayState::Open
                } else {
                    OverlayState::Opening
                };
            }
            OverlayState::Closing => {
                let p = self.anim.value(now).clamp(0.0, 1.0);
                let mut a = config.effective(MotionCategory::OverlayOpen);
                a.duration_ms = (f64::from(a.duration_ms) * (1.0 - p)).round().max(0.0) as u32;
                self.anim = Anim::new(p, 1.0, now, a);
                self.state = if a.duration_ms == 0 {
                    OverlayState::Open
                } else {
                    OverlayState::Opening
                };
            }
        }
    }

    /// Closes (or reverses open) from current progress; reversed close
    /// duration scales by current progress.
    pub fn close(&mut self, now: i64, config: &MotionConfig) {
        let p = self.anim.value(now).clamp(0.0, 1.0);
        if self.state == OverlayState::Closed
            || (self.state == OverlayState::Closing && self.anim.done(now))
        {
            self.state = OverlayState::Closed;
            return;
        }
        let mut a = config.effective(MotionCategory::OverlayClose);
        a.duration_ms = (f64::from(a.duration_ms) * p).round().max(0.0) as u32;
        if a.duration_ms == 0 {
            self.anim = Anim::instant(0.0, now);
            self.state = OverlayState::Closed;
        } else {
            self.anim = Anim::new(p, 0.0, now, a);
            self.state = OverlayState::Closing;
        }
    }

    /// Advances overlay state at `now`.
    pub fn advance(&mut self, now: i64) {
        if self.state == OverlayState::Opening && self.anim.done(now) {
            self.anim = Anim::instant(1.0, now);
            self.state = OverlayState::Open;
        } else if self.state == OverlayState::Closing && self.anim.done(now) {
            self.anim = Anim::instant(0.0, now);
            self.state = OverlayState::Closed;
        }
    }

    /// Current visual progress (`0` closed, `1` open).
    pub fn progress(&self, now: i64) -> f64 {
        if self.state == OverlayState::Closed {
            0.0
        } else if self.state == OverlayState::Open {
            1.0
        } else {
            self.anim.value(now).clamp(0.0, 1.0)
        }
    }

    /// Current state.
    pub fn state(&self) -> OverlayState {
        self.state
    }

    pub(crate) fn complete(&mut self, now: i64) {
        match self.state {
            OverlayState::Opening => {
                self.anim = Anim::instant(1.0, now);
                self.state = OverlayState::Open;
            }
            OverlayState::Closing => {
                self.anim = Anim::instant(0.0, now);
                self.state = OverlayState::Closed;
            }
            _ => {}
        }
    }
}

/// Bounded overlay stack; Esc closes topmost first.
#[derive(Debug, Clone)]
pub struct OverlayStack {
    overlays: Vec<Overlay>,
    max_depth: usize,
}

impl Default for OverlayStack {
    fn default() -> Self {
        Self::new(16)
    }
}

impl OverlayStack {
    /// Creates a bounded stack (max depth clamped ≥1).
    pub fn new(max_depth: usize) -> Self {
        Self {
            overlays: Vec::new(),
            max_depth: max_depth.max(1),
        }
    }

    /// Opens a new overlay on top; returns its id. Coalesces repeated opens
    /// of an already-open overlay id.
    pub fn open(&mut self, id: u64, cancellable: bool, now: i64, config: &MotionConfig) -> u64 {
        if let Some(existing) = self.overlays.iter_mut().find(|o| o.id == id) {
            existing.open(now, config);
            return existing.id;
        }
        if self.overlays.len() >= self.max_depth {
            // Bound the stack deterministically: remove the bottom-most
            // closed/oldest overlay first.
            self.overlays.remove(0);
        }
        self.overlays
            .push(Overlay::new(id, cancellable, now, config));
        id
    }

    /// Closes the topmost overlay. Returns true if an overlay was closed.
    pub fn close_top(&mut self, now: i64, config: &MotionConfig) -> bool {
        let Some(top) = self.overlays.last_mut() else {
            return false;
        };
        if !top.cancellable {
            return false;
        }
        top.close(now, config);
        true
    }

    /// Closes the topmost cancellable overlay even if a non-cancellable one
    /// is above? Semantics: Esc closes topmost only if cancellable.
    pub fn depth(&self) -> usize {
        self.overlays.len()
    }

    /// Number of currently visibly open/opening overlays.
    pub fn active_count(&self, now: i64) -> usize {
        self.overlays
            .iter()
            .filter(|o| o.state() != OverlayState::Closed && o.progress(now) > 0.0)
            .count()
    }

    /// Advances all overlays and removes fully closed ones from the stack.
    pub fn advance(&mut self, now: i64) {
        for o in &mut self.overlays {
            o.advance(now);
        }
        self.overlays.retain(|o| o.state() != OverlayState::Closed);
    }

    /// Current overlays and their progress.
    pub fn snapshot(&self, now: i64) -> Vec<(u64, OverlayState, f64)> {
        self.overlays
            .iter()
            .map(|o| (o.id, o.state(), o.progress(now)))
            .collect()
    }

    /// Topmost overlay id, if any.
    pub fn top_id(&self) -> Option<u64> {
        self.overlays.last().map(|o| o.id)
    }

    pub(crate) fn complete(&mut self, now: i64) {
        for o in &mut self.overlays {
            o.complete(now);
        }
        self.overlays.retain(|o| o.state() != OverlayState::Closed);
    }
}

// ---------------------------------------------------------------------------
// Judgement popup machine (§4.3)
// ---------------------------------------------------------------------------

/// One active judgement popup.
#[derive(Debug, Clone)]
pub struct PopupEntry {
    /// Popup id.
    pub id: u64,
    /// Result label (e.g. "GREAT", "MISS").
    pub result: String,
    anim: Anim,
    alpha_anim: Anim,
}

impl PopupEntry {
    /// Scale factor at `now` (starts from the previous popup's current scale
    /// on a restart, never jumping).
    pub fn scale(&self, now: i64) -> f64 {
        self.anim.value(now)
    }

    /// Straight alpha `0..=1` at `now`.
    pub fn alpha(&self, now: i64) -> f64 {
        self.alpha_anim.value(now).clamp(0.0, 1.0)
    }

    /// Whether the popup has completed.
    pub fn finished(&self, now: i64) -> bool {
        self.alpha_anim.done(now)
    }
}

/// Bounded concurrent judgement popup pool (max 8).
#[derive(Debug, Clone)]
pub struct JudgementPopups {
    entries: Vec<PopupEntry>,
    next_id: u64,
    max_concurrent: usize,
    evicted: u64,
    reduced: bool,
}

impl Default for JudgementPopups {
    fn default() -> Self {
        Self::new()
    }
}

impl JudgementPopups {
    /// Creates a pool with the documented maximum of 8 concurrent popups.
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            next_id: 1,
            max_concurrent: 8,
            evicted: 0,
            reduced: false,
        }
    }

    /// Spawns a popup. Newest replaces the active popup by restarting from
    /// its current scale; exceeding 8 concurrent entries evicts the oldest.
    pub fn spawn(&mut self, result: &str, now: i64, config: &MotionConfig) -> u64 {
        // Prune finished entries first.
        self.entries.retain(|e| !e.finished(now));
        let previous_scale = self.entries.last().map(|e| e.scale(now)).unwrap_or(0.6);
        let reduced = config.reduced_motion != crate::config::ReducedMotion::Full;
        let assignment = config.effective(MotionCategory::JudgementPopup);
        let score_duration_ms = 210;
        let id = self.next_id;
        self.next_id += 1;
        let from_scale = previous_scale.clamp(0.6, 1.1);
        let (scale_anim, alpha_anim) = if assignment.duration_ms == 0 {
            (Anim::instant(1.0, now), Anim::instant(1.0, now))
        } else if reduced {
            // Reduced motion: appear at final scale for 40% duration, then
            // removed; no scale/fade interpolation.
            (
                Anim::instant(1.0, now),
                Anim {
                    start_ns: now,
                    duration_ms: (assignment.duration_ms / 10 * 4).max(1),
                    curve: CurveId::StepRetro,
                    step_count: Some(2),
                    from: 1.0,
                    to: 0.0,
                },
            )
        } else {
            let scale = Anim::new(from_scale, 1.0, now, assignment);
            let alpha = Anim {
                start_ns: now,
                duration_ms: assignment.duration_ms.max(score_duration_ms),
                curve: CurveId::Linear,
                step_count: None,
                from: 1.0,
                to: 0.0,
            };
            (scale, alpha)
        };
        self.entries.push(PopupEntry {
            id,
            result: result.to_string(),
            anim: scale_anim,
            alpha_anim,
        });
        while self.entries.len() > self.max_concurrent {
            self.entries.remove(0);
            self.evicted += 1;
        }
        self.reduced = reduced;
        id
    }

    /// Advances (prunes finished entries).
    pub fn advance(&mut self, now: i64) {
        self.entries.retain(|e| !e.finished(now));
    }

    /// Active entries.
    pub fn entries(&self) -> &[PopupEntry] {
        &self.entries
    }

    /// Number of active popups.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether no popup is active.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Number evicted by the concurrency bound (diagnostic).
    pub fn evicted_count(&self) -> u64 {
        self.evicted
    }

    /// Whether the last popup used reduced-motion substitution.
    pub fn reduced(&self) -> bool {
        self.reduced
    }

    pub(crate) fn clear(&mut self) {
        self.entries.clear();
    }
}

// ---------------------------------------------------------------------------
// Combo burst machine (§4.4)
// ---------------------------------------------------------------------------

/// State of the combo burst machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComboBurstState {
    /// No active combo feedback.
    Idle,
    /// Armed and waiting for a milestone.
    Armed,
    /// Burst animation running.
    Bursting,
    /// Cooldown preventing overlapping bursts.
    Cooldown,
}

/// Combo milestone burst machine.
#[derive(Debug, Clone)]
pub struct ComboBurstMachine {
    state: ComboBurstState,
    anim: Anim,
    cooldown_until_ns: i64,
    bursts: u64,
    last_milestone: Option<u32>,
}

impl Default for ComboBurstMachine {
    fn default() -> Self {
        Self::new()
    }
}

impl ComboBurstMachine {
    /// Creates an idle burst machine.
    pub fn new() -> Self {
        Self {
            state: ComboBurstState::Idle,
            anim: Anim::instant(0.0, 0),
            cooldown_until_ns: i64::MIN,
            bursts: 0,
            last_milestone: None,
        }
    }

    /// Feeds a combo change. Milestones fire a burst only from idle/armed,
    /// never stack while bursting and respect the ≥200 ms cooldown.
    pub fn combo_changed(&mut self, combo: u32, now: i64, config: &MotionConfig) -> bool {
        self.advance(now);
        if !config.combo_milestones.iter().any(|m| *m == combo) {
            if self.state == ComboBurstState::Idle {
                self.state = ComboBurstState::Armed;
            }
            return false;
        }
        if matches!(self.state, ComboBurstState::Idle | ComboBurstState::Armed) {
            let assignment = config.effective(MotionCategory::ComboBurst);
            if assignment.duration_ms == 0 {
                // Instant chrome feedback still counts as a burst.
                self.anim = Anim::instant(1.0, now);
                self.bursts += 1;
                self.last_milestone = Some(combo);
                self.state = ComboBurstState::Cooldown;
                self.cooldown_until_ns = now + 200 * NS_PER_MS;
                return true;
            }
            self.anim = Anim::new(0.0, 1.0, now, assignment);
            self.bursts += 1;
            self.last_milestone = Some(combo);
            self.state = ComboBurstState::Bursting;
            true
        } else {
            false
        }
    }

    /// Breaks the combo, cancelling armed/bursting state.
    pub fn combo_broken(&mut self) {
        self.state = ComboBurstState::Idle;
        self.anim = Anim::instant(0.0, 0);
    }

    /// Advances time-based state transitions.
    pub fn advance(&mut self, now: i64) {
        match self.state {
            ComboBurstState::Bursting => {
                if self.anim.done(now) {
                    self.state = ComboBurstState::Cooldown;
                    self.cooldown_until_ns =
                        now.max(self.anim.start_ns + self.anim.duration_ns()) + 200 * NS_PER_MS;
                }
            }
            ComboBurstState::Cooldown => {
                if now >= self.cooldown_until_ns {
                    self.state = ComboBurstState::Armed;
                }
            }
            _ => {}
        }
    }

    /// Current state.
    pub fn state(&self) -> ComboBurstState {
        self.state
    }

    /// Current burst progress `0..=1` (0 outside bursting).
    pub fn progress(&self, now: i64) -> f64 {
        if self.state == ComboBurstState::Bursting {
            self.anim.value(now).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// Total bursts started (diagnostic).
    pub fn burst_count(&self) -> u64 {
        self.bursts
    }

    /// Last milestone that triggered a burst.
    pub fn last_milestone(&self) -> Option<u32> {
        self.last_milestone
    }

    pub(crate) fn complete(&mut self, now: i64) {
        if self.state == ComboBurstState::Bursting {
            self.state = ComboBurstState::Cooldown;
            self.cooldown_until_ns = now + 200 * NS_PER_MS;
        }
    }
}

// ---------------------------------------------------------------------------
// Cursor press/release machine (§4.5)
// ---------------------------------------------------------------------------

/// Cursor feedback state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorState {
    /// Not pressed, resting scale 1.0.
    Released,
    /// Press animation running.
    Pressing,
    /// Held pressed at 0.9 scale.
    Pressed,
    /// Release animation running.
    Releasing,
}

/// Cursor press/release machine. Press acknowledgement is immediate
/// (stored timestamp) regardless of animation config.
#[derive(Debug, Clone)]
pub struct CursorMachine {
    state: CursorState,
    anim: Anim,
    last_ack_ns: Option<i64>,
    press_count: u64,
}

impl Default for CursorMachine {
    fn default() -> Self {
        Self::new()
    }
}

impl CursorMachine {
    /// Creates a released cursor machine.
    pub fn new() -> Self {
        Self {
            state: CursorState::Released,
            anim: Anim::instant(1.0, 0),
            last_ack_ns: None,
            press_count: 0,
        }
    }

    /// Pointer down / primary action; returns the acknowledgement timestamp
    /// (always `now`, within the same event-loop turn).
    pub fn pointer_down(&mut self, now: i64, config: &MotionConfig) -> i64 {
        let current = self.scale(now);
        let a = config.effective(MotionCategory::CursorPress);
        self.anim = Anim::new(current, 0.9, now, a);
        self.state = if a.duration_ms == 0 {
            CursorState::Pressed
        } else {
            CursorState::Pressing
        };
        self.last_ack_ns = Some(now);
        self.press_count += 1;
        now
    }

    /// Pointer up / release; reverses from current scale.
    pub fn pointer_up(&mut self, now: i64, config: &MotionConfig) {
        if matches!(self.state, CursorState::Released | CursorState::Releasing) {
            return;
        }
        let current = self.scale(now);
        let a = config.effective(MotionCategory::CursorRelease);
        self.anim = Anim::new(current, 1.0, now, a);
        self.state = if a.duration_ms == 0 {
            CursorState::Released
        } else {
            CursorState::Releasing
        };
    }

    /// Advances state at `now`.
    pub fn advance(&mut self, now: i64) {
        match self.state {
            CursorState::Pressing => {
                if self.anim.done(now) {
                    self.anim = Anim::instant(0.9, now);
                    self.state = CursorState::Pressed;
                }
            }
            CursorState::Releasing => {
                if self.anim.done(now) {
                    self.anim = Anim::instant(1.0, now);
                    self.state = CursorState::Released;
                }
            }
            _ => {}
        }
    }

    /// Current cursor scale.
    pub fn scale(&self, now: i64) -> f64 {
        match self.state {
            CursorState::Released => 1.0,
            CursorState::Pressed => 0.9,
            _ => self.anim.value(now).clamp(0.9, 1.0),
        }
    }

    /// Current state.
    pub fn state(&self) -> CursorState {
        self.state
    }

    /// Last press acknowledgement timestamp.
    pub fn last_ack_ns(&self) -> Option<i64> {
        self.last_ack_ns
    }

    /// Number of press edges acknowledged.
    pub fn press_count(&self) -> u64 {
        self.press_count
    }

    /// Focus loss resets held-key state without movement and without
    /// synthesizing a release animation (auto-pause resets the cursor).
    pub fn focus_lost(&mut self, now: i64) {
        self.state = CursorState::Released;
        self.anim = Anim::instant(1.0, now);
    }

    pub(crate) fn complete(&mut self, now: i64) {
        match self.state {
            CursorState::Pressing => {
                self.anim = Anim::instant(0.9, now);
                self.state = CursorState::Pressed;
            }
            CursorState::Releasing => {
                self.anim = Anim::instant(1.0, now);
                self.state = CursorState::Released;
            }
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------
// Skin-switch crossfade machine (§4.6)
// ---------------------------------------------------------------------------

/// Skin switch state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkinSwitchState {
    /// Stable single layer.
    Stable,
    /// Crossfading between two layers (never more than 2).
    Crossfading,
}

/// Outcome of a skin change request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkinChangeOutcome {
    /// Crossfade started immediately.
    Started,
    /// Request deferred until returning to song select (pending token).
    Deferred(u64),
    /// Coalesced with an existing pending request (same token).
    Coalesced(u64),
}

/// Deferred/crossfade skin switch machine.
#[derive(Debug, Clone)]
pub struct SkinSwitchMachine {
    state: SkinSwitchState,
    anim: Anim,
    layers: u8,
    pending: Option<u64>,
    next_token: u64,
    crossfades: u64,
    switches: u64,
}

impl Default for SkinSwitchMachine {
    fn default() -> Self {
        Self::new()
    }
}

impl SkinSwitchMachine {
    /// Creates a stable machine.
    pub fn new() -> Self {
        Self {
            state: SkinSwitchState::Stable,
            anim: Anim::instant(1.0, 0),
            layers: 1,
            pending: None,
            next_token: 1,
            crossfades: 0,
            switches: 0,
        }
    }

    fn start_crossfade(&mut self, now: i64, config: &MotionConfig) {
        self.switches += 1;
        let a = config.effective(MotionCategory::SkinCrossfade);
        if a.duration_ms == 0 || config.reduced_motion == crate::config::ReducedMotion::None {
            // Instant swap/cut: single layer.
            self.state = SkinSwitchState::Stable;
            self.layers = 1;
            self.anim = Anim::instant(1.0, now);
        } else {
            // If already crossfading, the previous swap completes instantly
            // and a new two-layer crossfade begins.
            self.state = SkinSwitchState::Crossfading;
            self.layers = 2;
            self.anim = Anim::new(0.0, 1.0, now, a);
            self.crossfades += 1;
        }
    }

    /// Requests a skin change. During gameplay it is deferred with a visible
    /// pending token and coalesced with repeated requests.
    pub fn request(
        &mut self,
        now: i64,
        config: &MotionConfig,
        in_gameplay: bool,
    ) -> SkinChangeOutcome {
        if in_gameplay {
            if let Some(token) = self.pending {
                return SkinChangeOutcome::Coalesced(token);
            }
            let token = self.next_token;
            self.next_token += 1;
            self.pending = Some(token);
            return SkinChangeOutcome::Deferred(token);
        }
        self.pending = None;
        self.start_crossfade(now, config);
        SkinChangeOutcome::Started
    }

    /// Executes a deferred request when returning to song select.
    pub fn return_to_song_select(&mut self, now: i64, config: &MotionConfig) -> Option<u64> {
        let token = self.pending.take()?;
        self.start_crossfade(now, config);
        Some(token)
    }

    /// Advances crossfade completion.
    pub fn advance(&mut self, now: i64) {
        if self.state == SkinSwitchState::Crossfading && self.anim.done(now) {
            self.state = SkinSwitchState::Stable;
            self.layers = 1;
            self.anim = Anim::instant(1.0, now);
        }
    }

    /// Current state.
    pub fn state(&self) -> SkinSwitchState {
        self.state
    }

    /// Number of visible layers (1 stable, 2 crossfading).
    pub fn layers(&self) -> u8 {
        self.layers
    }

    /// Crossfade progress `0..=1`.
    pub fn progress(&self, now: i64) -> f64 {
        if self.state == SkinSwitchState::Crossfading {
            self.anim.value(now).clamp(0.0, 1.0)
        } else {
            1.0
        }
    }

    /// Pending deferred token, if any.
    pub fn pending_token(&self) -> Option<u64> {
        self.pending
    }

    /// Number of started crossfades (diagnostic).
    pub fn crossfade_count(&self) -> u64 {
        self.crossfades
    }

    /// Number of applied switch requests (diagnostic).
    pub fn switch_count(&self) -> u64 {
        self.switches
    }

    pub(crate) fn complete(&mut self, now: i64) {
        if self.state == SkinSwitchState::Crossfading {
            self.state = SkinSwitchState::Stable;
            self.layers = 1;
            self.anim = Anim::instant(1.0, now);
        }
    }
}

// Re-export Anim helpers? not needed.
#[allow(dead_code)]
fn _assert_anim_size() -> usize {
    std::mem::size_of::<Anim>()
}
