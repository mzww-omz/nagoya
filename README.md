# oss! / Nagoya

**Nagoya** is an independent, open-source, Rust-based server compatible with
osu!stable and osu!lazer — the server engine of the **oss!** project.
Nagoya is an interoperability server, not a replacement for the game client.

- Status: **v0.4.1 — gameplay integrity & reliability**: the full chain
  (login → beatmap selection → gameplay → score submission → personal
  best → leaderboard) is **verified with the actual osu!lazer client**,
  now with server-side judgement-weight accuracy recomputation,
  PostgreSQL-backed score tokens that survive restarts (verified live),
  replay storage infrastructure with an honest download endpoint,
  ranking recalculation tooling, and persistent chat mark-as-read
  (see [docs/roadmap.md](docs/roadmap.md) and the
  [actual-client verification report](docs/verification/actual-client-report.md)).
  osu!stable remains synthetic-client verified only (GUI login
  environmentally blocked).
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
  `GET/POST /api/v2/blocks`)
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
  client under Wine: preflight checks, exact-name stale process cleanup,
  config backup/recovery, updater monitoring, structured launch logging
  (see its [README](tools/osu-stable-opener/README.md)).
- `tools/client-lab/` — the interoperability laboratory scripts
  (TLS proxy, client build/launch, account provisioning, XTEST input
  stack and manual player for actual-client verification). Runtime
  artifacts and credentials live in the git-ignored `work/` directory
  and are provided via environment variables, never tracked.

## Documentation

- [docs/self-hosting.md](docs/self-hosting.md) — installation and
  self-hosting guide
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
