# Lazer multiplayer, playlist and spectator REST contracts

Pinned sources: `ppy/osu @ 88a1332` (client request/response classes) and
`ppy/osu-web @ 110e9d0` (routes, controllers, models, transformers).
All paths below are relative to the API base `APIUrl`:
`{APIUrl}/api/v2/...` [S: `APIRequest.Uri`]. Labels follow README.md
(`[S]` source-confirmed, `[L]` lab-observed, `[I]` inferred, `[U]`
unknown).

## 1. Common REST conventions

- **Auth:** `Authorization: Bearer <access_token>` from
  `POST {APIUrl}/oauth/token`. Missing/expired token → 401 with an
  error body. Public API routes use osu-web `require-scopes:public`
  (room listing/show/events/leaderboard, playlist score index); all
  other routes in this document require a logged-in user [S:
  `RoomsController::__construct`, `RoomsController\Playlist\ScoresController::__construct`,
  `routes/web.php`].
- **Client headers:** `Accept-Language`, `x-api-version` are added by
  `APIRequest.Perform`; `Content-Type` is JSON, form/multipart or query
  depending on the request [S].
- **Error body:** osu-web validation failures throw `InvariantException`
  and render JSON `{"error":"<human-readable message>"}`. The client
  surfaces `{"error"}` as an `APIException` message [S: `APIRequest.Fail`].
  HTTP status for validation is 422 in the controllers/tests; auth
  failures are 401, permission/ownership failures 403, missing resources
  404, throttling 429. Status mapping for `AuthorizationException` from
  room password failure is [I] 403 (confirm against a live upstream).
- **Serialization:** JSON, snake_case keys; timestamps ISO-8601 strings;
  nullable values are JSON `null` or omitted as noted; enums are
  lower-case snake-case strings (e.g. `head_to_head`,
  `all_players_round_robin`, `daily_challenge`, `idle`).
- **Pagination:** osu-web cursor helpers emit a top-level
  `cursor` object (`cursor_for_response`) in responses using
  `WithDbCursorHelper`; in the client `cursor` is an extension-data
  dictionary (`APIRequests.ResponseWithCursor`, `Cursor`) and
  `params` is echoed/returned in score pages.

## 2. Endpoint index

| Method/path | Auth | osu-web symbol | Purpose |
|---|---|---|---|
| `GET /rooms` | public | `Multiplayer\RoomsController@index`, `Room::search` | Discover playlists or realtime rooms |
| `GET /rooms/{room}` | public | `RoomsController@show`, `RoomTransformer::createShowResponse` | Room details; `room=latest` supported |
| `POST /rooms` | bearer | `RoomsController@store`, `Room::startGame` | Create a playlist room via REST |
| `DELETE /rooms/{room}` | bearer/owner | `RoomsController@destroy`, `Room::endGame` | Close a playlist room |
| `PUT /rooms/{room}/users/{user}` | bearer/self | `RoomsController@join`, `Room::join` | Join a playlist room (adds chat channel membership) |
| `DELETE /rooms/{room}/users/{user}` | bearer/self | `RoomsController@part`, `Room::part` | Leave a playlist room |
| `GET /rooms/{room}/leaderboard` | public | `RoomsController@leaderboard` | Room aggregate leaderboard |
| `GET /rooms/{room}/events` | public | `RoomsController@events` | Realtime room event log |
| `GET /rooms/{room}/playlist/{playlist}/scores` | public | `Rooms\Playlist\ScoresController@index` | High-score page for one playlist item |
| `GET /rooms/{room}/playlist/{playlist}/scores/{score}` | bearer | `ScoresController@show` | One score link with `scores_around` |
| `GET /rooms/{room}/playlist/{playlist}/scores/users/{user}` | bearer | `ScoresController@showUser` | User best score for a playlist item |
| `POST /rooms/{room}/playlist/{playlist}/scores` | bearer | `ScoresController@store`, `Room::startPlay` | Create a score token before/during play |
| `PUT /rooms/{room}/playlist/{playlist}/scores/{token}` | bearer | `ScoresController@update`, `Room::completePlay`, `ScoreLink::complete` | Submit score JSON for a token |
| `POST /_lio/multiplayer/rooms` | LIO HMAC | `InterOp\Multiplayer\RoomsController@store` | Server-to-server room creation used by MultiplayerHub/RefereeHub |
| `PUT /_lio/multiplayer/rooms/{room}/users/{user}` | LIO HMAC | `InterOp\Multiplayer\RoomsController@join` | Server-to-server join/chat membership |
| `DELETE /_lio/multiplayer/rooms/{room}/users/{user}` | LIO HMAC | `InterOp\Multiplayer\RoomsController@part` | Server-to-server leave/chat membership |

Realtime rooms are **created/joined through the SignalR `/multiplayer`
hub**, not `POST /rooms`: the osu-server-spectator hub calls the osu-web
`_lio` interop endpoints (`SharedInterop.CreateRoomAsync`,
`AddUserToRoomAsync`, `RemoveUserFromRoomAsync`) to persist the room and
chat channel. Playlist rooms are created/joined through the REST
endpoints above and do not use the multiplayer hub [S:
`MultiplayerHub.cs`, `MultiplayerRoomController.cs`,
`SharedInterop.cs`, `PlaylistsLoungeSubScreen.cs`].

### 2.1 `GET /api/v2/rooms` — discovery [S]

Source: `osu-web/routes/web.php:556`; `Multiplayer\RoomsController@index`;
`Room::search`, `Room::responseJson`;
`osu.Game/Online/Rooms/GetRoomsRequest.cs`,
`Screens/OnlinePlay/Multiplayer/MultiplayerLoungeSubScreen.cs`,
`Screens/OnlinePlay/Playlists/PlaylistsLoungeSubScreen.cs`.

- **Auth:** public (`require-scopes:public`).
- **Query parameters:**

| Param | Type/default | Behavior |
|---|---|---|
| `mode` | string, default `active` | `active`, `all`, `ended`, `participated`, `owned` |
| `status` | string | `idle` or `playing`; unknown values ignored |
| `category` | string | `normal`, `spotlight`, `featured_artist`, `daily_challenge`; special `realtime` sets `type_group=realtime` |
| `type_group` | string | `playlists` (default), `realtime`, `ranked-play`; unknown falls back to `playlists` |
| `season_id` | int | filters rooms linked to season |
| `sort` | string | `created` (default) or `ended`; `mode=ended` forces `ended` unless sort supplied |
| `limit` | int | clamp 1..500 (default 500 in `Room::search`) |
| `is_active` | bool | extra filter (`true` active, `false` ended); user profile API uses this |

- **Client behavior:** the Lazer lobby sends `GET rooms` with
  `mode` for Open/Ended/Participated/Owned; `status` only for Open;
  `category`. Realtime lobby sets `category=realtime`; playlist lobby sets
  `category=normal|spotlight|featured_artist` or omits it.
- **Selection rules:** `type_group=realtime` selects room types
  `head_to_head`, `team_versus`, `matchmaking`, `ranked_play`;
  `playlists` selects `playlists`; `ranked-play` selects `ranked_play`.
  Excludes rooms with no playlist beatmap. `mode=active` requires
  `starts_at <= now` and (`ends_at > now` or null); `ended` requires
  `ends_at < now`; `participated` needs the authenticated viewer and a
  `multiplayer_rooms_high` row; `owned` needs viewer equal `user_id`.
- **Response:** bare JSON array of room objects (current API version).
  Each item uses `RoomTransformer` with includes
  `current_playlist_item.beatmap.beatmapset`, `difficulty_range`,
  `host.country`, `playlist_item_stats`, `recent_participants`:

| Room field | Type | Notes |
|---|---|---|
| `id` | int | room id |
| `name` | string | filtered name; `"Unnamed room"` maps to typed display name for matchmaking/ranked play |
| `description` | string? | |
| `category` | string | normal/spotlight/featured_artist/daily_challenge |
| `status` | string | `idle` or `playing` |
| `type` | string | `playlists`, `head_to_head`, `team_versus`, `matchmaking`, `ranked_play` |
| `user_id` | int | host user id |
| `starts_at`, `ends_at` | timestamp? | ISO-8601 |
| `max_attempts` | int? | playlist rooms |
| `max_participants` | int? | realtime rooms |
| `participant_count` | int | |
| `channel_id` | int? | chat channel id |
| `active` | bool | now between starts/ends or no end |
| `has_password` | bool | password presence, never value |
| `queue_mode` | string | host_only/all_players/all_players_round_robin |
| `auto_skip` | bool | |
| `pinned` | bool | |
| `host` | object? | `UserCompactTransformer` (+ country) |
| `current_playlist_item` | object? | `PlaylistItemTransformer`; only when included (index includes it; show does not explicitly include it) |
| `playlist_item_stats` | object? | `{count_active, count_total, ruleset_ids[]}` |
| `difficulty_range` | object? | `{min, max}` doubles |
| `recent_participants` | array | user compact objects; index includes; ordered by updated_at in room high |
| `current_user_score` | object? | only on show/create response when authenticated |
| `playlist` | array? | only when included (show/create response) |

Fixtures: `fixtures/rest_room_list_realtime.json`.

### 2.2 `GET /api/v2/rooms/{room}` — room details [S]

Source: `Multiplayer\RoomsController@show`; routes `rooms.show`.
Auth public. `{room}` numeric id or literal `latest` (last featured
room, 404 if none). API requests return
`RoomTransformer::createShowResponse`:

- Base `RoomTransformer` fields (same as §2.1).
- Includes: `current_user_score.playlist_item_attempts`,
  `host.country`, `playlist.beatmap.beatmapset`,
  `playlist.beatmap.checksum`, `playlist.beatmap.max_combo`,
  `recent_participants`.
- `playlist` items use `PlaylistItemTransformer`:
  `id`, `room_id`, `beatmap_id`, `created_at`, `ruleset_id`,
  `allowed_mods[]`, `required_mods[]`, `freestyle`, `expired`,
  `owner_id`, `playlist_order`, `played_at`; plus `beatmap` include
  (compact beatmap) and `details`/`scores` when requested.
- `current_user_score`: `UserScoreAggregateTransformer` fields
  (`accuracy`, `attempts`, `completed`, `pp` always 0 in transformer,
  `room_id`, `total_score`, `user_id`) plus
  `playlist_item_attempts: [{attempts, id, passed}]`
  (`UserScoreAggregate::playlistItemAttempts`). Null/omitted for
  unauthenticated requests.
- `current_playlist_item` is available in the transformer but not
  included by `createShowResponse`; client obtains it from hub snapshot
  for realtime rooms or from playlist items for playlist rooms [S/I].
- 404 for unknown id; non-API requests render HTML (not relevant to
  Lazer). Fixture: `fixtures/rest_room_created_response.json`.

### 2.3 `POST /api/v2/rooms` — create playlist room [S]

Source: `Multiplayer\RoomsController@store`; `Room::startGame`,
`assertValidStartGame`, `assertHostRoomAllowance`,
`PlaylistItem::fromJsonParams`, `PlaylistItem::assertValid`;
`osu.Game/Online/Rooms/CreateRoomRequest.cs` serializes client `Room` as
JSON with `Content-Type: application/json`.

- **Auth:** bearer. Permission `checkMultiplayerRoomCreate`: logged in
  and clean record (no restrictions) [S: `OsuAuthorize`].
- **Request JSON fields consumed by `startGame`:**

| Field | Type | Required/validation |
|---|---|---|
| `name` | string | required; chat-filtered; ≤100 characters; `"Unnamed room"` display mapping only |
| `type` | string | for playlist creation forced to `playlists`; if `category=realtime` or type is realtime, validated against `REALTIME_TYPES` and defaults to `head_to_head` if invalid |
| `category` | string | `realtime` triggers realtime creation path; supports `normal`, `spotlight`, `featured_artist`, `daily_challenge` |
| `duration` | int minutes | non-realtime: if `ends_at` absent, `ends_at = starts_at + duration`; realtime ignores and forces `ends_at = now + 30 s` |
| `ends_at` | timestamp | non-realtime close time; must be ≥ starts_at + 30 min and ≤ starts_at + host max multiplayer duration; realtime ignores |
| `starts_at` | server-assigned | now |
| `max_attempts` | int? | 1..global `max_attempts_limit` if present |
| `max_participants` | int? | realtime only; 2..global `max_participants_limit`; ignored/forced for playlists? server checks only if not null |
| `password` | string? | realtime rooms stored/checked; playlists ignores password? (non-realtime branch does not assign password) |
| `queue_mode` | string | realtime validates/forces defaults; playlist forced `host_only` |
| `auto_start_duration` | int seconds | realtime default 0; playlist forced 0 |
| `auto_skip` | bool | default false |
| `playlist` | array | required; playlist rooms: 1..global `max_items_in_playlist`; realtime: exactly 1 (unless matchmaking/ranked-play generated internally; REST rejects matchmaking types via host allowance) |

- **Playlist item request fields** (§`PlaylistItem::fromJsonParams`):
  `beatmap_id` int required, `ruleset_id` int required, `freestyle` bool
  default false, `max_attempts` int? (1..limit), `allowed_mods` array of
  API mod objects default [], `required_mods` array default []. Mod
  objects use `{"acronym": "HD", "settings": {...}}`; parsing is
  case-normalized by osu-web ModsHelper. Validation:
  - all `beatmap_id`s must exist (`beatmaps not found: <ids>` → 422);
  - ruleset must validly convert beatmap (`Beatmap::canBeConvertedTo`);
  - freestyle requires empty `allowed_mods`;
  - no acronym in both allowed and required;
  - mods must be valid for ruleset/multiplayer/freestyle and have no
    duplicate/incompatible combinations;
  - `max_attempts` bounds.
- **Creation side effects:** host must not exceed active room limits
  (`assertHostRoomAllowance`): playlists limited by
  `User::maxPlaylists()`, realtime non-matchmaking by 1 active room
  (supporter/tournament variants via config), BanchoBot exempt.
  Room row inserted; chat channel created and host added; playlist items
  inserted with owner = host; `channel_id` updated; DB-level defaults
  fresh-loaded.
- **Response:** HTTP 200 JSON `RoomTransformer::createShowResponse` (same
  shape as §2.2, not 201). Token response fixture:
  `fixtures/rest_room_create_request.json`,
  `fixtures/rest_room_created_response.json`.
- **Errors:** 422 `{"error": "..."}` for invariant failures (missing
  name/playlist, too many items, bad duration, invalid mods, beatmaps not
  found, max participants, room limit); 401 unauthenticated; 403
  restricted/authorization. Actionable client error handling matches
  strings starting with `"beatmaps not found:"` (`PlaylistsRoomSettingsOverlay`).
- **Compatibility limitation:** a realtime room cannot be created by
  `POST /rooms` from the Lazer multiplayer settings overlay because that
  overlay calls `MultiplayerClient.CreateRoom` over SignalR; the REST
  path is used by playlist room creation and older/other consumers.

### 2.4 `DELETE /api/v2/rooms/{room}` — close playlist [S]

Source: `RoomsController@destroy`; `Room::endGame`;
`osu.Game/Online/API/Requests/ClosePlaylistRequest.cs`.

- Auth bearer. Permission `checkMultiplayerRoomDestroy`: logged in,
  clean record, `room.user_id == user.id` (owner only); otherwise 403.
- Rejects realtime rooms: `InvariantException("Realtime rooms cannot be
  closed.")` → 422.
- Grace period: if `starts_at + room_close_grace_period_minutes` is past,
  422 `"The grace period for closing this room has expired."`.
- Success: sets `ends_at = now`, saves, returns **204 No Content**.
- Client uses this for playlists close button; realtime rooms have no
  close button (`MultiplayerLoungeSubScreen.Close` throws).

### 2.5 `PUT /api/v2/rooms/{room}/users/{user}` — join playlist room [S]

Source: `RoomsController@join`; `Room::join`, `assertCorrectPassword`;
`osu.Game/Online/Rooms/JoinRoomRequest.cs`.

- Auth bearer; path `{user}` must equal current authenticated user id or
  403 (`abort(403)`).
- Query parameter `password` (client sends it as query; upstream reads
  `request('password')`).
- Checks password with `Room::assertCorrectPassword`, which compares
  SHA-256 digests with `hash_equals`; wrong/missing password throws
  `AuthorizationException` (client sees message `"Invalid password"` in
  English; HTTP mapping [I] 403).
- Side effect: adds the user to the room's chat channel
  (`Room::join` → `channel->addUser`); does not create a realtime hub
  membership.
- Response: HTTP 200 JSON `RoomTransformer::createShowResponse($room)`
  (shape §2.2). Does not require the room to be active? `Room::findOrFail`
  only; password check; room ended not explicitly rejected by `join`
  (join does not assert active) [S].
- Client `PlaylistsLoungeSubScreen.JoinInternal` uses this then opens
  `PlaylistsRoomSubScreen`, which polls `GET /rooms/{id}` via
  `PlaylistsRoomUpdater`.

### 2.6 `DELETE /api/v2/rooms/{room}/users/{user}` — leave playlist room [S]

Source: `RoomsController@part`; `Room::part`.
Auth bearer, `{user}` must equal current user (else 403). Removes the
user from the room chat channel. Returns **204 No Content**. No
permission/owner check on room membership beyond path identity;
unknown room → 404.

### 2.7 `GET /api/v2/rooms/{room}/leaderboard` [S]

Source: `RoomsController@leaderboard`; `UserScoreAggregateTransformer`;
`RoomsControllerTest`.
Auth public (`require-scopes:public`).

- Query `limit`: clamp 1..50, default `Model::PER_PAGE` (osu-web model
  page size, 50).
- Response:
  `{"leaderboard": [UserScoreAggregate], "user_score": UserScoreAggregate?}`.
  `leaderboard` items include `user.country`, `user.cover`, `user.team`;
  `user_score` is current authenticated viewer's top aggregate with
  includes `position`, `user.country`, `user.cover`, `user.team`, or null.
  `UserScoreAggregate` fields: `accuracy` (average of completed),
  `attempts`, `completed`, `pp` (0), `room_id`, `total_score`, `user_id`,
  plus included `user`/`position`.
- `topScores()` orders `multiplayer_rooms_high` by ranking scope
  (`total_score DESC`, `score_id` tiebreak via `score_asc` cursor?);
  only passing/default users included.

### 2.8 `GET /api/v2/rooms/{room}/events` [S]

Source: `RoomsController@events`; `RealtimeRoomEvent`,
`RealtimeRoomEventTransformer`, `PlaylistItemTransformer`.
Auth public.

- Realtime rooms only (`room.isRealtime()`); otherwise 422
  `"retrieving events is only supported for realtime rooms"`.
- Query: `limit` clamp 1..101 default 100; `after` positive-ish id
  (`where id > after`, ascending); else `before` (`id < before`,
  descending then reversed to ascending). `after` takes precedence over
  `before`.
- Response keys:
  `beatmaps` (compact beatmaps referenced by event playlist items),
  `beatmapsets` (compact sets), `current_playlist_item_id`,
  `events[]` (`created_at`, `event_type`, `id`, `playlist_item_id`,
  `user_id`), `first_event_id`, `last_event_id`,
  `playlist_items[]` (with `details` and `scores` includes),
  `room` (RoomTransformer base fields, no includes),
  `users[]` (compact users referenced by events).
- Event types stored by `MultiplayerEventDispatcher` and
  `Room::events`: `room_created`, `room_disbanded`, `player_joined`,
  `player_left`, `player_kicked`, `host_changed`, `game_started`,
  `game_aborted`, `game_completed`. `game_started` event detail carries
  `room_type`, optional `slots` (map user→slot index), optional `teams`
  (map user→`red`/`blue`); details are exposed only through playlist item
  `details` include (fallback `{"room_type":"head_to_head","started_at":...}`).
- Fixture: `fixtures/rest_room_events_response.json`.

### 2.9 Playlist score listing — `GET /api/v2/rooms/{room}/playlist/{playlist}/scores` [S]

Source: `Rooms\Playlist\ScoresController@index`;
`PlaylistItemUserHighScore` sorts; `ScoreTransformer(false)` with
`MULTIPLAYER_BASE_INCLUDES`.

- Auth: public (`require-scopes:public`); viewer auth optional and only
  affects `user_score`.
- Path: playlist item must belong to room (else 404).
- Query: `limit` clamp 1..50 default 50; `sort` `score_desc` (default)
  or `score_asc` (other values fall back by `DbCursorHelper`); cursor
  fields (`cursor[...]`) accepted per `WithDbCursorHelper`.
- Filtering: only high-score rows for users passing `User::default()`
  (not restricted/deleted) that have a score link/score. One row per
  user: their best score on that playlist item (`multiplayer_scores_high`).
- Response:
  - `params`: `{"limit": int, "sort": "score_desc"|"score_asc"}`
  - `scores`: `MultiplayerScore` objects (`ScoreTransformer(false)`,
    includes `user.country`, `user.cover`, `user.team`)
  - `total`: total high-score row count for the item
  - `user_score`: authenticated viewer's high score link with same
    includes plus `position`; null if none/unauthenticated
  - `cursor`: pagination object from `cursor_for_response`
- `MultiplayerScore` JSON shape (client `MultiplayerScore` and
  `ScoreTransformer::transform`):
  `id` (score id), `playlist_item_id`, `room_id`, `solo_score_id`,
  `classic_total_score`, `preserve`, `processed`, `ranked`,
  `beatmap_id`, `best_id`, `rank`, `type`, `user_id`, `accuracy`,
  `build_id`, `ended_at`, `has_replay` (plus legacy duplicate `replay`),
  `is_perfect_combo`, `legacy_perfect`, `legacy_score_id`,
  `legacy_total_score`, `max_combo`, `passed`, `pp`, `ruleset_id`,
  `started_at`, `total_score`, `maximum_statistics`, `mods`,
  `statistics`, optional `total_score_without_mods`, included `user`,
  optional `position`, optional `scores_around`;
  `current_user_attributes` default include is also present in upstream
  score responses (ignored by `MultiplayerScore`).
- Fixture: `fixtures/rest_playlist_scores_page.json`.

### 2.10 Score detail endpoints [S]

- `GET /api/v2/rooms/{room}/playlist/{playlist}/scores/{score}`:
  bearer; `ScoresController@show`. Score `{score}` is the score link id
  (= score id); 404 if room/playlist/score link missing. Returns one
  `MultiplayerScore` with includes
  `user.country`, `user.cover`, `user.team`, `position`, `scores_around`.
- `GET .../scores/users/{user}`: bearer; `ScoresController@showUser`.
  Finds user's best high score link for the playlist item; 404 if none.
  Same response/includes.
- `scores_around` shape: `{higher: MultiplayerScores?, lower:
  MultiplayerScores?}`; each contains up to 10 scores, a `params` object
  `{limit:10, sort:...}`, and cursor; higher/lower use surrounding
  `PlaylistItemUserHighScore` queries excluding the current user
  (`higher` = scores above, `lower` = below depending on sort).

### 2.11 `POST /api/v2/rooms/{room}/playlist/{playlist}/scores` — score token [S]

Source: `ScoresController@store`, `Room::startPlay`,
`assertValidStartPlay`, `ScoreToken::assertValid`,
`ScoreTokenTransformer`; client `CreateRoomScoreRequest`.

- **Auth:** bearer; permission `checkMultiplayerScoreSubmit`:
  logged in; for realtime rooms require clean record, for playlist rooms
  disallow restricted users. Also checks `cfg.osu.scores.submission_enabled`,
  otherwise 422 `score_tokens.create.submission_disabled`.
- **Request format:** form/multipart parameters (client
  `CreateRoomScoreRequest` adds parameters via `AddParameter`; Lazer
  actual client has sent multipart for scores):
  `version_hash` string, `beatmap_id` int, `beatmap_hash` string,
  `ruleset_id` int. osu-web reads only `beatmap_hash`, `beatmap_id`,
  `build_id`, `ruleset_id` via `get_params`; `build_id` is parsed from
  client token/header by `ClientCheck::parseToken` in controller.
- **Validation (`assertValidStartPlay`):**
  - room must not have ended (`hasEnded` → 422 `"Room has already
    ended."`);
  - if playlist item is freestyle, `beatmap_id` must belong to the same
    beatmapset as the playlist item beatmap; else `ruleset_id` and
    `beatmap_id` must exactly equal playlist item;
  - room `max_attempts` reached (`multiplayer_rooms_high.attempts`) → 422
    `"You have reached the maximum number of tries allowed."`;
  - playlist item `max_attempts` reached
    (`multiplayer_scores_high.attempts`) → same message;
  - playlist item expired → 422 `"Cannot play an expired playlist item."`;
  - playlist item `played_at` non-null → 422 `"Cannot play a playlist
    item that has already been played."`;
  - playlist item `assertValid()` (ruleset/mods/max_attempts) and
    `ScoreToken::assertValid()` (beatmap_hash must equal beatmap checksum;
    ruleset valid for beatmap); invalid hash → 422
    `score_tokens.create.beatmap_hash_invalid`.
  - request `beatmap_id`/`ruleset_id` mismatch with playlist item is not
    explicitly compared to token fields? `assertValidStartPlay` checks
    playlist item values, `ScoreToken` stores `params['beatmap_id']` and
    `ruleset_id`; for non-freestyle these must match item or the earlier
    checks fail; for freestyle token stores requested beatmap/ruleset
    [S].
- **Side effects:** creates/increments `UserScoreAggregate` (attempts),
  increments `PlaylistItemUserHighScore.attempts`, creates `ScoreToken`
  row with beatmap_id, beatmap_hash, build_id, playlist_item_id,
  ruleset_id, user_id, timestamps. Atomic transaction.
- **Response:** HTTP 200 JSON `{beatmap_id, created_at, id,
  playlist_item_id, user_id}`; the client only reads `id` (`APIScoreToken`).
  Fixture: `fixtures/rest_score_token_response.json`.
- **Errors:** 422 with `{"error": ...}`; 401 auth; 429 throttled.
- **Playlist vs realtime:** the same endpoint serves playlist rooms and
  realtime (multiplayer / matchmaking / ranked-play) rooms; the client's
  `RoomSubmittingPlayer.CreateTokenRequest` uses it for both, and
  `RoomSubmittingPlayer.CreateSubmissionRequest` uses §2.12. In Nagoya,
  solo scores still use `/api/v2/beatmaps/{id}/solo/scores`.

### 2.12 `PUT /api/v2/rooms/{room}/playlist/{playlist}/scores/{token}` — score submission [S]

Source: `ScoresController@update`; `Room::completePlay`,
`ScoreLink::complete`, `Score::extractParams`, `Score::assertCompleted`;
client `SubmitRoomScoreRequest` / `SubmitScoreRequest` (`Content-Type:
application/json`, 30 s timeout).

- **Auth:** bearer; token must belong to caller (`ScoreToken` scoped by
  `user_id`, `playlist_item_id`, route room/playlist). 422
  `Permission denied`/authorization mapping via
  `checkMultiplayerScoreSubmit` on complete; 404 unknown token.
- **Request body** (JSON; raw fields parsed by `Score::extractParams`):
  - `accuracy` float, required (0..1);
  - `max_combo` int required;
  - `passed` bool required;
  - `rank` string required: one of valid `ScoreRank` (`XH`, `X`, `SH`,
    `S`, `A`, `B`, `C`, `D`, `F`; failed submissions force `F` server-side);
  - `statistics` object required, non-empty; keys are hit-result names
    (e.g. `great`, `ok`, `meh`, `miss`), values int;
  - `maximum_statistics` object optional (defaults `{}`);
  - `mods` array of API mod objects optional; parsed/validated for the
    token ruleset and exclusivity;
  - `total_score` int required, 1..2147483647;
  - `total_score_without_mods` int optional, 0..2147483647 (only
    preserved when mods non-empty in stored JSON data).
  Server derives `beatmap_id`, `ruleset_id`, `user_id`, `build_id`,
  `ended_at = now`, `started_at = token.created_at`, `preserve = passed`,
  `ranked = passed && beatmap.approved > 0` (approved numeric > 0).
  Unknown/extra fields are ignored by `get_params`.
- **Idempotency/concurrency:** transaction locks token row `FOR UPDATE`.
  If `token.score_id != null`, returns existing `ScoreLink` without
  creating a second score. Otherwise inserts solo score + score link,
  updates user high-score aggregate, and for daily-challenge/spotlight
  rooms updates associated stats/season score.
- **Mod validation in `ScoreLink::complete`:**
  required playlist mods must all be present in submitted mods;
  if not freestyle, every submitted mod must be in required ∪ allowed
  (mods always valid for submission are excluded from this diff);
  duplicate mod combo/exclusivity checked by `assertCompleted` and parser.
- **Room grace period:** `completePlay` calls
  `assertValidCompletePlay`: `isScoreSubmissionStillAllowed` allows
  submission until `ends_at + 5 minutes` (`TODO` comment: grace period
  configurable later); after that 422 `"Room is no longer accepting
  scores."`. `assertValidStartPlay` is checked at token creation, not
  repeated at complete except room end/expiry? complete only checks
  score submission grace + token/playlist validation.
- **Response:** HTTP 200 JSON `MultiplayerScore` via `ScoreTransformer(false)`
  with includes `user.country`, `user.cover`, `user.team`, `position`,
  `scores_around`; idempotent repeats return the same `id`/data.
  Fixture: `fixtures/rest_playlist_score_submission.json` (request) and
  `fixtures/rest_playlist_score_submit_response.json` (response; note
  `position` and `scores_around` are includes; actual score id equals
  score link id).
- **Classification note:** `ranked` in score JSON is leaderboard
  eligibility by approved beatmap, separate from score processing
  pipeline (`processed` set after external processor run); `pp` is a
  stored/derived value (upstream indexer/processor) and is not trusted
  from client body.
- **Empty hit-stat / zero-score client rule:** client
  `SubmittingPlayer.submitScore` skips submission if no hit-result
  statistics > 0 or `total_score == 0`; server therefore never sees such
  scores from official clients [S].

### 2.13 LIO interop endpoints used by the official realtime server [S]

Source: `osu-web/routes/web.php:656-704`;
`Http\Controllers\InterOp\Multiplayer\RoomsController`; middleware group
`lio`; `osu-server-spectator/Services/SharedInterop.cs`.

- Base path `{website}/_lio/...`; requests are signed with
  `X-LIO-Signature` = hex HMAC-SHA1 over full URL including timestamp
  query with shared interop secret; timestamp added per request; only
  server-to-server, not a Lazer client API.
- `POST _lio/multiplayer/rooms`: body is serialized client JSON room plus
  `user_id` and `tournament_mode`; creates room via `Room::startGame`
  with extra `tournament_mode` override; returns room id as JSON number
  (`{"id":...}`? actual controller returns `$room->getKey()` raw JSON
  number/string; `SharedInterop.CreateRoomAsync` parses
  `long.Parse(body)`).
- `PUT _lio/multiplayer/rooms/{room}/users/{user}`: optional JSON
  `{"password": "..."}`, joins user to room; 204.
- `DELETE _lio/multiplayer/rooms/{room}/users/{user}`: parts user; 204.
- The official spectator server calls these asynchronously/best-effort
  (`_ = sharedInterop...`) on room join/leave; the MultiplayerHub does
  not expose these routes itself. An independent server can persist
  rooms natively instead of using LIO, but must preserve observable
  room/chat/DB effects.

## 3. Client-side REST usage summary [S]

- **Playlist rooms:** create via `POST /rooms`; discover via
  `GET /rooms?category=...`; join via `PUT /rooms/{id}/users/{user}`;
  leave via `DELETE /rooms/{id}/users/{user}`; close via
  `DELETE /rooms/{id}`; poll `GET /rooms/{id}`; score token/submit per
  §2.11/§2.12; leaderboard via index/score endpoints and room leaderboard.
- **Realtime multiplayer rooms:** discover via `GET /rooms?category=realtime`;
  create/join/leave via SignalR MultiplayerHub; events via
  `GET /rooms/{id}/events`; score token/submit per §2.11/§2.12;
  results/leaderboard via playlist score endpoints.
- **Spectator:** no REST contract; live/upload is SignalR only. Replay
  retrieval after upload is `GET /api/v2/scores/{score}/download`
  (existing Nagoya docs/protocol/score-submission.md).

## 4. Existing Nagoya status and compatibility limitations (v0.5.0 branch)

- Nagoya currently implements `GET /api/v2/rooms` as an honest empty
  array with bearer auth (no multiplayer rooms exist) and answers
  `/signalr/multiplayer` with 404; no other endpoint above is
  implemented (`docs/research/lazer/in-app-audit.md` row 28-29).
- Verification reports record actual Lazer negotiating
  `/signalr/multiplayer` and receiving 404 in v0.4.0/v0.5.0 lab runs;
  no multiplayer REST traffic was observed. Treat all multiplayer REST
  behavior as **not implemented / not actual-client verified**.
