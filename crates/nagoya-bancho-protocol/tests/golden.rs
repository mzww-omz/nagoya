//! Byte-exact golden fixtures.
//!
//! Every expected byte sequence in this file was derived **by hand** from
//! the documented wire format (see `docs/protocol/bancho.md` and
//! `docs/protocol/packet-registry.md`, evidence: bancho.py @ `f10c03a3`),
//! not by running the encoder. They contain no real credentials or game
//! resources.

use nagoya_bancho_protocol::packets::{
    decode_packets, decode_server_packet, ChangeAction, ChannelInfo, ClientPacket,
    LoginFailureReason, LoginReply, Message, ServerPacket, UserPresence, UserStats,
};
use nagoya_bancho_protocol::{
    decode_frames, encode_frame, ClientPacketId, DecodeLimits, EncodeLimits, RawPacket,
    ServerPacketId,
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

/// Hand-computed frame: id=5 (login reply), payload = i32 1000 LE.
/// header: 05 00 | 00 | 04 00 00 00 ; payload: E8 03 00 00
const GOLDEN_LOGIN_REPLY_1000: &[u8] = &[
    0x05, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0xE8, 0x03, 0x00, 0x00,
];

/// Hand-computed frame: id=5, payload = i32 -1 LE (0xFFFFFFFF).
const GOLDEN_LOGIN_REPLY_FAIL: &[u8] = &[
    0x05, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF,
];

/// Hand-computed frame: id=8 (pong), empty payload.
const GOLDEN_PONG: &[u8] = &[0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00];

/// Hand-computed frame: id=24 (notification), payload = osu! string "hi".
/// string "hi": 0B 02 68 69 → payload len 4.
const GOLDEN_NOTIFICATION_HI: &[u8] = &[
    0x18, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x0B, 0x02, 0x68, 0x69,
];

/// Hand-computed frame: id=75 (protocol version), payload = i32 19 LE.
const GOLDEN_PROTOCOL_VERSION_19: &[u8] = &[
    0x4B, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x13, 0x00, 0x00, 0x00,
];

/// Hand-computed client frame: id=4 (ping), empty payload.
const GOLDEN_CLIENT_PING: &[u8] = &[0x04, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00];

/// Hand-computed client frame: id=0 (change action) with:
/// action=2, info_text="", map_md5="", mods=8 (u32), mode=0, map_id=-1.
/// payload: 02 | 00 | 00 | 08 00 00 00 | 00 | FF FF FF FF  → 12 bytes.
const GOLDEN_CLIENT_CHANGE_ACTION: &[u8] = &[
    0x00, 0x00, 0x00, 0x0C, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x08, 0x00, 0x00, 0x00, 0x00, 0xFF,
    0xFF, 0xFF, 0xFF,
];

/// Hand-computed client frame: id=63 (channel join), payload = string "#osu".
/// string "#osu": 0B 04 23 6F 73 75 → payload len 6.
const GOLDEN_CLIENT_CHANNEL_JOIN: &[u8] = &[
    0x3F, 0x00, 0x00, 0x06, 0x00, 0x00, 0x00, 0x0B, 0x04, 0x23, 0x6F, 0x73, 0x75,
];

/// Hand-computed server frame: id=72 (friends list) with ids [1, 2, 3]:
/// payload: u16 count 03 00, then 3 × i32 LE → 2 + 12 = 14 bytes.
const GOLDEN_FRIENDS_LIST: &[u8] = &[
    0x48, 0x00, 0x00, 0x0E, 0x00, 0x00, 0x00, 0x03, 0x00, 0x01, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00,
    0x00, 0x03, 0x00, 0x00, 0x00,
];

#[test]
fn golden_login_reply_success() {
    let packet = ServerPacket::LoginReply(LoginReply::Success(1000));
    assert_eq!(packet.encode(&ENCODE).unwrap(), GOLDEN_LOGIN_REPLY_1000);

    let frames = decode_frames(GOLDEN_LOGIN_REPLY_1000, &DECODE).unwrap();
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].id, 5);
    let decoded = decode_server_packet(&frames[0], &DECODE).unwrap();
    assert_eq!(decoded, packet);
}

#[test]
fn golden_login_reply_failure() {
    let packet = ServerPacket::LoginReply(LoginReply::Failure(
        LoginFailureReason::AuthenticationFailed,
    ));
    assert_eq!(packet.encode(&ENCODE).unwrap(), GOLDEN_LOGIN_REPLY_FAIL);

    let frames = decode_frames(GOLDEN_LOGIN_REPLY_FAIL, &DECODE).unwrap();
    let decoded = decode_server_packet(&frames[0], &DECODE).unwrap();
    assert_eq!(decoded, packet);
}

#[test]
fn golden_pong() {
    let packet = ServerPacket::Pong;
    assert_eq!(packet.encode(&ENCODE).unwrap(), GOLDEN_PONG);
    let frames = decode_frames(GOLDEN_PONG, &DECODE).unwrap();
    assert_eq!(decode_server_packet(&frames[0], &DECODE).unwrap(), packet);
}

#[test]
fn golden_notification() {
    let packet = ServerPacket::Notification("hi".to_owned());
    assert_eq!(packet.encode(&ENCODE).unwrap(), GOLDEN_NOTIFICATION_HI);
    let frames = decode_frames(GOLDEN_NOTIFICATION_HI, &DECODE).unwrap();
    assert_eq!(decode_server_packet(&frames[0], &DECODE).unwrap(), packet);
}

#[test]
fn golden_protocol_version() {
    let packet = ServerPacket::ProtocolVersion(19);
    assert_eq!(packet.encode(&ENCODE).unwrap(), GOLDEN_PROTOCOL_VERSION_19);
    let frames = decode_frames(GOLDEN_PROTOCOL_VERSION_19, &DECODE).unwrap();
    assert_eq!(decode_server_packet(&frames[0], &DECODE).unwrap(), packet);
}

#[test]
fn golden_client_ping() {
    let packet = ClientPacket::Ping;
    assert_eq!(packet.encode(&ENCODE).unwrap(), GOLDEN_CLIENT_PING);
    let frames = decode_frames(GOLDEN_CLIENT_PING, &DECODE).unwrap();
    assert_eq!(ClientPacket::decode(&frames[0], &DECODE).unwrap(), packet);
}

#[test]
fn golden_client_change_action() {
    let packet = ClientPacket::ChangeAction(ChangeAction {
        action: 2,
        info_text: String::new(),
        map_md5: String::new(),
        mods: 8,
        mode: 0,
        map_id: -1,
    });
    assert_eq!(packet.encode(&ENCODE).unwrap(), GOLDEN_CLIENT_CHANGE_ACTION);
    let frames = decode_frames(GOLDEN_CLIENT_CHANGE_ACTION, &DECODE).unwrap();
    assert_eq!(ClientPacket::decode(&frames[0], &DECODE).unwrap(), packet);
}

#[test]
fn golden_client_channel_join() {
    let packet = ClientPacket::ChannelJoin("#osu".to_owned());
    assert_eq!(packet.encode(&ENCODE).unwrap(), GOLDEN_CLIENT_CHANNEL_JOIN);
    let frames = decode_frames(GOLDEN_CLIENT_CHANNEL_JOIN, &DECODE).unwrap();
    assert_eq!(ClientPacket::decode(&frames[0], &DECODE).unwrap(), packet);
}

#[test]
fn golden_friends_list() {
    let packet = ServerPacket::FriendsList(vec![1, 2, 3]);
    assert_eq!(packet.encode(&ENCODE).unwrap(), GOLDEN_FRIENDS_LIST);
    let frames = decode_frames(GOLDEN_FRIENDS_LIST, &DECODE).unwrap();
    assert_eq!(decode_server_packet(&frames[0], &DECODE).unwrap(), packet);
}

#[test]
fn golden_multi_packet_buffer() {
    // A single HTTP body carrying protocol version + login reply + pong,
    // concatenated exactly as a login response starts (docs/protocol/login.md).
    let mut body = Vec::new();
    body.extend_from_slice(GOLDEN_PROTOCOL_VERSION_19);
    body.extend_from_slice(GOLDEN_LOGIN_REPLY_1000);
    body.extend_from_slice(GOLDEN_PONG);

    let packets = decode_packets(&body, &DECODE).unwrap();
    assert_eq!(
        packets,
        vec![
            ServerPacket::ProtocolVersion(19),
            ServerPacket::LoginReply(LoginReply::Success(1000)),
            ServerPacket::Pong,
        ]
    );
}

#[test]
fn golden_message_structure() {
    // message: string sender, string text, string recipient, i32 sender_id.
    // sender "a": 0B 01 61 ; text "b": 0B 01 62 ; recipient "c": 0B 01 63 ;
    // sender_id 7: 07 00 00 00 → payload 3+3+3+4 = 13 bytes; id=7.
    let golden: &[u8] = &[
        0x07, 0x00, 0x00, 0x0D, 0x00, 0x00, 0x00, 0x0B, 0x01, 0x61, 0x0B, 0x01, 0x62, 0x0B, 0x01,
        0x63, 0x07, 0x00, 0x00, 0x00,
    ];
    let packet = ServerPacket::SendMessage(Message {
        sender: "a".to_owned(),
        text: "b".to_owned(),
        recipient: "c".to_owned(),
        sender_id: 7,
    });
    assert_eq!(packet.encode(&ENCODE).unwrap(), golden);
    let frames = decode_frames(golden, &DECODE).unwrap();
    assert_eq!(decode_server_packet(&frames[0], &DECODE).unwrap(), packet);
}

#[test]
fn golden_channel_info_structure() {
    // channel: string name, string topic, u16 player count.
    // name "#osu": 0B 04 23 6F 73 75 (6) ; topic "": 00 (1) ; count 5: 05 00 (2)
    // → payload 9 bytes; id=65 (0x41).
    let golden: &[u8] = &[
        0x41, 0x00, 0x00, 0x09, 0x00, 0x00, 0x00, 0x0B, 0x04, 0x23, 0x6F, 0x73, 0x75, 0x00, 0x05,
        0x00,
    ];
    let packet = ServerPacket::ChannelInfo(ChannelInfo {
        name: "#osu".to_owned(),
        topic: String::new(),
        player_count: 5,
    });
    assert_eq!(packet.encode(&ENCODE).unwrap(), golden);
    let frames = decode_frames(golden, &DECODE).unwrap();
    assert_eq!(decode_server_packet(&frames[0], &DECODE).unwrap(), packet);
}

#[test]
fn golden_user_presence_packing() {
    // presence: i32 id, string name, u8 utc+24, u8 country,
    // u8 privileges|mode<<5, f32 lon, f32 lat, i32 rank.
    // id=1000 (E8 03 00 00), name "xy" (0B 02 78 79), utc_offset=+2 → 26 (1A),
    // country=77 (4D), privileges=1, mode=0 → 01, lon=1.0 (00 00 80 3F),
    // lat=-2.5 (00 00 20 C0), rank=42 (2A 00 00 00).
    // payload = 4 + 4 + 1 + 1 + 1 + 4 + 4 + 4 = 23 bytes; id=83 (0x53).
    let golden: &[u8] = &[
        0x53, 0x00, 0x00, 0x17, 0x00, 0x00, 0x00, 0xE8, 0x03, 0x00, 0x00, 0x0B, 0x02, 0x78, 0x79,
        0x1A, 0x4D, 0x01, 0x00, 0x00, 0x80, 0x3F, 0x00, 0x00, 0x20, 0xC0, 0x2A, 0x00, 0x00, 0x00,
    ];
    let packet = ServerPacket::UserPresence(UserPresence {
        user_id: 1000,
        username: "xy".to_owned(),
        utc_offset: 2,
        country_code: 77,
        privileges: 1,
        mode: 0,
        longitude: 1.0,
        latitude: -2.5,
        global_rank: 42,
    });
    assert_eq!(packet.encode(&ENCODE).unwrap(), golden);
    let frames = decode_frames(golden, &DECODE).unwrap();
    assert_eq!(decode_server_packet(&frames[0], &DECODE).unwrap(), packet);
}

#[test]
fn golden_user_stats_layout() {
    // stats: i32 id, u8 action, string info, string md5, i32 mods, u8 mode,
    // i32 map_id, i64 rscore, f32 acc, i32 plays, i64 tscore, i32 rank, u16 pp.
    // id=1000, action=2, info "", md5 "", mods=8, mode=0, map_id=-1,
    // rscore=123456789 (i64), acc=0.5 (00 00 00 3F), plays=7, tscore=987654321,
    // rank=42, pp=350 (5E 01).
    // payload = 4+1+1+1+4+1+4+8+4+4+8+4+2 = 46 bytes; id=11 (0x0B).
    let golden: &[u8] = &[
        0x0B, 0x00, 0x00, 0x2E, 0x00, 0x00, 0x00, // header: id 11, len 46
        0xE8, 0x03, 0x00, 0x00, // user_id 1000
        0x02, // action
        0x00, // info_text ""
        0x00, // map_md5 ""
        0x08, 0x00, 0x00, 0x00, // mods 8
        0x00, // mode
        0xFF, 0xFF, 0xFF, 0xFF, // map_id -1
        0x15, 0xCD, 0x5B, 0x07, 0x00, 0x00, 0x00, 0x00, // ranked_score 123456789
        0x00, 0x00, 0x00, 0x3F, // accuracy 0.5f32
        0x07, 0x00, 0x00, 0x00, // play_count 7
        0xB1, 0x68, 0xDE, 0x3A, 0x00, 0x00, 0x00, 0x00, // total_score 987654321
        0x2A, 0x00, 0x00, 0x00, // global_rank 42
        0x5E, 0x01, // pp 350
    ];
    let packet = ServerPacket::UserStats(UserStats {
        user_id: 1000,
        action: 2,
        info_text: String::new(),
        map_md5: String::new(),
        mods: 8,
        mode: 0,
        map_id: -1,
        ranked_score: 123_456_789,
        accuracy: 0.5,
        play_count: 7,
        total_score: 987_654_321,
        global_rank: 42,
        pp: 350,
    });
    assert_eq!(packet.encode(&ENCODE).unwrap(), golden);
    let frames = decode_frames(golden, &DECODE).unwrap();
    assert_eq!(decode_server_packet(&frames[0], &DECODE).unwrap(), packet);
}

#[test]
fn golden_uleb128_multibyte_string() {
    // A 200-byte string needs a 2-byte ULEB128 length: 200 = 0xC8 →
    // low 7 bits 0x48 with continuation → C8 01.
    let s = "a".repeat(200);
    let packet = ServerPacket::Notification(s.clone());
    let encoded = packet.encode(&ENCODE).unwrap();
    // header (7) + 0x0B + 2 ULEB128 bytes + 200 bytes = 210 total.
    assert_eq!(encoded.len(), 7 + 1 + 2 + 200);
    assert_eq!(&encoded[7..10], &[0x0B, 0xC8, 0x01]);
    let frames = decode_frames(&encoded, &DECODE).unwrap();
    assert_eq!(
        decode_server_packet(&frames[0], &DECODE).unwrap(),
        ServerPacket::Notification(s)
    );
}

#[test]
fn packet_id_round_trip() {
    // Every registered ID maps back to itself.
    for id in 0..=109u16 {
        if let Some(c) = ClientPacketId::from_u16(id) {
            assert_eq!(c.as_u16(), id);
        }
        if let Some(s) = ServerPacketId::from_u16(id) {
            assert_eq!(s.as_u16(), id);
        }
    }
    assert_eq!(ClientPacketId::from_u16(6), None);
    assert_eq!(ServerPacketId::from_u16(6), None);
    assert_eq!(ClientPacketId::from_u16(0xFFFF), None);
}

#[test]
fn unknown_and_unsupported_packets_are_explicit() {
    // Unknown ID (6 is unmapped in both directions).
    let raw = RawPacket {
        id: 6,
        payload: vec![1, 2, 3],
    };
    match ClientPacket::decode(&raw, &DECODE).unwrap() {
        ClientPacket::Unknown(id, payload) => {
            assert_eq!(id, 6);
            assert_eq!(payload, vec![1, 2, 3]);
        }
        other => panic!("expected Unknown, got {other:?}"),
    }

    // Known but unimplemented: client packet 16 (start spectating).
    let raw = RawPacket {
        id: ClientPacketId::StartSpectating.as_u16(),
        payload: vec![0xE8, 0x03, 0x00, 0x00],
    };
    match ClientPacket::decode(&raw, &DECODE).unwrap() {
        ClientPacket::Unsupported(id, payload) => {
            assert_eq!(id, ClientPacketId::StartSpectating);
            assert_eq!(payload, vec![0xE8, 0x03, 0x00, 0x00]);
        }
        other => panic!("expected Unsupported, got {other:?}"),
    }

    // Round-trip preservation of raw payloads.
    let raw = RawPacket {
        id: 6,
        payload: vec![9, 9, 9],
    };
    let packet = ClientPacket::decode(&raw, &DECODE).unwrap();
    let re_encoded = packet.encode(&ENCODE).unwrap();
    let expected = encode_frame(6, &[9, 9, 9], &ENCODE).unwrap();
    assert_eq!(re_encoded, expected);
}

/// Hand-computed frame: id=100 (user DM blocked), message-shaped payload
/// with empty sender/text, recipient "bob", sender_id 0
/// (bancho.py `user_dm_blocked`).
/// sender "": 00 ; text "": 00 ; recipient "bob": 0B 03 62 6F 62 ;
/// sender_id 0: 00 00 00 00 → payload 1+1+5+4 = 11 bytes.
const GOLDEN_USER_DM_BLOCKED_BOB: &[u8] = &[
    0x64, 0x00, 0x00, 0x0B, 0x00, 0x00, 0x00, 0x00, 0x00, 0x0B, 0x03, 0x62, 0x6F, 0x62, 0x00, 0x00,
    0x00, 0x00,
];

#[test]
fn golden_user_dm_blocked() {
    let packet = ServerPacket::UserDmBlocked("bob".to_owned());
    assert_eq!(packet.encode(&ENCODE).unwrap(), GOLDEN_USER_DM_BLOCKED_BOB);
    let frames = decode_frames(GOLDEN_USER_DM_BLOCKED_BOB, &DECODE).unwrap();
    assert_eq!(decode_server_packet(&frames[0], &DECODE).unwrap(), packet);
}

/// Hand-computed frame: id=101 (target is silenced), same message shape
/// as packet 100 (bancho.py `target_silenced`).
const GOLDEN_TARGET_IS_SILENCED_BOB: &[u8] = &[
    0x65, 0x00, 0x00, 0x0B, 0x00, 0x00, 0x00, 0x00, 0x00, 0x0B, 0x03, 0x62, 0x6F, 0x62, 0x00, 0x00,
    0x00, 0x00,
];

#[test]
fn golden_target_is_silenced() {
    let packet = ServerPacket::TargetIsSilenced("bob".to_owned());
    assert_eq!(
        packet.encode(&ENCODE).unwrap(),
        GOLDEN_TARGET_IS_SILENCED_BOB
    );
    let frames = decode_frames(GOLDEN_TARGET_IS_SILENCED_BOB, &DECODE).unwrap();
    assert_eq!(decode_server_packet(&frames[0], &DECODE).unwrap(), packet);
}
