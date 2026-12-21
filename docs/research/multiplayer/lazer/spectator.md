# Lazer spectator hub and its relationship to multiplayer

Pinned sources: `ppy/osu-server-spectator @ 69129dd`
`Hubs/Spectator/SpectatorHub.cs`, `SpectatorClientState.cs`,
`ScoreProcessedSubscriber.cs`, `Hubs/StatefulUserHub.cs`,
`Hubs/ScoreBuffer.cs`, `Hubs/ScoreUploader.cs`, `Storage/*`,
`Startup.cs`; `ppy/osu @ 88a1332`
`Online/Spectator/ISpectatorServer.cs`, `ISpectatorClient.cs`,
`OnlineSpectatorClient.cs`, `SpectatorClient.cs`, `SpectatorState.cs`,
`SpectatedUserState.cs`, `FrameDataBundle.cs`, `FrameHeader.cs`,
`SpectatorUser.cs`, `Online/Multiplayer/IMultiplayerClient.cs`,
`Online/Metadata/*`; `docs/protocol/score-submission.md`,
`docs/adr/0014-spectator-replay-transport.md`.

Labels: **S** source-confirmed, **L** lab-observed, **I** inferred,
**U** unknown.

## 1. Hub identity and auth

- Hub endpoint `/spectator` (`Startup.cs` `MapHub<SpectatorHub>`,
  `AllowStatefulReconnects = true`). Lazer client URL examples:
  `DevelopmentEndpointConfiguration.SpectatorUrl = "{APIUrl}/signalr/spectator"`;
  `ProductionEndpointConfiguration.SpectatorUrl =
  "https://spectator.osu.ppy.sh/spectator"`. Negotiate path appends
  `/negotiate?negotiateVersion=1`; lab observed
  `POST /signalr/spectator/negotiate` [L: v0.4.x verification logs].
- Protocol: MessagePack only on this hub (`Startup.cs` removes JSON for
  `SpectatorHub`). Auth policy `LAZER_CLIENT_SCHEME`: OAuth Bearer JWT
  with `scopes="*"`, validated via DB token lookup (`ConfigureJwtBearerOptions`),
  JWT claims mapped to `osu_user_id`. Session/auth details shared with
  other hubs (see `signalr-contracts.md`).
- `SpectatorHub : StatefulUserHub<ISpectatorClient, SpectatorClientState>`
  (`[Authorize(LAZER_CLIENT_SCHEME)]`): one logical connection per user
  enforced by `ConcurrentConnectionLimiter`/`StatefulUserHub` (see
  `reconnect.md`).
- `SpectatorClientState`: connection/user identity, `State:
  SpectatorState?` (current active session as conveyed at start of play;
  if multiple score tokens, describes most recently started score),
  legacy `ScoreToken long?`, `ScoreTokens List<long>` max
  `MAX_STARTED_SCORES = 2` (oldest dropped and immediately processed
  when adding a third), `WatchedUsers HashSet<int>`, per-user state keyed
  by `UserId` in `EntityStore<SpectatorClientState>` [S].

## 2. Server methods (`ISpectatorServer`, client → server hub invocations)

All methods except legacy and frame sending use SignalR invocation with
completion when invoked by `OnlineSpectatorClient` [S]:

| Method | Signature | Completion | Source |
|---|---|---|---|
| `BeginPlaySession` (obsolete) | `(long? scoreToken, SpectatorState state)` | void | `ISpectatorServer`, `SpectatorHub` |
| `SendFrameData` (obsolete) | `(FrameDataBundle data)` | void | same |
| `EndPlaySession` (obsolete) | `(SpectatorState state)` | void | same |
| `BeginPlaySessionV2` | `(long? scoreToken, SpectatorState state)` | void | same |
| `SendFrameDataV2` | `(long? scoreToken, FrameDataBundle data)` | void (client uses `SendAsync`, no completion awaited) | same |
| `EndPlaySessionV2` | `(long? scoreToken, SpectatedUserState finalState)` | void | same |
| `StartWatchingUser` | `(int userId)` | void | same |
| `EndWatchingUser` | `(int userId)` | void | same |

Client `OnlineSpectatorClient` invokes via
`connection.InvokeAsync(nameof(...))` for Begin/End/Start/End watching
(waits completion) and `connection.SendAsync(nameof(SendFrameDataV2),...)`
for frames (fire-and-forget); `BeginPlayingInternal` catches any
exception and logs failure (return false; clears local state); if
`exception.GetHubExceptionMessage() == HubClientConnector.SERVER_SHUTDOWN_MESSAGE`
it reconnects and retries Begin once [S]. `ISpectatorServer` obsolete
comments say methods can be removed `20270102`; still present in pinned
revision.

### 2.1 Common argument validation [S: `SpectatorHub`

- `BeginPlaySession*`: `ArgumentNullException` if `state.MaximumStatistics
  == null` or `state.Mods == null`; each key in `MaximumStatistics` must
  be a defined `HitResult` (`ThrowIfInvalid`); `state.State` must be
  defined `SpectatedUserState`; if `state.RulesetID == null` or
  `state.BeatmapID == null` the session state is still stored in v2 (v1
  stores state+token then returns before ruleset/beatmap null checks? v1
  checks after setting state; v2 sets State then checks ruleset/beatmap
  return), **no score buffer created and no `UserBeganPlaying` broadcast
  occurs** (early return before group send) [S]. So playback with
  missing map/ruleset is silently unannounced.
- `ScoreToken != null`: DB lookup `GetUserIdFromScoreTokenAsync(token)`;
  v1/v2 compare returned user id to caller's user id; mismatch throws
  `InvalidOperationException("User id:{userId} attempted to start play
  with token not owned by them (token:{token} userId:{fromToken})")`.
  Note: null token is allowed (spectator-only/idle session without score
  upload); token that does not exist yields `userIdFromToken == null`,
  which differs from caller and throws in normal authenticated case;
  for unknown token with user id not null mismatch throws. [S]
- v2 with non-null token after ruleset/beatmap checks: loads beatmap by
  `GetBeatmapAsync(state.BeatmapID)`, username; missing username throws
  `ArgumentException(nameof(username))`; missing beatmap checksum/empty
  returns without buffering/broadcast? Code checks `if
  (string.IsNullOrEmpty(beatmap?.checksum)) return;` **before**
  `UserBeganPlaying` group broadcast (exception: also before? yes the
  broadcast is after using block, so return skips it) [S]. Builds initial
  `Score` from state mods, user, ruleset (legacy id -> ruleset info),
  beatmap info (online id, MD5, approved status), `MaximumStatistics`.
  Adds token to `ScoreTokens` if not present; if at max 2, dequeues oldest
  token from `ScoreBuffer`, `processScore(oldestScore)` (upload replay
  if eligible) and logs warning "Score for token ... was dropped from
  buffer due to exceeding limit"; then `scoreBuffer.TryAddAsync(token,
  score, beatmap)` (returns false if already present).
- Then group broadcast `UserBeganPlaying(userId, state)` to
  `watch:{userId}` group. Client watching that user gets it; user itself
  is usually not in its own watch group (unless self-watch).
- `SendFrameData*`: null-checks `data.Header`,
  `data.Header.ScoreProcessorStatistics`, `data.Header.Statistics`,
  `data.Header.Mods`, `data.Frames`; **no numeric bounds** in upstream
  (Nagoya adds bounds; documented divergence/operational hardening). v2
  with `scoreToken != null` requires token in client state
  `ScoreTokens` else throws `InvalidOperationException("Incorrect score
  token supplied.")` then `scoreBuffer.UpdateAsync(token, data)`. Null
  token updates nothing but still broadcasts frames to watchers [S].
  Broadcast `UserSentFrames(userId, data)` to `watch:{userId}` group
  after buffer update. v1 ignores token parameter and checks legacy
  `usage.Item?.ScoreToken != null`; updates buffer if so and broadcasts
  `UserSentFrames`. No sender validation on score token for null token;
  frame data accepted from any authenticated user and broadcast to their
  watchers.
- `EndPlaySessionV2(scoreToken, finalState)`: `finalState` must be
  defined enum; staged:
  - `shouldBroadcastEnd = scoreToken == null ||
    scoreToken == usage.Item?.ScoreTokens.LastOrDefault()`;
  - if token non-null: must be present in `ScoreTokens` else
    `InvalidOperationException("Incorrect score token supplied.")`;
    remove it; `buffered = await scoreBuffer.DequeueAsync(token)`; if
    null return (finally runs; `shouldBroadcastEnd` branch may clear
    state? `return` inside try still executes finally; in finally if
    state non-null && shouldBroadcastEnd -> `State = null`, so no end
    broadcast);
    else `processScore(token, buffered)` (may register score processed
    subscription and enqueue replay upload);
  - if `State != null && shouldBroadcastEnd`: set
    `State.State = finalState`; call `endPlaySession(userId, State)`
    which converts `Playing` final state to `Quit`? Wait
    `endPlaySession` checks `if (state.State == Playing) state.State =
    Quit`; sets state to finalState before call; if finalState is
    `Playing` (invalid? `SpectatedUserState` allows Playing; server does
    not reject Playing as finalState? `ThrowIfInvalid` only range checks)
    then broadcasts Quit; otherwise broadcasts finalState.
  - finally: if `shouldBroadcastEnd` set `usage.Item.State = null`.
  - If multiple tokens active: ending non-last token processes score and
    does not broadcast end/clear state; ending last or null broadcasts end
    and clears state.
- `EndPlaySession` v1 (obsolete): validates non-null MaximumStatistics/
  Mods, state defined; uses legacy `ScoreToken` single slot; if null token
  returns (inside try before finally? catches: `return` triggers finally
  which sets state/scoreToken null? Code in try returns if scoreToken ==
  null, finally clears state/token; then outer method returns before
  endPlaySession wait? The `return` exits method skipping call after
  using? In C# `return` inside using after try/finally exits entire
  method, so no group `endPlaySession` broadcast); dequeue score; if
  score null returns (again no broadcast); processes score; finally clears
  state/ScoreToken; then after using calls `endPlaySession(userId,
  state)` using the incoming `state` object (note state instance
  differs from usage.Item.State? v1 never sets clientState.State = state?
  It sets `clientState.State = state` in Begin v1; End uses passed state
  to broadcast finish, converts Playing->Quit only on passed state).
  Effects: `UserFinishedPlaying` broadcast.
- `processScore(token, buffered)` [S]:
  1. If no statistics entry where key `IsHit()` and count > 0 →
     return (no score-processed subscription, no replay upload).
  2. `await scoreProcessedSubscriber.RegisterForSingleScoreAsync(
     connectionId, userId, token)` — registers listener for processed
     score event (redis pubsub subscription in upstream) with 30 s
     timeout; if score already has `score_process_history` row, sends
     `UserScoreProcessed(userId, scoreId)` immediately to this connection
     (single delivery; timeout purged periodically).
  3. Beatmap status check: skip replay processing unless status between
     `BeatmapOnlineStatus.Ranked` and `BeatmapOnlineStatus.Loved`
     inclusive (`min_beatmap_status_for_replays = Ranked`,
     `max = Loved`). Unranked/qualified/unranked maps: no replay upload;
     score processing event may still be subscribed/delivered.
  4. Set `ScoreInfo.Date = UtcNow`, compute `Rank` with
     `StandardisedScoreMigrationTools.ComputeRank`. (Note server does not
     trust submitted rank for replay metadata; score submission still
     records client rank per REST pipeline.)
  5. `scoreUploader.EnqueueAsync(token, buffered)` — enqueue replay save.
- `ScoreUploader` [S]:
  - Bounded? upstream uses unbounded `Channel<UploadItem>` (Nagoya
    replaces with bounded resources); concurrency
    `ReplayUploaderConcurrency` (default 1); `SaveReplays` flag from
    env `SAVE_REPLAYS` (default false? static default false unless env
    true).
  - If `SaveReplays` false, `EnqueueAsync` returns without doing anything.
  - Each upload item has 30 s `TimeoutInterval` cancellation; read loop
    queries score by token (`GetScoreFromTokenAsync`); if not found and
    timeout expired drops; if found and not passed drops; if passed loads
    build for version string if build_id; sets ScoreInfo OnlineID,
    Passed; `scoreStorage.WriteAsync(item)` writes replay to
    `FileScoreStorage` path `{ReplaysPath}/...` or S3; then
    `db.MarkScoreHasReplay(score)` sets `has_replay=1`; meters.
  - If DB lookup not yet ready (score PUT race), retries after 100 ms until
    30 s timeout. If slam error, same retry logic except timeout cancel.
- `ScoreBuffer` [S]:
  - In-memory `EntityStore<BufferedScore>` keyed by score token id;
    `TryAddAsync` creates initial buffered score if not existing (false
    if exists); `UpdateAsync` merges `FrameHeader` fields into score:
    Accuracy, Statistics, MaxCombo, Combo, TotalScore, APIMods, and if
    non-null `TotalScoreWithoutMods` / `Pauses` (clears pauses list then
    adds), appends `data.Frames`; updates LastUpdated; `DequeueAsync`
    returns and removes buffer (null if missing); expiry loop every 5 s
    removes entries unused for 5 min (`TimeoutInterval=300000 ms`);
    explicitly notes keepalive/timeouts. `TryAddAsync` has byte/token
    validation? No bounds in upstream besides `ScoreBuffer` lifetime.
- `ScoreProcessedSubscriber` [S]:
  - Subscribes Redis channel `osu-channel:score:processed`; JSON payload
    `ScoreProcessed` with `ScoreId`; notifies single-score subscriptions
    for `ScoreId` → sends direct `UserScoreProcessed(userId, scoreId)`
    to the spectator connection; also forwards to multiplayer room
    watchers: DB lookup `GetMultiplayerRoomIdForScoreAsync(scoreId)` gives
    `(roomID, playlistItemID)`; if room has subscribers and score passed,
    computes `newRank` if user's new best high score (`GetUserBestScoreAsync`
    where `score_id == score.id`; rank from `GetUserRankInRoomAsync`),
    sends `MetadataHub.MultiplayerRoomScoreSet` event to metadata group
    `metadata:multiplayer-room-watchers:{roomId}` (see
    `MultiplayerRoomScoreSetEvent` fields); errors logged/dropped.
  - Single-score subscriptions have 30 s timer; if score processing
    event doesn't arrive before expiry subscription dropped.
  - `RegisterForMultiplayerRoomAsync(userId, roomId)` only accepts
    playlist rooms (`room.type == database_match_type.playlists`),
    otherwise logs error and returns unsupported (realtime/multiplayer
    rooms are not supported by this stats subscription in pinned
    revision). Registers user in in-memory dictionary, fanout via
    metadata hub; unregister on metadata disconnect/leave.
- `StartWatchingUser(userId)` [S]:
  1. Check caller restricted (`IsUserRestrictedAsync(caller)`) → throw
     `InvalidStateException("Can't spectate a user when restricted.")`.
  2. `checkUserToUserPermissionsAsync(target)`: target restricted ->
     invalid; either direction foe relation -> `UserBlockedException`;
     (unlike multiplayer invite, does NOT check PM opt-out).
  3. Try get target's `SpectatorClientState`:
     - if exists and `State != null`: send `UserBeganPlaying(targetId,
       state)` directly to caller (`Clients.Caller`) before adding caller
       to target's group (catch KeyNotFound if target untracked).
     - then get/create caller state; add `userId` to
       `WatchedUsers`.
  4. `Groups.AddToGroupAsync(callerConnectionId, "watch:{targetId}")`.
  5. Build `SpectatorUser { OnlineID=callerId, Username=db username }`;
     if username null return (do not notify target? group already joined
     and watched list updated; small inconsistency [S]); send
     `UserStartedWatching([watcher])` to target user
     (`Clients.User(targetId.ToString())`). Note target may have multiple
     connections? Stateful hub enforces one logical connection per user;
     SignalR `Clients.User` routes to all user connections in this app's
     user id provider; in normal single connection exact.
- `EndWatchingUser(userId)` [S]:
  - Remove connection from `watch:{userId}` group.
  - Get/create caller state; remove `userId` from `WatchedUsers` (no
    error if absent).
  - Send `UserEndedWatching(callerId)` to target user
    (`Clients.User(targetId)`). No group broadcast; no permission check.
- Disconnect cleanup (`CleanUpState`) [S]:
  - if state has active `State != null`: call `endPlaySession(userId,
    state)`; this broadcasts `UserFinishedPlaying` to watchers
    (`watch:{userId}`) after converting `Playing` to `Quit` (other final
    states left as stored).
  - for every `watchedUserId` in `WatchedUsers`: send
    `UserEndedWatching(ownerUserId)` to that watched user.
  - `State`/WatchedUsers are discarded with the client state entry.
- Connection state uniqueness: `StatefulUserHub.OnConnected` cleans old
  state for same user (new connection wins) and `ConcurrentConnectionLimiter`
  sends `DisconnectRequested` to old client if new client instance
  detected; `GetOrCreateLocalUserState` rejects if state belongs to
  different connection (`InvalidStateForConnectionException`). See
  `reconnect.md`.

## 3. Server-to-client callbacks (`ISpectatorClient`)

All are room/user-targeted invocations sent as SignalR callbacks
(no invocation id; client handlers bound in
`OnlineSpectatorClient.ConfigureConnection`; client returns completed
tasks after scheduling UI updates) [S]:

| Callback | Args | Trigger / recipient |
|---|---|---|
| `UserBeganPlaying` | `int userId, SpectatorState state` | When a user broadcasts start; sent to group `watch:{userId}`; also replayed directly to caller when `StartWatchingUser` finds active state |
| `UserFinishedPlaying` | `int userId, SpectatorState state` | When session ends (`EndPlaySessionV2` last/null token, `EndPlaySession` v1, or disconnect cleanup) to `watch:{userId}` group; state final transformed Playing→Quit |
| `UserSentFrames` | `int userId, FrameDataBundle data` | After accepting `SendFrameData*` (both tokenless and buffered) to `watch:{userId}` group |
| `UserScoreProcessed` | `int userId, long scoreId` | Single-score subscription when score processing event arrives (or immediately if already processed) to specific spectator connection; local client also Nagoya v0.4.3 emits after replay attachment |
| `UserStartedWatching` | `SpectatorUser[] users` | Sent to target user when another user calls `StartWatchingUser`; array contains watcher(s) (single item per call upstream) |
| `UserEndedWatching` | `int userId` | Sent to target user when watcher calls `EndWatchingUser` or watcher disconnects |
| `DisconnectRequested` (shared `IStatefulUserHubClient`) | none | New client instance for same user takes over; client invokes `Disconnecting` and disconnects |
| `ServerShuttingDown` (shared) | none | Server shutdown broadcast; client schedules reconnect when idle/no watched users/not playing |

Client-side handlers [S: `OnlineSpectatorClient.cs`, `SpectatorClient.cs`]:

- `SpectatorClient` maintains `watchedUsersRefCounts` (multi-watch ref
  counting), `watchedUserStates` dictionary for UI, `watchingUsers` list
  of `SpectatorUser` who watch local user, `isPlaying`,
  currentScoreToken/current beatmap/score/scoreProcessor, pending frames
  list, pendingFrameBundles queue.
- `WatchUser(userId)`: increments refcount; only first ref calls
  `WatchUserInternal` → `StartWatchingUser`. `StopWatchingUser`: refcount
  decrement; on zero removes state and calls `EndWatchingUser`. On
  connected state change to true, re-watches every user (loop per
  refcount) and if `isPlaying` re-sends `BeginPlaySessionV2` with current
  token/state (TODO comment says may be sent out-of-order after
  reconnect); on false clears watched states/watching users.
- `BeginPlaying(token, GameplayState, Score)`: copies score info into
  `currentState` (`BeatmapID`, `RulesetID`, `Mods` APIMod[] from score
  mods, `State=SpectatedUserState.Playing`, `MaximumStatistics`), sets
  current state and invokes `BeginPlaySessionV2`. Non-legacy rulesets
  skip spectator session (returns before setting state; `isPlaying`
  remains false). If Begin fails, clears state and resets
  BeatmapID/RulesetID/State Idle/MaximumStatistics empty.
- `HandleFrame(ReplayFrame)`: only while `isPlaying`; converts
  IConvertibleReplayFrame to legacy using current beatmap; deduplicates
  consecutive equivalent frames by replacing last; flushes when pending
  > 30 frames. Flush bundles built from `currentScore.ScoreInfo` and
  score processor statistics (`new FrameHeader(score,
  scoreProcessor.GetScoreProcessorStatistics())` includes
  TotalScore, Accuracy, Combo, MaxCombo, copied statistics, mods,
  TotalScoreWithoutMods, Pauses; ReceivedTime set later by server? In
  `FrameHeader` constructor `ReceivedTime` not set (default 0) until
  `SpectatorClient.UserSentFrames` sets `data.Frames[^1].Header =
  data.Header`; server may not set ReceivedTime; see open questions).
  `purgePendingFrames` drops pending frames if !isPlaying; builds
  FrameDataBundle, queues, sends serially via `SendFramesInternal`
  (`SendAsync` no wait for server result); failed send retried without
  dequeue; send interval ~200 ms in `Update`.
- `EndPlaying(token, GameplayState)`: if `isPlaying` flushes pending
  frames, clears score state, computes final `SpectatedUserState`:
  Passed if `state.HasPassed`, Failed if `state.HasFailed`, else Quit;
  sends `EndPlaySessionV2(token, finalState)` fire-and-forget.
- `Disconnecting` event/DisconnectRequested / ServerShuttingDown:
  `ServerShuttingDown` calls `ReconnectWhenReady(IsConnected, () =>
  !isPlaying && watchedUsersRefCounts.Count == 0, Reconnect)`, polling
  every 10 s until no playing/watches, then reconnect; if connection
  becomes connected meanwhile aborts reconnect; client `DisconnectRequested`
  invokes Disconnecting and `DisconnectInternal` (connector disconnect,
  API logout only for hub connector API? `IHubClientConnector.Disconnect`
  invokes `API.Logout` in `HubClientConnector`? `OnlineSpectatorClient`
  calls `connector.Disconnect()`; `HubClientConnector` explicit
  `IHubClientConnector.Disconnect` calls Disconnect + API.Logout — note
  shared API state effect on all hubs [S]; verify reconnect flow).
- `OnUserScoreProcessed` raises UI statistics update event; client does not
  retry dropped score processed events; `UserStatisticsWatcher` refreshes
  user stats for local score submission.

## 4. Relationship to multiplayer

There are three interacting realtime surfaces:

1. **Multiplayer room gameplay uses `/spectator` for replay transport.**
   A player in a multiplayer room (and matchmaking/ranked play) obtains a
   room playlist score token via REST (`POST
   /api/v2/rooms/{room}/playlist/{playlist}/scores`), then uses the same
   `SubmittingPlayer`/`RoomSubmittingPlayer` flow as playlists:
   `BeginPlaySessionV2` at gameplay start, `SendFrameDataV2` frames,
   HTTP score `PUT`, then `EndPlaySessionV2`. The `/spectator` hub
   validates token ownership from `score_tokens` (room tokens share the
   table), buffers/upload replay, and `ScoreProcessedSubscriber` links
   processed scores back to multiplayer room metadata watchers
   (`MultiplayerRoomScoreSetEvent`). The official server's
   `RegisterForMultiplayerRoomAsync` explicitly only accepts playlist
   rooms (`room.type == playlists`); realtime room stats events for
   score processing are [U]/unsupported in pinned revision; Nagoya can
   either follow or support both with documented compatibility.
2. **Multiplayer room "Spectating" state is separate from `/spectator`
   watching.** In a multiplayer room, a user can set
   `MultiplayerUserState.Spectating` (allowed from Idle/Ready) to be a
   room spectator rather than a player. When entering `Spectating` while
   room state is `WaitingForLoad` or `Playing`, server sends that user a
   direct `IMultiplayerClient.LoadRequested` so the client loads the
   current beatmap; the multi-spectator UI then watches players via
   `/spectator` `StartWatchingUser`/frame stream to render their input.
   The player's own client still sends replay frames to `/spectator` via
   `BeginPlaySessionV2`/`SendFrameDataV2` even when watched; spectators
   receive broadcasts from the `watch:{playerId}` group, not through the
   `/multiplayer` hub [S: `ServerMultiplayerRoom.ChangeUserState`,
   `MultiplayerEventDispatcher.PostSpectatedMatchInProgressAsync`,
   `Multiplayer/Spectate/*` clients].
3. **Metadata hub ties room score statistics/events to clients.** Clients
   in playlist rooms subscribe via `/metadata` `BeginWatchingMultiplayerRoom(
   roomId)` and receive initial `MultiplayerPlaylistItemStats[]` plus
   `MultiplayerRoomScoreSetEvent` updates; this is a separate hub from
   `/multiplayer` and `/spectator` but shares the `MultiplayerEventDispatcher`/
   `ScoreProcessedSubscriber` data flow. Realtime multiplayer rooms do not
   use this metadata-watch path upstream (subscription rejects non-playlist
   types) [S].

`UserScoreProcessed` delivery to a spectator connection after replay
attachment in Nagoya v0.4.3 is a local implementation choice mirroring
official single-score subscription behavior; the official server sends
`UserScoreProcessed` when Redis score-processed message arrives (not tied
to replay attachment) [S; L for Nagoya actual-client replay upload].
`MultiplayerEventDispatcher` also logs room events (`game_started`,
`game_completed`, etc.) and posts referee shadow events unrelated to
`/spectator` state.

## 5. Existing Nagoya v0.4.3 subset and gaps [L docs/verification]

- Implemented on `/signalr/spectator`:
  `BeginPlaySessionV2`, `SendFrameDataV2`, `EndPlaySessionV2` with
  positional MessagePack decoding, bounds (4 sessions/connection, 1024
  frames/bundle, 300 000 frames/session, 1024 pauses, coordinate/time
  limits), `.osr` legacy serialize + LZMA via `lzma-rs`, attach through
  `ReplayService`, send `UserScoreProcessed(userId, scoreId)` after
  attach; score token ownership/beatmap/passed/ranked-status check;
  actual Lazer client uploaded scores 237/238 and fresh client downloaded/
  played replay 238.
- Not implemented: `StartWatchingUser` returns explicit
  `CompletionResult::Error("live spectating is not implemented")`;
  `EndWatchingUser` is an idempotent no-op; no `UserBeganPlaying`/
  `UserFinishedPlaying`/`UserSentFrames`/`UserStartedWatching`/
  `UserEndedWatching` broadcasts, no live spectator fan-out, no
  `ScoreBuffer` session expiry/multi-token semantics beyond bounded
  in-memory sessions, no score-processed subscriber/Redis dependency,
  no metadata room score event path. Legacy v1 methods are not
  implemented (clients should use V2). This tree specifies full contracts
  for independent implementation; do not claim full spectator
  compatibility until implemented and verified.

## 6. Compatibility limitations and edge cases

- Envelope-level score token is nullable in all V2 methods; null token
  sessions broadcast state/frames to watchers but buffer no score/replay;
  end with null token broadcasts finish for current state if
  `shouldBroadcastEnd` true. Multi-token sessions (max 2) have subtle
  ordering; see §2.1 and open questions.
- Upstream `ScoreBuffer`/`ScoreUploader` are unbounded channels and use
  in-memory state + Redis pubsub; an independent single-instance server
  can avoid Redis but must preserve `UserScoreProcessed` and
  `MultiplayerRoomScoreSetEvent` boundaries and bounded memory/drop
  policy; document if multi-instance deployed.
- `SaveReplays` defaults false unless env; when false replay frames buffered
  then dropped at upload enqueue; `has_replay` stays false. Nagoya
  configuration has its own replay storage knobs (ADR-0014); compatibility
  requires `has_replay` honest.
- `FrameHeader.ReceivedTime` is not set by upstream `ScoreBuffer` or
  `ScoreUploader`? It is part of frame header from client; server
  serializer fields `ReceivedTime` in code comments says "time at which
  this frame was received by server" but upstream does not overwrite it
  in `ScoreBuffer.UpdateAsync` (only Nagoya parser accepts it; [S]
  check). Do not claim server-sourced timestamp; client header value is
  accepted as-is upstream; Nagoya `.osr` metadata uses own submitted
  timestamp/header. Track in open questions.
- Frame dedup/limits are client behaviors; server accepts arbitrary
  frame counts unless operational bounds added (Nagoya adds bounds).
  Spectator broadcast of every `SendFrameDataV2` has no backpressure
  upstream; use bounded queues in independent implementer and drop/reject
  documented.
- Token ownership validation uses `score_tokens` table `user_id`; token
  not yet consumed/submitted is valid for Begin; replay upload after End
  waits/retries for score row.
- Existing Nagoya `ScoreUploader` timeout semantics differ (30 s retry
  in upstream vs immediate upload after End with bounded in-memory state);
  these are operational choices, not wire contract; compatibility
  claims must specify observed behavior.
