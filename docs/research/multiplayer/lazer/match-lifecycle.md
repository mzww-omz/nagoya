# Match lifecycle, countdowns, event ordering and results

Pinned sources: `ppy/osu-server-spectator @ 69129dd`
`Hubs/Multiplayer/ServerMultiplayerRoom.cs`,
`Standard/StandardMatchController.cs`, `TeamVersusMatchController.cs`,
`MultiplayerEventDispatcher.cs`, `MultiplayerRoomController.cs`,
`MultiplayerHub.cs`, `Matchmaking/MatchmakingMatchController.cs`,
`Matchmaking/RankedPlay/*`, `Matchmaking/Queue/*`,
`Hubs/Spectator/*`, `Hubs/Metadata/*`;
`ppy/osu @ 88a1332` `Screens/OnlinePlay/Multiplayer/MultiplayerPlayer.cs`,
`Screens/Play/SubmittingPlayer.cs`, `Screens/Play/RoomSubmittingPlayer.cs`,
`Online/Multiplayer/MultiplayerClient.cs`, `Online/Spectator/SpectatorClient.cs`,
`Online/Rooms/*Request.cs`.

Labels: **S** source-confirmed, **L** lab-observed, **I** inferred,
**U** unknown.

## 1. Countdown model

Server [S: `ServerMultiplayerRoom.StartCountdown`, `StopCountdown`,
`MultiplayerEventDispatcher.PostCountdownStarted/Stopped`]:

- Each room owns `ActiveCountdowns` list and a `Dictionary<countdown,
  CountdownInfo>`; IDs are per-room `Interlocked.Increment(ref
  nextCountdownId)` starting at 1.
- `StartCountdown<T>(countdown, onComplete?)`:
  1. if `countdown.IsExclusive` (all current types are exclusive), stops
     all active countdowns of the same **runtime type** `T` first
     (`stopAllCountdowns<T>`) — not other types;
  2. assigns new ID; stores `StartTime = DateTimeOffset.Now`,
     `Duration = countdown.TimeRemaining`;
  3. appends to `ActiveCountdowns`; broadcasts
     `MatchEvent(CountdownStartedEvent(countdown))` to room group and
     referee `CountdownStarted` (mapped to JSON enum) to referee group;
  4. starts `Task.Delay(Duration)` linked to stop/skip cancellation
     tokens;
  5. when delay finishes without cancellation: re-fetches room via
     `TryGetRoom(roomId)` under lock; if room gone or stop was requested,
     returns; calls `StopCountdown(countdown)` (broadcasts
     `CountdownStoppedEvent(id)`), then awaits optional `onComplete(room)`.
- `StopCountdown(countdown)` cancels stop source, removes from active
  list/dictionary, broadcasts `MatchEvent(CountdownStoppedEvent(id))`;
  returns silently if unknown/null. `StopCountdown(int id)` finds by ID;
  unknown ID is no-op; throws `InvalidStateException` for system-managed
  countdowns that cannot be stopped by users:
  - `MatchStartCountdown` when `Settings.AutoStartEnabled` is true;
  - `ForceGameplayStartCountdown`;
  - `ServerShuttingDownCountdown`.
- `StopCountdownRequest(ID)` is sent via `SendMatchRequest`; hub requires
  host or referee (`ensureIsHostOrReferee`) and calls room
  `StopCountdown(id)` (note: request path calls
  `room.StopCountdown(stopCountdownRequest.ID)` overload, which enforces
  the above restrictions).
- `SkipToEndOfCountdown(countdown)` cancels skip source, runs completion
  immediately; used by referee/debug matchmaking skip.
- Snapshot (`TakeSnapshot`) recalculates each active countdown's
  `TimeRemaining` from `StartTime + Duration - now` (clamped ≥ 0) before
  MessagePack serialize/deserialize clone [S].
- Client `MultiplayerClient.MatchEvent`: `CountdownStartedEvent` adds
  countdown to `Room.ActiveCountdowns`, invokes `CountdownStarted`
  (and shows `ServerShutdownNotification` for `ServerShuttingDownCountdown`);
  `CountdownStoppedEvent` finds by ID, removes and invokes
  `CountdownStopped`; always also invokes generic `MatchEvent` and
  `RoomUpdated` [S].

### 1.1 Countdown kinds

| Union key | Type | Origin / duration | Completion action |
|---|---|---|---|
| 0 | `MatchStartCountdown` | auto-start `AutoStartDuration` (`UpdateRoomStateIfRequired` in Open when ready users exist) OR host/referee `StartMatchCountdownRequest(Duration)` when auto-start disabled | `StartMatch(room)` |
| 1 | `ForceGameplayStartCountdown` | 30 s (`gameplay_load_timeout`) created by `StartMatch` | `startOrStopGameplay(room)` |
| 2 | `ServerShuttingDownCountdown` | 6 h (`GracefulShutdownManager.TIME_BEFORE_FORCEFUL_SHUTDOWN`) per room at server shutdown | none; clients warn and reconnect when ready |
| 3 | `MatchmakingStageCountdown` | per matchmaking stage (see §8) | stage continuation |
| 4 | `RankedPlayStageCountdown` | per ranked-play stage (see §9) | stage finish |
| 5 | `TournamentCountdown` | referee `StartTimer` with reason/duration | none |

Auto-start and manual countdown interaction [S]:

- If `AutoStartEnabled` (auto_start_duration > 0), `StopCountdown` refuses
  to stop a `MatchStartCountdown`, and
  `StartMatchCountdown` request path (via `ServerMultiplayerRoom.StartMatchCountdown`)
  throws `InvalidStateException("Cannot start manual countdown if
  auto-start is enabled.")`; host/referee `StartMatch` still allowed
  directly.
- Manual `StartMatchCountdown` requires room State `Open`; otherwise
  `InvalidStateException("Cannot start a countdown during ongoing
  play.")`.
- `StartMatch` with no ready users (non-tournament) advances match
  controller instead of erroring: `if (!TournamentMode && Users.All(u =>
  u.State != Ready)) { await MatchController.HandleGameplayCompleted();
  return; }` — e.g. expires/skips current item [S]. Hub `StartMatch` pre-
  checks `if room.Users.All(u => u.State != Ready) throw InvalidStateException`
  for host path! Wait hub `MultiplayerHub.StartMatch` checks all users
  state != Ready → throws `"Can't start match when no users are ready."`
  before calling `ServerMultiplayerRoom.StartMatch(room)`. Auto-start
  countdown calls static `ServerMultiplayerRoom.StartMatch` directly
  without that hub precondition, so no-ready skip path is reachable via
  countdown/referee? Referee `StartMatch` calls static directly too.
  Document discrepancy [S].
- Host/referee `StartMatch` hub preconditions: host or referee; if host
  exists and host state neither Spectating/Ready and host role not
  Referee → `"Can't start match when the host is not ready."`; if no user
  Ready → `"Can't start match when no users are ready."`; static
  `StartMatch` rejects room state != Open (`"Can't start match when
  already in a running state."`) and expired current item (`"Cannot start
  an expired playlist item."`). StartMatch also requires current item
  non-expired.

## 2. Standard / Head-to-Head / Team-Versus lifecycle

### 2.1 Match start

`ServerMultiplayerRoom.StartMatch(room)` [S]:

1. Require `room.State == Open` and `!CurrentItem.Expired`.
2. If `!TournamentMode && room.Users.All(state != Ready)`:
   call `MatchController.HandleGameplayCompleted()` and return (no
   `LoadRequested`, no match started event).
3. Reset all users' skip-intro vote to false (only if currently true;
   broadcasts `UserVotedToSkipIntro(userId,false)` when changed) [S:
   `ServerMultiplayerRoom.StartMatch` calling
   `changeUserVoteToSkipIntro(user, false)`].
4. Ready users = users where `IsReadyForGameplay()` = role Player &&
   `BeatmapAvailability == LocallyAvailable` && state `Ready` OR `Idle`
   (server extension, notably includes Idle users with locally available
   map).
5. For each ready user: `ChangeAndBroadcastUserState(user,
   WaitingForLoad)` → broadcasts `UserStateChanged` then match controller
   hook.
6. `changeRoomState(WaitingForLoad)` → DB status playing + broadcasts
   `RoomStateChanged(WaitingForLoad)`.
7. `eventDispatcher.PostMatchStartedAsync(roomId, currentItem.ID,
   MatchController.GetMatchDetails())`:
   - broadcasts `LoadRequested()` to room group (all users, including
     non-ready? group membership is all joined users);
   - sends referee `MatchStarted` event with room id, playlist item id,
     match type, optional `slots` map (user id → slot index), optional
     `teams` map;
   - logs DB `multiplayer_realtime_room_events` event_type
     `game_started`, playlist_item_id, event_detail JSON
     (`room_type`, `slots`, `teams`).
8. Starts exclusive `ForceGameplayStartCountdown(30 s)` with completion
   `startOrStopGameplay`.

Ordering of observable events at start:
`UserStateChanged(ready users → WaitingForLoad)`* →
`RoomStateChanged(WaitingForLoad)` → `LoadRequested` (and referee
`MatchStarted`) → `MatchEvent(CountdownStartedEvent(force countdown))` →
`game_started` DB log [S]. (*Ready users may be all users in typical
case; ordering relative to `LoadRequested` lets clients transition UI.)

### 2.2 Load phase and forced start

Users call `ChangeState(Loaded)` only from `WaitingForLoad`; then
`ChangeState(ReadyForGameplay)` only from `Loaded` [S]. Each state
change broadcasts `UserStateChanged` (and match controller hook).

`UpdateRoomStateIfRequired` in `WaitingForLoad`:
- `countGameplayUsers = Users.Count(IsGameplayState)` (WaitingForLoad,
  Loaded, ReadyForGameplay, Playing);
- `countReadyUsers = Users.Count(state == ReadyForGameplay)`;
- when equal, call `startOrStopGameplay(room)`. Thus gameplay starts when
  every gameplay-state user is `ReadyForGameplay` (no `WaitingForLoad` or
  `Loaded` remain) OR when the 30 s force countdown completes.

`startOrStopGameplay(room)` [S]:

1. Assert room State `WaitingForLoad`; stop all
   `ForceGameplayStartCountdown` (broadcasts `CountdownStoppedEvent`).
2. For each user in room:
   - if `user.CanStartGameplay()` (state `Loaded` or `ReadyForGameplay`):
     `ChangeAndBroadcastUserState(user, Playing)` then send direct
     `GameplayStarted()` to that user (not group); set `anyUserPlaying`.
   - else if state == `WaitingForLoad`:
     `ChangeAndBroadcastUserState(user, Idle)` and direct
     `GameplayAborted(GameplayAbortReason.LoadTookTooLong)` to user; log.
3. If `anyUserPlaying`: `changeRoomState(Playing)` (DB status playing +
   `RoomStateChanged(Playing)`).
4. Else: `changeRoomState(Open)`, emit DB/referee `game_aborted` with
   current playlist item id, call `MatchController.HandleGameplayCompleted()`.

Note users still `Loaded` when timeout fires are considered
`CanStartGameplay` and forced into `Playing`; `WaitingForLoad` users are
aborted to Idle and receive `GameplayAborted(LoadTookTooLong)`. Users in
non-gameplay states (Idle/Spectating/Results etc.) are unaffected [S].

Ordering at gameplay start: `ForceGameplayStartCountdown` stopped →
`UserStateChanged` for each participant (Playing or Idle) → `GameplayStarted`
direct (for each Playing user) / `GameplayAborted` direct (for timed-out
loaders) → `RoomStateChanged(Playing)` (if any playing) [S]. Note
`GameplayStarted` event is sent inside per-user loop **before** the
`RoomStateChanged(Playing)` broadcast; clients wait for both state/event
appropriately.

### 2.3 Playing and completion

While room State `Playing`:

- Client gameplay runs; optional intro skip vote (§2.5).
- User gameplay completion:
  - `MultiplayerPlayer.PrepareScoreForResultsAsync`:
    `base.PrepareScoreForResultsAsync` (SubmittingPlayer): sets
    `ScoreInfo.Date = now`, awaits `submitScore(score)` (REST token was
    created before gameplay start; PUT score body; see §4), calls
    `spectatorClient.EndPlaying(token, GameplayState)` (sends
    `EndPlaySessionV2` with Passed/Failed/Quit), then player code calls
    `client.ChangeState(FinishedPlay)`; awaits `resultsReady` TCS with a
    60 s timeout.
  - On failure or quit (`ConcludeFailedScore`/`OnExiting`): client submits
    a copy asynchronously then EndPlaying; state may transition
    FinishedPlay when leaving? `MultiplayerPlayer` results flow covers
    normal; quit path has fail notification; server waits no Playing.
- `UpdateRoomStateIfRequired` in `Playing`: when
  `Users.All(state != Playing)`:
  1. for each user in state `FinishedPlay`: `ChangeAndBroadcastUserState(u,
     Results)` (broadcast `UserStateChanged`), set anyUserFinishedPlay;
  2. `changeRoomState(Open)` (broadcast `RoomStateChanged(Open)`);
  3. if `anyUserFinishedPlay`: `PostMatchCompletedAsync(roomId,
     currentItem.ID)` → broadcast `ResultsReady()` to room group,
     referee `MatchCompleted` event, DB log event `game_completed`;
     else `PostMatchAbortedAsync(roomId, currentItem.ID)` → referee
     `MatchAborted` + DB log `game_aborted`;
  4. `await MatchController.HandleGameplayCompleted()` (expires current
     item and advances playlist; see `playlist.md`).
- Users can also leave/kick mid-game; `RemoveUser` triggers
  `HandleUserLeft` and `UpdateRoomStateIfRequired`; if all remaining
  gameplay users were removed/aborted, same completion/abort path runs as
  applicable. Users in `Results` remain in room until they explicitly
  send `ChangeState(Idle)` or leave.
- Client results: `ResultsReady` callback lets MultiplayerPlayer exit
  results wait; results screen rendering uses `Analytics`/leaderboard
  score queries; when player screen exits, `Multiplayer` screen checks
  `LocalUser.State == Results` and calls `ChangeState(Idle)`.
  Server transition `Results→Idle` is allowed (Idle from non-gameplay);
  broadcasts `UserStateChanged(Idle)`. Room remains `Open`; next match can
  be readied/started even while others view results.

Ordering summary (normal complete match) [S]:

```text
(load) UserStateChanged(...) [WaitingForLoad]
       RoomStateChanged(WaitingForLoad)
       LoadRequested [group]
       MatchEvent(CountdownStartedEvent(ForceGameplayStartCountdown))
       [DB game_started + referee MatchStarted]
(play) UserStateChanged(Loaded) / UserStateChanged(ReadyForGameplay)*
       [countdown stopped] MatchEvent(CountdownStoppedEvent)
       UserStateChanged(Playing)* + GameplayStarted [direct per player]
       RoomStateChanged(Playing)
(finish) UserStateChanged(FinishedPlay)* [client]
        UserStateChanged(Results)* [server on all not Playing]
        RoomStateChanged(Open)
        ResultsReady [group + referee MatchCompleted + DB game_completed]
        PlaylistItemChanged(expired) [match controller HandleGameplayCompleted]
        PlaylistItemAdded [if host-only duplicate]
        PlaylistItemChanged(order/current)*
        SettingsChanged [if current item changed]
        UserStateChanged(Idle)* [after results screen exits]
```

### 2.4 Abort match and abort gameplay

- `AbortMatch` hub: caller host/referee; requires room State
  `WaitingForLoad` or `Playing` (`"Cannot abort a match that hasn't
  started."`); server:
  1. `foreach user` `ChangeAndBroadcastUserState(user, Idle)` (all users
     including results? only in states where valid: Idle already no-op;
     Loading/Playing -> Idle allowed? Wait `ensureValidStateSwitch` for
     new Idle: if oldState.IsGameplayState() throw
     `InvalidStateException("Cannot return to idle without aborting
     gameplay.")`! But `ChangeAndBroadcastUserState` directly sets state
     without `ensureValidStateSwitch` — yes server-internal direct method
     bypasses validation [S]).
  2. `PostMatchAbortReasonGivenAsync(roomId, HostAbortedTheMatch)` →
     broadcasts `GameplayAborted(HostAbortedTheMatch)` to room group.
  3. `UpdateRoomStateIfRequired`: in WaitingForLoad `countGameplayUsers=0,
     countReady=0` equal -> `startOrStopGameplay` -> stops force
     countdown, no users playing, room `Open`, `PostMatchAborted`, match
     controller `HandleGameplayCompleted`; in Playing all users no longer
     Playing -> transitions FinishedPlay users (none) to Results, room
     `Open`, `MatchAborted`, match controller completed. Order of
     GameplayAborted broadcast before CountdownStopped/RoomStateChanged
     Open etc. [S].
- Per-user `AbortGameplay`: allowed only if user state IsGameplayState
  else `InvalidStateException("Cannot abort gameplay while not in
  gameplay.")`; directly broadcasts `UserStateChanged(user, Idle)`;
  `UpdateRoomStateIfRequired` may start/stop gameplay if all left
  WaitingForLoad? Note AbortGameplay does **not** send
  `GameplayAborted` direct to that user; client knows from its own
  action? In WaitingForLoad, if all users aborted, `startOrStopGameplay`
  ends with Open + `MatchAborted`; for Playing, remaining users continue
  until all stop; room only leaves Playing when all stop [S].
- Timeout abort path sends `GameplayAborted(LoadTookTooLong)` only to
  timed-out user(s); `startOrStopGameplay` handles remaining players.

### 2.5 Vote to skip intro

- `VoteToSkipIntro`: caller in room; non-referee; state must be gameplay
  state else `InvalidStateException("Cannot skip while not in gameplay.")`;
  sets vote true (no-op if already true) broadcasting
  `UserVotedToSkipIntro(userId, true)`; then counts votes among users
  currently `Playing`; threshold `votedPlaying >=
  floor(playingCount/2) + 1`; if met broadcasts `VoteToSkipIntroPassed()`
  (may repeat on subsequent vote changes? no guard against repeated
  broadcasts; after all vote true and another call no change returns
  before check? `changeUserVoteToSkipIntro` returns if same; `VoteToSkipIntro`
  still calls `checkVotesToSkipPassed` after no-op change, so repeated
  request can re-broadcast passed; track as server quirk). Votes reset on
  next `StartMatch` (broadcast false per user if changed) [S].
- Clients auto-skip intro when `Room.AutoSkip` true locally without
  calling vote; if false, `MultiplayerPlayer.RequestIntroSkip` calls
  `VoteToSkipIntro`; on `VoteToSkipIntroPassed` calls
  `PerformIntroSkip(true)` [S].

## 3. Matchmaking and ranked-play lifecycle (summary)

Detailed rule algorithms (`OpenSkillSharp` ratings, pool selection) are
out of scope for this interoperability spec; wire/state stages are
specified here and in `signalr-contracts.md`.

### 3.1 Matchmaking (quick play) stages [S:
`MatchmakingMatchController.cs`, `MultiplayerHub_Matchmaking.cs`,
`MatchmakingQueueBackgroundService.cs`, `MatchmakingQueue.cs`]

- `MatchmakingPool` list from DB via `GetMatchmakingPoolsOfType(type)`
  (active pools; conversion fields id, ruleset_id, variant_id, name,
  type); `GetMatchmakingPools()` legacy returns QuickPlay pools;
  `MatchmakingJoinLobby()` legacy joins first active pool;
  `MatchmakingJoinLobbyWithParams(poolId)` adds/removes lobby group membership.
- Queue flow: `MatchmakingJoinQueue(poolId)`: restricted user rejected;
  `MatchmakingLeaveQueue`; queue service matches players by rating
  search radius / wait bonus / recent-matchup timeout; formed group sends
  `MatchmakingRoomInvited()` (obsolete, no params),
  `MatchmakingRoomInvitedWithParams({Type})`,
  `MatchmakingQueueStatusChanged(MatchFound)`; queue joined sends
  `MatchmakingQueueJoined` + `QueueStatusChanged(Searching)`; leaving
  sends `MatchmakingQueueLeft`.
- Accept/decline: `MatchmakingAcceptInvitation` sends
  `MatchmakingQueueStatusChanged(JoiningMatch)` and marks accepted when
  all accepted; `MatchmakingDeclineInvitation` rejects/requeues. When
  group complete, server creates a room through LIO as BanchoBot host
  with password GUID, initializes `ServerMultiplayerRoom` matchmaking
  state, sets room `EndDate = now + 5 min`, sends group
  `MatchmakingRoomReady(roomId, password)`; client `QueueController`
  calls `JoinRoom(new Room{ RoomID = roomId }, password)` -> hub
  `JoinRoomWithPassword`.
- `MatchmakingJoinLobby`/duel methods: `MatchmakingIssueDuel(request
  {UserId, PoolId})` checks restricted caller + permissions against
  target user (block/PMs checks same as invite), returns empty
  `MatchmakingIssueDuelResponse`, creates/uses duel queue; target
  receives `MatchmakingDuelIssued({Id Guid, UserId challenger,
  Pool})`; `MatchmakingAcceptDuel({Id})` validates invitation/find duel
  queue, queues user, returns empty response; decline/invitation
  ignored etc. (`MatchmakingSkipToNextStage` debug only, throws unless
  config enabled).
- Matchmaking room stages:
  1. `WaitingForClientsJoin` (initial, duration 60 s) — eligible users
     are exactly `state.Users` pre-populated by server; on join logs and
     when all users joined can advance early to RoundWarmupTime via
     countdown.
  2. `RoundWarmupTime` (first round 15 s; later 5 s) — increments
     `CurrentRound`; all non-Idle users changed to Idle (emits
     `UserStateChanged`), resets to room; countdown to UserBeatmapSelect.
  3. `UserBeatmapSelect` (40 s; fast-forward to 5 s if all users picked)
     — `MatchmakingToggleSelection(playlistItemId)` allowed only in this
     stage; validates item belongs to room and not expired; `-1` random
     allowed; selection/deselection broadcasts
     `MatchmakingItemSelected/Deselected(userId, playlistItemId)`.
  4. `ServerBeatmapFinalised` (3 s single candidate/7 s multiple) —
     records picks, sets `CandidateItems` distinct picks, randomly picks
     `CandidateItem`, resolves `GameplayItem`; broadcasts
     `MatchStateChanged` and countdown to download phase.
  5. `WaitingForClientsBeatmapDownload` (120 s) — sets
     `Settings.PlaylistItemId = GameplayItem` and calls
     `HandleSettingsChanged(true)` (broadcasts `SettingsChanged` +
     unready/all style check, playlist item change); logs
     `gameplay_beatmap`; wait until enough users ready
     (`hasEnoughUsersForGameplay`: solo room 1 ready OR ≥2 ready players
     when `Users.Count >=2`), otherwise after 120 s continue anyway to
     warmup? `stageWaitingForClientsBeatmapDownload` `tryAdvanceStage`
     after timeout wraps retry if `hasEnoughUsersForGameplay` false!
     Wait the countdown calls `_ => hasEnoughUsersForGameplay() ?
     stageGameplayWarmupTime(room) : tryAdvanceStage()`; if not enough
     it starts a new 120 s countdown? Actually `tryAdvanceStage` local
     function calls startCountdown again; potential indefinite loop
     until enough ready; [S] note. With one remaining user
     `Users.Count==1 && all ready` allows continue. `allUsersReady` uses
     `IsReadyForGameplay` (role player, locally available, state Ready
     or Idle).
  6. `GameplayWarmupTime` (5 s) — countdown then stageGameplay.
  7. `Gameplay` (0 s countdown) — calls `ServerMultiplayerRoom.StartMatch`
     (standard match flow with `StandardMatchController`? Wait match
     controller is `MatchmakingMatchController`, which implements
     IMatchController; `ServerMultiplayerRoom.StartMatch` uses standard
     static logic independent of controller? It calls
     `MatchController.HandleGameplayCompleted`? `MatchmakingMatchController`
     has its own `HandleGameplayCompleted` collecting scores, recording
     placement points, stageResultsDisplaying. `StartMatch` calls
     `MatchController`? StartMatch uses room.Users states and
     `room.MatchController` methods; current item defined by settings id.
     So same match start/Playing/Results path, but controller's
     `HandleGameplayCompleted` records scores.)
  8. `ResultsDisplaying` (10 s) — rounds; if more rounds remaining
     countdown to RoundWarmupTime else `stageRoomEnd`? Code:
     `if (canConcludeMatch()) startCountdown(10, stageRoomEnd) else
     startCountdown(10, stageRoundWarmupTime)`. `HandleUserLeft` marks
     `AbandonedAt`, records empty score adjustment, updates state; if
     can conclude early (no remaining rounds OR one player remains and
     not in gameplay) calls stageRoomEnd.
  9. `Ended` (room end time 5 min from creation) — `stageRoomEnd`
     updates stats (PlackettLuce ELO) and stage Ended; final countdown
     does nothing. Clients may still chat/see results until room end
     date expires (background service disbands).

### 3.2 Ranked play stages [S:
`RankedPlayMatchController.cs`, `RankedPlayStageImplementation.cs`,
`Stages/*.cs`, `MultiplayerHub_RankedPlay.cs`]

- Initial `RankedPlayMatchController.Initialise`: builds deck of 50
  beatmaps from pool selector (`DECK_SIZE=50`), `PLAYER_HAND_SIZE=5`;
  creates dummy playlist item (ID 0) because room requires non-null
  current item; fills `Users` map with rating/life 1,000,000/default;
  turn order by `Rating.Mu` then random; sets `ActiveUserId` first turn;
  stage `WaitForJoin`.
- Stage flow and durations:
  - `WaitForJoin` (60 s): joins draw 5 cards (`RankedPlayCardAdded` +
    `RankedPlayCardRevealed` to user? `AddCards` emits `Added` to room
    group then `Revealed` directly to user); when all expected users
    joined finish → RoundWarmup else End.
  - `RoundWarmup` (first round 20 s, later 0 s): reset all non-Idle
    users to Idle; increments CurrentRound; increases global
    `DamageMultiplier` by 0.5 from round 2; cycles ActiveUserId after
    round 1; draws 1 card for active user from round 3. Finish → first
    round `CardDiscard`, else `CardPlay`.
  - `CardDiscard` (30 s): each user calls `DiscardCards(cards)` once;
    validates all in hand; removes and redraws same count; when all users
    discarded, short 3 s countdown then FinishCardDiscard. Duplicate
    discard throws `"Cards have already been discarded."`; unknown card
    `"One or more cards were not in the hand."`.
  - `FinishCardDiscard` (5 s) → `CardPlay`.
  - `CardPlay` (45 s): active user calls `PlayCard(card)`; must be
    active (`"Not the active player."`), card in hand (`"Card not in the
    hand."`); first valid card sets played card and finishes early;
    otherwise timeout picks last selected card from hand-replay request
    or first hand card; `RankedPlayCardHandReplayRequest` network
    replay frames processed only from active user; server may record
    last selected via hand replay frames; on finish `ActivateCard`
    reveals/plays card and adds effect playlist item (see playlist
    section) then stage FinishCardPlay.
  - `FinishCardPlay` (2 min): waits until all players have beatmap
    locally available (`BeatmapAvailability.State == LocallyAvailable`);
    when all ready finish goes to GameplayWarmup; partial ready after
    timeout damages non-ready players 100,000 × global multiplier,
    removes active card, then if gameplay rounds remain → RoundWarmup
    else Ended. `HandleUserStateChanged` checks all-ready.
  - `GameplayWarmup` (2 min; if all players have local map + state Ready
    starts 10 s countdown): fail path same as FinishCardPlay timeout
    damage/remove card; finish if all ready → Gameplay else RoundWarmup
    or Ended. (Source ordering of `FinishWithCountdown` calls noted as
    potential quirk in `open-questions.md`.)
  - `Gameplay` (MaxValue): logs `gameplay_beatmap`, calls
    `ServerMultiplayerRoom.StartMatch`; on gameplay completion removes
    active card and goes Results.
  - `Results` (15 s): waits up to 10 s polling DB
    `GetAllScoresForPlaylistItem` until count equals users; missing
    receive dummy score 0; computes damage; winner = unique highest total
    score; winner deals damage to loser: `directDamage = winnerTotal -
    loserTotal`, multiplier = global + winner's own `DamageMultiplier`,
    bonus damage 50,000; winner `RoundsWon++`; records map result if
    ranked pool; if no gameplay rounds remain finalizes match; on finish
    winner own `DamageMultiplier += 0.5`, clears damage info, next stage
    RoundWarmup or Ended.
  - `Ended`: finalizes ratings once (`HandleMatchCompleted`: PlackettLuce
    rating update if ranked pool; records match in matchmaking service;
    winning user = unique max life, else draw; updates `RatingAfter`);
    no further transitions.
- `DiscardCards`/`PlayCard` are hub methods on `IRankedPlayServer`
  routed through `ServerMultiplayerRoom.RankedPlayDiscardCards/PlayCard`;
  throw `NotSupportedException` unless match controller is ranked play
  [S].
- Ranked play rooms `Playlist` contains only effect items created during
  play plus dummy item ID 0; clients fetch resulting scores via REST
  playlist score endpoints/leaderboards.

## 4. Score submission and results ordering

1. **Before gameplay** (client `SubmittingPlayer.LoadAsyncComplete` →
   `RoomSubmittingPlayer.CreateTokenRequest`): HTTP
   `POST /api/v2/rooms/{roomId}/playlist/{playlistItemId}/scores`
   (form parameters `version_hash`, `beatmap_id`, `beatmap_hash`,
   `ruleset_id`) returns token `{id}`. Client waits synchronously up to
   30 s; failure exits player unless `ShouldExitOnTokenRetrievalFailure`
   overridden (RoomSubmittingPlayer default behavior inherited; no override
   found) — game does not start without token.
2. **Gameplay start** (`SubmittingPlayer.StartGameplay`):
   `spectatorClient.BeginPlaying(token, GameplayState, Score)` schedules
   `BeginPlaySessionV2(token, SpectatorState)` over `/spectator` hub with
   `SpectatorState` fields BeatmapID, RulesetID, Mods, `State=Playing`,
   `MaximumStatistics`; non-legacy rulesets skip. (Replay path details in
   `spectator.md`.)
3. **During gameplay**: every ~200 ms (`SpectatorClient.TIME_BETWEEN_SENDS`)
   client flushes buffered frames (max 30 pending frames before purge)
   via `SendFrameDataV2` (`SendAsync`, no completion awaited; retries
   failed bundle without dequeue; `FrameHeader.ReceivedTime` fixed/updated
   by server/buffer? server `ScoreBuffer.UpdateAsync` updates score info
   and appends frames; `ReceivedTime` from header accepted/parsed by
   Nagoya, not overwritten upstream? [S/I] check `ScoreBuffer` does not
   set ReceivedTime; it remains client timestamp in impl; note).
4. **End of play (client `PrepareScoreForResultsAsync`):**
   - `score.ScoreInfo.Date = now`;
   - `await submitScore(score)` -> HTTP `PUT /api/v2/rooms/{roomId}/playlist/{playlistItemId}/scores/{token}`
     with JSON `SoloScoreInfo` fields (`accuracy`, `max_combo`,
     `maximum_statistics`, `mods`, `passed`, `rank`, `statistics`,
     `total_score`, `total_score_without_mods`); client waits for
     response; server responds with `MultiplayerScore`; client sets
     `score.ScoreInfo.OnlineID = response.id` and `Position =
     response.position`; failure logs error and continues (score submission
     task completes false; results still continue? `submitScore` waits
     both success/failure);
   - `spectatorClient.EndPlaying(token, GameplayState)` sends
     `EndPlaySessionV2(token, Passed/Failed/Quit)` asynchronously; upstream
     server on end validates token/score and uploads replay after score
     exists; in Nagoya v0.4.3 replay attach runs in End handler and may
     send `UserScoreProcessed` after attach;
   - then `client.ChangeState(FinishedPlay)` (await hub invocation; server
     broadcasts `UserStateChanged(FinishedPlay)`; if all users no longer
     Playing server transitions room to Open, users to Results,
     broadcasts `ResultsReady`).
   - Client `MultiplayerPlayer` awaits `ResultsReady` up to 60 s then
     transitions to results screen (or times out).
5. **Server results/processing:**
   - `Room::completePlay` writes score row (`preserve=true`, `ranked` true
     if passed + beatmap approved, `rank` forced F if failed), score link
     row, updates high scores/aggregates; it enqueues score for processing
     (`queueForProcessing`) after validation token check; actual pp/replay
     processing can occur asynchronously (osu-web indexer/queue; upstream
     `ScoreProcessedSubscriber` listens to Redis channel
     `osu-channel:score:processed` and forwards `UserScoreProcessed` to
     the spectator connection that registered for the single score token
     within a 30 s timeout; forwards `MultiplayerRoomScoreSetEvent` to
     metadata hub watchers for playlist room subscribers) [S:
     `ScoreProcessedSubscriber.cs`, `ScoresController@update`].
   - `ResultsReady` is emitted **when all users stop Playing**, not when
     score processing finishes; results screens fetch scores via REST
     `GET .../playlist/{id}/scores/users/{user}` or leaderboard and may
     initially show placeholders while processing completes. The
     spectator `UserScoreProcessed` callback updates user statistics UI;
     metadata `MultiplayerRoomScoreSet` updates room stats for playlist
     watchers [S].
   - Race: client may call `ChangeState(FinishedPlay)` after HTTP score
     response but `EndPlaySessionV2` send is fire-and-forget; replay
     upload may arrive after ResultsReady. A replay upload handler must
     resolve token -> submitted score with bounded retry/queue and not
     fail the match when replay is not yet attachable [S/I].
   - Retry of HTTP PUT with same token is idempotent (server lock +
     score_id check); client does not retry automatically by contract but
     a reconnecting/custom client may.
6. **Post-results:** when local results screen exits,
   `MultiplayerClient`/screen calls `ChangeState(Idle)`; host can start
   next match or playlist advances. `ResultsReady` is a room-group
   broadcast; no dedicated per-user results payload.

## 5. Happens-before table for observable room events [S]

| Operation | Broadcasts / order |
|---|---|
| Room create (hub) | `sharedInterop.CreateRoomAsync` (DB+chat) → log room_created → `RoomController.CreateRoom` → snapshot invoked; no group events for creator before reply except initial `MatchController.Initialise` posts `MatchRoomStateChanged` to room group (creator has not been added/subscribed yet; not observed by creator; other recipients none) |
| Join (rejoin existing) | `UserJoined(user)` group first → add to in-memory list → DB participant insert → match controller `HandleUserJoined` (may emit `MatchUserStateChanged`, `MatchRoomStateChanged`) → subscribe → clear EndDate → return snapshot. New user's own invocation completion may arrive after broadcasts; snapshot replaces local state and pending events applied |
| Leave | unsubscribe → remove list/DB → `HandleUserLeft` (match controller emits state changes / room state completion) → `UpdateRoomStateIfRequired` (room state/results/abort events) → empty disband / host transfer (`HostChanged`) → `UserLeft`/`UserKicked` broadcast → DB log player_left/kicked |
| Kick | direct `UserKicked(user)` to target (if player) → group `UserKicked(user)` → referee group event → DB log |
| Settings change | (DB persist) → if type changed: controller initialise + per-user `HandleUserJoined` (state/slots changes) → controller HandleSettingsChanged (queue/slots `MatchRoomStateChanged`/playlist changes) → all-users style changes (`UserStyleChanged`/`UserModsChanged`) → unready `UserStateChanged(Idle)` + `CountdownStopped` → `SettingsChanged(settings)` → maybe `UpdateRoomStateIfRequired` auto-start countdown event |
| Add playlist item | DB insert + append list → `PlaylistItemAdded(item)` group → if Open update playlist order: per reordered item `PlaylistItemChanged(item)` → if current item changed: `HandleSettingsChanged` (style/unready/`CountdownStopped`) → `SettingsChanged` |
| Edit playlist item | DB update + replace list → if current item (only Open): style/mod validation/reset broadcasts → unready + stop countdown → `PlaylistItemChanged(item)` group; if non-current only `PlaylistItemChanged` |
| Remove playlist item | DB delete + remove list → recompute current item → if Open update order (per item `PlaylistItemChanged`) + update current item (`SettingsChanged`/style/unready) → `PlaylistItemRemoved(id)` group last (comment: after settings so `PlaylistItemId` valid) |
| Start match raw (static or countdown) | reset skip votes `UserVotedToSkipIntro(false)` → ready users `UserStateChanged(WaitingForLoad)` → `RoomStateChanged(WaitingForLoad)` → `LoadRequested` + referee `MatchStarted` + DB game_started → `CountdownStartedEvent(ForceGameplayStartCountdown)` |
| All loaded / force timeout | `CountdownStoppedEvent(force)` → per user `UserStateChanged(Playing\|Idle)` + direct `GameplayStarted(target)` / `GameplayAborted(reason)` → `RoomStateChanged(Playing)` or `RoomStateChanged(Open)` + referee/DB game_aborted + match controller HandleGameplayCompleted |
| All playing finished/left | `UserStateChanged(Results)` per FinishedPlay user → `RoomStateChanged(Open)` → `ResultsReady` + referee MatchCompleted + DB game_completed (or referee/DB game_aborted) → match controller HandleGameplayCompleted: `PlaylistItemChanged(expired)` → order updates (`PlaylistItemChanged`) → possibly host-only duplicate `PlaylistItemAdded` → current item change/`SettingsChanged` |
| Host transfer (explicit/leave) | `HostChanged(newHostId)` → DB host update/log `host_changed`; on leave this occurs before `UserLeft`/`UserKicked` |
| Countdown start/stop | `MatchEvent(CountdownStartedEvent)` (or Stopped) to room group; referee shadow event; no DB log |
| Server shutdown | `ServerShuttingDown` sent to metadata/spectator/multiplayer group; per-room `CountdownStartedEvent(ServerShuttingDownCountdown)`; shutdown counts down 6 h waiting for usages |

## 6. Compatibility limitations and unknown ordering details

- Broadcasts are asynchronous SignalR group sends; no ordering guarantee
  across different clients beyond server-side sequential awaits within one
  invocation/critical section; concurrent invocations are serialized only
  by room/user entity locks (`EntityStore` semaphore) for mutations on
  the same entity. Different rooms/entities can interleave [S].
- Event log DB writes (`logToDatabase`) catch and log failures without
  failing the operation; room events may be missing if DB logging fails
  [S].
- `ResultsReady` precedes expiration/playlist advancement broadcast in
  code (`PostMatchCompletedAsync` then `HandleGameplayCompleted`), so
  clients may briefly see Results screen/current item still unexpired
  until playlist item change events arrive [S].
- No sequence numbers or event ids on hub events; REST room events have
  DB event ids usable for catch-up but are only written for realtime
  rooms [S].
- Referee JSON events are shadow copies; referee protocol is JSON (not
  MessagePack) and authenticated under separate scope
  `multiplayer.write_manage` [S].
- Score processing pipeline (pp/replay/`UserScoreProcessed`) depends on
  osu-web/Redis/external processing; an independent Rust implementation
  must provide its own durable processing and cannot rely on hidden
  Redis channel semantics. Contract for Nagoya is at user-visible
  `UserScoreProcessed` / `MultiplayerRoomScoreSet` boundaries; exact
  timing is asynchronous [S/I].
