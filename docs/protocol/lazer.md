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

## 4. Realtime (SignalR) — metadata hub (v0.4.0) + spectator upload subset (v0.4.3)

ppy/osu-server-spectator @ `69129dd` `Startup.cs` maps four hubs with
stateful reconnects enabled:

| Hub path | Purpose | Status (v0.4.3) |
|---|---|---|
| `/spectator` | Spectator sessions, score processing, replay upload | **Replay-upload subset implemented** (`BeginPlaySessionV2`, `SendFrameDataV2`, `EndPlaySessionV2`); live spectating not implemented (`StartWatchingUser` returns explicit error) |
| `/multiplayer` | Lazer multiplayer rooms (playlist-based) | Not implemented — honest 404 on negotiate |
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
`websocket tunnel open /signalr/metadata?id=…`). Displaying a second
user's presence in the client UI is NOT TESTED (no second actual
client driven). Unimplemented hubs answer 404 so clients retry
harmlessly instead of speaking to a half-implemented hub.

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
  honestly, `7316156`).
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
- `GET /api/v2/beatmaps/{id}/scores` — leaderboards (`type=global` etc.);
  rendered in the actual client after submission (v0.4.0).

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
path user must be the caller. Verified live via REST; the
actual-client-triggered call was not observed this session.
