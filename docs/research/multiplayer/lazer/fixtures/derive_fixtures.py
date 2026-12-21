#!/usr/bin/env python3
"""Generate original synthetic fixtures for the Nagoya Lazer multiplayer
and spectator research specifications.

Provenance: every value in this file is independently invented for Nagoya
research. No upstream fixture, capture, asset or source file is copied or
redistributed. The wire shapes are derived from the pinned public protocol
models documented in ../messagepack-schema.md and ../rest-api.md.

Only the Python standard library is used. Run from this directory:

    python3 derive_fixtures.py

The script writes JSON fixture files next to itself and verifies that its
minimal MessagePack encoder/decoder round-trips every encoded payload.
"""

from __future__ import annotations

import json
import struct
from pathlib import Path

HERE = Path(__file__).resolve().parent


# ---------------------------------------------------------------------------
# Minimal MessagePack encoder/decoder (only the types used by the fixtures).
# This intentionally does not import a third-party MessagePack library so the
# fixtures are reproducible from the stdlib alone.
# ---------------------------------------------------------------------------


class F32:
    def __init__(self, value: float) -> None:
        self.value = float(value)


class Ext:
    def __init__(self, type_id: int, payload: bytes) -> None:
        self.type_id = type_id
        self.payload = payload


def pack_uint(value: int, width: int) -> bytes:
    return value.to_bytes(width, "big", signed=False)


def encode(value) -> bytes:
    if value is None:
        return b"\xc0"
    if value is True:
        return b"\xc3"
    if value is False:
        return b"\xc2"
    if isinstance(value, int):
        if 0 <= value <= 0x7F:
            return bytes([value])
        if -32 <= value < 0:
            return bytes([0xE0 | (value + 32)])
        if 0 <= value <= 0xFF:
            return b"\xcc" + pack_uint(value, 1)
        if 0 <= value <= 0xFFFF:
            return b"\xcd" + pack_uint(value, 2)
        if 0 <= value <= 0xFFFFFFFF:
            return b"\xce" + pack_uint(value, 4)
        if 0 <= value <= 0xFFFFFFFFFFFFFFFF:
            return b"\xcf" + pack_uint(value, 8)
        if -0x80 <= value < 0:
            return b"\xd0" + value.to_bytes(1, "big", signed=True)
        if -0x8000 <= value < 0:
            return b"\xd1" + value.to_bytes(2, "big", signed=True)
        if -0x80000000 <= value < 0:
            return b"\xd2" + value.to_bytes(4, "big", signed=True)
        if -0x8000000000000000 <= value < 0:
            return b"\xd3" + value.to_bytes(8, "big", signed=True)
        raise ValueError("integer out of 64-bit range")
    if isinstance(value, F32):
        return b"\xca" + struct.pack(">f", value.value)
    if isinstance(value, float):
        return b"\xcb" + struct.pack(">d", value)
    if isinstance(value, str):
        raw = value.encode("utf-8")
        n = len(raw)
        if n <= 31:
            return bytes([0xA0 | n]) + raw
        if n <= 0xFF:
            return b"\xd9" + bytes([n]) + raw
        if n <= 0xFFFF:
            return b"\xda" + pack_uint(n, 2) + raw
        return b"\xdb" + pack_uint(n, 4) + raw
    if isinstance(value, bytes):
        n = len(value)
        if n <= 0xFF:
            return b"\xc4" + bytes([n]) + value
        if n <= 0xFFFF:
            return b"\xc5" + pack_uint(n, 2) + value
        return b"\xc6" + pack_uint(n, 4) + value
    if isinstance(value, (list, tuple)):
        n = len(value)
        if n <= 15:
            out = bytes([0x90 | n])
        elif n <= 0xFFFF:
            out = b"\xdc" + pack_uint(n, 2)
        else:
            out = b"\xdd" + pack_uint(n, 4)
        return out + b"".join(encode(item) for item in value)
    if isinstance(value, dict):
        n = len(value)
        if n <= 15:
            out = bytes([0x80 | n])
        elif n <= 0xFFFF:
            out = b"\xde" + pack_uint(n, 2)
        else:
            out = b"\xdf" + pack_uint(n, 4)
        return out + b"".join(encode(k) + encode(v) for k, v in value.items())
    if isinstance(value, Ext):
        n = len(value.payload)
        if 1 <= n <= 0xFF:
            header = b"\xc7" + bytes([n])
        elif n <= 0xFFFF:
            header = b"\xc8" + pack_uint(n, 2)
        else:
            header = b"\xc9" + pack_uint(n, 4)
        return header + value.type_id.to_bytes(1, "big", signed=True) + value.payload
    raise TypeError(f"unsupported fixture type: {type(value)!r}")


def decode(data: bytes, pos: int = 0):
    b = data[pos]
    pos += 1
    if b <= 0x7F:
        return b, pos
    if b >= 0xE0:
        return b - 256, pos
    if 0x80 <= b <= 0x8F:
        return read_map(data, pos, b & 0x0F)
    if 0x90 <= b <= 0x9F:
        return read_array(data, pos, b & 0x0F)
    if 0xA0 <= b <= 0xBF:
        return read_str(data, pos, b & 0x1F)
    if b == 0xC0:
        return None, pos
    if b == 0xC2:
        return False, pos
    if b == 0xC3:
        return True, pos
    if b == 0xC4:
        n = data[pos]
        pos += 1
        return data[pos : pos + n], pos + n
    if b == 0xC5:
        n = int.from_bytes(data[pos : pos + 2], "big")
        pos += 2
        return data[pos : pos + n], pos + n
    if b == 0xC6:
        n = int.from_bytes(data[pos : pos + 4], "big")
        pos += 4
        return data[pos : pos + n], pos + n
    if b in (0xC7, 0xC8, 0xC9):
        width = {0xC7: 1, 0xC8: 2, 0xC9: 4}[b]
        n = int.from_bytes(data[pos : pos + width], "big")
        pos += width
        type_id = int.from_bytes(data[pos : pos + 1], "big", signed=True)
        pos += 1
        return Ext(type_id, data[pos : pos + n]), pos + n
    if b == 0xCA:
        return F32(struct.unpack(">f", data[pos : pos + 4])[0]), pos + 4
    if b == 0xCB:
        return struct.unpack(">d", data[pos : pos + 8])[0], pos + 8
    if b == 0xCC:
        return data[pos], pos + 1
    if b == 0xCD:
        return int.from_bytes(data[pos : pos + 2], "big"), pos + 2
    if b == 0xCE:
        return int.from_bytes(data[pos : pos + 4], "big"), pos + 4
    if b == 0xCF:
        return int.from_bytes(data[pos : pos + 8], "big"), pos + 8
    if b == 0xD0:
        return int.from_bytes(data[pos : pos + 1], "big", signed=True), pos + 1
    if b == 0xD1:
        return int.from_bytes(data[pos : pos + 2], "big", signed=True), pos + 2
    if b == 0xD2:
        return int.from_bytes(data[pos : pos + 4], "big", signed=True), pos + 4
    if b == 0xD3:
        return int.from_bytes(data[pos : pos + 8], "big", signed=True), pos + 8
    if b == 0xD9:
        n = data[pos]
        return read_str(data, pos + 1, n)
    if b == 0xDA:
        n = int.from_bytes(data[pos : pos + 2], "big")
        return read_str(data, pos + 2, n)
    if b == 0xDB:
        n = int.from_bytes(data[pos : pos + 4], "big")
        return read_str(data, pos + 4, n)
    if b == 0xDC:
        n = int.from_bytes(data[pos : pos + 2], "big")
        return read_array(data, pos + 2, n)
    if b == 0xDD:
        n = int.from_bytes(data[pos : pos + 4], "big")
        return read_array(data, pos + 4, n)
    if b == 0xDE:
        n = int.from_bytes(data[pos : pos + 2], "big")
        return read_map(data, pos + 2, n)
    if b == 0xDF:
        n = int.from_bytes(data[pos : pos + 4], "big")
        return read_map(data, pos + 4, n)
    raise ValueError(f"unsupported MessagePack byte {b:#04x}")


def read_str(data: bytes, pos: int, n: int):
    return data[pos : pos + n].decode("utf-8"), pos + n


def read_array(data: bytes, pos: int, n: int):
    out = []
    for _ in range(n):
        item, pos = decode(data, pos)
        out.append(item)
    return out, pos


def read_map(data: bytes, pos: int, n: int):
    out = {}
    for _ in range(n):
        key, pos = decode(data, pos)
        value, pos = decode(data, pos)
        out[key] = value
    return out, pos


def canonical(value):
    if isinstance(value, F32):
        return {"__f32__": value.value}
    if isinstance(value, Ext):
        return {"__ext__": {"type": value.type_id, "hex": value.payload.hex()}}
    if isinstance(value, list):
        return [canonical(v) for v in value]
    if isinstance(value, dict):
        return {str(k): canonical(v) for k, v in value.items()}
    return value


def varint(n: int) -> bytes:
    out = bytearray()
    while True:
        byte = n & 0x7F
        n >>= 7
        if n:
            out.append(byte | 0x80)
        else:
            out.append(byte)
            return bytes(out)


def frame(payload: bytes) -> bytes:
    return varint(len(payload)) + payload


def timestamp_ext(unix_seconds: int, nanos: int = 0) -> Ext:
    """MessagePack timestamp extension (type -1), matching the MessagePack
    specification. Uses timestamp-64 when possible, otherwise timestamp-96."""
    if nanos == 0 and 0 <= unix_seconds <= 0xFFFFFFFF:
        return Ext(-1, pack_uint(unix_seconds, 4))
    if 0 <= unix_seconds < (1 << 34) and 0 <= nanos <= 999_999_999:
        data64 = (nanos << 34) | unix_seconds
        return Ext(-1, pack_uint(data64, 8))
    payload = pack_uint(nanos, 4) + unix_seconds.to_bytes(8, "big", signed=True)
    return Ext(-1, payload)


def encode_roundtrip(value) -> bytes:
    raw = encode(value)
    decoded, end = decode(raw)
    assert end == len(raw), (end, len(raw))
    assert encode(decoded) == raw
    return raw


# ---------------------------------------------------------------------------
# REST JSON fixtures
# ---------------------------------------------------------------------------


def write_json(name: str, value) -> None:
    path = HERE / name
    path.write_text(json.dumps(value, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")


REST_ROOM_LIST_REALTIME = [
    {
        "id": 4242,
        "name": "Nagoya Research Room",
        "description": None,
        "category": "normal",
        "status": "idle",
        "type": "head_to_head",
        "user_id": 101,
        "starts_at": "2026-12-21T10:00:00+00:00",
        "ends_at": "2026-12-21T11:00:00+00:00",
        "max_attempts": None,
        "max_participants": 8,
        "participant_count": 2,
        "channel_id": 777,
        "active": True,
        "has_password": False,
        "queue_mode": "host_only",
        "auto_skip": False,
        "pinned": False,
        "host": {
            "id": 101,
            "username": "labalpha",
            "country_code": "JP",
        },
        "current_playlist_item": {
            "id": 9100,
            "owner_id": 101,
            "ruleset_id": 0,
            "expired": False,
            "playlist_order": 0,
            "played_at": None,
            "allowed_mods": [{"acronym": "HD"}],
            "required_mods": [],
            "freestyle": False,
            "beatmap_id": 9001,
            "beatmap": {"id": 9001, "beatmapset_id": 8001},
        },
        "playlist_item_stats": {
            "count_active": 1,
            "count_total": 2,
            "ruleset_ids": [0],
        },
        "difficulty_range": {"min": 2.5, "max": 4.75},
        "recent_participants": [
            {"id": 101, "username": "labalpha"},
            {"id": 102, "username": "labbeta"},
        ],
    }
]

REST_ROOM_CREATE_REQUEST = {
    "name": "Nagoya Research Playlist",
    "type": "playlists",
    "category": "normal",
    "max_attempts": 5,
    "duration": 90,
    "max_participants": 4,
    "queue_mode": "host_only",
    "auto_skip": False,
    "auto_start_duration": 0,
    "playlist": [
        {
            "beatmap_id": 9001,
            "ruleset_id": 0,
            "freestyle": False,
            "max_attempts": 3,
            "allowed_mods": [{"acronym": "HD", "settings": {}}],
            "required_mods": [{"acronym": "NF", "settings": {}}],
        }
    ],
}

REST_ROOM_CREATED_RESPONSE = {
    "id": 4243,
    "name": "Nagoya Research Playlist",
    "description": None,
    "category": "normal",
    "status": "idle",
    "type": "playlists",
    "user_id": 101,
    "starts_at": "2026-12-21T10:05:00+00:00",
    "ends_at": "2026-12-21T11:35:00+00:00",
    "max_attempts": 5,
    "max_participants": 4,
    "participant_count": 1,
    "channel_id": 778,
    "active": True,
    "has_password": False,
    "queue_mode": "host_only",
    "auto_skip": False,
    "pinned": False,
    "host": {"id": 101, "username": "labalpha"},
    "current_user_score": {
        "accuracy": 0.0,
        "attempts": 0,
        "completed": 0,
        "pp": 0,
        "room_id": 4243,
        "total_score": 0,
        "user_id": 101,
        "playlist_item_attempts": [
            {"attempts": 0, "id": 9101, "passed": False}
        ],
    },
    "playlist": [
        {
            "id": 9101,
            "room_id": 4243,
            "beatmap_id": 9001,
            "created_at": "2026-12-21T10:05:00+00:00",
            "ruleset_id": 0,
            "allowed_mods": [{"acronym": "HD", "settings": {}}],
            "required_mods": [{"acronym": "NF", "settings": {}}],
            "freestyle": False,
            "expired": False,
            "owner_id": 101,
            "playlist_order": 0,
            "played_at": None,
            "beatmap": {
                "id": 9001,
                "beatmapset_id": 8001,
                "checksum": "0123456789abcdef0123456789abcdef",
                "max_combo": 123,
            },
        }
    ],
    "recent_participants": [{"id": 101, "username": "labalpha"}],
}

REST_ROOM_EVENTS_RESPONSE = {
    "beatmaps": [
        {
            "id": 9001,
            "beatmapset_id": 8001,
            "checksum": "0123456789abcdef0123456789abcdef",
        }
    ],
    "beatmapsets": [{"id": 8001, "title": "Synthetic Research Set"}],
    "current_playlist_item_id": 9100,
    "events": [
        {
            "created_at": "2026-12-21T10:00:01+00:00",
            "event_type": "room_created",
            "id": 1,
            "playlist_item_id": None,
            "user_id": 101,
        },
        {
            "created_at": "2026-12-21T10:00:02+00:00",
            "event_type": "player_joined",
            "id": 2,
            "playlist_item_id": None,
            "user_id": 101,
        },
        {
            "created_at": "2026-12-21T10:00:03+00:00",
            "event_type": "game_started",
            "id": 3,
            "playlist_item_id": 9100,
            "user_id": None,
        },
    ],
    "first_event_id": 1,
    "last_event_id": 3,
    "playlist_items": [
        {
            "id": 9100,
            "room_id": 4242,
            "beatmap_id": 9001,
            "created_at": "2026-12-21T10:00:00+00:00",
            "ruleset_id": 0,
            "allowed_mods": [],
            "required_mods": [],
            "freestyle": False,
            "expired": False,
            "owner_id": 101,
            "playlist_order": 0,
            "played_at": None,
            "details": {
                "room_type": "head_to_head",
                "started_at": "2026-12-21T10:00:03+00:00",
            },
            "scores": [],
        }
    ],
    "room": {
        "id": 4242,
        "name": "Nagoya Research Room",
        "category": "normal",
        "status": "playing",
        "type": "head_to_head",
        "user_id": 101,
        "starts_at": "2026-12-21T10:00:00+00:00",
        "ends_at": "2026-12-21T11:00:00+00:00",
        "max_attempts": None,
        "max_participants": 8,
        "participant_count": 2,
        "channel_id": 777,
        "active": True,
        "has_password": False,
        "queue_mode": "host_only",
        "auto_skip": False,
        "pinned": False,
    },
    "users": [{"id": 101, "username": "labalpha"}],
}

REST_SCORE_TOKEN_RESPONSE = {
    "beatmap_id": 9001,
    "created_at": "2026-12-21T10:15:00+00:00",
    "id": 5150,
    "playlist_item_id": 9100,
    "user_id": 101,
}

REST_PLAYLIST_SCORE_SUBMISSION = {
    "accuracy": 0.975,
    "max_combo": 120,
    "maximum_statistics": {"great": 120, "ok": 3, "meh": 1, "miss": 2},
    "mods": [{"acronym": "NF"}, {"acronym": "HD"}],
    "passed": True,
    "rank": "S",
    "statistics": {"great": 117, "ok": 3, "meh": 1, "miss": 2},
    "total_score": 912345,
    "total_score_without_mods": 880000,
}

REST_PLAYLIST_SCORE_SUBMIT_RESPONSE = {
    "id": 6161,
    "user_id": 101,
    "playlist_item_id": 9100,
    "room_id": 4242,
    "solo_score_id": 6161,
    "classic_total_score": 912345,
    "preserve": True,
    "processed": False,
    "ranked": True,
    "beatmap_id": 9001,
    "best_id": None,
    "rank": "S",
    "type": "solo_score",
    "accuracy": 0.975,
    "build_id": None,
    "ended_at": "2026-12-21T10:17:00+00:00",
    "has_replay": False,
    "is_perfect_combo": False,
    "legacy_perfect": False,
    "legacy_score_id": None,
    "legacy_total_score": None,
    "max_combo": 120,
    "passed": True,
    "pp": 0,
    "ruleset_id": 0,
    "started_at": "2026-12-21T10:15:00+00:00",
    "total_score": 912345,
    "replay": False,
    "maximum_statistics": {"great": 120, "ok": 3, "meh": 1, "miss": 2},
    "mods": [{"acronym": "NF"}, {"acronym": "HD"}],
    "statistics": {"great": 117, "ok": 3, "meh": 1, "miss": 2},
    "total_score_without_mods": 880000,
    "user": {"id": 101, "username": "labalpha", "country_code": "JP"},
    "position": 1,
    "scores_around": {
        "higher": {"scores": [], "cursor": {}},
        "lower": {"scores": [], "cursor": {}},
    },
}

REST_PLAYLIST_SCORES_PAGE = {
    "params": {"limit": 50, "sort": "score_desc"},
    "scores": [REST_PLAYLIST_SCORE_SUBMIT_RESPONSE],
    "total": 1,
    "user_score": {
        **REST_PLAYLIST_SCORE_SUBMIT_RESPONSE,
        "position": 1,
    },
    "cursor": {"score_id": 6161},
}

SIGNALR_NEGOTIATE_RESPONSE = {
    "negotiateVersion": 1,
    "connectionId": "synthetic-connection-id-0001",
    "connectionToken": "synthetic-connection-token-0001",
    "availableTransports": [
        {"transport": "WebSockets", "transferFormats": ["Text", "Binary"]}
    ],
}


# ---------------------------------------------------------------------------
# MessagePack objects, in the exact positional arrays from the pinned models.
# ---------------------------------------------------------------------------


def api_mod(acronym: str, settings=None):
    # ModSettingsDictionaryFormatter writes WriteArrayHeader(settings.Count)
    # followed by count key/value token pairs. Empty settings therefore encode
    # as an empty array. Non-empty settings are deliberately not invented here
    # (see ../open-questions.md).
    if settings is None:
        settings = []
    return [acronym, settings]


ROOM_SETTINGS = [
    "Nagoya Research Room",
    9100,
    "",
    1,
    0,
    600_000_000,  # TimeSpan 60 s in .NET ticks (100 ns)
    False,
    None,
]

ROOM_USER = [
    101,  # UserID
    1,  # MultiplayerUserState.Ready
    [0, None],  # BeatmapAvailability: DownloadState.Unknown, no progress
    [],  # Mods
    None,  # MatchState
    None,  # RulesetId
    None,  # BeatmapId
    False,  # VotedToSkipIntro
    0,  # MultiplayerRoomUserRole.Player
]

PLAYLIST_ITEM = [
    9100,
    101,
    9001,
    "0123456789abcdef0123456789abcdef",
    0,
    [],
    [api_mod("HD")],
    False,
    0,  # 8 PlaylistOrder
    None,  # 9 PlayedAt
    4.25,  # 10 StarRating
    False,  # 11 Freestyle
]

ROOM_SNAPSHOT = [
    4242,  # 0 RoomID
    0,  # 1 MultiplayerRoomState.Open
    ROOM_SETTINGS,  # 2 Settings
    [ROOM_USER],  # 3 Users
    ROOM_USER,  # 4 Host
    [3, [None, False, [101]]],  # 5 MatchState: StandardMatchRoomState union key 3 (key 0 is a nil gap)
    [PLAYLIST_ITEM],  # 6 Playlist
    [[0, [7, 600_000_000]]],  # 7 ActiveCountdowns: MatchStartCountdown
    777,  # 8 ChannelID
]

TEAM_VERSUS_ROOM_STATE = [
    0,
    [
        [[0, "Team Red"], [1, "Team Blue"]],  # Teams list<MultiplayerTeam>
        False,  # Locked
        [101, None],  # Slots
    ],
]

MATCH_USER_REQUEST_CHANGE_SLOT = [7, [3]]
MATCH_SERVER_EVENT_COUNTDOWN_STARTED = [0, [[0, [7, 600_000_000]]]]
MATCH_SERVER_EVENT_ROLL = [4, [101, 100, 37]]

SPECTATOR_STATE = [
    9001,  # BeatmapID
    0,  # RulesetID
    [api_mod("HD")],
    1,  # SpectatedUserState.Playing
    {5: 120, 1: 2},  # MaximumStatistics {hit_result: count}
]

# Fixed UTC instant 2026-12-21T10:15:00Z; offset +60 minutes.
FIXED_TIMESTAMP = timestamp_ext(1797848100, 0)
FRAME_HEADER = [
    912345,  # TotalScore
    0.975,  # Accuracy
    120,  # Combo
    120,  # MaxCombo
    {5: 117, 1: 2},  # Statistics
    [1000.0, 1200.0, 120, 250.0, 100.0],  # ScoreProcessorStatistics
    [FIXED_TIMESTAMP, 60],  # ReceivedTime DateTimeOffset [timestamp, offsetMin]
    [api_mod("HD")],
    880000,  # TotalScoreWithoutMods
    [3000],  # Pauses
]
FRAME_BUNDLE = [
    FRAME_HEADER,
    [
        [100.5, F32(64.0), F32(128.0), 1],
        [200.25, F32(65.0), F32(129.0), 0],
    ],
]

HANDSHAKE_REQUEST = b'{"protocol":"messagepack","version":1}\x1e'
HANDSHAKE_RESPONSE = b"{}\x1e"

HUB_MESSAGES = [
    {
        "name": "invocation_CreateRoom",
        "description": "Client -> server CreateRoom argument snapshot",
        "message": [1, {}, "1", "CreateRoom", [ROOM_SNAPSHOT], []],
    },
    {
        "name": "invocation_JoinRoomWithPassword",
        "description": "Client -> server JoinRoomWithPassword(42, \"pw\")",
        "message": [1, {}, "2", "JoinRoomWithPassword", [42, "pw"], []],
    },
    {
        "name": "invocation_ChangeState",
        "description": "Client -> server ChangeState(Ready=1)",
        "message": [1, {}, "3", "ChangeState", [1], []],
    },
    {
        "name": "invocation_SendMatchRequest_ChangeSlot",
        "description": "Union MatchUserRequest key 7 ChangeSlotRequest",
        "message": [1, {}, "4", "SendMatchRequest", [MATCH_USER_REQUEST_CHANGE_SLOT], []],
    },
    {
        "name": "invocation_BeginPlaySessionV2",
        "description": "Spectator hub BeginPlaySessionV2(token, SpectatorState)",
        "message": [1, {}, "5", "BeginPlaySessionV2", [5150, SPECTATOR_STATE], []],
    },
    {
        "name": "invocation_SendFrameDataV2",
        "description": "Spectator hub SendFrameDataV2(token, FrameDataBundle)",
        "message": [1, {}, "6", "SendFrameDataV2", [5150, FRAME_BUNDLE], []],
    },
    {
        "name": "invocation_EndPlaySessionV2",
        "description": "Spectator hub EndPlaySessionV2(token, Passed=3)",
        "message": [1, {}, "7", "EndPlaySessionV2", [5150, 3], []],
    },
    {
        "name": "callback_UserStateChanged",
        "description": "Server -> client non-blocking invocation (no invocationId)",
        "message": [1, {}, None, "UserStateChanged", [101, 1], []],
    },
    {
        "name": "callback_MatchEvent_CountdownStarted",
        "description": "MatchEvent(MatchServerEvent union key 0 CountdownStartedEvent)",
        "message": [1, {}, None, "MatchEvent", [MATCH_SERVER_EVENT_COUNTDOWN_STARTED], []],
    },
    {
        "name": "callback_MatchEvent_Roll",
        "description": "MatchEvent(MatchServerEvent union key 4 RollEvent)",
        "message": [1, {}, None, "MatchEvent", [MATCH_SERVER_EVENT_ROLL], []],
    },
    {
        "name": "completion_Void",
        "description": "Completion resultKind=2 (void)",
        "message": [3, {}, "1", 2],
    },
    {
        "name": "completion_Error",
        "description": "Completion resultKind=1 (error string)",
        "message": [3, {}, "2", 1, "Invalid password"],
    },
    {
        "name": "ping",
        "description": "SignalR ping",
        "message": [6],
    },
]


def main() -> None:
    write_json("rest_room_list_realtime.json", REST_ROOM_LIST_REALTIME)
    write_json("rest_room_create_request.json", REST_ROOM_CREATE_REQUEST)
    write_json("rest_room_created_response.json", REST_ROOM_CREATED_RESPONSE)
    write_json("rest_room_events_response.json", REST_ROOM_EVENTS_RESPONSE)
    write_json("rest_score_token_response.json", REST_SCORE_TOKEN_RESPONSE)
    write_json("rest_playlist_score_submission.json", REST_PLAYLIST_SCORE_SUBMISSION)
    write_json(
        "rest_playlist_score_submit_response.json", REST_PLAYLIST_SCORE_SUBMIT_RESPONSE
    )
    write_json("rest_playlist_scores_page.json", REST_PLAYLIST_SCORES_PAGE)
    write_json("signalr_negotiate_response.json", SIGNALR_NEGOTIATE_RESPONSE)

    payloads = {
        "multiplayer_room": ROOM_SNAPSHOT,
        "multiplayer_room_settings": ROOM_SETTINGS,
        "multiplayer_room_user": ROOM_USER,
        "multiplayer_playlist_item": PLAYLIST_ITEM,
        "team_versus_room_state_union": TEAM_VERSUS_ROOM_STATE,
        "match_user_request_change_slot_union": MATCH_USER_REQUEST_CHANGE_SLOT,
        "match_server_event_countdown_started_union": MATCH_SERVER_EVENT_COUNTDOWN_STARTED,
        "match_server_event_roll_union": MATCH_SERVER_EVENT_ROLL,
        "spectator_state": SPECTATOR_STATE,
        "frame_header": FRAME_HEADER,
        "frame_data_bundle": FRAME_BUNDLE,
    }

    encoded_payloads = {}
    for name, value in payloads.items():
        raw = encode_roundtrip(value)
        encoded_payloads[name] = {
            "payload_hex": raw.hex(),
            "framed_hex": frame(raw).hex(),
            "decoded_shape": canonical(value),
        }
    write_json("messagepack_payloads.json", encoded_payloads)

    encoded_messages = {
        "handshake": {
            "request_hex": HANDSHAKE_REQUEST.hex(),
            "response_hex": HANDSHAKE_RESPONSE.hex(),
        },
        "messages": [],
    }
    for item in HUB_MESSAGES:
        raw = encode_roundtrip(item["message"])
        encoded_messages["messages"].append(
            {
                "name": item["name"],
                "description": item["description"],
                "payload_hex": raw.hex(),
                "framed_hex": frame(raw).hex(),
                "decoded_shape": canonical(item["message"]),
            }
        )
    write_json("signalr_hub_messages.json", encoded_messages)

    print("fixtures generated and round-trip verified")


if __name__ == "__main__":
    main()
