# MessagePack schema — Lazer multiplayer and spectator hubs

Pinned sources: `ppy/osu @ 88a1332` and
`ppy/osu-server-spectator @ 69129dd`. Every shape below is derived from
the `[MessagePackObject]` / `[Key]` / `[Union]` declarations in the
pinned client and the server's `SignalRUnionWorkaroundResolver` use.

Labels: **[S]** confirmed from upstream source, **[L]** observed in lab,
**[I]** inferred, **[U]** unknown (see `open-questions.md`).

## 1. Encoding rules

### 1.1 SignalR envelope

[S] Both server and client speak the ASP.NET Core SignalR **MessagePack
hub protocol** over WebSockets for `/multiplayer`, `/spectator` and
`/metadata`:

- `osu-server-spectator/Startup.cs`: removes `json` from
  `HubOptions` for `MetadataHub`, `MultiplayerHub`, `SpectatorHub`;
  installs `AddMessagePackProtocol` with
  `SignalRUnionWorkaroundResolver.OPTIONS`.
- `ppy/osu/osu.Game/Online/HubClientConnector.cs`: registers
  `AddMessagePackProtocol` only, using
  `SignalRUnionWorkaroundResolver.OPTIONS`.
- `RefereeHub` instead removes `messagepack` and keeps JSON
  (`Startup.cs` lines 55-58); it is out of the MessagePack schema.

Transport sequence [S/L: client implementation + lab metadata/spectator]:

1. First transport exchange is a JSON handshake terminated by byte
   `0x1E`: client sends
   `{"protocol":"messagepack","version":1}\x1e`; server replies
   `{}\x1e` on success or `{"error":"..."}\x1e` and closes.
2. Every subsequent frame is a VarInt (7-bit groups, little-endian,
   high bit continuation) length prefix followed by one MessagePack
   payload.
3. A payload is an array whose first element is the hub message type
   integer: `1` Invocation, `2` StreamItem, `3` Completion,
   `4` StreamInvocation, `5` CancelInvocation, `6` Ping, `7` Close.
   Hub contracts here use only Invocation, Completion, Ping, Close.
4. Invocation:
   `[1, headers-map, invocationId|null, target-string, [args...], [streamIds...]]`.
   Client→server calls use a non-null invocationId and expect a
   Completion. Server→client callbacks use `null` invocationId
   (fire-and-forget event) except where noted.
5. Completion:
   `[3, headers-map, invocationId, resultKind, result?]`;
   `resultKind = 1` error (result is a string), `2` void (no result
   element), `3` non-void result (result is the value).
6. Ping `[6]`; Close `[7, error?]`.

The handshake request/response bytes and framed example messages are in
`fixtures/signalr_hub_messages.json`.

### 1.2 Positional object format

[S] All contract models carry `[MessagePackObject]` with integer
`[Key(n)]`. MessagePack-CSharp's standard resolver encodes them as
MessagePack **arrays**, not maps [S: model attributes + generated
formatter semantics]. The array index is the key number.

- Keys are sparse only where declared: `StandardMatchRoomState` starts
  at key 1 (`Locked`, `Slots`) with key 0 reserved for
  `TeamVersusRoomState.Teams`; an encoded `StandardMatchRoomState`
  therefore begins with `nil` at index 0: `[nil, Locked, Slots]` [S:
  model declaration; MessagePack-CSharp integer-key array encoding].
- `null` is MessagePack nil. Strings are UTF-8. Booleans are bool.
  Enums are their underlying integer value [S: no string-enum
  MessagePack formatter declared on these models; enums are ordinary
  integer enums].
- `long`/`int`/`uint`/`ushort`/`byte` values are MessagePack integers;
  decoders should accept any integer width for a given field as
  MessagePack-CSharp does, then range-check.
- `double` is float64 (`0xcb`); `float` / `float?` is float32 (`0xca`).
- `IEnumerable<T>` / `IList<T>` / `T[]` are MessagePack arrays.
- `Dictionary<K,V>` / `IDictionary<K,V>` are MessagePack maps.
- `Guid` is a 36-character hyphenated string [S: MessagePack-CSharp
  built-in `GuidFormatter`]; parse case-insensitively.
- `TimeSpan` is a signed Int64 of .NET ticks (100 ns per tick)
  [S: MessagePack-CSharp `TimeSpanFormatter`]. Examples:
  1 second = `10_000_000`; 60 seconds = `600_000_000`.
- `DateTimeOffset` is a 2-element array
  `[timestamp-extension, offset-minutes]` where the timestamp extension
  has type `-1` and follows the MessagePack timestamp spec, and the
  offset is an integer number of minutes [S: MessagePack-CSharp
  `DateTimeOffsetFormatter`; [L] the spectator replay path exercised
  this shape]. `DateTimeOffset?` is nil or the two-element array.
- `object` inside `Dictionary<string, object>` is resolved by the
  model's custom formatter (only used by `APIMod.Settings`; see §2.4).

### 1.3 Union encoding

[S] `[Union(k, typeof(Derived))]` on an abstract base writes
`[k, derivedPayload]`. Because the client's
`SignalRUnionWorkaroundResolver` redirects derived runtime types to the
base formatter, derived values always arrive in union form even when
declared with a derived static type.

| Base type | Union key → derived type | Source |
|---|---|---|
| `MatchRoomState` | 0 `TeamVersusRoomState`, 1 `MatchmakingRoomState`, 2 `RankedPlayRoomState`, 3 `StandardMatchRoomState` | `osu.Game/Online/Multiplayer/MatchRoomState.cs` |
| `MatchUserState` | 0 `TeamVersusUserState` | `MatchUserState.cs` |
| `MatchUserRequest` | 0 `ChangeTeamRequest`, 1 `StartMatchCountdownRequest`, 2 `StopCountdownRequest`, 3 `MatchmakingAvatarActionRequest`, 4 `RankedPlayCardHandReplayRequest`, 5 `SetLockStateRequest`, 6 `RollRequest`, 7 `ChangeSlotRequest` | `Multiplayer/MatchUserRequest.cs` |
| `MatchServerEvent` | 0 `CountdownStartedEvent`, 1 `CountdownStoppedEvent`, 2 `MatchmakingAvatarActionEvent`, 3 `RankedPlayCardHandReplayEvent`, 4 `RollEvent` | `MatchServerEvent.cs` |
| `MultiplayerCountdown` | 0 `MatchStartCountdown`, 1 `ForceGameplayStartCountdown`, 2 `ServerShuttingDownCountdown`, 3 `MatchmakingStageCountdown`, 4 `RankedPlayStageCountdown`, 5 `TournamentCountdown` | `MultiplayerCountdown.cs` |
| `MatchmakingQueueStatus` | 0 `Searching`, 1 `MatchFound`, 2 `JoiningMatch` | `Matchmaking/MatchmakingQueueStatus.cs` |

All union payloads themselves use positional array encoding. Nested
unions are allowed: e.g. `MatchEvent(CountdownStartedEvent(...))` is
`[0, [[0, [id, ticks]]]]` for a `MatchStartCountdown`.

## 2. Shared value models

### 2.1 Enums

[S] Underlying values from each enum declaration:

| Enum | Values |
|---|---|
| `MultiplayerRoomState` | `Open=0`, `WaitingForLoad=1`, `Playing=2`, `Closed=3` |
| `MultiplayerUserState` | `Idle=0`, `Ready=1`, `WaitingForLoad=2`, `Loaded=3`, `ReadyForGameplay=4`, `Playing=5`, `FinishedPlay=6`, `Results=7`, `Spectating=8` |
| `MultiplayerRoomUserRole` | `Player=0`, `Referee=1` |
| `QueueMode` | `HostOnly=0`, `AllPlayers=1`, `AllPlayersRoundRobin=2` |
| `MatchType` | `Playlists=0`, `HeadToHead=1`, `TeamVersus=2`, `Matchmaking=3`, `RankedPlay=4` |
| `MatchmakingPoolType` | `QuickPlay=0`, `RankedPlay=1` |
| `MatchmakingStage` | `WaitingForClientsJoin=0`, `RoundWarmupTime=1`, `UserBeatmapSelect=2`, `ServerBeatmapFinalised=3`, `WaitingForClientsBeatmapDownload=4`, `GameplayWarmupTime=5`, `Gameplay=6`, `ResultsDisplaying=7`, `Ended=8` |
| `RankedPlayStage` | `WaitForJoin=0`, `RoundWarmup=1`, `CardDiscard=2`, `FinishCardDiscard=3`, `CardPlay=4`, `FinishCardPlay=5`, `GameplayWarmup=6`, `Gameplay=7`, `Results=8`, `Ended=9` |
| `MatchmakingAvatarAction` | `Jump=0` |
| `DownloadState` | `Unknown=0`, `NotDownloaded=1`, `Downloading=2`, `Importing=3`, `LocallyAvailable=4` |
| `SpectatedUserState` | `Idle=0`, `Playing=1`, `Paused=2`, `Passed=3`, `Failed=4`, `Quit=5` |
| `GameplayAbortReason` | `LoadTookTooLong=0`, `HostAbortedTheMatch=1` |
| `HitResult` | `None=0`, `Miss=1`, `Meh=2`, `Ok=3`, `Good=4`, `Great=5`, `Perfect=6`, `SmallTickMiss=7`, `SmallTickHit=8`, `LargeTickMiss=9`, `LargeTickHit=10`, `SmallBonus=11`, `LargeBonus=12`, `IgnoreMiss=13`, `IgnoreHit=14`, `ComboBreak=15`, `SliderTailHit=16`, `LegacyComboIncrease=99` |
| `ReplayButtonState` (flags) | `None=0`, `Left1=1`, `Right1=2`, `Left2=4`, `Right2=8`, `Smoke=16` |

Dictionary keys using `HitResult` are integer enum values in canonical
MessagePack-CSharp output [S]. Existing Nagoya spectator decoding also
accepts string names such as `"great"` for resilience [L: integration
fixture]; a new strict codec should emit integers and may accept strings
only if it also enforces a bounded vocabulary.

### 2.2 `APIMod`

Source: `osu.Game/Online/API/APIMod.cs`,
`osu.Game/Online/API/ModSettingsDictionaryFormatter.cs`.

| Key | Field | Type | Nullable |
|---|---|---|---|
| 0 | `Acronym` | string | no (default `""`) |
| 1 | `Settings` | custom `Dictionary<string, object>` | dictionary itself can be null |

[S] `Settings` is encoded by `ModSettingsDictionaryFormatter`:
`Serialize` writes an array header of `value.Count`, then for each entry
writes the key string followed by `PrimitiveObjectFormatter` value.
`Deserialize` reads an array header `itemCount` and loops `itemCount`
times reading a key/value pair. Consequences:

- Empty settings encode as an empty MessagePack array (`0x90`), **not**
  an empty map [S].
- For non-empty settings the serializer emits `Count` key/value **pairs**
  under an array header of `Count` rather than `2*Count`; a generic
  MessagePack array validator will see too many elements. This is a
  source-level quirk/defect and must be verified with a capture before a
  client with non-default mod settings is accepted [S source inspection;
  U wire behavior]. Tracked in `open-questions.md`.
- A defensive decoder should be prepared for nil, an empty array, a map
  (used by some existing synthetic fixtures), and the upstream pair
  sequence, without consuming bytes past the enclosing invocation
  payload [I].

Fixture convention: `fixtures/` encodes empty settings as `[]`.
Nagoya's existing spectator decoder currently accepts only nil or map;
neither changes production code here, but this is a compatibility gap to
track when multiplayer mod selection is implemented.

### 2.3 `BeatmapAvailability`

Source: `osu.Game/Online/Rooms/BeatmapAvailability.cs`.

| Key | Field | Type | Notes |
|---|---|---|---|
| 0 | `State` | `DownloadState` | required |
| 1 | `DownloadProgress` | `float?` | null unless `Downloading` |

### 2.4 Multiplayer room models

#### `MultiplayerRoom`
Source: `osu.Game/Online/Multiplayer/MultiplayerRoom.cs`.

| Key | Field | Type | Nullable |
|---|---|---|---|
| 0 | `RoomID` | int64 | no |
| 1 | `State` | `MultiplayerRoomState` | no |
| 2 | `Settings` | `MultiplayerRoomSettings` | no (default init) |
| 3 | `Users` | `[MultiplayerRoomUser]` | no |
| 4 | `Host` | `MultiplayerRoomUser?` | yes |
| 5 | `MatchState` | `MatchRoomState?` | yes (union) |
| 6 | `Playlist` | `[MultiplayerPlaylistItem]` | no |
| 7 | `ActiveCountdowns` | `[MultiplayerCountdown]` | no (union list) |
| 8 | `ChannelID` | int32 | no |

`CurrentPlaylistItem` is not serialized (`IgnoreMember`); it is derived
from `Playlist` by matching `Settings.PlaylistItemId`.

#### `MultiplayerRoomSettings`
Source: `osu.Game/Online/Multiplayer/MultiplayerRoomSettings.cs`.

| Key | Field | Type | Nullable | Notes |
|---|---|---|---|---|
| 0 | `Name` | string | no | default `"Unnamed room"` |
| 1 | `PlaylistItemId` | int64 | no | server authoritative; client value ignored on `ChangeSettings` |
| 2 | `Password` | string | no | default `""` |
| 3 | `MatchType` | `MatchType` | no | default `HeadToHead` |
| 4 | `QueueMode` | `QueueMode` | no | default `HostOnly` |
| 5 | `AutoStartDuration` | `TimeSpan` (ticks) | no | zero disables auto-start |
| 6 | `AutoSkip` | bool | no | |
| 7 | `MaxParticipants` | byte? | yes | null = no limit/no slots; 2..16 |

#### `MultiplayerRoomUser`
Source: `osu.Game/Online/Multiplayer/MultiplayerRoomUser.cs`.

| Key | Field | Type | Nullable |
|---|---|---|---|
| 0 | `UserID` | int32 | no |
| 1 | `State` | `MultiplayerUserState` | no (default `Idle`) |
| 2 | `BeatmapAvailability` | `BeatmapAvailability` | no |
| 3 | `Mods` | `[APIMod]` | no (empty default) |
| 4 | `MatchState` | `MatchUserState?` | yes (union) |
| 5 | `RulesetId` | int32? | yes |
| 6 | `BeatmapId` | int32? | yes |
| 7 | `VotedToSkipIntro` | bool | no |
| 8 | `Role` | `MultiplayerRoomUserRole` | no |

`User` (`APIUser?`) is `[IgnoreMember]` and is resolved client-side
through `GET /api/v2/users?ids[]=...` (`MultiplayerClient.PopulateUsers`
batches ≤ 50 IDs) [S].

#### `MultiplayerPlaylistItem`
Source: `osu.Game/Online/Rooms/MultiplayerPlaylistItem.cs`.

| Key | Field | Type | Nullable | Notes |
|---|---|---|---|---|
| 0 | `ID` | int64 | no | server DB id |
| 1 | `OwnerID` | int32 | no | room owner; for matchmaking/ranked play may be BanchoBot or synthetic |
| 2 | `BeatmapID` | int32 | no | |
| 3 | `BeatmapChecksum` | string | no | MD5 |
| 4 | `RulesetID` | int32 | no | legacy ruleset id |
| 5 | `RequiredMods` | `[APIMod]` | no | |
| 6 | `AllowedMods` | `[APIMod]` | no | empty for freestyle (usually) |
| 7 | `Expired` | bool | no | |
| 8 | `PlaylistOrder` | uint16 | no | undefined for expired items |
| 9 | `PlayedAt` | `DateTimeOffset?` | yes | |
| 10 | `StarRating` | float64 | no | beatmap difficulty rating |
| 11 | `Freestyle` | bool | no | |

### 2.5 Match-type state models

#### `StandardMatchRoomState` (union key 3)
Source: `StandardMatchRoomState.cs`.

| Key | Field | Type | Nullable |
|---|---|---|---|
| 0 | *(gap)* | nil | array slot always present |
| 1 | `Locked` | bool | no |
| 2 | `Slots` | `[int32?]?` | yes | length equals `MaxParticipants` or null when no limit |

#### `TeamVersusRoomState` (union key 0, extends Standard)
Source: `Multiplayer/MatchTypes/TeamVersus/TeamVersusRoomState.cs`.

| Key | Field | Type | Nullable |
|---|---|---|---|
| 0 | `Teams` | `[MultiplayerTeam]` | no; default IDs 0 `"Team Red"`, 1 `"Team Blue"` |
| 1 | `Locked` | bool | no |
| 2 | `Slots` | `[int32?]?` | yes |

`MultiplayerTeam`: `[0: ID int32, 1: Name string]` (source:
`MultiplayerTeam.cs`).

#### `TeamVersusUserState` (union key 0)
Source: `TeamVersusUserState.cs`. `[0: TeamID int32]`.

#### `MatchmakingRoomState` (union key 1)
Source: `Multiplayer/MatchTypes/Matchmaking/MatchmakingRoomState.cs`.

| Key | Field | Type | Nullable | Notes |
|---|---|---|---|---|
| 0 | `Stage` | `MatchmakingStage` | no | |
| 1 | `CurrentRound` | int32 | no | 1-based |
| 2 | `CandidateItems` | `[int64]` | no | may include `-1` random |
| 3 | `CandidateItem` | int64 | no | may be `-1` |
| 4 | `Users` | `MatchmakingUserList` | no | map wrapper |
| 5 | `GameplayItem` | int64 | no | |

`MatchmakingUserList` [`UserDictionary: Dictionary<int, MatchmakingUser>`]
and `MatchmakingUser`:
`[0: UserId int32, 1: Placement int32?, 2: Points int32,
3: Rounds MatchmakingRoundList, 4: AbandonedAt DateTimeOffset?]`.
`MatchmakingRoundList` [`RoundsDictionary: Dictionary<int,
MatchmakingRound>`]; `MatchmakingRound`:
`[0: Round int32, 1: Placement int32, 2: TotalScore int64,
3: Accuracy float64, 4: MaxCombo int32, 5: Statistics Dictionary<HitResult,int>]`.

#### `RankedPlayRoomState` (union key 2)
Source: `Multiplayer/MatchTypes/RankedPlay/RankedPlayRoomState.cs`.

| Key | Field | Type | Nullable | Default |
|---|---|---|---|---|
| 0 | `Stage` | `RankedPlayStage` | no | WaitForJoin |
| 1 | `CurrentRound` | int32 | no | |
| 2 | `DamageMultiplier` | float64 | no | 0.5 |
| 3 | `Users` | `Dictionary<int, RankedPlayUserInfo>` | no | empty map |
| 4 | `ActiveUserId` | int32? | yes | |
| 5 | `StarRating` | float64 | no | |
| 6 | `WinningUserId` | int32? | yes | |

`RankedPlayUserInfo`:
`[0: Rating int32, 1: Life int32 (default 1_000_000),
2: Hand [RankedPlayCardItem], 3: RatingAfter int32,
4: DamageInfo RankedPlayDamageInfo?, 5: RoundsWon int32,
6: DamageMultiplier float64 (default 0.5)]`.

`RankedPlayCardItem`: `[0: ID Guid string]`.

`RankedPlayDamageInfo`:
`[0: Damage int32, 1: RawDamage int32, 2: OldLife int32,
3: NewLife int32, 4: DirectDamage int32, 5: Multiplier float64,
6: BonusDamage int32]`.

### 2.6 Countdowns

Source: `MultiplayerCountdown.cs`, `MatchStartCountdown.cs`,
`ForceGameplayStartCountdown.cs`, `ServerShuttingDownCountdown.cs`,
`TournamentCountdown.cs`,
`Online/Matchmaking/MatchmakingStageCountdown.cs`,
`Online/RankedPlay/RankedPlayStageCountdown.cs`.

All are union keyed in `MultiplayerCountdown`; base payload:

| Key | Field | Type |
|---|---|---|
| 0 | `ID` | int32 |
| 1 | `TimeRemaining` | `TimeSpan` (ticks) |

Derived payloads add key 2 where present:

| Union key | Type | Extra key 2 |
|---|---|---|
| 0 | `MatchStartCountdown` | none |
| 1 | `ForceGameplayStartCountdown` | none |
| 2 | `ServerShuttingDownCountdown` | none |
| 3 | `MatchmakingStageCountdown` | `Stage: MatchmakingStage` |
| 4 | `RankedPlayStageCountdown` | `Stage: RankedPlayStage` |
| 5 | `TournamentCountdown` | `Reason: string?` |

`IsExclusive` is `[IgnoreMember]`, never serialized (all are exclusive
in server's `StartCountdown`: new exclusive countdown stops all active
countdowns of the same runtime type, not all countdowns; see
`match-lifecycle.md`).

### 2.7 Requests (`MatchUserRequest`)

Source: `Multiplayer/MatchUserRequest.cs` plus derived files. Each
derived payload is a positional array:

| Union key | Type | Fields |
|---|---|---|
| 0 | `ChangeTeamRequest` | `[0: TeamID int32]` |
| 1 | `StartMatchCountdownRequest` | `[0: Duration TimeSpan ticks]` |
| 2 | `StopCountdownRequest` | `[0: ID int32]` |
| 3 | `MatchmakingAvatarActionRequest` | `[0: Action MatchmakingAvatarAction]` |
| 4 | `RankedPlayCardHandReplayRequest` | `[0: Frames [RankedPlayCardHandReplayFrame]]`; frame = `[0: Delay float64, 1: Cards Dictionary<Guid-string, RankedPlayCardState>]`; card state = `[0: Hovered bool, 1: Pressed bool, 2: Selected bool, 3: Dragged bool, 4: Order int32, 5: DragX float32, 6: DragY float32]` |
| 5 | `SetLockStateRequest` | `[0: Locked bool]` |
| 6 | `RollRequest` | `[0: Max uint32?]` (null allowed, server defaults to 100) |
| 7 | `ChangeSlotRequest` | `[0: SlotID uint8]` |

### 2.8 Events (`MatchServerEvent`)

Source: `MatchServerEvent.cs`, `Countdown/CountdownStartedEvent.cs`,
`Countdown/CountdownStoppedEvent.cs`,
`Online/Matchmaking/Events/MatchmakingAvatarActionEvent.cs`,
`Online/RankedPlay/RankedPlayCardHandReplayEvent.cs`,
`Multiplayer/RollEvent.cs`.

| Union key | Type | Payload |
|---|---|---|
| 0 | `CountdownStartedEvent` | `[0: Countdown MultiplayerCountdown (union)]` → effectively `[countdownUnion]` |
| 1 | `CountdownStoppedEvent` | `[0: ID int32]` |
| 2 | `MatchmakingAvatarActionEvent` | `[0: UserId int32, 1: Action MatchmakingAvatarAction]` |
| 3 | `RankedPlayCardHandReplayEvent` | `[0: UserId int32, 1: Frames [RankedPlayCardHandReplayFrame]]` |
| 4 | `RollEvent` | `[0: UserID int32, 1: Max uint32, 2: Result uint32]` |

### 2.9 Matchmaking models

Source: `Online/Matchmaking/*`.

| Type | Shape |
|---|---|
| `MatchmakingPool` | `[0: Id int32, 1: RulesetId int32, 2: Variant int32, 3: Name string, 4: Type MatchmakingPoolType]` |
| `MatchmakingPoolType` | enum above |
| `MatchmakingJoinLobbyRequest` | `[0: PoolId int32]` |
| `MatchmakingJoinLobbyResponse` | empty `[MessagePackObject]` → empty array `[]` [I: MessagePack-CSharp no-member object array format] |
| `MatchmakingIssueDuelRequest` | `[0: UserId int32, 1: PoolId int32]` |
| `MatchmakingIssueDuelResponse` | empty array |
| `MatchmakingAcceptDuelRequest` | `[0: Id Guid string]` |
| `MatchmakingAcceptDuelResponse` | empty array |
| `MatchmakingRoomInvitationParams` | `[0: Type MatchmakingPoolType]` |
| `MatchmakingDuelIssuedParams` | `[0: Id Guid string, 1: UserId int32, 2: Pool MatchmakingPool]` |
| `MatchmakingQueueStatus` | union: `[0, []]` Searching, `[1, []]` MatchFound, `[2, []]` JoiningMatch [I payload empty array] |
| `MatchmakingLobbyStatus` | `[0: UsersInQueue [int32], 1: RatingDistribution [(int32 Rating, int32 Count)], 2: UserRating int32?, 3: RecentMatches [MatchRoomState union], 4: UserSigma float64?, 5: UserRank int32?]` |

`RatingDistribution` uses C# `ValueTuple<int,int>` encoded as a
2-element array `[rating, count]` [I: MessagePack-CSharp built-in tuple
formatter]. Confirm with a capture before strict validation.

## 3. Spectator models

Sources: `Online/Spectator/SpectatorState.cs`, `FrameDataBundle.cs`,
`FrameHeader.cs`, `SpectatorUser.cs`, `Replays/Legacy/LegacyReplayFrame.cs`,
`Rulesets/Replays/ReplayFrame.cs`,
`Rulesets/Scoring/ScoreProcessor.cs` (`ScoreProcessorStatistics`).

### `SpectatorState`
| Key | Field | Type | Nullable |
|---|---|---|---|
| 0 | `BeatmapID` | int32? | yes |
| 1 | `RulesetID` | int32? | yes |
| 2 | `Mods` | `[APIMod]` | no (`NotNull`, default empty) |
| 3 | `State` | `SpectatedUserState` | no |
| 4 | `MaximumStatistics` | `Dictionary<HitResult,int>` | no (default empty map) |

### `FrameDataBundle`
`[0: Header FrameHeader, 1: Frames [LegacyReplayFrame]]`.

### `FrameHeader`
| Key | Field | Type | Nullable | Notes |
|---|---|---|---|---|
| 0 | `TotalScore` | int64 | no | |
| 1 | `Accuracy` | float64 | no | |
| 2 | `Combo` | int32 | no | |
| 3 | `MaxCombo` | int32 | no | |
| 4 | `Statistics` | `Dictionary<HitResult,int>` | no | canonical integer keys |
| 5 | `ScoreProcessorStatistics` | `ScoreProcessorStatistics` | no | see below |
| 6 | `ReceivedTime` | `DateTimeOffset` | no in current code; older clients may omit [U] | `[timestampExt(-1), offsetMinutes]`; server fills/uses for replay metadata |
| 7 | `Mods` | `[APIMod]` | no | |
| 8 | `TotalScoreWithoutMods` | int64? | yes | backwards-compatible null |
| 9 | `Pauses` | `[int32]?` | yes | backwards-compatible null; pause times ms |

`ScoreProcessorStatistics`:
`[0: BaseScore float64, 1: MaximumBaseScore float64,
2: AccuracyJudgementCount int32, 3: ComboPortion float64,
4: BonusPortion float64]`.

### `LegacyReplayFrame`
Inherits `ReplayFrame`, which declares `[Key(0)] Time double`; the
derived class adds:

| Key | Field | Type | Nullable |
|---|---|---|---|
| 0 | `Time` | float64 | no |
| 1 | `MouseX` | float32? | yes |
| 2 | `MouseY` | float32? | yes |
| 3 | `ButtonState` | `ReplayButtonState` flags (int32) | no |

### `SpectatorUser`
`[0: OnlineID int32, 1: Username string]`.

## 4. Metadata hub models relevant to multiplayer

Sources: `Online/Metadata/MultiplayerPlaylistItemStats.cs`,
`MultiplayerRoomScoreSetEvent.cs`.

- `MultiplayerPlaylistItemStats`:
  `[0: PlaylistItemID int64, 1: TotalScoreDistribution [13 x int64],
  2: CumulativeScore int64, 3: LastProcessedScoreID uint64]`.
  Bin `i` covers `floor(total_score / 100000)` clamped to `0..12`; bin 12
  holds ≥1,200,000.
- `MultiplayerRoomScoreSetEvent`:
  `[0: RoomID int64, 1: PlaylistItemID int64, 2: ScoreID int64,
  3: UserID int32, 4: TotalScore int64, 5: NewRank int32?]`.

## 5. Unknown or version-sensitive wire details

- Whether MessagePack-CSharp emits *all* trailing optional fields or
  omits null/default trailing members in these models is not explicitly
  configured in the pinned code; the server uses default
  `MessagePackSerializerOptions` with `SignalRUnionWorkaroundResolver`.
  Standard MessagePack-CSharp array encoding always emits all declared
  keys (including nil for null values) [S from serializer model], while
  decoders accept shorter arrays using default values? Existing Nagoya
  spectator parser accepts trailing omission. Treat missing trailing
  fields as defaults only where a field is nullable/optional; verify via
  fixture capture. See `open-questions.md`.
- The non-empty `APIMod.Settings` pair-sequence layout is a source-level
  defect risk; do not claim compatibility without a capture.
- `ValueTuple` / empty `[MessagePackObject]` encodings are marked [I];
  confirm with a tiny client-side fixture or C# helper before relying on
  them in tests.
