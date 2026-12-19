# Compatibility matrix

Evidence levels (ADR-0006) — a feature is exactly one of:

1. **Not investigated**
2. **Investigated** (evidence gathered and cited)
3. **Implemented**
4. **Unit-tested**
5. **Integration-tested** (synthetic client against a running server)
6. **Verified with an actual client** (osu!stable / osu!lazer binary)

Evidence sources: **primary** (ppy repositories), **community-verified**
(independent community implementations, cross-checked), **assumed**
(not allowed for implemented behavior).

> **Honest status: nothing in this matrix has been verified with an actual
> osu! client.** All verification used synthetic Rust clients speaking the
> documented protocols. See "Known limitations" below and
> [manual-verification.md](manual-verification.md) for the reproducible
> procedures required before any level-6 claim.

## osu!stable (Bancho)

All stable-protocol evidence is **community-verified** (bancho.py @
`f10c03a3`; the stable client and official Bancho are closed-source).

| Feature | Evidence | Level | Notes |
|---|---|---|---|
| Packet framing, primitives, strings | community | Unit-tested | Golden fixtures hand-derived; proptest; fuzz harness |
| HTTP transport (POST /, cho-token, osu-token) | community | Integration-tested | ADR-0004; raw TCP transport **not implemented** |
| Login request parsing | community | Integration-tested | Body format + version string mirror the reference |
| Login success sequence | community | Integration-tested | Protocol version → login reply → privileges → notification → channels → menu icon → friends → silence → presence/stats |
| Login failure codes (-1, -2) | community | Integration-tested | -1 wrong credentials/malformed; -2 old client (config-gated) |
| Session polling, multi-packet bodies | community | Integration-tested | In-order processing; 400 on malformed |
| Unknown token → notification + restart | community | Integration-tested | Reference behavior |
| Ping/Pong | community | Integration-tested | Byte-exact over live HTTP |
| Status updates (CHANGE_ACTION) | community | Integration-tested | Incl. Relax/Autopilot mode-byte semantics |
| Presence broadcast to other users | community | Integration-tested | Via bounded domain event outboxes |
| User stats/presence requests (85/97/98) | community | Integration-tested | |
| Logout (client 2, server 12) | community | Integration-tested | Session revoked; UserLeft broadcast |
| Channel join (63) | community | Implemented | Partial: confirms configured channels; no membership tracking |
| Channel info/auto-join at login (65/67/89) | community | Integration-tested | Player count is an online-count approximation |
| Chat messages (1/25, server 7) | community | Implemented (codec) | **Not delivered** by the gateway in v0.1.0 |
| Friends list (72, 73/74) | community | Implemented (codec) | Sent empty; add/remove not persisted in v0.1.0 |
| Privileges packet (71) | community | Integration-tested | Nagoya sends actual privileges; reference ORs SUPPORTER (documented difference) |
| Multiplayer packets (26–61, 70–91…) | community | Investigated | Registry documented; not implemented |
| Spectator packets (13–18, 42/43) | community | Investigated | Not implemented |
| Score submission (`/web/osu-submit-modular-selector.php`) | community | Investigated (blocked) | v0.2.0: contract documented in docs/protocol/score-submission.md; endpoint NOT implemented — no audited Rijndael-256 crate exists and ADR-0005 prohibits hand-rolling crypto |
| Stable-format submissions via core ScoreService | community | Integration-tested | v0.2.0: legacy bitmasks, online-checksum idempotency keys, full lifecycle verified at service level |
| Raw TCP transport (port 13381-style) | — | Not investigated | Future milestone; necessity not established by protocol evidence |
| Tournament client | community | Not investigated | |

## osu!lazer

Evidence is **primary** (ppy/osu @ `88a1332`, ppy/osu-web @ `110e9d0`,
ppy/osu-server-spectator @ `69129dd`).

| Feature | Evidence | Level | Notes |
|---|---|---|---|
| OAuth2 password grant | primary | Integration-tested | Form params + JSON shape per OAuth.cs |
| OAuth2 refresh token grant | primary | Integration-tested | Rotation; old tokens revoked |
| OAuth error shape | primary | Integration-tested | error/message/hint |
| `GET /api/v2/me/{ruleset?}` | primary | Integration-tested | APIMe field subset; gaps documented |
| Bearer auth + 401 shape | primary | Integration-tested | |
| Credential kind enforcement | primary+community | Integration-tested | Stable-MD5 accounts cannot use password grant |
| OAuth client validation (registry, secrets, grant allowlists) | primary (OAuth2) | Integration-tested | v0.2.0: operator-issued clients; open development mode without a registry (warned) |
| Refresh-token rotation + concurrent-reuse detection | primary (OAuth2 BCP) | Integration-tested | v0.2.0: compare-and-swap rotation; reuse revokes the session |
| Solo score token creation (`POST …/solo/scores`) | primary | Integration-tested | v0.2.0: exact checksum + ruleset match (stricter than osu-web converts) |
| Solo score submission (`PUT …/solo/scores/{token}`) | primary | Integration-tested | v0.2.0: JSON subset, server-derived identity, idempotent replays, server pp |
| Score validation states (competitive / unranked / rejected) | primary+community | Unit-tested | v0.2.0: nagoya-scoring; unverified accuracy is never competitive |
| Performance calculation (rosu-pp 4.0.1, pinned) | primary (rosu-pp) | Unit-tested | v0.2.0: all four rulesets; pinned regression values on synthetic maps; differential any-mode vs mode-specific paths |
| Beatmap metadata provider (official API v2) | primary | Unit-tested | v0.2.0: checksum lookup, status sync, caching, rate limit/retry; live use requires operator credentials |
| Leaderboards / personal bests / global ranking / statistics | community (bancho.py formulas) | Integration-tested | v0.2.0: per (ruleset, category, partition); deterministic ordering; paginated |
| Relax/Autopilot categories | community | Integration-tested | v0.2.0: separate partitions, score-ordered (no pp model exists) |
| Stable/Lazer ranking partitions | — (policy, ADR-0007) | Integration-tested | v0.2.0: separate until semantics are demonstrably comparable |
| Remaining API v2 surface | primary | Investigated | Not implemented |
| SignalR hubs (/spectator, /multiplayer, /metadata, /referee) | primary | Investigated | Documented in docs/protocol/lazer.md; not implemented |
| Replay upload (SignalR spectator) | primary | Investigated | Not implemented; `has_replay` always false |
| Client version checks | primary | Investigated | osu-server-spectator `CLIENT_CHECK_VERSION`; not implemented |

## Shared / crossplay

| Feature | Level | Notes |
|---|---|---|
| Shared accounts | Integration-tested | One storage, two credential kinds (ADR-0005) |
| Shared sessions | Integration-tested | Same session service for both gateways |
| Shared presence | Integration-tested | Lazer login marks presence; stable clients see it |
| Unified competitive leaderboards | Not implemented (policy) | v0.2.0: separate Stable/Lazer partitions (ADR-0007) until scoring semantics are demonstrably comparable |
| Shared score lifecycle (both gateways → one ScoreService) | — | Integration-tested | v0.2.0: gateways normalize to one submission domain |

## Known limitations (v0.2.0)

1. **No actual-client verification.** Everything above is synthetic-client
   tested. Real osu!stable/lazer connectivity is unverified; see
   [manual-verification.md](manual-verification.md) for the procedures
   required before any level-6 claim.
2. Stable evidence is community-sourced; packet layouts could differ from
   current official Bancho behavior in unverified ways.
3. **Stable score submission endpoint is not implemented** — blocked on an
   audited Rijndael-256 implementation (docs/protocol/score-submission.md).
   Stable-format submissions are verified at the service level instead.
4. Lazer osu! scores with slider-tick statistics are recorded with
   client-reported accuracy and are **not competitive** until lazer
   judgement-weight accuracy recomputation is implemented (ADR-0007).
5. Relax/Autopilot rankings are score-ordered (no performance model
   exists); they never receive pp.
6. Stable and lazer rankings are separate partitions (ADR-0007).
7. Pending lazer score tokens are in-memory (single-instance; lost on
   restart).
8. Replay upload (lazer SignalR spectator, stable replay storage) is not
   implemented; `has_replay` is always false.
9. Geolocation is not implemented (presence sends country 0 / 0,0
   coordinates; `/me` omits `country_code`).
10. Global ranks refresh on the submitting player's own record; a full
    recalculation pass is future work. Score recalculation after
    algorithm migrations is supported via `algorithm_version` +
    `inputs_digest`.
11. Channel player counts at login approximate online user counts.
12. Hardware/anti-cheat hashes from stable logins are parsed but not
    persisted; the stable online checksum therefore cannot be recomputed
    for verification (it still serves as the idempotency key).
13. In-memory storage mode is ephemeral (development only).
14. Chat delivery, friend persistence, channel membership, multiplayer
    and spectator remain unimplemented (social foundation deferred to
    v0.3.0).
15. Without a configured OAuth client registry the lazer gateway accepts
    any client identity (open development mode, warned at startup; not
    for production).
