# Implementation plan — independent Rust multiplayer, playlist and spectator support

Status: research plan only. No production code is changed by this branch.
It maps the contracts in this tree onto Nagoya's existing modular-monolith
architecture (AGENTS.md §4, `docs/architecture.md`, ADR-0001/0002/0009/
0010/0011/0014) without copying upstream implementation code.

## 1. Architectural placement

Follow existing boundaries rather than adding a monolith or placeholder
crates:

| Layer | Location | Responsibility |
|---|---|---|
| Pure wire codec module | `crates/nagoya-lazer-gateway/src/multiplayer/codec/` (or a dedicated pure codec crate only if it acquires reusable responsibilities) | Typed MessagePack encode/decode for hub models, unions, positional arrays, bounded limits, enum/TimeSpan/DateTimeOffset/APIMod forms. No storage/services/axum. Mirrors `nagoya-bancho-protocol` discipline. |
| Hub transport | Existing `nagoya-signalr` crate | Negotiate token store, JSON handshake, VarInt framing, MessagePack protocol, keepalive/timeouts, bounded queues. Extend only transport-generic features (stateful connection ownership hooks, per-connection corpus limits) — no domain logic. |
| Gateway adapters | `crates/nagoya-lazer-gateway/src/signalr/multiplayer.rs`, `spectator.rs` (extend), `metadata.rs` (room watch) | Map SignalR invocations/callbacks/snapshot serialization to domain service commands and event fanout. Own session identity (`user_id`, `connection_id`, `client_session_id`) and signalr group membership. |
| Domain/service core | New `nagoya-multiplayer` crate (planned in `docs/architecture.md`) once implemented; uses `nagoya-domain` pure types + ports | Transport-independent room aggregate, settings/playlist validation, user state machine, queue modes, countdown scheduler abstraction, host migration, event sequencing/outbox, permissions. `nagoya-spectator` similarly (or a module in new `nagoya-multiplayer`/core if spectator domain remains small; prefer a dedicated crate only when it has real responsibilities: live watch state + replay-session state). |
| Persistence ports/adapters | Ports in `nagoya-multiplayer` (`RoomRepository`, `PlaylistRepository`, `RoomEventRepository`, `PlaylistScoreRepository`); adapters in `nagoya-storage` (memory + PostgreSQL), SQL migrations in `migrations/` | Durable rooms/settings/playlist/score links/events; atomic token consumption already via `ScoreTokenRepository` (ADR-0010) extended for room/playlist token metadata. |
| Shared services | Existing `nagoya-core`, `nagoya-auth`, `nagoya-social`, `nagoya-scoring`, `nagoya-beatmaps`, `nagoya-performance`, replay module (`ReplayService`) | Reuse sessions/auth, accounts, presence, chat channel membership, social block/PM checks, beatmap providers, score validation/pp, replay storage. Do not duplicate scoring/pp. |
| REST handlers | Existing `nagoya-lazer-gateway` REST modules | `/api/v2/rooms*` endpoints, playlist score endpoints, JSON transformers matching client expectations; honest 404/empty only until implemented. |

No production code changes in this research task.

## 2. Domain model and invariants

Implement strongly typed domain entities independent of wire types:

- `Room` aggregate: `RoomId`, `RoomState`, `RoomSettings`, `Host`,
  `Users`, `Playlist`, `MatchState`, `ActiveCountdowns`, `BanSet`,
  `TournamentMode`, `EndDate`, version/optimistic concurrency token.
- `RoomSettings`: validated constructor/enum-safe; `PlaylistItemId`
  server-owned; contains complete fields including `AutoStartDuration` and
  `AutoSkip` (persist all fields, fixing upstream persistence gap).
- `RoomUser`: role, state, availability, mods, style, votes, match state.
- `PlaylistItem`: id, owner, beatmap id/checksum, ruleset, required/allowed
  mods normalized uppercase and validated through shared ruleset/mod
  knowledge; order, expired/played, freestyle, star rating.
- Room state machine as an explicit transition table (see
  `room-state-machine.md`), returning typed domain errors mapped to
  `HubException`-equivalent/completion errors at gateway. Do not replicate
  silent race guards accidentally: model both user-request transition and
  server transition paths with explicit names (`request_state`,
  `server_transition_state`).
- Match controllers as strategies per match type:
  `Standard/HeadToHead`, `TeamVersus`, `Matchmaking`, `RankedPlay`; shared
  playlist operations in standard base; matchmaking/ranked overrides
  defined as no-ops/own stages.
- Event/outbox model: every mutation emits ordered domain events
  (`RoomStateChanged`, `UserJoined/Left/Kicked`, `HostChanged`,
  `SettingsChanged`, `UserStateChanged`, `MatchUserStateChanged`,
  `MatchRoomStateChanged`, `MatchEvent`, playlist events, etc.). Order
  within one transaction/command must match the tables in
  `match-lifecycle.md`; store room event log rows for
  `/rooms/{id}/events` in the same transaction. Dispatch to connection
  sinks after commit in event order; bounded outbox per room/user.

## 3. Codec and wire compatibility

1. Implement typed structs/enums for every schema in
   `messagepack-schema.md` under gateway codec, with manual bounded
   encode/decode over `nagoya-signalr::msgpack::Value` (existing codec
   lacks extension acceptance needed for DateTimeOffset; extend safely
   with strict extension type whitelist/timestamp parsing).
2. Union resolver semantics:
   - encode/decode union wrapper `[key, payload]` everywhere, including
     derived runtime values and nested unions;
   - reject unknown union keys or preserve unknown? **Recommendation:**
     reject unknown keys for security/model integrity, except document
     that upstream `SignalRUnionWorkaroundResolver` would deserialize
     subtype if mapped; new types require explicit schema additions.
   - enum decoding: validate defined values; reject out-of-range with
     typed error (server currently calls `ThrowIfInvalid` selectively;
     don't accept invalid enums as valid state).
3. Encoding specifics:
   - `TimeSpan` read/write Int64 ticks with overflow/bounds checks;
     validate reasonable countdown ranges (e.g. >=0, max days) at domain
     layer; reject negative/overflow where upstream would throw.
   - `DateTimeOffset` encode `[Ext(-1, timestamp bytes), short
     offsetMinutes]`; accept only timestamp extension type -1 length 4/8/
     12 per MessagePack spec and an integer offset in [-2047,2047] /
     normalized; reject arbitrary extensions.
   - `Guid` parse 36-char hyphenated; validate version/variant not needed
     but enforce length/charset.
   - `APIMod.Settings`: implement decoder tolerant of nil, empty array,
     map, and upstream pair sequence (bounded), encoder emit **empty
     array** for empty settings and for non-empty settings only after a
     captured upstream fixture resolves the pair-sequence bug
     (`open-questions.md`). Until confirmed, fail closed for non-empty
     settings on strict parity path or preserve opaque bounded bytes.
     Existing spectator decoder should be updated to accept the array form
     when mod selection is enabled (separate future change).
4. Limits: 32 KiB default inbound message (matching ASP.NET Core
   `MaximumReceiveMessageSize` default), configurable; depth/container/
   string bounds; frame accumulation limits for spectator (already in
   gateway: 4 sessions, 1024 frames/bundle, 300k frames/session, pauses,
   coordinate/time validation — reuse/centralize constants); room sizes
   ≤16, playlist ≤50/3 and max 50 host items, name ≤100, rate limits per
   connection/user/room on mutations and frame uploads; drop-oldest
   bounded outbox with metrics and explicit close on sustained overload
   if chosen.
5. Fixtures: adopt `fixtures/*.json` as golden codec tests (generated by
   `derive_fixtures.py`), add malformed/property tests independently
   derived (not captured from encoder).

## 4. Persistence design

Add PostgreSQL schema (and in-memory parity) via new migration(s) with
explicit foreign keys/indexes; do not copy upstream PHP code, design from
behavior requirements:

- `multiplayer_rooms`: id, host_user_id (nullable for matchmaking), name,
  password hash/secret? See security §8; settings fields (match_type,
  queue_mode, auto_start_duration, auto_skip, max_participants,
  max_attempts), channel_id, status, ends_at, tournament_mode,
  created_at/updated_at, current_playlist_item_id, category,
  participant_count (+ maybe region/version if single-writer).
- `multiplayer_room_participants` (optional normalized roster) or use
  room high table `in_room`; for crash recovery/Nagoya correctness store
  room users and their persistent properties? User states are ephemeral;
  persist roster membership/host/roles; reconstruct transient state as
  empty/Idle on server restart with explicit behavior documented. Host
  must be restored from DB (do not reproduce upstream null-host bug).
- `multiplayer_playlist_items`: id, room_id, owner_id, beatmap_id,
  beatmap_checksum, ruleset_id, required_mods JSON, allowed_mods JSON,
  freestyle, expired, playlist_order, played_at, max_attempts (playlist
  room).
- `multiplayer_score_links`: score_id PK/FK, playlist_item_id, user_id,
  room_id; unique token association through existing score tokens table
  extended with `room_id`, `playlist_item_id` (nullable for solo).
- `multiplayer_scores_high`: playlist_item_id, user_id, score_id,
  total_score, accuracy, attempts, passed, updated_at; PK
  (playlist_item_id,user_id); rank query indexes.
- `multiplayer_rooms_high`: room_id, user_id, total_score, accuracy,
  attempts, completed, last_score_id, in_room; PK(room_id,user_id).
- `multiplayer_realtime_room_events`: id, room_id, event_type,
  playlist_item_id, user_id, event_detail JSON, created_at; index
  (room_id,id).
- `multiplayer_ban_list` optional persistent? Upstream bans are
  in-memory; Nagoya can persist room-scoped bans to survive restart/referee
  bans while matching join rejection; document divergence if changed.
- `score_tokens` extension for room token foreign keys; preserve
  idempotent consumption via existing ScoreTokenRepository.

Transactions: room creation + channel binding + playlist insert atomic;
score token increment attempts + token row atomic; score submit token
lock/CAS + score row + score link + aggregates atomic; playlist edits
transactional with ordering updates; room event log same transaction as
state change; side-effect chat/LIO replaced by internal channel service
within same process or after-commit idempotent command.

Concurrency: per-room/per-user locks at command boundary (single-writer
actor or async mutex map bounded), never hold DB transaction across
network/event dispatch; optimistic version for room mutations; one
logical hub connection per user enforced in connection registry.

## 5. Service and gateway implementation steps

### Phase 0 — codec, limits, fixtures (gateway)
- Typed MessagePack models/unions; negotiation/auth/headers already exist;
  add unit fixture tests, malformed/property tests, framing fragmentation
  tests, extension/TimeSpan/Guid/APIMod tests.
- Add stateful connection registry matching upstream semantics (client
  session id, jti fallback, per-hub connection ids, `DisconnectRequested`
  + cleanup) across metadata/spectator/multiplayer, preserving existing
  metadata behavior.
- Add integrate hub routes `/signalr/multiplayer` (initially honest
  explicit errors or feature-gated until service ready), keep `/referee`
  honest 404 unless implemented.

### Phase 1 — playlist rooms and REST surface
- Domain `Room`/`PlaylistItem`/`RoomSettings` + validation using shared
  beatmap metadata/mod knowledge and `nagoya-scoring` rules. Note mod
  definitions are client/ruleset domain: implement server-side mod
  validity checks for supported legacy rulesets based on documented
  acronym/compatibility data derived from public client source; do not
  copy proprietary assets; keep ruleset-specific knowledge in
  `nagoya-domain`/multiplayer validation module.
- REST `/api/v2/rooms` GET filters/discovery (replace honest empty),
  POST creation, show, DELETE owner/grace, join/part with chat channel via
  `nagoya-social`, leaderboard, events, playlist scores index/show/user,
  score token POST, score submit PUT; reuse `ScoreService` for stored
  score validation/pp/replay availability. Score token lifecycle uses
  existing persistent ScoreTokenRepository with room/playlist metadata
  and idempotent PUT.
- Room aggregates/high scores computation; `MultiplayerRoomScoreSetEvent`
  metadata path later.
- Persist all room/playlist settings.

### Phase 2 — realtime multiplayer hub standard match
- `MultiplayerService` commands: create/join/leave/invite/transfer/kick,
  settings, state transitions, standard/head-to-head/team-versus
  controllers, snapshot builder with countdown remaining recomputation,
  slots/teams/lock/roll, playlist add/edit/remove/order/advance, vote
  skip intro, countdown scheduler (tokio timers with cancel/abort and
  room-lifecycle generation guard to avoid callbacks after disband).
- Hub adapter implements all `IMultiplayerServer` methods with exact
  permission/state/error semantics and ordered event dispatch; snapshot
  replies; callbacks.
- Realtime room lifecycle: EndDate clear on join, last-leave disband,
  tournament 30 min grace + expiry sweep task bounded; background room
  cleanup.
- Host migration deterministic; fix upstream null-host restore explicitly
  documented as compatibility divergence.

### Phase 3 — score pipeline, results, replay upload integration
- Room score token creation/submit already in Phase 1; integrate with
  multiplayer match completion/results:
  - server processing completes score synchronously or via bounded
    internal worker (no Redis dependency) with durable job state; emit
    `UserScoreProcessed` to spectator connection and
    `MultiplayerRoomScoreSet` to metadata watchers at defined boundaries.
  - replay upload `/spectator` V2 session: session ownership, multiple
    token max 2 semantics/bounds, score buffer expiry, uploader retry
    until score exists (existing Nagoya bounded implementation can be
    extended to full `SpectatorHub`). Attach `.osr`; update `has_replay`.
  - results ordering: `ResultsReady` after all users leave Playing;
    playlist completion advance before/after exact event order documented
    in match-lifecycle; ensure no deadlocks between score submit/replay
    end/results.
- Spectator live watch:
  - implement `StartWatchingUser`/`EndWatchingUser`, permission checks,
    earlier state replay, group fanout of `UserBeganPlaying`/
    `UserFinishedPlaying`/`UserSentFrames`/`UserStartedWatching`/
    `UserEndedWatching`; bounded per-watcher queues with drop metrics;
    connection cleanup ends sessions and watcher notifications.
  - tokenless sessions, state field validation; watchers see frames
    without replay buffering; replay path unchanged.
- Metadata room watch `BeginWatchingMultiplayerRoom`/`EndWatching` and
  `MultiplayerRoomScoreSet` computation (currently returns honest empty
  array? existing code returns empty stats array; replace with real data
  when rooms exist).

### Phase 4 — matchmaking and ranked play (optional/advanced)
- Matchmaking queues/lobbies, pool selection, duel requests, room
  generation via internal room creation (no LIO dependency), stage
  controller and timers; ranked play deck/cards/stages/damage/rating
  integration. This phase is separable and should not block core
  realtime/playlist compatibility; ship only with honest feature flags
  and pool configuration.
- RefereeHub JSON surface if tournament mode desired; otherwise keep
  honest 404 for `/referee`.

### Phase 5 — hardening/operations
- Rate limits for room creation/join/playlist edits/score submission/
  frame uploads; max resource quotas per user/room/connection; bounded
  outboxes; graceful shutdown: send `ServerShuttingDown`, start room
  shutdown countdowns, stop accepting new rooms/spectator sessions,
  drain; if multi-instance not supported, document single-instance/
  sticky routing (upstream uses per-process EntityStore too).
- Observability metrics/logs with privacy redaction; no tokens/passwords/
  private data in logs; room passwords stored as secret hash for
  verification and not returned in REST (hub settings still requires
  sending password to room members; compare exact string semantics but
  avoid plaintext at rest where possible — note wire behavior needs
  original password for `Invited`/hub settings; decide storage encryption/
  hash vs compatibility and document).
- Rollout: keep unimplemented hubs/endpoints honest 404/empty; enable by
  config flags; maintain compatibility matrix evidence levels.

## 6. Security and fairness requirements (AGENTS.md §8)

- All auth/authorization at service boundary; JWT session validation
  shared with existing auth (Nagoya uses opaque sessions not osu-web JWT;
  gateway maps bearer session token to `UserId`; enforce token kind and
  revocation; do not accept forged claim headers).
- Restricted users rejected from multiplayer/spectate/score paths as
  specified; block/PM checks for invites and spectate; room passwords
  compared constant-time; room names via existing chat filter; event/
  error messages not leaking secrets.
- Enforce server-authoritative fields: host, playlist owner/order,
  `PlaylistItemId`, beatmap checksum/rating, score user/beatmap/ruleset/
  timestamps, pp/accuracy validation through shared scoring. Reject
  client attempts to set `Expired`/`PlayedAt` or forge IDs.
- Bound all resource growth: room max participants 16, playlist limits,
  event log pagination, spectator frames/sessions/per-connection queues,
  score buffers, countdowns/timers cancelled on room end, rate limits.
- Never silently disable validation/encryption/cert checks; no fake
  results/replays/pp; honest 404/explicit error for out-of-scope features.

## 7. Compatibility decisions to record before coding

1. Persist all room settings (including auto start/auto skip) even though
   upstream SQL omitted two fields; record divergence in compatibility
   matrix.
2. Restore host and roster on server restart/reconnect (upstream gap);
   define behavior for match-specific transient states (reset to Open with
   standard slots/teams rebuilt; active match lost or aborted with
   result? Choose and document).
3. Tighten permissions where upstream relies on client UI (lock/roll/
   style/mod any-user); decide whether wire-compatible Lazer requires
   accepting these; safest compatibility is follow upstream unless
   security requirement says enforce host/referee; document both.
4. Reject client mutation of server-owned playlist fields; reject invalid
   enum/negative durations; no upstream quirks copied blindly.
5. Non-empty `APIMod.Settings` representation must be resolved via
   capture before claiming compatibility for mods with settings.
6. Error string format for .NET client `GetHubExceptionMessage` colon
   parsing must be validated with a real client; choose wrapper string
   that yields correct UI messages.

## 8. Non-goals for first implementation

- Stable/Bancho multiplayer (out of scope; Stable multiplayer is a
  separate legacy system not in pinned primary references).
- Full tournament referee JSON API/third-party tooling.
- Rewriting scoring/pp/replay storage; reuse existing `nagoya-scoring`,
  `nagoya-performance`, `ReplayService`.
- External Redis/osu-web/LIO dependency; Nagoya persists natively.
- Spectator live streaming of non-legacy rulesets beyond client-supported
  legacy replay path unless separately researched.
