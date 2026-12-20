//! The deterministic gameplay session.
//!
//! Evidence: `docs/research/client/gameplay-engine.md` §4.3 (event-loop
//! ordering), §5.1 (hit circles), §6.2/§6.4/§6.5 (canonical ordering,
//! overload, score/health/completion), §10 (pause/resume/retry/focus) and
//! the binding client-foundation contract's "Simulation semantics (native
//! profile, binding)" bullet list, which this module implements exactly.
//!
//! ## Semantics implemented here (native profile, binding)
//!
//! - **Input timing.** [`Session::submit_input`] maps `ev.timestamp_ns`
//!   through the session's [`ClockMap`] to a beatmap time and enqueues the
//!   event in a bounded internal queue. The event is *applied* at that
//!   mapped time when [`Session::advance_to`] drains the queue (FIFO), after
//!   advancing the simulation to the event's time — gameplay-engine.md §4.3
//!   steps 1–4. Inputs must arrive in non-decreasing beatmap-time order and
//!   not earlier than the current simulation time
//!   ([`SessionError::OutOfOrderInput`]); events with a mismatched generation
//!   are rejected ([`SessionError::StaleGeneration`]); gameplay input is
//!   rejected while paused or terminal ([`SessionError::NotPlaying`]); a full
//!   queue overflows into the `Invalid` outcome
//!   ([`SessionError::QueueOverflow`], gameplay-engine.md §6.4).
//! - **Candidate selection on Press** (binding): unjudged circles with
//!   `abs(t − time_ns) <= meh_ns` and cursor within radius
//!   (`dist² <= radius²`, boundary inclusive, exact `i128` integer
//!   arithmetic).
//!   Among candidates the earliest by `(time_ns, id)` wins (the compiled
//!   order). A press with no candidate is a no-op — no miss, no combo break.
//! - **Results**: `abs(error) <= great_ns` → Great, `<= ok_ns` → Ok,
//!   `<= meh_ns` → Meh (boundaries inclusive, both profiles).
//! - **Auto-miss**: during simulation advances, any unjudged circle with
//!   `time_ns + meh_ns < t` (strict) becomes Miss, in canonical
//!   `(time_ns, id)` order. The miss event's `time_ns` is the expiry deadline
//!   `time_ns + meh_ns` — derived from the beatmap only, never from the
//!   advance partition point, which is what makes the log partition-invariant.
//!   Auto-miss judgements carry `error_ns = 0`, the circle's own position,
//!   and `buttons = 0` ([PROPOSED] conventions for input-less judgements).
//! - **Per-judgement emission order** ([PROPOSED], fixed so the log is
//!   canonical): `Judgement`, then `Hitsound` (NormalHit, volume 1000 pm —
//!   the binding contract requires a hitsound event with each judgement),
//!   then `ComboBreak` for misses when the combo was non-zero.
//! - **Combo**: +1 on Great/Ok/Meh, reset to 0 on Miss.
//! - **Score** (native, deterministic, NOT stable score): base Great=300 /
//!   Ok=100 / Meh=50 / Miss=0, plus bonus `base * (combo / 10) / 4` computed
//!   in integer arithmetic with `combo` taken AFTER the increment (the hit
//!   that completes a full 10-combo milestone earns the bonus; [PROPOSED]
//!   interpretation of the binding formula).
//! - **Accuracy**: per-mille weights Great=1000, Ok=333, Meh=167, Miss=0;
//!   `accuracy_pm = sum(weights) / judged_count` (integer division); with no
//!   judgements yet it is 1000 ([PROPOSED] edge policy).
//! - **Health**: starts at 1000 pm; Great +20, Ok +10, Meh +4, Miss −40,
//!   clamped to 0..=1000; reaching 0 emits `Outcome::Failed` once (at the
//!   causing miss's expiry time) and ends the session; no further judgements
//!   are emitted after failure (gameplay-engine.md §10.2).
//! - **Completion**: when every circle is judged, at least one judgement
//!   exists, and the simulation time advances strictly past the last
//!   judgement time, `Outcome::Passed` is emitted once at the last judgement
//!   time ([OBSERVED-REF] lazer requires "passage of the last result time",
//!   gameplay-engine.md §6.5). Hosts must advance past the last judgement
//!   time (normal hosts advance through the whole map); partitioning within
//!   the covered span never changes the log.
//! - **Pause** freezes the simulation: `advance_to` is a no-op, gameplay
//!   input is rejected, and queued input is not drained. **Resume** continues
//!   at the same logical time and never synthesizes presses. **FocusLost**
//!   input auto-pauses (emitting a `Control::Pause` event at the event's
//!   logical time); **FocusGained** does not auto-resume. **Retry** is
//!   executed by the caller creating a new `Session` with `generation + 1`
//!   (binding contract); a Retry control on this session records the
//!   `Control::Retry` event and retires this attempt with the `Quit` outcome
//!   ([PROPOSED] interpretation — the session cannot start a new generation
//!   itself; the Control event keeps a retry distinguishable from a plain
//!   quit in the canonical log). **Quit** retires with the `Quit` outcome.
//! - **Outcomes** are distinct: Passed / Failed / Quit / Invalid, each
//!   emitted exactly once as an `Outcome` event.
//!
//! ## Canonical hash
//!
//! [`Session::canonical_hash`] is SHA-256 over this exact [`HashEncoder`]
//! encoding (binding contract): `playable.hash` (32 bytes), `generation`
//! (`u64`), profile tag (`u8`), event count (`u64`), every
//! [`CanonicalEvent`] in log order (encoding documented on
//! [`CanonicalEvent::encode`]), then the summary fields in declaration order:
//! outcome/state tag (`u8`), counts (4 × `u32`), `max_combo` (`u32`), `score`
//! (`u64`), `accuracy_pm` (`u32`), `event_count` (`u64`), `generation`
//! (`u64`). Before the session is terminal, the current values are encoded
//! in place of the final summary fields, so the hash is well-defined at every
//! point and two fresh sessions with the same generation have identical
//! initial hashes.

use std::collections::VecDeque;
use std::sync::Arc;

use nagoya_client_input::{InputEvent, InputKind, LogicalPosition};
use nagoya_client_platform::ClockMap;
use nagoya_client_resources::hash::HashEncoder;

use crate::compile::PlayableBeatmap;
use crate::event::{CanonicalEvent, HitResult, HitsoundKind, SessionControl, SessionState};

/// Presentation-only approach horizon used by [`Session::render_snapshot`]
/// when no approach rate has been compiled.
///
/// [PROPOSED] placeholder: AR compilation is not part of this milestone, so
/// snapshots use a fixed 1.5 s approach ramp. Presentation only — never feeds
/// back into judgement.
const APPROACH_NS: i64 = 1_500_000_000;

/// Errors returned by [`Session`] operations.
///
/// Variant set is the binding contract. Check order in
/// [`Session::submit_input`] is: generation → state → time order → queue
/// capacity (documented so callers can rely on which error wins).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SessionError {
    /// The input's mapped beatmap time is earlier than a previously
    /// submitted input or earlier than the current simulation time.
    #[error(
        "input beatmap time is out of order (earlier than a previous input or the simulation time)"
    )]
    OutOfOrderInput,
    /// The input's session generation does not match this session's.
    #[error("input session generation does not match this session")]
    StaleGeneration,
    /// The control is not valid in the current session state.
    #[error("control is not valid in the current session state")]
    InvalidState,
    /// The internal input queue is full; the session transitioned to
    /// `Invalid` (ranked submission blocked, gameplay-engine.md §6.4).
    #[error("internal input queue overflowed; session is Invalid")]
    QueueOverflow,
    /// Gameplay input is not accepted in the current state (paused or
    /// terminal).
    #[error("gameplay input is not accepted in the current session state")]
    NotPlaying,
}

/// An immutable session summary, emitted only for terminal states.
///
/// [PROPOSED] binding contract shape. Results screens, replays and
/// submission consume this summary, never mutable live objects
/// (gameplay-engine.md §10.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionSummary {
    /// The terminal outcome.
    pub outcome: SessionState,
    /// Judgement counts `[great, ok, meh, miss]`.
    pub counts: [u32; 4],
    /// Highest combo reached.
    pub max_combo: u32,
    /// Native score (see crate::session module docs for the formula).
    pub score: u64,
    /// Accuracy in per-mille (1000 = 100%).
    pub accuracy_pm: u32,
    /// SHA-256 canonical hash of the session (see module docs).
    pub canonical_hash: [u8; 32],
    /// Total number of canonical events in the log.
    pub event_count: u64,
    /// The session generation.
    pub generation: u64,
}

/// Visual state of a circle in a render snapshot (presentation only).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CircleVisualState {
    /// Not yet judged.
    Pending,
    /// Judged Great/Ok/Meh.
    Hit,
    /// Judged Miss.
    Missed,
}

/// Presentation-only snapshot of one circle.
///
/// [PROPOSED] binding contract shape. Contains no authority to mutate
/// judgement (gameplay-engine.md §14).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CircleSnapshot {
    /// Stable circle id.
    pub id: u32,
    /// X position in 1/256-px units.
    pub x: i32,
    /// Y position in 1/256-px units.
    pub y: i32,
    /// Radius in 1/256-px units.
    pub radius_px_x256: i32,
    /// Visual state derived from the judgement.
    pub state: CircleVisualState,
    /// Approach progress in per-mille (0 = just spawned, 1000 = at the
    /// object time); judged circles report 1000. Uses the fixed
    /// [`APPROACH_NS`] placeholder horizon ([PROPOSED]).
    pub approach_progress_pm: i32,
}

/// A presentation-only snapshot of the session.
///
/// [PROPOSED] binding contract shape. Rendering may interpolate but never
/// re-judges (gameplay-engine.md §4.3 step 5, §14).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderSnapshot {
    /// One entry per compiled circle, in canonical order.
    pub circles: Vec<CircleSnapshot>,
    /// The presentation time this snapshot was taken at.
    pub time_ns: i64,
    /// Current combo.
    pub combo: u32,
    /// Current native score.
    pub score: u64,
    /// Current session state.
    pub state: SessionState,
}

/// An input event waiting in the session's bounded internal queue, together
/// with its mapped beatmap time.
struct QueuedInput {
    event: InputEvent,
    beatmap_ns: i64,
}

/// A deterministic gameplay session over one immutable
/// [`PlayableBeatmap`].
///
/// [PROPOSED] binding contract. See the module docs for the full semantics.
/// The session is a pure function of (playable beatmap, ordered input trace,
/// control trace, clock map): identical traces yield identical canonical
/// event logs and [`Session::canonical_hash`] regardless of how
/// [`Session::advance_to`] is partitioned.
pub struct Session {
    playable: PlayableBeatmap,
    clock: Arc<dyn ClockMap>,
    generation: u64,
    state: SessionState,
    /// Current simulation (beatmap) time. `i64::MIN` until the first
    /// advance, meaning "no logical time has elapsed yet".
    now_ns: i64,
    /// Per-circle judgement, aligned with `playable.circles`.
    judgements: Vec<Option<HitResult>>,
    queue: VecDeque<QueuedInput>,
    queue_capacity: usize,
    /// Mapped beatmap time of the last accepted input (`i64::MIN` initially).
    last_input_ns: i64,
    /// Last known cursor position (from any event carrying one).
    cursor: Option<LogicalPosition>,
    /// Append-only canonical event log.
    log: Vec<CanonicalEvent>,
    /// How much of `log` has been drained by [`Session::take_events`].
    drained: usize,
    /// Next event sequence number.
    seq: u64,
    combo: u32,
    max_combo: u32,
    score: u64,
    /// Health in per-mille, 0..=1000, starts at 1000.
    health_pm: i64,
    counts: [u32; 4],
    /// Maximum judgement event time so far (`i64::MIN` when none).
    last_judgement_ns: i64,
    passed_emitted: bool,
}

impl Session {
    /// Creates a session over `playable` with the given clock map, generation
    /// and internal input-queue capacity.
    ///
    /// [PROPOSED] binding contract signature. The state starts at
    /// [`SessionState::Ready`]; the first [`Session::advance_to`] transitions
    /// to `Playing`. `input_queue_capacity` must be positive. Retry is
    /// performed by the caller creating a NEW session with `generation + 1`
    /// over the same playable beatmap (binding contract); input tagged with
    /// an older generation is then rejected with
    /// [`SessionError::StaleGeneration`].
    pub fn new(
        playable: PlayableBeatmap,
        clock: Arc<dyn ClockMap>,
        generation: u64,
        input_queue_capacity: usize,
    ) -> Self {
        assert!(
            input_queue_capacity > 0,
            "input_queue_capacity must be positive"
        );
        let judgements = vec![None; playable.circles.len()];
        Self {
            playable,
            clock,
            generation,
            state: SessionState::Ready,
            now_ns: i64::MIN,
            judgements,
            queue: VecDeque::with_capacity(input_queue_capacity.min(4096)),
            queue_capacity: input_queue_capacity,
            last_input_ns: i64::MIN,
            cursor: None,
            log: Vec::new(),
            drained: 0,
            seq: 0,
            combo: 0,
            max_combo: 0,
            score: 0,
            health_pm: 1000,
            counts: [0; 4],
            last_judgement_ns: i64::MIN,
            passed_emitted: false,
        }
    }

    /// Submits an input event.
    ///
    /// Maps `ev.timestamp_ns` through the clock map to a beatmap time and
    /// enqueues the event; the event is applied at that time when
    /// [`Session::advance_to`] drains the queue (see module docs). Rejects,
    /// in order: mismatched generation ([`SessionError::StaleGeneration`]),
    /// paused/terminal state ([`SessionError::NotPlaying`]), out-of-order
    /// beatmap time ([`SessionError::OutOfOrderInput`]), and a full queue
    /// ([`SessionError::QueueOverflow`], which also transitions the session
    /// to `Invalid` and emits the outcome event).
    pub fn submit_input(&mut self, ev: &InputEvent) -> Result<(), SessionError> {
        if ev.session_generation != self.generation {
            return Err(SessionError::StaleGeneration);
        }
        let beatmap_ns = self.clock.to_beatmap_ns(ev.timestamp_ns);
        if !matches!(self.state, SessionState::Ready | SessionState::Playing) {
            return Err(SessionError::NotPlaying);
        }
        if beatmap_ns < self.last_input_ns || beatmap_ns < self.now_ns {
            return Err(SessionError::OutOfOrderInput);
        }
        if self.queue.len() >= self.queue_capacity {
            self.state = SessionState::Invalid;
            self.emit_outcome(SessionState::Invalid, self.now_ns);
            return Err(SessionError::QueueOverflow);
        }
        self.queue.push_back(QueuedInput {
            event: ev.clone(),
            beatmap_ns,
        });
        self.last_input_ns = beatmap_ns;
        Ok(())
    }

    /// Applies a session control.
    ///
    /// - `Pause` requires `Playing`; freezes the simulation at the current
    ///   logical time and emits a `Control` event.
    /// - `Resume` requires `Paused`; continues at the same logical time (no
    ///   time jump, no synthetic presses) and emits a `Control` event.
    /// - `Quit` is accepted in `Ready`/`Playing`/`Paused`; emits the
    ///   `Control` event and retires the session with the `Quit` outcome.
    /// - `Retry` is accepted in `Ready`/`Playing`/`Paused`; emits the
    ///   `Control::Retry` event and retires this attempt with the `Quit`
    ///   outcome ([PROPOSED] interpretation — the binding contract defines
    ///   retry as the caller creating a new session with `generation + 1`;
    ///   this session cannot start a new generation itself).
    ///
    /// Controls in terminal states fail with [`SessionError::InvalidState`].
    pub fn control(&mut self, c: SessionControl) -> Result<(), SessionError> {
        match c {
            SessionControl::Pause => {
                if self.state != SessionState::Playing {
                    return Err(SessionError::InvalidState);
                }
                self.emit_control(c, self.now_ns);
                self.state = SessionState::Paused;
            }
            SessionControl::Resume => {
                if self.state != SessionState::Paused {
                    return Err(SessionError::InvalidState);
                }
                self.emit_control(c, self.now_ns);
                self.state = SessionState::Playing;
            }
            SessionControl::Quit | SessionControl::Retry => {
                if self.state.is_terminal() {
                    return Err(SessionError::InvalidState);
                }
                self.emit_control(c, self.now_ns);
                self.state = SessionState::Quit;
                self.emit_outcome(SessionState::Quit, self.now_ns);
            }
        }
        Ok(())
    }

    /// Advances the simulation to `beatmap_time_ns`, emitting all due events
    /// in canonical order and returning the events emitted by this call.
    ///
    /// While `Paused` or terminal this is a no-op returning an empty vector
    /// (the simulation is frozen; gameplay-engine.md §3.2 rule 6). Otherwise:
    /// the state moves `Ready → Playing`, queued input events with mapped
    /// time `<= beatmap_time_ns` are drained in FIFO order (each applied at
    /// its own logical time after advancing the simulation to it —
    /// gameplay-engine.md §4.3), then the simulation advances to
    /// `beatmap_time_ns` emitting due auto-misses and checking completion.
    /// Draining stops early if an event pauses or terminates the session;
    /// remaining queued events stay queued (input submitted before a pause
    /// with a later logical time is judged after resume, at its own time).
    ///
    /// Calling with a time earlier than the current simulation time never
    /// moves time backwards.
    pub fn advance_to(&mut self, beatmap_time_ns: i64) -> Vec<CanonicalEvent> {
        let start = self.log.len();
        match self.state {
            SessionState::Ready => self.state = SessionState::Playing,
            SessionState::Playing => {}
            _ => return Vec::new(),
        }
        while matches!(self.state, SessionState::Ready | SessionState::Playing) {
            let Some(front) = self.queue.front() else {
                break;
            };
            if front.beatmap_ns > beatmap_time_ns {
                break;
            }
            let Some(queued) = self.queue.pop_front() else {
                break;
            };
            self.advance_sim_to(queued.beatmap_ns);
            if !matches!(self.state, SessionState::Ready | SessionState::Playing) {
                break;
            }
            self.apply_input(&queued.event, queued.beatmap_ns);
        }
        if matches!(self.state, SessionState::Ready | SessionState::Playing) {
            self.advance_sim_to(beatmap_time_ns);
        }
        self.log[start..].to_vec()
    }

    /// Returns a presentation-only snapshot at `presentation_time_ns`.
    ///
    /// [PROPOSED] binding contract. Pure: never mutates session state and
    /// never influences judgement (gameplay-engine.md §14).
    pub fn render_snapshot(&self, presentation_time_ns: i64) -> RenderSnapshot {
        let circles = self
            .playable
            .circles
            .iter()
            .zip(self.judgements.iter())
            .map(|(c, judgement)| {
                let state = match judgement {
                    None => CircleVisualState::Pending,
                    Some(HitResult::Miss) => CircleVisualState::Missed,
                    Some(_) => CircleVisualState::Hit,
                };
                let approach_progress_pm = match judgement {
                    None => approach_progress_pm(c.time_ns, presentation_time_ns),
                    Some(_) => 1000,
                };
                CircleSnapshot {
                    id: c.id,
                    x: c.x,
                    y: c.y,
                    radius_px_x256: c.radius_px_x256,
                    state,
                    approach_progress_pm,
                }
            })
            .collect();
        RenderSnapshot {
            circles,
            time_ns: presentation_time_ns,
            combo: self.combo,
            score: self.score,
            state: self.state,
        }
    }

    /// Returns the immutable summary, or `None` while the session is not in
    /// a terminal state.
    pub fn summary(&self) -> Option<SessionSummary> {
        if !self.state.is_terminal() {
            return None;
        }
        Some(SessionSummary {
            outcome: self.state,
            counts: self.counts,
            max_combo: self.max_combo,
            score: self.score,
            accuracy_pm: self.accuracy_pm(),
            canonical_hash: self.canonical_hash(),
            event_count: self.log.len() as u64,
            generation: self.generation,
        })
    }

    /// The current session state.
    pub fn state(&self) -> SessionState {
        self.state
    }

    /// SHA-256 canonical hash of the session so far (encoding documented in
    /// the module docs). Well-defined at every point, not only at the end.
    pub fn canonical_hash(&self) -> [u8; 32] {
        let mut h = HashEncoder::new();
        h.write_hash(&self.playable.hash);
        h.write_u64(self.generation);
        h.write_u8(self.playable.profile.tag());
        h.write_u64(self.log.len() as u64);
        for event in &self.log {
            event.encode(&mut h);
        }
        h.write_u8(self.state.tag());
        for count in self.counts {
            h.write_u32(count);
        }
        h.write_u32(self.max_combo);
        h.write_u64(self.score);
        h.write_u32(self.accuracy_pm());
        h.write_u64(self.log.len() as u64);
        h.write_u64(self.generation);
        h.finish()
    }

    /// Drains the canonical event log tail: returns every event not yet
    /// returned by a previous `take_events` call.
    pub fn take_events(&mut self) -> Vec<CanonicalEvent> {
        let tail = self.log[self.drained..].to_vec();
        self.drained = self.log.len();
        tail
    }

    /// Current accuracy in per-mille (see module docs for the formula).
    fn accuracy_pm(&self) -> u32 {
        let judged: u64 = self.counts.iter().map(|&c| u64::from(c)).sum();
        if judged == 0 {
            // [PROPOSED] edge policy: no judgements yet reads as 100%.
            return 1000;
        }
        let weighted: u64 = self
            .counts
            .iter()
            .zip([
                HitResult::Great.accuracy_weight_pm(),
                HitResult::Ok.accuracy_weight_pm(),
                HitResult::Meh.accuracy_weight_pm(),
                HitResult::Miss.accuracy_weight_pm(),
            ])
            .map(|(&count, weight)| u64::from(count) * weight)
            .sum();
        (weighted / judged) as u32
    }

    /// Advances the simulation clock to `target`, emitting due auto-misses
    /// (unjudged circles with `time_ns + meh_ns < target`, in canonical
    /// `(time_ns, id)` order) and then checking completion. Never moves time
    /// backwards.
    fn advance_sim_to(&mut self, target: i64) {
        if target > self.now_ns {
            let meh_ns = self.playable.windows.meh_ns;
            let mut due: Vec<usize> = Vec::new();
            for (i, c) in self.playable.circles.iter().enumerate() {
                if self.judgements[i].is_some() {
                    continue;
                }
                if c.time_ns.saturating_add(meh_ns) < target {
                    due.push(i);
                }
            }
            for i in due {
                self.apply_miss(i);
                if self.state == SessionState::Failed {
                    // Terminal: no further judgements are emitted
                    // (gameplay-engine.md §10.2).
                    return;
                }
            }
            self.now_ns = target;
        }
        self.check_completion();
    }

    /// Applies one queued input event at its logical time `t`.
    fn apply_input(&mut self, ev: &InputEvent, t: i64) {
        if let Some(position) = ev.position {
            self.cursor = Some(position);
        }
        match ev.kind {
            InputKind::Press => {
                if let Some(position) = self.cursor {
                    self.apply_press(position, t, ev.buttons);
                }
                // A press with no known cursor position is a no-op.
            }
            InputKind::FocusLost => {
                // Auto-pause (gameplay-engine.md §10.2); FocusGained never
                // auto-resumes.
                self.emit_control(SessionControl::Pause, t);
                self.state = SessionState::Paused;
            }
            InputKind::CursorMove | InputKind::Release | InputKind::FocusGained => {}
        }
        self.check_completion();
    }

    /// Hit test for a press at logical time `t` with cursor `position`.
    ///
    /// Binding candidate rule: unjudged, `abs(t − time_ns) <= meh_ns`, cursor
    /// within radius (`dist² <= radius²`, boundary inclusive, exact `i128`
    /// arithmetic); earliest candidate by `(time_ns, id)` wins (the compiled
    /// order). No candidate → no-op (no miss, no combo break).
    fn apply_press(&mut self, position: LogicalPosition, t: i64, buttons: u32) {
        let windows = self.playable.windows;
        let meh = i128::from(windows.meh_ns);
        let mut candidate: Option<(usize, i64)> = None;
        for (i, c) in self.playable.circles.iter().enumerate() {
            if self.judgements[i].is_some() {
                continue;
            }
            let error = i128::from(t) - i128::from(c.time_ns);
            if error < -meh {
                // Too early for this circle; circles are sorted by time, so
                // all later circles are even earlier-relative → stop.
                break;
            }
            if error > meh {
                continue;
            }
            let dx = i128::from(position.x) - i128::from(c.x);
            let dy = i128::from(position.y) - i128::from(c.y);
            let radius = i128::from(c.radius_px_x256);
            if dx * dx + dy * dy > radius * radius {
                continue;
            }
            candidate = Some((i, error as i64));
            break;
        }
        if let Some((i, error_ns)) = candidate {
            self.apply_hit(i, error_ns, t, position, buttons);
        }
    }

    /// Awards a hit judgement (Great/Ok/Meh) to circle `index`.
    fn apply_hit(
        &mut self,
        index: usize,
        error_ns: i64,
        t: i64,
        position: LogicalPosition,
        buttons: u32,
    ) {
        let c = self.playable.circles[index];
        let windows = self.playable.windows;
        let abs_error = error_ns.saturating_abs();
        let result = if abs_error <= windows.great_ns {
            HitResult::Great
        } else if abs_error <= windows.ok_ns {
            HitResult::Ok
        } else {
            HitResult::Meh
        };
        self.judgements[index] = Some(result);
        self.counts[result.index()] += 1;
        self.combo += 1;
        if self.combo > self.max_combo {
            self.max_combo = self.combo;
        }
        // Native score: base + base * (combo / 10) / 4, integer arithmetic,
        // combo taken after the increment (module docs).
        let base = result.base_score();
        let bonus = base * (u64::from(self.combo) / 10) / 4;
        self.score += base + bonus;
        self.health_pm = (self.health_pm + result.health_delta_pm()).clamp(0, 1000);
        if t > self.last_judgement_ns {
            self.last_judgement_ns = t;
        }
        self.emit_judgement(c.id, result, error_ns, t, position, buttons);
        self.emit_hitsound(t);
    }

    /// Applies an auto-miss to circle `index` at its expiry deadline.
    fn apply_miss(&mut self, index: usize) {
        let c = self.playable.circles[index];
        let expiry = c.time_ns.saturating_add(self.playable.windows.meh_ns);
        self.judgements[index] = Some(HitResult::Miss);
        self.counts[HitResult::Miss.index()] += 1;
        if expiry > self.last_judgement_ns {
            self.last_judgement_ns = expiry;
        }
        // [PROPOSED] conventions for input-less judgements: error 0, the
        // circle's own position, no buttons; time is the expiry deadline.
        let position = LogicalPosition::from_units(c.x, c.y);
        self.emit_judgement(c.id, HitResult::Miss, 0, expiry, position, 0);
        self.emit_hitsound(expiry);
        if self.combo > 0 {
            self.emit_combo_break(c.id, expiry);
        }
        self.combo = 0;
        self.health_pm = (self.health_pm + HitResult::Miss.health_delta_pm()).clamp(0, 1000);
        if self.health_pm == 0 {
            self.state = SessionState::Failed;
            self.emit_outcome(SessionState::Failed, expiry);
        }
    }

    /// Emits `Outcome::Passed` once all circles are judged and the simulation
    /// time is strictly past the last judgement time (module docs).
    fn check_completion(&mut self) {
        if self.passed_emitted {
            return;
        }
        if !matches!(self.state, SessionState::Ready | SessionState::Playing) {
            return;
        }
        if self.last_judgement_ns == i64::MIN {
            // No judgement yet (also covers hand-constructed empty
            // playables, which never auto-pass).
            return;
        }
        if !self.judgements.iter().all(|j| j.is_some()) {
            return;
        }
        if self.now_ns <= self.last_judgement_ns {
            return;
        }
        self.passed_emitted = true;
        self.state = SessionState::Passed;
        self.emit_outcome(SessionState::Passed, self.last_judgement_ns);
    }

    fn next_seq(&mut self) -> u64 {
        let seq = self.seq;
        self.seq += 1;
        seq
    }

    fn emit_judgement(
        &mut self,
        object_id: u32,
        result: HitResult,
        error_ns: i64,
        time_ns: i64,
        position: LogicalPosition,
        buttons: u32,
    ) {
        let seq = self.next_seq();
        self.log.push(CanonicalEvent::Judgement {
            seq,
            object_id,
            result,
            error_ns,
            time_ns,
            position,
            buttons,
        });
    }

    fn emit_combo_break(&mut self, object_id: u32, time_ns: i64) {
        let seq = self.next_seq();
        self.log.push(CanonicalEvent::ComboBreak {
            seq,
            object_id,
            time_ns,
        });
    }

    fn emit_hitsound(&mut self, time_ns: i64) {
        let seq = self.next_seq();
        self.log.push(CanonicalEvent::Hitsound {
            seq,
            kind: HitsoundKind::NormalHit,
            time_ns,
            volume_pm: 1000,
        });
    }

    fn emit_control(&mut self, control: SessionControl, time_ns: i64) {
        let seq = self.next_seq();
        self.log.push(CanonicalEvent::Control {
            seq,
            control,
            time_ns,
        });
    }

    fn emit_outcome(&mut self, outcome: SessionState, time_ns: i64) {
        let seq = self.next_seq();
        self.log.push(CanonicalEvent::Outcome {
            seq,
            outcome,
            time_ns,
        });
    }
}

/// Approach progress in per-mille for a pending circle at
/// `presentation_time_ns`, using the fixed [`APPROACH_NS`] placeholder
/// horizon ([PROPOSED]; presentation only).
fn approach_progress_pm(time_ns: i64, presentation_time_ns: i64) -> i32 {
    let start = i128::from(time_ns) - i128::from(APPROACH_NS);
    let elapsed = i128::from(presentation_time_ns) - start;
    let pm = elapsed * 1000 / i128::from(APPROACH_NS);
    pm.clamp(0, 1000) as i32
}
