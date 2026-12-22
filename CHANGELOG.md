# Changelog

All notable changes to Nagoya are documented here. Versions follow the
roadmap milestones; compatibility claims carry evidence levels per
ADR-0006 (see [docs/compatibility.md](docs/compatibility.md)).

## [Unreleased] — `feat/client-playable-foundation`

Original playable nagoya! client foundation built on merged Phase II
skinning/interaction research. Evidence and limitations:
`docs/verification/client-playable-foundation.md`.

### Added

- **Skin engine completion** (`nagoya-client-skin`): full public catalog
  registry (398 rows with metadata/version gates), typed config fixes and
  documented defaults, full `[Mania]` key set with transforms/path cleaning,
  explicit compatibility profiles, ordered combo colours, bounded
  content-keyed decode/plan caches with hit/miss instrumentation, improved
  bounded PNG/JPEG decode (interlaced/palette+tRNS/16-bit), sample parity
  options, original geometric default skin, and `nagoya-client-beatmap`
  beatmap-local `[Colours]`/resource `SkinProvider`.
- **GPU render backend** (`nagoya-client-render`): wgpu 30 surface/offscreen
  renderer, batched quads, alpha/additive pipelines, clips/transforms,
  original Nagoya stroke font, bounded GPU texture cache, frame/upload
  telemetry, readback smoke tests; `RecordingRenderer` preserved.
- **Shared motion & interaction** (`nagoya-client-motion`,
  `nagoya-client-input::interaction`): curves, interruptible screen/overlay/
  judgement/combo/cursor/skin-switch machines, focus freeze/resume,
  reduced-motion/flash accessibility, atomic versioned config persistence,
  interaction feedback router (modals/repeat/deferral/loading/error) and
  input queue instrumentation.
- **Audio backend** (`nagoya-client-audio`): cpal output stream, bounded
  deterministic mixer, explicit sample-frame clock with latency
  compensation, bounded WAV decoder, skin-supplied sample playback and
  graceful device failure.
- **Playable client** (`nagoya-client`): interactive original winit + wgpu
  app with main menu, local song library/search/import, skin selector and
  preview, settings, original diagnostic map with synthesized WAV audio,
  gameplay HUD/pause/results, replay verification, and `capture`/`import`
  CLI commands.

### Verification

- `cargo fmt --check`, `cargo clippy --workspace --all-targets --all-features
  -- -D warnings`, `cargo test --workspace --all-features` (1,003 tests, 0
  failed), `cargo build --workspace --release`.
- Host-specific benchmarks and actual local GUI runtime observation recorded
  in `docs/verification/client-playable-foundation.md`.

### Known limitations

- Gameplay compiles circles only (no sliders/spinners/taiko/catch/mania);
  WAV audio only (MP3/OGG not decoded); GPU backend runtime-verified on
  macOS Metal only; no hardware latency/input-to-photon claims; actual
  osu!stable/lazer compatibility verification not repeated in this milestone.

## [Unreleased] — `feat/v0.7.0` — "Multiplayer Maturity & Compatibility"

v0.7.0 matures the v0.6.0 multiplayer foundation: 16 audited stable
multiplayer defects fixed, the researched lazer SignalR `/multiplayer`
hub implemented on the shared `MultiplayerService`, the room REST
surface completed, and 7 notification defects fixed. New and changed
behavior is integration-tested (synthetic clients over real
HTTP + WebSocket + live PostgreSQL; codec byte-exact against the
independent research fixtures), and the lazer login, hub connect,
lounge listing and room creation flows are **actual-client verified**
(2026-12-21 lab run, which also found and fixed one real defect —
see Fixed); stable actual-client and full match-journey verification
remain NOT TESTED/BLOCKED (see
`docs/verification/actual-client-report.md`, v0.7.0 section).
Semantics and deviations: `docs/protocol/multiplayer.md` §4, ADR-0016
amendments and ADR-0018.

### Added

- **Realtime room event log** (v0.7.0 follow-up):
  `GET /api/v2/rooms/{room}/events` per osu-web `RoomsController@events`
  / `RealtimeRoomEventTransformer` and osu-server-spectator
  `MultiplayerEventDispatcher`: typed events (`room_created`,
  `room_disbanded`, `player_joined`, `player_left`, `player_kicked`,
  `host_changed`, `game_started` with `room_type`/`slots`/`teams`
  detail, `game_aborted`, `game_completed`), durable memory +
  PostgreSQL repository (migration 0016), ascending event ordering,
  `limit` clamp 1..101, `after` precedence over `before`, private-room
  visibility matching room details and 422 for playlist rooms.
  Response includes referenced `beatmaps`/`beatmapsets`, `playlist_items`
  with `details` and `scores`, base `room`, and referenced `users`.
  2 HTTP integration scenarios + real PostgreSQL persistence test.
  Closed ephemeral rooms retain durable event rows but answer 404 via
  REST (documented deviation).
- **Verified notification generation and live push** (v0.7.0
  follow-up): PM messages generate `channel_message` notifications and
  public-channel `@username` mentions generate `channel_mention`
  notifications per osu-web `Message::dispatchNotification` /
  `ChannelMessage` / `ChannelMention` (fields, truncation, command,
  self/unknown/block/private filters), recipient-scoped idempotency
  per message, best-effort after-commit semantics and reconciliation on
  idempotent sends. `notify_user` now enqueues `SocialEvent::Notification`;
  the notifications WebSocket delivers `{event: "new", data}` as
  `NewPrivateNotificationEvent` regardless of `chat.start` with
  per-session dedup, while the REST bundle remains the reconnect
  catch-up path. Unverified `room_invite`/`report_resolved` persistent
  rows are deliberately not invented.
- **Room playlist scoring and leaderboard** (v0.7.0 follow-up):
  `POST/PUT/GET /api/v2/rooms/{room}/playlist/{item}/scores…`
  (token creation, idempotent submission, high-score listing,
  score detail with `scores_around`, user best) and
  `GET /api/v2/rooms/{room}/leaderboard` (`UserScoreAggregate`),
  backed by shared service validation in `nagoya-multiplayer` and
  migration 0015 (memory + PostgreSQL adapters). Attempt limits are
  enforced atomically, required/allowed mods are validated before
  score storage, freestyle set membership is resolved through the
  beatmap provider, playlist rooms ignore failed high scores and
  realtime rooms accept them, and high scores replace only on strictly
  higher `total_score`. 3 HTTP integration scenarios.

- **Batch beatmap lookup** (v0.7.0 follow-up):
  `GET /api/v2/beatmaps?ids[]=…` (trailing slash included) per
  `GetBeatmapsRequest`/`GetBeatmapsResponse` and osu-web
  `BeatmapsController@index`: up to 50 IDs, response
  `{"beatmaps": [...]}` ordered by beatmap ID with nested
  `beatmapset` metadata; unknown/malformed IDs omitted; provider
  outage answers 503. Addresses the actual-client 404 that degraded
  multiplayer room beatmap metadata.

- **Lazer SignalR `/multiplayer` hub** (P0): negotiate + WebSocket +
  MessagePack on the shared protocol-independent `MultiplayerService`
  (no separate lazer domain model). Methods: CreateRoom, JoinRoom(+
  WithPassword), LeaveRoom, InvitePlayer, TransferHost, KickUser,
  ChangeSettings, ChangeState, ChangeBeatmapAvailability,
  ChangeUserMods, SendMatchRequest (slot/team/lock/roll/countdown),
  StartMatch, AbortMatch, AbortGameplay, Add/Edit/RemovePlaylistItem;
  full snapshot completions; researched client callbacks via a
  per-connection router forwarder; reconnect via the shared grace
  policy with idempotent rejoin snapshots; explicit honest errors for
  unsupported methods (matchmaking, ranked play, referee, style,
  skip-intro, spectating). Typed bounded MessagePack codec validated
  byte-exactly against the independent research fixtures.
- **Domain/service extensions** (shared by both gateways): playlist
  items with validation, room kinds (realtime/playlists), queue
  modes, countdown ids, player-requested countdowns, room-wide slot
  locking, bounded rolls, invite details, router notify hooks for
  push-based gateways.
- **Room REST completion** (P0): `POST /api/v2/rooms` (playlist and
  realtime creation with validation), `PUT/DELETE
  /api/v2/rooms/{room}/users/{user}` (join/part, self only),
  `DELETE /api/v2/rooms/{room}` (owner close; realtime rooms
  rejected per the researched contract); discovery/details made
  public with optional viewer and researched `mode`/`status`/
  `category`/`type_group`/`limit` filters; playlist include in room
  JSON.
- **Operations**: dedicated 1 s multiplayer countdown tick
  (`NAGOYA_MULTIPLAYER_TICK_SECS`) with hub per-countdown timers as
  the primary driver.

### Fixed

- **Stable multiplayer (16 audited defects)**: score-frame burst
  misassociation (each event now relays the frame that produced
  it); host-transfer notification ordering (S50 before S26);
  idle-prune now starts the reconnect grace; `started_at` records
  the actual play start; loading barrier released once per round and
  re-evaluated on departure; final mid-play departure persists its
  result; bounded rate-limiter maps (LRU eviction, both multiplayer
  and social); constant-time room password comparison; full password
  validation on change; private-room invites carry the password;
  `player_no_map` phase guards (validate before mutate); reconnect
  grace deadline enforced; empty-room TTL cleanup reachable; idle
  no-map wire status byte 16; defensive slot-array bounds; forfeits
  only during actual play.
- **Notifications (7 audited defects)**: see the section below
  (malformed mark-read no longer marks everything read, honest
  error responses, honest `has_more`, restricted-user policy,
  details validation, idempotent creation with migration 0014,
  retention prune port).
- **Lazer room creation crashed the actual client** (found during
  the 2026-12-21 actual-client lab run): creation-time playlist
  items were pushed as `PlaylistItemAdded` events while the
  `CreateRoom` invocation was in flight, and upstream clients apply
  such queued pushes on top of the response snapshot — duplicating
  the items and crashing on `CurrentPlaylistItem`'s `Single(...)`.
  Fixed with atomic `create_room_with_playlist` (no per-item pushes
  at creation; hub and REST create both use it), regression-tested,
  and re-verified with the actual client (room creates and renders).

- **v0.7.0 follow-up correctness fixes**: PostgreSQL room-score
  attempt limits serialized per (room, user) to close a concurrent
  over-limit race; private-room playlist scores/leaderboard visibility
  aligned with room details; channel-mention parser aligned with
  osu-web first-match semantics; duplicate score-link query removed
  from the room-events response builder; gateway test temporary
  directories made collision-free under parallel test execution.

### Verification (v0.7.0 follow-up, release readiness)

- **Real PostgreSQL verification (PASS)**: disposable
  `postgres:18-alpine` instance; clean migrations 0001–0016 and
  automated upgrade 0014→0016 with legacy data preserved; full
  `cargo test -p nagoya-storage --all-features` green (11
  `multiplayer_postgres` database-backed tests including concurrent
  attempt limits/completions and notification idempotency). Details:
  `docs/verification/v0.7.0-backend-verification.md`.
- **Audit fixes**: PostgreSQL attempt-limit race fixed with a
  transaction advisory lock; private-room score/leaderboard visibility
  aligned with room details; mention parsing matched to upstream
  first-match semantics; duplicate event score-link query removed.
- **Actual-client verification**: NOT TESTED in this follow-up session;
  no production-readiness claim.

### Notification defect fixes (detail, merged from `fix/v07-notifications`)

Audited defect fixes in the persistent notifications feature (v0.6.0,
migration 0013). Every fix carries regression tests at the service
level, in both storage adapters (memory + live PostgreSQL), and over
real HTTP in the lazer gateway; evidence level remains
**integration-tested** (actual-client NOT TESTED).

### Fixed

- Malformed `POST /api/v2/notifications/mark-read` JSON no longer
  falls back to "acknowledge all" (previously it marked **every**
  notification read); it returns 400 with an `{"error": ...}` body
  and acknowledges nothing. The empty-body mark-all contract is
  unchanged.
- `GET /api/v2/notifications` no longer converts storage failures
  into fake success (empty list / zero count); it returns an honest
  404 (unknown or restricted reader) or 500 with an error body.
- `has_more` is computed honestly (page-size + 1 fetch, 50-row page)
  instead of hardcoded `false`.
- Restricted users are treated as nonexistent (ADR-0008) on every
  notification read/ack path and as notification sources at creation.
- `details` is validated to be a JSON object at creation (typed error
  `InvalidNotificationDetails`) instead of malformed stored text being
  silently rendered as `{}`.

### Added

- Optional caller-supplied idempotency key on notification creation:
  recipient-scoped uniqueness in both adapters (migration 0014 partial
  unique index; migration 0013 untouched), retries return the original
  row, and callers passing no key keep the original behavior.
- `prune_notifications` retention port (keep the newest N per user)
  with memory + PostgreSQL adapters. No scheduled job wires it up
  yet — triggering retention remains the operator's responsibility
  (documented on the port).

## [Unreleased] — research/stable-skinning-phase2 — "Skinning & Interaction Phase II"

Research-only branch (no production code changes): REA binary evidence index
(`docs/research/client/binary-evidence-index.md`), normative skin contract
(`skinning.md` §16), Phase II host-specific macOS/Wine probes (F10–F14 in
`docs/verification/client-skin-conformance.md` §7), updated catalog/gap
analysis/screen matrices, original interaction feedback and perceptual
performance specifications, motion system Phase II refinement, prioritized
Phase II roadmap, and ADR-0017 culture preservation/independent design.

## [Unreleased] — `feat/v0.6.0` — "Social & Multiplayer"

Multiplayer foundation (P0), gateway integration (P1) and social
improvements (P2). All new capabilities are **integration-tested**
(synthetic clients over real HTTP + live PostgreSQL); actual-client
verification of multiplayer flows is **NOT TESTED** in this
environment (checklist in `docs/verification/actual-client-report.md`).
Semantics: ADR-0016; contracts + state machines:
`docs/protocol/multiplayer.md`.

### Added

- **`nagoya-multiplayer` crate** — shared, protocol-independent
  multiplayer service: room creation/deletion, discovery with
  filtering, public/private (password) rooms, join/leave/kick, host
  ownership + deterministic migration, 16 slots with lock/move,
  ready states, beatmap selection, ruleset/match settings,
  freemod/required mods, teams, match countdown, match lifecycle,
  validated live score collection with idempotent duplicates,
  transactional match results (pending-retry on storage failure),
  forfeit tracking, disconnect/reconnect grace, periodic cleanup,
  room chat with retention, invites, rate limits, capacity bounds,
  authorization on every operation. Authoritative room state is
  ephemeral; results and chat are durable (migration 0012).
- **Stable Bancho multiplayer** — match structure + scoreframe codec
  (community-verified layouts, golden-byte tests) and gateway
  translation of the lobby/match packet set: lobby listings, create/
  join/part, slots/ready/lock, settings/password, start, raw-forwarded
  score frames, complete/failed/skip, host transfer/migration,
  invites (`osump://` embed), `#multiplayer` match chat. 4 wire-level
  HTTP tests. Tournament/spectator packets remain unsupported.
- **Lazer rooms REST** — `GET /api/v2/rooms` (discovery, `mode`/
  `status` filters, fail-closed) and `GET /api/v2/rooms/{id}`
  (details; private rooms hidden), backed by the shared service; JSON
  per the pinned client contract with documented deviations (empty
  playlist, omitted `channel_id`, open-ended rooms). 6 HTTP tests.
  The SignalR `/multiplayer` hub remains an honest 404.
- **Persistent notifications** — per-recipient rows (migration 0013;
  documented deviation from osu-web's split tables, API shape
  unchanged), unread counts, recipient-scoped idempotent
  acknowledgment; `GET /api/v2/notifications` bundle (real data,
  no-store) and `POST /api/v2/notifications/mark-read` (204).
- **Server wiring** — one shared `MultiplayerService` for both
  gateways; maintenance task ticks match countdowns and runs room
  cleanup (grace expiry, max age, pending result retries);
  `NAGOYA_MULTIPLAYER_MAX_ROOMS` / `NAGOYA_MULTIPLAYER_COUNTDOWN_SECS`.

### Changed

- `GET /api/v2/rooms` is no longer a hardcoded empty list — it is
  backed by the multiplayer service (empty when no rooms exist).
- `GET /api/v2/notifications` serves persistent notifications instead
  of an always-empty bundle.

## [Unreleased] — `feat/v0.5.0-in-app` — "Lazer In-App Experience"

Substantial expansion of the server-side functionality available within
the actual osu!lazer client. All new capabilities are
**integration-tested** (synthetic client over live HTTP + live
PostgreSQL) and the in-app journeys were **verified with the actual
osu!lazer client on `verify/v0.5.0` (2026-12-21)** — dashboard/profiles,
search, score listings, rankings, score details/replay, favourites and
provider-chain checks — with honest gaps for pin/unpin UI and
`include_fails` actual rendering (see
`docs/verification/v0.5.0-in-app.md`). Full capability matrix:
`docs/research/lazer/in-app-audit.md`.

### Added

- **User profiles** — `GET /api/v2/users/{user}/{mode?}` (id,
  `key=username`, `@username`; public; restricted → 404) with real
  stored `statistics` + `statistics_rulesets` + `scores_pinned_count`.
  Fields Nagoya does not store are omitted, never fabricated.
- **User search** — `GET /api/v2/search?mode=user&query=…` with
  deterministic exact/prefix/substring ordering, restricted accounts
  excluded, bounded pagination; unsupported modes answer honest empty
  results.
- **Per-user score listings** — `GET /api/v2/users/{user}/scores/{type}`
  for `best` (one competitive score per beatmap), `recent` (newest
  first, `include_fails`), `firsts` (currently leaderboard position 1)
  and `pinned`, with offset+limit pagination over the real
  (ruleset, Vanilla, Lazer) bucket.
- **Global rankings** — `GET /api/v2/rankings/{mode}/{type}` for
  `performance` (weighted pp) and `score` (ranked score) with page +
  cursor pagination and deterministic ordering; `country` type and
  country/variant/friend filters fail closed (404/400) — Nagoya stores
  no country data.
- **Score details** — `GET /api/v2/scores/{id}` (bearer) with user /
  beatmap / beatmapset includes and the score's real `rank_global`
  leaderboard position.
- **Score pins** — `PUT/DELETE /api/v2/score-pins/{id}` (owner-enforced:
  204 idempotent success, 422 unknown score, 403 foreign score);
  `current_user_attributes.pin` honored in all score JSON; migration
  0011 `score_pins`.
- **Beatmapset favourites** — `POST /api/v2/beatmapsets/{id}/favourites`
  (`action=favourite|unfavourite`, set existence validated against the
  provider), `GET /api/v2/me/beatmapset-favourites`, the `s=favourites`
  search filter (fails closed without a viewer) and real
  `has_favourited`/`favourite_count` in set JSON; migration 0011
  `beatmapset_favourites`; new `nagoya-core::FavouriteService` +
  `FavouriteRepository` port (memory + PostgreSQL adapters).
- **Multiplayer room discovery** — `GET /api/v2/rooms` answers an
  honest empty list (no multiplayer implementation; the SignalR
  multiplayer hub remains an honest 404).
- **Beatmap provider chain** — `nagoya_beatmaps::ProviderChain`:
  priority-ordered interchangeable providers across all three ports,
  first-Ok-wins with Unknown fall-through, Unavailable (incl.
  per-attempt timeout) winning over Unknown, bounded downloads and
  capability discovery; wired via `NAGOYA_BEATMAP_PROVIDERS`
  (`local|official|mock`, priority order) with
  `NAGOYA_BEATMAP_PROVIDER_TIMEOUT_SECS` and
  `NAGOYA_BEATMAP_MAX_ARCHIVE_BYTES`; unset preserves the legacy
  single-provider mode. The local provider now re-verifies every
  difficulty MD5 at download time (never serves content failing the
  client's own checksum verification).
- **Storage ports** — `UserRepository::search_users`,
  `ScoreRepository::user_scores` / `set_score_pinned` / `score_pinned`
  / `score_position` / `global_ranking_sorted`, new `FavouriteRepository`
  port; `MockSetProvider` for deterministic tests.


### Fixed during v0.5.0 actual-client verification (`verify/v0.5.0`)

- **Profile request trailing slash** (`443cabe`): the actual client
  requests `GET /api/v2/users/{id}/?key=id` when no ruleset is selected;
  axum returned 404. Added the trailing-slash route and integration
  coverage.
- **Profile sections not rendered** (`443cabe`): emit `profile_order`
  for the implemented sections (`top_ranks`, `historical`); eliminates
  the stuck profile spinner and avoids unimplemented section panels
  (and the client `Kudosu` null dereference seen with a full default
  order).
- **Profile score counts** (`443cabe`): emit real ruleset-scoped
  `scores_best_count`, `scores_first_count`, `scores_recent_count`,
  `scores_pinned_count` from the listing queries.
- **Laboratory tooling** (`a6a2b9b`, `97f3eef`, `a81aa53`): macOS
  gui_probe modifier-key chords, timestamped/delta mouse events for
  SDL clients and cursor warp sync; no client modifications.

### Testing

- 8 HTTP integration scenarios (`nagoya-lazer-gateway/tests/in_app.rs`),
  7 storage tests incl. live PostgreSQL
  (`nagoya-storage/tests/in_app_listings.rs`), 6 provider-chain unit
  tests; all existing suites preserved.

## [Unreleased] — `feat/client-foundation` — "nagoya! Client Foundation"

First implementation milestone of the **nagoya! client** (research
blueprint: `docs/research/client/`; crate boundaries: ADR-0015). Priority
was a correct, independently testable engine over UI: ten new crates
under `crates/nagoya-client-*` plus the `nagoya-client` executable.

### Added

- **`nagoya-client-platform`** — monotonic clock abstraction
  (`StdMonotonicClock`, `ManualClock`) and pure integer
  monotonic↔beatmap `ClockMap` (`LinearClockMap`: ppm rate, beatmap-domain
  offset, round-half-away integer arithmetic).
- **`nagoya-client-input`** — timestamped `InputEvent` with
  source/receipt provenance, clock-source identity, uncertainty and
  session generation; fixed-point 1/256-px `LogicalPosition` in the
  public 512×384 playfield space; bounded `InputQueue` whose overflow is
  never silent.
- **`nagoya-client-resources`** — SHA-256 content hashing with a
  deterministic little-endian `HashEncoder`; byte-bounded LRU cache; a
  bounded ZIP reader enforcing traversal/absolute-path/symlink/
  duplicate/case-collision/ratio/byte limits *during parsing* plus a
  deterministic fixture writer (cross-validated against the `zip` crate).
- **`nagoya-client-audio`** — piecewise monotonic↔beatmap clock
  correlation (new segment on seek/pause/rate change, never smoothing
  across discontinuities) and a bounded deterministic hitsound
  sample-frame scheduler (canonical due ordering, lateness telemetry,
  bounded voices, generation stop). No audio device backend yet.
- **`nagoya-client-beatmap`** — bounded `.osu` parser (all four hit
  object kinds) with EXACT decimal-ms→ns parsing (integer string
  arithmetic, no float round-trip), MD5 identity interop, bounded `.osz`
  extraction reusing the audited ZIP reader.
- **`nagoya-client-gameplay`** — deterministic, renderer-independent
  simulation: `Native` (unquantized `80−6·OD`/`140−8·OD`/`200−10·OD` ms
  windows, `|error| ≤ window`) and `LazerReference` (`Floor(x)−0.5` ms,
  [OBSERVED-REF] comparison profile) judgement profiles; event-time
  input through a `ClockMap`; canonical candidate ordering; auto-miss
  after the MEH window; native score/combo/accuracy/health; pause/
  resume/focus/retry/quit/fail/pass/invalid outcomes; canonical event
  log + SHA-256 hash. Partition invariance proven across six render
  schedules in tests. Circles only; sliders/spinners/mods deferred.
- **`nagoya-client-skin`** — legacy skin engine: bounded `skin.ini`
  parser with version semantics (absent→latest, no-Version→1.0,
  latest→2.7, future→compat warning), typed values, mania keycount
  sections; atomic `.osk`/directory import with security limits;
  immutable content-hashed packages; logical asset registry; SD/HD
  (`@2x`), animation (contiguous, no cross-provider mixing), banked
  sample and color resolution through explicit provider chains with
  full lookup traces; original synthesized default skin (formula PNGs +
  §13.2 PCM WAVs, PROVENANCE entry) covering all 97 required registry
  elements; generation-based skin switching; in-code F00–F11
  conformance fixtures with independently derived expected traces
  (143 tests).
- **`nagoya-client-replay`** — native NGRP v1 event replay format:
  deterministic encode/decode with strict bounds, playback through the
  same `Session` input path (never forcing results), and `verify()`
  canonical-hash comparison (31 tests incl. hand-derived golden bytes
  and ±1 ns tamper detection). Legacy `.osr` deferred.
- **`nagoya-client-render`** — renderer abstraction (`Renderer` trait,
  `DrawCommand`), deterministic headless `RecordingRenderer`,
  snapshot→draw-command mapping through the skin resolver (presentation
  only), and a frame pacer (31 tests). wgpu backend deferred.
- **`nagoya-client`** (executable) — headless diagnostic application
  with a checked lifecycle state machine: `selftest` (original
  generated content, scripted play at four render schedules with
  partition-invariance assertion, replay record/verify/tamper
  detection, skin switching with generation isolation, default-skin
  completeness, deterministic render pipeline, timing diagnostics —
  15/15 checks) and `verify-replay` (refuses false verification on
  playable-hash mismatch).

### Evidence status (ADR-0006)

All client behavior is **[PROPOSED] native** or public-format parsing:
fixture-tested at ADR-0006 level 4 (unit) / skin S1 (fixture-tested per
`skin-compatibility.md`). **No stable-compatibility claims**; OPEN items
remain tracked in `skin-compatibility.md` §3 and `gameplay-engine.md`
§15. Actual-client verification of the client is **NOT TESTED** (no
GUI/audio host in the development environment); proposed V-metric
targets in `gameplay-verification.md` remain targets, not measurements.

### Deferred (explicit gaps, not silent omissions)

Interactive desktop shell (windowing, wgpu renderer backend, OS input
backends, real audio device output), slider/spinner compilation, mod
compilation pipeline, legacy `.osr` codec, full skin catalog audit,
menus/UI styles — roadmap phases 1–2 and 4 (partial)–9 remain future
work.

### Research branch `research/stable-skinning` (2026-12-20)

Dedicated legacy-skin compatibility research cycle on top of this
foundation (deliverables in `docs/research/client/`, toolkit
`tools/client-lab/scripts/skin-lab.py`): authoritative resource catalog
(`skin-resource-catalog.md`: 47/32/18/33 ruleset elements, 161 Interface
elements, 107 sounds, 104 skin.ini keys), reference-confirmed semantics
(`skinning.md` §15, from pinned ppy/osu @ `88a1332` and wiki @
`f7a76278`), reproducible test procedures (`skin-behavioral-tests.md`,
BT-C00…C17 / BT-D01…D15), implementation gap analysis
(`skin-implementation-gap-analysis.md`: 16 parsing, 20 registry/
resolution, 7 render/integration gaps incl. `HitCircleOverlap` default
0 vs documented −2, missing ~55 `[Mania]` keys, absent cursor family,
no version gates, registry name-mapping defects), full-client screen
coverage and support matrix, UX behavior research, and an original
motion system proposal. **No implementation changes**; Stable
observation was blocked on the VPS (ADR-0012), and the BT-D procedures
were not run there. The separate macOS reference-client fixture results
are preserved below and in `docs/verification/client-skin-conformance.md`.
Follow-up cycle (2026-12-20): static metadata inspection of the actual
stable assemblies was attempted and partially succeeded
(`stable-assembly-inspection.md`, tool
`tools/client-lab/scripts/inspect-managed-metadata.py`): skin class
hierarchy, exact config field names, and enum numeric values read
directly from the stable binary (INSPECTED-STABLE), convergent with
the lazer reference on mania/style enum values. Behavioral semantics
remain behind string encryption + identifier obfuscation; deobfuscation
was NOT attempted (AGENTS.md §3 prohibition on circumventing
protection mechanisms) — those questions stay with the BT-D black-box
procedures on the macOS lab.

## [0.4.3] — unreleased (`verify/v0.4.3`; feature branch `feat/v0.4.3` merged to `main`) — "Gameplay Completion & Operational Hardening"

### Added

- **Rust-first, not Rust-only policy** (AGENTS.md §5, ADR-0005): non-Rust
  libraries admitted only with a narrow documented interface, license
  compatibility, version pinning, algorithm-specific security assessment,
  reproducible build, integration tests, minimal runtime requirements and
  optional deployment.
- **Isolated legacy cipher provider** (`tools/legacy-crypto-provider/`,
  `nagoya-legacy-crypto`, ADR-0013): pinned Bouncy Castle C# 2.6.2
  NativeAOT helper doing only Rijndael-256-CBC + PKCS#7 decryption over
  length-prefixed stdin/stdout, fixed 32-byte key/IV, ≤64 KiB bounded
  input, 2 s timeout, kill/restart recovery, no network/DB access;
  published Gladman/NIST vector self-test + independent CBC KAT, bounds,
  concurrency and timeout-recovery tests. Optional deployment via
  `NAGOYA_RIJNDAEL_PROVIDER` (unset keeps endpoint 404).
- **Stable score submission** (`POST /web/osu-submit-modular-selector.php`):
  bounded multipart parsing, reference form/decryption contract, actual
  client observed without `token` header (accepted), 18-field payload
  decoding, online StableMd5Hex auth + presence, beatmap identity,
  shared `ScoreService` validation/server accuracy/pp, idempotent
  online-checksum keys, transactional persistence, ranking/PB update,
  `.osr` replay attach via `ReplayService`, bancho.py-compatible charts
  and error responses. Integration-tested; live actual Stable gameplay
  submissions 235/236/239 were accepted (HTTP 200 charts, PostgreSQL
  `server_computed`/`competitive`, replays stored) with actual-client PB/
  leaderboard rendering; provider failure/recovery (503 → 200) verified
  live (see verification report).
- **Lazer spectator replay upload transport** (ADR-0014): SignalR
  `/signalr/spectator` negotiate + WebSocket, positional MessagePack
  decoding for `BeginPlaySessionV2`/`SendFrameDataV2`/`EndPlaySessionV2`,
  timestamp-extension support in `nagoya-signalr`, bounded frame
  accumulation (4 sessions/connection, 1024 frames/bundle, 300k
  frames/session, 1024 pauses), legacy `.osr` + `LegacyReplaySoloScoreInfo`
  JSON + LZMA (`lzma-rs = 0.3.0`), token→score association, atomic
  `ReplayService` attach, `UserScoreProcessed`, download retrieval,
  `has_replay` truthfulness. Live spectating intentionally not implemented
  (`StartWatchingUser` explicit error). Integration-tested end-to-end;
  actual lab Lazer uploaded scores 237/238 (`bytes=13317 frames=1208`,
  `bytes=9928 frames=1112`) and a fresh-home actual client downloaded
  score 238 (`DownloadReplayRequest` 200) and played it in `ReplayPlayer`.
- **Operational hardening**: portable stdlib-only soak script
  `tools/client-lab/scripts/soak_test.py` (concurrent submissions,
  duplicate-token race, replay storage growth/download, reconnect after
  dropped WebSocket, token expiry, RSS/FD/DB connection sampling);
  measured macOS M5 results in the verification report (128 submissions
  in 0.139 s, 16-way duplicate race one score id, 12 replay uploads
  682 B each, +8184 B store growth, token expiry 404, reconnect PASS,
  SIGTERM graceful exit 0).
- **Stable web/social completion** (`4ab8f45`, `1a4b44b`):
  `GET /web/osu-getreplay.php` (authenticated online Stable replay
  download; actual Stable `Watch Replay` fetched score 239, 200 1453 B,
  replay mode), `GET /web/osu-markasread.php` + shared
  `channel_members.last_read_message_id` exposed as Lazer chat
  `last_read_id`/`last_message_id`/`current_user_attributes.last_read_id`
  with sender auto-read; shared presence bridge into the Lazer metadata
  hub with bounded lag resync; `GET /api/v2/users/lookup/` and
  `/api/v2/users/?ids[]=…` for actual Lazer “Currently online” display.
  Actual Stable + Lazer coexistence showed `labstable Online`, bilateral
  presence/chat/read state, and restart recovery.
- **Original skin fixture research** (`ac81099`): deterministic
  `tools/client-lab/scripts/make-skin-fixtures.py` generating 12
  synthesized `.osk` packages (PNG/WAV markers); actual Stable/Lazer
  comparison recorded in `docs/verification/client-skin-conformance.md`
  (F05 audio BLOCKED/NOT TESTED; F06 mania actual gameplay NOT TESTED).
- **macOS lab update**: `lab.py` enables the legacy provider and replay
  store, classifies persisted stable submissions, raises target windows
  on focus and moves skinned cursors off login OCR; `lazer_lab.py` added
  for the lab-built Lazer client.

### Verification / quality gates (v0.4.3)

- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets
  --all-features -- -D warnings`, `cargo test --workspace --all-features`
  (472 tests / 52 suites PASS), `cargo build --workspace --release`
  PASS; PostgreSQL integration tests 76 tests / 9 suites PASS against a
  disposable DB; Python macOS lab unit tests 42 PASS; legacy provider
  `--self-test` ok; new user-lookup/replay/read-state integration tests;
  soak script measurements.

### Known limits (honest)

- Audible audio remains **NOT TESTED** (manual listening/calibrated
  loopback required); stable client-triggered `/web/osu-markasread.php`
  was not observed (integration-tested; Lazer shared auto-read marker
  observed); `lastfm.php`/`osu-rate.php` remain honest 404s.
- Skin F05 hitsound audibility/identity is **BLOCKED/NOT TESTED**; F06
  mania actual-client gameplay is **NOT TESTED**; skin fixture
  `hitcircle@2x` color isolation was occluded by the diagnostic
  approachcircle marker. See `docs/verification/client-skin-conformance.md`.
- Live spectating remains out of scope; `lzma-rs` encoder is literal-only
  (compatible LZMA with modest compression); long-duration multi-hour
  soak and Ubuntu VPS execution remain follow-up runs (script is portable).
- Stable Wine startup can still need bounded retries for the
  `Unsupported operating system` modal acknowledgement or intermittent
  startup access violations; no restriction is disabled or bypassed.

## [0.4.2] — 2026-12-20 — "macOS Stable Laboratory & Interoperability"

### Added

- **Stable web endpoints** (`411538c`, `b832fb6`):
  `GET /web/bancho_connect.php` (empty 200 probe),
  `GET /web/osu-getfriends.php` (authenticated friend IDs),
  `POST /web/osu-getbeatmapinfo.php` (canonical stable filename /
  `<diff_id>.osu` alias resolution, status codes, shared-ranking
  grades), `GET /web/osu-osz2-getscores.php` (authenticated Stable-
  partition leaderboard, category-separated ordering, personal best
  with rank, bounded params, honest empty unsupported scopes and
  unknown/needs-update/unranked markers), plus the avatar host
  `a.localhost/{id}` (optional operator `NAGOYA_AVATARS_DIR`, bounded
  numeric ids/default.jpg, honest 404 otherwise). All use shared
  domain services; integration-tested (`web_integration.rs`).
- **Stable filename resolution** in `LocalDirectoryProvider` (`411538c`):
  `BeatmapSetProvider::beatmap_by_filename` indexes canonical
  `Artist - Title (Creator) [Version].osu` (case-insensitive) and the
  provider content alias.
- **PostgreSQL leaderboard ordering + personal-best rank** (`38b8b82`):
  category-specific ordering (Vanilla by pp, Relax/Autopilot by total
  score) and `player_best_with_rank` matching the global total order;
  in-memory/PostgreSQL tests (`services_postgres.rs`).
- **Persisted-session restart recovery** (`ffe2a2c`): session polling
  restores ephemeral presence and social-router registration after a
  Nagoya restart so stats/presence broadcasts and chat delivery resume
  (`restart_recovery.rs`).
- **Native macOS laboratory** `tools/client-lab/macos/`: PostgreSQL/
  Nagoya orchestration, rootless loopback :443 TLS proxy via Docker/
  OrbStack (IPv4+IPv6), observability proxy with correlation IDs,
  TLS/packet decoding/redaction/fixtures, network audit separating lab
  Bancho login traffic from un-intercepted official updater/asset
  sockets, Swift native GUI probe (windows/focus/permissions/
  screenshots/OCR/image stats/physical-key input/AX press/timeline),
  experiment manifests/artifacts under git-ignored work root, bounded
  timeouts, PASS/FAIL/BLOCKED/NOT TESTED classifier, `Unsupported
  operating system` modal detection + normal GUI acknowledgment +
  diagnostic evidence + readiness re-evaluation, peer chat and
  server-restart scenarios, wrong-password login-failure check,
  repeated cold-launch qualification. `213734b`/`caca562` add actual-
  client social/gameplay suites, persistent peer session, proxy
  web/avatar fixture capture + expanded query redaction + server packet
  decoding, timeline key hold support, and configurable synthetic
  beatmap start offset/center layout/countdown.
- **macOS Stable opener** `tools/osu-stable-opener-macos/`: pinned
  Whisky 4.8.11 engine (Wine 11.19 + CrossOver macOS patches, SHA-256
  verified), isolated WoW64 prefix (`.NET 4.8` + native GDI+), client
  binary-only staging, isolated OpenSSL 3 lab CA/prefix-only trust,
  prefix-local lab hosts mapping, commands `setup/doctor/launch/status/
  stop/repair/logs/reset`, config backup/recovery, safe PID lifecycle,
  multi-instance detection, updater monitoring/loop detection,
  structured redacted JSONL logs, Apple Silicon/Rosetta diagnostics,
  stale `.require_update` force-repair marker cleanup, modal-blocked
  readiness classification (stale updater/modal never success).
- **Actual-client verification (macOS, 2026-12-20)** with actual
  osu!stable `b20261118.1` on Apple M5/macOS 27.2.1/Rosetta 2:
  3/3 cold launches PASS, modal acknowledged, main menu rendered, login
  success (`USER_ID=3`) and wrong-password failure (`USER_ID=-1`),
  session persistence, 47/47 PING/PONG cycles, stats/presence packets,
  channel info/auto-join/join/part, friends list/add/remove,
  client-authored public + private chat, peer→client chat/status,
  explicit logout/re-login with peer-observed presence, server-restart
  recovery, observed stable web/avatar endpoints, synthetic beatmap
  import/metadata, gameplay rendering, mouse + keyboard play,
  completion/results screens, and Stable leaderboard retrieval
  (explicitly **lab-seeded synthetic rows**, not online submissions).
  Social suite `20261220-080959-social-suite3` PASS 12/12; gameplay
  suite `20261220-082659-gameplay-suite4` core PASS.
- Docs: `docs/verification/macos-stable-environment.md`,
  `docs/verification/actual-client-report.md` (v0.4.2 section),
  `docs/manual-verification.md`, `docs/compatibility.md`,
  `docs/protocol/score-submission.md` (2026-12-20 Rijndael-256 crate
  re-evaluation), ADR-0005/0007/0012, roadmap, tools READMEs.

### Known limits (honest)

- **Audible audio playback** is NOT TESTED (output device detected; no
  automated audible check).
- **Stable score submission** remains BLOCKED: actual client
  `POST /web/osu-submit-modular-selector.php` observed → 404. The
  2026-12-20 crates.io re-evaluation found `commonware-cryptography-aes`
  is an empty placeholder, `oqs-native-aes` is encryption-only with no
  decryption/CBC, `tc_misc_block_cipher` is variable-time/unaudited and
  `simple-rijndael` is unmaintained/unaudited; ADR-0005 prohibits
  hand-rolling, so the endpoint remains intentionally absent.
- Non-core observed endpoints (`/web/osu-markasread.php`,
  `/web/lastfm.php`, `/web/osu-rate.php`) answer honest 404s.

### Verification

- Quality gates (2026-12-20, macOS host with Rust 1.96.0):
  `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets
  --all-features -- -D warnings`, `cargo test --workspace --all-features`
  (436 passed; includes 54 opener tests and protocol conformance
  suites), `cargo build --workspace --release`, Python macOS lab tests
  (42 passed), and PostgreSQL integration tests via
  `NAGOYA_TEST_DATABASE_URL` (76 passed). Live macOS lab qualification
  3/3 PASS; `login8`, `core-ops2`, `login-failure`, social and gameplay
  suite experiments PASS as reported. See
  `docs/verification/actual-client-report.md` v0.4.2 section.

## [0.4.1] — 2026-12-20 — "Gameplay Integrity & Reliability"

### Added

- **Lazer judgement-weight accuracy recomputation** (`9eac507`,
  migration `0008_score_judgement_statistics`): the server recomputes
  accuracy from the submitted `statistics` + `maximum_statistics`
  using pinned ruleset-specific judgement weights (ppy/osu @ `88a1332`
  `ScoreProcessor` semantics), with conservation, accuracy, combo and
  grade cross-checks and explicit competitive / non-competitive /
  rejected outcomes (ADR-0007 policy preserved). The v0.4.0
  slider-tick limitation is resolved; plays lacking complete maximum
  statistics fall back to client-reported accuracy and are marked
  non-competitive.
- **Persistent score token lifecycle** (`0b9f1cd`, migration
  `0009_score_tokens`, ADR-0010): `ScoreTokenRepository` port with
  in-memory and PostgreSQL adapters; explicit
  pending/consumed/expired states; atomic compare-and-swap
  consumption; idempotent retries; expiry enforced at read time.
  Restart-during-pending-submission recovery **verified live** with
  the actual client's token flow.
- **Replay infrastructure** (`f209219`, ADR-0011): transport-independent
  `ReplayService` + `ReplayBlobStore` port, atomic filesystem and
  in-memory backends, MD5 integrity, strict storage keys, 32 MiB
  per-blob bound, score ownership association, and
  `GET /api/v2/scores/{id}/download`. `has_replay` is re-verified
  against actual blob existence at serve time. The lazer spectator-hub
  upload transport is investigated and documented but **not
  implemented**; `has_replay` remains honestly false for client plays.
- **Ranking recalculation** (`19dd85d`): deterministic personal-best
  selection, double-apply protection, and a reproducible full-ranking
  recalculation via the `nagoya recalculate-rankings` operator CLI
  (`--ruleset/--category/--partition` filters).
- **Chat mark-as-read** (`37df6bc`, migration
  `0010_channel_read_state`): `PUT /api/v2/chat/channels/{id}/mark-as-read/{message}`
  persists per-channel read state; 204 on success; ownership
  enforced. Verified live via REST (204 + persisted
  `last_read_message_id`).
- **Periodic maintenance task** (`32c81b5`):
  `NAGOYA_MAINTENANCE_INTERVAL_SECS` (default 300 s) purges expired
  sessions and transitions expired score tokens; correctness never
  depends on it (expiry is enforced at read time).

### Verification (actual Lazer client + live REST, 2026-12-20)

Actual client: gameplay → token → submission → **200** with
`accuracy_source=server_computed`, competitive; the client confirmed
submitting `maximum_statistics` exactly as the pinned source
predicts; client survived two server restarts (metadata hub + chat
reconnect, no duplicate state); realtime chat push re-verified.
Live REST: restart during a pending submission → pre-restart token
submits → 200; idempotent retry → same score id; expired token →
404; mark-as-read → 204 + persisted; replay download without replay
→ honest 404. Evidence:
`docs/verification/actual-client-report.md` (v0.4.1 section).

### Known remaining gaps

Two-client presence display, client-triggered mark-as-read (endpoint
verified via REST + integration tests), and the spectator-hub replay
upload transport are not yet verified/implemented. osu!stable remains
deferred to v0.4.2 (environmental blockers unchanged).

## [0.4.0] — 2026-12-20 — "Playable Lazer"

**Primary acceptance criterion met**: log in → select a beatmap →
complete gameplay → submit a score → retrieve the personal best and
leaderboard, verified with the **actual osu!lazer client**
(evidence: [docs/verification/actual-client-report.md](docs/verification/actual-client-report.md)).

### Added

- `nagoya-signalr` crate: SignalR negotiate, JSON handshake,
  MessagePack hub protocol (VarInt framing, invocation/completion,
  union-workaround resolver), WebSocket transport, keepalive/timeouts,
  bounded queues, reconnection/cancellation, typed errors (ADR-0009).
- Lazer **metadata hub** (`/signalr/metadata`): presence and status
  contracts; actual-client verified connection
  (`OnlineMetadataClient connected!`). Spectator/multiplayer/referee
  hubs answer an honest 404.
- Beatmap discovery: `GET /api/v2/beatmapsets/search`,
  `GET /api/v2/beatmapsets/{id}`, .osz download,
  `GET /api/v2/beatmaps/lookup` (import-time metadata resolution),
  `GET /api/v2/beatmaps/{id}/scores` leaderboards.
- Local beatmap provider derives difficulty attributes
  (HP/CS/OD/AR from `[Difficulty]`) and content statistics (BPM,
  hit/total length, object counts) from .osu files; operator-declared
  `submitted_date`/`ranked_date`/`last_updated` in set.json.
- Migrations 0006 (difficulty attributes) and 0007 (content
  statistics) for the beatmap cache.
- Honest empty `GET /api/v2/news` (News overlay previously errored on
  404).
- `Timestamp::parse_rfc3339` and `Timestamp::year` (std-only).
- Client laboratory: XTEST mouse input stack for the actual client,
  manual XTEST player (`tools/client-lab/scripts/play.py`), in-bounds
  synthetic map generator, timestamped proxy logs.

### Fixed (actual-client-driven)

- Solo score token endpoint accepts multipart/form-data (`f481b14`).
- Solo score token ids kept within the client's Int64 range (`e5ebf4c`).
- Beatmapset tags emitted as a space-joined string (`fc92354`).
- Unknown non-nullable value-type fields omitted from beatmap JSON
  instead of null (`4d912b7`).
- Search category and featured-artist filters honored honestly
  (`7316156`).
- Set panels render correct CS/AR/OD/HP, dates, length, BPM and object
  counts instead of 0s / "vor 2027 Jahren" (`1213b80`, `15b0478`).
- SignalR completion result kinds and close message layout
  (`38f92fc`).

### Verified with the actual client (2026-12-20)

- Full gameplay chain: manual play (40/40 GREAT, SS, 100.000%) →
  token → submission 200 → PostgreSQL row → PB panel + global
  leaderboard #1 rendered in the client.
- Bidirectional realtime chat regression; history survives server
  restarts; client reconnects automatically (notifications WebSocket +
  metadata hub).
- Beatmap selection with RANKED badge; set page statistics correct.

### Known remaining gaps (honest)

- Replay storage/upload not implemented (`has_replay` always false).
- Lazer judgement-weight accuracy recomputation for slider-tick
  statistics pending (such scores are not competitive).
- Pending score tokens in-memory (single instance).
- Presence display of a second user in the client UI not driven.
- Mark-as-read endpoint not implemented (client treats as
  fire-and-forget).
- osu!stable not actual-client verified (environmental blockers:
  Wine startup crashes, no XTEST mouse input under Wine).
- Spectator/multiplayer hubs not implemented (honest 404).

## [0.3.1] — 2026-12-19

- Actual-client verified lazer login (OAuth password grant) and
  bidirectional realtime chat over the notifications WebSocket.
- Notifications bundle + chat ack heartbeat; channel show shape fix
  (actual-client crash); multipart/form-data parameter parsing on
  social POST endpoints and the OAuth token endpoint; `/api/v2/me/`
  trailing-slash route; seasonal-backgrounds endpoint.
- `tools/osu-stable-opener` launcher; client laboratory established.
- SignalR finding recorded: the actual client is MessagePack-protocol
  only (drove the v0.4.0 metadata hub work).

## [0.3.0] — 2026-12-19

- Shared social layer (`nagoya-social`, ADR-0008): friends, blocks,
  mutes, public/private/PM channels, membership, messages, reports,
  moderation audit log; persistent (migration 0005).
- Bancho social operations; lazer social contracts (chat channels,
  messages, updates, PMs, friends, blocks); admin CLI; cross-client
  integration suite; live PostgreSQL social tests.

## [0.2.0] — 2026-12-19

- Score lifecycle: `nagoya-scoring` (validation states),
  `nagoya-performance` (pinned rosu-pp 4.0.1), `nagoya-ranking`
  (partitions, categories, leaderboards, PBs), score persistence
  (migration 0004), lazer solo score endpoints, OAuth client registry,
  refresh-token rotation with reuse detection.

## [0.1.0] — 2026-12-19

- Initial release: Bancho protocol codec, HTTP transport, login/
  session/presence, lazer OAuth2 + `/api/v2/me`, in-memory +
  PostgreSQL storage, quality gates.
