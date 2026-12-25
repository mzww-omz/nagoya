# Nagoya architecture

Nagoya is a **modular monolith**: one deployable server binary built from a
Cargo workspace of focused library crates (ADR-0001). No microservices, no
mandatory Redis or external workers.

Nagoya is maintained as a **backend-only repository** (ADR-0019): the server,
protocol gateways, shared services, storage adapters, interoperability
tooling, and future web-platform/API development are in scope. Standalone
game-client development is out of scope and its historical code and assets
have been removed from this repository and its retained history.

## Crate map

```text
nagoya-server          executable: wiring, CLI, lifecycle (owns all deps)
 ├── nagoya-bancho-gateway   osu!stable HTTP transport → core commands/events
 ├── nagoya-lazer-gateway    osu!lazer OAuth2 + API v2 + solo scores + SignalR hubs → core
 │    └── signalr module     hub endpoints (metadata hub v0.4.0; spectator
 │                           replay-upload subset + .osr/LZMA, v0.4.3) → nagoya-signalr
 ├── nagoya-signalr         SignalR MessagePack hub protocol driver (v0.4.0, ADR-0009)
 ├── nagoya-core             application services + storage ports
 │    ├── nagoya-domain      transport-independent domain model (std only)
 │    ├── nagoya-auth        Argon2id, session tokens, rate limiting
 │    ├── nagoya-legacy-crypto  narrow client for the isolated legacy
 │    │                      Rijndael-256 helper (v0.4.3, ADR-0013)
 │    ├── nagoya-beatmaps    beatmap metadata/file providers, cache, retry
 │    │                      + priority provider chain (v0.5.0)
 │    ├── nagoya-scoring     submission domain + validation, incl. lazer
 │    │                      judgement-weight accuracy recomputation (v0.4.1)
 │    ├── replays module     ReplayService + ReplayBlobStore port (v0.4.1,
 │    │                      ADR-0011) — transport-independent replay storage
 │    ├── favourites module  FavouriteService + FavouriteRepository port
 │    │                      (v0.5.0) — per-user beatmapset marks
 │    ├── media module       MediaService + MediaRepository / MediaBlobStore
 │    │                      ports (v0.10.0) — validated images, thumbnails,
 │    │                      references, orphan cleanup, bounded archive import
 │    ├── rank_history module RankHistoryService + RankHistoryRepository port
 │    │                      (v0.10.0) — periodic snapshots, retention pruning
 │    ├── nagoya-performance pp/difficulty calculation (pinned rosu-pp)
 │    ├── nagoya-ranking     ordering, pagination, aggregation (pure logic)
 │    ├── score token port   ScoreTokenRepository (v0.4.1, ADR-0010) —
 │    │                      persistent pending-submission lifecycle
 │    ├── nagoya-social      social domain + service + router (v0.3.0)
 │    │                      + persistent notifications (v0.6.0)
 │    └── nagoya-multiplayer rooms/matches service + router (v0.6.0,
 │                           ADR-0016) — ephemeral authoritative room
 │                           state; durable results/chat via port
 ├── nagoya-bancho-protocol  reusable Bancho codec (no axum/sqlx/services)
 └── nagoya-storage          adapters: in-memory, PostgreSQL (SQLx),
                            FileMediaBlobStore (media filesystem store)
```

Crates are created incrementally as they acquire real responsibilities.
Planned but not yet created (no empty placeholders): `nagoya-spectator`,
`nagoya-economy`. (`nagoya-multiplayer` exists since v0.6.0.)

## Dependency rules (enforced by review)

- `nagoya-domain` depends only on `std` — transport-independent.
- `nagoya-core` depends on domain + auth only; **no Bancho packet types**.
- `nagoya-bancho-protocol` is a pure codec: no Axum, no SQLx, no services,
  no async runtime.
- Gateways translate protocol traffic into core/social operations;
  business logic is never duplicated between gateways.
- `nagoya-social` depends on domain + core (ports) only; **no Bancho
  packet types, no Lazer API models** (ADR-0001). Its `SocialRepository`
  port is declared next to the service; adapters live in nagoya-storage.
- `nagoya-signalr` (v0.4.0, ADR-0009) is a transport driver: SignalR
  negotiate/handshake/MessagePack framing only — **no domain services,
  no storage**. Hub semantics (presence/status contracts) live in the
  lazer gateway's `signalr` module; core domain services never see
  SignalR types.
- Storage access lives in `nagoya-storage` behind core ports; protocol
  crates never touch storage.
- `nagoya-server` owns dependency wiring.

## Data flow

```text
osu!stable                         osu!lazer
    |  Bancho HTTP (POST /)            |  OAuth2 + REST (/oauth/token, /api/v2/*)
    v                                  v
nagoya-bancho-gateway             nagoya-lazer-gateway
    |  domain commands/events         |  domain commands/events
    +--------------+------------------+
                   v
            nagoya-core (services)          nagoya-social (v0.3.0)
   accounts / sessions / presence      friends / blocks / mutes / channels
   scores / ranking                    membership / messages / reports /
                                               moderation + MessageRouter
                                               + notifications (v0.6.0)
                                       nagoya-multiplayer (v0.6.0)
                                       rooms / slots / matches / results
                                       + MultiplayerRouter
                   |  ports (traits)          |  ports (traits)
                   +------------+-------------+
                                v
                     nagoya-storage (adapters)
                  in-memory / PostgreSQL

Score lifecycle (v0.2.0, shared by both gateways):
gateway → ScoreService::submit → beatmap resolution (nagoya-beatmaps)
        → validation (nagoya-scoring) → pp (nagoya-performance)
        → atomic record (ScoreRepository) → statistics (nagoya-ranking)
```

Both gateways share the same `AccountService`, `SessionService`,
`PresenceService` and (v0.3.0) `SocialService` instances — the
crossplay foundation: one account can hold sessions from both clients,
presence is common, and the social graph (friends, blocks, channels,
messages) is shared. Stable consumes social events via push outboxes;
lazer consumes the same event stream merged with history
(docs/protocol/chat.md, ADR-0008).

## Media, history and community (v0.10.0)

```text
browser / moderator
   | multipart upload / JSON (cookie+CSRF or bearer)
   v
nagoya-lazer-gateway (media.rs, news_admin.rs, rooms.rs, chat.rs, users.rs)
   | transport translation + auth checks
   v
nagoya-core::MediaService ── MediaRepository ── nagoya-storage (memory / PostgreSQL 0019)
        |                 └─ MediaBlobStore ─── FileMediaBlobStore / MemoryMediaBlobStore
        | decoded-image validation, normalize/re-encode (strip metadata), thumbnails,
        | reference lifecycle, orphan cleanup, bounded archive extraction
        v
GET /api/v2/media/{id}/{variant}  (public immutable cache + ETag/304)

nagoya-core::RankHistoryService ── RankingService / ScoreRepository
        └─ RankHistoryRepository ── memory / PostgreSQL 0020
   periodic snapshots (restricted excluded before ranking, retention prune)
        └─ GET /api/v2/users/{user}/rank-history/{mode}

Community surfaces reuse SocialService + MultiplayerService (no parallel
stores): notifications/relations cookie+CSRF support, mute endpoints,
room participant roster, durable `/rooms/{id}/matches`, and moderator news
management on the existing NewsService/NewsRepository.
```

## Key design decisions

- **Presence is ephemeral, accounts are persistent** (project §9):
  `PresenceService` is in-memory with bounded (256) per-session event
  outboxes emitting domain `PresenceEvent`s; gateways translate events to
  packets. Idle sessions are pruned by the gateway.
- **Client differences are explicit**: `ClientKind`, `CredentialKind`
  (ADR-0005), `ModConfiguration` (preserves stable bitmask vs lazer
  acronyms), `RankingCategory` (Vanilla/Relax/Autopilot) instead of
  overloading a single legacy mode byte. Wire conversions
  (`GameMode::compose/decompose`) happen only at gateway boundaries.
- **Client-reported vs server-validated values** are distinct fields on
  `Score`; pp is always server-computed (`PerformanceAttributes` records
  algorithm version + input digest for later recalculation).
- **Bounded resources everywhere**: decode/encode limits in the codec,
  bounded presence outboxes, bounded rate-limiter maps, request body
  limits, session expiry.

## ADR index

| ADR | Decision |
|---|---|
| [0001](adr/0001-modular-monolith-workspace.md) | Modular monolith Cargo workspace |
| [0002](adr/0002-bancho-protocol-codec-crate.md) | Bancho protocol as standalone codec crate |
| [0008](adr/0008-social-layer-semantics.md) | Social layer semantics and delivery model (v0.3.0) |
| [0003](adr/0003-hexagonal-storage-ports.md) | Hexagonal storage ports, memory + PostgreSQL adapters |
| [0004](adr/0004-bancho-http-transport.md) | Bancho HTTP transport for the initial Stable gateway |
| [0005](adr/0005-credential-handling.md) | Compatibility-aware credential handling |
| [0006](adr/0006-evidence-levels.md) | Evidence levels for compatibility claims |
| [0007](adr/0007-score-lifecycle-and-ranking-partitions.md) | Score lifecycle, partitions, verification policy |
| [0009](adr/0009-signalr-transport-driver.md) | SignalR transport as a dedicated driver crate (v0.4.0) |
| [0010](adr/0010-persistent-score-tokens.md) | Persistent score token lifecycle (v0.4.1) |
| [0011](adr/0011-replay-storage.md) | Replay storage and availability honesty (v0.4.1) |
| [0012](adr/0012-macos-stable-laboratory.md) | macOS Stable laboratory runtime and observability tooling (v0.4.2) |
| [0013](adr/0013-legacy-cipher-provider.md) | Isolated legacy Rijndael-256 cipher provider (v0.4.3) |
| [0014](adr/0014-spectator-replay-transport.md) | Lazer spectator replay upload transport and operations hardening (v0.4.3) |
| [0016](adr/0016-multiplayer-semantics.md) | Multiplayer semantics, state machines and evidence model (v0.6.0) |
| [0018](adr/0018-lazer-multiplayer-hub.md) | Lazer realtime multiplayer hub on the shared service (v0.7.0) |
| [0019](adr/0019-backend-only-repository.md) | Backend-only repository scope and removal of standalone client development |
| [0020](adr/0020-web-platform-foundation.md) | First-party web platform: one backend, Nagoya-defined web contracts, static SPA (v0.8.0) |
| [0021](adr/0021-media-subsystem-and-community.md) | Media subsystem, ranking history and community web surfaces (v0.10.0) |
| [0022](adr/0022-browser-realtime-preferences-media-quotas.md) | Browser realtime, user preferences and media quotas (v0.11.0) |
