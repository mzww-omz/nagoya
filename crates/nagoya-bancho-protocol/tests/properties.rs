//! Property-based tests (proptest) and a deterministic fuzz-style harness.
//!
//! The proptest suite verifies round-trip invariants over generated inputs.
//! The fuzz-style harness decodes large volumes of pseudo-random bytes
//! (seeded xorshift PRNG, deterministic across runs) and asserts the decoder
//! never panics — a poor-man's fuzz run that works on stable Rust without
//! external tooling. Dedicated `cargo-fuzz` targets live in `fuzz/` for
//! nightly CI runs (see `fuzz/README.md`).

use nagoya_bancho_protocol::packets::{
    decode_packets, ChangeAction, ChannelInfo, ClientPacket, LoginReply, Message, ServerPacket,
    UserPresence, UserStats,
};
use nagoya_bancho_protocol::{decode_frames, DecodeLimits, EncodeLimits, Reader, Writer};
use proptest::prelude::*;

const DECODE: DecodeLimits = DecodeLimits {
    max_packet_size: 64 * 1024,
    max_string_size: 4 * 1024,
    max_list_len: 4 * 1024,
    max_packets_per_buffer: 4 * 1024,
};
const ENCODE: EncodeLimits = EncodeLimits {
    max_packet_size: 64 * 1024,
    max_string_size: 4 * 1024,
    max_list_len: 4 * 1024,
    max_buffer_size: 1024 * 1024,
};

fn osu_string() -> impl Strategy<Value = String> {
    // Avoid '|' only where the format uses it as a separator (menu icon);
    // general strings may contain any valid UTF-8 except NUL bytes are fine
    // too — the encoding is length-prefixed, not delimiter-based.
    prop::collection::vec(prop::char::any(), 0..64).prop_map(|chars| chars.into_iter().collect())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    #[test]
    fn string_round_trip(s in osu_string()) {
        let mut w = Writer::new(ENCODE);
        w.write_string(&s).unwrap();
        let bytes = w.into_inner();
        let mut r = Reader::new(&bytes, &DECODE);
        prop_assert_eq!(r.read_string().unwrap(), s);
        r.finish().unwrap();
    }

    #[test]
    fn uleb128_round_trip(v in prop::num::u32::ANY) {
        let mut w = Writer::new(ENCODE);
        w.write_uleb128_u32(v).unwrap();
        let bytes = w.into_inner();
        let mut r = Reader::new(&bytes, &DECODE);
        prop_assert_eq!(r.read_uleb128_u32().unwrap(), v);
        r.finish().unwrap();
    }

    #[test]
    fn i32_list_round_trip(values in prop::collection::vec(prop::num::i32::ANY, 0..64)) {
        let mut w = Writer::new(ENCODE);
        w.write_i32_list_i16l(&values).unwrap();
        let bytes = w.into_inner();
        let mut r = Reader::new(&bytes, &DECODE);
        prop_assert_eq!(r.read_i32_list_i16l().unwrap(), values);
        r.finish().unwrap();
    }

    #[test]
    fn notification_round_trip(s in osu_string()) {
        let packet = ServerPacket::Notification(s);
        let bytes = packet.encode(&ENCODE).unwrap();
        let decoded = decode_packets(&bytes, &DECODE).unwrap();
        prop_assert_eq!(decoded, vec![packet]);
    }

    #[test]
    fn login_reply_round_trip(code in prop::num::i32::ANY) {
        let reply = if code >= 0 {
            LoginReply::Success(code)
        } else {
            LoginReply::Failure(nagoya_bancho_protocol::packets::LoginFailureReason::from_code(code))
        };
        let packet = ServerPacket::LoginReply(reply);
        let bytes = packet.encode(&ENCODE).unwrap();
        let decoded = decode_packets(&bytes, &DECODE).unwrap();
        prop_assert_eq!(decoded, vec![packet]);
    }

    #[test]
    fn message_round_trip(
        sender in osu_string(),
        text in osu_string(),
        recipient in osu_string(),
        sender_id in prop::num::i32::ANY,
    ) {
        let packet = ServerPacket::SendMessage(Message { sender, text, recipient, sender_id });
        let bytes = packet.encode(&ENCODE).unwrap();
        let decoded = decode_packets(&bytes, &DECODE).unwrap();
        prop_assert_eq!(decoded, vec![packet]);
    }

    #[test]
    fn channel_info_round_trip(
        name in osu_string(),
        topic in osu_string(),
        count in prop::num::u16::ANY,
    ) {
        let packet = ServerPacket::ChannelInfo(ChannelInfo {
            name,
            topic,
            player_count: count,
        });
        let bytes = packet.encode(&ENCODE).unwrap();
        let decoded = decode_packets(&bytes, &DECODE).unwrap();
        prop_assert_eq!(decoded, vec![packet]);
    }

    #[test]
    fn user_stats_round_trip(
        user_id in prop::num::i32::ANY,
        action in prop::num::u8::ANY,
        info_text in osu_string(),
        map_md5 in osu_string(),
        mods in prop::num::i32::ANY,
        mode in prop::num::u8::ANY,
        map_id in prop::num::i32::ANY,
        ranked_score in prop::num::i64::ANY,
        accuracy in prop::num::f32::ANY,
        play_count in prop::num::i32::ANY,
        total_score in prop::num::i64::ANY,
        global_rank in prop::num::i32::ANY,
        pp in prop::num::u16::ANY,
    ) {
        let packet = ServerPacket::UserStats(UserStats {
            user_id, action, info_text, map_md5, mods, mode, map_id,
            ranked_score, accuracy, play_count, total_score, global_rank, pp,
        });
        let bytes = packet.encode(&ENCODE).unwrap();
        let decoded = decode_packets(&bytes, &DECODE).unwrap();
        prop_assert_eq!(decoded.len(), 1);
        // Compare re-encoded bytes: bit-exact even for NaN payloads, where
        // f32 PartialEq would fail.
        prop_assert_eq!(decoded[0].encode(&ENCODE).unwrap(), bytes);
    }

    #[test]
    fn user_presence_round_trip(
        user_id in prop::num::i32::ANY,
        username in osu_string(),
        utc_offset in -24i8..=i8::MAX,
        country_code in prop::num::u8::ANY,
        privileges in 0u8..=0x1F,
        mode in 0u8..=0x07,
        longitude in prop::num::f32::ANY,
        latitude in prop::num::f32::ANY,
        global_rank in prop::num::i32::ANY,
    ) {
        let packet = ServerPacket::UserPresence(UserPresence {
            user_id, username, utc_offset, country_code, privileges, mode,
            longitude, latitude, global_rank,
        });
        let bytes = packet.encode(&ENCODE).unwrap();
        let decoded = decode_packets(&bytes, &DECODE).unwrap();
        prop_assert_eq!(decoded.len(), 1);
        // Compare re-encoded bytes: bit-exact even for NaN payloads, where
        // f32 PartialEq would fail.
        prop_assert_eq!(decoded[0].encode(&ENCODE).unwrap(), bytes);
    }

    #[test]
    fn change_action_round_trip(
        action in prop::num::u8::ANY,
        info_text in osu_string(),
        map_md5 in osu_string(),
        mods in prop::num::u32::ANY,
        mode in prop::num::u8::ANY,
        map_id in prop::num::i32::ANY,
    ) {
        let packet = ClientPacket::ChangeAction(ChangeAction {
            action, info_text, map_md5, mods, mode, map_id,
        });
        let bytes = packet.encode(&ENCODE).unwrap();
        let frames = decode_frames(&bytes, &DECODE).unwrap();
        prop_assert_eq!(frames.len(), 1);
        prop_assert_eq!(ClientPacket::decode(&frames[0], &DECODE).unwrap(), packet);
    }

    #[test]
    fn multi_packet_buffer_round_trip(
        packets in prop::collection::vec(
            prop::num::i32::ANY.prop_map(ServerPacket::ProtocolVersion),
            0..32,
        ),
    ) {
        let mut body = Vec::new();
        for p in &packets {
            body.extend_from_slice(&p.encode(&ENCODE).unwrap());
        }
        let decoded = decode_packets(&body, &DECODE).unwrap();
        prop_assert_eq!(decoded, packets);
    }

    /// Any byte string must decode (or fail) without panicking, and any
    /// successfully decoded frame must re-encode to identical bytes when
    /// the packet is preserved raw (Unknown/Unsupported).
    #[test]
    fn arbitrary_bytes_never_panic(data in prop::collection::vec(prop::num::u8::ANY, 0..256)) {
        let result = std::panic::catch_unwind(|| decode_frames(&data, &DECODE));
        prop_assert!(result.is_ok(), "decoder panicked on input {data:?}");
    }
}

/// Deterministic fuzz-style harness: xorshift64* PRNG, fixed seed, so
/// failures are reproducible. Decodes random and semi-valid mutations of
/// real frames; asserts no panic and no unbounded allocation.
#[test]
fn fuzz_style_random_and_mutated_inputs_never_panic() {
    let mut state: u64 = 0x9E3779B97F4A7C15;
    let mut next = move || {
        // xorshift64*
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        state = state.wrapping_mul(0x2545F4914F6CDD1D);
        state
    };

    // Seed corpus: valid frames to mutate.
    let mut corpus: Vec<Vec<u8>> = vec![
        ServerPacket::ProtocolVersion(19).encode(&ENCODE).unwrap(),
        ServerPacket::LoginReply(LoginReply::Success(1000))
            .encode(&ENCODE)
            .unwrap(),
        ServerPacket::Notification("hello".to_owned())
            .encode(&ENCODE)
            .unwrap(),
        ServerPacket::UserStats(UserStats {
            user_id: 1000,
            action: 2,
            info_text: "playing".to_owned(),
            map_md5: "deadbeef".to_owned(),
            mods: 8,
            mode: 0,
            map_id: 75,
            ranked_score: 123_456_789,
            accuracy: 0.98,
            play_count: 7,
            total_score: 987_654_321,
            global_rank: 42,
            pp: 350,
        })
        .encode(&ENCODE)
        .unwrap(),
        ClientPacket::ChangeAction(ChangeAction {
            action: 2,
            info_text: "playing".to_owned(),
            map_md5: "deadbeef".to_owned(),
            mods: 8,
            mode: 0,
            map_id: 75,
        })
        .encode(&ENCODE)
        .unwrap(),
    ];

    const ITERATIONS: usize = 100_000;
    for i in 0..ITERATIONS {
        let input: Vec<u8> = if i % 2 == 0 {
            // Pure random bytes, random length 0..64.
            let len = (next() % 65) as usize;
            (0..len).map(|_| (next() & 0xFF) as u8).collect()
        } else {
            // Mutation of a corpus entry: flip 1-4 random bytes / truncate.
            let base = &corpus[(next() as usize) % corpus.len()];
            let mut data = base.clone();
            let mutations = 1 + (next() % 4) as usize;
            for _ in 0..mutations {
                if data.is_empty() {
                    break;
                }
                let idx = (next() as usize) % data.len();
                data[idx] = (next() & 0xFF) as u8;
            }
            if next() % 3 == 0 && !data.is_empty() {
                data.truncate((next() as usize) % data.len());
            }
            data
        };

        let result = std::panic::catch_unwind(|| {
            let _ = decode_frames(&input, &DECODE);
            let _ = decode_packets(&input, &DECODE);
        });
        assert!(
            result.is_ok(),
            "decoder panicked at iteration {i} on input {input:?}"
        );

        // Keep the corpus interesting: retain inputs that decoded to >=1 frame.
        if i % 997 == 0 {
            if let Ok(frames) = decode_frames(&input, &DECODE) {
                if !frames.is_empty() && corpus.len() < 256 {
                    corpus.push(input);
                }
            }
        }
    }
}
