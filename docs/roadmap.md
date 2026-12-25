# Nagoya implementation roadmap

Status legend: [x] done, [~] in progress, [ ] planned.

## Milestone 0 — Research and initialization

- [x] Inspect working directory; initialize Git (branch `main`).
- [x] Clone and pin reference repositories (`docs/references.md`).
- [x] Analyze client-server contracts (Bancho login/session via bancho.py;
      lazer OAuth/endpoints via ppy/osu + osu-server-spectator).
- [x] Architectural decision records (`docs/adr/`).
- [x] This roadmap.
- [x] Minimal Rust workspace with formatting, linting and CI configuration.

## Milestone 1 — Protocol foundation (`nagoya-bancho-protocol`)

- [x] Packet framing (7-byte header, little-endian) with bounded decoder.
- [x] Primitive encodings: integers, floats, osu! strings (0x0B + ULEB128),
      int32 lists, message/channel structures.
- [x] Packet registry with evidence states.
- [x] Login/session packets: login reply (5), protocol version (75),
      privileges (71), notification (24), pong (8), restart (86),
      user presence (83), user stats (11), friends list (72),
      channel info (65) / auto-join (67) / info end (89),
      main menu icon (76), silence end (92), logout (12).
- [x] Client packets: change action (0), ping (4), request status update (3),
      logout (2), user stats request (85), presence requests (97/98),
      channel join/part (63/78), message send (1/25).
- [x] Golden fixtures, round-trip, boundary, truncated and malformed tests.
- [x] Property-based tests (proptest) and cargo-fuzz targets.
- [x] Protocol docs: `docs/protocol/bancho.md`, `packet-registry.md`,
      `login.md`, `session.md`.

## Milestone 2 — Core and persistence

- [x] Domain identifiers and models (`nagoya-domain`).
- [x] Account services, session lifecycle, presence (`nagoya-core`).
- [x] Argon2id credential hashing, random session tokens (`nagoya-auth`).
- [x] In-memory storage adapter; PostgreSQL adapter + migrations
      (`nagoya-storage`).
- [x] Local development account provisioning CLI (`nagoya-server`).

## Milestone 3 — Stable gateway (`nagoya-bancho-gateway`)

- [x] HTTP transport (ADR-0004): login, token header, polling.
- [x] Presence/status updates, basic user statistics, friends list,
      channel auto-join info.
- [x] Protocol error handling (login failure codes, restart notification).
- [x] Deterministic Rust integration test client (crate `tests/`).
- [ ] Real stable client testing if an authorized environment is available
      (not available in this environment; synthetic clients only).

## Milestone 4 — Lazer foundation (`nagoya-lazer-gateway`)

- [x] Document required initialization endpoints (`docs/protocol/lazer.md`).
- [x] OAuth2 token endpoint (password + refresh grants) reusing account
      services.
- [x] Verified subset of API v2 operations (`GET /api/v2/me`).
- [x] Contract tests; remaining requirements (SignalR hubs, spectator,
      multiplayer) recorded in `docs/protocol/lazer.md`.

## Milestone 5 — Initial release verification (v0.1.0)

- [x] All quality gates green (fmt, clippy, tests, release build).
- [x] Server starts locally; graceful shutdown; migrations verified.
- [x] Known limitations documented; next milestone roadmap produced.

## Milestone 6 — Playable foundation (v0.2.0)

- [x] Baseline audit of v0.1.0 (commit `d040a53`, 106 tests) and updated plan.
- [x] OAuth client registry: confidential/public clients, grant allowlists,
      secret validation (`nagoya oauth-client-secret`, `NAGOYA_OAUTH_CLIENTS_FILE`).
- [x] Concurrent refresh-token reuse detection (rotation CAS; reuse revokes
      the session).
- [x] Secure interactive credential provisioning (hidden prompt; env var for
      scripted flows; no argv credentials in documented flows).
- [x] `nagoya-beatmaps`: provider ports, deterministic mock, caching with
      TTL + stale-if-error, rate limiting, retries, official API sync
      (feature `official-api`), PostgreSQL cache (migration 0003).
- [x] `nagoya-scoring`: typed submissions, accuracy recomputation, mod
      validation with category matrix, explicit validation states.
- [x] `nagoya-performance`: pinned rosu-pp `=4.0.1`, bounded inputs,
      suspicion checks, inputs digest, algorithm version tracking,
      pinned regression values for all four rulesets.
- [x] `nagoya-ranking` + domain: partitions (Stable/Lazer separate),
      Vanilla/Relax/Autopilot categories, leaderboards, personal bests,
      weighted pp/accuracy, deterministic ordering, pagination.
- [x] `nagoya-storage`: score persistence (migration 0004), idempotent
      submission keys, statistics updates, memory + PostgreSQL adapters.
- [x] Lazer solo score endpoints (POST/PUT) wired in `nagoya-server`.
- [x] End-to-end score lifecycle tests (9 scenarios incl. duplicates,
      rollback, Vanilla/Relax separation) in
      `crates/nagoya-storage/tests/score_lifecycle.rs`.
- [ ] Stable score submission endpoint — blocked: requires Rijndael-256
      (32-byte block) decryption with no audited Rust implementation;
      see `docs/protocol/score-submission.md` and ADR-0005.
- [x] Actual-client verification — v0.4.0: lazer verified end-to-end
      (see Milestone 8); stable GUI login remains environmentally
      blocked (see the actual-client verification report).

## Milestone 7 — Social foundation (v0.3.0)

- [x] Baseline verification (commit `55825db`, 191 tests) and stable
      submission blocker re-investigation (limitation retained with
      evidence; docs/protocol/score-submission.md).
- [x] `nagoya-social`: friends, blocks, mutes, public/private/PM
      channels, membership, messages, reports, moderation audit log
      (transport-independent; ADR-0008).
- [x] Persistent social state: migration 0005, memory + PostgreSQL
      adapters, indexes, client-UUID idempotency, retention.
- [x] Shared messaging infrastructure: bounded per-session outboxes
      (256, drop-oldest + counting), rate limits, length limits,
      explicit delivery semantics, offline handling, deterministic
      ordering, disconnect cleanup, duplicate prevention; no locks
      across network/DB operations.
- [x] Safety defaults: friend-only DMs, block/mute filters on live
      delivery AND history, private channels invite-only, moderated
      channels, silences, restricted users treated as nonexistent,
      moderator role separation, append-only audit log.
- [x] Bancho social operations: friends list/add/remove, channel
      join/part with membership, public + private messages, verified
      error packets (100/101) with golden fixtures + malformed tests.
- [x] Lazer social contracts: chat channels list/show/join/part,
      history, submission (UUID idempotency), PM creation, updates,
      friends, blocks — evidenced against ppy/osu @ 88a1332 +
      osu-web @ 110e9d0; REST polling verified (not SignalR).
- [x] Admin CLI: create-channel, add/remove-moderator,
      restrict/unrestrict, silence/unsilence, kick, revoke-sessions,
      list/resolve reports, audit log inspection; moderator-privilege
      authorization enforced by the service; verified live.
- [x] Cross-client integration tests: 10 scenarios over real HTTP
      with both gateways mounted on one shared SocialService.
- [x] Live PostgreSQL social adapter tests (4 suites).
- [x] Actual-client verification — v0.3.1 verified lazer login +
      bidirectional realtime chat with the actual client (see the
      actual-client verification report); v0.4.0 extended this to the
      full gameplay chain (Milestone 8).
- [ ] Mute wire operation for clients (no stable packet / osu-web
      endpoint exists; service-level only in v0.3.0).
- [ ] Reports wire endpoint (service + CLI only in v0.3.0).

## Milestone 8 — Playable Lazer (v0.4.0)

Primary acceptance criterion: **log in → select a beatmap → complete
gameplay → submit a score → retrieve the personal best and leaderboard
using the actual osu!lazer client — MET 2026-12-20** (evidence:
`docs/verification/actual-client-report.md`, v0.4.0 section).

- [x] Baseline audit; quality gates green before changes.
- [x] `nagoya-signalr` crate: SignalR negotiate, JSON handshake,
      MessagePack hub protocol (VarInt framing, invocation/completion,
      union-workaround resolver), WebSocket transport, keepalive/
      timeouts, bounded queues, reconnection/cancellation, typed
      errors (ADR-0009); transport kept outside the core domain.
- [x] Lazer **metadata hub** (`/signalr/metadata`): presence and status
      contracts (`UpdateActivity`/`UpdateStatus`/
      `BeginWatchingUserPresence`/…); actual client connects
      (`OnlineMetadataClient connected!`). Spectator/multiplayer/
      referee hubs answer an honest 404.
- [x] Beatmap discovery: search, set details, .osz download,
      `GET /api/v2/beatmaps/lookup` (import-time metadata resolution),
      leaderboards; local operator-content provider parsing
      `[Difficulty]` attributes and content statistics from .osu files.
- [x] Solo score lifecycle driven by the actual client: token creation
      (multipart), submission (Int64-range token ids), PostgreSQL
      persistence, PB + global leaderboard retrieval rendered in the
      client.
- [x] Actual-client-driven fixes: tags space-joined, non-nullable
      fields omitted, difficulty attributes + dates, content
      statistics, honest empty `GET /api/v2/news`, search filters.
- [x] Real-client laboratory: XTEST mouse input stack (SDL2 + libXi
      shim + relative-mode patch + window focus), manual XTEST player
      (`tools/client-lab/scripts/play.py`), in-bounds synthetic map
      generator, timestamped proxy logs, evidence screenshots.
- [x] Chat regression re-verified bidirectionally after all changes;
      history survives server restarts; client reconnects automatically.
- [x] Actual-client acceptance tests 1–14 executed and documented
      (PASS / NOT TESTED distinguished honestly; replay storage NOT
      TESTED — not implemented).
- [ ] Replay storage service + actual-client replay upload (protocol
      not yet sufficiently understood; `has_replay` honestly false).
- [ ] Lazer judgement-weight accuracy recomputation for slider-tick
      statistics (scores with unverified accuracy are not competitive).
- [ ] Pending score token recovery across restarts (in-memory store,
      single instance).
- [ ] Presence display of a second user driven with two actual clients.
- [ ] Persistent mark-as-read + client read acknowledgement.

## Milestone 9 — Gameplay Integrity & Reliability (v0.4.1, 2026-12-20)

Primary acceptance criterion: scores submitted by the actual Lazer
client are correctly validated, persistently stored, reflected in
rankings, associated with valid replays where supported, and
consistent across server restarts — **MET for validation, storage,
rankings and restart consistency; replay upload transport remains
open** (evidence: `docs/verification/actual-client-report.md`, v0.4.1
section).

- [x] Server-side lazer accuracy recomputation with pinned
      ruleset-specific judgement weights + nested maximum-statistics
      consistency checks (`9eac507`, migration 0008); slider-tick
      limitation resolved; unverifyable plays stay non-competitive.
- [x] Persistent score token lifecycle: PostgreSQL-backed repository
      port + adapters, explicit states, atomic consumption, idempotent
      retries, expiry (`0b9f1cd`, migration 0009, ADR-0010);
      restart-during-pending-submission recovery verified live.
- [x] Replay infrastructure: transport-independent service + blob
      store port, atomic filesystem backend, MD5 integrity, download
      endpoint (`f209219`, ADR-0011); `has_replay` never claims an
      inaccessible replay.
- [x] Ranking: deterministic personal best, double-apply protection,
      reproducible full recalculation (`19dd85d`,
      `nagoya recalculate-rankings`).
- [x] Persistent channel read state + mark-as-read endpoint
      (`37df6bc`, migration 0010); verified live via REST.
- [x] Periodic maintenance task for expired sessions/tokens
      (`32c81b5`).
- [x] Actual-client re-verification after all changes: submission,
      persistence, restart recovery, idempotent retry, expired-token
      rejection, chat push, reconnect without duplicate state.
- [ ] Spectator-hub replay upload transport (MessagePack positional
      decoding + .osr/LZMA encoding; evidence collected in
      docs/protocol/score-submission.md).
- [ ] Two simultaneous actual clients: presence display matrix.
- [ ] Client-triggered mark-as-read observation (endpoint verified via
      REST + integration tests).
- [x] Stable compatibility (completed in v0.4.2 — Milestone 10;
      stable score submission remains BLOCKED per ADR-0005).

## Milestone 10 — macOS Stable laboratory & interoperability (v0.4.2, complete 2026-12-20)

Status: **complete — released as v0.4.2 (2026-12-20)**. macOS runtime,
opener and observability lab are implemented and actual-client
verification is complete for the core social/gameplay flows on Apple
M5 + Whisky 4.8.11 (Wine 11.19 CrossOver patches). Disclosed limits:
audible audio is NOT TESTED (manual listening); stable score submission
remains BLOCKED on the documented Rijndael-256/ADR-0005 limitation;
non-core observed web endpoints (`osu-markasread.php`, `lastfm.php`,
`osu-rate.php`) answer honest 404s. Evidence:
`docs/verification/actual-client-report.md`.

- [x] Phase 1 environment investigation on macOS 27.2.1 / Apple M5 /
      Rosetta 2, existing installations inspected read-only, Wine
      distributions compared, sources recorded
      (`docs/verification/macos-stable-environment.md`).
- [x] Dedicated `tools/osu-stable-opener-macos/` Rust tool: setup,
      doctor, launch, status, stop, repair, logs, reset; runtime
      discovery/pinning, isolated prefix, Apple Silicon/Rosetta checks,
      backup/recovery, safe PID lifecycle, multi-instance detection,
      updater monitoring, endpoint profiles, structured redacted logs,
      stale `.require_update` repair-marker cleanup, modal-blocked
      readiness classification (52+ unit tests).
- [x] Native macOS lab `tools/client-lab/macos/`: PostgreSQL/Nagoya/
      TLS-proxy orchestration (Docker/OrbStack loopback :443 IPv4+IPv6),
      experiment directories/manifests, process/CPU/memory/window/
      screenshot/OCR/input observability, sanitized network trace with
      correlation IDs, Bancho packet decoding, fixtures, network audit,
      PASS/FAIL/BLOCKED/NOT TESTED classifier, modal detection +
      normal GUI acknowledgment + diagnostic evidence + readiness
      re-evaluation, peer chat and server-restart scenarios, repeated
      cold-launch qualification (42 unit tests, including social/
      gameplay suite classifiers, packet decoding and redaction).
- [x] Actual-client runtime qualified: 3/3 cold launches reached main
      menu; modal acknowledged; render screenshots/OCR; mouse/keyboard
      GUI input used to log in.
- [x] Actual-client login success (`USER_ID=3`) and wrong-password
      failure (`USER_ID=-1`, `Nagoya: Incorrect credentials`), session
      persistence in PostgreSQL, 47/47 PING/PONG cycles, login packet
      stats/presence/channels/friends list, channel auto-join `#osu`,
      peer→client chat delivery (`SEND_MESSAGE`), server restart
      recovery (24 responses after restart) verified.
- [x] Actual-client authored public `#osu` and private messages,
      channel join/part, friends add/remove, explicit logout/re-login
      with peer-observed presence, and post-restart chat recovery
      verified (social suite 12/12 PASS; `20261220-080959-social-suite3`).
- [x] Missing stable web endpoints (`bancho_connect.php`,
      `osu-getfriends.php`, `osu-getbeatmapinfo.php`,
      `osu-osz2-getscores.php`, avatar host), stable filename resolution,
      category-specific PostgreSQL leaderboard ordering and
      personal-best rank implemented and verified; persisted-session
      presence/chat routing restored after restart (`411538c`,
      `b832fb6`, `38b8b82`, `ffe2a2c`).
- [x] Stable beatmap import/metadata, gameplay rendering, mouse +
      keyboard play, completion/results screens, and Stable leaderboard
      retrieval verified with the actual client (gameplay suite core
      PASS; `20261220-082659-gameplay-suite4`); leaderboard rows were
      explicitly lab-seeded synthetic data, not online submissions.
- [x] Stable score-submission investigation complete: actual client
      POST observed → honest 404; v0.4.2 crates.io re-evaluation found no
      maintained audited Rijndael-256-CBC implementation, so the blocker
      is retained (docs/protocol/score-submission.md, ADR-0005).
- [ ] Audible audio playback remains manual/NOT TESTED (output device
      detected; no automated audible check).
- [x] Release v0.4.2 tagged/pushed with limitations documented
      (2026-12-20).

## Milestone 11 — Gameplay Completion & Operational Hardening (v0.4.3, 2026-12-20/21)

Status: **implementation complete on merged `feat/v0.4.3`; final
verification complete on `verify/v0.4.3`**. Live actual Stable
gameplay→submission→PostgreSQL/PB/leaderboard (scores 235/236/239), Stable
replay retrieval (`osu-getreplay.php` → replay mode), actual Lazer
gameplay→SignalR replay upload→storage (scores 237/238) and fresh-home
download/playback (score 238 in `ReplayPlayer`), simultaneous actual
Stable+Lazer presence/chat/read state (`labstable Online`, message 15
read marker), server restart recovery, and legacy-provider
failure/recovery (503 → 200) are verified; see
`docs/verification/actual-client-report.md` final v0.4.3 section.
Honest limits: audible audio NOT TESTED, Stable-triggered
mark-as-read not observed, live spectating out of scope, multi-hour/VPS
soak follow-up.

- [x] Engineering policy updated: Rust-first, not Rust-only
      (AGENTS.md §5, ADR-0005) with non-Rust dependency requirements.
- [x] Legacy cryptographic provider: Rijndael-256-CBC/PKCS#7 decryption
      via isolated Bouncy Castle C# 2.6.2 helper
      (`tools/legacy-crypto-provider/`, NativeAOT) behind
      `nagoya-legacy-crypto` (ADR-0013); published KAT + independent
      CBC KAT + bounds/timeout/recovery tests; optional deployment.
- [x] Stable score submission endpoint implemented using the provider:
      bounded multipart parsing, authentication/online presence,
      18-field decoding, beatmap identity + shared score validation,
      server accuracy/pp, idempotency, transactional persistence,
      personal best/ranking updates, `.osr` replay association,
      reference charts/error responses (docs/protocol/score-submission.md).
      Actual Stable client request accepted (200 charts, DB row, replay
      stored); live actual gameplay submissions 235/236/239 and provider
      failure/recovery verified with actual client.
- [x] Lazer replay transport: `/signalr/spectator` upload methods,
      positional MessagePack decoding with timestamp extension, bounded
      frame accumulation, `.osr` + Lazer JSON + LZMA serialization
      (`lzma-rs = 0.3.0`), token→score association, atomic
      `ReplayService` storage, download retrieval (ADR-0014); live
      spectating intentionally not implemented.
- [x] Two-client interoperability: synthetic cross-client integration
      tests green; simultaneous actual Stable + Lazer verified with
      shared presence (`labstable Online`), bilateral chat/read state,
      Stable replay download, Lazer replay download/playback, and
      server restart recovery (`verify/v0.4.3`).
- [x] Operational hardening: portable `tools/client-lab/scripts/soak_test.py`
      covering concurrency, duplicate races, replay storage growth,
      reconnect, token expiry, RSS/FD/DB connections; provider
      failure/recovery tests; graceful shutdown observed; measurements
      recorded in the verification report. Long-duration multi-hour soak
      and Ubuntu VPS execution remain follow-up runs.
- [x] Research branch integration: client-only research and standalone
      client development were removed during the 2026-12-24 backend-only
      restructuring (ADR-0019); backend multiplayer and actual-client
      verification research remain under `docs/research/`.
- [x] Documentation updates: compatibility matrix, protocol specs,
      ADRs 0005/0013/0014, roadmap, CHANGELOG, README, security,
      development, verification report; quality gates green.

## Milestone 12 — Lazer In-App Experience (v0.5.0 branch `feat/v0.5.0-in-app`)

Status: **implementation complete on `feat/v0.5.0-in-app`; integration-tested
and actual-client verified on `verify/v0.5.0` (2026-12-21)** against the
actual osu!lazer client (see `docs/verification/v0.5.0-in-app.md` and
`docs/verification/actual-client-report.md`). Profile compatibility fix
`443cabe` (trailing-slash route, `profile_order`, real score counts).
Full capability matrix: `docs/research/lazer/in-app-audit.md`.

- [x] Comprehensive in-app capability audit (43 capabilities, upstream
      files/symbols, contracts, auth, persistence, status).
- [x] User profiles (`GET /api/v2/users/{user}/{mode?}`) with real stored
      statistics + statistics_rulesets; id/username/@ lookup; restricted
      → 404.
- [x] User search (`GET /api/v2/search?mode=user`) with deterministic
      ordering and restricted exclusion.
- [x] Per-user score listings (best/recent/firsts/pinned) with
      offset+limit pagination and include_fails, over real stored scores.
- [x] Global rankings (`GET /api/v2/rankings/{mode}/{performance,score}`)
      with page + cursor pagination; country/variant filters fail closed
      (no country data stored).
- [x] Score details (`GET /api/v2/scores/{id}`) with real rank_global and
      user/beatmap/beatmapset includes.
- [x] Score pins (`PUT/DELETE /api/v2/score-pins/{id}`), owner-enforced,
      idempotent; migration 0011 `score_pins`.
- [x] Beatmapset favourites (POST favourites, GET my favourites,
      `s=favourites` search filter, has_favourited/favourite_count);
      migration 0011 `beatmapset_favourites`; `FavouriteService` +
      `FavouriteRepository` port (memory + PostgreSQL).
- [x] Beatmap provider chain (`ProviderChain`): priority-ordered
      interchangeable providers, timeout handling, bounded downloads,
      capability discovery, graceful failure; `NAGOYA_BEATMAP_PROVIDERS`
      operator configuration; serve-time MD5 re-verification in the local
      provider.
- [x] Multiplayer room discovery: honest empty `GET /api/v2/rooms`.
- [x] Tests: 8 HTTP integration scenarios, 7 storage tests (incl. live
      PostgreSQL), 6 provider-chain unit tests; all existing suites
      preserved.
- [x] Actual-client verification of the new journeys: dashboard/online
      presence, own/empty/ruleset profiles, search + open profile,
      Best/Firsts/Recent/Pinned listings + pagination, performance/score
      rankings + open profile, score details tooltip/results, replay
      download/playback, favourites + `s=favourites` + restart
      persistence, local provider/search/details/import + live chain
      fallback/bounds/checksum checks; Stable + Lazer regression
      (scores 245/242, replay upload, cross-client chat/presence/read
      state, restart recovery).
- [ ] Disclosed v0.5.0 actual-client gaps: score pin/unpin UI BLOCKED
      (absent in pinned ppy/osu `88a1332`; owner API + profile Pinned
      rendering verified), `include_fails` actual rendering NOT TESTED
      (integration-tested), rankings page control absent upstream,
      `GET /api/v2/scores/{id}` not called by client (inline details),
      non-empty mods UI / official live timeout not re-exercised.
- [ ] Notifications store (list honestly empty today), news publishing,
      country rankings, rank history, comments/ratings/kudosu/spotlights/
      teams — investigated, not implemented (no data model); documented
      gaps.

## Milestone 13 — Social & Multiplayer (v0.6.0 branch `feat/v0.6.0`)

Status: **implementation complete on `feat/v0.6.0` (2026-12-21)**;
integration-tested with synthetic clients over real HTTP + live
PostgreSQL. Actual-client verification of multiplayer flows is
**NOT TESTED** in this environment (checklist in
`docs/verification/actual-client-report.md`). Semantics: ADR-0016;
protocol spec + state machine diagrams: `docs/protocol/multiplayer.md`.

- [x] `nagoya-multiplayer` crate (P0): transport-independent shared
      service — room creation/deletion, discovery with filtering,
      public/private (password) rooms, join/leave/kick, host ownership
      + deterministic migration (lowest occupied slot), 16 player
      slots with lock/move, ready states, beatmap selection, ruleset +
      match settings, freemod/required mods, teams, match countdown,
      match lifecycle (Idle→Countdown→Playing→Results→Idle), live
      score collection with validation + idempotent duplicates,
      transactional match results with pending-retry, forfeit tracking
      for mid-play departures, disconnect/reconnect with grace period,
      periodic cleanup (grace expiry, max age, empty TTL), room chat
      with retention, invites, per-action rate limits, room capacity
      bound, authorization on every operation.
- [x] Explicit ephemeral/durable split: authoritative room state in
      service memory; match results + room chat durable via the
      `MultiplayerRepository` port (migration 0012, memory +
      PostgreSQL adapters; results written transactionally).
- [x] Deterministic state machines with injected timestamps;
      documented with diagrams in `docs/protocol/multiplayer.md` §2.
- [x] 26 deterministic service integration tests (lifecycle,
      concurrency, migration, authz, invalid transitions, duplicates,
      reconnect, scoring/placements, forfeits, cleanup, capacity,
      chat, discovery, pending-result retry) + live PostgreSQL tests.
- [x] P1 stable: match structure + scoreframe codec (community-
      verified layouts, independently derived golden bytes) and Bancho
      gateway translation of the lobby/match packet set incl.
      `#multiplayer` match chat, raw-forwarded score frames, invites;
      4 wire-level HTTP integration tests. Tournament/spectator
      packets remain unsupported (documented).
- [x] P1 lazer: `GET /api/v2/rooms` + `GET /api/v2/rooms/{id}` backed
      by the shared service (pinned-client JSON contract; documented
      deviations); 6 HTTP integration tests. SignalR `/multiplayer`
      hub remains an honest 404 (realtime sync future work, gated on
      `research/lazer-multiplayer`).
- [x] P2: persistent notifications (migration 0013) with unread
      counts and recipient-scoped idempotent acknowledgment;
      `GET /api/v2/notifications` bundle + `POST …/mark-read`;
      service + live PostgreSQL tests.
- [x] Room moderation and permission enforcement: host-only
      operations, moderator override, restricted users treated as
      nonexistent, rate limits, bounded rooms/slots/outboxes.
- [x] nagoya-server wiring: one shared MultiplayerService for both
      gateways; maintenance task ticks countdowns and runs cleanup.
- [x] Docs: ADR-0016, `docs/protocol/multiplayer.md` (state machines +
      contracts + deviations), compatibility matrix, packet registry,
      architecture, roadmap, changelog, verification checklist.
- [ ] Actual-client verification of multiplayer flows (stable match
      UI, lazer rooms list) — NOT TESTED; requires a laboratory
      environment.
- [ ] Lazer SignalR `/multiplayer` hub (realtime room state sync,
      playlist model) — future work gated on `research/lazer-
      multiplayer` evidence; cross-client multiplayer requires it
      plus actual-client verification.
- [ ] Teams investigation (osu-web teams) — investigated, not
      implemented (no data model); room-level team-vs-team supported.

## Milestone 14 — Multiplayer Maturity & Compatibility (v0.7.0 branch `feat/v0.7.0`)

Status: **implementation complete on `feat/v0.7.0`**; integration-tested
with synthetic clients over real HTTP + WebSocket + live PostgreSQL.
Actual-client verification (2026-12-21 lab run, actual osu!lazer):
login, `/signalr/multiplayer` negotiate + connect, lounge room list
and hub room creation **PASS**; that run found and fixed one real
defect (creation-time playlist duplicate pushes crashing the client).
Ready-up/match journey **BLOCKED** by lab content state (beatmap .osz
not downloaded client-side); stable actual-client and reconnect
flows **NOT TESTED** (v0.7.0 section in
`docs/verification/actual-client-report.md`). Semantics and deviations:
`docs/protocol/multiplayer.md` §4, ADR-0016 amendments, ADR-0018.

- [x] Baseline audit of the merged v0.6.0 implementation (three
      read-only audit passes over domain/storage, stable gateway and
      lazer gateway/transport; findings drove the fix lists below).
- [x] P0 stable: 16 audited defects fixed with regression tests —
      score-frame burst misassociation, host-transfer ordering,
      idle-prune disconnect grace, actual `started_at`, loading
      barrier (once per round + departure re-evaluation), final
      mid-play departure finalization, bounded rate-limiter maps
      (multiplayer + social), constant-time password comparison,
      password validation on change, private-invite password,
      `player_no_map` phase guards, reconnect grace deadline,
      empty-room TTL, idle no-map status byte, slot-array bounds,
      countdown-phase forfeits.
- [x] P0 lazer realtime foundation: `/signalr/multiplayer` hub on the
      shared `MultiplayerService` (no separate lazer domain model) —
      negotiate/auth with full session binding, connection lifecycle,
      MessagePack codec (byte-exact vs independent research fixtures),
      core `IMultiplayerServer` methods, snapshot completions,
      researched callbacks via a router forwarder (notify hook +
      bounded fallback), reconnect with idempotent rejoin, explicit
      unsupported-operation errors (matchmaking, ranked play,
      referee, style, skip-intro, spectating), malformed-input
      handling, bounded queues.
- [x] P0 lazer room REST: `POST /api/v2/rooms` (playlist + realtime
      creation with validation), join/part routes (self only,
      password query), owner close (realtime rejected per research),
      public discovery/details with researched
      `mode`/`status`/`category`/`type_group`/`limit` filters,
      playlist include; consistent `{"error": ...}` contracts.
- [x] Shared domain extensions (both gateways): playlist items,
      room kinds, queue modes, countdown ids, player-requested
      countdowns, room-wide slot lock, bounded rolls, invite details,
      router notify hooks; dedicated 1 s countdown tick
      (`NAGOYA_MULTIPLAYER_TICK_SECS`).
- [x] P1 notifications: 7 audited defects fixed (malformed mark-read,
      honest errors, honest `has_more`, restricted-user policy,
      details validation, idempotent creation with migration 0014,
      retention prune port).
- [x] Batch beatmap lookup `GET /api/v2/beatmaps?ids[]=…`
      (v0.7.0 follow-up): up to 50 IDs, `{beatmaps}` with nested
      beatmapset metadata, unknown IDs omitted, honest 503 on
      provider outage; addresses the actual-client room-metadata
      404 observed in the v0.7.0 lab run.
- [ ] P1 cross-client interoperability verification — both gateways
      share one service/router, but wire-level interop is NOT claimed
      without actual-client verification.
- [x] P1 notification generation (v0.7.0 follow-up): verified
      `channel_message` (PM) and `channel_mention` (public) generation
      with per-message idempotency, filters and best-effort semantics;
      WebSocket `new` event push via `NewPrivateNotificationEvent`
      with per-session dedup and REST bundle reconnect catch-up.
      `room_invite`/`report_resolved` persistent types remain
      ungenerated (no verified client contract/payload).
- [x] Room score token/submission, high-score listing/detail/user and
      leaderboard REST routes (v0.7.0 follow-up): atomic attempt limits,
      mod validation before storage, durable high scores/links
      (migration 0015), idempotent completion; 3 HTTP integration
      scenarios.
- [x] Room events REST route (`GET /api/v2/rooms/{room}/events`)
      (v0.7.0 follow-up): typed durable events (migration 0016, memory +
      PostgreSQL), lifecycle hooks, ordering/pagination, visibility and
      422 for playlist rooms; 2 HTTP integration scenarios + real
      PostgreSQL persistence/pagination/restart test. Closed ephemeral rooms keep durable
      rows but answer 404 via REST (documented deviation).
- [x] Real PostgreSQL verification (v0.7.0 follow-up): disposable
      PostgreSQL 18 instance, clean migrations 0001–0016, automated
      0014→0016 upgrade with legacy data preserved, all storage
      integration tests green (11 `multiplayer_postgres` DB-backed
      tests incl. concurrent attempt/completion idempotency). Evidence:
      `docs/verification/v0.7.0-backend-verification.md`.
- [x] Backend correctness audit fixes (v0.7.0 follow-up): PostgreSQL
      attempt-limit advisory lock, private-room score/leaderboard
      visibility, mention parser parity, duplicate event query removed.
- [ ] Actual-client verification of room events/notifications/full match
      journey — NOT TESTED in the follow-up session (no lab run).
- [ ] Actual-client verification of multiplayer flows (stable match
      UI, lazer lounge/hub) — NOT TESTED; requires a laboratory run.

## Milestone 15 — Backend & Web Foundation (v0.8.0 branch `feat/v0.8.0`)

Status: **implementation complete on `feat/v0.8.0` (2026-12-24)**;
integration-tested with synthetic clients over real HTTP + live
PostgreSQL 18; the web frontend is verified in a real headless
Chromium against the live backend. Actual game-client behavior is
unchanged (no client-facing contract was modified except the news
listing, which keeps its shape). Phase-0 audit findings drove the
work; see the milestone entry in `CHANGELOG.md`.

- [x] Phase 0 audit: route inventory (83 routes), production-readiness
      review, retained-branch review (pre-rewrite branches contain no
      backend improvements missing from main; client branches not
      resurrected).
- [x] Phase 1 fixes: OAuth password grant rate-limited by real client
      IP; `POST /api/v2/reports` wire endpoint (user + message
      reports, osu-web contract); stale metadata-hub comments fixed.
- [x] Phase 2 web API foundation: `GET /api/v2/status`,
      `GET /health` + `GET /ready`, `POST /api/v2/users`
      (registration, rate-limited, operator-toggleable), news system
      (migration 0017 + service + CLI + real `GET /api/v2/news`),
      curated `GET /api/v2/openapi.json`.
- [x] Phase 3 web architecture: `web/` SvelteKit 2 + Svelte 5 +
      TypeScript static SPA (home, rankings, profiles, beatmaps,
      news, status, login/register) talking to the documented API
      only; Swiss/Metro design; browser-verified against the live
      backend. ADR-0020.
- [x] Phase 4 production readiness: Dockerfile + .dockerignore +
      compose.example.yaml; fail-fast config validation; bounded
      shutdown drain (`NAGOYA_SHUTDOWN_GRACE_SECS`); self-hosting and
      development docs updated.
- [x] Country rankings — supported since v0.9.0 (optional
      user-controlled country codes); storage-level filter pushdown
      with correct pagination/positions in v0.9.1 (Milestone 17).
- [ ] Actual-client re-verification of the news listing with real
      posts (the empty-listing shape is actual-client verified;
      populated listings are integration-tested only).
- [x] httpOnly cookie sessions for the web frontend (v0.9.0 — see
      Milestone 16).

## Milestone 16 — Online Services & Web Hardening (v0.9.0 branch `feat/v0.9.0`)

Status: **implementation complete on `feat/v0.9.0`**; integration-tested
with synthetic clients over real HTTP; smoke-tested against a live
server binary. No client-facing game protocol contract was modified.
Actual-client re-verification remains NOT TESTED (no lab run).

- [x] Phase 0 audit: release blockers identified (localStorage tokens,
      no CSRF, CLI-only moderation, spoofable forwarding headers, no
      country data model).
- [x] Phase 1 auth & security hardening (P0):
  - HttpOnly cookie web sessions (`POST /api/v2/auth/login` sets
    `nagoya_session` HttpOnly + `nagoya_csrf` double-submit cookies);
    logout, logout-all, session listing, per-session revocation
    (ownership-checked), safe password change (revokes other sessions).
  - CSRF double-submit protection on all cookie-authenticated
    state-changing endpoints; bearer auth exempt.
  - Session fixation prevention (fresh token per login);
    account-enumeration-resistant login errors.
  - Trusted proxy configuration (`NAGOYA_TRUSTED_PROXIES`, CIDR
    allowlist, fail-fast); `X-Forwarded-For` honored only from trusted
    peers (anti-spoofing); both gateways updated.
  - `NAGOYA_COOKIE_SECURE` toggle (default true; false for local dev).
  - 13 web auth + 9 trusted-proxy integration/unit tests.
- [x] Phase 3 moderation & administration HTTP API (P0):
  - `/api/v2/mod/reports` (list/get/resolve), `/api/v2/mod/users/{id}/
    restrict|unrestrict|silence|unsilence|sessions/revoke|moderator`,
    `/api/v2/mod/actions` (audit log), `/api/v2/mod/overview` (real
    counts).
  - All authorization enforced server-side via `nagoya-social`'s
    `require_moderator`; CSRF-protected for cookie auth.
  - 11 moderation integration tests (authz boundaries, escalation
    prevention, CSRF, audit trail).
- [x] Phase 4 country codes & rankings (P1):
  - `nagoya_domain::CountryCode` (validated ISO 3166-1 alpha-2);
    `User.country_code` optional + user-controlled (never IP-inferred).
  - Migration 0018 (`users.country_code` + CHECK + index);
    `PUT /api/v2/auth/country`; `?country=XX` rankings filter;
    `country_code` in `GET /api/v2/me` + user JSON.
- [x] Phase 5 web frontend (P1, partial):
  - Migrated from localStorage tokens to cookie sessions
    (`credentials: 'include'` + automatic CSRF header).
  - New `/settings` page (profile, country, password change, session
    management, logout-all); new `/mod` moderation dashboard.
  - `svelte-check` 0 errors; production build succeeds.
- [ ] Phase 2 multiplayer & spectating: audited — v0.6.0/v0.7.0
      implementation is comprehensive (rooms, matches, SignalR hub,
      room events, scores); no new defects demonstrated in this
      session. Spectating (stable frames + lazer hub) remains future
      work. Actual-client verification NOT TESTED.
- [ ] Phase 6 actual-client verification — NOT TESTED (no lab
      environment available in this session).
- [x] Phase 7 operational smoke test: live server binary verified —
      health/ready/status, register, web login (cookie attributes),
      cookie auth, session listing, country set/clear + validation,
      CSRF accept/reject, moderation authz (401/403), rankings country
      filter, logout. 16/16 checks pass.

## Milestone 17 — Verification & Reliability (v0.9.1 branch `fix/v0.9.1`)

Status: **verification milestone on `fix/v0.9.1`** (branched from
`feat/v0.9.0`; v0.9.0 not yet merged). Full evidence in
`docs/verification/v0.9.1-verification.md`. Release readiness is
**not established** — actual-client gaps remain (see below).

- [x] Phase 0 baseline: `fix/v0.9.1` created from `origin/feat/v0.9.0`;
      PR #20 CI failure diagnosed as the migration-test regression
      fixed in `6629278`.
- [x] Phase 1 PostgreSQL verification (P0): migration 0018 verified
      against real PostgreSQL 16 (fresh init, 0017→0018 upgrade, NULL
      preservation, CHECK constraint rejection, index); full
      PostgreSQL integration suite green; memory/PostgreSQL adapter
      parity tested for new storage ports.
- [x] Phase 2 security review (P0): defects fixed —
      `TrustedProxies::resolve_client_ip` fail-closed on malformed XFF
      (`0fb6868`); session revocation completeness (password change
      revokes ALL other sessions; per-session revoke by direct ID
      lookup, `c8554d9`); administrator tier with rank-checked
      moderation (`55711ff`). Live-server evidence for trusted-proxy
      buckets, secure-cookie toggle, admin bootstrap. Known accepted
      limitation documented: login CSRF.
- [x] Phase 3 country rankings optimization (P1): filter pushed into
      storage queries (`9e52fa9`); correct pagination/positions,
      `country_rank`, memory/PostgreSQL parity, global path unchanged.
- [~] Phase 4 actual-client verification (P0): **lazer PASS** for
      login, session persistence, notifications WS, presence, public
      chat, news, rankings, beatmap metadata, full score-submission
      chain, disconnect/reconnect, multiplayer hub connection.
      NOT TESTED: DMs, multiplayer room lifecycle/host migration,
      stable client (Wine, historically BLOCKED).
- [x] Phase 5 web E2E (P0): 19/19 PASS in headless Chromium against
      live backend + PostgreSQL (registration, sessions, password
      change, country, rankings, beatmaps, news, moderation dashboard,
      permission-denied, mobile layout, console/network clean).
- [x] Phase 6 Docker/operational: image build, fresh install,
      v0.8.0→v0.9.1 upgrade path, fail-fast config validation,
      health/readiness, DB failure+recovery, graceful shutdown,
      restart persistence, bounded soak (1980 req, 0 errors) — all
      PASS (details in the verification report §7).
- [x] Phase 7 full quality gate: fmt, clippy (-D warnings), full
      workspace tests (with real PostgreSQL), release build,
      svelte-check, web production build, Python suites, cargo-deny,
      gitleaks — all PASS (details in the verification report §8).

## Milestone 18 — Media & Community (v0.10.0 branch `feat/v0.10.0`)

Status: **implementation complete on `feat/v0.10.0`**; integration-tested
with synthetic clients over real HTTP and real PostgreSQL 16 + filesystem
media storage; browser E2E and screenshots verified against the approved
design system. Actual-client re-verification for new media/web features is
NOT TESTED (web-only surfaces are not used by the game client; lazer/stable
existing actual-client evidence remains valid). Full evidence:
`docs/verification/v0.10.0-media-community.md`.

- [x] Phase 0 baseline integration: `feat/v0.10.0` from approved web
      rebuild on verified v0.9.1 baseline; no main merge or history rewrite.
- [x] Phase 1 media infrastructure (P0):
  - filesystem media blob store (atomic writes, numeric server-assigned
    paths, temp sweep) + memory adapter; metadata port in memory and
    PostgreSQL (`0019_media.sql`).
  - decoded-image validation and resource limits, JPEG/PNG/WebP input,
    metadata/GPS stripping via re-encode, per-kind resize + thumbnails.
  - bounded archive cover extraction with traversal/absolute-name/size
    guards; no remote URL fetching.
  - public immutable delivery with cache headers, ETag/304, nosniff;
    reference-checked replacement/removal and bounded orphan cleanup.
  - optional S3-compatible adapter documented as non-goal/future; no
    mandatory external infrastructure.
- [x] Phase 2 avatars & covers (P0): upload/replace/remove endpoints
  (bearer or cookie + CSRF), persistent user references, profile/API URLs,
  settings crop/preview/progress UI, consistent Avatar usage and fallbacks.
- [x] Phase 3 beatmap artwork (P0): moderator cover upload/remove (image or
  `.osz` archive), validation against known beatmapsets, `covers` decoration
  across API surfaces, approved card/detail rendering, local authorized
  `cover.*` startup import, no scraping.
- [x] Phase 4 statistics & ranking history (P1): all-score grade
  distribution + true maximum combo + country rank; periodic snapshots
  (`0020_rank_history.sql`, memory/PostgreSQL, restricted excluded before
  rank assignment, idempotent, retention-bounded); history API; themed
  compact chart with honest empty state; play time omitted as unsupported.
- [x] Phase 5 web notifications (P1): real bell popover + notifications page,
  unread/read states, mark one/all read, resource links, cookie auth + CSRF;
  reuses existing notification service/persistence; bell no longer opens
  news.
- [x] Phase 6 community features (P1):
  - friends page (search, add/remove, block/unblock, mute/unmute, privacy
    note); mutes HTTP endpoints; cookie+CSRF support.
  - multiplayer room participant roster + durable match history API/UI +
    playlist cover thumbnails; private visibility preserved.
  - news artwork + moderator management UI/API with drafts, publish/
    unpublish, safe Markdown rendering; CLI compatibility preserved.
- [x] Phase 7 design preservation: new UI uses frozen tokens and approved
  components; component gallery unchanged; visual assertions pass; new
  screenshots captured at desktop/mobile.
- [x] Phase 8 verification: core/storage/gateway tests, real PostgreSQL
  migration + integration suite, clippy/fmt, full workspace tests, release
  build, svelte-check/build, 27/27 Playwright E2E, screenshots and
  Docker/compose smoke test. See verification report.

## Milestone 19 — Community Operations & Real-time (v0.11.0 branch `feat/v0.11.0`)

Status: **implementation complete on `feat/v0.11.0`** (branched from
`origin/main` after the v0.10.0 merge, PR #22). Synthetic verification
complete (742 workspace tests + 156 PostgreSQL tests green, clippy
clean, svelte-check clean); actual-client laboratory runs are
**BLOCKED** in this environment (no client binaries; lab tooling
targets macOS/Wine) — the compatibility gate remains **OPEN**. Full
evidence: `docs/verification/v0.11.0-community-operations.md`;
architecture record: ADR-0022.

- [x] Phase A real-time community infrastructure (P0): authenticated
      browser realtime endpoint (`/api/v2/realtime/ws`, Nagoya
      extension; cookie + bearer auth, strict Origin validation,
      heartbeat, bounded queues, session revalidation, graceful
      shutdown) reusing the social outbox / multiplayer outbox /
      presence broadcast; events for notifications, read state,
      unread count, friend changes and friend presence; shared
      frontend connection manager with backoff + jitter and REST
      reconciliation; polling retained as fallback. Existing
      lazer/stable wire contracts unchanged.
- [x] Phase B notification & privacy preferences (P0): persistent
      server-enforced preferences (migration 0021, memory +
      PostgreSQL), enforcement across notification generation, PMs,
      invites, profiles, search, presence surfaces and realtime
      events; settings UI sections; defaults preserve existing
      behavior.
- [x] Phase C media quotas & abuse prevention (P0): per-user/global
      budgets, upload rate limits, bounded concurrent processing
      (spawn_blocking + semaphore), per-owner upload serialization,
      operator/self visibility endpoints, orphan-cleanup safety.
- [x] Phase D community moderation operations (P1, time-boxed):
      report-resolution audit records, bounded bulk resolution with
      per-item outcomes; non-user-targeted audit events and /mod UI
      extensions deferred (documented).
- [~] Phase E compatibility verification (P0 gate): **BLOCKED**
      (no actual client binaries in this environment) — gate OPEN;
      changes are behavior-preserving under defaults, verified
      synthetically.
- [x] Phase F frontend quality & design regression (P0): frozen
      design system preserved; svelte-check clean; E2E + screenshots
      (see verification report); Impeccable CLI unavailable (manual
      review only).
- [x] Phase G reliability & operational readiness (P0): bounded
      tests for revocation mid-connection, slow consumers, duplicate
      events, unauthorized origins, quota concurrency, orphan
      safety, persistence across restart, graceful shutdown;
      operator docs updated (env vars, media backup/recovery).
- [x] Phase H testing & release preparation: quality gates,
      CHANGELOG, OpenAPI, protocol docs, ADR-0022, verification
      report; version bumps (workspace 0.5.0, web 0.11.0).
      Docker/Compose smoke NOT RUN (documented).

## Later milestones (not part of v0.4.2)


- Bancho TCP transport (port 13381-style listener).
- Lazer SignalR spectator/multiplayer hubs (realtime room state
  sync, playlist model) — stable multiplayer packets and lazer REST
  rooms are implemented in v0.6.0.
- Spectator (stable frames + lazer hub), including the lazer
  spectator-hub replay upload transport.
- Further stable coverage: score submission once an audited
  Rijndael-256-CBC implementation exists, tournament client.
- Nagoya Credits economy (`nagoya-economy`) — only after core stability.
