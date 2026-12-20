//! # nagoya-client-gameplay
//!
//! Deterministic, renderer-independent rhythm gameplay simulation for the
//! nagoya! client foundation: judgement windows, event-time input handling,
//! an append-only canonical event log, and replay-supporting session
//! summaries.
//!
//! Evidence and design contract: `docs/research/client/gameplay-engine.md`
//! (especially §3 clock domains, §4 input processing, §5 hit detection,
//! §6 frame-independent simulation, §8.4 determinism contract, §10 session
//! states, §13 test catalog) and `docs/research/client/gameplay-verification.md`
//! §4.1/§4.3 (boundary and partition-invariance procedures). The binding
//! public API and native simulation semantics come from the client-foundation
//! wave coordination contract, section `nagoya-client-gameplay`.
//!
//! ## Determinism contract
//!
//! [PROPOSED] gameplay-engine.md §8.4: identical (playable beatmap, ordered
//! input trace, control trace, clock map) must produce an identical canonical
//! event log and [`Session::canonical_hash`] regardless of how
//! [`Session::advance_to`] calls are partitioned (frame-rate independence,
//! gameplay-verification.md V-FPS-01). This crate implements that by:
//!
//! - judging every input at its **mapped beatmap timestamp**, never at a
//!   render-frame time (gameplay-engine.md §4.1: lazer judges from
//!   `Time.Current`; Nagoya's event-timestamp model is an intentional design
//!   difference);
//! - buffering submitted input in a bounded internal queue that is drained in
//!   FIFO order by [`Session::advance_to`], each event applied at its own
//!   logical time after the simulation has been advanced to that time
//!   (gameplay-engine.md §4.3 event-loop ordering);
//! - emitting every scheduled event (auto-misses, outcomes) at a logical time
//!   derived only from the beatmap and the input trace, never from the
//!   `advance_to` partition point;
//! - hashing only integer/fixed-point data via
//!   `nagoya_client_resources::hash::HashEncoder` (no floats, no endianness
//!   dependence).
//!
//! Host responsibilities implied by this design ([PROPOSED] §4.3): submit
//! input in non-decreasing beatmap-time order and before advancing the
//! simulation past an input's timestamp; issue session controls at well-defined
//! logical times. Violations are rejected with [`SessionError`] rather than
//! judged at a wrong time.
//!
//! ## Documented gaps for this milestone (client contracts §6)
//!
//! - **Sliders, spinners and mania holds are NOT compiled.** [`compile_osu`]
//!   compiles circles only and rejects beatmaps containing other object kinds
//!   ([`CompileError::NonCircleObjects`]) rather than silently dropping them,
//!   because a silently truncated playable beatmap would produce dishonest
//!   "Passed" outcomes. Slider/spinner compilation is a later milestone
//!   (gameplay-engine.md §5.2/§5.3).
//! - Only ruleset mode 0 (osu!) compiles; other modes are rejected with
//!   [`CompileError::UnsupportedMode`].
//! - No mods pipeline (DT/HT are expressed through the caller-supplied
//!   [`nagoya_client_platform::ClockMap`], not through compiled mods;
//!   gameplay-engine.md §9).
//! - No `stable-compat` judgement profile: the stable rounding rule is
//!   [UNRESOLVED] (gameplay-engine.md §3.3, gameplay-verification.md §4.1).
//!   [`JudgementProfile::LazerReference`] exists for cross-client comparison
//!   only and is not a stable claim.
//! - Hitsounds: v1 emits [`HitsoundKind::NormalHit`] with every judgement per
//!   the binding contract; Whistle/Finish/Clap and a distinct miss sample are
//!   not emitted (no fixture data is compiled this milestone).
//! - Legacy `.osr` replays are out of scope (gameplay-engine.md §15); the
//!   native replay codec lives in the separate `nagoya-client-replay` crate.
//!
//! Dependency rule: this crate depends only on `nagoya-client-platform`,
//! `nagoya-client-input`, `nagoya-client-beatmap`, `nagoya-client-resources`
//! (hashing only), `nagoya-domain` (`Ruleset` only) and `thiserror`. No
//! render/audio/skin/UI types, no async, no unsafe.

mod compile;
mod event;
mod session;
mod windows;

pub use compile::{compile_osu, CompileError, HitCircle, PlayableBeatmap};
pub use event::{CanonicalEvent, HitResult, HitsoundKind, SessionControl, SessionState};
pub use session::{
    CircleSnapshot, CircleVisualState, RenderSnapshot, Session, SessionError, SessionSummary,
};
pub use windows::{JudgementProfile, JudgementWindows};
