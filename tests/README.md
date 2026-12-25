# Workspace-level tests and fixtures

Per Rust workspace convention, executable tests live next to their crates:

| Suite | Location | What it covers |
|---|---|---|
| Codec golden fixtures | `crates/nagoya-bancho-protocol/tests/golden.rs` | Byte-exact frames hand-derived from the documented wire format |
| Malformed/boundary input | `crates/nagoya-bancho-protocol/tests/malformed.rs` | Truncation (every prefix), malformed strings/ULEB128/lists, limit enforcement |
| Property-based + fuzz-style | `crates/nagoya-bancho-protocol/tests/properties.rs` | proptest round trips (2000 cases), seeded 100k-iteration no-panic harness |
| Core services over memory storage | `crates/nagoya-storage/tests/services_memory.rs` | Registration, authentication, rate limiting, session lifecycle |
| Core services over PostgreSQL | `crates/nagoya-storage/tests/services_postgres.rs` | Same suite against real PostgreSQL (gated on `NAGOYA_TEST_DATABASE_URL`) |
| Bancho gateway end-to-end | `crates/nagoya-bancho-gateway/tests/bancho_integration.rs` | Real HTTP/1.1 client vs live server: login, polling, presence, stats, logout |
| Lazer gateway end-to-end | `crates/nagoya-lazer-gateway/tests/lazer_integration.rs` | OAuth2 grants, token rotation, `/api/v2/me` |
| Score lifecycle end-to-end | `crates/nagoya-storage/tests/score_lifecycle.rs` | Auth -> beatmap -> submit -> validate -> pp -> leaderboard -> stats; duplicates, rollback, Vanilla/Relax separation (9 tests) |
| Lazer score submission | `crates/nagoya-lazer-gateway/tests/score_submission.rs` | Solo score token create/submit over HTTP, idempotent replay, statistics mapping |
| Social service rules | `crates/nagoya-storage/tests/social_service.rs` | 25 service-level tests: friends/blocks/mutes, permissions, rate limits, UUID idempotency (incl. concurrent race), retention, history filters, reports, moderation |
| Cross-client social | `crates/nagoya-lazer-gateway/tests/social_cross_client.rs` | 10 scenarios over real HTTP with both gateways on one shared SocialService: auth, channel join, stable↔lazer delivery, friend persistence, blocking, muting, unauthorized access, rate limits, queue bounds |
| Social PostgreSQL adapter | `crates/nagoya-storage/tests/social_postgres.rs` | Live PostgreSQL: social graph, channels/membership/messages, UUID dedup, pagination, pruning, reports, audit log, silences, account flags, session revocation (gated on `NAGOYA_TEST_DATABASE_URL`) |
| Media core unit tests | `crates/nagoya-core/src/media.rs` (`#[cfg(test)]`) | Decoded-image normalization, EXIF/GPS stripping, thumbnails, corrupt/oversized rejection, bounded archive extraction + traversal rejection |
| Media service lifecycle | `crates/nagoya-storage/tests/media_service.rs` | Avatar/profile cover/beatmap cover/news artwork upload-replace-remove, reference cleanup, invalid inputs, orphan sweep |
| Media PostgreSQL + filesystem | `crates/nagoya-storage/tests/media_postgres.rs` | Migration 0019, typed metadata + filesystem blob lifecycle, atomic files, reconnect persistence, cleanup (gated on `NAGOYA_TEST_DATABASE_URL`) |
| Rank history + statistics | `crates/nagoya-storage/tests/rank_history.rs` | All-score grade/combo aggregation, country rank/restricted exclusion, snapshot idempotency/prune, memory adapters |
| Rank history PostgreSQL | `crates/nagoya-storage/tests/rank_history_postgres.rs` | Migration 0020, SQL grade/combo/country aggregation, snapshots, restricted exclusion, prune, reconnect persistence (gated) |
| Media/community HTTP | `crates/nagoya-lazer-gateway/tests/media.rs` | Media auth/CSRF/ownership, image/format rejection, cache/ETag/304, beatmap archive decor, news management/artwork, notifications/friends/blocks/mutes cookie+CSRF |
| Rank history HTTP | `crates/nagoya-lazer-gateway/tests/rank_history_api.rs` | Public history API order/limit, honest empty ruleset, restricted 404, unknown ruleset |
| Web platform + OpenAPI | `crates/nagoya-lazer-gateway/tests/web_platform.rs` | Status/registration and curated OpenAPI path/ref coverage (incl. v0.10 endpoints) |
| Fuzz targets (nightly) | `fuzz/` | cargo-fuzz targets for the decoder |

## Fixtures policy

- Golden fixtures are **independently generated**: expected bytes are
  derived by hand from the documented wire format
  (`docs/protocol/bancho.md`), never captured from the encoder under test.
- Fixtures contain **no real credentials** (well-known public test vectors
  such as MD5("password") only) and **no copyrighted game resources**.
- Conformance evidence levels are tracked in `docs/compatibility.md`;
  packet-level states in `docs/protocol/packet-registry.md`.
