//! Codec integration tests for the NGRP v1 format.
//!
//! The golden byte string below is hand-derived from the wire layout
//! documented in `nagoya-client-replay::codec` (module docs) — it is NOT
//! captured from the encoder under test (AGENTS.md §6, tests/README.md
//! golden-fixture policy). All malformed-input expectations follow from the
//! documented strictness rules.

use nagoya_client_gameplay::{JudgementProfile, SessionControl, SessionState, SessionSummary};
use nagoya_client_input::{ClockSource, InputEvent, InputKind, LogicalPosition};
use nagoya_client_replay::{
    NativeReplay, ReplayError, MAX_EVENTS, MAX_STRING_BYTES, REPLAY_MAGIC, REPLAY_VERSION,
};
use nagoya_domain::Ruleset;

/// The golden replay: one input, one control, distinctive field values so
/// every wire field is exercised.
fn golden_replay() -> NativeReplay {
    NativeReplay {
        ruleset: Ruleset::Osu,
        profile: JudgementProfile::Native,
        playable_hash: [0xAB; 32],
        engine_version: "T".to_string(),
        generation: 1,
        inputs: vec![InputEvent {
            source_sequence: 0x0102_0304_0506_0708,
            session_generation: 1,
            kind: InputKind::Press,
            timestamp_ns: 0x1112_1314_1516_1718,
            receipt_ns: -2,
            timestamp_source: ClockSource::Synthetic,
            timestamp_uncertainty_ns: 9,
            position: Some(LogicalPosition {
                x: 0x1122_3344,
                y: -5,
            }),
            buttons: 1,
        }],
        controls: vec![(-1000, SessionControl::Quit)],
        expected_canonical_hash: [0xCD; 32],
        summary: SessionSummary {
            outcome: SessionState::Passed,
            counts: [1, 2, 3, 4],
            max_combo: 5,
            score: 6,
            accuracy_pm: 7,
            canonical_hash: [0xEF; 32],
            event_count: 8,
            generation: 1,
        },
    }
}

/// Hand-derived golden encoding of [`golden_replay`], field by field per the
/// documented wire layout. Byte offsets (used by the corruption tests):
///
/// ```text
/// 0..4     magic "NGRP"
/// 4..8     version u32 = 1
/// 8        ruleset = 0 (Osu)
/// 9        profile = 0 (Native)
/// 10..42   playable_hash (0xAB × 32)
/// 42..46   engine_version length u32 = 1
/// 46       'T'
/// 47..55   generation u64 = 1
/// 55..59   input_count u32 = 1
/// 59..63   control_count u32 = 1
/// 63..71   input.source_sequence u64
/// 71..79   input.session_generation u64 = 1
/// 79       input.kind = 1 (Press)
/// 80..88   input.timestamp_ns i64
/// 88..96   input.receipt_ns i64 = -2
/// 96       input.timestamp_source = 3 (Synthetic)
/// 97..105  input.timestamp_uncertainty_ns u64 = 9
/// 105      position flag = 1 (Some)
/// 106..110 position.x i32
/// 110..114 position.y i32 = -5
/// 114..118 input.buttons u32 = 1
/// 118..126 control beatmap ns i64 = -1000
/// 126      control tag = 3 (Quit)
/// 127..159 expected_canonical_hash (0xCD × 32)
/// 159      summary.outcome = 3 (Passed)
/// 160..176 summary.counts (1,2,3,4 as u32 LE)
/// 176..180 summary.max_combo u32 = 5
/// 180..188 summary.score u64 = 6
/// 188..192 summary.accuracy_pm u32 = 7
/// 192..224 summary.canonical_hash (0xEF × 32)
/// 224..232 summary.event_count u64 = 8
/// 232..240 summary.generation u64 = 1
/// ```
fn golden_bytes() -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(REPLAY_MAGIC);
    b.extend_from_slice(&REPLAY_VERSION.to_le_bytes());
    b.push(0); // ruleset: Osu (stable mode byte 0)
    b.push(0); // profile: Native
    b.extend_from_slice(&[0xAB; 32]);
    b.extend_from_slice(&1u32.to_le_bytes()); // engine_version length
    b.push(b'T');
    b.extend_from_slice(&1u64.to_le_bytes()); // generation
    b.extend_from_slice(&1u32.to_le_bytes()); // input_count
    b.extend_from_slice(&1u32.to_le_bytes()); // control_count
                                              // input
    b.extend_from_slice(&0x0102_0304_0506_0708u64.to_le_bytes());
    b.extend_from_slice(&1u64.to_le_bytes());
    b.push(1); // kind: Press
    b.extend_from_slice(&0x1112_1314_1516_1718i64.to_le_bytes());
    b.extend_from_slice(&(-2i64).to_le_bytes());
    b.push(3); // timestamp_source: Synthetic
    b.extend_from_slice(&9u64.to_le_bytes());
    b.push(1); // position flag: Some
    b.extend_from_slice(&0x1122_3344i32.to_le_bytes());
    b.extend_from_slice(&(-5i32).to_le_bytes());
    b.extend_from_slice(&1u32.to_le_bytes()); // buttons
                                              // control
    b.extend_from_slice(&(-1000i64).to_le_bytes());
    b.push(3); // Quit
               // expected canonical hash
    b.extend_from_slice(&[0xCD; 32]);
    // summary
    b.push(3); // outcome: Passed
    for count in [1u32, 2, 3, 4] {
        b.extend_from_slice(&count.to_le_bytes());
    }
    b.extend_from_slice(&5u32.to_le_bytes()); // max_combo
    b.extend_from_slice(&6u64.to_le_bytes()); // score
    b.extend_from_slice(&7u32.to_le_bytes()); // accuracy_pm
    b.extend_from_slice(&[0xEF; 32]); // canonical_hash
    b.extend_from_slice(&8u64.to_le_bytes()); // event_count
    b.extend_from_slice(&1u64.to_le_bytes()); // generation
    b
}

/// Overwrites `bytes[offset..offset + data.len()]` with `data`.
fn patch(bytes: &mut [u8], offset: usize, data: &[u8]) {
    bytes[offset..offset + data.len()].copy_from_slice(data);
}

#[test]
fn encode_matches_hand_derived_golden_bytes() {
    assert_eq!(golden_replay().encode(), golden_bytes());
}

#[test]
fn decode_matches_hand_derived_golden_replay() {
    assert_eq!(NativeReplay::decode(&golden_bytes()), Ok(golden_replay()));
}

#[test]
fn roundtrip_minimal_and_boundary_string_replays() {
    // Empty event lists and an empty engine version string.
    let mut minimal = golden_replay();
    minimal.inputs = Vec::new();
    minimal.controls = Vec::new();
    minimal.engine_version = String::new();
    let bytes = minimal.encode();
    assert_eq!(NativeReplay::decode(&bytes), Ok(minimal.clone()));
    assert_eq!(minimal.encode(), bytes); // deterministic re-encoding

    // Engine version exactly at the string bound.
    let mut at_bound = golden_replay();
    at_bound.engine_version = "x".repeat(MAX_STRING_BYTES);
    let bytes = at_bound.encode();
    assert_eq!(NativeReplay::decode(&bytes), Ok(at_bound));
}

#[test]
fn decode_rejects_bad_magic() {
    let mut bytes = golden_bytes();
    bytes[0] ^= 0xFF;
    assert!(matches!(
        NativeReplay::decode(&bytes),
        Err(ReplayError::Malformed(_))
    ));
}

#[test]
fn decode_rejects_unsupported_version() {
    let mut bytes = golden_bytes();
    patch(&mut bytes, 4, &2u32.to_le_bytes());
    assert_eq!(
        NativeReplay::decode(&bytes),
        Err(ReplayError::UnsupportedVersion)
    );
}

#[test]
fn decode_rejects_trailing_bytes() {
    let mut bytes = golden_bytes();
    bytes.push(0x00);
    assert_eq!(
        NativeReplay::decode(&bytes),
        Err(ReplayError::TrailingBytes)
    );
    let mut bytes = golden_bytes();
    bytes.extend_from_slice(&[0xAA; 100]);
    assert_eq!(
        NativeReplay::decode(&bytes),
        Err(ReplayError::TrailingBytes)
    );
}

#[test]
fn decode_rejects_every_truncated_prefix() {
    let bytes = golden_bytes();
    for end in 0..bytes.len() {
        assert_eq!(
            NativeReplay::decode(&bytes[..end]),
            Err(ReplayError::Truncated),
            "prefix of length {end} must be rejected as truncated"
        );
    }
}

#[test]
fn decode_rejects_oversized_event_counts() {
    // Single list above the limit.
    let mut bytes = golden_bytes();
    patch(&mut bytes, 55, &(MAX_EVENTS as u32 + 1).to_le_bytes());
    patch(&mut bytes, 59, &0u32.to_le_bytes());
    assert_eq!(
        NativeReplay::decode(&bytes),
        Err(ReplayError::TooManyEvents)
    );
    // Combined count above the limit (both lists individually below it).
    let mut bytes = golden_bytes();
    patch(&mut bytes, 55, &600_000u32.to_le_bytes());
    patch(&mut bytes, 59, &600_000u32.to_le_bytes());
    assert_eq!(
        NativeReplay::decode(&bytes),
        Err(ReplayError::TooManyEvents)
    );
}

#[test]
fn decode_count_at_limit_without_entries_truncates_without_allocating() {
    // Exactly MAX_EVENTS declared inputs but no entry bytes: accepted count,
    // then a clean truncation error — no huge pre-allocation from the
    // untrusted count field.
    let mut bytes = golden_bytes();
    patch(&mut bytes, 55, &(MAX_EVENTS as u32).to_le_bytes());
    patch(&mut bytes, 59, &0u32.to_le_bytes());
    bytes.truncate(63);
    assert_eq!(NativeReplay::decode(&bytes), Err(ReplayError::Truncated));
}

#[test]
fn decode_rejects_oversized_string() {
    let mut bytes = golden_bytes();
    patch(&mut bytes, 42, &(MAX_STRING_BYTES as u32 + 1).to_le_bytes());
    assert!(matches!(
        NativeReplay::decode(&bytes),
        Err(ReplayError::Malformed(_))
    ));
}

#[test]
fn decode_rejects_invalid_utf8_string() {
    let mut bytes = golden_bytes();
    patch(&mut bytes, 42, &1u32.to_le_bytes());
    bytes[46] = 0xFF;
    assert!(matches!(
        NativeReplay::decode(&bytes),
        Err(ReplayError::Malformed(_))
    ));
}

#[test]
fn decode_rejects_unknown_enum_tags() {
    // ruleset byte
    let mut bytes = golden_bytes();
    bytes[8] = 9;
    assert!(matches!(
        NativeReplay::decode(&bytes),
        Err(ReplayError::Malformed(_))
    ));
    // profile tag
    let mut bytes = golden_bytes();
    bytes[9] = 7;
    assert!(matches!(
        NativeReplay::decode(&bytes),
        Err(ReplayError::Malformed(_))
    ));
    // input kind tag
    let mut bytes = golden_bytes();
    bytes[79] = 9;
    assert!(matches!(
        NativeReplay::decode(&bytes),
        Err(ReplayError::Malformed(_))
    ));
    // clock source tag
    let mut bytes = golden_bytes();
    bytes[96] = 9;
    assert!(matches!(
        NativeReplay::decode(&bytes),
        Err(ReplayError::Malformed(_))
    ));
    // position flag
    let mut bytes = golden_bytes();
    bytes[105] = 2;
    assert!(matches!(
        NativeReplay::decode(&bytes),
        Err(ReplayError::Malformed(_))
    ));
    // control tag
    let mut bytes = golden_bytes();
    bytes[126] = 9;
    assert!(matches!(
        NativeReplay::decode(&bytes),
        Err(ReplayError::Malformed(_))
    ));
    // summary outcome tag
    let mut bytes = golden_bytes();
    bytes[159] = 9;
    assert!(matches!(
        NativeReplay::decode(&bytes),
        Err(ReplayError::Malformed(_))
    ));
}

/// Deterministic xorshift64 PRNG for the no-panic fuzz test (no external
/// crates; fixed seed so the test is reproducible).
struct XorShift(u64);

impl XorShift {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

#[test]
fn decode_never_panics_on_arbitrary_or_mutated_bytes() {
    let mut rng = XorShift(0x9E37_79B9_7F4A_7C15);
    // Arbitrary byte strings of arbitrary lengths.
    for _ in 0..2_000 {
        let len = (rng.next() % 256) as usize;
        let bytes: Vec<u8> = (0..len).map(|_| (rng.next() >> 32) as u8).collect();
        let _ = NativeReplay::decode(&bytes);
    }
    // Single-byte mutations of a valid encoding.
    let valid = golden_bytes();
    for _ in 0..2_000 {
        let mut bytes = valid.clone();
        let idx = (rng.next() as usize) % bytes.len();
        bytes[idx] ^= ((rng.next() >> 32) as u8) | 1;
        let _ = NativeReplay::decode(&bytes);
    }
}

#[test]
#[should_panic(expected = "event count limit")]
fn encode_panics_above_event_limit() {
    let mut replay = golden_replay();
    replay.inputs = Vec::new();
    replay.controls = vec![(0, SessionControl::Pause); MAX_EVENTS + 1];
    let _ = replay.encode();
}

#[test]
#[should_panic(expected = "string limit")]
fn encode_panics_above_string_limit() {
    let mut replay = golden_replay();
    replay.engine_version = "x".repeat(MAX_STRING_BYTES + 1);
    let _ = replay.encode();
}

#[test]
fn event_limit_boundary_roundtrips() {
    // Exactly MAX_EVENTS total events encodes and decodes cleanly.
    let mut replay = golden_replay();
    replay.inputs = Vec::new();
    replay.controls = vec![(0, SessionControl::Pause); MAX_EVENTS];
    let bytes = replay.encode();
    assert_eq!(NativeReplay::decode(&bytes), Ok(replay));
}
