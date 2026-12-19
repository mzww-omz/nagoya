# osu!lazer client-server contracts

Lazer does **not** use the legacy Bancho wire protocol. Its online stack is
OAuth2 + REST API v2 + SignalR hubs. This document records the verified
contracts and what Nagoya v0.1.0 implements.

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
   `/referee` — **not implemented** in v0.1.0; required for spectator,
   multiplayer, beatmap metadata updates and referee tooling.
5. **Remaining API v2 surface** (beatmaps, beatmapsets, scores, chat,
   friends, comments, forum, …) — **not implemented** in v0.1.0.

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

## 4. Realtime (SignalR) — not implemented

ppy/osu-server-spectator @ `69129dd` `Startup.cs` maps four hubs with
stateful reconnects enabled:

| Hub path | Purpose | Status (v0.3.1) |
|---|---|---|
| `/spectator` | Spectator sessions, score processing, replay upload | Not implemented |
| `/multiplayer` | Lazer multiplayer rooms (playlist-based) | Not implemented |
| `/metadata` | Beatmap metadata updates **and user presence** (`UserPresenceUpdated`/`FriendPresenceUpdated`) | Not implemented — blocks lazer presence display |
| `/referee` | Tournament referee tooling | Not implemented |

**Actual-client evidence (2026-12-19)**: the pinned client negotiates
`POST /signalr/{hub}/negotiate?negotiateVersion=1` for spectator,
multiplayer and metadata at startup (observed via the lab TLS proxy).
The client registers **MessagePack protocol only**
(`ppy/osu` @ `88a1332` `HubClientConnector.cs`:
`builder.AddMessagePackProtocol(options => options.SerializerOptions =
SignalRUnionWorkaroundResolver.OPTIONS)` — no JSON protocol), with a
union-workaround resolver that serializes derived types (e.g.
`UserActivity.ChoosingBeatmap`) through their base type's formatter
(`[unionKey, object]` arrays; `SignalRWorkaroundTypes.BASE_TYPE_MAPPING`).

The metadata hub server contract is fully mapped from pinned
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

Implementing these requires a SignalR-compatible stack speaking the
MessagePack hub protocol (JSON handshake, VarInt-framed MessagePack
invocation messages, LongPolling or WebSocket transport) plus the
union-key serialization above — precisely scoped future work; not
started in v0.3.1. Until then, lazer user-presence display is
unavailable (the client retries the negotiate in the background
harmlessly).

## 5. Score submission

Lazer submits scores through the spectator server's `IScoreProcessor`
pipeline (ppy/osu-server-spectator `Hubs/ScoreUploader.cs`,
`ScoreBuffer.cs`) with solo scores persisted via shared interop to
osu-web. Nagoya v0.1.0 implements neither; score submission, replay
storage and pp calculation (`nagoya-performance` with rosu-pp) are later
milestones. Client-provided pp values will never be trusted
(project requirements §12).

## Chat, friends and blocks (v0.3.0, realtime corrected v0.3.1)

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
