# Multiplayer protocol specification (v0.7.0)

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
  `RoomsController@index` at the current API version). **Public with an
  optional viewer** (v0.7.0, researched contract); private rooms stay
  hidden from non-participants and anonymous viewers. Filters
  (v0.7.0): `mode` (`active` default / `all` / `ended` / `participated`
  / `owned`; unknown values fall back to active), `status`
  (`idle`/`playing`; unknown values ignored), `category`
  (`realtime` selects the realtime group), `type_group` (`playlists`
  default / `realtime`; `ranked-play` and unknown groups answer an
  honest empty list), `limit` (clamped 1..500, default 500).
- `GET /api/v2/rooms/{id}` — direct room object
  (`RoomsController@show`); public with optional viewer; private rooms
  404 for non-participants and anonymous viewers.
- `POST /api/v2/rooms` (v0.7.0) — create a room (bearer required).
  Playlist rooms are the researched REST creation path; realtime types
  (`head_to_head`/`team_versus`, or `category=realtime`) are accepted
  and mapped onto the shared service with exactly one playlist item;
  `matchmaking`/`ranked_play` are rejected (422). Body per
  `CreateRoomRequest`: `name` (required), `type`, `category`,
  `password`, `queue_mode`, `auto_start_duration`, `auto_skip`,
  `max_attempts`, `duration`/`ends_at`, `playlist[]` (`beatmap_id`
  required, `ruleset_id`, `freestyle`, `allowed_mods`/`required_mods`
  as `{"acronym": ...}` objects). Response 200 with the room JSON
  (osu-web returns 200, not 201). Validation failures return 422 with
  `{"error": ...}`.
- `PUT /api/v2/rooms/{room}/users/{user}` (v0.7.0) — join (bearer;
  path user must equal the caller else 403; `password` query
  parameter). Response 200 with the room JSON.
- `DELETE /api/v2/rooms/{room}/users/{user}` (v0.7.0) — part (bearer,
  self only), 204.
- `DELETE /api/v2/rooms/{room}` (v0.7.0) — close (bearer, owner
  only else 403). Realtime rooms are rejected with 422
  `"Realtime rooms cannot be closed."` per the researched contract;
  playlist rooms close with 204.

Room JSON fields (ppy/osu `Room.cs` JsonProperty names; osu-web
`RoomTransformer`): `id`, `name`, `description` (omitted),
`has_password`, `host` (`{id, username}`), `category` (`normal`),
`starts_at` (RFC3339), `ends_at` (set when the creator supplied
`ends_at`/`duration`; otherwise omitted — rooms are otherwise
open-ended), `duration` (derived minutes when `ends_at` is set),
`max_attempts` (playlist rooms), `max_participants` (16 — Nagoya rooms
always have 16 slots), `participant_count`, `type`
(`playlists`/`head_to_head`/`team_versus` from the room kind + team
mode), `queue_mode` (from settings), `status` (`idle`/`playing` from
the match phase), `active` (true), `channel_id` (omitted — room chat
is not bridged to a social channel), `playlist` (the room's playlist
items with `id`, `room_id`, `beatmap_id`, `ruleset_id`,
`allowed_mods`/`required_mods` acronym arrays, `freestyle`, `expired`,
`owner_id`, `playlist_order`, `played_at`), `pinned` (false),
`auto_skip` (from settings).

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

**Notification generation and live delivery (v0.7.0 follow-up).**
Verified upstream notification types generated from implemented features
(ppy/osu-web @ `110e9d0` `app/Models/Chat/Message.php`
`dispatchNotification`, `app/Jobs/Notifications/ChannelMessage.php` /
`ChannelMention.php` / `ChannelMessageBase.php`,
`BroadcastNotificationBase.php`):

- `channel_message` — direct (PM) messages: recipient is the other PM
  participant (never the sender); `object_type = "channel"`,
  `object_id = channel id`, `source_user_id = sender`; details
  `{title (truncated to 36 chars + "..."), type: "pm", cover_url:
  "https://a.ppy.sh/<id>", username}`.
- `channel_mention` — public-channel messages containing a
  `@username` mention (allowed username chars `[A-Za-z0-9-\[\]_]`,
  length 3..=15, preceded by start/whitespace/`'" ,./`): recipient is
  the mentioned unrestricted user (not the sender, not a user who
  blocked the sender); `object_type = "channel"`, `object_id = channel
  id`, `source_user_id = sender`; details include the base fields plus
  `message_id` and `name` (channel name), title truncated to 200 chars.
  User commands (osu-web `/^![^ !]/`) generate no notifications.
- Generation is best-effort after message persistence (mirrors the
  upstream after-commit job; notification failures never fail the
  message send), uses recipient-scoped idempotency key
  `chat-message:<message id>` so retries/client-UUID replays never
  duplicate rows, and is reconciled on the idempotent send path.
- Live delivery (ppy/osu @ `88a1332` `NewPrivateNotificationEvent`,
  `SocketMessage`): `notify_user` enqueues a `SocialEvent::Notification`
  into the recipient's online session outboxes; the notifications
  WebSocket sends `{event: "new", data: NotificationTransformer shape}`
  with numeric `object_id`/`source_user_id` and object `details`. The
  socket delivers `new` events regardless of `chat.start` (chat events
  still wait for `chat.start`); repeated idempotent creation is
  deduplicated per session outbox. Persisted rows remain the reconnect
  catch-up source through `GET /api/v2/notifications`.
- Unverified persistent notification types are deliberately **not**
  invented: `room_invite` (the lazer client creates its own local
  notification from the realtime `Invited` callback, no persistent row
  contract evidenced) and `report_resolved` (admin report resolution
  has no verified client notification type/payload). The generic
  internal `notify_user` API and its tests remain available for future
  verified types.

### 4.3 SignalR `/multiplayer` hub (v0.7.0, primary evidence)

Implemented on the shared `MultiplayerService` (no separate lazer
domain model): negotiate + WebSocket + MessagePack hub protocol at
`/signalr/multiplayer`, authenticated with the full session (the hub
registers the session with the session-keyed multiplayer router).

- Methods: `CreateRoom`, `JoinRoom`, `JoinRoomWithPassword`,
  `LeaveRoom`, `InvitePlayer`, `TransferHost`, `KickUser`,
  `ChangeSettings`, `ChangeState`, `ChangeBeatmapAvailability`,
  `ChangeUserMods`, `SendMatchRequest` (change slot / change team /
  set lock state / roll / start+stop countdown requests),
  `StartMatch`, `AbortMatch`, `AbortGameplay`, `AddPlaylistItem`,
  `EditPlaylistItem`, `RemovePlaylistItem`.
- Callbacks (server → client): `UserJoined`, `UserLeft`, `UserKicked`,
  `HostChanged`, `SettingsChanged`, `UserStateChanged`,
  `UserModsChanged`, `MatchUserStateChanged`, `MatchRoomStateChanged`,
  `RoomStateChanged`, `MatchEvent` (countdown started/stopped, roll),
  `LoadRequested`, `GameplayStarted`, `GameplayAborted`,
  `ResultsReady`, `PlaylistItemAdded/Changed/Removed`, `Invited`,
  `ServerShuttingDown` — delivered by a per-connection forwarder that
  drains the shared router outbox (notify hook + 250 ms fallback) and
  translates domain events.
- Snapshots: `CreateRoom`/`JoinRoom` completions return the full
  `MultiplayerRoom` positional MessagePack snapshot (settings, users,
  host, match state union, playlist, active countdowns) per
  `docs/research/multiplayer/lazer/messagepack-schema.md`; the codec
  is validated byte-exactly against the independent research fixtures.
- Creation-time playlist items are inserted **without** per-item
  `PlaylistItemAdded` pushes (`MultiplayerService::create_room_with_playlist`,
  atomic create + items): the response snapshot already carries them,
  and upstream clients apply pushes that arrive during the create
  invocation on top of that snapshot — delivering both duplicated the
  items client-side and crashed the actual lazer client
  (`CurrentPlaylistItem`'s `Single(...)` over duplicate IDs; observed
  2026-12-21, fixed and re-verified with the actual client). In-room
  `AddPlaylistItem` still pushes normally (its completion carries no
  snapshot, so clients rely on the push).
- Errors: completions carry `<ExceptionKind>: <message>` strings so
  the pinned client's `GetHubExceptionMessage` (text after the first
  colon) displays the human message; domain errors map to the
  researched exception kinds (`NotHostException`,
  `InvalidPasswordException`, `NotJoinedRoomException`,
  `InvalidStateException`, ...).
- Explicitly unsupported (honest error completions, never fabricated
  success): `ChangeUserStyle`, `VoteToSkipIntro`, the `Spectating`
  user state, all matchmaking and ranked-play methods, matchmaking/
  ranked-play match-request unions. `/signalr/referee` remains an
  honest 404.

Documented deviations (v0.7.0):

- Reconnect keeps the shared Nagoya grace policy (ADR-0016 §5):
  disconnect marks the slot disconnected, reconnect within the grace
  period restores it, and `JoinRoom` for the room the user already
  occupies is an idempotent rejoin returning a fresh snapshot
  (upstream removes membership on disconnect instead).
- `AbortGameplay` maps to the domain's failed-terminal transition
  (upstream sets the user Idle).
- Countdown completion is driven by per-countdown timer tasks with
  the 1 s maintenance tick (`NAGOYA_MULTIPLAYER_TICK_SECS`) as
  fallback sweeper; the lazer `WaitingForLoad`/load-barrier flow is
  approximated (clients report `Loaded`/`ReadyForGameplay`, recorded
  via the domain load flag; gameplay start is countdown-driven, not
  barrier-driven).
- User states map onto the shared readiness model: terminal states
  (finished/failed/skipped) all serialize as `FinishedPlay`; `NoMap`
  serializes as `Idle`; beatmap availability is lossy
  (`LocallyAvailable` vs not); per-user style (ruleset/beatmap
  overrides) is not modeled (nil).
- Live score hub events do not exist (lazer scores use the REST score
  endpoints, not implemented in v0.7.0); room chat is not bridged to
  a social channel (`channel_id` 0 in snapshots).
- Error-string framing follows the researched client parser; exact
  upstream `HubException` message text is an open research question.
- Non-empty `APIMod.Settings` is rejected fail-closed (open research
  question upstream); empty settings encode as `[]` per the fixtures.

### 4.4 Not implemented (honest)

- Room events endpoint is implemented (v0.7.0 follow-up):
  `GET /api/v2/rooms/{id}/events` with `limit` (clamp 1..101, default
  100), `after` (precedence) / `before` pagination and ascending event
  order; playlist rooms answer 422 `"retrieving events is only
  supported for realtime rooms"`; visibility matches room details
  (private rooms hidden from non-participants/anonymous). Response keys:
  `beatmaps`, `beatmapsets`, `current_playlist_item_id`, `events`
  (`created_at`, `event_type`, `id`, `playlist_item_id`, `user_id`),
  `first_event_id`, `last_event_id`, `playlist_items` (with `details`
  and `scores` includes), `room` (base fields), `users`.
  Typed events recorded on the shared service: `room_created`,
  `player_joined`, `player_left`, `player_kicked`, `host_changed`,
  `game_started` (detail `room_type`/`slots`/optional `teams`),
  `game_aborted`, `game_completed`, `room_disbanded`; migration 0016
  stores the durable log (memory + PostgreSQL adapters).
  Documented deviation: Nagoya rooms are ephemeral, so once a room is
  closed/removed by disband/cleanup/restart its event history persists
  in storage but is not retrievable via REST (404, consistent with
  `GET /rooms/{id}`); `details` exposes the latest `game_started`
  detail with `started_at` from the event timestamp (fallback
  `room_type: "head_to_head"` and playlist-item `created_at`);
  `beatmaps`/`beatmapsets` are resolved through the configured beatmap
  providers and omitted if unconfigured."""

- Room leaderboard and playlist score routes are implemented
  (v0.7.0 follow-up): `GET /rooms/{id}/leaderboard`,
  `GET/POST /rooms/{id}/playlist/{item}/scores` (index + token),
  `PUT .../scores/{token}` (submission, idempotent), `GET
  .../scores/{score}` and `GET .../scores/users/{user}`
  (`MultiplayerScore` shape). Semantics follow the researched osu-web
  contracts: attempt limits (room-wide and per-item) enforced
  atomically on token creation; exact beatmap/ruleset match for
  non-freestyle items, same-beatmapset for freestyle (resolved via the
  beatmap provider); required/allowed mods validated before storage;
  playlist rooms ignore failed scores for high scores while realtime
  rooms accept them; high score replaces only on strictly higher
  `total_score`; listing ordering `score_desc`/`score_asc`; room
  aggregate ranks by `total_score DESC, last_score_id ASC`. Score
  tokens reuse the shared persistent `score_tokens` repository and the
  solo score pipeline (migration 0015 stores room links and
  per-item/user attempt + high-score rows). Nagoya deviations: token
  creation leaves an unconsumed pending token if attempt-limit
  validation fails after token creation; `maximum_statistics` is
  emitted from stored judgement evidence (empty when absent);
  `scores_around` cursors are empty objects; room score `preserve` is
  true while `processed` reflects stored-score processing.
- Matchmaking, ranked play and the referee hub — explicit unsupported
  errors / honest 404.
- Cross-client multiplayer (stable + lazer players in one room) —
  both gateways share the one `MultiplayerService` and router, so
  mixed rooms are structurally possible, but wire-level
  interoperability is **not claimed** without actual-client
  verification.
- Notification generation is wired for the verified message types
  `channel_message` (PM) and `channel_mention` (public) and delivered
  live over the notifications WebSocket as `new` events (see §4.2).
  Unverified persistent types (`room_invite`, `report_resolved`) are
  intentionally not generated; room invitations use the implemented
  realtime `Invited` callback / client local notification.
- `GET /api/v2/beatmaps/?ids[]=…` (batch beatmap lookup) is implemented
  (v0.7.0 follow-up; `GetBeatmapsRequest`, up to 50 IDs, response
  `{"beatmaps": [...]}` with nested beatmapset metadata), addressing
  the observed actual-client 404 that degraded room beatmap metadata.

## 5. Testing evidence

- Room events (v0.7.0 follow-up): 2 HTTP integration scenarios in
  `nagoya-lazer-gateway/tests/multiplayer_events.rs` (full lifecycle
  ordering, `after`/`before`/limit precedence, visibility, 422 for
  playlist rooms, concurrent joins with unique ordered ids) and
  PostgreSQL repository pagination/detail/reconnect persistence test in
  `nagoya-storage/tests/multiplayer_postgres.rs` (gated on
  `NAGOYA_TEST_DATABASE_URL`).
- Notifications (v0.7.0 follow-up): service tests for PM
  `channel_message` (truncation, fields, client-UUID dedup) and public
  `channel_mention` (fields, self/unknown/command/private exclusions)
  in `nagoya-storage/tests/social_service.rs`; WebSocket `new` event
  delivery before `chat.start`, bundle consistency, idempotent retry
  dedup and mark-read in `nagoya-lazer-gateway/tests/notifications_ws.rs`.
- PostgreSQL verification (v0.7.0 follow-up, real PostgreSQL evidence):
  against a disposable `postgres:18-alpine` database, clean migrations
  0001–0016 and the automated 0014→0015→0016 upgrade passed, and all
  `nagoya-storage` integration tests passed including 11
  `multiplayer_postgres` database-backed tests (room events
  persistence/pagination/restart, playlist scoring/high scores/attempt
  limits, concurrent attempt/completion idempotency, notification
  persistence/idempotency, migration upgrade). See
  `docs/verification/v0.7.0-backend-verification.md`.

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
- Gateways: stable wire-level tests over real HTTP
  (`nagoya-bancho-gateway/tests/multiplayer.rs`, extended in v0.7.0
  with score-frame burst, host-ordering and no-map status cases);
  lazer HTTP tests (`nagoya-lazer-gateway/tests/multiplayer_rooms.rs`,
  13 scenarios in v0.7.0).
- Lazer hub (v0.7.0): 11 codec golden/round-trip tests byte-exact
  against the independent research fixtures
  (`nagoya-lazer-gateway/tests/multiplayer_codec.rs`) + 7 hub
  integration tests over real HTTP + WebSocket covering the full
  match lifecycle, host transfer, kick, rolls, passwords, unsupported
  methods, malformed input and reconnect/rejoin
  (`nagoya-lazer-gateway/tests/multiplayer_hub.rs`).
- Stable defect fixes (v0.7.0): 13 new regression tests across the
  service, wire and gateway levels (score-frame burst relay,
  host-transfer ordering, idle-prune disconnect, loading barrier,
  final-departure finalization, bounded rate limiters, constant-time
  password comparison, password validation, invite password, no-map
  phases, reconnect grace deadline, empty-room TTL, no-map status
  byte, slot-array bounds, countdown forfeits).
- Notification fixes (v0.7.0): service/adapter/gateway regression
  tests incl. live PostgreSQL (malformed mark-read, honest errors,
  has_more, restricted users, details validation, idempotent
  creation, retention prune).
- Actual-client verification: NOT TESTED in this environment — see
  `docs/verification/actual-client-report.md` (v0.7.0 section).
