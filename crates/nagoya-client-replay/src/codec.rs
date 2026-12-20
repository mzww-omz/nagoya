//! The NGRP v1 wire format: deterministic little-endian encoding and strict
//! bounded decoding of [`NativeReplay`].
//!
//! Evidence: `docs/research/client/gameplay-engine.md` §8.2 (native replay
//! design: integer-nanosecond logical time, fixed-point positions, full
//! profile identity, canonical result hash) and the binding client-foundation
//! wave contract section `nagoya-client-replay`. The format itself is
//! **[PROPOSED]** — it is an original Nagoya design, not a reverse-engineered
//! proprietary format.
//!
//! ## Wire layout (version 1, all integers little-endian)
//!
//! ```text
//! magic               4 bytes  "NGRP" ([`REPLAY_MAGIC`])
//! version             u32      [`REPLAY_VERSION`] (1)
//! ruleset             u8       stable mode byte 0..=3 (nagoya_domain::Ruleset)
//! profile             u8       0 = Native, 1 = LazerReference
//! playable_hash       32 bytes SHA-256 of the compiled playable beatmap
//! engine_version      u32 len + UTF-8 bytes (len <= [`MAX_STRING_BYTES`])
//! generation          u64
//! input_count         u32
//! control_count       u32
//! inputs              input_count × InputEvent encoding (below)
//! controls            control_count × (i64 beatmap ns + u8 control tag)
//! expected_canonical_hash  32 bytes
//! summary             SessionSummary encoding (below)
//! ```
//!
//! Both event counts sit in the header (before any event bytes) so a decoder
//! can enforce [`MAX_EVENTS`] before reading or allocating anything.
//!
//! ```text
//! InputEvent encoding:
//!   source_sequence           u64
//!   session_generation        u64
//!   kind                      u8  (0 CursorMove, 1 Press, 2 Release,
//!                                   3 FocusGained, 4 FocusLost)
//!   timestamp_ns              i64 (monotonic domain)
//!   receipt_ns                i64
//!   timestamp_source          u8  (0 Device, 1 OsMonotonic, 2 Receipt,
//!                                   3 Synthetic)
//!   timestamp_uncertainty_ns  u64
//!   position flag             u8  (0 = None, 1 = Some)
//!   position.x                i32 (only when flag = 1; 1/256-px units)
//!   position.y                i32 (only when flag = 1)
//!   buttons                   u32
//!
//! SessionSummary encoding:
//!   outcome          u8   (0 Ready, 1 Playing, 2 Paused, 3 Passed,
//!                            4 Failed, 5 Quit, 6 Invalid)
//!   counts           4 × u32 ([great, ok, meh, miss])
//!   max_combo        u32
//!   score            u64
//!   accuracy_pm      u32
//!   canonical_hash   32 bytes
//!   event_count      u64
//!   generation       u64
//! ```
//!
//! Enum tags follow the declaration order of the source enums and mirror the
//! canonical tags used inside `nagoya-client-gameplay` where those exist
//! (profile, session control, session state), so wire values stay consistent
//! with canonical-hash encodings.
//!
//! ## Bounds
//!
//! - At most [`MAX_EVENTS`] recorded events in total (inputs + controls).
//! - Length-prefixed strings are at most [`MAX_STRING_BYTES`] bytes.
//! - Decoding rejects truncation, trailing bytes, unknown versions, unknown
//!   enum tags, invalid UTF-8, and out-of-bounds counts/lengths, and never
//!   pre-allocates from untrusted count fields (vectors grow by pushing
//!   actually-decoded entries only).
//! - [`NativeReplay::encode`] panics (documented) when the value exceeds the
//!   format bounds, because its binding signature returns `Vec<u8>` rather
//!   than a `Result`; every byte string `encode` produces is accepted by
//!   [`NativeReplay::decode`].

use nagoya_client_gameplay::{JudgementProfile, SessionControl, SessionState, SessionSummary};
use nagoya_client_input::{ClockSource, InputEvent, InputKind, LogicalPosition};
use nagoya_domain::Ruleset;

/// Magic bytes at the start of every native replay.
///
/// [PROPOSED] binding contract constant; original Nagoya design
/// (gameplay-engine.md §8.2), not a proprietary format.
pub const REPLAY_MAGIC: &[u8; 4] = b"NGRP";

/// Format version implemented by this crate.
///
/// [PROPOSED] binding contract constant. Decoding rejects any other version
/// with [`ReplayError::UnsupportedVersion`].
pub const REPLAY_VERSION: u32 = 1;

/// Maximum total number of recorded events (inputs + controls) in one replay.
///
/// [PROPOSED] binding contract bound ("max 1_000_000 events"). Enforced on
/// both encode (panic, see module docs) and decode
/// ([`ReplayError::TooManyEvents`]).
pub const MAX_EVENTS: usize = 1_000_000;

/// Maximum byte length of a length-prefixed string (`engine_version`).
///
/// [PROPOSED] binding contract bound ("max 64-byte strings").
pub const MAX_STRING_BYTES: usize = 64;

/// Replay decoding/encoding failures.
///
/// Variant set is the binding contract. Decoding is strict: any deviation
/// from the version-1 layout is rejected rather than partially accepted.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ReplayError {
    /// The byte string violates the format (bad magic, unknown enum tag,
    /// invalid UTF-8, out-of-bounds string length, ...).
    #[error("malformed replay: {0}")]
    Malformed(String),
    /// The declared event counts exceed [`MAX_EVENTS`].
    #[error("replay exceeds the event count limit")]
    TooManyEvents,
    /// The version field is not [`REPLAY_VERSION`].
    #[error("unsupported replay version")]
    UnsupportedVersion,
    /// The byte string ended before the format was fully read.
    #[error("truncated replay")]
    Truncated,
    /// Bytes remain after the summary was fully read.
    #[error("trailing bytes after the replay")]
    TrailingBytes,
}

/// A native NGRP replay: everything needed to re-simulate one recorded
/// attempt deterministically and to verify the result.
///
/// [PROPOSED] binding contract shape (gameplay-engine.md §8.2). Field notes:
///
/// - `playable_hash` identifies the exact compiled beatmap the recording was
///   made on; the session canonical hash covers it, so
///   [`NativeReplay::verify`] fails when played back against a different
///   playable beatmap.
/// - `inputs` carry monotonic-domain timestamps; playback maps them through
///   the caller-supplied [`nagoya_client_platform::ClockMap`], so the same
///   clock map used at recording time must be supplied at playback.
/// - `controls` carry beatmap-timeline timestamps (the advance target the
///   host used when issuing the control).
/// - `expected_canonical_hash` is the canonical hash the recording produced;
///   `summary` is the full recorded [`SessionSummary`] (its `canonical_hash`
///   field duplicates `expected_canonical_hash` in an honest recording).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeReplay {
    /// Ruleset the recording was made on.
    pub ruleset: Ruleset,
    /// Judgement profile the playable beatmap was compiled with.
    pub profile: JudgementProfile,
    /// SHA-256 hash of the compiled playable beatmap.
    pub playable_hash: [u8; 32],
    /// Engine version string that produced the recording (≤ 64 bytes).
    pub engine_version: String,
    /// Session generation of the recording.
    pub generation: u64,
    /// Ordered input events (monotonic-domain timestamps), in recorded order.
    pub inputs: Vec<InputEvent>,
    /// Session-control events as `(beatmap ns, control)`, in recorded order.
    pub controls: Vec<(i64, SessionControl)>,
    /// Canonical hash the recording is expected to reproduce on playback.
    pub expected_canonical_hash: [u8; 32],
    /// The recorded session summary.
    pub summary: SessionSummary,
}

impl NativeReplay {
    /// Encodes this replay into the deterministic little-endian NGRP v1
    /// byte format documented in the module docs.
    ///
    /// # Panics
    ///
    /// Panics if the replay exceeds the format bounds (combined event count
    /// above [`MAX_EVENTS`] or `engine_version` above [`MAX_STRING_BYTES`]
    /// bytes). The binding contract signature returns `Vec<u8>` (not a
    /// `Result`), so out-of-bounds values are rejected loudly here; every
    /// byte string this function produces is accepted by
    /// [`NativeReplay::decode`].
    pub fn encode(&self) -> Vec<u8> {
        assert!(
            self.inputs.len().saturating_add(self.controls.len()) <= MAX_EVENTS,
            "replay exceeds the NGRP event count limit (MAX_EVENTS = {MAX_EVENTS})"
        );
        assert!(
            self.engine_version.len() <= MAX_STRING_BYTES,
            "engine_version exceeds the NGRP string limit (MAX_STRING_BYTES = {MAX_STRING_BYTES})"
        );
        let mut w = Writer::new();
        w.bytes(REPLAY_MAGIC);
        w.u32(REPLAY_VERSION);
        w.u8(ruleset_tag(self.ruleset));
        w.u8(profile_tag(self.profile));
        w.hash(&self.playable_hash);
        w.string(&self.engine_version);
        w.u64(self.generation);
        w.u32(self.inputs.len() as u32);
        w.u32(self.controls.len() as u32);
        for ev in &self.inputs {
            encode_input(&mut w, ev);
        }
        for (time_ns, control) in &self.controls {
            w.i64(*time_ns);
            w.u8(control_tag(*control));
        }
        w.hash(&self.expected_canonical_hash);
        encode_summary(&mut w, &self.summary);
        w.buf
    }

    /// Decodes a byte string into a [`NativeReplay`], enforcing every format
    /// bound strictly.
    ///
    /// Rejects (without panicking): bad magic ([`ReplayError::Malformed`]),
    /// unknown versions ([`ReplayError::UnsupportedVersion`]), truncation
    /// ([`ReplayError::Truncated`]), trailing bytes
    /// ([`ReplayError::TrailingBytes`]), event counts above [`MAX_EVENTS`]
    /// ([`ReplayError::TooManyEvents`]), strings above [`MAX_STRING_BYTES`],
    /// invalid UTF-8, and unknown enum tags. Decoding is structural only: it
    /// does not check semantic invariants (e.g. that input generations match
    /// [`NativeReplay::generation`]); [`NativeReplay::verify`] is the
    /// semantic gate.
    pub fn decode(bytes: &[u8]) -> Result<NativeReplay, ReplayError> {
        let mut r = Reader::new(bytes);
        if r.take(REPLAY_MAGIC.len())? != REPLAY_MAGIC {
            return Err(ReplayError::Malformed("bad magic".to_string()));
        }
        let version = r.u32()?;
        if version != REPLAY_VERSION {
            return Err(ReplayError::UnsupportedVersion);
        }
        let ruleset = ruleset_from_tag(r.u8()?)?;
        let profile = profile_from_tag(r.u8()?)?;
        let playable_hash = r.hash()?;
        let engine_version = r.string()?;
        let generation = r.u64()?;
        let input_count = u64::from(r.u32()?);
        let control_count = u64::from(r.u32()?);
        if input_count + control_count > MAX_EVENTS as u64 {
            return Err(ReplayError::TooManyEvents);
        }
        // No pre-allocation from untrusted counts: push only what decodes.
        let mut inputs = Vec::new();
        for _ in 0..input_count {
            inputs.push(decode_input(&mut r)?);
        }
        let mut controls = Vec::new();
        for _ in 0..control_count {
            let time_ns = r.i64()?;
            let control = control_from_tag(r.u8()?)?;
            controls.push((time_ns, control));
        }
        let expected_canonical_hash = r.hash()?;
        let summary = decode_summary(&mut r)?;
        if r.remaining() != 0 {
            return Err(ReplayError::TrailingBytes);
        }
        Ok(NativeReplay {
            ruleset,
            profile,
            playable_hash,
            engine_version,
            generation,
            inputs,
            controls,
            expected_canonical_hash,
            summary,
        })
    }
}

/// Little-endian byte writer for the wire format.
#[derive(Debug, Default)]
struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    fn new() -> Self {
        Self::default()
    }

    fn u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    fn u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    fn u64(&mut self, v: u64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    fn i64(&mut self, v: i64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    fn i32(&mut self, v: i32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    fn bytes(&mut self, b: &[u8]) {
        self.buf.extend_from_slice(b);
    }

    fn hash(&mut self, h: &[u8; 32]) {
        self.bytes(h);
    }

    fn string(&mut self, s: &str) {
        self.u32(s.len() as u32);
        self.bytes(s.as_bytes());
    }
}

/// Bounded cursor over the byte string being decoded.
struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn remaining(&self) -> usize {
        self.buf.len() - self.pos
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], ReplayError> {
        if self.remaining() < n {
            return Err(ReplayError::Truncated);
        }
        let out = &self.buf[self.pos..self.pos + n];
        self.pos += n;
        Ok(out)
    }

    fn u8(&mut self) -> Result<u8, ReplayError> {
        Ok(self.take(1)?[0])
    }

    fn u32(&mut self) -> Result<u32, ReplayError> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn u64(&mut self) -> Result<u64, ReplayError> {
        let b = self.take(8)?;
        Ok(u64::from_le_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    fn i64(&mut self) -> Result<i64, ReplayError> {
        let b = self.take(8)?;
        Ok(i64::from_le_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    fn i32(&mut self) -> Result<i32, ReplayError> {
        let b = self.take(4)?;
        Ok(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn hash(&mut self) -> Result<[u8; 32], ReplayError> {
        let b = self.take(32)?;
        let mut h = [0u8; 32];
        h.copy_from_slice(b);
        Ok(h)
    }

    fn string(&mut self) -> Result<String, ReplayError> {
        let len = self.u32()? as usize;
        if len > MAX_STRING_BYTES {
            return Err(ReplayError::Malformed(format!(
                "string length {len} exceeds MAX_STRING_BYTES = {MAX_STRING_BYTES}"
            )));
        }
        let bytes = self.take(len)?;
        String::from_utf8(bytes.to_vec())
            .map_err(|_| ReplayError::Malformed("string is not valid UTF-8".to_string()))
    }
}

fn encode_input(w: &mut Writer, ev: &InputEvent) {
    w.u64(ev.source_sequence);
    w.u64(ev.session_generation);
    w.u8(kind_tag(ev.kind));
    w.i64(ev.timestamp_ns);
    w.i64(ev.receipt_ns);
    w.u8(clock_source_tag(ev.timestamp_source));
    w.u64(ev.timestamp_uncertainty_ns);
    match ev.position {
        Some(position) => {
            w.u8(1);
            w.i32(position.x);
            w.i32(position.y);
        }
        None => w.u8(0),
    }
    w.u32(ev.buttons);
}

fn decode_input(r: &mut Reader<'_>) -> Result<InputEvent, ReplayError> {
    let source_sequence = r.u64()?;
    let session_generation = r.u64()?;
    let kind = kind_from_tag(r.u8()?)?;
    let timestamp_ns = r.i64()?;
    let receipt_ns = r.i64()?;
    let timestamp_source = clock_source_from_tag(r.u8()?)?;
    let timestamp_uncertainty_ns = r.u64()?;
    let position = match r.u8()? {
        0 => None,
        1 => {
            let x = r.i32()?;
            let y = r.i32()?;
            Some(LogicalPosition { x, y })
        }
        other => {
            return Err(ReplayError::Malformed(format!(
                "invalid position flag {other}"
            )))
        }
    };
    let buttons = r.u32()?;
    Ok(InputEvent {
        source_sequence,
        session_generation,
        kind,
        timestamp_ns,
        receipt_ns,
        timestamp_source,
        timestamp_uncertainty_ns,
        position,
        buttons,
    })
}

fn encode_summary(w: &mut Writer, s: &SessionSummary) {
    w.u8(state_tag(s.outcome));
    for count in s.counts {
        w.u32(count);
    }
    w.u32(s.max_combo);
    w.u64(s.score);
    w.u32(s.accuracy_pm);
    w.hash(&s.canonical_hash);
    w.u64(s.event_count);
    w.u64(s.generation);
}

fn decode_summary(r: &mut Reader<'_>) -> Result<SessionSummary, ReplayError> {
    let outcome = state_from_tag(r.u8()?)?;
    let mut counts = [0u32; 4];
    for count in &mut counts {
        *count = r.u32()?;
    }
    let max_combo = r.u32()?;
    let score = r.u64()?;
    let accuracy_pm = r.u32()?;
    let canonical_hash = r.hash()?;
    let event_count = r.u64()?;
    let generation = r.u64()?;
    Ok(SessionSummary {
        outcome,
        counts,
        max_combo,
        score,
        accuracy_pm,
        canonical_hash,
        event_count,
        generation,
    })
}

/// Wire tag for a ruleset: the stable mode byte (0..=3).
fn ruleset_tag(ruleset: Ruleset) -> u8 {
    ruleset.stable_mode_byte()
}

fn ruleset_from_tag(tag: u8) -> Result<Ruleset, ReplayError> {
    Ruleset::from_stable_mode_byte(tag)
        .ok_or_else(|| ReplayError::Malformed(format!("unknown ruleset byte {tag}")))
}

/// Wire tag for a judgement profile; mirrors the canonical tag used inside
/// `nagoya-client-gameplay` (Native = 0, LazerReference = 1).
fn profile_tag(profile: JudgementProfile) -> u8 {
    match profile {
        JudgementProfile::Native => 0,
        JudgementProfile::LazerReference => 1,
    }
}

fn profile_from_tag(tag: u8) -> Result<JudgementProfile, ReplayError> {
    match tag {
        0 => Ok(JudgementProfile::Native),
        1 => Ok(JudgementProfile::LazerReference),
        other => Err(ReplayError::Malformed(format!(
            "unknown judgement profile tag {other}"
        ))),
    }
}

/// Wire tag for an input kind, in declaration order.
fn kind_tag(kind: InputKind) -> u8 {
    match kind {
        InputKind::CursorMove => 0,
        InputKind::Press => 1,
        InputKind::Release => 2,
        InputKind::FocusGained => 3,
        InputKind::FocusLost => 4,
    }
}

fn kind_from_tag(tag: u8) -> Result<InputKind, ReplayError> {
    match tag {
        0 => Ok(InputKind::CursorMove),
        1 => Ok(InputKind::Press),
        2 => Ok(InputKind::Release),
        3 => Ok(InputKind::FocusGained),
        4 => Ok(InputKind::FocusLost),
        other => Err(ReplayError::Malformed(format!(
            "unknown input kind tag {other}"
        ))),
    }
}

/// Wire tag for a clock source, in declaration order.
fn clock_source_tag(source: ClockSource) -> u8 {
    match source {
        ClockSource::Device => 0,
        ClockSource::OsMonotonic => 1,
        ClockSource::Receipt => 2,
        ClockSource::Synthetic => 3,
    }
}

fn clock_source_from_tag(tag: u8) -> Result<ClockSource, ReplayError> {
    match tag {
        0 => Ok(ClockSource::Device),
        1 => Ok(ClockSource::OsMonotonic),
        2 => Ok(ClockSource::Receipt),
        3 => Ok(ClockSource::Synthetic),
        other => Err(ReplayError::Malformed(format!(
            "unknown clock source tag {other}"
        ))),
    }
}

/// Wire tag for a session control; mirrors the canonical tag used inside
/// `nagoya-client-gameplay` (Pause = 0, Resume = 1, Retry = 2, Quit = 3).
fn control_tag(control: SessionControl) -> u8 {
    match control {
        SessionControl::Pause => 0,
        SessionControl::Resume => 1,
        SessionControl::Retry => 2,
        SessionControl::Quit => 3,
    }
}

fn control_from_tag(tag: u8) -> Result<SessionControl, ReplayError> {
    match tag {
        0 => Ok(SessionControl::Pause),
        1 => Ok(SessionControl::Resume),
        2 => Ok(SessionControl::Retry),
        3 => Ok(SessionControl::Quit),
        other => Err(ReplayError::Malformed(format!(
            "unknown session control tag {other}"
        ))),
    }
}

/// Wire tag for a session state; mirrors the canonical tag used inside
/// `nagoya-client-gameplay` (Ready = 0 .. Invalid = 6).
fn state_tag(state: SessionState) -> u8 {
    match state {
        SessionState::Ready => 0,
        SessionState::Playing => 1,
        SessionState::Paused => 2,
        SessionState::Passed => 3,
        SessionState::Failed => 4,
        SessionState::Quit => 5,
        SessionState::Invalid => 6,
    }
}

fn state_from_tag(tag: u8) -> Result<SessionState, ReplayError> {
    match tag {
        0 => Ok(SessionState::Ready),
        1 => Ok(SessionState::Playing),
        2 => Ok(SessionState::Paused),
        3 => Ok(SessionState::Passed),
        4 => Ok(SessionState::Failed),
        5 => Ok(SessionState::Quit),
        6 => Ok(SessionState::Invalid),
        other => Err(ReplayError::Malformed(format!(
            "unknown session state tag {other}"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enum_tags_roundtrip() {
        for ruleset in Ruleset::ALL {
            assert_eq!(ruleset_from_tag(ruleset_tag(ruleset)), Ok(ruleset));
        }
        for profile in [JudgementProfile::Native, JudgementProfile::LazerReference] {
            assert_eq!(profile_from_tag(profile_tag(profile)), Ok(profile));
        }
        for kind in [
            InputKind::CursorMove,
            InputKind::Press,
            InputKind::Release,
            InputKind::FocusGained,
            InputKind::FocusLost,
        ] {
            assert_eq!(kind_from_tag(kind_tag(kind)), Ok(kind));
        }
        for source in [
            ClockSource::Device,
            ClockSource::OsMonotonic,
            ClockSource::Receipt,
            ClockSource::Synthetic,
        ] {
            assert_eq!(clock_source_from_tag(clock_source_tag(source)), Ok(source));
        }
        for control in [
            SessionControl::Pause,
            SessionControl::Resume,
            SessionControl::Retry,
            SessionControl::Quit,
        ] {
            assert_eq!(control_from_tag(control_tag(control)), Ok(control));
        }
        for state in [
            SessionState::Ready,
            SessionState::Playing,
            SessionState::Paused,
            SessionState::Passed,
            SessionState::Failed,
            SessionState::Quit,
            SessionState::Invalid,
        ] {
            assert_eq!(state_from_tag(state_tag(state)), Ok(state));
        }
    }

    #[test]
    fn unknown_tags_are_rejected() {
        assert!(matches!(
            ruleset_from_tag(4),
            Err(ReplayError::Malformed(_))
        ));
        assert!(matches!(
            profile_from_tag(2),
            Err(ReplayError::Malformed(_))
        ));
        assert!(matches!(kind_from_tag(5), Err(ReplayError::Malformed(_))));
        assert!(matches!(
            clock_source_from_tag(4),
            Err(ReplayError::Malformed(_))
        ));
        assert!(matches!(
            control_from_tag(4),
            Err(ReplayError::Malformed(_))
        ));
        assert!(matches!(state_from_tag(7), Err(ReplayError::Malformed(_))));
    }

    #[test]
    fn reader_reports_truncation() {
        let short = [1u8, 2, 3];
        let mut r = Reader::new(&short);
        assert_eq!(r.u32(), Err(ReplayError::Truncated));
        let exact = [1u8, 2, 3, 4];
        let mut r = Reader::new(&exact);
        assert_eq!(r.u32(), Ok(0x0403_0201));
        assert_eq!(r.u8(), Err(ReplayError::Truncated));
    }

    #[test]
    fn reader_enforces_string_bounds() {
        // Length above the bound is rejected before any byte is read.
        let too_long = 65u32.to_le_bytes();
        let mut r = Reader::new(&too_long);
        assert!(matches!(r.string(), Err(ReplayError::Malformed(_))));
        // Declared length within bounds but missing bytes truncates.
        let mut bytes = 64u32.to_le_bytes().to_vec();
        bytes.extend_from_slice(&[0x61; 3]);
        let mut r = Reader::new(&bytes);
        assert_eq!(r.string(), Err(ReplayError::Truncated));
        // Invalid UTF-8 is malformed.
        let mut bytes = 1u32.to_le_bytes().to_vec();
        bytes.push(0xFF);
        let mut r = Reader::new(&bytes);
        assert!(matches!(r.string(), Err(ReplayError::Malformed(_))));
    }

    #[test]
    fn writer_is_little_endian() {
        let mut w = Writer::new();
        w.u32(0x0102_0304);
        w.u64(0x0102_0304_0506_0708);
        w.i32(-2);
        assert_eq!(
            w.buf,
            vec![
                0x04, 0x03, 0x02, 0x01, 0x08, 0x07, 0x06, 0x05, 0x04, 0x03, 0x02, 0x01, 0xFE, 0xFF,
                0xFF, 0xFF,
            ]
        );
    }
}
