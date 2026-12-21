# SignalR hub contracts — negotiation, authentication and methods

Pinned sources: `ppy/osu-server-spectator @ 69129dd`
(`Startup.cs`, `Authentication/ConfigureJwtBearerOptions.cs`,
`JwtUserIdProvider.cs`, `ClientVersionChecker.cs`,
`ConcurrentConnectionLimiter.cs`, `Entities/ConnectionState.cs`,
`Hubs/StatefulUserHub.cs`, `Hubs/Multiplayer/*`, `Hubs/Spectator/*`,
`Hubs/Metadata/*`, `Hubs/Referee/*`, `Services/SharedInterop.cs`);
`ppy/osu @ 88a1332` (`Online/HubClientConnector.cs`,
`Online/SignalRUnionWorkaroundResolver.cs`,
`Online/SignalRWorkaroundTypes.cs`, `Online/Multiplayer/*`,
`Online/Matchmaking/*`, `Online/RankedPlay/*`,
`Online/Spectator/*`, `Online/Metadata/*`, `Online/EndpointConfiguration.cs`).

Labels: **S** source-confirmed, **L** lab-observed, **I** inferred,
**U** unknown.

Payload layouts are in `messagepack-schema.md`. Room/host/playlist
state rules are in `room-state-machine.md`, `match-lifecycle.md`, and
`playlist.md`; this document is the wire method/event contract map.

## 1. Transport, negotiate and authentication

### 1.1 Hub paths and protocols [S]

`Startup.cs` `Configure` maps ASP.NET Core hubs:

| Server hub route | Official URL config (client) | Protocol | Auth scheme/policy | Stateful reconnect |
|---|---|---|---|---|
| `/spectator` | `SpectatorUrl`: dev `https://dev.ppy.sh/signalr/spectator`, prod `https://spectator.osu.ppy.sh/spectator` | MessagePack only | `lazer` | `AllowStatefulReconnects=true` |
| `/multiplayer` | `MultiplayerUrl`: dev `.../signalr/multiplayer`, prod `https://spectator.osu.ppy.sh/multiplayer` | MessagePack only | `lazer` | true |
| `/metadata` | `MetadataUrl`: dev `.../signalr/metadata`, prod `https://spectator.osu.ppy.sh/metadata` | MessagePack only | `lazer` | true |
| `/referee` | deployment-specific | JSON only (`messagepack` removed) | `referee` | true |

Notes:

- The `/signalr/...` prefix in dev/lab URLs is deployment routing to the
  server hub route (lab observed `/signalr/spectator`,
  `/signalr/multiplayer`, `/signalr/metadata` negotiate/websocket)
  [L: `docs/verification/actual-client-report.md`]. Implementations must
  treat hub endpoint URL as configuration, not hard-code one prefix.
- SignalR negotiate: `POST {HubUrl}/negotiate?negotiateVersion=1` with
  JSON response naming transports and tokens; WebSocket connects to
  `{HubUrl}?id=<connectionToken>` (some clients may append
  `access_token`). [S: ASP.NET Core SignalR standard + client
  `HubClientConnector`; L: lab logs]; response fixture:
  `fixtures/signalr_negotiate_response.json`. Exact upstream negotiator
  behavior outside pinned repos is [I] standard ASP.NET Core:
  `negotiateVersion=1` returns `connectionToken` (+ `connectionId`),
  `availableTransports` includes `WebSockets` with transfer formats.
  Nagoya existing negotiate implementation in
  `crates/nagoya-lazer-gateway/src/signalr/mod.rs` emits both.
- Startup rejects JSON protocol for these hubs; client registers only
  `AddMessagePackProtocol(options => options.SerializerOptions =
  SignalRUnionWorkaroundResolver.OPTIONS)`. A negotiate offering/using
  JSON must not be required by Lazer compatibility tests.
- Does the server require negotiate before WebSocket? ASP.NET Core
  SignalR clients call negotiate unless skipNegotiation; WebSocket with
  `?id=` requires server-negotiated connection token. Lab evidence only
  shows negotiate 200 + WebSocket tunnel opened; Nagoya requires
  single-use hub-scoped negotiate token bound to authenticated user
  (`docs/adr/0009-signalr-transport-driver.md`). Treat token single-use
  and bound as Nagoya security requirement; upstream ASP.NET Core token
  caching semantics may differ [I].

### 1.2 Authentication and authorization [S]

- Lazer `/spectator`, `/multiplayer`, `/metadata`:
  - `ConfigureAuthentication`: default JWT Bearer scheme selects
    `LAZER_CLIENT_SCHEME` for non-RefereeHub endpoints and
    `REFEREE_CLIENT_SCHEME` for `RefereeHub`
    (`ForwardDefaultSelector` based on `HubMetadata.HubType`).
  - `lazer` JwtBearer: RSA public key from `oauth-public.key`
    (server local deploy artifact), `ValidAudience = "5"`, issuer
    validation disabled (`ValidIssuer="https://osu.ppy.sh/"` unused);
    `OnTokenValidated` reads JWT (`JsonWebToken`), calls DB
    `GetUserIdFromTokenAsync(jwtToken)` to check expiry/revocation against
    OAuth token table; null → `Fail("Token has expired or been revoked")`;
    success injects claim `osu_user_id` (from `JwtUserIdProvider`).
  - Policy `LAZER_CLIENT_SCHEME`: `RequireAuthenticatedUser()` +
    `RequireClaim("scopes", "*")`.
  - `JwtUserIdProvider.GetUserId`: returns connection principal's
    `osu_user_id` claim as SignalR `UserIdentifier` (numeric string
    user id).
  - Client sends `Authorization: Bearer <access_token>` via
    `HubClientConnector` `AccessTokenProvider`; for WebSocket transport
    ASP.NET Core client sends header where supported; existing Nagoya
    accepts `Authorization: Bearer` or `access_token` query. Upstream
    `lazer` JWT bearer registers no custom `OnMessageReceived` query
    token read (default bearer handler reads Authorization header), while
    referee scheme explicitly reads `?access_token=` from query
    (`ConfigureJwtBearerOptions.configureRefereeClientScheme`,
    `OnMessageReceived`). Browser-style query-token support for lazer is
    [U]/deployment; verify with real transport logs.
- Referee `/referee`:
  - scheme `referee`: RSA key, audience not validated, issuer disabled;
    policy `REFEREE_CLIENT_SCHEME`: authenticated + claim
    `scopes = "multiplayer.write_manage"`.
  - `OnMessageReceived` reads `access_token` query when present.
  - `OnTokenValidated`: first DB `GetUserIdFromTokenAsync(jwt)` (treats
    as `authorization_code` style token with user id); else DB
    `GetDelegatedResourceOwnerIdFromTokenAsync(jwt)` (client_credentials
    with delegation) to get resource owner id; adds `osu_user_id`;
    null → fail "Token has expired or been revoked".
  - `JwtUserIdProvider` comment documents grant-token user id spaces
    (password/authorization_code tokens carry user id; client_credentials
    tokens carry OAuth client id); custom claim `osu_user_id` injected to
    avoid claim collisions.
- Dev server `StartupDevelopment` uses `LocalAuthenticationHandler`:
  reads `user_id` header or increments, `client_id` header for `jti`;
  for development/testing only, never production compatibility evidence.

### 1.3 Request headers, version checks, connection filters [S]

- `HubClientConnector.VERSION_HASH_HEADER = "X-Osu-Version-Hash"`;
  `CLIENT_SESSION_ID_HEADER = "X-Client-Session-ID"` (client
  `API.SessionIdentifier` GUID); `HubClientConnector` adds both headers
  to every connection/negotation. `options.AccessTokenProvider` reads
  current `API.AccessToken`.
- `HubCallerContextExtensions.GetVersionHash()` (called in
  `ClientVersionChecker.OnConnectedAsync`) reads `X-Osu-Version-Hash`;
  if length ≥ 82 it takes substring starting at `length-82` of length 32;
  otherwise uses value as-is.
- `ClientVersionChecker`:
  - `AppSettings.ClientCheckVersion` from env `CLIENT_CHECK_VERSION`
    (default false in local; production config enabled).
  - Stores connection id → version hash in static
    `ConcurrentDictionary` on connect (headers only available during
    connection; removed on disconnect). Exempt users from DB groups env
    `CLIENT_CHECK_VERSION_EXEMPT_GROUPS` cached 10 min.
  - On every method invocation: if check enabled and user not exempt,
    hash missing/empty, or DB `osu_builds` lookup by hash
    (`UNHEX(@Hash)`) missing, or build `allow_bancho == false` → throw
    `InvalidStateException("Realtime online functionality is not
    supported on this version of the game. Please upgrade to the latest
    version.")`. Build lookup cached 30 min.
  - `logging.AddFilter` etc.
- Connection uniqueness/limits (`ConcurrentConnectionLimiter`,
  `ConnectionState`, `StatefulUserHub`): detailed in `reconnect.md`.
  Summary: per-user shared `ConnectionState` tracks per hub-type
  connection id and client session id (fallback JWT `jti`); same client
  instance re-connecting replaces connection id silently; different
  client instance sends `DisconnectRequested` to old connection across
  all stateful hubs then replaces state; every invocation must match
  registered connection id for that hub or throws
  `InvalidStateForConnectionException`. `StatefulUserHub.OnConnectedAsync`
  cleans previous in-memory state for user; `OnDisconnectedAsync` cleans
  unless newer connection owns state.
- Keepalive/timeout: `nagoya-signalr` mirrors ASP.NET Core defaults:
  ping every 15 s, disconnect silent peers after 30 s (documented in
  `crates/nagoya-signalr/src/hub.rs`). Upstream framework default same
  [I]; actual values not configured in `Startup.cs` [S absence].
- Hub filters order: `LoggingHubFilter` (logs invoke/errors via
  `ILogTarget`), `ConcurrentConnectionLimiter` (connection ownership),
  `ClientVersionChecker` (version check on invoke) for
  MetadataHub/MultiplayerHub/SpectatorHub; RefereeHub only
  `LoggingHubFilter`. All stateful hubs inherit `[Authorize]` via
  `StatefulUserHub` plus scheme attributes; MetadataHub, MultiplayerHub,
  SpectatorHub explicitly `[Authorize(LAZER_CLIENT_SCHEME)]`.

### 1.4 Hub protocol frames [S]

See `messagepack-schema.md` §1.1 and `fixtures/signalr_hub_messages.json`.
Key compatibility requirements:

- Handshake JSON only first, terminated `0x1E`, protocol `"messagepack"`,
  version `1`.
- Messages are VarInt-length-prefixed MessagePack arrays; invocation
  payload layout `[1, {}, invocationId, target, args, []]`; completion
  `[3, {}, invocationId, kind, result?]`; ping `[6]`; close `[7, err?]`.
- All server hub methods return `Task`/`Task<T>`; client `InvokeAsync`
  supplies invocation ids and awaits completion. Server-to-client events
  use invocation with `invocationId = null` and empty streamIds.
- Bounded decoding/encoding required (project security constraints);
  Nagoya `nagoya-signalr` default 32 KiB message, depth 64, container
  4096, string 16 KiB; verify production limits against upstream
  `MaximumReceiveMessageSize` default 32 KiB [S/I]. Bounded queue
  drop-oldest must be documented when backpressure occurs.

## 2. Multiplayer hub `/multiplayer` (`MultiplayerHub`)

Class declaration [S]:
`[Authorize(ConfigureJwtBearerOptions.LAZER_CLIENT_SCHEME)] public partial
class MultiplayerHub : StatefulUserHub<IMultiplayerClient,
MultiplayerClientState>, IMultiplayerServer, IMatchmakingServer,
IRankedPlayServer` (`MultiplayerHub.cs`, partials
`MultiplayerHub_Matchmaking.cs`, `MultiplayerHub_RankedPlay.cs`).
All methods are hub invocations; return `Task` (void completion) or
`Task<T>` (value completion) unless stated. Authentication/connection
checks in §1 always apply. Non-room methods below state additional checks.

### 2.1 Server methods — multiplayer room/lobby (`IMultiplayerServer`, `IMultiplayerRoomServer`, `IMultiplayerLoungeServer`)

Common error/return conventions:

- Return values are `MultiplayerRoom` snapshots serialized as positional
  union-aware MessagePack (`TakeSnapshot` serialize+deserialize clone;
  countdown remaining times recomputed at snapshot time).
- Errors are thrown exceptions; see §5 error map. Permission checks use
  `ensureIsHostOrReferee(room)` (`NotHostException` if neither host nor
  referee), `getLocalUserRoom(state)` (`NotJoinedRoomException` if
  `CurrentRoomID == null`), and room membership checks.
- Event broadcasts listed here are to room group `room:{roomId}` (the
  exact SignalR group id `MultiplayerEventDispatcher.GetGroupId(roomId)`
  = `$"room:{roomId}"`), plus referee hub shadow events where noted.

| # | Method (params) | Return | Additional auth/permission & prerequisites | Core behavior / errors / broadcasts | Source symbols |
|---|---|---|---|---|---|
| 1 | `CreateRoom(MultiplayerRoom room)` | `MultiplayerRoom` | Caller authenticated; not restricted else `InvalidStateException("Can't join a room when restricted.")`; caller must not already be in room (`CurrentRoomID == null` else `InvalidStateException("Can't join a room when already in another room.")`). `room` non-null (`ArgumentNullException`). Match type from `room.Settings.MatchType` used by `Room::startGame` via LIO. | Calls `sharedInterop.CreateRoomAsync(callerId, room)` → room id; logs `room_created` DB event; `RoomController.CreateRoom(userState, roomId, room.Settings.Password)` persists/fetches DB room and joins caller as creator/host (non-matchmaking), returns snapshot. Snapshot field values authoritative from DB (not client object except creation payload); matchmaking types cannot be created via REST/startGame host allowance (except internal service). Errors: LIO HTTP errors surface with status/message (SharedInteropRequestFailedException inner HubException? inner message parsed); join/password/eligibility errors per `room-state-machine.md`; failure rollback destroys new room via Disband if created. Ordering: DB/lio create + event log `room_created`, then join initialization (`MatchController.Initialise` may post `MatchRoomStateChanged` to group before creator subscribed? see lifecycle table), returns snapshot. | `MultiplayerHub.CreateRoom`; `MultiplayerRoomController.CreateRoom`; `ServerMultiplayerRoom.InitialiseAsync` |
| 2 | `JoinRoom(long roomId)` | `MultiplayerRoom` | Same auth/restricted/in-room prerequisites as CreateRoom; lookup existing realtime room. | Delegates `JoinRoomWithPassword(roomId, "")`. Unknown/ended room errors; password mismatch if room has non-empty password → `InvalidPasswordException`; eligibility/banned/max users errors; snapshot returned. | `MultiplayerHub.JoinRoom`, `JoinRoomWithPassword` |
| 3 | `JoinRoomWithPassword(long roomId, string password)` | `MultiplayerRoom` | Same as #2; `password` string required by ASP.NET binding (client sends `password ?? ""`). | Restricted check; `RoomController.JoinRoom(userState, roomId, password)`; checks `UserCanJoin`, password exact match (empty room password allows any supplied string), assigns host only if new non-matchmaking room (join existing doesn't change host), adds user (broadcasts `UserJoined` first etc), clears room EndDate, subscribes events, returns snapshot. Best-effort LIO add user to room/chat after success. Errors/exceptions per room-state-machine §4.1. | `MultiplayerHub.JoinRoomWithPassword`; `MultiplayerRoomController.joinOrCreateRoom` |
| 4 | `LeaveRoom()` | void | Must have local connection state; if `CurrentRoomID == null` no-op success. | Unsubscribes group; removes user, broadcasts `UserLeft` group; host migration/disband/results transitions per `room-state-machine`; returns after successful removal; no `UserStateChanged` event. | `MultiplayerHub.LeaveRoom`; `MultiplayerRoomController.removeUserFromRoom` |
| 5 | `InvitePlayer(int userId)` | void | Caller in room; `checkUserToUserPermissionsAsync(userId)` (target restricted → InvalidStateException; either foe relation → `UserBlockedException`; PM opt-out not friend → `UserBlocksPMsException`); matchmaking room rejects invitations (`InvalidStateException("Can't invite players to matchmaking rooms.")`); target must pass `room.UserCanJoin` else invalid; target online/connection not required for event send. | No room state change; sends direct `Invited(callerId, roomId, room.Settings.Password)` to target user `Clients.User(userId)`; no event log/broadcast. Errors above. | `MultiplayerHub.InvitePlayer`; `ServerMultiplayerRoom.InvitePlayer` |
| 6 | `TransferHost(int userId)` | void | Caller must be host or referee (`NotHostException`); in room; target must be an existing user in `room.Users` else `InvalidStateException("User is not in the room.")`. | Sets Host=target; broadcasts `HostChanged(userId)` group; updates DB host via `UpdateRoomHostAsync`; logs `host_changed` DB event. Allowed in tournament mode? Method itself doesn't check TournamentMode; host transfer in tournament mode via MultiplayerHub allowed if host/referee (room controller auto-transfer on leave disabled only). | `MultiplayerHub.TransferHost`; `ServerMultiplayerRoom.SetHost` |
| 7 | `KickUser(int userId)` | void | Caller in room host/referee; cannot kick self (`InvalidStateException("Can't kick self")`); target absent → no-op return; target referee → `InvalidStateException("Can't kick a referee.")`; target must have active room state. | Calls `RoomController.KickUserFromRoom` → removal path; broadcasts `UserKicked(user)` to target direct (if player) and room group; referee shadow; logs `player_kicked`; host migration if target host? Kick target can be host? Server does not forbid kicking host if host is another user and caller referee/index host; if kicked target is Host, host migration applies because not tournament. Result/room state effects as removeUser. | `MultiplayerHub.KickUser`; `MultiplayerRoomController.KickUserFromRoom` |
| 8 | `ChangeSettings(MultiplayerRoomSettings settings)` | void | `settings` non-null; enum values valid; caller in room host/referee; room state must be `Open`; constraints in room-state-machine §5. | Applies filtered name, validates limits/type (not Playlists), ignores client PlaylistItemId; updates DB settings; if match type changed reinitialises controller; handles queue/slots/style/unready/countdown stop; broadcasts `SettingsChanged(settings)` group (+ referee `RoomSettingsChanged`). Default `settings` values can blank room name etc; deliberate client sends full settings. | `MultiplayerHub.ChangeSettings`; `ServerMultiplayerRoom.ChangeRoomSettings` |
| 9 | `ChangeState(MultiplayerUserState newState)` | void | Caller in room; enum `ThrowIfInvalid` first (invalid enum throws `ArgumentOutOfRangeException`); host/referee not required (own state); user must exist in room; wasm state machine rules in room-state-machine §3. | `room.ChangeUserState(userId, newState)`: no-op if same; race guard; ensures valid transition (`InvalidStateChangeException` with message `"Cannot change from {old} to {new}"` or `InvalidStateException` for expired ready / referee participation etc); `ChangeAndBroadcastUserState` broadcasts `UserStateChanged(userId, state)` group then controller hook; if new `Spectating` while room WaitingForLoad/Playing sends direct `LoadRequested` to that user (`PostSpectatedMatchInProgressAsync`); then `UpdateRoomStateIfRequired` (may start auto countdown, start/stop gameplay, complete match). | `MultiplayerHub.ChangeState`; `ServerMultiplayerRoom.ChangeUserState` |
| 10 | `ChangeBeatmapAvailability(BeatmapAvailability newBeatmapAvailability)` | void | Caller in room; non-null; `newBeatmapAvailability.State.ThrowIfInvalid()`. | Requires user in room; room method no-op if equal; updates availability, broadcasts `UserBeatmapAvailabilityChanged(userId, availability)` group (not persisted, no referee event); calls controller `HandleUserStateChanged(user)`. Errors invalid state/room. | `MultiplayerHub.ChangeBeatmapAvailability`; `ServerMultiplayerRoom.ChangeUserBeatmapAvailability` |
| 11 | `ChangeUserStyle(int? beatmapId, int? rulesetId)` | void | Caller in room; user exists; referee rejected (`InvalidStateException("Referees do not participate in the match and cannot set their own style.")`); no-op if unchanged. Selection rules §6/playlist. | If either value non-null requires current playlist item Freestyle; ruleset id range check (non-null negative/>max legacy ruleset → invalid); beatmap must exist, belong same beatmapset as current item, if ruleset given and beatmap has nonzero playmode must match; updates fields; revalidates mods, may broadcast `UserModsChanged`; broadcasts `UserStyleChanged(userId, beatmapId, rulesetId)` group + referee shadow `UserStyleChanged`. | `MultiplayerHub.ChangeUserStyle`; `ServerMultiplayerRoom.ChangeUserStyle` |
| 12 | `ChangeUserMods(IEnumerable<APIMod> mods)` | void | Caller in room; non-null; user exists; referee rejected; validation against current item/ruleset/freestyle (`InvalidStateException` with invalid mod acronyms); no-op if equal sequence (equality considers acronym/settings). | Stores mods and broadcasts `UserModsChanged(userId, mods)` group + referee shadow `UserModsChanged` (serialized to referee Mod list). No controller hook. | `MultiplayerHub.ChangeUserMods`; `ServerMultiplayerRoom.ChangeUserMods` |
| 13 | `SendMatchRequest(MatchUserRequest request)` | void | Caller in room; user exists in room; `request` non-null. Handler depends on runtime subtype. | `StartMatchCountdownRequest` and `StopCountdownRequest` require host or referee (`ensureIsHostOrReferee`) before delegation; all others delegate to `room.HandleUserRequest(user, request)` → controller handles per match type. Unknown/unsupported request subtype not handled by controller can fall through no-op (non-exhaustive switch). Subtypes/messages: `ChangeSlotRequest`, `ChangeTeamRequest`, `SetLockStateRequest`, `RollRequest`, `StartMatchCountdownRequest`, `StopCountdownRequest`, `MatchmakingAvatarActionRequest`, `RankedPlayCardHandReplayRequest`; see §2.2/room-state-machine/playlist/match-lifecycle. | `MultiplayerHub.SendMatchRequest` |
| 14 | `StartMatch()` | void | Caller in room host/referee; host existence/state check; all-users-ready check; room Open and current item not expired (static). | Same as static `ServerMultiplayerRoom.StartMatch` (§ match-lifecycle) but hub prechecks: if host exists and host state not Spectating/Ready and host role not Referee → `InvalidStateException("Can't start match when the host is not ready.")`; if all users state != Ready → `"Can't start match when no users are ready."`; then static start: requires Open (`"Can't start match when already in a running state."`), expired item (`"Cannot start an expired playlist item."`), no-ready skip path (all non-tournament no ready -> HandleGameplayCompleted return), reset votes, ready→WaitingForLoad broadcast, room state WaitingForLoad, LoadRequested + match_started event/log, ForceGameplayStartCountdown 30 s. | `MultiplayerHub.StartMatch`; `ServerMultiplayerRoom.StartMatch` |
| 15 | `AbortMatch()` | void | Caller in room host/referee; room state WaitingForLoad or Playing else `InvalidStateException("Cannot abort a match that hasn't started.")`. | All users set Idle via `ChangeAndBroadcastUserState` (no transition validation in internal method); broadcasts `GameplayAborted(HostAbortedTheMatch)` group; `UpdateRoomStateIfRequired` yields forced abort path (Stop force countdown, `RoomStateChanged(Open)`, `MatchAborted`/referee/DB game_aborted, controller HandleGameplayCompleted). | `MultiplayerHub.AbortMatch`; `ServerMultiplayerRoom.AbortMatch` |
| 16 | `AbortGameplay()` | void | Caller in room; user exists; state must be gameplay (`WaitingForLoad/Loaded/ReadyForGameplay/Playing`) else `InvalidStateException("Cannot abort gameplay while not in gameplay.")`. | User transitions to Idle broadcast `UserStateChanged`; `UpdateRoomStateIfRequired`; may end match if all stop playing. No direct `GameplayAborted` to user. | `MultiplayerHub.AbortGameplay`; `ServerMultiplayerRoom.AbortGameplay` |
| 17 | `AddPlaylistItem(MultiplayerPlaylistItem item)` | void | Caller in room; non-null; validation and limits per `playlist.md` §3.1 (host-only add requires host/referee → `NotHostException`; owner limit 50/3; beatmap/mod/ruleset checks). | Adds DB/in-memory item, broadcasts `PlaylistItemAdded` then order/current updates and settings changes as needed; `UpdateRoomStateIfRequired`. | `MultiplayerHub.AddPlaylistItem`; `ServerMultiplayerRoom.AddPlaylistItem` |
| 18 | `EditPlaylistItem(MultiplayerPlaylistItem item)` | void | Caller in room; item exists; current item must be Open; ownership existing owner or host/referee else invalid; not expired; validation per playlist §3.2; freestyle mod rejection etc. | DB update/replace, current item style/unready/countdown events if current, broadcasts `PlaylistItemChanged`; no `UpdateRoomStateIfRequired`. | `MultiplayerHub.EditPlaylistItem`; `ServerMultiplayerRoom.EditPlaylistItem` |
| 19 | `RemovePlaylistItem(long playlistItemId)` | void | Caller in room; item exists; cannot remove only active current item or current while not Open; owner/host/referee; not expired; no score token exists for item. | DB delete/list removal, recompute index/order/current, broadcasts `PlaylistItemRemoved` after settings updates; `UpdateRoomStateIfRequired`. | `MultiplayerHub.RemovePlaylistItem`; `ServerMultiplayerRoom.RemovePlaylistItem` |
| 20 | `VoteToSkipIntro()` | void | Caller in room; user exists; non-referee; user state gameplay else `InvalidStateException("Cannot skip while not in gameplay.")`. | Sets vote true (broadcast `UserVotedToSkipIntro(userId,true)` if changed), checks majority of Playing users, broadcasts `VoteToSkipIntroPassed` if threshold. | `MultiplayerHub.VoteToSkipIntro`; `ServerMultiplayerRoom.VoteToSkipIntro` |

### 2.2 `SendMatchRequest` subtype contracts [S]

All are `MatchUserRequest` union values in §2.7 of
`messagepack-schema.md`; authorization and state checks are enforced
inside room/controller logic below. Errors propagate as Hub exceptions.

| Union key / subtype | Params | Dispatch/permission/state | Effects/events/errors |
|---|---|---|---|
| 7 `ChangeSlotRequest` | `SlotID: byte` | Handled by `StandardMatchController.HandleUserRequest` (HeadToHead/TeamVersus controllers inherit). Caller in room (hub lookup). | If `StandardMatchRoomState.Locked` → `InvalidStateException("Slots are currently locked.")`; `ChangeUserSlot`: no slots (`MaxParticipants` null) → `"The room does not have slots."`; slot index out of range → `"Invalid slot."`; user not in slots → `"User is not in the room."`; target slot occupied → `"The requested slot is already taken."`; swap old/new slot; broadcast `MatchRoomStateChanged`. TeamVersus uses team-aware slot slots; referee cannot? Handler doesn't explicitly forbid referee ChangeSlot; referee has no slot assignment → `"User is not in the room."`? User is in room but not slot array; message `"User is not in the room."` [S quirk]. |
| 0 `ChangeTeamRequest` | `TeamID: int` | TeamVersus only; no-op in Standard controller switch? Standard base handles only roll/lock/slot, leaves ChangeTeam unhandled; TeamVersus override calls base then handles case. In other match types no effect success. | TeamVersus: base `HandleUserRequest` first (roll/lock/slot cases if present); then `if State.Locked` → `InvalidStateException("Teams are currently locked.")`; `ChangeUserTeam`: team ID not in state teams → `"Attempted to set team out of valid range"`; referee → `"Referees cannot join teams."`; updates user's `TeamVersusUserState.TeamID` if MatchState is TeamVersusUserState; broadcasts `MatchUserStateChanged(userId, state)` (+ referee `UserTeamChanged`). |
| 5 `SetLockStateRequest` | `Locked: bool` | Standard controller any room user (no host/referee check). | No-op if equal; sets `StandardMatchRoomState.Locked`, broadcasts `MatchRoomStateChanged` (referee `MatchStateChanged`). |
| 6 `RollRequest` | `Max: uint?` | Standard controller any room user. | If `Max` <2 or >100 (when non-null; null becomes 100) → `InvalidStateException("Invalid roll request. Max must be in [2, 100] range inclusive.")`; random result `1..Max` inclusive (uint); broadcasts `MatchEvent(RollEvent{UserID, Max, Result})` group + referee `RollCompleted`; no persistence. |
| 1 `StartMatchCountdownRequest` | `Duration: TimeSpan` | Hub checks host/referee before dispatch. | `ServerMultiplayerRoom.StartMatchCountdown(duration)`: requires room State Open (`"Cannot start a countdown during ongoing play."`); rejects if `Settings.AutoStartEnabled` (`"Cannot start manual countdown if auto-start is enabled."`); starts `MatchStartCountdown` with TimeRemaining duration via StartCountdown(completion StartMatch); broadcasts `MatchEvent(CountdownStartedEvent(MatchStartCountdown))` + referee countdown event. No explicit Duration validation beyond TimeSpan; negative causes immediate completion? Task.Delay negative throws? [U/edge]. |
| 2 `StopCountdownRequest` | `ID: int` | Hub checks host/referee before dispatch. | `StopCountdown(id)` finds countdown; unknown returns no-op; system-managed countdowns rejected: `MatchStartCountdown` while AutoStartEnabled, `ForceGameplayStartCountdown`, `ServerShuttingDownCountdown` → `InvalidStateException("Cannot stop the requested countdown.")`; otherwise stops and broadcasts `CountdownStoppedEvent(id)`. |
| 3 `MatchmakingAvatarActionRequest` | `Action: MatchmakingAvatarAction` | Matchmaking controller only; `action.ThrowIfInvalid()` (ArgumentOutOfRange if invalid). | Broadcasts `MatchEvent(MatchmakingAvatarActionEvent{UserId, Action})` group; no state. Standard/Team/RankedPlay controller ignores/fallback? RankedPlay controller `HandleUserRequest` only handles RankedPlayCardHandReplayRequest, switches no default → no-op for others. |
| 4 `RankedPlayCardHandReplayRequest` | `Frames: RankedPlayCardHandReplayFrame[]` | RankedPlay controller only; active user only handled inside CardPlay stage; other stages no-op; invalid frames? `[U]` no explicit bounds upstream. | MatchEvent trajectory replay: at CardPlay stage, `Stage.HandleCardHandReplayRequest` (only active user; iterates frames reverse, finds last Selected card in hand and stores as `lastSelectedCard`); RankedPlayMatchController then ALWAYS broadcasts `MatchEvent(RankedPlayCardHandReplayEvent{UserId,Frames})` regardless whether active/handled [S: HandleUserRequest posts after Stage call]; non-active requests may return no-op but event still posts? yes controller posts unconditionally in MatchUserRequest case. |

### 2.3 Server callbacks (`IMultiplayerClient`, room group/broadcasts) [S]

Sent as SignalR invocations with `invocationId=null`; argument names/types
from `IMultiplayerClient.cs`; group recipients are room group unless
noted. Referee shadow (JSON) noted where `MultiplayerEventDispatcher`
sends to referee hub.

| Callback | Args | Trigger / recipient | Ordering notes |
|---|---|---|---|
| `RoomStateChanged` | `MultiplayerRoomState state` | `changeRoomState` after DB status update; group | Emitted on WaitingForLoad, Playing, Open (from match start/abort/completion); before `LoadRequested`? StartMatch emits user state changes, then RoomStateChanged, then LoadRequested/events (see lifecycle table); completion emits user Results states then RoomStateChanged(Open), then ResultsReady. |
| `UserJoined` | `MultiplayerRoomUser user` | `ServerMultiplayerRoom.AddUser` before append/DB/controller join hook; group | First observable join broadcast; target user's own hub invocation returns snapshot after join; may be followed by MatchUserState/RoomState/PlaylistChanged from controller `HandleUserJoined` (e.g. team assignment/slots). |
| `UserLeft` | `MultiplayerRoomUser user` | removeUser path when caller left (not kicked); group | After remove/controller hook/room transitions/host migration; then DB log player_left. |
| `UserKicked` | `MultiplayerRoomUser user` | removeUser path when removed by another user; direct to target player (`Clients.User(target)`), also group output, plus referee shadow event | Sent direct then group; deviates only in recipient targeting. |
| `Invited` | `int invitedBy, long roomID, string password` | `InvitePlayer`; direct to invited user `Clients.User(userId)` | Immediate direct invocation; client looks up room via REST `GetRoomRequest(roomID)` and invited-by user via user lookup, shows notification with password. |
| `HostChanged` | `int userId` | `SetHost` after setting Host (before DB host update/log) — explicit transfer or host migration on leave/kick; group | On host leaving, host transfer happens before `UserLeft`/`UserKicked`. |
| `SettingsChanged` | `MultiplayerRoomSettings newSettings` | `PostRoomSettingsChangedAsync` (settings change, current playlist item change, controller settings hook); group; referee simultaneous `RoomSettingsChanged` | Emitted after any style/unready/countdown events triggered by the settings change; also used for host-only duplicate/current item updates. |
| `UserStateChanged` | `int userId, MultiplayerUserState state` | `ChangeAndBroadcastUserState`; group | Emitted before match controller hook and before `RoomStateChanged`/`ResultsReady` depending operation; not emitted on join/leave removal. |
| `MatchUserStateChanged` | `int userId, MatchUserState? state` | `MultiplayerEventDispatcher.PostMatchUserStateChangedAsync`; group; referee `UserTeamChanged` for `TeamVersusUserState` | State union wrapper; nil/`null` clears user match state (HeadToHead join). Sent by team join/change and controller state changes. |
| `MatchRoomStateChanged` | `MatchRoomState state` | `PostMatchRoomStateChangedAsync(room)`; group; referee `MatchStateChanged` | Sent by controller init, slots/teams changes, lock changes, matchmaking/ranked stage changes, state updates. |
| `MatchEvent` | `MatchServerEvent e` | `PostMatchEventAsync` or specialized countdown/roll methods; group (some events also referee-specific events) | `CountdownStartedEvent`, `CountdownStoppedEvent`, `MatchmakingAvatarActionEvent`, `RankedPlayCardHandReplayEvent`, `RollEvent`; `CountdownStarted/Stopped` invoked via `PostCountdownStarted/StoppedAsync` uses `MatchEvent` target; RollEvent posts MatchEvent and referee `RollCompleted`. |
| `UserBeatmapAvailabilityChanged` | `int userId, BeatmapAvailability beatmapAvailability` | `ChangeUserBeatmapAvailability`; group | On actual value change only; resets to `Unknown` during settings/playlist changes emitted per user. |
| `UserStyleChanged` | `int userId, int? beatmapId, int? rulesetId` | `ChangeUserStyle` and automatic style resets; group; referee `UserStyleChanged` | On change only; nulls indicate defaults; before `UserModsChanged` if mods also reset? In `changeUserStyle`, mods validation/reset (emits `UserModsChanged`) before `PostUserStyleChangedAsync`; so mods event can precede style event. |
| `UserModsChanged` | `int userId, IEnumerable<APIMod> mods` | `changeUserMods` and validation resets in style/settings handlers; group; referee converted Mod events | On change only; may occur during style validation/reset. |
| `LoadRequested` | none | `PostMatchStartedAsync` to group; OR direct to a user when entering `Spectating` during active match (`PostSpectatedMatchInProgressAsync`) | Group send happens after `RoomStateChanged(WaitingForLoad)` and user states WaitingForLoad in StartMatch; does not include beatmap info (clients use room current playlist item/beatmap). |
| `GameplayStarted` | none | direct `Clients.User(userId)` from `startOrStopGameplay` for each user that can start | Sent after that user's `UserStateChanged(Playing)`; no group broadcast. |
| `GameplayAborted` | `GameplayAbortReason reason` | direct to user on load timeout; or group on host abort reason (`PostMatchAbortReasonGivenAsync`) | Reason enum LoadTookTooLong vs HostAbortedTheMatch; emitted in startOrStopGameplay per timed-out user, and HostAbort flow. |
| `ResultsReady` | none | group on match completion (`PostMatchCompletedAsync`) | Emitted after all FinishedPlay users become Results and RoomStateChanged(Open); before playlist item change ordering? `PostMatchCompletedAsync` called before controller `HandleGameplayCompleted`, so ResultsReady arrives before `PlaylistItemChanged(expired)` event sequence. |
| `PlaylistItemAdded` | `MultiplayerPlaylistItem item` | group + referee event; from `addItem` after DB insert/append, before order/current updates | On host-only all-expired auto duplicate, emitted after expired item changed/order updates but before new current item settings change. |
| `PlaylistItemRemoved` | `long playlistItemId` | group + referee; after settings/current item update in remove flow | Deliberately last in remove flow. |
| `PlaylistItemChanged` | `MultiplayerPlaylistItem item` | group + referee; on add reorder, edit, remove reorder, expiry/current change | Can be emitted multiple times per operation for reordered items; current item wrapper also emits style/unready before it. |
| `UserVotedToSkipIntro` | `int userId, bool voted` | group; on vote change (including server reset false at StartMatch and resets? `changeUserVoteToSkipIntro` broadcasts when changed) | Reset false emitted for users whose vote true at StartMatch before state transitions. |
| `VoteToSkipIntroPassed` | none | group when majority threshold met; may repeat on repeated vote calls (see lifecycle) | No guard preventing duplicate broadcasts; client treats as idempotent skip signal likely. |

Client `IMultiplayerClient` also inherits `IStatefulUserHubClient`
(`DisconnectRequested`, `ServerShuttingDown`) — see `reconnect.md`.
`MultiplayerClient` handles every callback with pending request queue
when room not yet established and ignores duplicate `UserJoined`;
unknown user IDs for events log/return (TODO comments cite osu issue
17713) rather than crash.

### 2.4 Matchmaking server methods and client callbacks (`IMatchmakingServer`/`IMatchmakingClient`) [S]

Class partial `MultiplayerHub : IMatchmakingServer`; all require same
Lazer auth/stateful connection. Matchmaking-specific eligibility: many
methods require caller be in a valid matchmaking room via `getLocalUserRoom`
(`NotJoinedRoomException` otherwise), or use matchmaker queue service
state. Returns/completions:

| Method (params) | Return | Permissions/prerequisites & behavior/errors |
|---|---|---|
| `GetMatchmakingPools()` (obsolete compatibility) | `MatchmakingPool[]` | No room needed; returns `GetMatchmakingPoolsOfType(MatchmakingPoolType.QuickPlay)` (all active pools filtered type). |
| `MatchmakingJoinLobby()` (obsolete compatibility) | void | Picks first active pool from DB; if none returns no-op success; else calls `MatchmakingJoinLobbyWithParams({PoolId=pool.id})`. |
| `GetMatchmakingPoolsOfType(MatchmakingPoolType type)` | `MatchmakingPool[]` | Gets active `matchmaking_pool` rows (`GetActiveMatchmakingPoolsAsync`), converts via `ToMatchmakingPool()`, filters `p.Type == type`; no enum validation in code? `type` enum serialized; switch not used, unknown type filters none. DB error surfaces. |
| `MatchmakingJoinLobbyWithParams(MatchmakingJoinLobbyRequest request)` | `MatchmakingJoinLobbyResponse` (empty) | Calls `matchmakingQueueService.AddToLobbyAsync(clientState, request.PoolId)`; adds connection to lobby group `matchmaking-lobby-users:{poolId}`, immediately sends caller `MatchmakingLobbyStatusChanged(status)` built from DB pool stats/queue; returns empty response; idempotence/error if invalid pool? service may handle/no pool [U]; no permission except connection state. |
| `MatchmakingLeaveLobby()` | void | `RemoveFromLobbyAsync(clientState)` removes from lobby groups/status; no error if not in lobby [I]. |
| `MatchmakingJoinQueue(int poolId)` | void | Restricted user → `InvalidStateException("Can't queue when restricted.")`; calls `AddToQueueAsync(state, poolId)`: validates active pool? queue user rating estimate (see service), creates/updates stats if missing, adds to pool queue via queue bundle; queue service broadcasts `MatchmakingQueueJoined` + `MatchmakingQueueStatusChanged(Searching)` to user; errors if already queued? [S/U service]. Client also can queue after joining lobby; queue and lobby membership independent. |
| `MatchmakingLeaveQueue()` | void | `RemoveFromQueueAsync(state)` removes user from pool/duel queues and broadcasts `MatchmakingQueueLeft`; no error if absent. |
| `MatchmakingAcceptInvitation()` | void | `AcceptInvitationAsync(state)`: sends immediate direct `MatchmakingQueueStatusChanged(JoiningMatch)` to caller; marks user accepted in pool/duel queues; when all group accepted, queue background completes group → creates matchmaking room + sends group `MatchmakingRoomReady(roomId,password)`. No room prerequisite (queue state). |
| `MatchmakingIssueDuel(MatchmakingIssueDuelRequest request)` | `MatchmakingIssueDuelResponse` (empty) | Restricted caller → `InvalidStateException("Can't duel when restricted.")`; `checkUserToUserPermissionsAsync(request.UserId)` (restricted target, blocks, PM opt-out as invite); `MatchmakingQueueBackgroundService.IssueDuelAsync(state, request)`: if target online/queue eligibility, creates `MatchmakingDuelIssuedParams {Id=Guid, UserId=caller id, Pool=pool}` sent direct to target; returns empty response regardless target cancelled/invalid/ineligible? Source returns empty success in several early exits; detailed queue logic [S service]. |
| `MatchmakingAcceptDuel(MatchmakingAcceptDuelRequest request)` | `MatchmakingAcceptDuelResponse` (empty) | `AcceptDuelAsync`: generates/finds duel queue by `request.Id` (Guid) among active duel queues; if not found/cancelled returns empty success (no error); removes accepting user from all matchmaking queues then adds to duel queue with reset ban; returns empty response; broadcast queue left events via bundles. |
| `MatchmakingDeclineInvitation()` | void | `DeclineInvitationAsync`: marks user's queued invitation declined in all pool/duel queues; queue service requeues other group members if configured, bans ranked users 1 min on decline (`processBundle`), emits events; no error if absent. |
| `MatchmakingToggleSelection(long playlistItemId)` | void | Requires caller room (`getLocalUserRoom`); `ServerMultiplayerRoom.MatchmakingToggleSelection` only if match controller is `MatchmakingMatchController` else `NotSupportedException`; user must be in room (`InvalidStateException("User is not in the room.")`); controller `ToggleSelectionAsync`: only if stage `UserBeatmapSelect` else no-op; if playlistItemId != -1 validates item in room and not expired (`"Selected playlist item is not part of the room!"` / `"Selected playlist item is expired!"`); if user already picked same no-op; if different existing emits `MatchmakingItemDeselected` small; stores pick, emits `MatchmakingItemSelected(userId, playlistItemId)`; if all room users picked and countdown >5s fast-forwards countdown to 5s and stageServerBeatmapFinalised. |
| `MatchmakingSkipToNextStage()` | void | Debug/testing only: if `!AppSettings.MatchmakingRoomAllowSkip` → `InvalidStateException("Skipping matchmaking rounds is not allowed.")`; requires room and `MatchmakingMatchController` (else `NotSupportedException`); calls controller `SkipToNextStage` which cancels stage countdown skip source and returns task? Hub method invokes `room.MatchmakingSkipToNextStage(userId, out _)` (output task ignored) → countdown continuation runs; no host check per source comment warns any user works (testing only). |

`IMatchmakingClient` callbacks (all server→client invocations, no
invocation id; nullability: none) [S]:

| Callback | Args | Trigger / recipient |
|---|---|---|
| `MatchmakingQueueJoined` | none | Queue service `processBundle` added users → direct client connection (client sets queue state, posts notification) |
| `MatchmakingQueueLeft` | none | Queue service removed users → direct client connection |
| `MatchmakingRoomInvited` (obsolete) | none | Queue service formed group sends to group identifier (legacy clients; comment compatibility, clients should use WithParams) |
| `MatchmakingRoomInvitedWithParams` | `MatchmakingRoomInvitationParams {Type}` | Same group; after obsolete callback; `Type` is pool type quick/ranked |
| `MatchmakingDuelIssued` | `MatchmakingDuelIssuedParams {Id, UserId, Pool}` | Duel issuance in queue service (around line 227) direct to invited/duel target user; client shows duel notification; params used for accept/decline |
| `MatchmakingRoomReady` | `long roomId, string password` | Completed group creation → group (now all accepted); client `QueueController` sets InRoom and invokes `JoinRoom(new Room{RoomID=roomId}, password)` (hub JoinRoomWithPassword) |
| `MatchmakingLobbyStatusChanged` | `MatchmakingLobbyStatus status` | Lobby add sends caller current; periodic lobby update every 5 s (`MatchmakingLobbyUpdateRate`) sends group update; fields computed from DB/rating/pool queue (users sampled/shuffled max 50, rating distribution buckets 25, recent matches max 50, optional user stats) |
| `MatchmakingQueueStatusChanged` | `MatchmakingQueueStatus status` | Union event: queue add broadcasts Searching; queue group formed broadcasts MatchFound to group; AcceptInvitation sends JoiningMatch directly to acceptor; state classes empty payloads |
| `MatchmakingItemSelected` | `int userId, long playlistItemId` | Controller selection change → room group through `MultiplayerEventDispatcher.PostPlayerSelectedBeatmapAsync` (room group) |
| `MatchmakingItemDeselected` | `int userId, long playlistItemId` | Same for removal/deselection |

Queue background service timing/config [S: `AppSettings.cs`,
`MatchmakingQueue.cs`, `MatchmakingQueueBackgroundService.cs`]:
`MatchmakingQueueUpdateRate` 1 s default; lobby update 5 s;
`InviteTimeout` 30 s; `SearchTimeout` TimeSpan.MaxValue; recent matchup
timeout 10 min default; `MatchmakingPoolSize` 50 beatmaps per matchmaking
room; pool DB fields (id, ruleset_id, variant_id, name, type, active,
ranked, lobby_size, rating radii/exponent, use_dmr); queue matching
algorithm rating radius/bonus not reproduced here (not part of wire
contract; reference source if implementing ranking).

### 2.5 Ranked play server methods and callbacks (`IRankedPlayServer`/`IRankedPlayClient`) [S]

| Method (params) | Return | Permissions/prerequisites/behavior |
|---|---|---|
| `DiscardCards(RankedPlayCardItem[] cards)` | void | Caller in room; non-null? no null check in hub; `ServerMultiplayerRoom.RankedPlayDiscardCards` requires `MatchController is RankedPlayMatchController` else `NotSupportedException`; user exists else `InvalidStateException("User is not in the room.")`; controller delegates to current stage `HandleDiscardCards`: only `CardDiscardStage` accepts (other stages no-op); stage validates `userCardsDiscarded.Add(userId)` false → `InvalidStateException("Cards have already been discarded.")`; every card in user's hand else `"One or more cards were not in the hand."`; removes cards (`RankedPlayCardRemoved` events + `MatchRoomStateChanged` after each batch), draws replacement same count (`RankedPlayCardAdded` + direct `RankedPlayCardRevealed` + `MatchRoomStateChanged`), when all users discarded finish after 3 s countdown. |
| `PlayCard(RankedPlayCardItem card)` | void | Caller in room; `MatchController is RankedPlayMatchController` else `NotSupportedException`; user exists else invalid; stage delegation: only `CardPlayStage` handles; other stages no-op. `CardPlayStage.HandlePlayCard`: must be active user (`InvalidStateException("Not the active player.")`); card in hand else `"Card not in the hand."`; if already playedCard != null returns; sets playedCard, finishes stage immediately (activates card/removes effect etc); errors. |

`IRankedPlayClient` callbacks [S]:

| Callback | Args | Trigger / recipient |
|---|---|---|
| `RankedPlayCardAdded` | `int userId, RankedPlayCardItem card` | `AddCards` when drawing cards to a user; room group |
| `RankedPlayCardRemoved` | `int userId, RankedPlayCardItem card` | `RemoveCards`; room group |
| `RankedPlayCardRevealed` | `RankedPlayCardItem card, MultiplayerPlaylistItem item` | `AddCards` direct to user (`PostRankedPlayCardRevealed(userId, card, effect)`), and `ActivateCard` to room group (`PostRankedPlayCardRevealed(roomId, card, effect)`); reveals card's playlist item effect; client associates card GUID with item |
| `RankedPlayCardPlayed` | `RankedPlayCardItem card` | `ActivateCard`; room group; after Revealed (source: PostRevealed then PostPlayed) |

Client `MultiplayerClient` implements `IRankedPlayClient` callbacks:
`RankedPlayCardAdded/Removed` update card-with-playlist-item map and invoke UI events; `RankedPlayCardRevealed` sets bound playlist item for card; `RankedPlayCardPlayed` invokes UI; all trigger `RoomUpdated`.

### 2.6 Related metadata hub contracts for multiplayer [S]

`MetadataHub : StatefulUserHub<IMetadataClient, MetadataClientState>`
(`[Authorize(LAZER_CLIENT_SCHEME)]`, MessagePack; `/metadata`).
Multiplayer-relevant methods [S: `MetadataHub.cs`,
`IMetadataServer.cs`, `OnlineMetadataClient.cs`]:

- `BeginWatchingMultiplayerRoom(long id)` → returns
  `MultiplayerPlaylistItemStats[]`: adds connection to group
  `metadata:multiplayer-room-watchers:{id}`, registers user in
  `ScoreProcessedSubscriber.RegisterForMultiplayerRoomAsync` (only
  playlist rooms; non-playlist logs unsupported and no subscription),
  reads/caches room stats (24 h sliding) from DB passing scores, updates
  per-item cumulative score/distribution bins/last processed score id,
  returns array of current stats. No auth restriction beyond hub policy;
  no existence check in hub for room before cache? `ScoreProcessedSubscriber`
  checks DB room; hub cache creates stats even unknown room [S].
- `EndWatchingMultiplayerRoom(long id)` void: removes from metadata group
  + unregisters subscriber; called by client when leaving room watch.
- `IMetadataClient` callback `MultiplayerRoomScoreSet(MultiplayerRoomScoreSetEvent event)`:
  sent to metadata room watchers group when score processed (Redis
  channel in official server) and score passed and room has subscribers;
  fields as schema §4; `NewRank` set only if the processed score is the
  user's new high score (`GetUserBestScoreAsync.score_id == score.id`);
  `room_type` non-playlist realtime not supported subscription.
- Other metadata hub methods (presence, daily challenge, beatmap
  updates) are specified in `docs/protocol/lazer.md`; they share auth
  connection semantics here.

### 2.7 Related RefereeHub contracts [S]

`RefereeHub` (`/referee`, JSON-only, `[Authorize(REFEREE_CLIENT_SCHEME)]`
scope `multiplayer.write_manage`) is the third-party tournament referee
surface that attaches to the same `ServerMultiplayerRoom`/admins via
`RefereeClientState` (role `Referee`, separate `EntityStore`, rooms
persisted across reconnect). It does not use
`StatefulUserHub`/MessagePack; it has its own `LoggingHubFilter` and
method/event classes serialized with System.Text.Json (`JsonPropertyName`
snake_case). Key relations:

- `MakeRoom(MakeRoomRequest)` creates a tournament-mode realtime room via
  LIO as caller (host/user id = referee user), validates restricted,
  filters room name, participant range 1..? (`MAX_PARTICIPANTS_LIMIT=16`,
  request maxParticipants 1 rejected? code rejects `==1 ||
  > MAX_PARTICIPANTS_LIMIT`), queue mode/match type enum validity,
  creates single-item playlist and returns `RoomJoinedResponse`.
- `JoinRoom(roomId)`, `CloseRoom(roomId)`, `ListRooms()` (returns
  `{room_ids}` of rooms caller is referee in), `InvitePlayer(roomId,
  userId)`, `BanUser(roomId, bannedUserId, ...)`, `KickUser`, `MoveUser`
  (slot/team), `ChangeRoomSettings`, playlist add/edit/remove, `Roll`,
  `SetLockState`, `StartTimer`, `StopTimer`, `StartMatch` (with optional
  countdown), `StopMatchCountdown`, `AbortMatch` etc event methods.
- Referee events mirror `MultiplayerEventDispatcher` calls:
  `UserJoined/Left/Kicked/Banned`, `RefereeAdded/Removed/Invited`,
  `RoomSettingsChanged`, `MatchStateChanged`, `PlaylistItemAdded/
  Changed/Removed`, `RollCompleted`, `UserStatusChanged`,
  `UserModsChanged`, `UserStyleChanged`, `UserTeamChanged`,
  `CountdownStarted/Stopped`, `MatchStarted/Aborted/Completed` (JSON
  representations with their own `MatchTeam`/`MatchType`/event models under
  `Hubs/Referee/Models/*`). Exact JSON field objects are part of referee
  research scope, not required by Lazer multiplayer clients; implement
  after multiplayer/spectator if tournament tooling compatibility is
  desired. Nagoya currently honesty-404s `/referee`.
- Referee room creation means a referee is associated with room but not
  a player; `RefereeClientState.HandleRoomLeft` intentionally does not
  remove association on leave (only explicit removal/room close
  disassociates); concurrent referee connection limit is one connection
  per user (comment in `RefereeHub.OnConnectedAsync`).

## 3. Spectator hub `/spectator` — method/event summary

Full semantics in `spectator.md`; wire signatures for completeness:

Client → server (`ISpectatorServer`): `BeginPlaySession(long? scoreToken,
SpectatorState state)`, `SendFrameData(FrameDataBundle data)`,
`EndPlaySession(SpectatorState state)` [all obsolete], plus V2
`BeginPlaySessionV2(long? scoreToken, SpectatorState state)`,
`SendFrameDataV2(long? scoreToken, FrameDataBundle data)`,
`EndPlaySessionV2(long? scoreToken, SpectatedUserState finalState)`,
`StartWatchingUser(int userId)`, `EndWatchingUser(int userId)`. All
return void completions (client uses `SendAsync` for frames).
Auth: Lazer scheme; stateful; user-specific validation (restricted,
block relations), token ownership etc in spectator.md.

Server → client (`ISpectatorClient`, callbacks):
`UserBeganPlaying(int userId, SpectatorState state)`,
`UserFinishedPlaying(int userId, SpectatorState state)`,
`UserSentFrames(int userId, FrameDataBundle data)`,
`UserScoreProcessed(int userId, long scoreId)`,
`UserStartedWatching(SpectatorUser[] user)`,
`UserEndedWatching(int userId)`; plus `DisconnectRequested`,
`ServerShuttingDown` from common `IStatefulUserHubClient`.

## 4. Event ordering and delivery semantics

- SignalR callbacks are invocations without invocationId; clients must
  not wait for completions (`MultiplayerClient`/`SpectatorClient` bound
  handlers return completed tasks after scheduling).
- Group vs direct: room callbacks mostly group; direct messages include
  `Invited`, `GameplayStarted`, `GameplayAborted` on load timeout,
  `LoadRequested` to spectating entrant, `UserKicked` to target (also
  group), `UserStartedWatching`/`UserEndedWatching` to target user,
  `UserScoreProcessed` to specific connection, `Invite` etc. Joining
  connection subscribes to room group **after** `AddUser` broadcasts
  `UserJoined` and controller hooks (so joining user gets snapshot but
  may not receive earlier join events; snapshot contains state).
- No event sequencing numbers on hub callbacks. Causal ordering from
  sequential `await SendAsync`/invocation awaits within an operation is
  observed above; concurrent client invocations can interleave on
  different entities/rooms. Clients apply callbacks in receipt order and
  rely on server state machine for authoritative state in snapshot; see
  `reconnect.md` for resync limitations.
- Repeated/idempotent callbacks: join duplicate ignored client side
  (`UserJoined` check existing), `VoteToSkipIntroPassed` can repeat per
  server check quirk.

## 5. Error handling and exception map

Server throws typed exceptions from hub methods; SignalR returns a
Completion with resultKind=1 and error string [S framework protocol].
Upstream server relies on ASP.NET Core SignalR handling; non-HubException
exceptions are surfaced to clients as generic/detailed errors depending
framework configuration (not configured in `Startup.cs` -> [U] exact
message; upstream client comment shows a HubException-style message
example `"An unexpected error occurred invoking
'AddPlaylistItem' on the server.InvalidStateException: Can't enqueue
more than 3 items at once."`). `MultiplayerClientExtensions.GetHubExceptionMessage`
extracts the human message by taking everything after the **first colon**
of `HubException.Message` and trimming. This parser assumes the error
text has a server/exception prefix before `:`; an independent server
emitting only the raw message with a colon inside (e.g. `"Incompatible
mods were selected: DT"`) would be truncated incorrectly by the client
for UI decoders; exact Rust error string format is an open question.
All methods should fail closed with a typed error; never fabricate
success.

| Exception (source) | Meaning / typical triggers | Client effect |
|---|---|---|
| `InvalidStateException` (HubException) | invalid room/user state, restrictions, validation, wrong state, password? (password uses own), invalid joins/leaves, feature gates | Client `GetHubExceptionMessage` displays message; hub invocation faulted; UI `onError` |
| `InvalidPasswordException` (HubException) | join with wrong password against non-empty room password; message `"Invalid password"` | Client surfaces `InvalidPasswordException`? `MultiplayerClient.JoinRoomInternal` no special except shutdown; lobby prompt displays message from failure |
| `InvalidStateChangeException` (HubException) | disallowed user state transition; message `"Cannot change from {old} to {new}"` | Faulted change state; UI logs message |
| `NotHostException` (HubException) | host/referee-only operation called by non-host non-referee; message `"User is attempting to perform a host level operation while not the host"` | Faulted call |
| `NotJoinedRoomException` (HubException) | room operation with no current room; message `"This user has not yet joined a multiplayer room."` | Faulted call; client guards normally |
| `UserBlockedException` (HubException) | invite/spectate blocked/blocking relation; `MESSAGE = "Cannot perform action due to user being blocked."` | Invite client posts notification based on exact message constant; other calls show message |
| `UserBlocksPMsException` (HubException) | invitee disallows PMs and not friend; `MESSAGE = "Cannot perform action because user has disabled non-friend communications."` | Invite client posts specific notification |
| `UserAlreadyInRoomException` (`InvalidOperationException`, not HubException) | same user already in room's Users list during join (non-referee) | Error behavior depends SignalR generic exception handling [U] |
| `InvalidStateForConnectionException` (`InvalidOperationException`) | invocation from connection not owning current user state (superseded/clients mismatch) | invocation rejected; reconnection expected |
| `ServerShuttingDownException` (HubException) | entity creation rejected while server shutdown stops accepting new entities; message `HubClientConnector.SERVER_SHUTDOWN_MESSAGE = "Server is shutting down."` | Client `CreateRoomInternal`/`JoinRoomInternal`/`BeginPlayingInternal` check exact message and reconnect retry once |
| `OperationCanceledException` / transport errors | client-side if not connected (Create/Join throw/cancel; methods no-op/fault), server unavailable | connector reconnect backoff; not a server contract error |
| `HubException` other / exceptions from LIO/DB/Redis | wrapped or surfaced; internal diagnostic may leak only through upstream; independent implementation must not expose internals | UI logs/displays generic error |
| `NotSupportedException` | hub method requires matchmaking/ranked controller but room has other/absent controller | Faulted call; client UI shows error |
| `HubException` from SharedInteropRequestFailedException | LIO failure status/message parsed from osu-web JSON `{error}`; retries 3 times on 5xx with 1 s sleep | Faulted create/join; client shows message |

Client special handling [S]:

- `MultiplayerClientExtensions.FireAndForget` logs Hub error message from
  `GetHubExceptionMessage` or logs exception; connectivity exceptions
  silenced.
- `InvitePlayer` catches HubException and maps exact messages
  `UserBlockedException.MESSAGE` / `UserBlocksPMsException.MESSAGE` to
  notifications.
- Create/Join/BeginPlay check shutdown message, reconnect once, retry
  (recursive call; Create/Join catch any HubException, not just shutdown
  -> rethrows others; Begin catches all, returns false).
- Client `MultiplayerMatchSettingsOverlay` handles error string prefix
  `"beatmaps not found:"` specially for invalid beatmap display (REST path
  primarily; hub CreateRoom validation error may contain same from LIO).
- `GetHubExceptionMessage` assumes `HubException`; non-HubException
  returns null.

## 6. Compatibility limitations

- Upstream server exposes many methods relying on per-process in-memory
  state (`EntityStore`) and static `ConcurrentDictionary`; horizontal
  scaling requires sticky routing or shared state; not part of wire
  contract but affects stateful reconnect.
- Client uses MessagePack only; adding JSON-only negotiation option is
  insufficient for actual Lazer clients. Referee hub remains JSON.
- Union workaround is mandatory: derived types serialized/deserialized
  through base union type must be encoded as `[unionKey, payload]` on
  both directions; omitting nested union wrappers breaks client
  deserialization (source comment in `SignalRWorkaroundTypes.cs`: new
  derived types must be added to mapping). Our independent codec must
  support every current union and future compatibility failure mode.
- `APIMod.Settings` non-empty wire layout (§ messagepack-schema 2.2) is
  unresolved/risky; current Nagoya parser accepts only map/nil while
  pinned client writes custom formatter array. Do not claim mod-settings
  compatibility without fixture/lab.
- Exact `HubException` message string framing from a Rust server vs
  .NET SignalR client parser is [U]; see `open-questions.md`.
- `ClientVersionChecker` enables build hash enforcement by env; a local
  independent server must decide whether to enforce and how to seed
  `osu_builds` (or leave disabled). Do not fabricate build acceptance.
- Upstream `RefereeHub` full JSON event/method schema not exhaustively
  listed here; only relation to multiplayer captured; see source
  `Hubs/Referee/*` for an implementation pass if tournament tooling is
  in scope.
