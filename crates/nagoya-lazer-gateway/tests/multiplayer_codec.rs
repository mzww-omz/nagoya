//! Golden and round-trip tests for the lazer multiplayer MessagePack
//! codec (v0.7.0).
//!
//! The golden payloads are the independently generated research
//! fixtures (`docs/research/multiplayer/lazer/fixtures/`, produced by
//! `derive_fixtures.py` from the documented model shapes — not captured
//! from the encoder under test). Evidence level: synthetic fixtures
//! per ADR-0006; actual-client verification is tracked separately.

use nagoya_domain::{
    BeatmapId, PlaylistItem, RoomKind, RoomSettings, Ruleset, TeamMode, UserId,
};
use nagoya_lazer_gateway::signalr::multiplayer_codec as codec;
use nagoya_signalr::msgpack::{decode_exact, encode, DecodeLimits};
use nagoya_signalr::Value;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

fn decode_hex(s: &str) -> Value {
    decode_exact(&unhex(s), &DecodeLimits::default()).expect("fixture decodes")
}

fn uid(id: i32) -> UserId {
    UserId::new(id).unwrap()
}

/// The research fixture `multiplayer_room_settings` payload hex.
const FIXTURE_SETTINGS_HEX: &str =
    "98b44e61676f796120526573656172636820526f6f6dcd238ca00100ce23c34600c2c0";
/// The research fixture `multiplayer_room_user` payload hex.
const FIXTURE_USER_HEX: &str = "9965019200c090c0c0c0c200";
/// The research fixture `multiplayer_playlist_item` payload hex.
const FIXTURE_ITEM_HEX: &str = "9ccd238c65cd2329d920303132333435363738396162636465663031323334353637383961626364656600909192a2484490c200c0cb4011000000000000c2";

#[test]
fn fixture_settings_decodes_to_documented_shape() {
    let value = decode_hex(FIXTURE_SETTINGS_HEX);
    let array = value.as_array().unwrap();
    assert_eq!(array.len(), 8);
    assert_eq!(array[0].as_str(), Some("Nagoya Research Room"));
    assert_eq!(array[1].as_i64(), Some(9100)); // PlaylistItemId
    assert_eq!(array[2].as_str(), Some("")); // Password
    assert_eq!(array[3].as_i64(), Some(1)); // MatchType HeadToHead
    assert_eq!(array[4].as_i64(), Some(0)); // QueueMode HostOnly
    assert_eq!(array[5].as_i64(), Some(600_000_000)); // AutoStart 60 s
    assert_eq!(array[6], Value::Bool(false)); // AutoSkip
    assert!(array[7].is_nil()); // MaxParticipants
}

#[test]
fn fixture_user_decodes_to_documented_shape() {
    let value = decode_hex(FIXTURE_USER_HEX);
    let array = value.as_array().unwrap();
    assert_eq!(array.len(), 9);
    assert_eq!(array[0].as_i64(), Some(101)); // UserID
    assert_eq!(array[1].as_i64(), Some(1)); // State Ready
    let availability = array[2].as_array().unwrap();
    assert_eq!(availability[0].as_i64(), Some(0)); // DownloadState Unknown
    assert!(availability[1].is_nil());
    assert_eq!(array[3].as_array().unwrap().len(), 0); // Mods
    assert!(array[4].is_nil()); // MatchState
    assert!(array[5].is_nil()); // RulesetId
    assert!(array[6].is_nil()); // BeatmapId
    assert_eq!(array[7], Value::Bool(false)); // VotedToSkipIntro
    assert_eq!(array[8].as_i64(), Some(0)); // Role Player
}

#[test]
fn fixture_playlist_item_decodes_to_documented_shape() {
    let value = decode_hex(FIXTURE_ITEM_HEX);
    let array = value.as_array().unwrap();
    assert_eq!(array.len(), 12);
    assert_eq!(array[0].as_i64(), Some(9100)); // ID
    assert_eq!(array[1].as_i64(), Some(101)); // OwnerID
    assert_eq!(array[2].as_i64(), Some(9001)); // BeatmapID
    assert_eq!(
        array[3].as_str(),
        Some("0123456789abcdef0123456789abcdef")
    );
    assert_eq!(array[4].as_i64(), Some(0)); // RulesetID
    assert_eq!(array[5].as_array().unwrap().len(), 0); // RequiredMods
    let allowed = array[6].as_array().unwrap();
    assert_eq!(allowed.len(), 1);
    let hd = allowed[0].as_array().unwrap();
    assert_eq!(hd[0].as_str(), Some("HD"));
    assert_eq!(hd[1].as_array().unwrap().len(), 0); // Settings []
    assert_eq!(array[7], Value::Bool(false)); // Expired
    assert_eq!(array[8].as_i64(), Some(0)); // PlaylistOrder
    assert!(array[9].is_nil()); // PlayedAt
    assert_eq!(array[10], Value::F64(4.25)); // StarRating
    assert_eq!(array[11], Value::Bool(false)); // Freestyle
}

#[test]
fn encode_playlist_item_matches_fixture_bytes() {
    let item = PlaylistItem {
        id: 9100,
        owner_id: uid(101),
        beatmap_id: BeatmapId::new(9001).unwrap(),
        beatmap_checksum: "0123456789abcdef0123456789abcdef".to_owned(),
        ruleset: Ruleset::Osu,
        required_mods: Vec::new(),
        allowed_mods: vec!["HD".to_owned()],
        freestyle: false,
        expired: false,
        playlist_order: 0,
        played_at: None,
        star_rating: 4.25,
        max_attempts: None,
    };
    let encoded = encode(&codec::encode_playlist_item(&item), 4096).unwrap();
    assert_eq!(hex(&encoded), FIXTURE_ITEM_HEX);
}

#[test]
fn settings_round_trip_through_domain() {
    // Encode domain settings, decode them back through the client-side
    // input contract, and compare the mapped domain values.
    let mut settings = RoomSettings::new("Nagoya Research Room".to_owned());
    settings.kind = RoomKind::Realtime;
    settings.team_mode = TeamMode::HeadToHead;
    settings.queue_mode = nagoya_domain::QueueMode::HostOnly;
    settings.auto_start_duration_secs = 60;
    settings.auto_skip = false;
    let encoded = codec::encode_settings(&settings, Some(9100));
    let array = encoded.as_array().unwrap();
    assert_eq!(array[1].as_i64(), Some(9100));
    // Documented deviation: Nagoya rooms always have 16 slots, so the
    // nullable upstream MaxParticipants encodes as 16.
    assert_eq!(array[7].as_i64(), Some(16));

    let input = codec::SettingsInput::decode(&encoded).expect("decodes");
    assert_eq!(input.name, "Nagoya Research Room");
    assert_eq!(input.match_type, codec::MatchTypeWire::HeadToHead);
    assert_eq!(input.auto_start_duration_ticks, 600_000_000);
    let mapped = input.to_domain(&settings).expect("maps");
    assert_eq!(mapped.name, settings.name);
    assert_eq!(mapped.auto_start_duration_secs, 60);
    assert_eq!(mapped.kind, RoomKind::Realtime);
}

#[test]
fn settings_decode_rejects_unknown_enums_and_bad_ranges() {
    // Unknown MatchType value.
    let bad = Value::Array(vec![
        Value::Str("room".to_owned()),
        Value::Int(0),
        Value::Str(String::new()),
        Value::Int(99),
        Value::Int(0),
        Value::Int(0),
        Value::Bool(false),
        Value::Nil,
    ]);
    assert!(codec::SettingsInput::decode(&bad).is_err());
    // max_participants out of the researched 2..=16 range.
    let bad = Value::Array(vec![
        Value::Str("room".to_owned()),
        Value::Int(0),
        Value::Str(String::new()),
        Value::Int(1),
        Value::Int(0),
        Value::Int(0),
        Value::Bool(false),
        Value::Int(1),
    ]);
    assert!(codec::SettingsInput::decode(&bad).is_err());
    // Matchmaking rooms are rejected by the domain mapping.
    let matchmaking = Value::Array(vec![
        Value::Str("room".to_owned()),
        Value::Int(0),
        Value::Str(String::new()),
        Value::Int(3),
        Value::Int(0),
        Value::Int(0),
        Value::Bool(false),
        Value::Nil,
    ]);
    let input = codec::SettingsInput::decode(&matchmaking).unwrap();
    let base = RoomSettings::new("room".to_owned());
    assert!(input.to_domain(&base).is_err());
}

#[test]
fn match_request_union_decodes_all_supported_keys() {
    let decode = |key: i64, payload: Value| {
        codec::MatchRequestWire::decode(&Value::Array(vec![Value::Int(key), payload]))
    };
    assert_eq!(
        decode(0, Value::Array(vec![Value::Int(1)])).unwrap(),
        codec::MatchRequestWire::ChangeTeam(1)
    );
    assert_eq!(
        decode(1, Value::Array(vec![Value::Int(50_000_000)])).unwrap(),
        codec::MatchRequestWire::StartCountdown(50_000_000)
    );
    assert_eq!(
        decode(2, Value::Array(vec![Value::Int(7)])).unwrap(),
        codec::MatchRequestWire::StopCountdown(7)
    );
    assert_eq!(
        decode(5, Value::Array(vec![Value::Bool(true)])).unwrap(),
        codec::MatchRequestWire::SetLockState(true)
    );
    assert_eq!(
        decode(6, Value::Array(vec![Value::Nil])).unwrap(),
        codec::MatchRequestWire::Roll(None)
    );
    assert_eq!(
        decode(6, Value::Array(vec![Value::Int(6)])).unwrap(),
        codec::MatchRequestWire::Roll(Some(6))
    );
    assert_eq!(
        decode(7, Value::Array(vec![Value::Int(3)])).unwrap(),
        codec::MatchRequestWire::ChangeSlot(3)
    );
    // Recognized but unsupported unions.
    assert!(matches!(
        decode(3, Value::Array(vec![Value::Int(0)])).unwrap(),
        codec::MatchRequestWire::Unsupported(_)
    ));
    assert!(matches!(
        decode(4, Value::Array(vec![Value::Array(vec![])])).unwrap(),
        codec::MatchRequestWire::Unsupported(_)
    ));
    // Unknown union keys and out-of-range values fail closed.
    assert!(decode(99, Value::Array(vec![])).is_err());
    assert!(decode(6, Value::Array(vec![Value::Int(1)])).is_err());
    assert!(decode(7, Value::Array(vec![Value::Int(16)])).is_err());
    assert!(decode(1, Value::Array(vec![Value::Int(0)])).is_err());
}

#[test]
fn mod_decoding_fail_closed_on_settings() {
    // Empty settings forms are accepted.
    for settings in [
        Value::Nil,
        Value::Array(vec![]),
        Value::Map(vec![]),
    ] {
        let mods = Value::Array(vec![Value::Array(vec![
            Value::Str("HD".to_owned()),
            settings,
        ])]);
        assert_eq!(
            codec::decode_mod_acronyms(&mods).unwrap(),
            vec!["HD".to_owned()]
        );
    }
    // Non-empty settings are rejected (open research question upstream).
    let mods = Value::Array(vec![Value::Array(vec![
        Value::Str("HD".to_owned()),
        Value::Array(vec![Value::Str("x".to_owned())]),
    ])]);
    assert!(codec::decode_mod_acronyms(&mods).is_err());
    // Acronyms are normalized upper-case and deduplicated.
    let mods = Value::Array(vec![
        Value::Array(vec![Value::Str("hd".to_owned()), Value::Nil]),
        Value::Array(vec![Value::Str("HD".to_owned()), Value::Nil]),
        Value::Array(vec![Value::Str("dt".to_owned()), Value::Nil]),
    ]);
    assert_eq!(
        codec::decode_mod_acronyms(&mods).unwrap(),
        vec!["HD".to_owned(), "DT".to_owned()]
    );
}

#[test]
fn user_state_wire_values_match_the_research() {
    let cases = [
        (0, codec::UserStateWire::Idle),
        (1, codec::UserStateWire::Ready),
        (2, codec::UserStateWire::WaitingForLoad),
        (3, codec::UserStateWire::Loaded),
        (4, codec::UserStateWire::ReadyForGameplay),
        (5, codec::UserStateWire::Playing),
        (6, codec::UserStateWire::FinishedPlay),
        (7, codec::UserStateWire::Results),
        (8, codec::UserStateWire::Spectating),
    ];
    for (raw, wire) in cases {
        assert_eq!(codec::UserStateWire::from_i64(raw).unwrap(), wire);
        assert_eq!(wire.as_i64(), raw);
    }
    assert!(codec::UserStateWire::from_i64(9).is_err());
}

#[test]
fn match_event_encoding_uses_union_wrappers() {
    // CountdownStarted: [0, [[0, [id, ticks]]]] (nested unions).
    let event = codec::MatchEventWire::CountdownStarted(codec::encode_countdown(3, 50_000_000));
    let encoded = event.encode();
    let outer = encoded.as_array().unwrap();
    assert_eq!(outer[0].as_i64(), Some(0));
    let payload = outer[1].as_array().unwrap();
    let countdown = payload[0].as_array().unwrap();
    assert_eq!(countdown[0].as_i64(), Some(0)); // MatchStartCountdown key
    let fields = countdown[1].as_array().unwrap();
    assert_eq!(fields[0].as_i64(), Some(3));
    assert_eq!(fields[1].as_i64(), Some(50_000_000));

    // Roll: [4, [userId, max, result]].
    let event = codec::MatchEventWire::Roll {
        user_id: 101,
        max: 6,
        result: 4,
    };
    let outer = event.encode();
    let outer = outer.as_array().unwrap();
    assert_eq!(outer[0].as_i64(), Some(4));
    let payload = outer[1].as_array().unwrap();
    assert_eq!(payload[0].as_i64(), Some(101));
    assert_eq!(payload[1].as_i64(), Some(6));
    assert_eq!(payload[2].as_i64(), Some(4));
}

#[test]
fn standard_match_room_state_has_the_key_zero_gap() {
    // StandardMatchRoomState starts at key 1, so the positional array
    // is [nil, locked, slots] wrapped in union key 3.
    let mut settings = RoomSettings::new("room".to_owned());
    settings.team_mode = TeamMode::HeadToHead;
    let room = nagoya_domain::MultiplayerRoom::new(
        nagoya_domain::RoomId(1),
        uid(10),
        settings,
        nagoya_domain::Timestamp::from_unix(1000),
    );
    let state = codec::encode_match_room_state(&room);
    let outer = state.as_array().unwrap();
    assert_eq!(outer[0].as_i64(), Some(3)); // StandardMatchRoomState key
    let payload = outer[1].as_array().unwrap();
    assert!(payload[0].is_nil()); // key-0 gap
    assert_eq!(payload[1], Value::Bool(false)); // Locked
    let slots = payload[2].as_array().unwrap();
    assert_eq!(slots.len(), 16);
    assert_eq!(slots[0].as_i64(), Some(10)); // host in slot 0
    assert!(slots[1].is_nil());
}
