# Lazer multiplayer, playlist and spectator interoperability research

Scope: implementation-ready interoperability specifications for the
osu!lazer **multiplayer hub**, **playlist rooms**, and **spectator hub**,
including their REST companion endpoints, MessagePack wire contracts,
room/user state machines, match lifecycle, playlist operations, replay
upload, live spectating, reconnection, and server-side verification.
This tree is **research only** and changes no production code.

## Evidence basis (pinned)

| Reference | Pinned revision | Role in this research |
|---|---|---|
| [`ppy/osu`](https://github.com/ppy/osu) | `88a1332373e7a2896d0495dd98c402cdc48ddbe5` | Lazer client contracts: hub client interfaces, MessagePack model types, REST request classes, client-side state machines and ordering |
| [`ppy/osu-server-spectator`](https://github.com/ppy/osu-server-spectator) | `69129ddb2fc035730e394430f2c4e1e6f13c5be6` | Official realtime server contracts: `MultiplayerHub`, `SpectatorHub`, `MetadataHub` room watching, stateful connection handling, persistence and event dispatch |
| [`ppy/osu-web`](https://github.com/ppy/osu-web) | `110e9d0f66cfa0ae685b3674d9d152dd7174e754` | Official REST API v2 room/playlist/score endpoints, JSON transformers, room creation/join/score validation |
| Nagoya laboratory report | `docs/verification/actual-client-report.md`, `docs/verification/v0.5.0-in-app.md` | Recorded authorized actual-client observations; **no successful multiplayer room traffic is recorded** (see "Laboratory evidence") |

References are shallow clones in the git-ignored `references/` directory.
No upstream implementation code, proprietary assets, client binaries or
captured private traffic is copied into this tree.

### Evidence labels used in every contract

Each contract carries one or more labels:

- **[S] Confirmed by upstream source** — observable behavior/type is
  directly defined by a cited symbol at a pinned revision.
- **[L] Observed in authorized laboratory** — recorded in Nagoya's
  verification reports or a committed fixture run. Includes only what was
  actually observed.
- **[I] Inferred** — derived by combining confirmed facts; still needs
  verification before compatibility claims.
- **[U] Unknown** — unresolved; tracked in
  [`open-questions.md`](open-questions.md).

Compatibility claims must use ADR-0006 evidence levels
(`docs/compatibility.md`); a documented contract in this tree is not an
actual-client PASS.

### Laboratory evidence actually available

- **Recorded [L]:** the pinned Lazer client attempts SignalR negotiation
  against `/signalr/spectator` and `/signalr/multiplayer` at startup and
  retries harmlessly when they answer 404
  (`docs/verification/actual-client-report.md`, v0.4.0 defect notes).
  `/signalr/metadata` negotiated 200 and opened a WebSocket.
- **Recorded [L]:** the actual Lazer client uploaded replay frames over
  the `/signalr/spectator` hub (`BeginPlaySessionV2`,
  `SendFrameDataV2`, `EndPlaySessionV2`) for scores 237/238 in v0.4.3;
  frame/header MessagePack shapes and `DateTimeOffset` timestamp extension
  were exercised (`docs/verification/actual-client-report.md`; ADR-0014).
- **Not available in repository evidence:** captured negotiation, room
  creation, joining, readying, match start, results, host migration,
  playlist editing, matchmaking, or live spectating traffic from an
  authorized Lazer multiplayer session. Those contracts are [S]/[I]
  only until the verification plan is executed.

## Document index

| Document | Contents |
|---|---|
| [`rest-api.md`](rest-api.md) | REST v2 room discovery/creation/show/close/join/part/events/leaderboard/playlist score index/show/token/submit; JSON shapes, auth, validation, errors; LIO interop used by the official realtime server |
| [`signalr-contracts.md`](signalr-contracts.md) | Hub paths, negotiation, authentication/version/connection limits, SignalR handshake/framing, every multiplayer/matchmaking/ranked-play/spectator/metadata-room callback method, error map, related RefereeHub |
| [`messagepack-schema.md`](messagepack-schema.md) | Positional MessagePack schemas for every hub payload, union keys, enums, nullable fields, .NET `TimeSpan`/`DateTimeOffset`/`Guid`, `APIMod` settings caveat, bounded decoding notes |
| [`room-state-machine.md`](room-state-machine.md) | Room states, user states, transitions, ready/spectating rules, host migration, slots/teams, settings constraints, room lifetime/cleanup |
| [`match-lifecycle.md`](match-lifecycle.md) | Countdowns, match start/load/playing/results/abort, skip-intro voting, score submission/results ordering, event order, matchmaking and ranked-play stages |
| [`playlist.md`](playlist.md) | Playlist item model, add/edit/remove validation, queue modes/order algorithms, expiry/current item, per-item score token rules, limits |
| [`spectator.md`](spectator.md) | Spectator hub methods/callbacks, replay-upload buffer/upload pipeline, watching semantics, state sync, relationship to multiplayer |
| [`reconnect.md`](reconnect.md) | Stateful connection ownership, duplicate connections, disconnects, graceful server shutdown, client reconnect backoff, snapshot resync vs rejoin, state lost on restart |
| [`implementation-plan.md`](implementation-plan.md) | Rust implementation architecture respecting Nagoya crate boundaries, storage ports, staged milestones, risks and non-goals |
| [`verification-plan.md`](verification-plan.md) | Fixture, unit, domain, storage, synthetic wire, soak and actual-client verification plan with PASS/FAIL/BLOCKED/NOT TESTED classification |
| [`open-questions.md`](open-questions.md) | Unresolved behavior, source quirks, assumptions that require capture/test before implementation claims |
| [`fixtures/`](fixtures/) | Original synthetic JSON and MessagePack/hex fixtures plus a stdlib Python generator/round-trip checker |

## Upstream symbol map

### Lazer client (`ppy/osu @ 88a1332`)

- `osu.Game/Online/HubClientConnector.cs`: `HubClientConnector`,
  `VERSION_HASH_HEADER`, `CLIENT_SESSION_ID_HEADER`,
  `SERVER_SHUTDOWN_MESSAGE`, **MessagePack-only** protocol registration.
- `osu.Game/Online/SignalRUnionWorkaroundResolver.cs`,
  `SignalRWorkaroundTypes.cs`: union wire encoding workaround and full
  derived-type list.
- `osu.Game/Online/PersistentEndpointClientConnector.cs`: reconnect
  backoff, connection rebuild per attempt.
- `osu.Game/Online/Multiplayer/`: `IMultiplayerServer`,
  `IMultiplayerRoomServer`, `IMultiplayerLoungeServer`,
  `IMultiplayerClient`, `OnlineMultiplayerClient`, `MultiplayerClient`,
  `MultiplayerRoom*`, `MatchUserRequest`, `MatchServerEvent`, countdowns,
  match-type models.
- `osu.Game/Online/Matchmaking/`: `IMatchmakingServer`,
  `IMatchmakingClient`, requests, responses, events, lobby/queue status.
- `osu.Game/Online/RankedPlay/` and
  `osu.Game/Online/Multiplayer/MatchTypes/RankedPlay/`: card, stage,
  hand replay contracts.
- `osu.Game/Online/Rooms/`: `Room`, `PlaylistItem`,
  `MultiplayerPlaylistItem`, `BeatmapAvailability`, REST request
  classes, `MultiplayerScore`/`MultiplayerScores`/`IndexedMultiplayerScores`.
- `osu.Game/Online/Spectator/`: `ISpectatorServer`, `ISpectatorClient`,
  `OnlineSpectatorClient`, `SpectatorClient`, `SpectatorState`,
  `FrameHeader`, `FrameDataBundle`, `SpectatedUserState`.
- `osu.Game/Online/Metadata/`: `MultiplayerPlaylistItemStats`,
  `MultiplayerRoomScoreSetEvent`.

### Official realtime server (`ppy/osu-server-spectator @ 69129dd`)

- `osu.Server.Spectator/Startup.cs`: hub paths, protocol filters,
  MessagePack union resolver, authentication policies, stateful
  reconnects.
- `Authentication/ConfigureJwtBearerOptions.cs`, `JwtUserIdProvider.cs`,
  `ClientVersionChecker.cs`, `ConcurrentConnectionLimiter.cs`,
  `Entities/ConnectionState.cs`, `Hubs/StatefulUserHub.cs`: auth and
  connection lifecycle.
- `Hubs/Multiplayer/MultiplayerHub.cs`,
  `MultiplayerHub_Matchmaking.cs`, `MultiplayerHub_RankedPlay.cs`,
  `MultiplayerRoomController.cs`, `ServerMultiplayerRoom.cs`,
  `MultiplayerEventDispatcher.cs`, `MultiplayerClientState.cs`.
- `Hubs/Multiplayer/Standard/StandardMatchController.cs`,
  `HeadToHeadMatchController.cs`, `TeamVersusMatchController.cs`.
- `Hubs/Multiplayer/Matchmaking/`: `MatchmakingMatchController.cs`,
  `Queue/*`, `RankedPlay/*`.
- `Hubs/Spectator/SpectatorHub.cs`, `SpectatorClientState.cs`,
  `ScoreProcessedSubscriber.cs`; `Hubs/ScoreBuffer.cs`,
  `Hubs/ScoreUploader.cs`.
- `Hubs/Metadata/MetadataHub.cs`: multiplayer room statistics watching.
- `Hubs/Referee/RefereeHub.cs`: tournament-room related surface
  (JSON protocol).
- `Database/DatabaseAccess.cs`, `Database/Models/*`,
  `Services/SharedInterop.cs`: persistence and osu-web LIO interop.
- `GracefulShutdownManager.cs`.

### Official web/API (`ppy/osu-web @ 110e9d0`)

- `routes/web.php`: API v2 routes and `_lio` interop routes.
- `app/Http/Controllers/Multiplayer/RoomsController.php`,
  `app/Http/Controllers/Multiplayer/Rooms/Playlist/ScoresController.php`.
- `app/Models/Multiplayer/Room.php`, `PlaylistItem.php`,
  `ScoreLink.php`, `PlaylistItemUserHighScore.php`,
  `UserScoreAggregate.php`, `RealtimeRoomEvent.php`;
  `app/Models/ScoreToken.php`, `app/Models/Solo/Score.php`.
- `app/Transformers/Multiplayer/*.php`, `ScoreTransformer.php`,
  `ScoreTokenTransformer.php`.
- `app/Singletons/OsuAuthorize.php`: `checkMultiplayerRoomCreate`,
  `checkMultiplayerRoomDestroy`, `checkMultiplayerScoreSubmit`.

## Wire conventions

- REST JSON uses snake_case keys, `Authorization: Bearer <access_token>`,
  and error bodies shaped `{"error": "<message>"}` for validation errors
  (osu-web `InvariantException`). Exact HTTP status mappings are listed
  per endpoint; some are [I] where the upstream exception renderer is
  not cited.
- SignalR uses **only the MessagePack hub protocol** for
  `/multiplayer`, `/spectator`, `/metadata` [S: `Startup.cs` removes
  `json`; `HubClientConnector.cs` registers `AddMessagePackProtocol`
  only]. RefereeHub is JSON-only [S: `Startup.cs`].
- MessagePack models are positional arrays from `[Key(n)]` attributes;
  `[Union]` values are `[unionKey, payload]`; enums serialize as their
  underlying integer; `null` is nil.
- .NET `TimeSpan` is an Int64 count of 100 ns ticks [S: MessagePack-CSharp
  built-in `TimeSpanFormatter`]; .NET `DateTimeOffset` is
  `[timestamp-ext(-1), signed offset-minutes]` [S: built-in
  `DateTimeOffsetFormatter`]; `Guid` is a 36-character hyphenated string
  [S: built-in `GuidFormatter`].

## Fixtures and reproducibility

`fixtures/derive_fixtures.py` is an original stdlib-only generator that
encodes every synthetic MessagePack payload from the documented model
shapes, verifies a local round-trip, and writes `.json` fixtures. All
fixture IDs, text, beatmaps and scores are invented for this research.
Regenerate with:

```sh
cd docs/research/multiplayer/lazer/fixtures
python3 derive_fixtures.py
```

See `fixtures/README.md` for the fixture inventory.
