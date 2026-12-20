# Self-hosting Nagoya

This guide covers installing and running your own Nagoya server.
For development workflows (curl examples, lab tooling), see
`docs/development.md`.

## Requirements

- Rust 1.85+ (edition 2021 workspace)
- PostgreSQL 14+ for persistent storage (optional; without it the
  server runs with ephemeral in-memory storage — development only)
- A reverse proxy terminating TLS for production deployments
  (Nagoya itself serves plain HTTP)

## Build

```sh
cargo build --workspace --release
# binary: ./target/release/nagoya
```

## Configuration

All configuration is via environment variables or CLI flags
(`nagoya run --help`):

| Variable | Default | Purpose |
|---|---|---|
| `NAGOYA_BIND` | `127.0.0.1:8080` | HTTP bind address |
| `NAGOYA_DATABASE_URL` | unset | PostgreSQL URL; unset = ephemeral in-memory storage (development only) |
| `NAGOYA_SESSION_TTL_SECS` | `86400` | Session/access-token TTL |
| `NAGOYA_OAUTH_CLIENTS_FILE` | unset | OAuth2 client registry JSON; **unset = open development mode — not suitable for production** |
| `NAGOYA_NOTIFICATIONS_WS_URL` | unset | Public WebSocket URL advertised to lazer clients as `notification_endpoint` (realtime chat socket) |
| `NAGOYA_BEATMAP_PROVIDER` | `mock` | `mock` (development) or `official` (requires the `official-api` feature + `NAGOYA_OSU_CLIENT_ID`/`NAGOYA_OSU_CLIENT_SECRET`) |
| `NAGOYA_BEATMAP_CACHE_TTL_SECS` | `3600` | Beatmap metadata cache TTL |
| `NAGOYA_BEATMAP_FILE_BASE_URL` | unset | Base URL for `.osu` file downloads from a permitted source; unset = pp calculation unavailable |
| `NAGOYA_LOG` | `info` | Tracing filter |
| `NAGOYA_CREDENTIAL` | unset | Scripted account provisioning credential (avoid argv; prefer the interactive hidden prompt) |

## Database setup

```sh
# Create a dedicated database and user (example):
sudo -u postgres psql -c "CREATE USER nagoya WITH PASSWORD '<strong-password>';"
sudo -u postgres psql -c "CREATE DATABASE nagoya OWNER nagoya;"

export NAGOYA_DATABASE_URL="postgres://nagoya:<strong-password>@127.0.0.1:5432/nagoya"
```

Schema migrations run automatically at startup (SQLx, `migrations/`).
Back up the database with your standard PostgreSQL tooling; session
and token tables store only SHA-256 digests of tokens (ADR-0005).

## First run

```sh
# Create the first account (interactive hidden prompt — recommended):
./target/release/nagoya create-user --username admin

# Or scripted (credential via environment, never argv):
NAGOYA_CREDENTIAL='<credential>' ./target/release/nagoya create-user \
    --username admin --kind raw-password

./target/release/nagoya run
```

Account kinds: `raw-password` (lazer/OAuth password grant) and
`stable-md5-hex` (stable clients send the MD5 hex of the password —
treat these hashes as reusable authentication secrets, ADR-0005).

## Production checklist

1. **TLS everywhere.** Put Nagoya behind a reverse proxy that
   terminates TLS with a properly issued certificate. Never disable
   certificate verification on clients.
2. **Enforce the OAuth client registry.** Set
   `NAGOYA_OAUTH_CLIENTS_FILE` with your registered clients;
   without it the gateway accepts any client identity (open
   development mode) and logs a warning.
3. **Set `NAGOYA_NOTIFICATIONS_WS_URL`** to the public `wss://` URL
   of the notifications WebSocket so lazer clients can connect their
   realtime chat socket through your proxy (the proxy must tunnel
   WebSocket upgrades).
4. **Bind to localhost** and let the reverse proxy expose the service;
   do not expose the plain-HTTP port directly.
5. **Use strong, unique credentials** for the database and all
   accounts; stable-format credential hashes are reusable secrets.
6. **Review `docs/security.md`** — especially the deployment security
   requirements and prohibited-practices sections.
7. **Beatmap content**: Nagoya does not redistribute beatmap
   archives. Configure `NAGOYA_BEATMAP_FILE_BASE_URL` only with a
   source you are permitted to use.

## Verifying your installation

- Synthetic checks: `cargo test --workspace --all-features` plus the
  live PostgreSQL tests (see `docs/development.md`).
- Actual clients: see `tools/client-lab/` (lazer) and
  `tools/osu-stable-opener/` (stable), and record results using the
  format in `docs/verification/actual-client-report.md`. Do not claim
  compatibility levels you have not demonstrated; the current
  verified matrix is `docs/compatibility.md`.

## Known limitations (v0.4.0)

Summarized here; the authoritative matrix with evidence levels is
`docs/compatibility.md`:

- Stable score submission is unavailable (Rijndael-256 blocker,
  ADR-0005); no hand-written cryptography will be introduced.
- lazer user presence works over the SignalR metadata hub
  (implemented in v0.4.0; actual-client verified connection);
  spectator/multiplayer hubs are not implemented (honest 404).
- Replay upload/storage is not implemented (`has_replay` is always
  false); pending score tokens are in-memory (single instance).
- Stable GUI login could not be driven in the headless lab
  environment (no mouse input under Wine); stable login, presence and
  cross-client messaging remain NOT TESTED with the actual client.
  The lazer gameplay chain IS actual-client verified (v0.4.0).
- `PUT /api/v2/chat/channels/{id}/mark-as-read/{msg}` is not
  implemented (404; the client treats it as fire-and-forget).
