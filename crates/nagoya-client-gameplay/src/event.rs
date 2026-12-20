//! Canonical event types and their deterministic hash encoding.
//!
//! Evidence: `docs/research/client/gameplay-engine.md` §5.4 (judgement
//! record), §6.2 (canonical event ordering), §8.2/§8.4 (hashable canonical
//! event log). All encoding goes through
//! `nagoya_client_resources::hash::HashEncoder` (little-endian,
//! length-prefixed, no floats) so canonical hashes never depend on float
//! formatting or platform endianness ([PROPOSED] client contracts §2).

use nagoya_client_input::LogicalPosition;
use nagoya_client_resources::hash::HashEncoder;

/// The result of judging one hit object.
///
/// [PROPOSED] native result set per the binding contract; the numeric order
/// (Great, Ok, Meh, Miss) is also the index order of
/// [`crate::SessionSummary::counts`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HitResult {
    /// Inside the GREAT half-window.
    Great,
    /// Inside the OK half-window (but outside GREAT).
    Ok,
    /// Inside the MEH half-window (but outside OK).
    Meh,
    /// Not hit before the MEH window expired (auto-miss).
    Miss,
}

impl HitResult {
    /// Stable tag used in canonical hash encodings.
    pub(crate) fn tag(self) -> u8 {
        match self {
            Self::Great => 0,
            Self::Ok => 1,
            Self::Meh => 2,
            Self::Miss => 3,
        }
    }

    /// Index into [`crate::SessionSummary::counts`] (`[great, ok, meh, miss]`).
    pub(crate) fn index(self) -> usize {
        self.tag() as usize
    }

    /// Native base score. [PROPOSED] binding contract: Great=300, Ok=100,
    /// Meh=50, Miss=0 (native score, explicitly NOT stable score).
    pub(crate) fn base_score(self) -> u64 {
        match self {
            Self::Great => 300,
            Self::Ok => 100,
            Self::Meh => 50,
            Self::Miss => 0,
        }
    }

    /// Native health delta in per-mille. [PROPOSED] binding contract:
    /// Great +20, Ok +10, Meh +4, Miss −40 (clamped to 0..=1000 by the
    /// session).
    pub(crate) fn health_delta_pm(self) -> i64 {
        match self {
            Self::Great => 20,
            Self::Ok => 10,
            Self::Meh => 4,
            Self::Miss => -40,
        }
    }

    /// Native accuracy weight in per-mille. [PROPOSED] binding contract:
    /// Great=1000, Ok=333, Meh=167, Miss=0.
    pub(crate) fn accuracy_weight_pm(self) -> u64 {
        match self {
            Self::Great => 1000,
            Self::Ok => 333,
            Self::Meh => 167,
            Self::Miss => 0,
        }
    }
}

/// Session lifecycle state.
///
/// [PROPOSED] gameplay-engine.md §10.1 state machine (Loading is handled by
/// the caller; this crate starts at `Ready`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SessionState {
    /// Compiled and awaiting the first simulation advance.
    Ready,
    /// Simulation is running.
    Playing,
    /// Simulation is frozen; gameplay input is rejected.
    Paused,
    /// All objects judged and the simulation advanced past the last
    /// judgement time.
    Passed,
    /// Health reached 0.
    Failed,
    /// The attempt was abandoned by a Quit (or Retry) control.
    Quit,
    /// Input queue overflow; ranked submission is blocked.
    Invalid,
}

impl SessionState {
    /// Stable tag used in canonical hash encodings.
    pub(crate) fn tag(self) -> u8 {
        match self {
            Self::Ready => 0,
            Self::Playing => 1,
            Self::Paused => 2,
            Self::Passed => 3,
            Self::Failed => 4,
            Self::Quit => 5,
            Self::Invalid => 6,
        }
    }

    /// Whether this is a terminal state (no further simulation).
    pub(crate) fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Passed | Self::Failed | Self::Quit | Self::Invalid
        )
    }
}

/// A session control action.
///
/// [PROPOSED] binding contract. Retry is executed by the caller creating a
/// new [`crate::Session`] with `generation + 1`; see [`crate::Session::control`]
/// for what this session does with a Retry control.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SessionControl {
    /// Freeze the simulation.
    Pause,
    /// Continue from the same logical time.
    Resume,
    /// Abandon this attempt; the caller starts a new generation.
    Retry,
    /// Abandon this attempt with the Quit outcome.
    Quit,
}

impl SessionControl {
    /// Stable tag used in canonical hash encodings.
    pub(crate) fn tag(self) -> u8 {
        match self {
            Self::Pause => 0,
            Self::Resume => 1,
            Self::Retry => 2,
            Self::Quit => 3,
        }
    }
}

/// Hitsound sample kinds.
///
/// [PROPOSED] binding contract enum. v1 emits only [`HitsoundKind::NormalHit`]
/// — see crate docs: Whistle/Finish/Clap require fixture data that is not
/// compiled this milestone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HitsoundKind {
    /// Normal hit sample.
    NormalHit,
    /// Whistle sample.
    Whistle,
    /// Finish sample.
    Finish,
    /// Clap sample.
    Clap,
}

impl HitsoundKind {
    /// Stable tag used in canonical hash encodings.
    pub(crate) fn tag(self) -> u8 {
        match self {
            Self::NormalHit => 0,
            Self::Whistle => 1,
            Self::Finish => 2,
            Self::Clap => 3,
        }
    }
}

/// A canonical, hashable session event.
///
/// [PROPOSED] gameplay-engine.md §6.2: the log is append-only, every event
/// carries a monotonically increasing `seq` (starting at 0) and a logical
/// `time_ns` on the beatmap timeline, and the log order is canonical
/// (non-decreasing `time_ns`; ties broken by emission rules documented on
/// [`crate::Session`]). The full log is hashed into
/// [`crate::Session::canonical_hash`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CanonicalEvent {
    /// A judgement was applied to a hit object.
    Judgement {
        /// Monotonically increasing event sequence number.
        seq: u64,
        /// Stable id of the judged circle.
        object_id: u32,
        /// The awarded result.
        result: HitResult,
        /// Signed hit error in nanoseconds (press time − object time).
        /// Auto-misses carry `0` (no input caused them; [PROPOSED]
        /// convention, see [`crate::Session`] docs).
        error_ns: i64,
        /// Logical time of the judgement: the press time for hits, the
        /// expiry deadline (`time_ns + meh_ns`) for auto-misses.
        time_ns: i64,
        /// Cursor position at the press; auto-misses carry the circle's own
        /// position ([PROPOSED] convention).
        position: LogicalPosition,
        /// Button bitmask of the press; auto-misses carry `0`.
        buttons: u32,
    },
    /// The combo was broken by a miss (emitted only when the combo was
    /// non-zero; [PROPOSED] convention).
    ComboBreak {
        /// Monotonically increasing event sequence number.
        seq: u64,
        /// Stable id of the missed circle.
        object_id: u32,
        /// Logical time of the miss (expiry deadline).
        time_ns: i64,
    },
    /// A hitsound should play. Emitted with every judgement (v1: NormalHit
    /// only, volume 1000 per-mille).
    Hitsound {
        /// Monotonically increasing event sequence number.
        seq: u64,
        /// Sample kind.
        kind: HitsoundKind,
        /// Logical time the sound is due.
        time_ns: i64,
        /// Volume in per-mille.
        volume_pm: i32,
    },
    /// A session control took effect (including auto-pause on focus loss).
    Control {
        /// Monotonically increasing event sequence number.
        seq: u64,
        /// The control that took effect.
        control: SessionControl,
        /// Logical time at which it took effect.
        time_ns: i64,
    },
    /// The session reached a terminal state (emitted exactly once).
    Outcome {
        /// Monotonically increasing event sequence number.
        seq: u64,
        /// The terminal state.
        outcome: SessionState,
        /// Logical time of the outcome.
        time_ns: i64,
    },
}

impl CanonicalEvent {
    /// Encodes this event into a canonical hash encoder.
    ///
    /// The encoding is fixed and documented here because it defines the
    /// canonical hash: a `u8` variant tag followed by the fields in
    /// declaration order, integers little-endian via [`HashEncoder`].
    pub(crate) fn encode(&self, h: &mut HashEncoder) {
        match self {
            Self::Judgement {
                seq,
                object_id,
                result,
                error_ns,
                time_ns,
                position,
                buttons,
            } => {
                h.write_u8(0);
                h.write_u64(*seq);
                h.write_u32(*object_id);
                h.write_u8(result.tag());
                h.write_i64(*error_ns);
                h.write_i64(*time_ns);
                h.write_i32(position.x);
                h.write_i32(position.y);
                h.write_u32(*buttons);
            }
            Self::ComboBreak {
                seq,
                object_id,
                time_ns,
            } => {
                h.write_u8(1);
                h.write_u64(*seq);
                h.write_u32(*object_id);
                h.write_i64(*time_ns);
            }
            Self::Hitsound {
                seq,
                kind,
                time_ns,
                volume_pm,
            } => {
                h.write_u8(2);
                h.write_u64(*seq);
                h.write_u8(kind.tag());
                h.write_i64(*time_ns);
                h.write_i32(*volume_pm);
            }
            Self::Control {
                seq,
                control,
                time_ns,
            } => {
                h.write_u8(3);
                h.write_u64(*seq);
                h.write_u8(control.tag());
                h.write_i64(*time_ns);
            }
            Self::Outcome {
                seq,
                outcome,
                time_ns,
            } => {
                h.write_u8(4);
                h.write_u64(*seq);
                h.write_u8(outcome.tag());
                h.write_i64(*time_ns);
            }
        }
    }
}
