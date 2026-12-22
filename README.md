# oss! / Nagoya

**Nagoya** is an independent, open-source, Rust-based server compatible with
osu!stable and osu!lazer — the server engine of the **oss!** project.
Nagoya is an interoperability server, not a replacement for the game client.

- Status: **v0.5.0 verification branch (`verify/v0.5.0`) — Lazer In-App
  Experience** (2026-12-21; based on `feat/v0.5.0-in-app`): actual
  osu!lazer verified dashboard/online presence, own/empty/ruleset
  profiles (after fixing the trailing-slash route, `profile_order` and
  real score counts), user search, Best/Firsts/Recent/Pinned listings +
  pagination, performance/score rankings + open profile, score
  tooltip/results details, F1 replay download → `ReplayPlayer`,
  favourite/unfavourite + `s=favourites` search + restart persistence,
  and local provider/discovery/search/details plus live provider-chain
  fallback/bounds/checksum checks. Regression re-verified on the
  actual clients: Stable social suite + score **245**, Lazer gameplay
  score **242** + SignalR replay upload, cross-client chat/presence/
  shared auto-read state and server restart recovery. Disclosed gaps:
  score pin/unpin UI **BLOCKED** (absent in pinned client; owner API +
  profile Pinned rendering verified), `include_fails` actual rendering
  **NOT TESTED**, rankings page control absent upstream,
  `GET /api/v2/scores/{id}` not called by the client. Full matrix:
  [v0.5.0-in-app.md](docs/verification/v0.5.0-in-app.md); details and
  earlier v0.4.3 evidence:
  [actual-client verification report](docs/verification/actual-client-report.md).
- Previous status: **v0.4.3 — Gameplay Completion & Operational
  Hardening** (2026-12-20/21; feature branch already merged into `main`):
  stable score submission through the isolated Bouncy Castle
  Rijndael-256 provider and lazer spectator-hub replay upload/retrieval
  were actual-client verified (Stable 235/236/239; Lazer 237/238),
  two simultaneous actual clients, shared presence/chat/read state,
  user lookup, restart recovery and legacy-provider failure/recovery.
  Original diagnostic skin fixture comparison is in
  [client-skin-conformance.md](docs/verification/client-skin-conformance.md)
  (audio F05 BLOCKED/NOT TESTED; mania F06 actual gameplay NOT TESTED).
  Rust-first-not-Rust-only policy is recorded in AGENTS.md §5 / ADR-0005
  with ADRs 0013–0014.
- Previous status: **v0.4.2 — macOS Stable laboratory & interoperability**
  (2026-12-20): the full lazer chain (login → beatmap selection →
  gameplay → score submission → personal best → leaderboard) remains
  **verified with the actual osu!lazer client**, with server-side
  judgement-weight accuracy recomputation, PostgreSQL-backed score
  tokens surviving restarts, replay storage + honest download endpoint,
  ranking recalculation and persistent chat mark-as-read. Actual
  **osu!stable is now actual-client verified on macOS** (Apple M5,
  Whisky 4.8.11 / Wine 11.19) for login success/failure, session,
  polling/PING-PONG, stats/presence, channel discovery/auto-join/join/
  part, friends list/add/remove, client-authored public/PM chat,
  peer→client chat and status updates, explicit logout/re-login,
  server-restart recovery, stable web endpoints (`bancho_connect.php`,
  `osu-getfriends.php`, `osu-getbeatmapinfo.php`,
  `osu-osz2-getscores.php`), synthetic beatmap import/metadata,
  lab-seeded Stable leaderboard retrieval, gameplay rendering,
  mouse + keyboard play and results screens using the isolated
  `tools/osu-stable-opener-macos/` and `tools/client-lab/macos/`
  laboratory. Known disclosed limits: audible audio is NOT TESTED
  (manual listening), stable score submission is BLOCKED on
  Rijndael-256/ADR-0005, and non-core observed web endpoints answer
  honest 404s. Evidence and details:
  [actual-client verification report](docs/verification/actual-client-report.md),
  [macOS environment report](docs/verification/macos-stable-environment.md),
  [compatibility matrix](docs/compatibility.md), [roadmap](docs/roadmap.md)
  and ADR-0012.
- License: AGPL-3.0-only (see `LICENSE`)
- Reference instance: nagoya.mzww.net

## Design goals

- osu!stable compatibility through the Bancho protocol.
- osu!lazer compatibility through its documented client-server interfaces.
- Shared accounts, presence, friends, chat and multiplayer infrastructure.
- Standard performance point calculations (rosu-pp), with dedicated Vanilla,
  Relax and Autopilot leaderboards where supported.
- Official beatmap identifiers and ranking statuses.
- Independent player accounts, scores, replays and rankings.
- Low resource consumption and straightforward self-hosting.

## Repository layout

```text
crates/            Rust workspace crates (see docs/architecture.md)
migrations/        PostgreSQL migrations (SQLx)
tests/             conformance, integration tests and fixtures
docs/              architecture, protocol evidence, ADRs, compatibility matrix
references/        git-ignored reference checkouts (never committed)
```

## Quick start

```sh
cargo build --workspace --release
cargo test --workspace --all-features

# Create a development account (prompts for the credential with hidden
# input), then run (both gateways on one port):
./target/release/nagoya create-user --username dev
./target/release/nagoya run            # listens on 127.0.0.1:8080
```

- osu!stable Bancho endpoint: `POST /` (HTTP transport)
- osu!lazer endpoints: `POST /oauth/token`, `GET /api/v2/me[/{ruleset}]`,
  `GET /api/v2/users/lookup/?ids[]=…` (presence/user resolution, v0.4.3),
  `GET /api/v2/notifications` + notifications WebSocket
  (`/api/v2/notifications/ws`, realtime chat — **verified with the actual
  client**), `POST /api/v2/chat/ack`,
  beatmap discovery (`GET /api/v2/beatmapsets/search`,
  `GET /api/v2/beatmapsets/{id}`, `.osz` download,
  `GET /api/v2/beatmaps/lookup`) and leaderboards
  (`GET /api/v2/beatmaps/{id}/scores`) — **verified with the actual
  client** (v0.4.0),
  `POST /api/v2/beatmaps/{id}/solo/scores`,
  `PUT /api/v2/beatmaps/{id}/solo/scores/{token}` (score lifecycle —
  **verified end-to-end with the actual client**, v0.4.0; v0.4.1 adds
  server-side accuracy recomputation and persistent, restart-safe
  tokens), `GET /api/v2/scores/{id}/download` (replay download,
  v0.4.1), chat mark-as-read
  (`PUT /api/v2/chat/channels/{id}/mark-as-read/{message}`, v0.4.1),
  SignalR metadata hub (`POST /signalr/metadata/negotiate` +
  WebSocket transport, presence/status contracts — actual-client
  verified connection, v0.4.0), honest empty `GET /api/v2/news`,
  chat channels/messages/updates, friends and blocks (v0.3.0 social layer:
  `GET/POST /api/v2/chat/channels…`, `POST /api/v2/chat/new`,
  `GET /api/v2/chat/updates`, `GET/POST /api/v2/friends`,
  `GET/POST /api/v2/blocks`),
  in-app experience endpoints (v0.5.0, **actual-client verified** on
  `verify/v0.5.0`:
  `GET /api/v2/users/{user}/{mode?}` profiles,
  `GET /api/v2/search?mode=user`,
  `GET /api/v2/users/{user}/scores/{best|recent|firsts|pinned}`,
  `GET /api/v2/rankings/{mode}/{performance|score}`,
  `GET /api/v2/scores/{id}` details (integration/direct HTTP; client
  renders inline details),
  `PUT/DELETE /api/v2/score-pins/{id}` (API/profile reflection verified;
  client pin UI BLOCKED),
  `POST /api/v2/beatmapsets/{id}/favourites` +
  `GET /api/v2/me/beatmapset-favourites`, honest empty
  `GET /api/v2/rooms`; capability matrix:
  `docs/research/lazer/in-app-audit.md`, verification matrix:
  `docs/verification/v0.5.0-in-app.md`)
- Shared social layer (v0.3.0): persistent friends, blocks, mutes,
  public/private channels, direct messages, reports and auditable
  moderation — one `nagoya-social` service consumed by both gateways
  (docs/protocol/chat.md, ADR-0008)

Credentials are never passed on the command line in the documented flow:
`create-user` prompts with hidden terminal input; scripted provisioning
may use the `NAGOYA_CREDENTIAL` environment variable. See
[docs/development.md](docs/development.md) for full development setup,
configuration and curl examples, including the optional PostgreSQL
integration tests. Current compatibility status and honest limitations:
[docs/compatibility.md](docs/compatibility.md).

## Tools

- `tools/osu-stable-opener/` — Rust launcher for the actual osu!stable
  client under Linux/Wine: preflight checks, exact-name stale process
  cleanup, config backup/recovery, updater monitoring, structured launch
  logging (preserved unchanged; see its [README](tools/osu-stable-opener/README.md)).
- `tools/osu-stable-opener-macos/` — isolated macOS runtime manager and
  safe launcher for actual osu!stable: pinned Whisky Wine engine
  acquisition/selection, isolated prefix, Apple Silicon/Rosetta checks,
  config backup/recovery, stale `.require_update` cleanup, modal-aware
  readiness, endpoint profiles, redacted structured logs, and
  `setup/doctor/launch/status/stop/repair/logs/reset` commands (see its
  [README](tools/osu-stable-opener-macos/README.md)).
- `tools/legacy-crypto-provider/` — isolated Bouncy Castle C# 2.6.2
  NativeAOT helper for legacy Rijndael-256-CBC decryption (optional
  deployment via `NAGOYA_RIJNDAEL_PROVIDER`; no network/DB access,
  bounded stdin/stdout protocol; see its README).
- `tools/client-lab/` — interoperability laboratory: Linux scripts
  (TLS proxy, client build/launch, account provisioning, XTEST input
  stack/manual player) plus the native
  [`macos/` laboratory](tools/client-lab/macos/README.md) (PostgreSQL/
  Nagoya orchestrator, observability TLS proxy with Bancho packet
  decoding/redaction/fixtures, native window/OCR/screenshot/input helper,
  modal acknowledgment evidence, experiment manifests/classification,
  repeated cold-launch qualification, network audit distinguishing
  official updater/asset traffic from lab Bancho traffic). Runtime
  artifacts and credentials live in the git-ignored `work/` directory
  and are provided via environment variables or generated local secret
  files, never tracked.

## Documentation

- [docs/self-hosting.md](docs/self-hosting.md) — installation and
  self-hosting guide
- [docs/verification/macos-stable-environment.md](docs/verification/macos-stable-environment.md) —
  macOS Stable runtime/laboratory environment investigation and sources
- [CONTRIBUTING.md](CONTRIBUTING.md) — how to contribute
- [docs/references.md](docs/references.md) — pinned reference manifest
- [docs/architecture.md](docs/architecture.md) — crate boundaries and data flow
- [docs/compatibility.md](docs/compatibility.md) — compatibility matrix with evidence levels
- [docs/protocol/](docs/protocol/) — protocol specifications with citations
  (including [chat.md](docs/protocol/chat.md), the v0.3.0 social contracts)
- [docs/security.md](docs/security.md) — authentication and security model
- [docs/adr/](docs/adr/) — architectural decision records
- [docs/verification/actual-client-report.md](docs/verification/actual-client-report.md) —
  actual-client verification results (PASS/FAIL/BLOCKED/NOT TESTED)

## Legal

Nagoya is an independent interoperability project. It is not affiliated with
ppy Pty Ltd. No copyrighted beatmaps, music, skins or branding are
redistributed. Reference repositories are used as evidence only and are
never committed here.


## Client foundation (feat/client-playable-foundation)

An original playable desktop client lives in `crates/nagoya-client`:

```sh
cargo run -p nagoya-client -- play
cargo run -p nagoya-client -- selftest
cargo run -p nagoya-client -- capture --screen gameplay --out target/captures/gameplay.png
cargo run -p nagoya-client -- import <file.osz|file.osu|folder|file.osk> [--data-dir <dir>]
```

Local data defaults to `~/.nagoya-client` (override with `--data-dir` or
`NAGOYA_CLIENT_DATA_DIR`). The client generates its original diagnostic
beatmap/audio and default skin locally; no proprietary assets are bundled.
See `docs/verification/client-playable-foundation.md` for delivered
functionality, measured evidence, and explicit limitations.
