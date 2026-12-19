//! Boundary-value, truncated-input and malformed-input tests.
//!
//! Guarantees under test (ADR-0002): no panics on untrusted input, bounded
//! allocation, explicit handling of truncation and unknown IDs.

use nagoya_bancho_protocol::packets::{
    decode_packets, decode_server_packet, ClientPacket, LoginReply, ServerPacket,
};
use nagoya_bancho_protocol::{
    decode_frames, DecodeError, DecodeLimits, EncodeLimits, FrameDecoder, Reader, Writer,
};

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

fn valid_buffer() -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(&ServerPacket::ProtocolVersion(19).encode(&ENCODE).unwrap());
    buf.extend_from_slice(
        &ServerPacket::LoginReply(LoginReply::Success(1000))
            .encode(&ENCODE)
            .unwrap(),
    );
    buf.extend_from_slice(&ServerPacket::Pong.encode(&ENCODE).unwrap());
    buf
}

#[test]
fn empty_buffer_decodes_to_no_packets() {
    assert_eq!(decode_frames(&[], &DECODE).unwrap(), vec![]);
}

#[test]
fn every_truncated_prefix_is_rejected_without_panic() {
    let buf = valid_buffer();
    for end in 0..buf.len() {
        let prefix = &buf[..end];
        // Must never panic; result may be Ok (complete packets only) or Err.
        let result = std::panic::catch_unwind(|| decode_frames(prefix, &DECODE));
        assert!(result.is_ok(), "panic on prefix of length {end}");
        if let Ok(packets) = result.unwrap() {
            // Any complete packets must be a prefix of the full decode.
            let full = decode_frames(&buf, &DECODE).unwrap();
            assert!(packets.len() <= full.len());
            assert_eq!(&packets, &full[..packets.len()]);
        }
    }
}

#[test]
fn truncated_header_is_an_error() {
    // 6 bytes: one short of a complete header.
    let buf = [0x05, 0x00, 0x00, 0x04, 0x00, 0x00];
    assert!(matches!(
        decode_frames(&buf, &DECODE),
        Err(DecodeError::TruncatedHeader { remaining: 6 })
    ));
}

#[test]
fn truncated_payload_is_an_error() {
    // Header announces 4 payload bytes; only 2 present.
    let buf = [0x05, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0xE8, 0x03];
    assert!(matches!(
        decode_frames(&buf, &DECODE),
        Err(DecodeError::TruncatedPayload {
            announced: 4,
            remaining: 2
        })
    ));
}

#[test]
fn oversized_packet_is_rejected_before_allocation() {
    let limits = DecodeLimits {
        max_packet_size: 8,
        ..DECODE
    };
    // Header announces 9 bytes > limit of 8.
    let buf = [0x05, 0x00, 0x00, 0x09, 0x00, 0x00, 0x00];
    assert!(matches!(
        decode_frames(&buf, &limits),
        Err(DecodeError::PacketTooLarge(9))
    ));
}

#[test]
fn too_many_packets_is_rejected() {
    let limits = DecodeLimits {
        max_packets_per_buffer: 2,
        ..DECODE
    };
    let buf = valid_buffer(); // contains 3 packets
    assert!(matches!(
        decode_frames(&buf, &limits),
        Err(DecodeError::TooManyPackets)
    ));
}

#[test]
fn invalid_string_marker_is_rejected() {
    // Notification payload starting with 0x0A instead of 0x00/0x0B.
    let buf = [0x18, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x0A];
    assert!(matches!(
        decode_packets(&buf, &DECODE),
        Err(DecodeError::InvalidStringMarker(0x0A))
    ));
}

#[test]
fn uleb128_too_long_is_rejected() {
    // String marker 0x0B followed by 5 continuation bytes (never terminates
    // within the 5-byte bound for u32).
    let payload = [0x0B, 0x80, 0x80, 0x80, 0x80, 0x80, 0x00];
    let mut frame = vec![0x18, 0x00, 0x00, (payload.len() as u8), 0x00, 0x00, 0x00];
    frame.extend_from_slice(&payload);
    assert!(matches!(
        decode_packets(&frame, &DECODE),
        Err(DecodeError::Uleb128TooLong { max_bytes: 5 })
    ));
}

#[test]
fn uleb128_overflow_is_rejected() {
    // 0xFF 0xFF 0xFF 0xFF 0x7F encodes a value > u32::MAX.
    let payload = [0x0B, 0xFF, 0xFF, 0xFF, 0xFF, 0x7F];
    let mut frame = vec![0x18, 0x00, 0x00, (payload.len() as u8), 0x00, 0x00, 0x00];
    frame.extend_from_slice(&payload);
    assert!(matches!(
        decode_packets(&frame, &DECODE),
        Err(DecodeError::Uleb128Overflow)
    ));
}

#[test]
fn string_longer_than_buffer_is_rejected() {
    // String announces 10 bytes; only 3 present.
    let payload = [0x0B, 0x0A, b'a', b'b', b'c'];
    let mut frame = vec![0x18, 0x00, 0x00, (payload.len() as u8), 0x00, 0x00, 0x00];
    frame.extend_from_slice(&payload);
    assert!(matches!(
        decode_packets(&frame, &DECODE),
        Err(DecodeError::StringTruncated {
            announced: 10,
            remaining: 3
        })
    ));
}

#[test]
fn string_exceeding_configured_limit_is_rejected() {
    let limits = DecodeLimits {
        max_string_size: 4,
        ..DECODE
    };
    // String of 5 bytes exceeds the limit of 4.
    let payload = [0x0B, 0x05, b'a', b'b', b'c', b'd', b'e'];
    let mut frame = vec![0x18, 0x00, 0x00, (payload.len() as u8), 0x00, 0x00, 0x00];
    frame.extend_from_slice(&payload);
    assert!(matches!(
        decode_packets(&frame, &limits),
        Err(DecodeError::StringTooLong(5))
    ));
}

#[test]
fn invalid_utf8_is_rejected() {
    // 0xFF is never valid UTF-8.
    let payload = [0x0B, 0x01, 0xFF];
    let mut frame = vec![0x18, 0x00, 0x00, (payload.len() as u8), 0x00, 0x00, 0x00];
    frame.extend_from_slice(&payload);
    assert!(matches!(
        decode_packets(&frame, &DECODE),
        Err(DecodeError::InvalidUtf8)
    ));
}

#[test]
fn list_exceeding_configured_limit_is_rejected() {
    let limits = DecodeLimits {
        max_list_len: 2,
        ..DECODE
    };
    // Friends list (id 72) with count 3 > limit 2.
    let payload = [0x03, 0x00, 1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0];
    let mut frame = vec![0x48, 0x00, 0x00, (payload.len() as u8), 0x00, 0x00, 0x00];
    frame.extend_from_slice(&payload);
    assert!(matches!(
        decode_packets(&frame, &limits),
        Err(DecodeError::ListTooLong(3))
    ));
}

#[test]
fn list_longer_than_buffer_is_rejected() {
    // Count 2 but only one i32 present.
    let payload = [0x02, 0x00, 1, 0, 0, 0];
    let mut frame = vec![0x48, 0x00, 0x00, (payload.len() as u8), 0x00, 0x00, 0x00];
    frame.extend_from_slice(&payload);
    assert!(matches!(
        decode_packets(&frame, &DECODE),
        Err(DecodeError::ListTruncated {
            announced: 8,
            remaining: 4
        })
    ));
}

#[test]
fn trailing_bytes_after_structure_are_rejected() {
    // Ping (client id 4) has an empty payload; add one extra byte.
    let buf = [0x04, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0xAA];
    let frames = decode_frames(&buf, &DECODE).unwrap();
    assert!(matches!(
        ClientPacket::decode(&frames[0], &DECODE),
        Err(DecodeError::TrailingBytes(1))
    ));
}

#[test]
fn truncated_structure_is_rejected() {
    // Login reply (server id 5) needs 4 payload bytes; give it 2.
    let buf = [0x05, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0xE8, 0x03];
    assert!(matches!(
        decode_packets(&buf, &DECODE),
        Err(DecodeError::Truncated {
            needed: 4,
            remaining: 2
        })
    ));
}

#[test]
fn boundary_values_round_trip() {
    // Integer extremes through the primitive writer/reader.
    let mut w = Writer::new(ENCODE);
    w.write_u8(u8::MAX).unwrap();
    w.write_i8(i8::MIN).unwrap();
    w.write_u16(u16::MAX).unwrap();
    w.write_i16(i16::MIN).unwrap();
    w.write_u32(u32::MAX).unwrap();
    w.write_i32(i32::MIN).unwrap();
    w.write_u64(u64::MAX).unwrap();
    w.write_i64(i64::MIN).unwrap();
    w.write_f32(f32::MIN).unwrap();
    w.write_f64(f64::MAX).unwrap();
    w.write_uleb128_u32(0).unwrap();
    w.write_uleb128_u32(u32::MAX).unwrap();
    w.write_string("").unwrap();
    w.write_string(&"x".repeat(300)).unwrap(); // multi-byte ULEB128 length
    w.write_i32_list_i16l(&[]).unwrap();
    w.write_i32_list_i16l(&[i32::MIN, 0, i32::MAX]).unwrap();

    let bytes = w.into_inner();
    let mut r = Reader::new(&bytes, &DECODE);
    assert_eq!(r.read_u8().unwrap(), u8::MAX);
    assert_eq!(r.read_i8().unwrap(), i8::MIN);
    assert_eq!(r.read_u16().unwrap(), u16::MAX);
    assert_eq!(r.read_i16().unwrap(), i16::MIN);
    assert_eq!(r.read_u32().unwrap(), u32::MAX);
    assert_eq!(r.read_i32().unwrap(), i32::MIN);
    assert_eq!(r.read_u64().unwrap(), u64::MAX);
    assert_eq!(r.read_i64().unwrap(), i64::MIN);
    assert_eq!(r.read_f32().unwrap(), f32::MIN);
    assert_eq!(r.read_f64().unwrap(), f64::MAX);
    assert_eq!(r.read_uleb128_u32().unwrap(), 0);
    assert_eq!(r.read_uleb128_u32().unwrap(), u32::MAX);
    assert_eq!(r.read_string().unwrap(), "");
    assert_eq!(r.read_string().unwrap(), "x".repeat(300));
    assert_eq!(r.read_i32_list_i16l().unwrap(), Vec::<i32>::new());
    assert_eq!(r.read_i32_list_i16l().unwrap(), vec![i32::MIN, 0, i32::MAX]);
    r.finish().unwrap();
}

#[test]
fn encode_limits_are_enforced() {
    let limits = EncodeLimits {
        max_string_size: 4,
        ..ENCODE
    };
    let mut w = Writer::new(limits);
    assert!(w.write_string("12345").is_err());
    assert!(w.write_string("1234").is_ok());

    let limits = EncodeLimits {
        max_list_len: 2,
        ..ENCODE
    };
    let mut w = Writer::new(limits);
    assert!(w.write_i32_list_i16l(&[1, 2, 3]).is_err());

    let limits = EncodeLimits {
        max_buffer_size: 4,
        ..ENCODE
    };
    let mut w = Writer::new(limits);
    assert!(w.write_u32(1).is_ok());
    assert!(w.write_u32(2).is_err());
}

#[test]
fn presence_packing_validation() {
    use nagoya_bancho_protocol::packets::UserPresence;

    let base = UserPresence {
        user_id: 1,
        username: "u".to_owned(),
        utc_offset: 0,
        country_code: 1,
        privileges: 1,
        mode: 0,
        longitude: 0.0,
        latitude: 0.0,
        global_rank: 1,
    };

    // utc_offset out of encodable range (utc + 24 must fit in a u8).
    let mut p = base.clone();
    p.utc_offset = -25;
    assert!(ServerPacket::UserPresence(p).encode(&ENCODE).is_err());

    // privileges exceeding 5 bits.
    let mut p = base.clone();
    p.privileges = 0x20;
    assert!(ServerPacket::UserPresence(p).encode(&ENCODE).is_err());

    // mode exceeding 3 bits.
    let mut p = base;
    p.mode = 8;
    assert!(ServerPacket::UserPresence(p).encode(&ENCODE).is_err());
}

#[test]
fn streaming_decoder_handles_fragmented_frames() {
    let buf = valid_buffer();
    let mut decoder = FrameDecoder::new(DECODE);

    // Feed one byte at a time; collect packets as they complete.
    let mut packets = Vec::new();
    for byte in &buf {
        decoder.push(&[*byte]).unwrap();
        while let Some(packet) = decoder.next_packet().unwrap() {
            packets.push(packet);
        }
    }
    assert_eq!(packets.len(), 3);
    assert_eq!(packets[0].id, 75);
    assert_eq!(packets[1].id, 5);
    assert_eq!(packets[2].id, 8);
}

#[test]
fn streaming_decoder_rejects_oversized_frame() {
    let limits = DecodeLimits {
        max_packet_size: 8,
        ..DECODE
    };
    let mut decoder = FrameDecoder::new(limits);
    // Header announcing 9 bytes (> limit) must error, not buffer forever.
    decoder
        .push(&[0x05, 0x00, 0x00, 0x09, 0x00, 0x00, 0x00])
        .unwrap();
    assert!(matches!(
        decoder.next_packet(),
        Err(DecodeError::PacketTooLarge(9))
    ));
}

#[test]
fn streaming_decoder_bounds_buffer_growth() {
    let limits = DecodeLimits {
        max_packet_size: 16,
        ..DECODE
    };
    let mut decoder = FrameDecoder::new(limits);
    // 7 (header) + 16 (max payload) = 23 bytes max buffered; 24 must fail.
    let too_much = vec![0u8; 24];
    assert!(decoder.push(&too_much).is_err());
}

#[test]
fn dm_blocked_packet_with_truncated_message_is_rejected() {
    // id=100 announcing a message payload, but the recipient string is
    // cut off mid-ULEB128.
    let buf = [
        0x64, 0x00, 0x00, 0x05, 0x00, 0x00, 0x00, 0x00, 0x00, 0x0B, 0x03, 0x62,
    ];
    let frames = decode_frames(&buf, &DECODE).unwrap();
    assert!(decode_server_packet(&frames[0], &DECODE).is_err());
}

#[test]
fn dm_blocked_packet_with_trailing_garbage_is_rejected() {
    // Valid message payload plus one extra byte: the decoder must not
    // silently accept trailing data.
    let mut buf = vec![0x64, 0x00, 0x00, 0x0C, 0x00, 0x00, 0x00];
    buf.extend_from_slice(&[
        0x00, 0x00, 0x0B, 0x03, 0x62, 0x6F, 0x62, 0x00, 0x00, 0x00, 0x00,
    ]);
    buf.push(0xFF);
    let frames = decode_frames(&buf, &DECODE).unwrap();
    assert!(decode_server_packet(&frames[0], &DECODE).is_err());
}

#[test]
fn target_silenced_packet_with_invalid_string_marker_is_rejected() {
    // id=101, payload starts with an invalid string marker 0x02.
    let buf = [
        0x65, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00,
    ];
    let frames = decode_frames(&buf, &DECODE).unwrap();
    assert!(decode_server_packet(&frames[0], &DECODE).is_err());
}
