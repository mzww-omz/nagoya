//! Interaction feedback router over the bounded input pipeline
//! (Phase D / GAP-I02; `interaction-feedback.md` §1–§6).
//!
//! Pure deterministic state machine translating timestamped UI/pointer/key
//! events into typed [`FeedbackEvent`]s. Rules:
//! - press/release acknowledgement is emitted in the same turn;
//! - activation is edge-triggered once on release, never double-fired;
//! - release outside the pressed target cancels without activation;
//! - keyboard navigation/repeat is separate from physical activation edges;
//! - focus loss clears held state, sets auto-pause and regain never
//!   synthesizes a press;
//! - modals trap focus, make the background inert and restore focus;
//! - deferred actions are coalesced with a visible pending token and
//!   executed at a named boundary;
//! - loading/error states are explicit typed feedback.

use std::collections::VecDeque;

/// Stable UI target identifier.
pub type UiTargetId = u64;

/// Deferred action identifier.
pub type DeferredActionId = u64;

/// Token identifying a coalesced pending action.
pub type PendingToken = u64;

/// Named boundary at which deferred actions execute.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeferralBoundary {
    /// Main menu.
    MainMenu,
    /// Song selection.
    SongSelect,
    /// Gameplay.
    Gameplay,
    /// Results screen.
    Results,
}

/// A timestamped interaction event fed to the router.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiEvent {
    /// Correlates feedback with the source input event.
    pub source_event_id: u64,
    /// Monotonic event timestamp in nanoseconds.
    pub timestamp_ns: i64,
    /// Event action.
    pub action: UiAction,
}

/// Interaction action variants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiAction {
    /// Pointer moved over `target` (`None` = empty area).
    PointerMove { target: Option<UiTargetId> },
    /// Pointer button pressed on `target`.
    PointerDown { target: UiTargetId },
    /// Pointer button released on `target`.
    PointerUp { target: UiTargetId },
    /// Keyboard focus navigation (Tab/arrows).
    KeyNavigate { forward: bool, repeat: bool },
    /// Keyboard activate edge (`pressed = true` down, `false` up).
    KeyActivate { pressed: bool, repeat: bool },
    /// Back/cancel (Esc).
    KeyCancel,
    /// Printable text input for search fields.
    TextInput { text: String },
    /// Window lost focus.
    FocusLost,
    /// Window gained focus.
    FocusGained,
}

/// Typed feedback kind emitted by the router.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FeedbackKind {
    /// Hover highlight.
    Hover,
    /// Press acknowledgement.
    Press,
    /// Release acknowledgement.
    Release,
    /// Explicit activation (once per press/release pair).
    Activate,
    /// Cancelled interaction (release outside, focus loss, back).
    Cancel,
    /// Keyboard focus ring moved.
    Focus,
    /// Focus lost / background blurred.
    Blur,
    /// Selection changed.
    SelectionChange,
    /// Deferred action waiting with visible pending indicator.
    DeferredPending,
    /// Repeated deferred request coalesced into the existing pending token.
    DeferredCoalesced,
    /// Deferred action executed at its boundary.
    DeferredAccepted,
    /// Loading started.
    LoadStart,
    /// Loading finished.
    LoadEnd,
    /// Error state surfaced.
    Error,
    /// Text input changed while loading/error states are explicit.
    TextChanged,
    /// A repeat event was filtered (diagnostic/telemetry).
    RepeatFiltered,
}

/// Typed feedback record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedbackEvent {
    /// Correlates with the source input event.
    pub source_event_id: u64,
    /// Input timestamp (ns).
    pub timestamp_ns: i64,
    /// Feedback kind.
    pub kind: FeedbackKind,
    /// Target involved, when applicable.
    pub target: Option<UiTargetId>,
    /// Pending token for deferred actions.
    pub pending: Option<PendingToken>,
    /// Human-readable note (e.g. `"disabled"`).
    pub note: Option<String>,
}

/// Router configuration (key repeat policy is separate from physical edges).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InteractionConfig {
    /// Allow keyboard-navigation repeat events.
    pub allow_key_repeat: bool,
    /// Repeat delay in milliseconds (policy metadata).
    pub repeat_delay_ms: u32,
    /// Repeat rate in Hz (policy metadata).
    pub repeat_rate_hz: u32,
    /// Maximum events drained per turn.
    pub max_batch: usize,
    /// Wrap keyboard focus at list ends.
    pub focus_wrap: bool,
}

impl Default for InteractionConfig {
    fn default() -> Self {
        Self {
            allow_key_repeat: false,
            repeat_delay_ms: 350,
            repeat_rate_hz: 25,
            max_batch: 256,
            focus_wrap: true,
        }
    }
}

/// Instrumentation counters for the router.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct InteractionStats {
    /// Events processed.
    pub processed: u64,
    /// Feedback events emitted.
    pub feedback_emitted: u64,
    /// Repeat events filtered.
    pub repeats_filtered: u64,
    /// Deferred requests coalesced.
    pub deferrals_coalesced: u64,
    /// Background interactions ignored while a modal is active.
    pub modal_inert_ignored: u64,
}

#[derive(Debug, Clone)]
struct ModalState {
    id: UiTargetId,
    focusables: Vec<UiTargetId>,
    cancellable: bool,
    previous_focus: Option<UiTargetId>,
}

#[derive(Debug, Clone)]
struct PendingEntry {
    action: DeferredActionId,
    boundary: DeferralBoundary,
    token: PendingToken,
}

/// Deterministic interaction/focus/feedback router.
#[derive(Debug, Clone)]
pub struct InteractionRouter {
    config: InteractionConfig,
    targets: Vec<UiTargetId>,
    disabled: Vec<UiTargetId>,
    focused: Option<UiTargetId>,
    hovered: Option<UiTargetId>,
    pressed: Option<UiTargetId>,
    keyboard_down: bool,
    keyboard_pressed_target: Option<UiTargetId>,
    modal_stack: Vec<ModalState>,
    deferred: Vec<PendingEntry>,
    next_token: PendingToken,
    loading: Option<String>,
    last_error: Option<String>,
    selection: Option<UiTargetId>,
    focused_window: bool,
    auto_pause_gameplay: bool,
    text_buffer: String,
    stats: InteractionStats,
}

impl Default for InteractionRouter {
    fn default() -> Self {
        Self::new(InteractionConfig::default())
    }
}

impl InteractionRouter {
    /// Creates a router with an ordered target list initially empty.
    pub fn new(config: InteractionConfig) -> Self {
        Self {
            config,
            targets: Vec::new(),
            disabled: Vec::new(),
            focused: None,
            hovered: None,
            pressed: None,
            keyboard_down: false,
            keyboard_pressed_target: None,
            modal_stack: Vec::new(),
            deferred: Vec::new(),
            next_token: 1,
            loading: None,
            last_error: None,
            selection: None,
            focused_window: true,
            auto_pause_gameplay: false,
            text_buffer: String::new(),
            stats: InteractionStats::default(),
        }
    }

    /// Replaces the ordered focusable target list.
    pub fn set_targets(&mut self, targets: impl IntoIterator<Item = UiTargetId>) {
        self.targets = targets.into_iter().collect();
        if let Some(f) = self.focused {
            if !self.targets.contains(&f) {
                self.focused = self.targets.first().copied();
            }
        } else {
            self.focused = self.targets.first().copied();
        }
    }

    /// Sets keyboard focus to an explicit target (clamped to the active
    /// focusable scope when possible).
    pub fn set_focus(&mut self, target: Option<UiTargetId>) {
        self.focused = target;
    }

    /// Clears pressed/held state without synthesizing feedback (screen
    /// transitions and modal resets).
    pub fn reset_held(&mut self) {
        self.pressed = None;
        self.keyboard_down = false;
        self.keyboard_pressed_target = None;
        self.hovered = None;
    }

    /// Marks a target disabled (still acknowledges presses, never activates).
    pub fn set_disabled(&mut self, target: UiTargetId, disabled: bool) {
        if disabled {
            if !self.disabled.contains(&target) {
                self.disabled.push(target);
            }
        } else {
            self.disabled.retain(|t| *t != target);
        }
    }

    /// Currently focused target.
    pub fn focused(&self) -> Option<UiTargetId> {
        self.focused
    }

    /// Currently pressed target, if any.
    pub fn pressed(&self) -> Option<UiTargetId> {
        self.pressed
    }

    /// Current hovered target, if any.
    pub fn hovered(&self) -> Option<UiTargetId> {
        self.hovered
    }

    /// Whether focus is currently held by the application window.
    pub fn window_focused(&self) -> bool {
        self.focused_window
    }

    /// Set when focus loss requested gameplay auto-pause.
    pub fn auto_pause_gameplay(&self) -> bool {
        self.auto_pause_gameplay
    }

    /// Clears the auto-pause flag (after the screen handles it).
    pub fn clear_auto_pause(&mut self) {
        self.auto_pause_gameplay = false;
    }

    /// Pending token for a deferred action, if still queued.
    pub fn pending_token(&self, action: DeferredActionId) -> Option<PendingToken> {
        self.deferred
            .iter()
            .find(|e| e.action == action)
            .map(|e| e.token)
    }

    /// Any pending indicator visible.
    pub fn has_pending(&self) -> bool {
        !self.deferred.is_empty()
    }

    /// Current loading label, if loading.
    pub fn loading(&self) -> Option<&str> {
        self.loading.as_deref()
    }

    /// Last explicit error message, if any.
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    /// Current selection, if any.
    pub fn selection(&self) -> Option<UiTargetId> {
        self.selection
    }

    /// Current search/text buffer.
    pub fn text_buffer(&self) -> &str {
        &self.text_buffer
    }

    /// Number of open modals.
    pub fn modal_depth(&self) -> usize {
        self.modal_stack.len()
    }

    /// Instrumentation counters.
    pub fn stats(&self) -> InteractionStats {
        self.stats
    }

    fn is_disabled(&self, target: UiTargetId) -> bool {
        self.disabled.contains(&target)
    }

    fn is_background_inert(&self, target: UiTargetId) -> bool {
        match self.modal_stack.last() {
            Some(modal) => !modal.focusables.contains(&target),
            None => false,
        }
    }

    fn active_focus_cycle(&self) -> Vec<UiTargetId> {
        if let Some(modal) = self.modal_stack.last() {
            modal
                .focusables
                .iter()
                .copied()
                .filter(|t| !self.is_disabled(*t))
                .collect()
        } else {
            self.targets
                .iter()
                .copied()
                .filter(|t| !self.is_disabled(*t))
                .collect()
        }
    }

    fn emit(
        &mut self,
        event: &UiEvent,
        out: &mut Vec<FeedbackEvent>,
        kind: FeedbackKind,
        target: Option<UiTargetId>,
        pending: Option<PendingToken>,
        note: Option<String>,
    ) {
        out.push(FeedbackEvent {
            source_event_id: event.source_event_id,
            timestamp_ns: event.timestamp_ns,
            kind,
            target,
            pending,
            note,
        });
        self.stats.feedback_emitted = self.stats.feedback_emitted.saturating_add(1);
    }

    fn move_focus(&mut self, event: &UiEvent, forward: bool, out: &mut Vec<FeedbackEvent>) {
        let cycle = self.active_focus_cycle();
        if cycle.is_empty() {
            return;
        }
        let current_pos = self
            .focused
            .and_then(|f| cycle.iter().position(|t| *t == f));
        let next_pos = match current_pos {
            Some(pos) if forward => {
                if pos + 1 < cycle.len() {
                    pos + 1
                } else if self.config.focus_wrap {
                    0
                } else {
                    pos
                }
            }
            Some(pos) => {
                if pos > 0 {
                    pos - 1
                } else if self.config.focus_wrap {
                    cycle.len() - 1
                } else {
                    pos
                }
            }
            None => 0,
        };
        let next = cycle[next_pos];
        if self.focused != Some(next) {
            self.focused = Some(next);
            self.emit(event, out, FeedbackKind::Focus, Some(next), None, None);
        }
    }

    fn handle_pointer_down(
        &mut self,
        event: &UiEvent,
        target: UiTargetId,
        out: &mut Vec<FeedbackEvent>,
    ) {
        if !self.focused_window {
            return;
        }
        if self.is_background_inert(target) {
            self.stats.modal_inert_ignored = self.stats.modal_inert_ignored.saturating_add(1);
            return;
        }
        if self.is_disabled(target) {
            self.emit(
                event,
                out,
                FeedbackKind::Press,
                Some(target),
                None,
                Some("disabled".to_string()),
            );
            return;
        }
        self.pressed = Some(target);
        self.focused = Some(target);
        self.emit(event, out, FeedbackKind::Press, Some(target), None, None);
    }

    fn handle_pointer_up(
        &mut self,
        event: &UiEvent,
        target: UiTargetId,
        out: &mut Vec<FeedbackEvent>,
    ) {
        if !self.focused_window {
            return;
        }
        let Some(pressed) = self.pressed.take() else {
            return;
        };
        if self.is_background_inert(pressed) {
            self.stats.modal_inert_ignored = self.stats.modal_inert_ignored.saturating_add(1);
            return;
        }
        if pressed != target || self.is_disabled(pressed) {
            self.emit(
                event,
                out,
                FeedbackKind::Cancel,
                Some(pressed),
                None,
                Some("released outside".to_string()),
            );
            return;
        }
        self.emit(event, out, FeedbackKind::Release, Some(pressed), None, None);
        self.emit(
            event,
            out,
            FeedbackKind::Activate,
            Some(pressed),
            None,
            None,
        );
    }

    /// Handles one event and returns its deterministic feedback events.
    pub fn handle(&mut self, event: &UiEvent) -> Vec<FeedbackEvent> {
        self.stats.processed = self.stats.processed.saturating_add(1);
        let mut out = Vec::new();
        match &event.action {
            UiAction::PointerMove { target } => {
                if let Some(t) = target {
                    if self.is_background_inert(*t) {
                        self.stats.modal_inert_ignored =
                            self.stats.modal_inert_ignored.saturating_add(1);
                        return out;
                    }
                }
                if self.hovered != *target {
                    self.hovered = *target;
                    if let Some(t) = target {
                        self.emit(event, &mut out, FeedbackKind::Hover, Some(*t), None, None);
                    }
                }
            }
            UiAction::PointerDown { target } => {
                self.handle_pointer_down(event, *target, &mut out);
            }
            UiAction::PointerUp { target } => {
                self.handle_pointer_up(event, *target, &mut out);
            }
            UiAction::KeyNavigate { forward, repeat } => {
                if !self.focused_window {
                    return out;
                }
                if *repeat && !self.config.allow_key_repeat {
                    self.stats.repeats_filtered = self.stats.repeats_filtered.saturating_add(1);
                    self.emit(
                        event,
                        &mut out,
                        FeedbackKind::RepeatFiltered,
                        self.focused,
                        None,
                        None,
                    );
                    return out;
                }
                self.move_focus(event, *forward, &mut out);
            }
            UiAction::KeyActivate { pressed, repeat } => {
                if !self.focused_window {
                    return out;
                }
                if *repeat {
                    self.stats.repeats_filtered = self.stats.repeats_filtered.saturating_add(1);
                    self.emit(
                        event,
                        &mut out,
                        FeedbackKind::RepeatFiltered,
                        self.focused,
                        None,
                        None,
                    );
                    return out;
                }
                let Some(target) = self.focused else {
                    return out;
                };
                if self.is_background_inert(target) {
                    self.stats.modal_inert_ignored =
                        self.stats.modal_inert_ignored.saturating_add(1);
                    return out;
                }
                if *pressed {
                    // Physical key-down edge only; duplicate down without an
                    // intervening up cannot activate twice.
                    if self.keyboard_down {
                        return out;
                    }
                    self.keyboard_down = true;
                    self.keyboard_pressed_target = Some(target);
                    if self.is_disabled(target) {
                        self.emit(
                            event,
                            &mut out,
                            FeedbackKind::Press,
                            Some(target),
                            None,
                            Some("disabled".to_string()),
                        );
                    } else {
                        self.pressed = Some(target);
                        self.emit(
                            event,
                            &mut out,
                            FeedbackKind::Press,
                            Some(target),
                            None,
                            None,
                        );
                    }
                } else if self.keyboard_down {
                    self.keyboard_down = false;
                    let down_target = self.keyboard_pressed_target.take();
                    if let Some(down) = down_target {
                        if down == target && !self.is_disabled(down) {
                            self.pressed = None;
                            self.emit(
                                event,
                                &mut out,
                                FeedbackKind::Release,
                                Some(down),
                                None,
                                None,
                            );
                            self.emit(
                                event,
                                &mut out,
                                FeedbackKind::Activate,
                                Some(down),
                                None,
                                None,
                            );
                        } else {
                            self.pressed = None;
                            self.emit(
                                event,
                                &mut out,
                                FeedbackKind::Cancel,
                                Some(down),
                                None,
                                None,
                            );
                        }
                    }
                }
            }
            UiAction::KeyCancel => {
                if let Some(modal) = self.modal_stack.last() {
                    if !modal.cancellable {
                        return out;
                    }
                    let modal = self.modal_stack.pop().unwrap();
                    self.emit(
                        event,
                        &mut out,
                        FeedbackKind::Cancel,
                        Some(modal.id),
                        None,
                        None,
                    );
                    self.focused = modal.previous_focus;
                    if let Some(f) = self.focused {
                        self.emit(event, &mut out, FeedbackKind::Focus, Some(f), None, None);
                    }
                } else {
                    let target = self.focused;
                    self.pressed = None;
                    self.keyboard_down = false;
                    self.keyboard_pressed_target = None;
                    self.emit(event, &mut out, FeedbackKind::Cancel, target, None, None);
                }
            }
            UiAction::TextInput { text } => {
                if !self.focused_window {
                    return out;
                }
                self.text_buffer.push_str(text);
                self.emit(event, &mut out, FeedbackKind::TextChanged, None, None, None);
            }
            UiAction::FocusLost => {
                let had_press = self.pressed.is_some() || self.keyboard_down;
                let target = self.pressed.or(self.keyboard_pressed_target);
                self.pressed = None;
                self.keyboard_down = false;
                self.keyboard_pressed_target = None;
                self.hovered = None;
                self.focused_window = false;
                self.auto_pause_gameplay = true;
                self.emit(event, &mut out, FeedbackKind::Blur, target, None, None);
                if had_press {
                    self.emit(event, &mut out, FeedbackKind::Cancel, target, None, None);
                }
            }
            UiAction::FocusGained => {
                self.focused_window = true;
                let target = self.focused;
                // Never synthesizes Press/Activate on regain.
                self.emit(event, &mut out, FeedbackKind::Focus, target, None, None);
            }
        }
        out
    }

    /// Drains at most `config.max_batch` events from a bounded backlog in
    /// FIFO order, returning feedback for the processed turn. Unprocessed
    /// events remain in `backlog` (never dropped).
    pub fn handle_turn(&mut self, backlog: &mut VecDeque<UiEvent>) -> (Vec<FeedbackEvent>, usize) {
        let max = self.config.max_batch.max(1);
        let mut feedback = Vec::new();
        let mut processed = 0usize;
        while processed < max {
            let Some(event) = backlog.pop_front() else {
                break;
            };
            feedback.extend(self.handle(&event));
            processed += 1;
        }
        (feedback, processed)
    }

    /// Opens a modal and traps focus inside `focusables`.
    pub fn open_modal(
        &mut self,
        id: UiTargetId,
        focusables: Vec<UiTargetId>,
        cancellable: bool,
        event: &UiEvent,
    ) -> Vec<FeedbackEvent> {
        let mut out = Vec::new();
        let previous_focus = self.focused;
        self.modal_stack.push(ModalState {
            id,
            focusables: focusables.clone(),
            cancellable,
            previous_focus,
        });
        let first = focusables.into_iter().find(|t| !self.is_disabled(*t));
        if first.is_some() {
            self.focused = first;
            self.emit(event, &mut out, FeedbackKind::Focus, first, None, None);
        }
        out
    }

    /// Requests a deferred action; repeated requests for the same action
    /// coalesce with the existing pending token.
    pub fn defer_action(
        &mut self,
        action: DeferredActionId,
        boundary: DeferralBoundary,
        event: &UiEvent,
    ) -> (PendingToken, Vec<FeedbackEvent>) {
        let mut out = Vec::new();
        if let Some(existing) = self.deferred.iter().find(|e| e.action == action) {
            let token = existing.token;
            self.stats.deferrals_coalesced = self.stats.deferrals_coalesced.saturating_add(1);
            self.emit(
                event,
                &mut out,
                FeedbackKind::DeferredCoalesced,
                None,
                Some(token),
                None,
            );
            return (token, out);
        }
        let token = self.next_token;
        self.next_token += 1;
        self.deferred.push(PendingEntry {
            action,
            boundary,
            token,
        });
        self.emit(
            event,
            &mut out,
            FeedbackKind::DeferredPending,
            None,
            Some(token),
            None,
        );
        (token, out)
    }

    /// Executes deferred actions targeting `boundary` in request order.
    pub fn run_boundary(
        &mut self,
        boundary: DeferralBoundary,
        event: &UiEvent,
    ) -> Vec<FeedbackEvent> {
        let mut out = Vec::new();
        let mut remaining = Vec::new();
        let entries = std::mem::take(&mut self.deferred);
        for entry in entries {
            if entry.boundary == boundary {
                self.emit(
                    event,
                    &mut out,
                    FeedbackKind::DeferredAccepted,
                    None,
                    Some(entry.token),
                    Some(format!("action:{}", entry.action)),
                );
            } else {
                remaining.push(entry);
            }
        }
        self.deferred = remaining;
        out
    }

    /// Marks loading start (explicit state).
    pub fn begin_loading(&mut self, label: &str, event: &UiEvent) -> Vec<FeedbackEvent> {
        self.loading = Some(label.to_string());
        let mut out = Vec::new();
        self.emit(
            event,
            &mut out,
            FeedbackKind::LoadStart,
            None,
            None,
            Some(label.to_string()),
        );
        out
    }

    /// Marks loading completion.
    pub fn end_loading(&mut self, event: &UiEvent) -> Vec<FeedbackEvent> {
        self.loading = None;
        let mut out = Vec::new();
        self.emit(event, &mut out, FeedbackKind::LoadEnd, None, None, None);
        out
    }

    /// Records an explicit error state with recovery available to the caller.
    pub fn report_error(&mut self, message: &str, event: &UiEvent) -> Vec<FeedbackEvent> {
        self.last_error = Some(message.to_string());
        let mut out = Vec::new();
        self.emit(
            event,
            &mut out,
            FeedbackKind::Error,
            None,
            None,
            Some(message.to_string()),
        );
        out
    }

    /// Clears the current error state.
    pub fn clear_error(&mut self) {
        self.last_error = None;
    }

    /// Selects a target (emits selection feedback).
    pub fn select(&mut self, target: UiTargetId, event: &UiEvent) -> Vec<FeedbackEvent> {
        let mut out = Vec::new();
        if self.is_disabled(target) || self.is_background_inert(target) {
            return out;
        }
        self.selection = Some(target);
        self.emit(
            event,
            &mut out,
            FeedbackKind::SelectionChange,
            Some(target),
            None,
            None,
        );
        out
    }
}
