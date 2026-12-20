//! # nagoya-client-replay
//!
//! Native NGRP versioned binary replay format for the nagoya! client:
//! deterministic little-endian encoding, strict bounded decoding,
//! deterministic playback through the gameplay session's own input/control
//! path, and verification by canonical-hash comparison.
//!
//! Evidence and design contract: `docs/research/client/gameplay-engine.md`
//! §8.2 (native replay design: integer-nanosecond logical time, fixed-point
//! positions, full profile identity, canonical result hash) and §8.4
//! (determinism contract), plus the binding client-foundation wave contract
//! section `nagoya-client-replay`. The NGRP format is an original Nagoya
//! design **[PROPOSED]**, not a reverse-engineered proprietary format.
//!
//! ## What a replay stores
//!
//! [`NativeReplay`] carries the full identity of a recorded attempt:
//! ruleset, judgement profile, playable-beatmap hash, engine version string,
//! session generation, the ordered [`nagoya_client_input::InputEvent`]s
//! (monotonic-domain timestamps, fixed-point positions), session-control
//! events with beatmap-timeline timestamps, the expected canonical result
//! hash, and the recorded [`nagoya_client_gameplay::SessionSummary`].
//!
//! ## Encoding and decoding
//!
//! [`NativeReplay::encode`] / [`NativeReplay::decode`] implement the NGRP v1
//! wire format (magic `"NGRP"`, version 1) documented in [`codec`]: deterministic
//! little-endian integers, length-prefixed strings, strict bounds (at most
//! [`MAX_EVENTS`] events, at most [`MAX_STRING_BYTES`] string bytes), and
//! rejection of truncation, trailing bytes, unknown versions, unknown enum
//! tags and invalid UTF-8 — without panicking and without allocating from
//! untrusted count fields.
//!
//! ## Playback and verification
//!
//! [`NativeReplay::playback`] re-simulates the recording on a fresh
//! [`nagoya_client_gameplay::Session`], feeding inputs and controls through
//! the same `submit_input`/`control` path as live play — judgement results are
//! never forced (gameplay-engine.md §8.2). [`NativeReplay::verify`] recomputes
//! the canonical hash and compares it with the recorded one; because the
//! gameplay log is partition-invariant (§8.4), playback reproduces the
//! recording regardless of how `advance_to` was partitioned live. See
//! [`playback`] for the exact canonical procedure and its documented
//! limitations.
//!
//! ## Documented gaps for this milestone
//!
//! - **Legacy `.osr` is NOT implemented.** The stable replay codec (LZMA
//!   payloads, integer-ms quantization, stable-specific header fields) is
//!   explicitly out of scope for this milestone; the LZMA and stable
//!   quantization questions remain OPEN in gameplay-engine.md §15. A future
//!   legacy exporter must run a verification pass and refuse "verified"
//!   labeling when integer-ms quantization changes a boundary judgement
//!   (gameplay-engine.md §8.2).
//! - Sliders, spinners and mania holds are not compiled by
//!   `nagoya-client-gameplay` this milestone, so replays can only cover
//!   circle-only beatmaps (gameplay crate documented gap).
//! - One replay covers one session generation; retry chains are separate
//!   replays. The live input-queue capacity is not stored (see [`playback`]).
//! - No mods pipeline: rate mods are expressed through the caller-supplied
//!   [`nagoya_client_platform::ClockMap`], which must be identical at
//!   recording and playback time.
//! - gameplay-engine.md §8.2 sketches a richer identity set (source beatmap
//!   hash, full configured mod list + compiled-mod hash, offset/correlation
//!   policy, initial RNG seed) than the binding wave contract's
//!   [`NativeReplay`] field list, which is authoritative for this milestone;
//!   the extra identity fields are deferred until a mods pipeline exists.
//!
//! Dependency rule: this crate depends only on `nagoya-client-gameplay`,
//! `nagoya-client-input`, `nagoya-client-platform`, `nagoya-client-resources`,
//! `nagoya-domain` (`Ruleset` only) and `thiserror`. Gameplay does not depend
//! on replay. No async, no unsafe.

mod codec;
mod playback;

pub use codec::{
    NativeReplay, ReplayError, MAX_EVENTS, MAX_STRING_BYTES, REPLAY_MAGIC, REPLAY_VERSION,
};
