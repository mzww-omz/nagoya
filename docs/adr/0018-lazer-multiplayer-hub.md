# ADR-0018: Lazer realtime multiplayer hub on the shared service (v0.7.0)

- Status: accepted (v0.7.0)
- Date: 2026-12-21
- Amends: ADR-0016 (multiplayer semantics), ADR-0009 (SignalR transport)

## Context

v0.6.0 built the shared, protocol-independent `MultiplayerService`
consumed by the stable Bancho gateway and the lazer room REST read
surface; the lazer realtime hub answered an honest 404. v0.7.0
implements the researched `/signalr/multiplayer` hub contracts
(`docs/research/multiplayer/lazer/`, pinned ppy/osu @ `88a1332`,
ppy/osu-server-spectator @ `69129dd`, osu-web @ `110e9d0`) and
completes the room REST surface, while hardening the stable path
(16 audited defects) and notifications (7 audited defects).

## Decisions

1. **One service, three surfaces.** The hub, the stable gateway and
   the room REST API all translate into the same
   `nagoya-multiplayer::MultiplayerService`; no lazer-specific domain
   model was created. Lazer concepts (playlist items, room kinds,
   queue modes, countdown ids, rolls) were added to the shared domain
   as protocol-independent types (`nagoya-domain`), with wire mapping
   only in the gateways. The domain stays free of SignalR, Bancho and
   HTTP types.

2. **Hub scope is the core room contract.** Implemented:
   CreateRoom, JoinRoom(WithPassword), LeaveRoom, InvitePlayer,
   TransferHost, KickUser, ChangeSettings, ChangeState,
   ChangeBeatmapAvailability, ChangeUserMods, SendMatchRequest
   (slot/team/lock/roll/countdown), StartMatch, AbortMatch,
   AbortGameplay, Add/Edit/RemovePlaylistItem, with full snapshot
   completions and the researched client callbacks. Explicitly
   unsupported with honest error completions (never fabricated
   success): matchmaking, ranked play, referee hub, user style,
   skip-intro voting, the Spectating state. Room score
   token/submission, leaderboard and events REST routes remain
   unimplemented (honest 404).

3. **Event delivery reuses the shared router.** A per-connection
   forwarder drains the session's router outbox (woken by an optional
   runtime-agnostic notify hook, with a 250 ms bounded fallback poll)
   and translates domain events into the researched callbacks. Both
   gateways therefore observe the same room events; cross-client
   wire interoperability is structurally possible but **not claimed**
   without actual-client verification.

4. **Reconnect keeps the Nagoya grace policy.** Disconnect marks the
   slot disconnected (shared 60 s grace, ADR-0016 §5); reconnect
   restores it; `JoinRoom` for the room the user already occupies is
   an idempotent rejoin returning a fresh snapshot. This deviates
   from upstream (which removes membership on disconnect and relies
   on client rejoin) and is documented in
   `docs/protocol/multiplayer.md` §4.3.

5. **Error strings follow the researched client parser.** Completions
   carry `<ExceptionKind>: <message>` so the pinned client's
   `GetHubExceptionMessage` (text after the first colon) displays the
   human message; domain errors map to the researched exception
   kinds. Exact upstream message text remains an open research
   question; no compatibility claim is made for exact strings.

6. **Countdowns are timer-driven with a maintenance fallback.** Hub
   operations spawn per-countdown timer tasks that call
   `begin_play` when the countdown elapses; a dedicated 1 s server
   tick (`NAGOYA_MULTIPLAYER_TICK_SECS`) sweeps as fallback. The
   lazer WaitingForLoad/load-barrier flow is approximated: client
   `Loaded`/`ReadyForGameplay` reports are recorded via the domain
   load flag, but gameplay start is countdown-driven, not
   barrier-driven (documented deviation).

7. **Evidence levels.** Stable multiplayer: community-verified
   (bancho.py @ `f10c03a3`), integration-tested, defect-hardened.
   Lazer hub/REST: primary evidence (pinned references), codec
   validated byte-exactly against the **independent** research
   fixtures (not captured from the encoder under test), plus real
   HTTP + WebSocket integration tests. Actual-client verification of
   all multiplayer flows: **NOT TESTED** (recorded honestly in
   `docs/verification/actual-client-report.md`).

## Consequences

- The lazer lounge can discover, create, join and play in rooms
  against Nagoya at the protocol level; actual-client confirmation
  is pending a laboratory run.
- Match completion for lazer clients still requires the room score
  REST routes (deferred), so full actual-client match journeys are
  not yet possible.
- Mixed stable/lazer rooms share authoritative state but wire-level
  interoperability is unverified and unclaimed.
- ADR-0016 §11 (lazer surface honesty) is superseded by
  `docs/protocol/multiplayer.md` §4 for the implemented surface;
  its deviation list remains authoritative for the stable wire.
