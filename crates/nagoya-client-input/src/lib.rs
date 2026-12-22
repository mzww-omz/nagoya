//! # nagoya-client-input
//!
//! Timestamped input events and bounded input queues for the nagoya!
//! client.
//!
//! Evidence and design contract: `docs/research/client/input.md` §1–§2,
//! §5–§6, §8 and `docs/research/client/gameplay-engine.md` §4.
//!
//! Rules implemented here:
//!
//! - Every event carries its **source timestamp**, the local **receipt
//!   timestamp**, the **clock source** identity, and an estimated
//!   **uncertainty**; receipt time is never labeled a device timestamp
//!   ([PROPOSED] input.md §1–2, gameplay-engine.md §4.1).
//! - Events carry a **session generation** so a late report from a
//!   previous attempt cannot affect a retry (gameplay-engine.md §4.1).
//! - The queue is **bounded**; overflow is never silent: [`InputQueue`]
//!   returns the rejected event, sets an overflow flag, and counts
//!   drops. During ranked gameplay any overflow invalidates the session
//!   rather than dropping or reordering input (gameplay-engine.md §4.1,
//!   §6.4; input.md §6).
//! - Button transitions are edge events ([`InputKind::Press`] /
//!   [`InputKind::Release`]), never judged from a once-per-frame
//!   pressed-key snapshot; keyboard auto-repeat is filtered by the
//!   (future) OS backends before events reach this crate
//!   ([OBSERVED-REF] pinned ppy/osu `RulesetInputManager.HandleRepeats`).
//! - Logical positions use fixed-point 1/256-px units in the public
//!   512×384 osu! coordinate space so positions can be hashed and
//!   compared deterministically (gameplay-engine.md §4.2, §8.2).
//!
//! OS backends (Windows Raw Input, Linux evdev, macOS CGEventTap) are
//! explicitly NOT in this milestone; they will feed [`InputEvent`]s into
//! [`InputQueue`] (input.md §7, framework-evaluation.md §4).

use std::collections::VecDeque;

pub mod interaction;

pub use interaction::{
    DeferralBoundary, DeferredActionId, FeedbackEvent, FeedbackKind, InteractionConfig,
    InteractionRouter, InteractionStats, PendingToken, UiAction, UiEvent, UiTargetId,
};

use nagoya_client_platform::MonotonicNanos;

/// Fixed-point scale: one logical unit = 1/256 pixel.
pub const POSITION_SCALE: i32 = 256;

/// Public osu! playfield width in pixels (replay coordinate space,
/// [OBSERVED-PUB] ppy/osu-wiki `Client/File formats/osr`).
pub const PLAYFIELD_WIDTH_PX: i32 = 512;
/// Public osu! playfield height in pixels.
pub const PLAYFIELD_HEIGHT_PX: i32 = 384;

/// The clock a timestamp was captured from.
///
/// [PROPOSED] input.md §2: the source clock identity travels with the
/// event so consumers can weigh provenance; receipt time is never
/// presented as a device timestamp.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClockSource {
    /// Timestamp captured by the input device itself.
    Device,
    /// Timestamp captured from the OS monotonic clock at report time.
    OsMonotonic,
    /// No source timestamp was available; `timestamp_ns` is the local
    /// event-loop receipt time and this must be treated as such.
    Receipt,
    /// Synthetic timestamp injected by a test or replay tool.
    Synthetic,
}

/// The kind of an input report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InputKind {
    /// Cursor movement (position update without button change).
    CursorMove,
    /// A button/action transitioned to pressed.
    Press,
    /// A button/action transitioned to released.
    Release,
    /// The application window gained focus.
    FocusGained,
    /// The application window lost focus (gameplay auto-pauses;
    /// input.md §5, REQ-IN-05).
    FocusLost,
}

/// Button bit constants for [`InputEvent::buttons`].
pub mod buttons {
    /// Primary game action (e.g. left mouse button / Z / K1).
    pub const PRIMARY: u32 = 1 << 0;
    /// Secondary game action (e.g. right mouse button / X / K2).
    pub const SECONDARY: u32 = 1 << 1;
}

/// A logical playfield position in fixed-point 1/256-px units.
///
/// Fixed point (not `f64`) so positions can be encoded into canonical
/// hashes and replay files without float formatting concerns
/// ([PROPOSED] gameplay-engine.md §8.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LogicalPosition {
    /// X coordinate in 1/256 px units.
    pub x: i32,
    /// Y coordinate in 1/256 px units.
    pub y: i32,
}

impl LogicalPosition {
    /// Creates a position from pixel coordinates, rounding half away
    /// from zero (deterministic on every host).
    pub fn from_px(x: f64, y: f64) -> Self {
        fn conv(v: f64) -> i32 {
            if !v.is_finite() {
                return 0;
            }
            let scaled = v * POSITION_SCALE as f64;
            // Round half away from zero without float formatting.
            let rounded = if scaled >= 0.0 {
                (scaled + 0.5).floor()
            } else {
                (scaled - 0.5).ceil()
            };
            rounded.clamp(i32::MIN as f64, i32::MAX as f64) as i32
        }
        Self {
            x: conv(x),
            y: conv(y),
        }
    }

    /// Creates a position directly from fixed-point units.
    pub const fn from_units(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    /// Converts back to pixel coordinates.
    pub fn to_px(self) -> (f64, f64) {
        (
            self.x as f64 / POSITION_SCALE as f64,
            self.y as f64 / POSITION_SCALE as f64,
        )
    }

    /// Squared distance to another position in square pixels.
    ///
    /// Convenience for hit geometry; not used inside hashed state.
    pub fn distance_squared_px(self, other: Self) -> f64 {
        let dx = (self.x - other.x) as f64 / POSITION_SCALE as f64;
        let dy = (self.y - other.y) as f64 / POSITION_SCALE as f64;
        dx * dx + dy * dy
    }
}

/// An immutable, timestamped input report.
///
/// [PROPOSED] gameplay-engine.md §4.1 event representation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputEvent {
    /// Per-device ordering sequence.
    pub source_sequence: u64,
    /// Session generation; events from older generations are rejected
    /// after a retry.
    pub session_generation: u64,
    /// What happened.
    pub kind: InputKind,
    /// Source timestamp in nanoseconds (monotonic domain), or the
    /// receipt time when `timestamp_source` is [`ClockSource::Receipt`].
    pub timestamp_ns: MonotonicNanos,
    /// Local monotonic event-loop receipt time in nanoseconds.
    pub receipt_ns: MonotonicNanos,
    /// Which clock produced `timestamp_ns`.
    pub timestamp_source: ClockSource,
    /// Estimated uncertainty of `timestamp_ns` in nanoseconds.
    pub timestamp_uncertainty_ns: u64,
    /// Cursor position at the event time, when the report carries one.
    pub position: Option<LogicalPosition>,
    /// Button bitmask after this event ([`buttons`]).
    pub buttons: u32,
}

impl InputEvent {
    /// Creates a synthetic test event with receipt == timestamp.
    ///
    /// [PROPOSED] test utility for deterministic fixtures.
    pub fn synthetic(
        source_sequence: u64,
        session_generation: u64,
        kind: InputKind,
        timestamp_ns: MonotonicNanos,
        position: Option<LogicalPosition>,
        buttons: u32,
    ) -> Self {
        Self {
            source_sequence,
            session_generation,
            kind,
            timestamp_ns,
            receipt_ns: timestamp_ns,
            timestamp_source: ClockSource::Synthetic,
            timestamp_uncertainty_ns: 0,
            position,
            buttons,
        }
    }
}

/// Error returned when an event cannot be accepted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueueError {
    /// The queue is full. The event is returned to the caller; the
    /// overflow flag is set and the drop counter incremented. Never
    /// silently dropped (gameplay-engine.md §6.4).
    Full(InputEvent),
}

/// Input queue instrumentation snapshots (perceptual-performance PP-03).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct InputQueueStats {
    /// Events successfully pushed.
    pub enqueued: u64,
    /// Events successfully drained.
    pub drained: u64,
    /// Events rejected due to overflow.
    pub dropped: u64,
    /// Number of drain calls.
    pub drain_calls: u64,
    /// Peak queue occupancy observed.
    pub peak_len: usize,
    /// Events with timestamp source `Device`.
    pub device_timestamps: u64,
    /// Events with timestamp source `OsMonotonic`.
    pub os_timestamps: u64,
    /// Events with timestamp source `Receipt`.
    pub receipt_timestamps: u64,
    /// Events with timestamp source `Synthetic`.
    pub synthetic_timestamps: u64,
}

/// A bounded FIFO input queue.
///
/// [PROPOSED] input.md §6 specifies a bounded SPSC ring of 4096 events
/// (~0.512 s at 8 kHz) with batch drain and a dropped counter. This
/// implementation is a bounded `VecDeque` with the same contract; the
/// SPSC ring optimization belongs to the OS-backend milestone.
#[derive(Debug)]
pub struct InputQueue {
    capacity: usize,
    queue: VecDeque<InputEvent>,
    overflowed: bool,
    dropped: u64,
    stats: InputQueueStats,
}

impl InputQueue {
    /// Default capacity from input.md §6: 4096 events.
    pub const DEFAULT_CAPACITY: usize = 4096;

    /// Creates a queue with the given capacity (must be > 0).
    pub fn new(capacity: usize) -> Self {
        assert!(capacity > 0, "capacity must be positive");
        Self {
            capacity,
            queue: VecDeque::with_capacity(capacity.min(4096)),
            overflowed: false,
            dropped: 0,
            stats: InputQueueStats::default(),
        }
    }

    /// Pushes an event. On a full queue the event is returned in
    /// [`QueueError::Full`], the overflow flag is set, and the dropped
    /// counter is incremented — overflow is never silent.
    pub fn try_push(&mut self, ev: InputEvent) -> Result<(), QueueError> {
        if self.queue.len() >= self.capacity {
            self.overflowed = true;
            self.dropped = self.dropped.saturating_add(1);
            self.stats.dropped = self.stats.dropped.saturating_add(1);
            return Err(QueueError::Full(ev));
        }
        match ev.timestamp_source {
            ClockSource::Device => self.stats.device_timestamps += 1,
            ClockSource::OsMonotonic => self.stats.os_timestamps += 1,
            ClockSource::Receipt => self.stats.receipt_timestamps += 1,
            ClockSource::Synthetic => self.stats.synthetic_timestamps += 1,
        }
        self.queue.push_back(ev);
        self.stats.enqueued = self.stats.enqueued.saturating_add(1);
        self.stats.peak_len = self.stats.peak_len.max(self.queue.len());
        Ok(())
    }

    /// Pops the oldest event.
    pub fn pop(&mut self) -> Option<InputEvent> {
        let ev = self.queue.pop_front();
        if ev.is_some() {
            self.stats.drained = self.stats.drained.saturating_add(1);
        }
        ev
    }

    /// Drains up to `max` events in FIFO order (batch drain,
    /// input.md §6).
    pub fn drain(&mut self, max: usize) -> Vec<InputEvent> {
        let n = max.min(self.queue.len());
        let out: Vec<InputEvent> = self.queue.drain(..n).collect();
        self.stats.drained = self.stats.drained.saturating_add(out.len() as u64);
        self.stats.drain_calls = self.stats.drain_calls.saturating_add(1);
        out
    }

    /// Bounded per-turn batch drain (default cap 256 events per event-loop
    /// turn; interaction-feedback.md IF-06).
    pub fn drain_bounded(&mut self, max_events: usize) -> Vec<InputEvent> {
        self.drain(max_events.min(256))
    }

    /// Current queue telemetry counters.
    pub fn stats(&self) -> InputQueueStats {
        let mut s = self.stats;
        s.dropped = self.dropped;
        s
    }

    /// Number of queued events.
    pub fn len(&self) -> usize {
        self.queue.len()
    }

    /// Whether the queue is empty.
    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    /// Queue capacity.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Whether any overflow has occurred since construction (or since
    /// [`InputQueue::clear_overflow`]).
    pub fn is_overflowed(&self) -> bool {
        self.overflowed
    }

    /// Number of events rejected due to overflow.
    pub fn dropped_count(&self) -> u64 {
        self.dropped
    }

    /// Clears the overflow flag and drop counter (telemetry reset
    /// between sessions; the flag itself is never auto-cleared).
    pub fn clear_overflow(&mut self) {
        self.overflowed = false;
        self.dropped = 0;
        self.stats.dropped = 0;
    }
}

impl Default for InputQueue {
    fn default() -> Self {
        Self::new(Self::DEFAULT_CAPACITY)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(seq: u64) -> InputEvent {
        InputEvent::synthetic(
            seq,
            1,
            InputKind::Press,
            1_000_000 * seq as i64,
            Some(LogicalPosition::from_px(100.0, 100.0)),
            buttons::PRIMARY,
        )
    }

    #[test]
    fn position_fixed_point_roundtrip() {
        let p = LogicalPosition::from_px(256.5, 128.25);
        assert_eq!(p.x, 256 * 256 + 128);
        assert_eq!(p.y, 128 * 256 + 64);
        let (x, y) = p.to_px();
        assert!((x - 256.5).abs() < 1e-9);
        assert!((y - 128.25).abs() < 1e-9);
    }

    #[test]
    fn position_rounds_half_away_from_zero() {
        // 0.5/256 px = 0.5 units -> rounds to 1; negative mirrors.
        assert_eq!(LogicalPosition::from_px(0.5 / 256.0, 0.0).x, 1);
        assert_eq!(LogicalPosition::from_px(-0.5 / 256.0, 0.0).x, -1);
        assert_eq!(LogicalPosition::from_px(1.4 / 256.0, 0.0).x, 1);
        assert_eq!(LogicalPosition::from_px(1.6 / 256.0, 0.0).x, 2);
    }

    #[test]
    fn non_finite_position_is_safe() {
        let p = LogicalPosition::from_px(f64::NAN, f64::INFINITY);
        assert_eq!(p.x, 0);
        assert_eq!(p.y, 0);
    }

    #[test]
    fn queue_preserves_fifo_order() {
        let mut q = InputQueue::new(4);
        for i in 0..4 {
            q.try_push(ev(i)).unwrap();
        }
        for i in 0..4 {
            assert_eq!(q.pop().unwrap().source_sequence, i);
        }
        assert!(q.pop().is_none());
    }

    #[test]
    fn queue_overflow_is_never_silent() {
        let mut q = InputQueue::new(2);
        q.try_push(ev(0)).unwrap();
        q.try_push(ev(1)).unwrap();
        // Third push fails and returns the event.
        match q.try_push(ev(2)) {
            Err(QueueError::Full(returned)) => assert_eq!(returned.source_sequence, 2),
            Ok(()) => panic!("expected overflow"),
        }
        assert!(q.is_overflowed());
        assert_eq!(q.dropped_count(), 1);
        // Existing events are untouched.
        assert_eq!(q.len(), 2);
        assert_eq!(q.pop().unwrap().source_sequence, 0);
        // After draining, pushing works again but the flag persists.
        q.try_push(ev(3)).unwrap();
        assert!(q.is_overflowed());
        q.clear_overflow();
        assert!(!q.is_overflowed());
        assert_eq!(q.dropped_count(), 0);
    }

    #[test]
    fn drain_batches() {
        let mut q = InputQueue::new(8);
        for i in 0..8 {
            q.try_push(ev(i)).unwrap();
        }
        let batch = q.drain(3);
        assert_eq!(batch.len(), 3);
        assert_eq!(batch[0].source_sequence, 0);
        assert_eq!(q.len(), 5);
        let rest = q.drain(100);
        assert_eq!(rest.len(), 5);
        assert!(q.is_empty());
    }

    #[test]
    fn default_capacity_matches_research() {
        assert_eq!(InputQueue::DEFAULT_CAPACITY, 4096);
        let q = InputQueue::default();
        assert_eq!(q.capacity(), 4096);
    }

    #[test]
    fn event_provenance_fields_are_distinct() {
        let mut e = ev(1);
        e.timestamp_source = ClockSource::Receipt;
        e.receipt_ns = 9_999;
        e.timestamp_ns = 5_000;
        e.timestamp_uncertainty_ns = 250;
        assert_eq!(e.timestamp_source, ClockSource::Receipt);
        assert_ne!(e.timestamp_ns, e.receipt_ns);
        assert_eq!(e.timestamp_uncertainty_ns, 250);
    }
}
