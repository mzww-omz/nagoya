# Development guide

## Prerequisites

- Rust stable toolchain (1.85+; developed on 1.100)
- Git
- Optional: Docker (for PostgreSQL integration tests)

## Build and test

```sh
cargo build --workspace
cargo test --workspace --all-features
```

Quality gates (run before committing):

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
cargo build --workspace --release
```

## Running the server locally

```sh
# Ephemeral in-memory storage (development; data lost on restart):
cargo run -p nagoya-server -- run

# With PostgreSQL:
export NAGOYA_DATABASE_URL=postgres://postgres:password@127.0.0.1:5432/nagoya
cargo run -p nagoya-server -- run
```

Configuration (environment variables):

| Variable | Default | Meaning |
|---|---|---|
| `NAGOYA_BIND` | `127.0.0.1:8080` | HTTP bind address |
| `NAGOYA_DATABASE_URL` | unset | PostgreSQL URL; unset = in-memory |
| `NAGOYA_SESSION_TTL_SECS` | `86400` | Session/access-token TTL |
| `NAGOYA_WELCOME_MESSAGE` | `Welcome to Nagoya.` | Bancho login banner |
| `NAGOYA_LOG` | `info` | tracing filter (e.g. `debug`, `nagoya=trace`) |

The server mounts both gateways on one port:

- Bancho (stable): `POST /`
- Lazer: `POST /oauth/token`, `GET /api/v2/me[/{ruleset}]`

Graceful shutdown on Ctrl+C / SIGTERM.

## Creating development accounts

```sh
# Stable-style account (credential = 32-char lowercase MD5 hex of the password):
cargo run -p nagoya-server -- create-user \
  --username dev --credential 5f4dcc3b5aa765d61d8327deb882cf99

# Lazer-style account (raw password):
cargo run -p nagoya-server -- create-user \
  --username dev --kind raw-password --credential 'my password'
```

`--credential` can be supplied via `NAGOYA_CREDENTIAL` to avoid argv
exposure. Account creation requires the same `NAGOYA_DATABASE_URL` as the
server when using PostgreSQL.

## Trying the Bancho gateway with curl

```sh
# Login (body format per docs/protocol/login.md):
curl -i -X POST http://127.0.0.1:8080/ -H "User-Agent: osu!" \
  --data-binary $'dev\n5f4dcc3b5aa765d61d8327deb882cf99\nb20240101.1|0|0|aaaa:bb:cccc:dddd:eeee:|0\n'
# → 200 with a `cho-token` header; body = framed packets.

# Poll (ping → pong), using the cho-token value:
printf '\x04\x00\x00\x00\x00\x00\x00' > /tmp/ping.bin
curl -s -X POST http://127.0.0.1:8080/ -H "User-Agent: osu!" \
  -H "osu-token: <cho-token>" --data-binary @/tmp/ping.bin | xxd
# → 08 00 00 00 00 00 00 (Pong)
```

## Trying the lazer gateway with curl

```sh
# Password grant:
curl -s -X POST http://127.0.0.1:8080/oauth/token \
  -d 'grant_type=password&client_id=local&client_secret=local&scope=*&username=dev&password=my password'
# → {"access_token": ..., "token_type": "Bearer", "expires_in": 86400, "refresh_token": ...}

# Identity:
curl -s http://127.0.0.1:8080/api/v2/me -H "Authorization: Bearer <access_token>"
```

## PostgreSQL integration tests

Tests requiring a database skip cleanly unless `NAGOYA_TEST_DATABASE_URL`
is set:

```sh
docker run --rm -d --name nagoya-test-pg \
  -e POSTGRES_PASSWORD=nagoya -e POSTGRES_DB=nagoya_test \
  -p 127.0.0.1:55432:5432 postgres:18-alpine

NAGOYA_TEST_DATABASE_URL=postgres://postgres:nagoya@127.0.0.1:55432/nagoya_test \
  cargo test -p nagoya-storage --all-features
```

Migrations live in `migrations/` (SQLx format) and run automatically on
server start / adapter connect.

## Fuzzing

- Every `cargo test` run includes a deterministic seeded fuzz-style
  harness (100k iterations) over the Bancho decoder:
  `crates/nagoya-bancho-protocol/tests/properties.rs`.
- Dedicated `cargo-fuzz` targets (nightly) live in `fuzz/`; see
  `fuzz/README.md`.

## Reference repositories

Protocol evidence comes from the pinned checkouts in `references/`
(git-ignored, never committed). Re-create them with
`references/clone-references.sh`; see `docs/references.md` for pinned
revisions and licenses. When documenting protocol behavior, cite
repository, commit, file and symbol.

## Repository layout note

Tests live next to their crates (`crates/*/tests/`) per Rust convention;
the workspace-root `tests/` directory holds cross-cutting fixtures and
conformance notes (see `tests/README.md`).
