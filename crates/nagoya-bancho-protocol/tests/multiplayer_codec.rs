//! Codec tests for the multiplayer match structure and score frame
//! (v0.6.0). Layouts community-verified against bancho.py @ `f10c03a3`
//! `app/packets.py` (`write_match`/`read_match`, `SCOREFRAME_FMT`).
//!
//! Golden fixtures are independently derived from the documented byte
//! layout (docs/protocol/multiplayer.md), not captured from the encoder
//! under test (tests/README.md policy).

use nagoya_bancho_protocol::packets::{
    decode_server_packet, match_team_types, match_teams, match_win_conditions, slot_status,
    ClientPacket, ScoreFrame, ServerPacket, WireMatch, WireSlot, MATCH_SLOTS,
};
use nagoya_bancho_protocol::{decode_frames, DecodeLimits, EncodeLimits};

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

fn osu_string(s: &str) -> Vec<u8> {
    if s.is_empty() {
        return vec![0x00];
    }
    let mut out = vec![0x0B, s.len() as u8];
    out.extend_from_slice(s.as_bytes());
    out
}

/// A two-player match: host (user 10) not-ready in slot 0, user 11
/// ready in slot 1, remaining slots open; no password; no freemods.
fn sample_match() -> WireMatch {
    let mut slots = [WireSlot::EMPTY; MATCH_SLOTS];
    slots[0] = WireSlot {
        status: slot_status::NOT_READY,
        team: match_teams::NEUTRAL,
        player_id: 10,
        mods: 0,
    };
    slots[1] = WireSlot {
        status: slot_status::READY,
        team: match_teams::BLUE,
        player_id: 11,
        mods: 0,
    };
    WireMatch {
        match_id: 1,
        in_progress: false,
        mods: 0,
        name: "test".to_owned(),
        password: None,
        hide_password: false,
        map_name: String::new(),
        map_id: -1,
        map_md5: String::new(),
        slots,
        host_user_id: 10,
        mode: 0,
        win_condition: match_win_conditions::SCORE,
        team_type: match_team_types::HEAD_TO_HEAD,
        freemods: false,
        seed: 0,
    }
}

/// Independently derived expected payload bytes for [`sample_match`].
fn sample_match_expected_payload() -> Vec<u8> {
    let mut expected = Vec::new();
    expected.extend_from_slice(&1u16.to_le_bytes()); // match id
    expected.push(0); // in_progress
    expected.push(0); // match type constant
    expected.extend_from_slice(&0u32.to_le_bytes()); // mods
    expected.extend_from_slice(&osu_string("test")); // name
    expected.push(0x00); // no password
    expected.extend_from_slice(&osu_string("")); // map_name
    expected.extend_from_slice(&(-1i32).to_le_bytes()); // map_id
    expected.extend_from_slice(&osu_string("")); // map_md5
                                                 // 16 slot statuses.
    expected.push(slot_status::NOT_READY);
    expected.push(slot_status::READY);
    expected.extend(std::iter::repeat_n(slot_status::OPEN, MATCH_SLOTS - 2));
    // 16 slot teams.
    expected.push(match_teams::NEUTRAL);
    expected.push(match_teams::BLUE);
    expected.extend(std::iter::repeat_n(match_teams::NEUTRAL, MATCH_SLOTS - 2));
    // Player IDs for has-player slots only, ascending.
    expected.extend_from_slice(&10i32.to_le_bytes());
    expected.extend_from_slice(&11i32.to_le_bytes());
    expected.extend_from_slice(&10i32.to_le_bytes()); // host
    expected.push(0); // mode
    expected.push(match_win_conditions::SCORE); // win condition
    expected.push(match_team_types::HEAD_TO_HEAD); // team type
    expected.push(0); // freemods
    expected.extend_from_slice(&0u32.to_le_bytes()); // seed
    expected
}

#[test]
fn match_structure_matches_independently_derived_golden_bytes() {
    let m = sample_match();
    let mut w = nagoya_bancho_protocol::Writer::new(ENCODE);
    m.encode(&mut w).unwrap();
    assert_eq!(w.into_inner(), sample_match_expected_payload());
}

#[test]
fn match_structure_round_trips() {
    let m = sample_match();
    let mut w = nagoya_bancho_protocol::Writer::new(ENCODE);
    m.encode(&mut w).unwrap();
    let bytes = w.into_inner();
    let mut r = nagoya_bancho_protocol::Reader::new(&bytes, &DECODE);
    let decoded = WireMatch::decode(&mut r).unwrap();
    r.finish().unwrap();
    assert_eq!(decoded, m);
}

#[test]
fn hidden_password_marker_encodes_as_0b_00() {
    let mut m = sample_match();
    m.password = Some("secret".to_owned());
    m.hide_password = true;
    let mut w = nagoya_bancho_protocol::Writer::new(ENCODE);
    m.encode(&mut w).unwrap();
    let bytes = w.into_inner();
    // Locate the password field: after id(2) + in_progress(1) +
    // type(1) + mods(4) + name string.
    let name_len = 1 + 1 + "test".len();
    let password_offset = 2 + 1 + 1 + 4 + name_len;
    assert_eq!(&bytes[password_offset..password_offset + 2], &[0x0B, 0x00]);

    // With hide_password false the password text is written.
    let mut m2 = sample_match();
    m2.password = Some("secret".to_owned());
    let mut w2 = nagoya_bancho_protocol::Writer::new(ENCODE);
    m2.encode(&mut w2).unwrap();
    let bytes2 = w2.into_inner();
    assert_eq!(
        &bytes2[password_offset..password_offset + 2 + "secret".len()],
        &osu_string("secret")[..]
    );
}

#[test]
fn freemods_writes_sixteen_slot_mod_values() {
    let mut m = sample_match();
    m.freemods = true;
    m.slots[0].mods = 8;
    m.slots[1].mods = 64;
    let mut w = nagoya_bancho_protocol::Writer::new(ENCODE);
    m.encode(&mut w).unwrap();
    let bytes = w.into_inner();
    // Trailing layout: ... freemods byte, 16 × u32 mods, seed u32.
    let tail = &bytes[bytes.len() - 1 - 4 - 16 * 4..];
    assert_eq!(tail[0], 1); // freemods
    assert_eq!(
        u32::from_le_bytes(tail[1..5].try_into().unwrap()),
        8,
        "slot 0 mods"
    );
    assert_eq!(
        u32::from_le_bytes(tail[5..9].try_into().unwrap()),
        64,
        "slot 1 mods"
    );
    // Round-trip preserves freemods slot mods.
    let mut r = nagoya_bancho_protocol::Reader::new(&bytes, &DECODE);
    let decoded = WireMatch::decode(&mut r).unwrap();
    r.finish().unwrap();
    assert!(decoded.freemods);
    assert_eq!(decoded.slots[0].mods, 8);
    assert_eq!(decoded.slots[1].mods, 64);
}

#[test]
fn truncated_match_structure_is_rejected() {
    let m = sample_match();
    let mut w = nagoya_bancho_protocol::Writer::new(ENCODE);
    m.encode(&mut w).unwrap();
    let bytes = w.into_inner();
    for cut in [0, 5, 20, bytes.len() - 1] {
        let mut r = nagoya_bancho_protocol::Reader::new(&bytes[..cut], &DECODE);
        assert!(WireMatch::decode(&mut r).is_err(), "cut at {cut} must fail");
    }
}

#[test]
fn score_frame_matches_golden_29_byte_layout() {
    let frame = ScoreFrame {
        time: 1000,
        slot_id: 3,
        num300: 100,
        num100: 5,
        num50: 2,
        num_geki: 10,
        num_katu: 4,
        num_miss: 1,
        total_score: 123_456,
        max_combo: 80,
        current_combo: 79,
        perfect: false,
        current_hp: 95,
        tag_byte: 0,
        score_v2: false,
        combo_portion: None,
        bonus_portion: None,
    };
    let mut w = nagoya_bancho_protocol::Writer::new(ENCODE);
    frame.encode(&mut w).unwrap();
    let bytes = w.into_inner();
    assert_eq!(bytes.len(), 29, "base scoreframe is 29 bytes");

    // Independently derived expectation per SCOREFRAME_FMT
    // "<iBHHHHHHiHH?BB?".
    let mut expected = Vec::new();
    expected.extend_from_slice(&1000i32.to_le_bytes());
    expected.push(3u8);
    expected.extend_from_slice(&100u16.to_le_bytes());
    expected.extend_from_slice(&5u16.to_le_bytes());
    expected.extend_from_slice(&2u16.to_le_bytes());
    expected.extend_from_slice(&10u16.to_le_bytes());
    expected.extend_from_slice(&4u16.to_le_bytes());
    expected.extend_from_slice(&1u16.to_le_bytes());
    expected.extend_from_slice(&123_456i32.to_le_bytes());
    expected.extend_from_slice(&80u16.to_le_bytes());
    expected.extend_from_slice(&79u16.to_le_bytes());
    expected.push(0u8); // perfect
    expected.push(95u8); // hp
    expected.push(0u8); // tag
    expected.push(0u8); // score_v2
    assert_eq!(bytes, expected);

    // Round-trip.
    let mut r = nagoya_bancho_protocol::Reader::new(&bytes, &DECODE);
    let decoded = ScoreFrame::decode(&mut r).unwrap();
    r.finish().unwrap();
    assert_eq!(decoded, frame);
}

#[test]
fn score_frame_v2_reads_and_writes_portions() {
    let frame = ScoreFrame {
        score_v2: true,
        combo_portion: Some(0.5),
        bonus_portion: Some(0.25),
        ..ScoreFrame {
            time: 0,
            slot_id: 0,
            num300: 0,
            num100: 0,
            num50: 0,
            num_geki: 0,
            num_katu: 0,
            num_miss: 0,
            total_score: 0,
            max_combo: 0,
            current_combo: 0,
            perfect: false,
            current_hp: 0,
            tag_byte: 0,
            score_v2: false,
            combo_portion: None,
            bonus_portion: None,
        }
    };
    let mut w = nagoya_bancho_protocol::Writer::new(ENCODE);
    frame.encode(&mut w).unwrap();
    let bytes = w.into_inner();
    assert_eq!(bytes.len(), 29 + 16);
    let mut r = nagoya_bancho_protocol::Reader::new(&bytes, &DECODE);
    let decoded = ScoreFrame::decode(&mut r).unwrap();
    r.finish().unwrap();
    assert_eq!(decoded.combo_portion, Some(0.5));
    assert_eq!(decoded.bonus_portion, Some(0.25));
}

#[test]
fn multiplayer_client_packets_round_trip() {
    // JoinMatch: i32 id + password string.
    let packet = ClientPacket::JoinMatch {
        match_id: 42,
        password: "pw".to_owned(),
    };
    let bytes = packet.encode(&ENCODE).unwrap();
    let frames = decode_frames(&bytes, &DECODE).unwrap();
    assert_eq!(frames.len(), 1);
    let decoded = ClientPacket::decode(&frames[0], &DECODE).unwrap();
    assert_eq!(
        decoded,
        ClientPacket::JoinMatch {
            match_id: 42,
            password: "pw".to_owned()
        }
    );

    // CreateMatch carries a full match structure.
    let packet = ClientPacket::CreateMatch(sample_match());
    let bytes = packet.encode(&ENCODE).unwrap();
    let frames = decode_frames(&bytes, &DECODE).unwrap();
    let decoded = ClientPacket::decode(&frames[0], &DECODE).unwrap();
    assert_eq!(decoded, ClientPacket::CreateMatch(sample_match()));

    // Empty-payload packets.
    for packet in [
        ClientPacket::JoinLobby,
        ClientPacket::PartLobby,
        ClientPacket::PartMatch,
        ClientPacket::MatchReady,
        ClientPacket::MatchStart,
        ClientPacket::MatchComplete,
        ClientPacket::MatchLoadComplete,
        ClientPacket::MatchNoBeatmap,
        ClientPacket::MatchNotReady,
        ClientPacket::MatchFailed,
        ClientPacket::MatchHasBeatmap,
        ClientPacket::MatchSkipRequest,
        ClientPacket::MatchChangeTeam,
    ] {
        let bytes = packet.encode(&ENCODE).unwrap();
        let frames = decode_frames(&bytes, &DECODE).unwrap();
        let decoded = ClientPacket::decode(&frames[0], &DECODE).unwrap();
        assert_eq!(decoded, packet);
        assert_eq!(decoded.id(), packet.id());
    }

    // i32-payload packets.
    for packet in [
        ClientPacket::MatchChangeSlot(3),
        ClientPacket::MatchLock(5),
        ClientPacket::MatchTransferHost(2),
        ClientPacket::MatchInvite(77),
        ClientPacket::MatchChangeMods(8),
    ] {
        let bytes = packet.encode(&ENCODE).unwrap();
        let frames = decode_frames(&bytes, &DECODE).unwrap();
        let decoded = ClientPacket::decode(&frames[0], &DECODE).unwrap();
        assert_eq!(decoded, packet);
    }

    // Score update.
    let frame = ScoreFrame {
        time: 1,
        slot_id: 0,
        num300: 1,
        num100: 0,
        num50: 0,
        num_geki: 0,
        num_katu: 0,
        num_miss: 0,
        total_score: 300,
        max_combo: 1,
        current_combo: 1,
        perfect: true,
        current_hp: 100,
        tag_byte: 0,
        score_v2: false,
        combo_portion: None,
        bonus_portion: None,
    };
    let packet = ClientPacket::MatchScoreUpdate(frame);
    let bytes = packet.encode(&ENCODE).unwrap();
    let frames = decode_frames(&bytes, &DECODE).unwrap();
    let decoded = ClientPacket::decode(&frames[0], &DECODE).unwrap();
    assert_eq!(decoded, packet);
}

#[test]
fn multiplayer_server_packets_round_trip() {
    let packets = vec![
        ServerPacket::UpdateMatch(sample_match()),
        ServerPacket::NewMatch(sample_match()),
        ServerPacket::DisposeMatch(42),
        ServerPacket::MatchJoinSuccess(sample_match()),
        ServerPacket::MatchJoinFail,
        ServerPacket::AllPlayersLoaded,
        ServerPacket::MatchStart(sample_match()),
        ServerPacket::MatchTransferHost,
        ServerPacket::MatchAllPlayersLoaded,
        ServerPacket::MatchPlayerFailed(3),
        ServerPacket::MatchComplete,
        ServerPacket::MatchSkip,
        ServerPacket::MatchPlayerSkipped(11),
        ServerPacket::MatchChangePassword("newpw".to_owned()),
        ServerPacket::MatchAbort,
    ];
    for packet in packets {
        let bytes = packet.encode(&ENCODE).unwrap();
        let frames = decode_frames(&bytes, &DECODE).unwrap();
        assert_eq!(frames.len(), 1);
        let decoded = decode_server_packet(&frames[0], &DECODE).unwrap();
        assert_eq!(decoded, packet, "packet {:?} must round-trip", packet.id());
    }
}
