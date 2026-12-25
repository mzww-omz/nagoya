# osu!lazer client-server contracts

Lazer does **not** use the legacy Bancho wire protocol. Its online stack is
OAuth2 + REST API v2 + SignalR hubs. This document records the verified
contracts and what Nagoya implements (current: v0.4.1; historical notes
mention the introducing version).

## Evidence basis (primary sources)

| Contract | Source (pinned commit) | Symbol |
|---|---|---|
| Endpoint configuration | ppy/osu @ `88a1332` | `osu.Game/Online/EndpointConfiguration.cs` (WebsiteUrl, APIUrl, SpectatorUrl, MultiplayerUrl, MetadataUrl, APIClientID/Secret) |
| OAuth2 flows | ppy/osu @ `88a1332` | `osu.Game/Online/API/OAuth.cs` (`AuthenticateWithLogin`, `AuthenticateWithRefresh`, `AccessTokenRequest*`) |
| Token JSON shape | ppy/osu @ `88a1332` | `osu.Game/Online/API/OAuthToken.cs` (`access_token`, `expires_in`, `refresh_token`) |
| OAuth error shape | ppy/osu @ `88a1332` | `OAuth.cs` `OAuthError` (`error`, `hint`, `message`) |
| API base URL | ppy/osu @ `88a1332` | `osu.Game/Online/API/APIRequest.cs` (`Uri => "{APIUrl}/api/v2/{Target}"`) |
| `GET /api/v2/me/{mode?}` | ppy/osu @ `88a1332`, ppy/osu-web @ `110e9d0` | `GetMeRequest.cs` (`Target => "me/{Ruleset?.ShortName}"`); `routes/web.php:615` (`Route::get('me/{mode?}', 'UsersController@me')`) |
| `/me` response shape | ppy/osu @ `88a1332` | `Responses/APIMe.cs`, `Responses/APIUser.cs` (JSON property names) |
| Realtime hubs | ppy/osu-server-spectator @ `69129dd` | `osu.Server.Spectator/Startup.cs` (`MapHub<SpectatorHub>("/spectator")`, `MultiplayerHub`, `MetadataHub`, `RefereeHub`; `AllowStatefulReconnects = true`) |
| Full-stack local testing | ppy/osu wiki | https://github.com/ppy/osu/wiki/Testing-web-server-full-stack-with-osu! |

## 1. Client initialization requirements

For an osu!lazer client to come online against a server, the following
must exist (in dependency order):

1. **Endpoint configuration** — the client must be pointed at the server
   (`EndpointConfiguration`: website URL, API URL, client ID/secret,
   spectator/multiplayer/metadata URLs). Official clients ship ppy's
   endpoints; alternative endpoints require a development build or
   configuration override (see the official full-stack testing guide).
2. **OAuth2 token endpoint** `POST {APIUrl}/oauth/token` — implemented by
   Nagoya v0.1.0 (password + refresh_token grants).
3. **API v2 identity** `GET {APIUrl}/api/v2/me/{ruleset?}` with
   `Authorization: Bearer <access_token>` — implemented subset in v0.1.0.
4. **Realtime hubs** (SignalR): `/spectator`, `/multiplayer`, `/metadata`,
   `/referee` — `/metadata` implemented in v0.4.0 (presence/status
   contracts; actual-client verified connection); the others answer an
   honest 404 (section 4).
5. **Remaining API v2 surface** — beatmaps/beatmapsets/scores/chat/
   friends implemented across v0.2.0–v0.4.0 (see
   [compatibility.md](../compatibility.md)); comments, forum, … not
   implemented.

## 2. OAuth2 token endpoint (implemented)

Request (form-encoded), per `OAuth.cs` `AccessTokenRequest.PrePerform`:

```text
POST /oauth/token
Content-Type: application/x-www-form-urlencoded

grant_type=password&client_id=...&client_secret=...&scope=*
&username=...&password=...
```

or

```text
grant_type=refresh_token&client_id=...&client_secret=...&scope=*
&refresh_token=...
```

Response (JSON), per `OAuthToken.cs`:

```json
{
  "access_token": "...",
  "token_type": "Bearer",
  "expires_in": 86400,
  "refresh_token": "..."
}
```

Errors (JSON), per `OAuthError`: `{"error": ..., "message": ..., "hint": ...}`
with HTTP 400 (`invalid_grant`, `invalid_request`, `unsupported_grant_type`)
or 429 (rate limited).

Nagoya notes:

- Tokens are Nagoya-issued opaque 256-bit random values; only SHA-256
  digests are persisted (ADR-0005). Refresh rotates both tokens; old
  tokens stop resolving immediately (integration-tested).
- `client_id`/`client_secret` are accepted but **not validated**: Nagoya
  is not the issuer of ppy's official client credentials, and validating
  them would require embedding ppy's secrets (prohibited,
  `docs/security.md`).
- lazer accounts use the `RawPassword` credential kind; stable accounts
  use `StableMd5Hex`. The kinds are enforced, never unified (ADR-0005) —
  a stable-registered account cannot log in through the lazer password
  grant (integration-tested).

## 3. `GET /api/v2/me/{ruleset?}` (implemented subset)

- Auth: `Authorization: Bearer <access_token>`; failures return 401 with
  `WWW-Authenticate: Bearer realm="nagoya"`.
- Ruleset segment uses lazer short names (`osu`, `taiko`, `fruits`,
  `mania`); unknown names return 404.
- Response: the `APIMe`/`APIUser` field subset Nagoya can honor honestly
  (`id`, `username`, `join_date`, `avatar_url`, `is_active`, `is_bot`,
  `is_online`, `is_supporter`, `support_level`, `pm_friends_only`,
  `session_verification_method`, `score_processing_notice_url`, minimal
  `statistics`). Omitted fields default client-side.
- Known gaps: `country_code` (geolocation not implemented),
  `statistics_rulesets` (no ranking data yet), achievements, ranks,
  kudosu, profile customization.
- v0.4.3 (`1a4b44b`): `GET /api/v2/users/lookup/?ids[]=…` and
  `GET /api/v2/users/?ids[]=…` (contract: ppy/osu @ `88a1332`
  `LookupUsersRequest`/`GetUsersRequest`, osu-web `UsersController@index`)
  authenticated Bearer; at most 50 unique positive IDs per request,
  malformed/excess `400`, unknown skipped, restricted omitted; returns
  the honest `APIUser` subset including `is_online` from shared presence.
  Actual Lazer dashboard “Currently online” resolved `labstable Online`
  in v0.4.3; integration test in `notifications_ws.rs`.

## 4. Realtime (SignalR) — metadata hub (v0.4.0) + spectator upload subset (v0.4.3)

ppy/osu-server-spectator @ `69129dd` `Startup.cs` maps four hubs with
stateful reconnects enabled:

| Hub path | Purpose | Status (v0.4.3) |
|---|---|---|
| `/spectator` | Spectator sessions, score processing, replay upload | **Replay-upload subset implemented** (`BeginPlaySessionV2`, `SendFrameDataV2`, `EndPlaySessionV2`); live spectating not implemented (`StartWatchingUser` returns explicit error) |
| `/multiplayer` | Lazer multiplayer rooms (playlist-based) | Not implemented — honest 404 on negotiate. REST room discovery/details implemented (v0.6.0, docs/protocol/multiplayer.md §4); realtime hub sync future work |
| `/metadata` | Beatmap metadata updates **and user presence** (`UserPresenceUpdated`/`FriendPresenceUpdated`) | **Implemented** (`nagoya-signalr` + gateway module; actual client connects) |
| `/referee` | Tournament referee tooling | Not implemented — honest 404 on negotiate |

**Actual-client evidence (2026-12-19/20)**: the pinned client negotiates
`POST /signalr/{hub}/negotiate?negotiateVersion=1` for spectator,
multiplayer and metadata at startup (observed via the lab TLS proxy).
The client registers **MessagePack protocol only**
(`ppy/osu` @ `88a1332` `HubClientConnector.cs`:
`builder.AddMessagePackProtocol(options => options.SerializerOptions =
SignalRUnionWorkaroundResolver.OPTIONS)` — no JSON protocol), with a
union-workaround resolver that serializes derived types (e.g.
`UserActivity.ChoosingBeatmap`) through their base type's formatter
(`[unionKey, object]` arrays; `SignalRWorkaroundTypes.BASE_TYPE_MAPPING`).

The metadata hub server contract is mapped from pinned
osu-server-spectator @ `69129dd` `Hubs/Metadata/MetadataHub.cs` +
`MetadataClientState.cs`:

- Client → server methods (all `InvokeAsync`, i.e. completions
  required): `GetChangesSince(queueId)` → `BeatmapUpdates`,
  `UpdateActivity(activity)`, `UpdateStatus(status)`,
  `BeginWatchingUserPresence()`, `EndWatchingUserPresence()`,
  `RefreshFriends()`, `BeginWatchingMultiplayerRoom(id)` → stats
  array, `EndWatchingMultiplayerRoom(id)`.
- Server → client events: `UserPresenceUpdated(userId, presence?)`,
  `FriendPresenceUpdated(userId, presence?)`,
  `DailyChallengeUpdated(info?)`, `BeatmapSetsUpdated(updates)`,
  `MultiplayerRoomScoreSet(event)`, `DisconnectRequested`,
  `ServerShuttingDown`.
- Semantics: on connect the server sends `DailyChallengeUpdated` and
  friend presences; `BeginWatchingUserPresence` replays all online
  users' presences to the caller then adds them to the watchers
  group; `UpdateStatus` always broadcasts (including offline, so
  others learn the user went offline); disconnect broadcasts
  `UserPresenceUpdated(userId, null)` for visible users.
- `UserPresence` = `{ activity: UserActivity?, status: UserStatus? }`
  (`Offline`/`DoNotDisturb`/`Online`); `ToUserPresence()` returns
  null for offline/null status (user appears offline).

**v0.4.0 implementation** (`nagoya-signalr` crate + the lazer gateway's
`signalr` module, ADR-0009): negotiate token issuance (single-use,
hub-scoped, bound to the authenticated user), JSON handshake,
VarInt-framed MessagePack invocation/completion messages with the
union-workaround resolver, WebSocket transport, keepalive/timeout
handling, bounded queues and message sizes, reconnection and
cancellation, and typed errors for unsupported operations. Wire
protocol covered by integration tests (`0ae9b3f`, `38f92fc`).
**Actual-client verified 2026-12-20**: the client connects
(`OnlineMetadataClient connected!`; proxy log negotiate 200 +
`websocket tunnel open /signalr/metadata?id=…`).
**v0.4.3 cross-client presence verified**: shared `PresenceService`
broadcasts are bridged into the metadata hub with bounded lag
resynchronization (`1a4b44b`, `MetadataRegistry::with_presence` /
`on_presence_event`); simultaneous actual Stable and Lazer clients saw
each other (Lazer dashboard `labstable Online`; Stable polling received
Lazer `USER_PRESENCE`/`USER_STATS` and chat), and both reconnected after
a server restart. Actual user lookup display uses
`GET /api/v2/users/lookup/?ids[]=…` (above). Unimplemented hubs answer
404 so clients retry harmlessly instead of speaking to a
half-implemented hub.

## 5. Score submission

Lazer submits solo scores through `POST /api/v2/beatmaps/{id}/solo/scores`
(token creation) followed by `PUT /api/v2/beatmaps/{id}/solo/scores/{token}`
(the SoloScore pipeline; ppy/osu `SoloScoreSubmissionInfo` /
`SubmitSoloScoreRequest`, osu-web `BeatmapsController@soloScores`).
Nagoya implements both since v0.2.0 and **verified the full chain with
the actual client in v0.4.0** (gameplay → token → submission → 200 →
PostgreSQL → PB + leaderboard rendered in the client; see
[verification/actual-client-report.md](../verification/actual-client-report.md)).
Replay upload (v0.4.3) is implemented on the SignalR `/spectator` hub:
`BeginPlaySessionV2(scoreToken, SpectatorState)`,
`SendFrameDataV2(scoreToken, FrameDataBundle)` and
`EndPlaySessionV2(scoreToken, SpectatedUserState)` decode the positional
MessagePack shapes (including the `DateTimeOffset` timestamp extension
of `FrameHeader.ReceivedTime`), accumulate bounded frames, serialize
legacy `.osr` with the lazer extension block and LZMA blocks, and attach
the blob through `ReplayService` after resolving the consumed score
token. `GET /api/v2/scores/{id}/download` serves the stored replay and
`has_replay` reflects durable attachment (ADR-0011/ADR-0014, see
[score-submission.md](score-submission.md)). Live spectating
(`StartWatchingUser` frame broadcast) is intentionally not implemented
in v0.4.3. Client-provided pp values are never trusted — pp is recomputed
server-side (`nagoya-performance` with rosu-pp).

**v0.4.3 actual-client replay evidence**: the lab Lazer client uploaded
scores 237 (91011) and 238 (92011) with bounded frames (`bytes=13317
frames=1208`, `bytes=9928 frames=1112`), persisted as `stable_osr`;
a fresh client home downloaded score 238 via
`GET /api/v2/scores/238/download` (F1 `DownloadReplayRequest` → 200)
and played it in `ReplayPlayer` (`Watching lablazer play …`). See
[verification/actual-client-report.md](../verification/actual-client-report.md).

**v0.4.1 additions** (`9eac507`, `0b9f1cd`): accuracy is recomputed
server-side from the submitted `statistics` + `maximum_statistics`
with pinned ruleset-specific judgement weights (see
[score-submission.md](score-submission.md)); the actual client was
confirmed submitting `maximum_statistics`, and its submission was
stored `server_computed` + competitive. Pending score tokens are
PostgreSQL-backed with explicit lifecycle states — a token created
before a server restart submits successfully afterwards (verified
live 2026-12-20), retries are idempotent, expired tokens answer 404.

## 6. Beatmap discovery (v0.4.0)

The actual client discovers and imports beatmaps through:

- `GET /api/v2/beatmapsets/search` — searching/browsing (ppy/osu
  `GetBeatmapSetSearchRequest`; category/featured-artist filters honored
  honestly, `7316156`). Sort orders backed by stored metadata are honored
  honestly (`title`, `artist`, `creator`, `difficulty`, `ranked`,
  `updated`, plus default/`relevance`); orderings without stored data
  (`rating`, `plays`, `favourites`, `nominations`) fail closed with an
  empty result list instead of silently returning unsorted data.
- `GET /api/v2/beatmapsets/{id}` — set details; the response emits the
  field subset Nagoya can honor: difficulty attributes (`drain`/`cs`/
  `accuracy`/`ar`, parsed from the .osu `[Difficulty]` section),
  content statistics (`bpm`, `hit_length`, `total_length`, object
  counts, derived from the .osu body), `submitted_date`/`ranked_date`
  (operator-declared), tags as a space-joined string (`fc92354`).
  Non-nullable client fields are emitted with real values or omitted —
  never fabricated (`4d912b7`, `1213b80`, `15b0478`; actual-client
  evidence 2026-12-20: panels rendered 0s / "vor 2027 Jahren" before).
- `GET /api/v2/beatmapsets/{id}/download` — the .osz archive; checksums
  are derived from the served bytes so the client's verification matches
  what the score pipeline validates.
- `GET /api/v2/beatmaps/lookup?checksum=…|id=…` — import-time metadata
  resolution (`APIBeatmapMetadataSource.TryLookup`); without it imported
  difficulties keep no online ID and no score token is requested
  (actual-client evidence 2026-12-20, fixed in `d1d517c`).
- `GET /api/v2/beatmaps?ids[]=…` — batch lookup (up to 50 IDs,
  `GetBeatmapsRequest` / `GetBeatmapsResponse`; osu-web
  `BeatmapsController@index`), returning `{"beatmaps": [...]}` with
  nested beatmapset metadata (v0.7.0 follow-up; needed for multiplayer
  room/playlist beatmap rendering).
- `GET /api/v2/beatmaps/{id}/scores` — leaderboards (`type=global` etc.);
  rendered in the actual client after submission (v0.4.0). Read-only
  authentication accepts a bearer token or the first-party web
  platform's `nagoya_session` HttpOnly cookie (`web_auth::resolve_auth`,
  no CSRF requirement for a safe GET). The viewer's personal best is
  returned as `user_score` when present; no new response fields or
  shape changes are introduced for game clients.

Content source: the operator-configured local provider
(`NAGOYA_BEATMAP_PROVIDER=local`, `NAGOYA_BEATMAPS_DIR`) serves the
operator's own authorized content; the official API provider mirrors
upstream metadata with operator credentials. Nagoya ships no beatmap
content.

## Chat, friends and blocks (v0.3.0, realtime corrected v0.3.1, mark-as-read v0.4.1)

The verified lazer social contracts (chat channels, messages, updates,
private conversations, friends, blocks) are specified in
[chat.md](chat.md) — evidenced against ppy/osu @ `88a1332` request
classes and ppy/osu-web @ `110e9d0` routes/transformers.

**Realtime transport (corrected 2026-12-19 with actual-client
evidence)**: lazer chat realtime does **not** use SignalR and is not
pure REST polling either. The client connects a single
**notifications WebSocket** to the `notification_endpoint` URL from
`GET /api/v2/notifications` (`WebSocketNotificationsClientConnector`,
Bearer token in the upgrade request), sends `chat.start`/`chat.end`
`SocketMessage` events, and receives `chat.message.new`
(`NewChatMessageData`: `messages` plus a mandatory `users` array the
client uses to resolve every sender), `chat.channel.join` and
`chat.channel.part`. REST endpoints remain the catch-up/history path
(`GET /api/v2/chat/updates`, channel message history). Nagoya
implements this socket at `/api/v2/notifications/ws` (v0.3.1,
commit `b8ff8af`), translating the shared `nagoya-social` event
stream; REST joins push `chat.channel.join` (commit `bd19fb7`).

**v0.4.1**: `PUT /api/v2/chat/channels/{id}/mark-as-read/{message}`
is implemented (`37df6bc`, migration 0010) — 204 + persisted
per-channel read state (`channel_members.last_read_message_id`),
path user must be the caller. Verified live via REST.
**v0.4.3** (`4ab8f45`): shared channel read state is exposed in chat
JSON as top-level `last_read_id`/`last_message_id` and
`current_user_attributes.last_read_id`; sending a message marks the
sender read. Actual Lazer-authored message 15 persisted sender
`last_read_message_id=15`; Stable `/web/osu-markasread.php` writes the
same shared state (integration-tested).

## 7. In-app experience endpoints (v0.5.0)

Full audit with the capability matrix: `docs/research/lazer/in-app-audit.md`.
All endpoints below are **integration-tested** (synthetic client) and
the observed actual-client journeys are recorded in
`docs/verification/v0.5.0-in-app.md` (`verify/v0.5.0`, 2026-12-21).

### User profiles — `GET /api/v2/users/{user}/{mode?}`

Contract: ppy/osu @ `88a1332` `GetUserRequest`
(`users/{Lookup}/{Ruleset?.ShortName}?key={id|username}`, `@`-prefix
username) + `APIUser`; ppy/osu-web @ `110e9d0` `UsersController@show`.
Public; restricted accounts answer 404 (treated as nonexistent). With
no ruleset the pinned client targets `users/{id}/?key=id` with a
trailing slash (supported by both `/api/v2/users/{user}` and
`/api/v2/users/{user}/`). The response carries the honored `APIUser`
subset plus `statistics`, `statistics_rulesets`, real
`profile_order` (only implemented sections: `top_ranks`, `historical`),
and ruleset-scoped real `scores_best_count`/`scores_first_count`/
`scores_recent_count`/`scores_pinned_count` from the listing queries.
Fields Nagoya does not store (hit counts, level, rank history, country)
are **omitted** — never fabricated. Actual-client note:
`profile_order` is required for the client to create profile sections;
omitting unavailable sections avoids broken panels and null-field
dereferences.

### User search — `GET /api/v2/search?mode=user&query=…`

Contract: `SearchUsersRequest` + `SearchUsersResponse`; osu-web
`HomeController@search` → `AllSearch::toJson` (`{user: {data, total}}`;
Nagoya also emits the top-level `total`). Deterministic ordering:
exact match, then prefix, then substring matches, each by username
(case-insensitive) then ID. Restricted accounts excluded. Empty query
matches nothing. Other modes answer an honest empty result.

### Per-user score listings — `GET /api/v2/users/{user}/scores/{type}`

Contract: `GetUserScoresRequest` (`ScoreType`: best/firsts/recent/
pinned) returning a bare JSON array of `SoloScoreInfo`; osu-web
`UsersController@scores` (`json_collection` with `beatmap`,
`beatmapset`, `user` includes). Parameters: `mode`, `offset`, `limit`
(`PaginatedAPIRequest`), `include_fails`. Semantics over the
(ruleset, Vanilla, Lazer) bucket:

- `best` — the user's best competitive score per beatmap, ordered by
  the category policy.
- `recent` — all accepted scores newest first (`submitted_at DESC, id
  DESC`); failed plays only with `include_fails=1`.
- `firsts` — the user's best score per beatmap currently at
  leaderboard position 1.
- `pinned` — the user's pin rows in display order.

### Global rankings — `GET /api/v2/rankings/{mode}/{type}`

Contract: `GetRankingsRequest` (`rankings/{ruleset}/{type}`, `page`
parameter; osu-web also reads `cursor[page]`); osu-web
`RankingController@index` (page size 50, `{ranking, total, cursor:
{page}}`). `performance` sorts by weighted pp, `score` by ranked
score; both consider players with a weighted pp total (osu-web's
`rank_score > 0` filter). The `country` *ranking type* (and
charts/kudosu/team) answers 404 — Nagoya stores no country-vs-country
aggregation, spotlight, kudosu or team data; `filter=`/`variant=`
answer 400 (fail closed).

**Country filter (v0.9.0, pushdown v0.9.1):** `?country=XX` filters
the performance/score rankings to users who selected that ISO 3166-1
alpha-2 code (optional, user-controlled via `PUT /api/v2/auth/country`;
never inferred from IP — no mandatory geolocation). Invalid codes
answer 400. Semantics:

- The filter is evaluated in the storage query (join against the
  stored user record), so `total`, pagination (`page`/`cursor[page]`)
  and ordering are computed **within the filtered set** — page 2
  continues after the last matching user of page 1, not after global
  offset 50.
- Entries keep their stored `global_rank` (their position in the
  unfiltered global ranking); when the filter is active each entry
  also carries `country_rank`, the 1-based position within the
  country-filtered ordering (`(page-1)*50 + index + 1`).
- Restricted users are excluded from country-filtered rankings
  (ADR-0008: treated as nonexistent).
- Persistence: migration 0018 (`users.country_code` + format CHECK +
  partial index).

### Score details — `GET /api/v2/scores/{score}`

Contract: osu-web `ScoresController@show` (bearer; visible users
only — restricted owners answer 404). Response: the current score
format plus `user`, `beatmap`, `beatmapset` includes (provider
failures omit the include honestly) and `rank_global` — the score's
real position on its own beatmap leaderboard. Actual-client note: the
pinned client renders score details from embedded leaderboard/profile
score objects and does not call this endpoint; the endpoint is
integration/direct-HTTP verified.

### Score pins — `PUT/DELETE /api/v2/score-pins/{score}`

Contract: osu-web `ScorePinsController@store`/`@destroy`. `PUT`: 204
No Content (idempotent), 422 unknown score, 403 foreign score
(`priv_check('ScorePin', …)`). `DELETE`: 204 scoped to the caller's
own pins. `current_user_attributes.pin` in score JSON reflects the
viewer's real pin state for their own scores. Persistence: migration
0011 `score_pins`.

### Beatmapset favourites

- `POST /api/v2/beatmapsets/{id}/favourites` — contract:
  `PostBeatmapFavouriteRequest` (POST parameter
  `action=favourite|unfavourite`, any honored content type); osu-web
  `Beatmapsets\FavouritesController@store`. Bearer required; unknown
  set → 404 (validated against the configured provider); invalid
  action → 400; response `{favourite_count}` from real rows.
- `GET /api/v2/me/beatmapset-favourites` — contract:
  `GetMyFavouriteBeatmapSetsRequest`; osu-web
  `Account\BeatmapsetFavouritesController@index`
  (`{beatmapset_ids: [...]}`).
- Search filter `s=favourites` passes the caller's favourite set IDs
  via `BeatmapSearchQuery::set_ids`; without an authenticated viewer
  it fails closed (empty result). `has_favourited` /
  `favourite_count` in set JSON reflect real marks.
- Persistence: migration 0011 `beatmapset_favourites`; service:
  `nagoya-core::FavouriteService` (restricted-user policy enforced).

### Multiplayer rooms — `GET /api/v2/rooms`, `GET /api/v2/rooms/{id}`

Contract: osu-web `Multiplayer\RoomsController@index/@show` (bare array
at the current API version; direct room object for show). Public with
an optional viewer (bearer token or the web platform's
`nagoya_session` HTTP-only cookie on read-only discovery/details);
anonymous callers see public rooms, while a viewer personalizes
private-room visibility. Since v0.6.0 the endpoints are backed by the shared
`nagoya-multiplayer` service: discovery with `mode`/`status` filters
(fail-closed on unknown values), details, private rooms hidden from
non-participants. JSON shape per ppy/osu @ `88a1332` `Room.cs` and
osu-web `RoomTransformer` + multiplayer_rooms enum values; documented
deviations (empty `playlist`, omitted `channel_id`, open-ended rooms,
`type` from team mode) in `docs/protocol/multiplayer.md` §4. The
SignalR multiplayer hub remains an honest 404 (realtime sync not
implemented).

### Beatmap provider chain (operator-facing)

`NAGOYA_BEATMAP_PROVIDERS` configures a priority-ordered
`nagoya_beatmaps::ProviderChain` (members: `local`, `official`,
`mock`); see `docs/self-hosting.md`. Chain semantics: first `Ok`
wins; `Unknown` falls through to lower-priority members; any
`Unavailable` (including per-attempt timeout) wins over `Unknown`
when no member succeeds. Downloads are bounded; the local provider
re-verifies difficulty MD5s at serve time.

## 8. Web platform foundation endpoints (v0.8.0, ADR-0020)

These endpoints serve the first-party web platform (`web/`) and
operators. Unlike sections 1–7 they are **Nagoya-defined contracts**
(no osu-web equivalent exists for several); they follow the gateway
conventions: typed JSON, consistent `{"error": "<message>"}` error
shape, bounded inputs, rate limiting on writes. The machine-readable
document is served at `GET /api/v2/openapi.json` (curated OpenAPI
3.0.3 built from typed Rust data).

### Server status — `GET /api/v2/status` (public)

```json
{
  "version": "0.4.2",
  "online_users": 3,
  "uptime_seconds": 1234,
  "time": "2026-12-24T02:33:42Z",
  "storage": "postgresql"
}
```

`online_users` is the shared presence count across both gateways;
`storage` is omitted when unconfigured. No authentication, no private
data.

### Health and readiness — `GET /health`, `GET /ready` (server-level)

Plain-text probes registered by `nagoya-server` (not the gateways).
`/health` answers `200 ok` while the process serves HTTP (liveness).
`/ready` pings the storage backend (real `SELECT 1` on PostgreSQL;
in-memory storage is always ready) and answers `200 ready` or
`503 not ready: storage unreachable` — the process stays alive so
orchestrators can observe the transition.

### Registration — `POST /api/v2/users` (public, rate-limited)

Nagoya-defined contract on the existing users path (disjoint method
from the GET batch lookup). Request `{"username": "…", "password":
"…"}` (JSON); responses: `201 {"id": …, "username": …}`, `400`
malformed body, `422` validation failure (username rules per domain;
password minimum 8 characters), `409` duplicate username, `403`
registration disabled (`NAGOYA_REGISTRATION_ENABLED=false`), `429`
rate limited (per client IP; burst 5, sustained 1/20 s, bounded key
map). Accounts are created with the `RawPassword` credential kind
(ADR-0005): they log in via the web platform and the lazer OAuth
password grant; osu!stable login requires operator-provisioned
stable-MD5 accounts (`nagoya create-user --kind stable-md5-hex`).

### News — `GET /api/v2/news`, `GET /api/v2/news/{id}` (v0.8.0)

Operator-published announcements (migration 0017 `news_posts`;
`nagoya publish-news` requires an acting moderator). The listing
keeps the pinned client's `GetNewsResponse` shape (`news_posts`,
`news_sidebar` with `current_year`/`news_posts`/`years`, `cursor`,
`search`) with these **documented deviations** from osu-web:

- The cursor is a Nagoya-defined `{"published_at": …, "id": …}`
  object, honored via `cursor[published_at]` / `cursor[id]` query
  parameters (osu-web uses an opaque cursor string). Emitted only
  when more pages exist.
- `limit` defaults to 12, clamped 1..=21 (osu-web bounds); `year`
  filters by UTC publish year; the sidebar is capped at 64 posts.
- `preview` is derived from the stored markdown body (first 255
  characters); `edit_url` / `first_image` are omitted (no wiki or
  image integration) rather than fabricated.
- `GET /api/v2/news/{id}` returns the post fields plus
  `content_markdown` (the stored markdown); the HTML `content` and
  `navigation` includes are not produced (no HTML pipeline).
- Without a news service attached, the listing answers the pre-v0.8.0
  honest empty shape (actual-client verified with the pinned client).

### Web session cookie on read-only client endpoints (web UI overhaul)

The first-party web frontend authenticates with the HttpOnly
`nagoya_session` cookie. Read-only game-client endpoints that need an
optional or required viewer (`GET /api/v2/beatmaps/{id}/scores`, room
discovery/details/leaderboard/events) accept that cookie as an
alternative to `Authorization: Bearer` through
`web_auth::resolve_optional_session` / `resolve_auth`. Bearer tokens
keep precedence, invalid cookies resolve as anonymous where the viewer
is optional (401 where authentication is required), and safe GET
requests need no CSRF token. State-changing client endpoints
(submissions, joins, closes, pins) still require bearer/CSRF-protected
web endpoints — no auth weakening is introduced for mutations.

### Reports — `POST /api/v2/reports` (v0.8.0, bearer required)

Client contract per ppy/osu-web @ `110e9d0` `ReportsController@store`
and ppy/osu @ `88a1332` `ChatReportRequest` / `UserReportRequest`:
parameters `reportable_type` (`user` | `message`), `reportable_id`,
`reason`, `comments` (query or body; the client sends POST body
parameters). `204` on success; `404` for unknown reportable types
and unknown targets; `422` for missing/malformed parameters; `403`
for self-reports. `reportable_type=message` resolves the message
author via the `find_message_by_id` storage port and records the
message ID. **Deviation:** Nagoya's report model stores a single
reason text, so non-empty `comments` are appended to the reason
separated by a blank line. Rate limiting is per reporter in the
shared social service.

## 9. Media, community and profile capabilities (v0.10.0)

All endpoints in this section are **Nagoya-defined web contracts** unless
marked as additive fields on an existing client contract. JSON errors use
`{"error": "<message>"}`. Machine-readable definitions are in
`GET /api/v2/openapi.json`. Auth is bearer or the HttpOnly web session
cookie unless noted; cookie-authenticated state-changing requests require
`X-CSRF-Token` (double-submit `nagoya_csrf` cookie).

### 9.1 Media storage and delivery

Architecture: ADR-0021. `MediaService` validates decoded image information,
strips metadata by re-encoding, resizes/generates thumbnails, stores typed
metadata (migration `0019_media.sql`) and blob bytes in the configured
filesystem store (`NAGOYA_MEDIA_DIR`). Storage keys are derived only from
server-assigned numeric media IDs (`{id}/original.{jpg|png}`,
`{id}/thumb.{jpg|png}`); client filenames are never used.

| Method | Path | Auth | Purpose |
|---|---|---|---|
| GET | `/api/v2/media/{id}/{variant}` | public | Deliver immutable `original` or `thumb` (JPEG/PNG) |
| POST | `/api/v2/auth/avatar` | own user (bearer/cookie+CSRF) | Upload/replace avatar (`multipart` field `file`) |
| DELETE | `/api/v2/auth/avatar` | own user | Remove avatar, restore initials fallback |
| POST | `/api/v2/auth/profile-cover` | own user | Upload/replace profile cover (`file`) |
| DELETE | `/api/v2/auth/profile-cover` | own user | Remove cover, restore gradient fallback |
| POST | `/api/v2/mod/beatmapsets/{set_id}/cover` | moderator + CSRF | Upload/replace beatmap cover (`file` image or `archive` `.osz`/zip) |
| DELETE | `/api/v2/mod/beatmapsets/{set_id}/cover` | moderator + CSRF | Remove beatmap cover |

Upload rules and limits:

- Accepted input: JPEG, PNG, WebP. Output is always normalized JPEG (opaque)
  or PNG (alpha); SVG/GIF/BMP/other formats are rejected (`415`), corrupt
  images `422`.
- Default upload/archive bound: 8 MiB (`NAGOYA_MEDIA_MAX_UPLOAD_BYTES`);
  decoded source limit 24,000,000 pixels (`NAGOYA_MEDIA_MAX_SOURCE_PIXELS`)
  and 8192 px side. Per-kind stored/thumbnail bounds: avatar 512×512 / 128;
  profile cover & news artwork 1600×1200 / 640; beatmap cover 1024×1024 /
  256.
- Re-encoding strips EXIF/GPS and all embedded metadata.
- `.osz`/zip extraction is in-memory and bounded: max 512 entries, max 8 MiB
  per entry, upload bound enforced; traversal/absolute/backslash/drive/NUL
  names reject the archive (`422`). No remote URL fetching exists.
- Responses: avatar upload returns `{avatar_url: "/api/v2/media/{id}/thumb",
  media: MediaAsset}`; profile cover returns
  `{profile_cover_url: "/api/v2/media/{id}/original", media}`; beatmap cover
  returns `{beatmapset_id, covers, media}`; news artwork returns
  `{post, artwork_url, artwork_thumb_url, media}`. `MediaAsset` fields:
  `id`, `kind` (`avatar`/`profile_cover`/`beatmap_cover`/`news_artwork`),
  `format` (`jpeg`/`png`), `width`, `height`, `byte_size`, `url`,
  `thumb_url`.
- `DELETE` returns `{avatar_url: null}` / `{profile_cover_url: null}` /
  `{beatmapset_id, covers: null}` / `{post, artwork_url: null,
  artwork_thumb_url: null}`.
- Replacement/removal deletes the previous asset only when no references
  remain; the maintenance task sweeps unreferenced assets older than
  `NAGOYA_MEDIA_ORPHAN_GRACE_SECS` (default 3600 s).
- Media GET returns `Content-Type: image/jpeg|image/png`, `Cache-Control:
  public, max-age=31536000, immutable`, `ETag`, `X-Content-Type-Options:
  nosniff`, and `304` when `If-None-Match` matches. Unknown IDs/variants
  return `404`; media unconfigured returns `503` for uploads and `404` for
  retrieval.

Additive JSON changes: user compact/profile objects return
`avatar_url: "/api/v2/media/{id}/thumb"` when an avatar was uploaded (the
legacy `https://a.ppy.sh/{id}` placeholder remains only when none exists)
and `cover.url`/`cover.id` for uploaded profile covers. Beatmapset objects
gain `covers` (`cover`, `cover@2x` original; `card`, `card@2x`, `list`,
`slimcover`, `slimcover@2x` thumb) in search, details, batch lookup, score
includes and room events when cover artwork exists. Existing fields keep
their names/shapes.

Local beatmap artwork import: when `NAGOYA_MEDIA_DIR` and
`NAGOYA_BEATMAPS_DIR` are configured, startup scans numeric set directories
for `cover.{jpg,jpeg,png,webp}` or `cover.osz` and imports missing covers
through the media service. Existing covers are not overwritten. Only
operator-supplied, authorized files are read; the server does not scrape or
fetch remote artwork.

### 9.2 Statistics and rank history

Profile statistics (`GET /api/v2/users/{user}/{mode?}`) remain the same
object with additive fields:

```json
{
  "statistics": {
    "global_rank": 7,
    "country_rank": 2,
    "pp": 82.21,
    "ranked_score": 3737239,
    "total_score": 3737239,
    "play_count": 4,
    "accuracy": 0.99037,
    "grade_counts": {"ss": 3, "s": 0, "a": 1, "b": 0, "c": 0, "d": 0, "f": 0},
    "maximum_combo": 62
  }
}
```

- `grade_counts` aggregates **all** stored scores in the
  `(ruleset, Vanilla, Lazer)` bucket, normalized `ss` (X/XH), `s` (S/SH),
  `a`, `b`, `c`, `d`, `f` (F/N); it is not a best/recent-sample estimate.
- `maximum_combo` is the maximum stored combo in that bucket (omitted when
  no scores exist); `country_rank` is the 1-based position within the
  player's selected country using the same restricted-exclusion and
  weighted-pp ordering as `?country=XX` rankings (omitted when the player
  has no country or is unranked/restricted). `play_count`, accuracy,
  ranked/total score remain the statistics-bucket values; lifetime play
  time is not stored and is omitted rather than zero-filled.

Rank history: `GET /api/v2/users/{user}/rank-history/{mode}` (public;
`mode` is `osu|taiko|fruits|mania`; unknown ruleset `404`; restricted
profiles `404`). Query `since` (unix seconds) and `limit` (1..=1000,
default 365) bound the result; points are chronological (oldest first):

```json
{
  "user_id": 15,
  "ruleset": "osu",
  "category": "vanilla",
  "partition": "lazer",
  "points": [
    {"recorded_at": 1798191477, "global_rank": 1, "pp": 116.95,
     "ranked_score": 3745432, "accuracy": 99.25}
  ]
}
```

Snapshots are recorded periodically by the server (first tick at startup;
`NAGOYA_RANK_HISTORY_INTERVAL_SECS`, default 3600 s, minimum 60 s) for
ranked (`weighted_pp > 0`) Vanilla/Lazer players of each ruleset, excluding
restricted accounts before rank assignment. Migration
`0020_rank_history.sql` uses the composite primary key
`(user_id, ruleset, category, partition, recorded_at)` for idempotency and
indexes the per-user query; rows older than
`NAGOYA_RANK_HISTORY_RETENTION_DAYS` (default 365) are pruned each
snapshot. History starts when collection begins; earlier periods are never
backfilled or fabricated. Empty results return `200` with `points: []`.

### 9.3 Notifications and relationships for web sessions

Existing notification endpoints now accept web cookie sessions as well as
bearer tokens: `GET /api/v2/notifications` returns the existing bundle
(`has_more`, `notifications`, `unread_count`, optional
`notification_endpoint`); `POST /api/v2/notifications/mark-read` accepts
`{"ids": [...]}` to mark specific rows or `{}` to mark all, and requires
`X-CSRF-Token` for cookie auth (`204` on success). The bundle remains the
same persistence/service used by lazer; no second notification store was
added. Web clients refresh on open/focus and poll every 30 seconds; the
lazer notifications WebSocket is unchanged.

Existing friends/blocks endpoints accept cookie auth and require CSRF on
mutations (`GET/POST /api/v2/friends`, `DELETE /api/v2/friends/{id}`,
`GET/POST /api/v2/blocks`, `DELETE /api/v2/blocks/{id}`). New Nagoya-defined
mute endpoints expose the existing service relationship:

| Method | Path | Auth | Purpose |
|---|---|---|---|
| GET | `/api/v2/mutes` | user | List muted relations (`{target_id, relation_type:"mute", mutual:false}`) |
| POST | `/api/v2/mutes?target={id}` | user + CSRF | Mute a player's channel messages (`{user_relation: …}`) |
| DELETE | `/api/v2/mutes/{id}` | user + CSRF | Unmute (`204`, `404` when absent) |

The friends page uses these endpoints plus `GET /api/v2/search?mode=user`
(query values are now URL-decoded). Blocks prevent direct messages and
friend requests; mutes only filter that player's channel messages for the
muter. Per-user profile privacy and notification preference toggles are
not implemented yet; the UI states this honestly.

### 9.4 Multiplayer web details and match history

- `GET /api/v2/rooms/{id}` keeps the existing room JSON and adds
  `participants` on room details: array of
  `{user_id, username, user, slot, readiness, team, mods, connected}` for
  non-restricted participants. Public rooms expose the roster to
  authenticated and anonymous viewers; private-room visibility is
  unchanged (404 to non-participants/anonymous). Empty/zero legacy mod
  values are emitted as `mods: []`.
- `GET /api/v2/rooms/{id}/matches` (public for public rooms; private-room
  rules apply; `404` when unknown/private-hidden) returns
  `{matches: [...]}` from the existing durable match-result repository,
  newest first, bounded to 20. Each item includes `id`, `room_id`,
  `room_name`, `ruleset`, `beatmap_id`, `team_mode`, `win_condition`,
  `started_at`, `ended_at`, and `entries` with
  `user_id`, `user` (compact user or null when restricted/unknown), `slot`,
  `team`, `placement`, `readiness`, `mods`, and optional `score`
  (`total_score`, `accuracy`, `max_combo`, `combo`, `misses`). Honest empty
  list when no matches exist; no fabricated entries. Playlist rooms can
  still answer `422` on the legacy realtime-only `/events` route while
  `/matches` returns durable results.

### 9.5 News management and artwork

Public news JSON keeps the existing shape and adds `artwork_url` and
`artwork_thumb_url` on posts with attached artwork (omitted otherwise).
Moderator-only management endpoints (server-side moderator privilege;
cookie writes require CSRF):

| Method | Path | Purpose |
|---|---|---|
| GET | `/api/v2/mod/news?limit=&before_published_at=&before_id=` | List all posts including drafts (each with `body`, `visible`, `status`) |
| POST | `/api/v2/mod/news` | Create draft or published post: JSON `{title, slug?, body, visible}`; slug auto-generated from title when omitted; `201`; duplicate slug `409` |
| PUT | `/api/v2/mod/news/{id}` | Edit content/slug/visibility: JSON `{title, slug, body, visible}`; publishing a draft sets `published_at` to now, editing a published post preserves publish time |
| DELETE | `/api/v2/mod/news/{id}` | Delete post (`204`); unreferenced artwork is cleaned up |
| POST | `/api/v2/mod/news/{id}/artwork` | Upload/replace artwork (`multipart` field `file`, JPEG/PNG/WebP; up to 1600×1200 + 640px thumb; metadata stripped) |
| DELETE | `/api/v2/mod/news/{id}/artwork` | Remove artwork |

Drafts (`visible: false`) are excluded from public `/api/v2/news` and
year-sidebar listings but remain available to moderators. The existing
`nagoya publish-news` CLI and `NewNewsPost` publish path remain compatible.
Bodies remain stored Markdown; the web renderer escapes HTML first and
supports only a fixed safe subset (headings, paragraphs, lists,
blockquotes, fenced code, inline code, bold/italic, and http(s)/relative
links with `rel="nofollow noopener noreferrer"`). No server-side HTML
pipeline exists.

## 10. Community operations and realtime (v0.11.0, ADR-0022)

All endpoints in this section are **Nagoya extensions** — no upstream
osu! client uses them. Existing Stable/Lazer wire contracts are
unchanged, and default configurations preserve pre-v0.11.0 behavior
exactly.

### 10.1 Browser realtime socket — `GET /api/v2/realtime/ws`

WebSocket upgrade for the first-party web frontend. Authentication is
resolved **before** the upgrade (HttpOnly `nagoya_session` cookie or
`Authorization: Bearer`; unauthenticated clients receive a plain 401;
credentials never appear in URL query parameters). Origin validation
is strict: with `NAGOYA_WEB_ORIGINS` set, only the listed origins
pass; otherwise only same-host origins (scheme://host matching the
`Host` header) pass; requests without an `Origin` header are governed
by authentication alone.

Frames are JSON text messages `{"event": string, "data": object}`:

| Event | Data | Meaning |
|---|---|---|
| `snapshot` | `{unread_count, server_time}` | Sent once on connect; authoritative starting state |
| `notification.new` | notification fields | A persistent notification was created |
| `notifications.read` | `{ids, unread_count}` | Notifications were marked read (empty `ids` = all) |
| `notifications.count` | `{unread_count}` | Authoritative unread count after a notification batch |
| `friend.added` | `{user_id, username}` | The user added a friend |
| `friend.removed` | `{user_id}` | The user removed a friend |
| `presence` | `{user_id, online}` | A friend came online / went offline (presence-visibility filtered) |
| `room.*` | `{room_id, ...}` | Multiplayer room participant/lifecycle hints (`player_joined`, `player_left`, `host_changed`, `updated`, `closed`, `match_started`, `match_completed`, `match_aborted`, `returned_to_lobby`, `invited`, `kicked`) |

Events are **hints**: the REST API remains authoritative and clients
must reconcile after reconnecting (the frontend manager emits a
synthetic `reconnected` event for this). Transport hardening:
heartbeat pings (30s) with stale-peer close (75s without inbound
frames), session revalidation every 60s (revoked/expired sessions
receive close code **4001**), per-send timeout (10s) against slow
consumers, bounded source outboxes (drop-oldest), and graceful
shutdown close (**1001**). Events reuse the shared nagoya-social /
nagoya-multiplayer per-session outboxes and the PresenceService
broadcast; authorization (blocks, privacy, restricted users,
private-room membership) is enforced by those services at delivery
time. Timing is configurable in tests via
`LazerGatewayState::with_realtime_config`.

### 10.2 Notification & privacy preferences

| Method | Path | Purpose |
|---|---|---|
| GET | `/api/v2/auth/preferences` | Current user's preferences (behavior-preserving defaults when no row exists) |
| PUT | `/api/v2/auth/preferences` | Partial update; validated enums (422 on invalid values/unknown fields); CSRF-protected for cookie auth |

Fields: `notify_private_messages`, `notify_mentions`,
`notify_social` (booleans, default true); `profile_visibility`
(`public`/`friends`/`private`, default `public`);
`presence_visibility` (`public`/`friends`/`hidden`, default
`public`); `pm_permissions` (`everyone`/`friends`/`none`, default
`friends` — matches the pre-v0.11.0 friend-only DM default);
`invite_permissions` (`everyone`/`friends`/`none`, default
`everyone` — matches the pre-v0.11.0 invite behavior).

Enforcement matrix (v0.11.0):

| Surface | Preference | Behavior |
|---|---|---|
| Notification generation (`notify_user`) | category booleans | Disabled categories are never generated (no row, no realtime event) |
| Direct messages | `pm_permissions` | `none` refuses; `friends` requires friendship; the operator's global `pm_friends_only` remains a floor |
| Multiplayer invites | `invite_permissions` | Evaluated over the friendship graph via the `InvitePolicy` port |
| Profile `GET /api/v2/users/{user}` | `profile_visibility` | Hidden profiles answer 404 (like restricted accounts); moderators and self always allowed |
| User search | `profile_visibility` | Non-visible profiles are excluded from results |
| Presence (`is_online`, realtime `presence`) | `presence_visibility` | `hidden` shows offline to everyone else; `friends` requires friendship; self always sees own state; surfaces without viewer context (rankings, room rosters) apply it conservatively |

Known limitation: Bancho packet-level presence broadcast is unchanged
in v0.11.0 (default `public` preserves existing client behavior); a
generic-target audit schema for non-user moderation events (news,
beatmap artwork) is deferred to v0.12.0.

### 10.3 Media quotas and operator visibility

| Method | Path | Purpose |
|---|---|---|
| GET | `/api/v2/auth/media-usage` | Own stored asset count/bytes against the configured per-user limits |
| GET | `/api/v2/mod/media/usage` | Moderator: global usage, configured limits, heaviest owners (no filesystem paths) |
| POST | `/api/v2/mod/media/cleanup` | Moderator: bounded orphan sweep (referenced assets are never deleted); CSRF-protected |

Limits (env): `NAGOYA_MEDIA_PER_USER_BYTES` (64 MiB),
`NAGOYA_MEDIA_GLOBAL_BYTES` (8 GiB),
`NAGOYA_MEDIA_UPLOADS_PER_MINUTE` (12),
`NAGOYA_MEDIA_MAX_CONCURRENT_PROCESSING` (2). Uploads serialize per
owner (striped locks) so quota check-and-commit is atomic under
concurrency; decoding runs on blocking threads behind a semaphore.
New error responses: `429` rate limited, `507` quota exceeded.

### 10.4 Moderation operations

- Report resolution/dismissal records audit actions
  (`report_resolved` / `report_dismissed`) against the reported user
  with the bounded moderator note as context.
- `POST /api/v2/mod/reports/bulk-resolve` — body
  `{ids: [<=50], status: resolved|dismissed, note}`; each item
  resolves through the single-report path (including its audit
  record); the response reports `requested`/`succeeded`/`failed` and
  per-item `results` honestly — partial success is never presented as
  complete success. Moderator only; CSRF-protected for cookie auth.
