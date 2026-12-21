# Reconnection, connection ownership and state synchronization

Pinned sources: `ppy/osu-server-spectator @ 69129dd`
`ConcurrentConnectionLimiter.cs`, `Entities/ConnectionState.cs`,
`Entities/EntityStore.cs`, `Hubs/StatefulUserHub.cs`,
`Hubs/Multiplayer/MultiplayerHub.cs`,
`Hubs/Spectator/SpectatorHub.cs`,
`Hubs/Metadata/MetadataHub.cs`, `GracefulShutdownManager.cs`,
`Startup.cs`, `MultiplayerRoomController.cs`,
`ServerMultiplayerRoom.cs`, `Hubs/ScoreBuffer.cs`,
`Hubs/ScoreUploader.cs`; `ppy/osu @ 88a1332`
`Online/PersistentEndpointClientConnector.cs`,
`Online/HubClient.cs`, `Online/Multiplayer/MultiplayerClient.cs`,
`Online/Multiplayer/OnlineMultiplayerClient.cs`,
`Online/Spectator/SpectatorClient.cs`,
`Online/Spectator/OnlineSpectatorClient.cs`,
`Online/API/APIAccess.cs`.

Labels: **S** source-confirmed, **L** lab-observed, **I** inferred,
**U** unknown.

## 1. Connection lifecycle and ownership

### 1.1 Per-connection setup

1. Client connects WebSocket with `?id=<connectionId>` negotiated token;
   ASP.NET Core SignalR authenticates/authorizes hub method via JWT
   scheme; `ConcurrentConnectionLimiter.OnConnectedAsync` registers user
   connection state **before** hub's `OnConnectedAsync` [S: filters order
   in `Startup.cs`].
2. `ConnectionState` (`Entities/ConnectionState.cs`) is per-user and
   shared across all `StatefulUserHub` types:
   - `ClientSessionId: Guid?` from request header
     `X-Client-Session-ID` if valid GUID;
   - `TokenId` from JWT `jti` claim (fallback for legacy clients);
   - `ConnectionIds: Dictionary<Type, string>` mapping hub type (runtime
     `Hub` class) to that hub's current connection id.
3. `ConcurrentConnectionLimiter.registerConnection`:
   - no existing state → create `ConnectionState`; log first client.
   - existing state and `IsConnectionFromSameClient(context)` (same
     non-empty `ClientSessionId`, else same `jti`): log subsequent
     connection from same client; simply replace the hub's connection id
     in `ConnectionIds` (no `DisconnectRequested` sent; old connection is
     orphaned and cannot invoke methods).
   - existing state from a different client instance: log "connection
     from new client instance, dropping existing state"; for every
     stateful hub type present in `ConnectionIds`, send
     `DisconnectRequested` callback to old connection id via
     corresponding `IHubContext<T>.Clients.Client(id)` (fire-and-forget
     `SendCoreAsync`), then replace `ConnectionState` with new one for
     this context.
4. `StatefulUserHub.OnConnectedAsync` (after limiter) calls
   `cleanUpState(isDisconnect:false)`:
   - `UserStates.GetForUse(userId)` (if missing returns; no error);
   - if previous state exists, regardless of connection id when not
     disconnect, calls virtual `CleanUpState(usage)` (hub-specific leave
     room / end spectator session / metadata presence cleanup), then
     `usage.Destroy()` and logs cleanup; exceptions during connect
     cleanup are logged and connection aborted (`Context.Abort()`,
     rethrown) so a bad state prevents reconnect until fixed.
   - Derived `MultiplayerHub.OnConnectedAsync` then creates a new
     `MultiplayerClientState(connectionId, userId)`; `MetadataHub` creates
     new MetadataClientState, logs login, sends DailyChallengeUpdated and
     refreshes friends; `SpectatorClientState` is created lazily on first
     `GetOrCreateLocalUserState` call in spectator methods, not
     immediately in SpectatorHub `OnConnectedAsync` (base only cleanup).
5. Per-invocation `ConcurrentConnectionLimiter.InvokeMethodAsync`:
   checks `ConnectionState.ExistingConnectionMatches(invocationContext)`
   for that hub type and current connection id; if not, throws
   `InvalidStateForConnectionException` with method display string. Thus a
   superseded connection cannot invoke methods even before socket closes.

### 1.2 Disconnect handling

1. `StatefulUserHub.OnDisconnectedAsync` calls base then
   `cleanUpState(isDisconnect:true)`:
   - gets current state by user id; if none returns. If `usage.Item`
     exists: if `isDisconnect && usage.Item.ConnectionId !=
     Context.ConnectionId` → log "Disconnect state cleanup aborted due to
     newer connection owning state" and return (do not clear new
     connection's state).
   - otherwise calls `CleanUpState(usage)` then `usage.Destroy()` (or
     `finally` destroys after cleanup). For `MultiplayerHub.CleanUpState`:
     remove from matchmaking queue (`RemoveFromQueueAsync(state.Item)`
     only queue, not lobby? check service), if `CurrentRoomID != null`
     invoke `MultiplayerRoomController.LeaveRoom(state.Item, roomUsage)`
     (full leave/host migration/disband/results transitions); then base.
     For `SpectatorHub.CleanUpState`: if active State != null broadcast
     finish (`endPlaySession`, converts Playing→Quit) and for each watched
     user notify target `UserEndedWatching`; then base. For
     `MetadataHub.CleanUpState`: if visible presence broadcast offline
     (`UserPresenceUpdated(userId,null)`), unregister all multiplayer room
     stats subscriptions, then base.
2. `ConcurrentConnectionLimiter.OnDisconnectedAsync`: **only if
   `exception == null`** (clean close) calls `unregisterConnection`:
   finds user state, if existing connection matches context removes hub
   type from `ConnectionIds`; if dictionary empty destroys state. If
   `exception != null` (unclean transport failure) it does **not**
   unregister (comment in source notes TODO never cleaned up fully
   leading to gradual state leakage); state map entry persists until a
   later clean disconnect/reconnect replaces it. Hub state cleanup still
   executed by `StatefulUserHub.OnDisconnectedAsync` regardless of
   exception. Track this operational leak.
3. `ConcurrentConnectionLimiter` connection id is checked for every hub
   invocation; a connection with missing `ConnectionState` entry throws
   `InvalidStateForConnectionException`? `GetForUse` without
   `createOnMissing` would throw `KeyNotFoundException` if missing;
   code checks `if (userState.Item?.ExistingConnectionMatches(...) !=
   true) throw InvalidStateForConnectionException`, but `GetForUse` might
   throw KeyNotFound first if state destroyed; same failure class [S].

### 1.3 Server shutdown and graceful drain [S: `GracefulShutdownManager.cs`]

- On `ApplicationStopping`, `shutdownSafely`:
  1. dispose `BuildUserCountUpdater`;
  2. call `StopAcceptingEntities()` on dependent stores:
     `EntityStore<ServerMultiplayerRoom>`, `EntityStore<SpectatorClientState>`,
     `ScoreBuffer`, `ScoreUploader`, `EntityStore<MetadataClientState>`.
     New entity creation after this throws `ServerShuttingDownException`
     (HubException message `"Server is shutting down."`). Not stopped:
     `MultiplayerClientState`/`RefereeClientState` stores (comment:
     allow existing rooms/users to function until disbanded).
  3. broadcast `ServerShuttingDown` (`IStatefulUserHubClient`) to **all**
     connections of `metadata`, `spectator`, `multiplayer` hubs
     (`Clients.All.SendCoreAsync(nameof(ServerShuttingDown), [])`).
     RefereeHub not included in that list [S]; no referee shutdown event
     broadcast.
  4. for all existing rooms: start `ServerShuttingDownCountdown` with
     `Remaining = TIME_BEFORE_FORCEFUL_SHUTDOWN` (6 hours) via
     `StartCountdown`; broadcasts `MatchEvent(CountdownStartedEvent)` to
     room members and referee countdown event.
  5. loop sleeping 10 s until sum of `RemainingUsages` on dependent
     stores reaches 0 (or 6 h elapsed); logs progress; then shutdown
     proceeds. `Startup.cs` sets HostOptions `ShutdownTimeout = 6h + 1m`.
- Client `ServerShuttingDown` handling [S]:
  - `MultiplayerClient`: `this.ReconnectWhenReady(IsConnected, () =>
    room == null, Reconnect)` scheduler background task logs, waits in
    10 s loops until `Room == null`, then if connection hasn't already
    reconnected calls `Reconnect()`; client typically sees
    `ServerShuttingDownCountdown` in `MatchEvent` and shows
    `ServerShutdownNotification` countdown text; user can leave room to
    trigger reconnect; if connection drops meanwhile `ReconnectWhenReady`
    marks `didReconnect` on `IsConnected` change and skips explicit
    reconnect.
  - `SpectatorClient`: waits until `!isPlaying &&
    watchedUsersRefCounts.Count == 0`, then `Reconnect()`.
  - `OnlineMultiplayerClient.CreateRoomInternal`/`JoinRoomInternal` and
    `OnlineSpectatorClient.BeginPlayingInternal` catch HubException with
    `GetHubExceptionMessage() == HubClientConnector.SERVER_SHUTDOWN_MESSAGE`
    (`"Server is shutting down."`), call `connector.Reconnect()`, then
    retry the invocation once (recursive). Other exceptions rethrow (or
    false/log for Begin).
- Client `ServerShuttingDown` event not part of Lazer UI aside from
  MultiplayerClient `ServerShuttingDownCountdown` notification; server
  shutdown may be split/rolling deployment in production.

## 2. Client transport reconnect behavior [S]

`PersistentEndpointClientConnector` (base for `HubClientConnector`):

- `Start()` binds API state changes; on `APIState.Online` or
  `RequiresSecondFactorAuth` runs `connect()`; `APIState.Offline`
  disconnects (and disposes current connection) without reconnect.
- `connect()` guarded by `SemaphoreSlim(10000 ms)`; while API state online/
  second factor:
  - disposes previous connection and creates a new one each attempt by
    calling `BuildConnectionAsync` (new `HubConnection` from
    `HubClientConnector`, re-reads `API.AccessToken` via
    `AccessTokenProvider`, attaches `X-Osu-Version-Hash` and
    `X-Client-Session-ID` headers);
  - `ConnectAsync(cancellationToken)`: starts SignalR connection
    (negotiation/WebSocket). Logs `connected!` on success; sets
    `IsConnected.Value = true`; returns.
  - on error/exception calls `handleErrorAndDelay`: delay =
    `retryDelay * RNG.NextDouble(0.75,1.25)`; `retryDelay` starts 3000 ms
    after reset on new connect attempt and grows `Math.Min(120000,
    (int)(retryDelay * 1.5))` before next delay; logs; waits delay; loops.
  - cancellation throws; `onConnectionClosed(exception, cancellationToken)`
    disconnects, handles error/delay if exception non-null, then if not
    cancelled runs `connect()` in background (auto reconnect).
- `HubClientConnector` explicit `IHubClientConnector.Disconnect()` calls
  base `Disconnect()` then `API.Logout()` (shared API provider logout
  clears tokens across all clients in the process); this is what
  `OnlineSpectatorClient.DisconnectInternal` / MultiplayerClient
  disconnect path calls on `DisconnectRequested`? `MultiplayerClient`
  `DisconnectInternal` -> `connector.Disconnect()`; `IHubClientConnector`
  explicit implementation is invoked by `connector`? `IHubClientConnector`
  interface likely has `Disconnect`; `OnlineMultiplayerClient` field type
  `IHubClientConnector`, so yes `DisconnectInternal` calls
  `IHubClientConnector.Disconnect()` -> API.Logout [S/I: need verify
  interface signature; source `HubClientConnector` implements explicit].
  This means server `DisconnectRequested` (new client login) forces old
  client logout/disconnect all hubs; current `APIState` changes cascade
  disconnects of metadata/spectator connectors.
- `Reconnect()` public calls connector `Reconnect()` → `Task.Run(
  connectIfPossible)`; client `MultiplayerClient.Reconnect` and
  `SpectatorClient.Reconnect` delegate.
- Lab [L]: actual Lazer survived server restarts; notifications WS and
  metadata/spectator negotiate/WebSocket re-established automatically;
  backoff observed up to ~2 min, no duplicate sessions/corruption per
  report; exact reconnect timings not measured.
- Client `IsConnected` bound to `connector.IsConnected`; `MultiplayerClient`
  `load()`: when `IsConnected` becomes false, if `Room != null` calls
  `LeaveRoom().FireAndForget()` (clears Room/APIRoom synchronously then
  attempts hub LeaveRoom? `LeaveRoomInternal` returns cancelled if not
  connected; still resets local state); invokes
  `MatchmakingQueueLeft`. When connection reconnects, `MultiplayerClient`
  does **not** automatically rejoin/create room or restore matchmaking
  queue; UI returns to lounge; user must rejoin via fresh `JoinRoom`/
  `CreateRoom` (server returned snapshot).
- `SpectatorClient` `IsConnected` value changed:
  - false: clears `watchedUserStates` and `watchingUsers`;
  - true: re-issues `WatchUser` for every previously tracked refcount
    (server re-adds groups and replays active state) and if `isPlaying`
    re-sends `BeginPlayingInternal(currentScoreToken,currentState)` with
    comment "likely sent out of order after a reconnect scenario; needs
    further consideration." Pending frames/bundles queue persists? On
    disconnect local state not cleared for playing; frame send failures
    retry; on reconnect Begin re-establishes server token buffer; server
    old session cleanup ended old state (broadcast finish) if old
    connection cleaned; client then re-Begins same token. Duplicate
    `BeginPlaySessionV2` handling server side: `ScoreTokens` contains check
    prevents duplicate buffer add; but `clientState.State` overwritten and
    `UserBeganPlaying` broadcast again; old buffered score existing causes
    `TryAddAsync` false but no error. If server state was cleaned on
    disconnect (old connection closed), new connection starts fresh and
    re-adds buffer (prior frames lost if not uploaded yet) [S/I].

## 3. State resynchronization for multiplayer rooms

### 3.1 Snapshot on join/create

[S: `MultiplayerRoomController` `TakeSnapshot`, `MultiplayerClient.setupJoinedRoom`]

- `CreateRoom`/`JoinRoomWithPassword` return a **full
  `MultiplayerRoom` snapshot**. `TakeSnapshot()` in
  `ServerMultiplayerRoom`:
  1. for each `countdown` in `ActiveCountdowns`, recomputes
     `countdown.TimeRemaining = max(0, StartTime + Duration - now)`;
  2. MessagePack-serializes the live `ServerMultiplayerRoom` as
     `MultiplayerRoom` using `SignalRUnionWorkaroundResolver` options and
     immediately deserializes back to `MultiplayerRoom` (deep copy,
     avoiding returning internal live references);
  3. snapshot includes `RoomID`, `State`, `Settings`, `Users` (with
     states/availability/mods/match states/style/votes/roles),
     `Host`, `MatchState`, `Playlist`, `ActiveCountdowns`, `ChannelID`.
- `MultiplayerClient.setupJoinedRoom`:
  - populates API user info for snapshot users+host via REST
    `GET /users?ids[]=...` (chunks ≤50) — if lookup fails, `User` stays
    null; hub data remains;
  - cancels/task chain ensures single join/leave operation;
  - on update thread, if `Room == null`, sets `Room = snapshot`,
    `APIRoom = apiRoom`, drains `pendingRequests` queue both before and
    after initial copying, applies snapshot fields to `APIRoom`
    (`RoomID`, `ChannelId`, `Host`, `Playlist`, `CurrentPlaylistItem`,
    clears `EndDate` because server clears end date on join but client
    comment says null value never communicated), adds local user to
    `RecentParticipants`, updates playing ids, updates local room
    settings, posts server shutdown notification, `OnRoomJoined`.
  - Any room callback arriving before `Room` set is queued in
    `pendingRequests` (`handleRoomRequest`) and applied in arrival order
    after snapshot set; no sequence numbers.

### 3.2 No incremental resume / no event log replay

- Hub events (`UserJoined/Left/Kicked`, `SettingsChanged`, etc.) have no
  sequence numbers or acknowledgement/delivery guarantee; lost events
  cannot be reconstructed through hub. A disconnected client cannot
  resume an existing room session:
  - server tear-down of old connection state (`StatefulUserHub`
    OnDisconnected/cleanup) calls `MultiplayerRoomController.LeaveRoom`
    for the user → user removed, events broadcast to others, host
    migration/room disband/results transitions may happen;
  - client on `IsConnected=false` calls `LeaveRoom`/clears local room,
    and `MultiplayerClient` does not auto-rejoin.
- Recovery path is always **rejoin** via `JoinRoomWithPassword(roomId,
  password)` (or `CreateRoom` for new), which returns a fresh snapshot
  and applies room membership/chat via DB/LIO. If room disbanded/ended
  during disconnect, server returns error (`InvalidStateException` etc);
  client displays join failure.
- Reconnect while already joined (transport drop not yet processed server
  side or same client new connection):
  - same client session id new connection replaces `ConnectionIds`
    without `DisconnectRequested`; hub `OnConnectedAsync` still cleans
    old in-memory user state → leaves old room membership, so new
    connection has no room until rejoin; client sees IsConnected true
    after reconnect but local Room may have been cleared by false state
    event (or if rapid maybe not; `MultiplayerClient` load handler on
    false leaves room) [S/I].
  - Server connection state cache leak on unclean disconnect [S].
- State resync for blocked/hidden users: client resolves users via REST
  `GET /users?ids[]=...`; if a user becomes restricted/hidden, lookup
  may omit or empty; client handles missing user (Invited resolution
  returns if API user or room null; `PopulateUsers` silently skips absent
  IDs).

### 3.3 Match type states across restart/rejoin

- Room existence/settings/playlist mostly DB backed:
  - `ServerMultiplayerRoom.InitialiseAsync` reconstructs from
    `multiplayer_rooms` row (`name`, `password`, `type`, `queue_mode`,
    `auto_start_duration`, `auto_skip`, `max_participants`,
    `channel_id`, `tournament_mode`) and `multiplayer_playlist_items`
    rows (`ID`, owner, beatmap, checksum join, ruleset, mods JSON,
    freestyle, expired, order, played_at, difficulty rating). It clears
    `ends_at` (marks active) in DB and memory.
  - `multiplayer_rooms` `status` DB column persists state across process
    but initial in-memory `State` defaults to `Open` (property default
    from `MultiplayerRoom`? `Base` Room state default likely Open=0);
    `InitialiseAsync` does not read `status` back into `State` [S] so
    room software state resets Open on reconstruction. `ChangeMatchType`
    initialises fresh controller based on settings/match type; transient
    match room/user state (slots/locked/team assignments/countdowns/ready
    votes/turn order/deck/cards/placement/phase) is recreated fresh.
    For standard controllers, slots are initialized from settings and
    current users (none loaded initially) ⇒ slots all empty; teams assigned
    when users join.
  - Users are **not** loaded from DB on reconstruction; `Users` starts
    empty, and joining users are added on join. `in_room` flags in
    `multiplayer_rooms_high` not used to rebuild users. If host replays
    joins after server restart, first join is not `isNewRoom` (room
    exists), so host assignment may remain null until someone? Wait
    `JoinRoomWithPassword` calls `RoomController.JoinRoom` with
    `isNewRoom:false`; room.Host starts null; `if (isNewRoom &&
    !matchmaking)` false → no Host set. DB room `user_id` host id is not
    loaded into `Host`! Thus after server restart, joining an existing
    realtime room yields room with no host and no host migration until
    someone? There is no code to set host on normal join except new room
    creation; `Host` stays null unless `TransferHost` attempted (target
    user exists; host changed) or match type TeamVersus? Standard new
    room initial host set in `joinOrCreateRoom` only when `isNewRoom`.
    This is an upstream crash-recovery gap [S] — document as limitation
    and open question; independent Nagoya should restore host from DB/
    room.user_id or assign first joiner deterministically (document
    divergence). Also matchmaking/ranked controllers require state.Users
    pre-populated by creating service; reconstructed matchmaking/ranked
    room loses pre-registered user map/deck; joins may be rejected by
    `UserCanJoin` unless state exists (empty) -> not joinable after
    restart; matchmaking room has `EndDate now+5min` background expiry.
  - Persistence gap in `UpdateRoomSettingsAsync`: SQL updates `name`,
    `password`, `type`, `queue_mode`, `max_participants` only; does not
    update `auto_start_duration` or `auto_skip`, so live settings changes
    to those fields are not durable across process restart [S]. Should
    be treated as upstream bug/open question; implement durable full
    settings and document compatibility.
  - Playlist expiration state persists; current item ID not stored in
    room row? `Settings.PlaylistItemId` in memory; `InitialiseAsync` does
    not set `Settings.PlaylistItemId` from DB! It loads settings without
    PlaylistItemId (default 0), then loads playlist; `ChangeMatchType`
    => controller initialise `updateCurrentItem()` computes next
    upcoming item and sets setting/emit; so current item reconstructed
    by order/expiry; `playlist_order` persists except host-only duplicate
    etc. Good approximate recovery [S/I].
  - `ServerMultiplayerRoom.TakeSnapshot` countdown `ActiveCountdowns`
    only in-memory; restart loses countdowns/votes/slots/lock/teams etc.
- Spectator replay state after restart: in-memory `ScoreBuffer` and
  `SpectatorClientState` lost; uploads waiting for score submission lost;
  score token itself persistent in Nagoya (ADR-0010) / upstream DB
  `score_tokens`; client reconnect can re-begin session. Nagoya replay
  upload actual-client test after restart in v0.4.3 only reconnect upload
  same token synthetic; see verification report.

## 4. Database and event consistency on failure

- Upstream uses transactions for some operations (`AddRoomParticipant`/
  `RemoveRoomParticipant`/playlist add SQL not transactional across room
  settings; DB errors swallowed in participant methods with comments
  "we don't really care failures"—state can drift from DB).
- `MultiplayerRoomController.joinOrCreateRoom` catches join failures and
  rolls back memory/DB participant; LIO room creation occurs before join
  and may create DB room/channel even if creator join later fails
  (disband tries rollback for new room; if `room` null?).
- SignalR `SendAsync` group sends awaited; no outbox; process crash after
  state change before event send/DB log loses notification; reconnect
  via snapshot recovers authoritative room state but not ephemeral UI
  notifications/events.
- Event logs `multiplayer_realtime_room_events` best-effort, async in
  places? `PostMatchStartedAsync` awaits `logToDatabase` (which catches);
  player join/leave log awaited; catches exceptions silently; room
  events sequence from REST reflects DB log order.
- Room creation LIO failures: `SharedInterop` retries 3 times on 5xx with
  1 s sleep; HMAC-SHA1 signature over URL including timestamp; error
  response JSON `{error}` used as HubException message; never fake
  success.

## 5. Open/uncertain reconnect items (see `open-questions.md`)

- Exact `IHubClientConnector.Disconnect()` effect (API.Logout) and
  cascading disconnects across all hubs needs confirmation from source
  interface file / actual client.
- Behavior when client receives `DisconnectRequested` while in room:
  MultiplayerClient `Disconnecting` event + `DisconnectInternal`; UI
  likely shows connection interrupted and server new session took over;
  no server message after `DisconnectRequested` guaranteed.
- Upstream server host restoration after restart is missing (host null
  gap); decide Nagoya recovery behavior and document divergence.
- Persistence of `auto_start_duration`/`auto_skip` absent in
  `UpdateRoomSettingsAsync`; do not claim restart persistence of those
  fields for upstream; Nagoya should persist all settings.
- Reconnect with multiple concurrent spectators/hub state cleanup race;
  lab evidence needed.
- SignalR long polling fallback: upstream negotiate/ASP.NET Core could
  support, Nagoya existing `nagoya-signalr` implements WebSocket only;
  Lazer uses WebSockets by default; long polling compatibility not
  required unless client configured `skipNegotiation`/transports
  [S client default; U].
