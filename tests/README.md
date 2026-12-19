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
| Fuzz targets (nightly) | `fuzz/` | cargo-fuzz targets for the decoder |

## Fixtures policy

- Golden fixtures are **independently generated**: expected bytes are
  derived by hand from the documented wire format
  (`docs/protocol/bancho.md`), never captured from the encoder under test.
- Fixtures contain **no real credentials** (well-known public test vectors
  such as MD5("password") only) and **no copyrighted game resources**.
- Conformance evidence levels are tracked in `docs/compatibility.md`;
  packet-level states in `docs/protocol/packet-registry.md`.
