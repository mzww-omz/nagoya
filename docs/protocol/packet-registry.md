# Bancho packet registry

Packet IDs and directions verified against
`bancho.py @ f10c03a3969c1b48a0cf9a423384653633c52fba / app/packets.py`
(`ClientPackets`, `ServerPackets`) — **community-verified** evidence (the
stable client is closed-source). Cross-checked for internal consistency
against the packet writers/readers in the same file.

Registry states: **Uninvestigated → Documented → Implemented → Tested →
Client-verified**. "Tested" means byte-exact golden fixtures plus
round-trip/malformed tests in `nagoya-bancho-protocol` **and**
end-to-end integration tests over live HTTP where the gateway handles
the packet. "Implemented" means the codec structure exists but the
gateway only partially handles it (or no-ops it explicitly) in v0.1.0.
**No packet has reached Client-verified** — no real osu! client has been
used (see `docs/compatibility.md`).

## Client → Server packets

| ID | Name | Payload (evidence: `app/packets.py` readers / `cho.py` handlers) | State |
|---|---|---|---|
| 0 | CHANGE_ACTION | u8 action, string info_text, string map_md5, u32 mods, u8 mode, i32 map_id (`ChangeAction.__init__`) | Tested |
| 1 | SEND_PUBLIC_MESSAGE | message (`SendMessage.__init__`) | Implemented |
| 2 | LOGOUT | i32 reserved (`Logout.__init__` reads and ignores an i32) | Tested |
| 3 | REQUEST_STATUS_UPDATE | — | Tested |
| 4 | PING | — (`Ping.handle`) | Tested |
| 16 | START_SPECTATING | i32 user_id | Uninvestigated |
| 17 | STOP_SPECTATING | — | Uninvestigated |
| 18 | SPECTATE_FRAMES | replay frame bundle (`read_replayframe_bundle`) | Uninvestigated |
| 20 | ERROR_REPORT | — | Uninvestigated |
| 21 | CANT_SPECTATE | — | Uninvestigated |
| 25 | SEND_PRIVATE_MESSAGE | message | Implemented |
| 29 | PART_LOBBY | — | Implemented (v0.6.0) |
| 30 | JOIN_LOBBY | — | Implemented (v0.6.0) |
| 31 | CREATE_MATCH | match structure | Implemented (v0.6.0) |
| 32 | JOIN_MATCH | i32 match_id, string password | Implemented (v0.6.0) |
| 33 | PART_MATCH | — | Implemented (v0.6.0) |
| 38 | MATCH_CHANGE_SLOT | i32 slot_id | Implemented (v0.6.0) |
| 39 | MATCH_READY | — | Implemented (v0.6.0) |
| 40 | MATCH_LOCK | i32 slot_id | Implemented (v0.6.0) |
| 41 | MATCH_CHANGE_SETTINGS | match structure | Implemented (v0.6.0) |
| 44 | MATCH_START | — | Implemented (v0.6.0) |
| 47 | MATCH_SCORE_UPDATE | score frame | Implemented (v0.6.0) |
| 49 | MATCH_COMPLETE | — | Implemented (v0.6.0) |
| 51 | MATCH_CHANGE_MODS | i32 mods | Implemented (v0.6.0) |
| 52 | MATCH_LOAD_COMPLETE | — | Implemented (v0.6.0) |
| 54 | MATCH_NO_BEATMAP | — | Implemented (v0.6.0) |
| 55 | MATCH_NOT_READY | — | Implemented (v0.6.0) |
| 56 | MATCH_FAILED | — | Implemented (v0.6.0) |
| 59 | MATCH_HAS_BEATMAP | — | Implemented (v0.6.0) |
| 60 | MATCH_SKIP_REQUEST | — | Implemented (v0.6.0) |
| 63 | CHANNEL_JOIN | string channel_name | Tested |
| 68 | BEATMAP_INFO_REQUEST | map info request (`read_mapInfoRequest` type 15) | Uninvestigated |
| 70 | MATCH_TRANSFER_HOST | i32 slot_id | Implemented (v0.6.0) |
| 73 | FRIEND_ADD | i32 user_id | Implemented |
| 74 | FRIEND_REMOVE | i32 user_id | Implemented |
| 77 | MATCH_CHANGE_TEAM | — (bancho.py `MatchChangeTeam.__init__` reads nothing; registry previously noted i32 slot_id) | Implemented (v0.6.0) |
| 78 | CHANNEL_PART | string channel_name | Implemented |
| 79 | RECEIVE_UPDATES | i32 value | Uninvestigated |
| 82 | SET_AWAY_MESSAGE | message | Uninvestigated |
| 84 | IRC_ONLY | — | Uninvestigated |
| 85 | USER_STATS_REQUEST | i32_list (i16 length) of user IDs | Tested |
| 87 | MATCH_INVITE | i32 user_id | Implemented (v0.6.0) |
| 90 | MATCH_CHANGE_PASSWORD | match structure | Implemented (v0.6.0) |
| 93 | TOURNAMENT_MATCH_INFO_REQUEST | i32 match_id | Uninvestigated |
| 97 | USER_PRESENCE_REQUEST | i32_list (i16 length) of user IDs | Tested |
| 98 | USER_PRESENCE_REQUEST_ALL | i32 ingame_time (`UserPresenceRequestAll.__init__`; only used when >256 players visible) | Tested |
| 99 | TOGGLE_BLOCK_NON_FRIEND_DMS | — | Uninvestigated |
| 108 | TOURNAMENT_JOIN_MATCH_CHANNEL | i32 match_id | Uninvestigated |
| 109 | TOURNAMENT_LEAVE_MATCH_CHANNEL | i32 match_id | Uninvestigated |

## Server → Client packets

| ID | Name | Payload (evidence: `app/packets.py` writers) | State |
|---|---|---|---|
| 5 | USER_ID (login reply) | i32 user_id, or negative `LoginFailureReason` | Documented |
| 7 | SEND_MESSAGE | message (`write_message`) | Implemented |
| 8 | PONG | — (`pong`) | Tested |
| 9 | HANDLE_IRC_CHANGE_USERNAME | string (deprecated) | Uninvestigated |
| 10 | HANDLE_IRC_QUIT | string | Uninvestigated |
| 11 | USER_STATS | see `user_stats` writer (§stats below) | Tested |
| 12 | USER_LOGOUT | i32 user_id, u8 0 (`logout`) | Tested |
| 13 | SPECTATOR_JOINED | i32 user_id | Uninvestigated |
| 14 | SPECTATOR_LEFT | i32 user_id | Uninvestigated |
| 15 | SPECTATE_FRAMES | raw replay data (`spectate_frames`) | Uninvestigated |
| 19 | VERSION_UPDATE | — (`version_update`) | Tested |
| 22 | SPECTATOR_CANT_SPECTATE | i32 user_id | Uninvestigated |
| 23 | GET_ATTENTION | — | Uninvestigated |
| 24 | NOTIFICATION | string (`notification`) | Tested |
| 26 | UPDATE_MATCH | match structure | Implemented (v0.6.0) |
| 27 | NEW_MATCH | match structure | Implemented (v0.6.0) |
| 28 | DISPOSE_MATCH | i32 match_id | Implemented (v0.6.0) |
| 34 | TOGGLE_BLOCK_NON_FRIEND_DMS | — | Uninvestigated |
| 36 | MATCH_JOIN_SUCCESS | match structure | Implemented (v0.6.0) |
| 37 | MATCH_JOIN_FAIL | — | Implemented (v0.6.0) |
| 42 | FELLOW_SPECTATOR_JOINED | i32 user_id | Uninvestigated |
| 43 | FELLOW_SPECTATOR_LEFT | i32 user_id | Uninvestigated |
| 45 | ALL_PLAYERS_LOADED | — | Implemented (v0.6.0) |
| 46 | MATCH_START | match structure | Implemented (v0.6.0) |
| 48 | MATCH_SCORE_UPDATE | score frame | Implemented (v0.6.0) |
| 50 | MATCH_TRANSFER_HOST | — | Implemented (v0.6.0) |
| 53 | MATCH_ALL_PLAYERS_LOADED | — | Implemented (v0.6.0) |
| 57 | MATCH_PLAYER_FAILED | i32 slot_id | Implemented (v0.6.0) |
| 58 | MATCH_COMPLETE | — | Implemented (v0.6.0) |
| 61 | MATCH_SKIP | — | Implemented (v0.6.0) |
| 62 | UNAUTHORIZED | — (unused per source) | Uninvestigated |
| 64 | CHANNEL_JOIN_SUCCESS | string channel_name (`channel_join`) | Implemented |
| 65 | CHANNEL_INFO | channel (`channel_info`) | Tested |
| 66 | CHANNEL_KICK | string channel_name | Implemented |
| 67 | CHANNEL_AUTO_JOIN | channel (`channel_auto_join`) | Implemented |
| 69 | BEATMAP_INFO_REPLY | map info reply | Uninvestigated |
| 71 | PRIVILEGES | i32 (`bancho_privileges`) | Tested |
| 72 | FRIENDS_LIST | i32_list, i16 length (`friends_list`) | Tested |
| 75 | PROTOCOL_VERSION | i32 (`protocol_version`) | Tested |
| 76 | MAIN_MENU_ICON | string "icon_url\|onclick_url" (`main_menu_icon`) | Tested |
| 80 | MONITOR | — (deprecated) | Uninvestigated |
| 81 | MATCH_PLAYER_SKIPPED | i32 user_id | Implemented (v0.6.0) |
| 83 | USER_PRESENCE | see `user_presence` writer (§presence below) | Tested |
| 86 | RESTART | i32 ms_until_reconnect (`restart_server`) | Tested |
| 88 | MATCH_INVITE | message | Implemented (v0.6.0) |
| 89 | CHANNEL_INFO_END | — (`channel_info_end`) | Tested |
| 91 | MATCH_CHANGE_PASSWORD | string | Implemented (v0.6.0) |
| 92 | SILENCE_END | i32 seconds (`silence_end`) | Tested |
| 94 | USER_SILENCED | i32 user_id | Uninvestigated |
| 95 | USER_PRESENCE_SINGLE | i32 user_id | Uninvestigated |
| 96 | USER_PRESENCE_BUNDLE | i32_list, i16 length | Uninvestigated |
| 100 | USER_DM_BLOCKED | message (`("", "", target, 0)`; bancho.py `user_dm_blocked`) | Implemented |
| 101 | TARGET_IS_SILENCED | message (`("", "", target, 0)`; bancho.py `target_silenced`) | Implemented |
| 102 | VERSION_UPDATE_FORCED | — | Uninvestigated |
| 103 | SWITCH_SERVER | i32 (`switch_server`) | Uninvestigated |
| 104 | ACCOUNT_RESTRICTED | — (`account_restricted`) | Implemented |
| 105 | RTX | string (deprecated) | Uninvestigated |
| 106 | MATCH_ABORT | — | Implemented (v0.6.0) |
| 107 | SWITCH_TOURNAMENT_SERVER | string | Uninvestigated |

## Verified payload layouts (implemented packets)

### USER_STATS (server 11) — `app/packets.py` `user_stats` / `_user_stats`

| Field | Type |
|---|---|
| user_id | i32 |
| action | u8 |
| info_text | string |
| map_md5 | string |
| mods | i32 |
| mode | u8 |
| map_id | i32 |
| ranked_score | i64 |
| accuracy | f32 (fraction, e.g. 0.9834 — writer divides percent by 100) |
| play_count | i32 |
| total_score | i64 |
| global_rank | i32 |
| pp | u16 (values > 0xFFFF are redirected into ranked_score by the reference writer; Nagoya caps instead, see codec docs) |

### USER_PRESENCE (server 83) — `app/packets.py` `user_presence` / `_user_presence`

| Field | Type | Notes |
|---|---|---|
| user_id | i32 | |
| username | string | |
| utc_offset | u8 | sent as `utc_offset + 24` |
| country_code | u8 | numeric country code |
| privileges \| (mode << 5) | u8 | bancho privileges byte combined with game mode in high bits |
| longitude | f32 | |
| latitude | f32 | |
| global_rank | i32 | |

### Known discrepancy: CHANNEL_INFO player count

`read_channel` reads the player count as **i32** while `write_channel`
writes it as **2 bytes** (u16 LE). The writer is authoritative for
server→client traffic (it is what real servers send and clients accept);
Nagoya encodes channel player counts as u16 LE and documents the reader
 discrepancy as a bancho.py inconsistency. Flagged here per the
"never invent field layouts" rule.

## Login failure reasons (packet 5, negative i32)

From `app/packets.py` `LoginFailureReason`:

| Value | Meaning |
|---|---|
| -1 | Authentication failed |
| -2 | Old client (outdated version) |
| -3 | Banned |
| -5 | Error occurred |
| -6 | Needs supporter |
| -7 | Password reset required |
| -8 | Requires verification |

(-4 also maps to "banned" per the `handle_osu_login_request` docstring.)
