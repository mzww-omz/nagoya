# Contributing to Nagoya

Thank you for considering a contribution. Nagoya is an independent
interoperability server for osu!stable and osu!lazer. This document
explains how to contribute effectively and what the project expects.

Nagoya is a backend-only repository (ADR-0019). Contributions should stay
within the server/backend, protocol compatibility, multiplayer and social
services, APIs, operational tooling, and future web-platform work;
standalone game-client implementation is out of scope here.

## Ground rules

- **Honest compatibility claims.** Never claim a client operation is
  verified unless it was demonstrated with the actual client or a
  test derived from pinned primary evidence. Use the evidence levels
  from `docs/compatibility.md` and record actual-client results in
  `docs/verification/actual-client-report.md` with PASS / FAIL /
  BLOCKED / NOT TESTED.
- **No fabricated success.** Do not return fabricated successful
  responses to make a client continue, and do not disable validation
  or certificate checks to make tests pass.
- **No hand-written production cryptography.** Use maintained,
  audited libraries (see ADR-0005).
- **No proprietary assets.** Never commit game clients, beatmaps,
  music, skins or branding. Reference repositories are evidence only
  and are never committed (`references/` is git-ignored).
- **No credentials in the repository.** Test credentials are provided
  via environment variables; runtime artifacts stay in git-ignored
  directories.

## Development setup

```sh
cargo build --workspace --all-features
cargo test --workspace --all-features
```

See `docs/development.md` for the full guide (PostgreSQL integration
tests, curl examples, account provisioning).

## Quality gates (all must pass before submitting)

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
cargo build --workspace --release
```

Live PostgreSQL integration tests additionally require a disposable
database:

```sh
NAGOYA_TEST_DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55432/nagoya_test \
  cargo test -p nagoya-storage --all-features
```

## Architecture constraints

- Business logic lives in the core crates (`nagoya-core`,
  `nagoya-domain`, `nagoya-social`, `nagoya-scoring`,
  `nagoya-ranking`, `nagoya-performance`); gateways
  (`nagoya-bancho-gateway`, `nagoya-lazer-gateway`) only translate
  protocols. Do not duplicate scoring, ranking or social rules in a
  gateway.
- The data flow is: client gateway → application service → domain
  validation → persistent storage → derived statistics.
- `nagoya-bancho-protocol` stays transport-independent and reusable.
- No unbounded queues, no global locks held across network or
  database operations, no premature microservices.

## Evidence standards for protocol work

1. Cite the pinned reference (ppy/osu @ `88a1332`, ppy/osu-web @
   `110e9d0`, ppy/osu-server-spectator @ `69129dd`, bancho.py @
   `f10c03a3`) — see `docs/references.md`.
2. Add or update the protocol specification in `docs/protocol/`.
3. Implement in Rust with regression tests (golden fixtures for
   wire formats, malformed-input tests).
4. Where possible, verify with the actual client using
   `tools/client-lab/` (lazer) or `tools/osu-stable-opener` (stable)
   and record the result in the verification report.
5. Commit the fix separately from unrelated changes.

## Commits

- Small, independently reviewable commits with conventional-commit
  style subjects (`feat(scope): …`, `fix(scope): …`, `docs: …`,
  `test(scope): …`).
- Do not rewrite published history; do not push without maintainer
  approval.

## Security issues

Do not open public issues for security vulnerabilities. Contact the
maintainers privately. See `docs/security.md` for the security model
and the project's prohibited-practices policy.

## License

By contributing, you agree that your contributions are licensed
under the project license (AGPL-3.0-only, see `LICENSE`).
