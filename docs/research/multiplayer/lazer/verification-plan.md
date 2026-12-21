# Verification plan — multiplayer, playlist and spectator interoperability

Evidence levels and definitions follow ADR-0006 (`docs/compatibility.md`):
NOT INVESTIGATED → INVESTIGATED → IMPLEMENTED → UNIT TESTED →
INTEGRATION TESTED → ACTUAL CLIENT VERIFIED. Actual-client outcomes are
recorded separately using **PASS / FAIL / BLOCKED / NOT TESTED** in
`docs/verification/actual-client-report.md`; laboratory failures caused by
environment are BLOCKED, not FAIL.

This plan verifies future implementation; no production code is modified
on the research branch. Every row must have recorded evidence before a
compatibility claim.

## 1. Fixture and codec unit tests (new implementation)

Use committed original fixtures (`fixtures/*.json`) and independent
property tests (AGENTS.md §6; `tests/README.md` fixture policy):

1. **Golden encode/decode**: every fixture payload/framed hex round-trips
   through the Rust codec byte-for-byte (`payload_hex`, `framed_hex`,
   handshake bytes, invoke/completion/callback envelopes). Decode JSON
   logical shape matches fixture `decoded_shape`.
2. **Union coverage**: all union keys for `MatchRoomState`,
   `MatchUserState`, `MatchUserRequest`, `MatchServerEvent`,
   `MultiplayerCountdown`, `MatchmakingQueueStatus`; nested unions
   (MatchEvent → CountdownStarted → MatchStartCountdown,
   MatchmakingStageCountdown, RankedPlayStageCountdown, TournamentCountdown).
3. **Primitive encoding**: TimeSpan Int64 ticks (zero/negative/max),
   DateTimeOffset `[timestamp ext(-1) 4/8/96, offsetMinutes]` including
   negative/nonzero offsets, Guid 36-char parser, floats f32 vs f64,
   nullable fields (nil vs present), sparse StandardMatchRoomState nil key0,
   map keys integer HitResult and Unicode/UTF-8 strings.
4. **Malformed input**: truncated arrays, wrong types, overlong/unknown
   union keys, unknown message type, bad VarInt/noncanonical varint,
   oversized message/collection/string/depth, trailing bytes, invalid
   UTF-8, timestamp extension with wrong length/type payloads, valid
   arbitrary extension rejected, duplicate map keys (reject or defined
   policy), huge array lengths before allocation. Every malformed case
   returns typed error without panic/OOM; use `proptest` or deterministic
   fuzz corpus plus bounded fuzz run.
5. **APIMod.Settings**: empty settings `[]`, nil/map compatibility if
   accepted, non-empty pair-sequence behavior guarded by unresolved
   question; tests must assert chosen fail-closed behavior until a real
   capture proves layout.
6. **Limits**: encode rejects message > max, decode enforces configured
   bounds; fixture generator (`fixtures/derive_fixtures.py`) is stdlib
   only and self-verifies; do not derive goldens from implementation
   encoder under test (fixtures were independently generated from spec).

## 2. Domain and state machine unit tests

Test `nagoya-multiplayer` (or equivalent) without transport/storage:

- **Room states**: all transitions Open/WaitingForLoad/Playing/Closed,
  illegal errors, DB status mapping; last user leave → disband vs
  tournament 30 min end date; background expiry; join on ended room;
  clear end date on join.
- **User state**: exhaustive matrix of each old/new state for Player and
  Referee; exact allowed/throws/no-op race guards; expired item Ready
  rejection; Spectating from Idle/Ready, referee restrictions; Results
  transition server-only; Idle from gameplay throws on client path but
  server internal abort succeeds.
- **Permissions**: host vs referee vs player for transfer/kick/settings/
  start/abort/countdown/stop/invite/playlist add/edit/remove; non-host
  errors; kick self/referee; invite blocked/PM/restricted; transfer
  nonexistent user; host migration ordering.
- **Settings**: name filter/length, match type invalid, max participants
  bounds vs current users, server-owned PlaylistItemId, queue mode
  reorder/duplicate when all expired, slots resize, TeamVersus team
  assignment/balance/lock, style/mod reset on change, auto-start behavior.
- **Playlist**: add/edit/remove validation matrix (beatmap missing/
  checksum mismatch/ruleset invalid/playmode mismatch/freestyle allowed
  mods/invalid mods/free mod settings/limits/ownership/expired/score token
  presence/current item state); queue order algorithms (HostOnly,
  AllPlayers, AllPlayersRoundRobin with 2–3 owners and partial sets,
  first-set tie-breaking); current item selection; host-only duplicate;
  event ordering assertions for add/edit/remove/advance.
- **Countdowns**: start/stop/exclusive-same-type/system restrictions/auto
  start prohibition/finish continuation/cancel callback/ID monotonicity/
  snapshot remaining clamp; shutdown countdown.
- **Lifecycle**: start preconditions/discrepancies; load timeout abort
  (Loaded forced vs WaitingForLoad aborted); normal completion; abort match/
  gameplay; skip intro threshold/ties/reset/double broadcast quirk; event
  ordering sequence tests.
- **Playlist/score rules**: token validation (freestyle/attempt limits/
  expired/played/checksum/ruleset), score submit validation, idempotency,
  mods required/allowed, rank/passed/approved decision, aggregate/high
  score updates/ties/rank.
- **Matchmaking/ranked play** (if implemented): stage transitions,
  timeouts/short-circuits, selection validation, card hand operations,
  damage/winner/round/end conditions, state pruning on leave.
- **Model checking**: optional small-state exhaustive BFS/proptest over
  Room+User+Playlist invariants (no duplicate user, host in Users unless
  matchmaking, playlist order unique for active items, non-empty playlist
  for standard room, no expired active order assumptions).

## 3. Storage adapter tests

- **In-memory and PostgreSQL parity** for every repository method with
  the required gates (`NAGOYA_TEST_DATABASE_URL`; skip cleanly otherwise):
  room CRUD/settings full fields (including auto start/auto skip),
  participant/host persistence, playlist ordering/expiry/play_at,
  event log ordering/pagination, score links/high score aggregates,
  token association/idempotency concurrency.
- **Transaction/rollback tests**: room creation failure rolls back
  channel/playlist; settings update failure rolls back memory/DB; score
  submit token lock under concurrency (two simultaneous PUTs → one score,
  same returned id); playlist remove with concurrent token creation fails
  closed; host migration and leave atomicity.
- **Migrations**: apply from empty and previous schema on disposable PG
  database; verify constraints/indices/foreign keys; no real production
  data.
- **Restart/recovery tests**: create room/playlist/scores; restart
  service; verify snapshot/room load restores all settings/playlist/host
  as designed and loses only documented ephemeral state; score tokens
  survive; replay attachment survives; spectator ephemeral sessions are
  cleared and old watchers receive finish/ended events or are closed
  cleanly.

## 4. HTTP REST integration tests (live server, synthetic client)

Use `crates/nagoya-lazer-gateway/tests/*` pattern with real HTTP router
and storage; matrix per endpoint in `rest-api.md`:

1. Auth 401/403 and public access; restricted/clean-record permissions.
2. `GET /rooms` filters: category realtime vs playlists vs ranked-play,
   modes active/ended/participated/owned, status idle/playing, sort,
   season_id, limit clamp, discussion of unsupported filters.
3. `POST /rooms`: all optional fields, duration/ends_at/grace, max
   attempts, max participants, playlist limits, invalid beatmaps/mods,
   freestyle mod restriction, password persistence/has_password, host
   allowance, preconditions; response includes transformer fields; error
   bodies `{error}` and statuses.
4. `GET /rooms/{id}`/latest/404; show includes playlist/user score;
   restricted visibility rules; no fabricated fields.
5. `DELETE /rooms/{id}` owner/403/grace period/realtime 422/204.
6. Join/part: self-only 403, wrong password error shape, password-less
   room accepts, join adds chat channel member, part leaves, 204.
7. Leaderboard: limits, aggregates, tie behavior, restricted users
   excluded, user_score auth optional.
8. Events: realtime only, pagination after/before/limit ordering, event
   payload includes events/playlist items/details/scores/users/beatmaps,
   DB event logs match action ordering.
9. Playlist scores: index sort/cursor/limit/total/user_score; show user
   score; detail `scores_around`; permissions; 404 paths.
10. Score token + submit: full flow; each validation error; idempotent
    retry; concurrent submit; room time grace 5 min; beatmap approval
    ranked flag; failed play rank F; modify required/allowed mods;
    freestyle beatmapset constraint; max attempts boundaries; no zero/
    empty hits accepted from client path (server still validates).
11. Metadata room watch integration: subscribe playlist room, submit score,
    receive stats/score-set event with NewRank; non-playlist room behavior
    documented; disconnect cleanup.

## 5. SignalR wire integration tests (live server, synthetic MessagePack client)

Reuse/extend existing Nagoya SignalR test harness (raw WebSocket +
handshake, `nagoya-signalr` protocol helpers) to exercise:

1. **Negotiate/auth**: unknown hub 404 (until implemented), missing/bad
   token 401, wrong hub token reuse rejected, single-use token, headers
   `X-Osu-Version-Hash`/`X-Client-Session-ID` behavior, protocol
   negotiation only MessagePack, handshake malformed/error, oversized
   handshake/message, keepalive ping and timeout.
2. **Connection uniqueness**: same client session reconnect replaces
   connection; different client session receives `DisconnectRequested` on
   old connection across hubs; superseded connection invocations rejected;
   clean vs unclean disconnect state cleanup; concurrent sessions limited.
3. **Multiplayer method matrix**: invoke every method with happy path,
   minimal/min/max values, invalid enum/null/type/unjoined/not-host/
   restricted/wrong password/not eligible; verify completion kind/error
   and exact observable side effects/broadcasts/referee shadow (if
   implemented) and snapshot payload matches schema codec.
4. **Event ordering**: assert sequence of callbacks for join (snapshot vs
   pending events), leave/host migration, settings, playlist add/edit/
   remove, start/match/load/play/finish/abort, skip vote. Collect events
   with monotonic test clock; compare to expected ordering lists. Include
   two/three clients to verify group vs direct delivery and unauthorized
   client isolation (no cross-room leaks).
5. **State machine end-to-end**: create room with one host and two
   clients, edit settings, add playlist items (host 50 limit/guest 3
   limit), change queue modes, ready/unready, load (`Loaded`/
   `ReadyForGameplay`), start, skip vote, finish with score upload and
   results, next item advance/expire/host-only duplicate, host leave
   migration, kick/ban, disconnect/leave cleanup/disband, tournament
   grace (config/time acceleration).
6. **Legacy/edge**: `JoinRoom(roomId)` and `JoinRoomWithPassword(roomId,
   "")` equivalence, JSON/unknown hub methods error, non-contiguous
   MessagePack decode, `MatchUserRequest` invalid subtype, repeated stop
   countdown, duplicate ready/idle races, `Delete` style invalid payloads.
7. **Spectator**: Begin/Send/End V2 happy path, token ownership/unknown/
   mismatch errors, null token session, max 2 tokens/oldest processing,
   multiple sessions per connection cap, frame limits/oversized bundle,
   malformed header/frame, End final states Passed/Failed/Quit/Paused
   conversion, buffer expiry using accelerated clock, score upload wait
   race/idempotent retry, replay attach/has_replay/download endpoint,
   `UserScoreProcessed` delivery, `UserBeganPlaying`/`UserFinishedPlaying`/
   `UserSentFrames` broadcast to watchers, `StartWatchingUser` permission/
   block/restricted/current-state replay/username missing edge,
   `EndWatchingUser`, disconnect cleanup watchers, tokenless frames.
8. **Metadata room watch**: Begin/End stats return shape/values, score-set
   notifications and NewRank semantics, subscription cleanup on
   disconnect, playlist-only gating.
9. **Matchmaking/ranked play (if phase shipped)**: mock pool/queue
   timings (use configurable short timers), lobby/queue events, accept/
   decline/duel, room ready/join/password, stage machines, card replay/
   discard/play, timeout/abandon, results.
10. **Server shutdown**: broadcast `ServerShuttingDown`, room shutdown
    countdown event, new creation/join error `"Server is shutting down."`,
    client retry-once behavior simulation, graceful drain of active
    score uploads, connection close.

## 6. Concurrency, soak and security tests

- Concurrent joins/leaves/host transfers/settings/edits with barriers;
  deterministic invariants; no deadlocks/timeouts; outbox ordering;
  bounded outbox drop metrics.
- Concurrent score token creation/submit and replay upload/download;
  duplicate token race; room score index consistency; replay attachment
  exactly once.
- Soak: sustained frames from N players to M watchers to verify memory/CPU
  bounds, backpressure/drop behavior, connection churn, server restart
  mid-session, room cleanup. Use existing `tools/client-lab/scripts/
  soak_test.py` style but add multiplayer case; record limits.
- Security: token forgery/expired/revoked, cross-user token/room access,
  password timing/constant-time compare, injection/oversized strings,
  restricted/blocked/PM prefs, rate limits, malformed MessagePack bombs,
  no secrets in logs/errors/fixtures, output redaction.

## 7. Actual-client laboratory verification (osu!lazer)

Environment: macOS lab per `docs/manual-verification.md` with pinned
Lazer client build and local endpoint override; authorized synthetic
beatmaps only; no proprietary assets committed. Record timestamped logs,
proxy capture summary (no tokens/passwords), screenshots, DB facts and
classification per step. Run with two Lazer clients (and optional Stable
peer for chat/presence regression if relevant).

Suggested procedures and expected classifications (initial run, before
implementation, must be NOT TESTED):

| # | Scenario | Pass criterion | Initial status |
|---|---|---|---|
| 1 | Lazer login + endpoint config + presence | hub connections established; no 404/error storm | NOT TESTED for multiplayer; metadata connection actual-client verified historically [L] |
| 2 | Realtime lobby discovery | client loads room list from `GET /api/v2/rooms?category=realtime`; room renders | NOT TESTED |
| 3 | Create room (host) | client enters room via SignalR CreateRoom; settings/playlist/host correct; other client sees room in lobby | NOT TESTED |
| 4 | Join room | second client joins via hub; both see users/host/settings; password error shown on wrong password | NOT TESTED |
| 5 | Settings/playlist editing | host changes name/type/queue/max participants; guest adds allowed item up to limit; updates/events render; host-only restrictions | NOT TESTED |
| 6 | Ready/unready + host start | host/guest ready states shown; host countdown/start begins loading both clients | NOT TESTED |
| 7 | Load/play/timeout/abort | both load and play synthetic map; results/order; test abort match, abort gameplay, load timeout classification (use synthetic/fake latency control) | NOT TESTED |
| 8 | Score submission/results | both submit via room playlist score endpoints; results screen shows scores; `has_replay` after EndPlaySession; leaderboard/room score view | NOT TESTED |
| 9 | Host transfer/migration | explicit transfer and host leave/kick; new host enforced services; room continues | NOT TESTED |
| 10 | Playlist advance/expiry/host-only duplicate/freestyle mods/styles | next map selected; expired history/order/current item sync; style/mod resets visible | NOT TESTED |
| 11 | Skip intro vote | majority threshold triggers skip for playing clients; vote state UI resets next match | NOT TESTED |
| 12 | Disconnect/reconnect | drop one client network; server cleans state/others see leave; rejoin works; server restart reconnect; no duplicate sessions | NOT TESTED |
| 13 | Live spectating | third client in room sets Spectating and uses `/spectator StartWatchingUser`; sees live frames during active match; permissions/blocked behavior; stop watching | NOT TESTED |
| 14 | Matchmaking quick play | two clients queue/invite/accept/match room ready/join/stages/play/results (requires pools configured) | NOT TESTED |
| 15 | Ranked play | pool/card flow/round/damage/results/rating (requires pools) | NOT TESTED |
| 16 | Referee/tournament (optional) | JSON referee client create/join/ban/events (separate scope) | NOT TESTED |

Laboratory rules from AGENTS.md §11:

- Verify environment first (server reachable, auth works, synthetic
  beatmaps local, proxy/logging healthy); isolate one variable per run;
  no uncontrolled retries; clean up stale processes; classify
  environment failures as BLOCKED with evidence.
- Do not fabricate traffic or results; if client cannot reach lab
  endpoint (locked display, build unavailable), record BLOCKED/NOT TESTED.
- After actual run, update `docs/verification/actual-client-report.md`,
  `docs/protocol/lazer.md`, `docs/compatibility.md` and evidence rows in
  this research tree only after implementation exists.

## 8. Required quality gates before completion (future implementation)

From AGENTS.md §7 / `.github/workflows/ci.yml`:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
cargo build --workspace --release
NAGOYA_TEST_DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55432/nagoya_test \
  cargo test -p nagoya-storage --all-features
```

Additional protocol conformance suites: codec golden/malformed/property
tests in gateway/tests; synthetic SignalR/HTTP integration suite;
PostgreSQL integration; soak/security checks. Do not claim PASS from
synthetic tests alone; report evidence level precisely.

## 9. Traceability checklist per contract

For every method/endpoint/event in `rest-api.md` and
`signalr-contracts.md`, verify at least:

- [ ] schema codec test with fixture/malformed
- [ ] domain state/permission test
- [ ] storage round-trip (if persisted)
- [ ] HTTP/SignalR integration with real boundary
- [ ] event ordering assertion
- [ ] auth/security negative test
- [ ] actual-client step or explicit NOT TESTED/BLOCKED record
- [ ] open question resolved or documented as divergence
