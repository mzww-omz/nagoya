# Multiplayer protocol specification (v0.6.0)

This document specifies Nagoya's multiplayer rooms and matches: the
shared domain model and state machines, the stable Bancho wire
contracts, the lazer REST contracts, and every documented deviation.
Evidence levels follow ADR-0006; semantics decisions are recorded in
ADR-0016.

- **Stable evidence**: community-verified against bancho.py @
  `f10c03a3` (`app/packets.py`, `app/api/domains/cho.py`,
  `app/objects/match.py`, `app/objects/player.py`,
  `app/objects/channel.py`). The osu!stable client and official
  server are closed-source; nothing stable-side is officially
  verified.
- **Lazer evidence**: primary — ppy/osu @ `88a1332`
  (`osu.Game/Online/Rooms/Room.cs`, `GetRoomsRequest`,
  `GetRoomRequest`, `GetNotificationsRequest`, `APINotification(s)Bundle`),
  ppy/osu-web @ `110e9d0` (`Multiplayer\RoomsController`,
  `RoomTransformer`, `NotificationsController`,
  `NotificationTransformer`, multiplayer_rooms migrations),
  ppy/osu-server-spectator @ `69129dd` (hub method names only).

## 1. Shared domain model

`nagoya-domain::multiplayer` (std-only, transport-independent):

- `MultiplayerRoom` — id, host, `RoomSettings` (name, optional
  password, ruleset, beatmap id, required mods, freemod, team mode,
  win condition), `RoomState` (Open/Closed), `MatchPhase`, 16 slots,
  countdown bookkeeping, activity timestamps, forfeit retention.
- `SlotState` — Open / Locked / Occupied(`PlayerSlot`: user, readiness,
  team, mods, has_beatmap, loaded, connected, live score).
- `Readiness` — NotReady, Ready, Playing, Finished, Failed, Skipped,
  NoMap (terminal: the last four).
- `MatchPhase` — Idle, Countdown, Playing, Results.
- Durable types: `MatchResult` + `MatchScoreEntry` (placement-ordered),
  `RoomChatMessage`.

## 2. State machines

Every transition is an explicit `MultiplayerService` operation with an
injected `Timestamp`; the model reads no wall clock.

### Room lifecycle

```text
                create_room
      (none) ────────────────> Open ──delete_room (host/mod)──> Closed
                                 │  ──leave/kick leaving it empty──> Closed
                                 │  ──cleanup: max age / empty TTL──> Closed
                                 │
                                 └── discovery listing (public rooms;
                                     private rooms only to participants)
```

### Match phase

```text
  Idle ──start_match (host; beatmap selected; all ready+map per config)──> Countdown
   │                                                                          │
   │                                                                          │ begin_play (now ≥ starts_at;
   │                                                                          │   maintenance tick_countdowns
   │                                                                          │   or gateway immediate start)
   │                                                                          v
   │        abort_match (host)                                        Playing ──submit_score (own slot)
   └──────────────────────────<──────────────────────────────────────────│──player_finished/failed/
   │        return_to_lobby (host)                                       │  skipped/no_map (own slot)
   │                                                                          │
   └────────────────── Results <──all occupied slots terminal───────────────┘
                            │
                            └── result persisted transactionally;
                                forfeit entries of mid-play departures included
```

### Slot occupancy and readiness

```text
  Open ──join_room (password per policy; first open slot)──> Occupied(NotReady)
   │                                                              │
   │<──leave/kick (host migration on host exit; empty → Closed)───┤
   │                                                              ├──set_ready ⇄ Ready
   │                                                              ├──set_beatmap_available (resets readiness)
   │                                                              ├──begin_play ──> Playing ──terminal states
   │                                                              │                    (Finished/Failed/
   Locked (host toggle; not joinable)                              │                     Skipped/NoMap)
   │                                                              │
   └──────────────────────────────────────────────────────────────┘
  Disconnect: slot kept (connected=false) for reconnect_grace_seconds;
  cleanup removes past grace (mid-play → forfeit entry retained).
```

### Host migration

On host leave/kick/disconnect: ownership moves immediately to the
**lowest-index remaining occupied slot** (community-verified bancho.py
`Player.leave_match`). If no other player remains, ownership is
unchanged until cleanup removes disconnected players past grace.

## 3. Stable Bancho wire contracts (community-verified)

### 3.1 Match structure serialization

`write_match`/`read_match` (bancho.py `app/packets.py`), implemented as
`nagoya_bancho_protocol::packets::WireMatch`:

```text
 1  match id          u16 LE
 2  in_progress       i8 (0/1)
 3  match type        i8 constant 0
 4  mods              u32 LE
 5  name              osu! string (0x0B + ULEB128 len + bytes; empty = 0x00)
 6  password          osu! string | hidden marker (0x0B 0x00) | 0x00
 7  map_name          osu! string
 8  map_id            i32 LE
 9  map_md5           osu! string
10  slot statuses     16 raw bytes
11  slot teams        16 raw bytes
12  player IDs        i32 each, only for status & 0x7C != 0, ascending slot order
13  host user ID      i32 LE
14  mode              u8
15  win_condition     u8
16  team_type         u8
17  freemods          u8 (0/1)
18  slot mods         16 × u32 LE, only when freemods
19  seed              u32 LE
```

No slot count, per-slot terminator or final terminator; arrays are
fixed at 16. Slot status bytes (`SlotStatus`): open=1, locked=2,
not_ready=4, ready=8, no_map=16, playing=32, complete=64, quit=128;
has-player mask = 0x7C. Teams: neutral=0, blue=1, red=2. Win
conditions: score=0, accuracy=1, combo=2, scorev2=3. Team types:
head_to_head=0, tag_coop=1, team_vs=2, tag_team_vs=3.

Score frame (`SCOREFRAME_FMT = "<iBHHHHHHiHH?BB?"`, 29-byte base):
time i32, slot u8, num300/100/50/geki/katu/miss u16 each, total_score
i32, max_combo/current_combo u16, perfect u8, hp u8, tag u8, score_v2
u8; `read_scoreframe` additionally reads two f64 portions when
score_v2 (Nagoya re-encodes them when known — documented deviation
from the bancho.py writer, which omits them).

### 3.2 Implemented packets

Client → server (gateway translates to service calls):

| ID | Packet | Payload | Service operation |
|---:|---|---|---|
| 29 | PART_LOBBY | — | unwatch lobby |
| 30 | JOIN_LOBBY | — | watch lobby + NEW_MATCH per discoverable room |
| 31 | CREATE_MATCH | match struct | create_room (+ join success/update) |
| 32 | JOIN_MATCH | i32 id, string password | join_room (36 success / 37 fail) |
| 33 | PART_MATCH | — | leave_room |
| 38 | MATCH_CHANGE_SLOT | i32 slot | move_to_slot |
| 39/55 | MATCH_READY / NOT_READY | — | set_ready |
| 40 | MATCH_LOCK | i32 slot | set_slot_locked (toggle) |
| 41 | MATCH_CHANGE_SETTINGS | match struct | update_settings (host) |
| 44 | MATCH_START | — | start_match + immediate begin_play |
| 47 | MATCH_SCORE_UPDATE | score frame | submit_score (raw frame cached) |
| 49 | MATCH_COMPLETE | — | player_finished |
| 51 | MATCH_CHANGE_MODS | i32 mods | set_mods |
| 52 | MATCH_LOAD_COMPLETE | — | set_loaded |
| 54 | MATCH_NO_BEATMAP | — | player_no_map |
| 56 | MATCH_FAILED | — | player_failed |
| 59 | MATCH_HAS_BEATMAP | — | set_beatmap_available |
| 60 | MATCH_SKIP_REQUEST | — | player_skipped |
| 70 | MATCH_TRANSFER_HOST | i32 slot | transfer_host (host) |
| 77 | MATCH_CHANGE_TEAM | — | set_team (toggle blue/red) |
| 87 | MATCH_INVITE | i32 user | invite_player |
| 90 | MATCH_CHANGE_PASSWORD | match struct | set_password (host) |

Server → client (event translation on poll drain):

| ID | Packet | Payload | Trigger |
|---:|---|---|---|
| 26 | UPDATE_MATCH | match struct | room/slot/host changes (password visible to participants, hidden marker to lobby) |
| 27 | NEW_MATCH | match struct | room created / lobby join listing |
| 28 | DISPOSE_MATCH | i32 id | room closed |
| 36 | MATCH_JOIN_SUCCESS | match struct | join accepted |
| 37 | MATCH_JOIN_FAIL | — | wrong password / full / unknown |
| 46 | MATCH_START | match struct | play began |
| 48 | MATCH_SCORE_UPDATE | score frame | raw-forwarded per sender, slot byte set server-side |
| 50 | MATCH_TRANSFER_HOST | — | recipient became host |
| 53 | MATCH_ALL_PLAYERS_LOADED | — | all playing slots loaded |
| 57 | MATCH_PLAYER_FAILED | i32 slot | player failed |
| 58 | MATCH_COMPLETE | — | all slots terminal |
| 61 | MATCH_SKIP | — | (reserved; skip broadcasts use 81) |
| 81 | MATCH_PLAYER_SKIPPED | i32 user id | player skipped |
| 88 | MATCH_INVITE | message | invite: `Come join my game: [osump://<id>/<password> <name>].` |
| 91 | MATCH_CHANGE_PASSWORD | string | (reserved; state changes ride 26) |
| 106 | MATCH_ABORT | — | host aborted |
| 7 | SEND_MESSAGE | message | match chat, recipient `#multiplayer` |
| 24 | NOTIFICATION | string | rejected operations (non-host, not ready, …) |

Match chat: clients send SEND_PUBLIC_MESSAGE (1) with recipient
`#multiplayer`; the gateway routes it to the room-scoped chat service
(internal channel name `#multi_<id>` in bancho.py; Nagoya stores room
chat in the multiplayer repository). Delivered as SEND_MESSAGE (7)
with recipient `#multiplayer`.

Not implemented (honest): tournament packets 93/108/109, spectator
packets 16–18, packet 45/61/91 writers beyond the listed triggers.

### 3.3 Documented stable deviations

- **Immediate start**: Nagoya's match countdown has no stable wire
  equivalent; the gateway calls `begin_play` immediately on
  MATCH_START (bancho.py also starts immediately).
- **Empty map metadata**: `map_name`/`map_md5` empty, `seed` 0 —
  Nagoya rooms store the beatmap ID only.
- **Match ID truncation** to the wire u16.
- **Failed/skipped slots keep `playing`** status (bancho.py behavior).
- **Accuracy approximation**: the stable frame carries no accuracy;
  the domain score computes it from judgement counts with the classic
  formula `(50·n50 + 100·n100 + 300·n300) / (300·total)` (geki/katu
  ignored). bancho.py performs no score validation at all.
- **All-ready enforcement** at start (configurable;
  `require_all_ready` default true) — stricter than bancho.py.
- **Raw score forwarding** uses a bounded gateway-side frame cache
  keyed by (room, user); the domain score remains authoritative.

## 4. Lazer REST contracts (primary evidence)

### 4.1 Rooms

- `GET /api/v2/rooms` — bare JSON array (osu-web
  `RoomsController@index` at the current API version). Query `mode`
  (ruleset short name) and `status` (`idle`/`playing`) honored;
  unknown values fail closed (empty list). Private rooms visible only
  to participants/moderators.
- `GET /api/v2/rooms/{id}` — direct room object
  (`RoomsController@show`); private rooms 404 for non-participants.

Room JSON fields (ppy/osu `Room.cs` JsonProperty names; osu-web
`RoomTransformer`): `id`, `name`, `description` (omitted), 
`has_password`, `host` (`{id, username}`), `category` (`normal`),
`starts_at` (RFC3339), `ends_at` (omitted — open-ended),
`max_participants` (16), `participant_count`, `type`
(`head_to_head`/`team_versus` from the Nagoya team mode),
`queue_mode` (`host_only`), `status` (`idle`/`playing` from the match
phase), `channel_id` (omitted — room chat is not bridged to a social
channel), `playlist` (empty array — the lazer playlist model is not
implemented), `pinned` (false), `auto_skip` (false).

### 4.2 Notifications

- `GET /api/v2/notifications` — bundle `{has_more, notifications,
  unread_count, notification_endpoint?}`, `Cache-Control: no-store`
  (osu-web `NotificationsController@index`; client
  `APINotificationsBundle`). Notification fields per
  `APINotification`/`NotificationTransformer`: `id`, `name`,
  `created_at`, `object_type`, `object_id` (**string** in the client
  model), `source_user_id`, `is_read`, `details` (JSON object).
  (v0.7) The page is 50 notifications; `has_more` is computed from a
  page-size + 1 fetch, and storage failures return an honest error
  (404 unknown/restricted reader, 500 otherwise) instead of an empty
  success.
- `POST /api/v2/notifications/mark-read` — body `{"ids": [...]}`
  (absent/empty acknowledges all), 204; recipient-scoped, idempotent
  (osu-web `NotificationsController@markRead`). (v0.7) A malformed
  JSON body returns 400 with an `{"error": ...}` body and acknowledges
  nothing — it never falls back to "acknowledge all".

(v0.7) Creation validates `details` as a JSON object (typed error
otherwise), treats restricted readers and sources as nonexistent
(ADR-0008), and accepts an optional caller-supplied idempotency key
(recipient-scoped uniqueness, migration 0014 partial unique index;
absent key keeps the original behavior). A `prune_notifications`
retention port (newest N per user) exists in both storage adapters;
no scheduled job wires it up yet.

Storage deviation (ADR-0016 §12): per-recipient rows with `is_read`
on the same row instead of osu-web's shared row + `user_notifications`.

### 4.3 Not implemented (honest)

- SignalR `/multiplayer` hub (MessagePack positional serialization of
  `MultiplayerRoom` per osu-server-spectator @ `69129dd`) — honest
  404 on negotiate/socket. Realtime room state sync, playlist items,
  matchmaking/ranked-play hub methods: future work gated on the
  research branches (`research/lazer-multiplayer`).
- `POST/DELETE /api/v2/rooms` (room creation via REST), join/part
  REST routes, room leaderboard/events routes — not implemented; the
  shared service operations exist and are exercised by the stable
  gateway and tests.
- Cross-client multiplayer (stable + lazer players in one room) —
  not implemented, not claimed; requires the lazer realtime hub plus
  actual-client verification.

## 5. Testing evidence

- Codec: golden bytes independently derived from the documented
  layout + round-trips + truncation rejection
  (`nagoya-bancho-protocol/tests/multiplayer_codec.rs`).
- Service: 26 deterministic integration tests (lifecycle,
  concurrency, migration, authz, invalid transitions, duplicates,
  reconnect, scoring/placements, forfeits, cleanup, capacity, chat,
  discovery, pending-result retry)
  (`nagoya-storage/tests/multiplayer_service.rs`).
- Storage: live PostgreSQL tests for match results (transactional,
  mod representations preserved), chat retention, notifications
  (`nagoya-storage/tests/multiplayer_postgres.rs`).
- Gateways: 4 stable wire-level tests over real HTTP
  (`nagoya-bancho-gateway/tests/multiplayer.rs`); 6 lazer HTTP tests
  (`nagoya-lazer-gateway/tests/multiplayer_rooms.rs`).
- Actual-client verification: NOT TESTED in this environment — see
  `docs/verification/actual-client-report.md` (v0.6.0 checklist).
