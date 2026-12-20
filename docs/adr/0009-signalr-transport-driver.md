# ADR-0009: SignalR transport as a dedicated driver crate

- Status: accepted (v0.4.0)
- Date: 2026-12-20

## Context

The actual osu!lazer client speaks SignalR with the **MessagePack hub
protocol only** (ppy/osu @ `88a1332` `HubClientConnector.cs`:
`AddMessagePackProtocol` with `SignalRUnionWorkaroundResolver`, no JSON
protocol) over WebSockets, negotiating via
`POST /signalr/{hub}/negotiate?negotiateVersion=1`. Presence display,
beatmap metadata updates and (future) spectator/multiplayer all depend
on this stack. v0.3.1 documented the contract but implemented nothing.

v0.4.0 implements the metadata hub (presence/status contracts) — the
minimum the actual client needs to come fully online — and needs a
reusable transport for the future spectator/multiplayer hubs without
prematurely implementing them (project requirements §2, §9).

## Decisions

1. **Dedicated driver crate `nagoya-signalr`.** The SignalR machinery
   (negotiate token issuance, JSON handshake, VarInt-framed MessagePack
   invocation/completion messages, the union-workaround resolver,
   WebSocket transport, keepalive/timeouts, bounded queues and message
   sizes, reconnection/cancellation, typed errors) lives in one crate
   with **no domain services and no storage access**. Hub semantics
   (which methods/events a hub exposes) live in the consuming gateway
   module (`nagoya-lazer-gateway::signalr`), so the same driver serves
   future hubs.
2. **Transport details never reach the core domain.** Core services
   see presence/status as domain concepts; SignalR types stay in the
   gateway + driver (ADR-0001 dependency rules, project requirements
   §2 "Keep SignalR transport details outside the core domain
   services").
3. **Only the metadata hub in v0.4.0.** Spectator, multiplayer and
   referee negotiate paths answer an honest **404** so clients retry
   harmlessly instead of speaking to a half-implemented hub. No
   fabricated successful responses.
4. **Bounded everything.** Message sizes, queue depths, connection
   counts and negotiate-token lifetimes are bounded; malformed input is
   rejected with typed errors and covered by malformed-input tests
   (project requirements §9, §11).
5. **Evidence-gated hub contracts.** Every hub method/event implemented
   cites the pinned references (ppy/osu @ `88a1332`,
   ppy/osu-server-spectator @ `69129dd`) and is verified at three
   levels: unit tests, wire-protocol integration tests, and the actual
   client (connection verified 2026-12-20:
   `OnlineMetadataClient connected!`).

## Consequences

- The metadata hub connection is actual-client verified; displaying a
  second user's presence in the client UI remains NOT TESTED (no second
  actual client driven).
- Future spectator/multiplayer hubs reuse `nagoya-signalr` unchanged;
  only gateway modules grow.
- LongPolling transport is not implemented (the pinned client uses
  WebSockets); it remains available as future work if a client requires
  it.
