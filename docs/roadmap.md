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

## Later milestones (not part of v0.1.0)

- Bancho TCP transport (port 13381-style listener).
- Chat channels and private messaging.
- Multiplayer rooms (stable protocol) and lazer SignalR hubs.
- Spectator (stable frames + lazer hub).
- Score submission, replay storage, `rosu-pp` performance calculation
  (`nagoya-performance`), ranking categories (`nagoya-ranking`).
- Beatmap metadata provider (`nagoya-beatmaps`) with official API sync.
- Nagoya Credits economy (`nagoya-economy`) — only after core stability.
