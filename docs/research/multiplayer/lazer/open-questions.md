# Open questions and evidence gaps

Everything here is unresolved or requires verification before an
independent implementation may claim compatibility. Status tags:
**[S-quirk]** confirmed in pinned source but possibly a defect/edge;
**[U]** unknown; **[I]** inferred only. Each item lists impact and the
smallest useful verification.

## 1. Serialization and transport

1. **[S-quirk][U] Non-empty `APIMod.Settings` encoding.**
   `ModSettingsDictionaryFormatter.Serialize` writes
   `WriteArrayHeader(value.Count)` followed by `Count` key/value pairs.
   Empty dictionary is `[]`; non-empty appears to emit an array header
   smaller than the number of tokens written. `Deserialize` reads
   `itemCount` key/value pairs. Also existing Nagoya spectator decoder
   accepts only nil or map, while upstream emits arrays.
   *Verify*: C# helper using pinned MessagePack-CSharp version to serialize
   `APIMod` with a non-default mod setting (e.g. DT speed change) and
   inspect bytes / deserialize with pinned client; actual Lazer capture
   with a setting-bearing mod. Until then fail closed or preserve opaque
   bounded bytes; document array acceptance requirement for multiplayer
   mods (even empty settings).
2. **[U] MessagePack array length omission/defaults.**
   Confirm whether MessagePack-CSharp server/client emit every trailing
   key (including nil) for nullable members (`FrameHeader` keys 6-9,
   `MultiplayerRoomSettings.MaxParticipants`, `MatchState`, etc.) and
   whether shorter arrays deserialize with defaults or throw. Existing
   Nagoya parser is lenient for trailing fields; strict implementations
   need exact policy.
   *Verify*: capture real `MultiplayerRoom` snapshot and `FrameDataBundle`
   from a client/server; cross-check default resolver behavior.
3. **[I][U] `ValueTuple` and empty `[MessagePackObject]` encodings.**
   `MatchmakingLobbyStatus.RatingDistribution` is `(int Rating,int Count)[]`
   (inferred `[rating,count]` arrays); empty response classes
   (`MatchmakingJoinLobbyResponse`, `MatchmakingAcceptDuelResponse`, etc.)
   inferred empty arrays `[]`. Confirm with a tiny serialized fixture.
4. **[U] Exact SignalR negotiate response and transport list.**
   `fixtures/signalr_negotiate_response.json` is synthetic derived from
   ASP.NET Core conventions; exact upstream deployment proxy paths
   (`/signalr/{hub}` vs hub root `/spectator`), `negotiateVersion=0`
   behavior, redirects, available transport fields/`transferFormats`
   (Text/Binary) were not captured in repository lab evidence. Lab
   historically observed `/signalr/metadata/negotiate?negotiateVersion=1`
   200 and WS tunnel, and `/signalr/spectator`/`multiplayer` 404 at old
   versions. Confirm whether `negotiateVersion` omitted/0 changes
   `connectionToken` presence and whether long polling/SSE transports
   are required by any supported client.
5. **[U] WebSocket access token location.**
   Lazer scheme `ConfigureJwtBearerOptions` has no custom query-token
   `OnMessageReceived` (unlike referee scheme), while clients in WebSocket
   scenarios often pass query `access_token`. Lab proxy connection URL
   was not inspected for token query/header. Confirm whether official
   lazer uses `Authorization` header on WebSocket upgrade or query token
   in deployed proxy; Nagoya existing implementation accepts both. Do not
   expose tokens in logs.
6. **[U] Error string framing from Rust server vs .NET client.**
   `MultiplayerClientExtensions.GetHubExceptionMessage` strips prefix up
   to first `:` assuming `HubException.Message` shape like
   `"An unexpected error occurred invoking 'X' on the server.<Type>: <msg>"`.
   If our server sends completion error string directly and it contains a
   colon (`"Incompatible mods were selected: DT"`), client UI parser may
   truncate it. Need observe actual client error handling against a local
   SignalR error completion, including `HubException` vs generic exception
   and whether detailed errors are enabled. Decide exact server error
   string wrapper compatible with client parser and document.
7. **[U] Native DateTimeOffset timestamp extension vs array.**
   Existing ADR-0014 says MessagePack-CSharp `DateTimeOffset` emits
   `[timestamp-ext, offsetMinutes]` and accepted fixtures use that. Confirm
   both server and client pinned MessagePack-CSharp version for all
   `DateTimeOffset?` fields (PlaylistItem.PlayedAt, MatchmakingUser.
   AbandonedAt, FrameHeader.ReceivedTime) in snapshots/events.
8. **[S-quirk] `Guid` casing/form in `RankedPlayCardItem.ID`.**
   MessagePack-CSharp `GuidFormatter` writes 36-char hyphenated strings;
   exact case/format for client comparison should be confirmed with
   discard/play capture (clients compare Guid structs after parse; case
   insensitive expected).
9. **[U] Integer vs string HitResult keys and MaxCombo int types.**
   Canonical MessagePack enum dictionary keys are ints; existing Nagoya
   accepts string names. Confirm real client never emits string keys in
   score/stat rectangles; preserve tolerant decoder optionally.
10. **[U] Limits/bounds upstream vs Nagoya.**
    Upstream has no numeric limits on spectator frames/headers, no bounded
    spectator outboxes/channels, and `ScoreUploader` unbounded channel.
    Nagoya security requirements mandate bounds. Exact thresholds/error
    behavior are implementation choices; verify actual client never
    exceeds chosen legal bounds (e.g. frame bundle 1024 frames @200 ms,
    pauses size, header size) and document divergence (reject/error vs
    drop) in compatibility notes.

## 2. Authentication, connection management and lifecycle

11. **[U] `ClientVersionChecker` production enablement and build lookup.**
    `CLIENT_CHECK_VERSION` default false; production deploy may set true
    and seed `osu_builds` hashes. Need know whether Nagoya deployments
    should enforce any build hash (and cannot embed ppy secrets). Also
    exact 82-char token/hash extraction rule observed in
    `HubCallerContextExtensions.GetVersionHash`; verify real client
    `X-Osu-Version-Hash` header value length/content. Related: `ClientCheck`
    token format/version in score submission.
12. **[U] `ClientVersionChecker` static connection map cleanup.**
    Map keyed by connection id; removal on `OnDisconnectedAsync` before
    cleanup. Verify reconnect with same connection id? (ASP.NET connection
    IDs unique per connection, so map grow/cleanup race?)
13. **[S-quirk][U] Unclean disconnect `ConnectionState` leak.**
    `ConcurrentConnectionLimiter.OnDisconnectedAsync` does not unregister
    when `exception != null`, leaving user connection state entry; future
    connect behavior depends same/different client session. Nagoya should
    clean up bounded state; verify no legitimate reconnect requires stale
    entry. Also what happens when old connection invokes after being
    superseded (expected `InvalidStateForConnectionException`; actual
    client handling/retry).
14. **[U] `DisconnectRequested` side effect / shared API logout.**
    `HubClientConnector` explicit `IHubClientConnector.Disconnect()` calls
    `API.Logout()`; confirm whether `MultiplayerClient.DisconnectInternal`
    / `SpectatorClient` call path causes global API logout and cascading
    disconnect of metadata/notifications, and whether actual client
    reconnects after being superseded by its own other session. Verify
    user experience/state cleanup and if Nagoya must send
    `DisconnectRequested` differently to avoid logging out existing client.
15. **[U] Server shutdown client behavior for lobby/queued users.**
    `MultiplayerClient.ServerShuttingDown` calls `ReconnectWhenReady`
    waiting `room == null`; a user sitting in lobby (room null) triggers
    immediate reconnect; in room waits until user leaves; spectator waits
    watches/playing end. Confirm actual behavior when server goes down
    abruptly vs graceful and whether `ServerShuttingDown`/room countdown
    delivery order matters. Also RefereeHub receives no
    `ServerShuttingDown` broadcast upstream; confirm if needed.
16. **[U] Long-polling transport.** Nagoya implements WebSockets only;
    whether any real Lazer deployment/platform (iOS/Android/browser?)
    negotiates long polling or skipNegotiation. Pinned client uses
    Microsoft SignalR client default; confirm platforms used in Nagoya
    lab (macOS/Linux desktop) only WebSocket. Document unsupported
    transports honestly.

## 3. Room state, permissions and persistence

17. **[S-quirk][U] Host restoration after server restart.**
    `ServerMultiplayerRoom.InitialiseAsync` loads DB room settings/
    playlist but sets `Host = null` and `Users` empty; `JoinRoom` uses
    `isNewRoom=false` so no host assignment. After restart, joining a
    reinitialized room leaves host null (unless/until a referee/transfer
    path sets it). Confirm desired compatibility vs fix; independent
    Nagoya should restore host from DB `user_id` and define rejoin
    behavior. Also check match controllers whose `UserCanJoin` relies on
    regenerated state (matchmaking/ranked cannot rejoin after restart;
    confirm intended room end expiry).
18. **[S-quirk][U] `UpdateRoomSettingsAsync` omits `auto_start_duration`
    and `auto_skip`.**
    Live `ChangeSettings` updates these in memory but DB SQL updates only
    name/password/type/queue_mode/max_participants. Confirm whether other
    code paths persist them or restart reverts; decide Nagoya persists all
    fields (security/correctness improvement, document divergence).
19. **[S-quirk][U] `EditPlaylistItem` accepts client `Expired`/`PlayedAt`
    in memory replacement while DB update ignores them.**
    Confirm actual client always sends current values; Nagoya should
    preserve server-owned fields and test divergence. Also Edit sets
    `OwnerID` to editor, which may alter limits; confirm intended.
20. **[S-quirk][U] `SetLockStateRequest`/`RollRequest` and style/mod
    requests lack host/referee checks in upstream.**
    `StandardMatchController.HandleUserRequest` allows any room user to
    toggle lock or roll; `ChangeUserStyle/Mods` allow each own user as
    expected; referee restrictions exist. Decide whether to preserve exact
    upstream permissive behavior for compatibility or enforce host/referee
    and document divergence (cybersecurity/maintainability policy may
    prefer enforce; confirm no Lazer normal UI relies on non-host lock).
    Also `ChangeTeamRequest`/slot locked checks.
21. **[U] Referee host transfer/ban/tournament-room permissions.**
    RefereeHub has many methods controlling rooms; `MultiplayerHub` has
    only Kick/Transfer/Invite/Start/Abort etc. Confirm whether
    tournament-mode host fixed or transferable via MultiplayerHub
    (controller auto-transfer disabled but explicit hub TransferHost
    allows host/referee), and ban persistence/disassociation semantics.
22. **[S-quirk][U] Join room before host / hostless DB room.**
    `MultiplayerRoomController` comment drops join before host; if a room
    exists in DB and first join isn't creator (`isNewRoom=false`), host is
    not assigned. Confirm intended flow (only creator ever has room id
    via hub before sharing? invitations fetch room id after creation, so
    normally creator first). Nagoya should define deterministic behavior
    when DB room exists with no in-memory host (e.g. restore from DB
    host_user_id).
23. **[U] Max participants/room limits configuration values.**
    Config values (`max_participants_limit`, `max_attempts_limit`,
    `max_items_in_playlist`, `max_playlists`, max tournament rooms,
    room close grace, score submission grace 5 min) are deployment config
    in osu-web; defaults not all in pinned source. Choose Nagoya defaults
    (documented config) and verify against client expectations; limit
    `MAX_PARTICIPANTS_LIMIT=16`, name 100, host/guest playlist 50/3 are in
    spectator source.
24. **[U] Duplicate/expired playlist ordering edge cases.**
    `StandardMatchController.updatePlaylistOrder` ushort overflow/order
    with >65535 active impossible via limits but verify assumptions;
    `AllPlayersRoundRobin` firstSetOrder mapping/ties exact algorithm
    needed; source test not copied—create independent fixtures to verify
    expected order against running upstream or reason from code.
    Also `RemovePlaylistItem` when removing non-current item before
    current index recomputes index from `UpcomingItems.First()` (can
    throw if playlist becomes empty? server blocks only-1 current item
    removal; removing non-current while current is only upcoming?
    `UpcomingItems.First()` exists current; edge if removing last
    non-expired non-current? current exists so okay; verify).
25. **[S-quirk][U] `ServerMultiplayerRoom.EndMatchAsync` expires unplayed
    items with no score link and sets participant count from room high
    rows; playlist history/event playlist items depend on score links.
    Confirm cleanup expectations and DB column constraints.**
26. **[U] Checkpoint 0 playlist vs realtime `PlaylistItem.MaxAttempts`
    not represented in hub MessagePack model.**
    Confirm realtime room creation/setting/editing never needs per-item
    max attempts from Lazer hub; playlist rooms send it REST. Roster of
    currently in-room users not persisted separately in upstream (only
    boolean in_room in room high); design Nagoya schema and behavior for
    restart (see #17).

## 4. Countdown, match and score lifecycle

27. **[S-quirk][U] `StartMatch` no-ready behavior differs hub vs static.**
    Hub throws `"Can't start match when no users are ready."` before
    static call; static auto/referee/countdown path silently advances
    match controller (`HandleGameplayCompleted`) and returns. Confirm
    intended client/referee/auto behavior and Nagoya parity choices.
28. **[S-quirk][U] Negative/zero countdown durations.**
    `StartMatchCountdownRequest.Duration` not range-validated; `TimeSpan`
    negative task delay may throw/complete; `StartCountdown` stores
    duration and uses Task.Delay; `FinishWithCountdown` in ranked play
    skips countdown <=0 but standard doesn't. Confirm behavior and add
    sensible validation in Nagoya (document divergence).
29. **[S-quirk][U] `AbortGameplay` state transition vs `ensureValidStateSwitch`.**
    Hub/room calls `ChangeAndBroadcastUserState` directly bypassing
    validation; ensure internal abort paths intentionally allow Idle from
    gameplay while client request `ChangeState(Idle)` forbids. Confirm no
    hidden path allows client to call room internal method directly; in
    Nagoya model explicit server abort API distinct from client state
    request.
30. **[S-quirk][U] `VoteToSkipIntro` repeated `VoteToSkipIntroPassed`
    broadcasts and tie formula.**
    Threshold `floor(playing/2)+1`; repeated vote call after all voted
    still calls `checkVotesToSkipPassed` (change returns early inside
    helper but outer `VoteToSkipIntro` calls check unconditionally) → can
    re-broadcast passed. Confirm client idempotency and decide Nagoya
    emit-once semantics + compatibility impact. Also count only Playing
    users; what if all abort/spectate? remove user triggers check.
31. **[U] Score token / submission timing and idempotency semantics.**
    Client token created at player load before gameplay; if Play pressed
    multiple times or fail/retry, tokens/attempt increments occur at
    token POST even if never submitted. Confirm retry/leave behavior,
    attempt counting expectations, expiry TTL client-side. PUT idempotent
    returns existing score even if request body differs; server responds
    200 same score; confirm auth/error status for duplicate/expired.
    Also `rank` validation list and failed forced `F`; JSON statistics
    key spellings/aliases (HitResult EnumMember vs legacy names) and
    max stats conservation checks in upstream vs Nagoya shared scoring
    differences (Nagoya v0.4.1 server-recomputed accuracy/pp may reject
    or differ; document cross-client compatibility).
32. **[U] Upstream score processing/replay timing/races.**
    `ScoresController@update` enqueues client token processing; Redis
    `osu-channel:score:processed` arrives possibly before/after
    `EndPlaySessionV2`; `ScoreProcessedSubscriber` registration looks up
    score by token once; if score not yet in DB at registration, it logs
    drop and returns without retry (except race check before add if score
    exists). Confirm exactly when actual client calls EndPlaySessionV2
    relative to PUT response (client awaits PUT success before End), and
    whether replay uploader 30s retry handles DB delay. Nagoya v0.4.3
    sends `UserScoreProcessed` after replay attachment which may differ
    from upstream timing; decide compatible notification contract.
33. **[S-quirk][U] `FrameHeader.ReceivedTime` semantics.**
    Model doc says time at which frame received by server; upstream
    `ScoreBuffer.UpdateAsync` does not set it; client constructor leaves
    default then client sets? Existing test fixtures use fixed timestamp.
    Confirm actual client value/encoding and whether server should
    overwrite with server receipt time (Nagoya `.osr` metadata uses last
    header fields; do not assume).
34. **[U] Score uploader `SaveReplays` default/config and file layout.**
    Upstream `SAVE_REPLAYS` default false unless env; replay format
    presumed legacy `.osr` with possible lazer extension? Nagoya
    ADR-0014 implements `.osr` layout independently and actual client
    uploaded/replayed; confirm upstream file naming/storage and replay
    format details for edge cases (failed/unranked scores dropped).
35. **[U] Multiplayer score `ranked`/`preserve`/pp/indexing.**
    Upstream `ranked = passed && beatmap.approved > 0`; `preserve=true`;
    score processing/indexer/pp external; `MultiplayerScore` API shows
    stored `pp` maybe 0 until processed; metadata score-set event only for
    passed scores; client results UI polling expectations. Nagoya uses
    its own scoring/pp and partition policy (ADR-0007); document
    compatibility difference where scores may be server_computed and pp
    non-zero earlier. Also exact `ScoreData` JSON key ordering/shape for
    body and response (mods settings omission, zero statistics omitted by
    client `SoloScoreInfo.ForSubmission`) needs fixture tests.

## 5. Matchmaking, ranked play, spectator and metadata

36. **[U] Matchmaking algorithm and configuration completeness.**
    Queue search radius/rating bonus formula, pool seeding/DB schema,
    lobby status update interval, invite timeout/requeue/ban behavior,
    duel lifecycle early exits, matchmaking match ranking points (array
    placement_points length 8 for potentially lobby_size >8? out of range
    if >8 participants?), room end timing. Only wire/state behavior
    documented here; full compatibility requires implementation of queue
    service and DB models. Also `MatchmakingMatchController` stage
    WaitingForClientsBeatmapDownload retry loop could repeat indefinitely
    if not enough ready users; confirm timeout expectation.
37. **[U] Ranked play detailed rules and timing.**
    Card effect selection/deck DECK_SIZE=50, hand 5, stage durations,
    `FinishCardPlay`/`GameplayWarmup` double countdown behavior (Begin may
    call `FinishWithCountdown(10s)` when all ready, then `Enter` calls
    `FinishWithCountdown(Duration=2min)` immediately after Begin,
    potentially overwriting 10s countdown; verify actual behavior and
    whether intended), `Damages`/life clamping, `WinningUserId` tie/draw,
    skill rating update parameters, card hand replay processing/extent,
    stats `RecordMatch`/`RecordBeatmapResult`. Requires dedicated
    upstream tests/capture before claiming exact timings.
38. **[U] Spectator multi-token session semantics and final state.**
    V2 allows up to 2 started score tokens; ending oldest token before
    last processes replay but does not clear/broadcast end state; final
    state `Playing` accepted by `ThrowIfInvalid` and converted to Quit in
    broadcast; null token clears state only when shouldBroadcastEnd? Edge
    when `EndPlaySessionV2` gets round `scoreToken` not in list / empty
    state. Confirm with actual or unit-level upstream tests/config.
39. **[S-quirk][U] Spectator legacy v1 methods/current clients.**
    v1 `BeginPlaySession`/`SendFrameData`/`EndPlaySession` are marked
    obsolete removal 20270102; pinned client uses V2 `OnlineSpectatorClient`
    only; whether any supported client uses v1 unclear. Nagoya currently
    implements V2 subset only; decide whether v1 should honest-error or be
    implemented for compatibility.
40. **[U] Spectator `ScoreBuffer` header/score merge semantics.**
    Server updates score info from frame headers (Accuracy, Statistics,
    MaxCombo, Combo, TotalScore, APIMods, TotalScoreWithoutMods if
    non-null, Pauses if non-null) and appends frames; does not validate
    monotonic score/frames or maximum; replay encoder in Nagoya uses
    session maximum stats/last header. Confirm expected data precedence
    for `.osr` compatibility and missing/empty header cases.
41. **[U] Spectator watcher permissions and self-watch.**
    `StartWatchingUser` checks target restricted + block relations, not
    PM opt-out; allows watching self? no self check in code; client could
    start watching self; group includes own connection -> receives own
    `UserSentFrames` etc; confirm intended/edge. Also username lookup
    null returns early after group join/watched state updated, leaving
    target not notified; confirm.
42. **[U] Metadata room stats only playlist rooms and caching.**
    `ScoreProcessedSubscriber.RegisterForMultiplayerRoomAsync` rejects
    non-playlist room types; metadata hub `BeginWatchingMultiplayerRoom`
    may create cache entry/stats for unknown room and returns `[]`/zeros
    rather than error; `updateMultiplayerRoomStatsAsync` returns early on
    first item with no scores (loop bug: `return` exits whole method
    rather than continue to next item, leaving later items unprocessed
    until another invocation?) — verify and decide faithful behavior vs
    fix. Distribution bins/score distribution counting/cumulative score
    update details require test fixtures.
43. **[U] Spectator live streaming in multiplayer rooms.**
    Multiplayer `Spectating` state only sends `LoadRequested`; how Lazer
    `MultiSpectator*` picks players to watch, coordinates clocks, handles
    spectators joining mid-load vs mid-play, and whether `/spectator`
    watcher receives current active state via `UserBeganPlaying` replay is
    largely client UI behavior; actual client lab must verify frame sync/
    results/spectator gameplay after implementation. Does `/spectator`
    `UserSentFrames` include frames for spectators not watching due to UI?
    Server broadcasts to watch group only; fine.
44. **[U] RefereeHub full JSON contract.**
    Only relation to multiplayer documented; if tournament/referee
    compatibility is needed, enumerate all JSON request/response/event
    fields under `Hubs/Referee/Models/*` and `IRefereeHubServer`/
    `IRefereeHubClient` (JSON protocol, snake_case attributes) including
    `RoomJoinedResponse`, `ListRoomsResponse`, events, validation errors.
    Not implemented on Nagoya currently (honest 404).

## 6. Laboratory / evidence gaps

45. **[L gap] No captured live multiplayer room traffic.**
    Repository verification evidence covers actual Lazer login, metadata
    hub connection, solo score submission, replay upload (v0.4.3), and
    old 404 negotiate attempts for `/signalr/multiplayer`. There is no
    recorded actual-client room creation/join/match transcript or wire
    capture. Do not infer observed lab behavior for multiplayer methods.
    *Verify*: run planned actual-client lab cases §7 of
    `verification-plan.md` against an upstream-compatible implementation
    (or pinned official server in controlled environment) and record
    redacted logs/fixtures. Until then all multiplayer room behavior is
    source-confirmed [S]/inferred [I], not [L].
46. **[U] Actual client Response handling for server error strings and
    non-HubException errors** (related #6): capture Lazer UI/log when
    server returns each validation error, wrong password, not host, invalid
    state, shutdown retry.
47. **[U] Dev/prod endpoint routing and certificates.**
    Production client endpoints use `https://spectator.osu.ppy.sh` paths
    without `/signalr`; development config uses `/signalr`. Nagoya labs
    use proxy `https://c.localhost` etc. Confirm how operator config maps
    hub paths and whether clients depend on RPC redirects for split
    deployments (SignalR negotiate redirect behavior in `HubClientConnector`
    not researched). Document self-hosting instructions for independent
    operators (no ppy infrastructure dependency).
48. **[U] Client behavior on `UserScoreProcessed` / `MultiplayerRoomScoreSet`
    missing/reordered.**
    Tests should observe whether results screen waits for processed score
    events, whether `has_replay` refresh updates UI, and whether stale
    rank/score persists after retry. This affects verification criteria for
    results/playback.
49. **[U] Client platform differences (desktop/mobile/keyboard/touch).**
    MessagePack shapes are shared, but actual-client verification on
    macOS/Linux Lazer plus Stable crossplay; iOS/Android may use different
    SignalR transports (WebSocket still likely) and input timing; not in
    lab scope unless target platform specified.

## 7. How to resolve open questions

For each item:

- Prefer a minimal pinned-source experiment or C# helper using the exact
  pinned client packages to serialize/deserialize one model; record the
  helper command/version and hex/log (no proprietary code copied into
  Nagoya; keep reference tooling out of committed source or commit only
  independent observations/fixtures).
- For actual-client questions, use authorized laboratory and record
  timestamped redacted evidence in the verification report with
  PASS/FAIL/BLOCKED/NOT TESTED; never fabricate missing traffic.
- Convert resolved answers into explicit contract updates in this tree and
  new original fixtures, then update compatibility matrix evidence levels.
- Until resolved, implement fail-closed/typed-error behavior for unknown
  formats and document divergence from upstream rather than guessing.
