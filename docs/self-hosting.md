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
| `NAGOYA_SCORE_TOKEN_TTL_SECS` | `3600` | Pending lazer score-token lifetime; expiry enforced at read time |
| `NAGOYA_REPLAY_DIR` | unset | Local filesystem replay blob directory (stable `.osr` uploads, lazer spectator `.osr`, download); unset = replay storage/download disabled (honest 404) |
| `NAGOYA_RIJNDAEL_PROVIDER` | unset | Optional path to the isolated Bouncy Castle `nagoya-legacy-crypto-provider` helper enabling stable score submission (v0.4.3); unset = endpoint answers honest 404 |
| `NAGOYA_MAINTENANCE_INTERVAL_SECS` | `300` | Interval of the background task purging expired sessions and transitioning expired score tokens |
| `NAGOYA_BEATMAP_PROVIDERS` | unset | v0.5.0: comma-separated priority-ordered provider chain (`local`, `official`, `mock`; first = highest priority). Unset = legacy single-provider `NAGOYA_BEATMAP_PROVIDER` mode |
| `NAGOYA_BEATMAP_PROVIDER_TIMEOUT_SECS` | `10` | v0.5.0: per-attempt timeout for each chain member |
| `NAGOYA_BEATMAP_MAX_ARCHIVE_BYTES` | `67108864` | v0.5.0: .osz download bound enforced by the chain (64 MiB) |

### Beatmap provider chain (v0.5.0)

`NAGOYA_BEATMAP_PROVIDERS` configures multiple interchangeable
providers tried in priority order (first = highest). Members:

- `local` — the operator's own authorized content directory
  (`NAGOYA_BEATMAPS_DIR`); serves metadata, .osu files and beatmapsets
  (search/details/.osz download). The provider re-verifies every
  difficulty's MD5 against the advertised checksum at download time and
  refuses to serve mismatched content.
- `official` — the official osu! API with the operator's own OAuth
  client credentials (`NAGOYA_OSU_CLIENT_ID`/`NAGOYA_OSU_CLIENT_SECRET`,
  `official-api` cargo feature); metadata + .osu files, wrapped in rate
  limiting, bounded retry and the persistent cache.
- `mock` — the deterministic development mock (no real content).

Chain semantics: the first member to answer successfully wins; a
member answering "unknown" falls through to lower-priority members; when
no member succeeds, any unavailability (including timeouts) is reported
rather than "unknown" — the content may exist but could not be
verified. Downloads above `NAGOYA_BEATMAP_MAX_ARCHIVE_BYTES` are
rejected. Capability discovery: each member declares the ports it
implements (metadata / files / sets); the server logs every member's
capabilities at startup.

Example — serve the operator's own content first, fall back to the
official API for metadata:

```sh
NAGOYA_BEATMAP_PROVIDERS=local,official \
NAGOYA_BEATMAPS_DIR=/srv/nagoya/beatmaps \
NAGOYA_OSU_CLIENT_ID=… NAGOYA_OSU_CLIENT_SECRET=… \
  nagoya run
```

Content licensing and redistribution rights remain the operator's
responsibility (AGENTS.md §12); Nagoya never redistributes
unauthorized content and hardcodes no third-party mirror.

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
- Actual clients: see `tools/client-lab/` (lazer), `tools/client-lab/macos/`
  (native macOS laboratory) and `tools/osu-stable-opener-macos/` (stable on
  macOS) or the Linux `tools/osu-stable-opener/`; record results using the
  format in `docs/verification/actual-client-report.md`. Do not claim
  compatibility levels you have not demonstrated; the current
  verified matrix is `docs/compatibility.md`.

## Optional legacy cipher helper (v0.4.3)

Stable score submissions require the isolated Rijndael-256-CBC helper
(ADR-0013). On hosts where stable score submission is desired, build the
helper (requires .NET 10 SDK at build time only; the NativeAOT output is a
single self-contained executable with no runtime dependency) and set
`NAGOYA_RIJNDAEL_PROVIDER`:

```sh
tools/legacy-crypto-provider/build.sh
tools/legacy-crypto-provider/bin/nagoya-legacy-crypto-provider --self-test
export NAGOYA_RIJNDAEL_PROVIDER="$PWD/tools/legacy-crypto-provider/bin/nagoya-legacy-crypto-provider"
```

The helper has no network listener, no database access, no environment
configuration, bounded 64 KiB input and a 2 s timeout; on failure the
server kills/restarts it and answers 503. Without the variable all other
Nagoya features run unchanged (stable submission 404). For Ubuntu VPS
builds, run the same `build.sh` on the Linux host (or rebuild for the
target RID) to produce the platform NativeAOT binary.

## Operations (v0.4.1 + v0.4.3)

- **Maintenance task**: a single bounded background task (interval
  `NAGOYA_MAINTENANCE_INTERVAL_SECS`, default 300 s) purges expired
  sessions and transitions expired score tokens. Correctness never
  depends on it — expiry is enforced at read time; the task only
  bounds storage growth.
- **Replay storage**: set `NAGOYA_REPLAY_DIR` to a dedicated directory
  on a filesystem with room to grow; replays are written atomically
  (temp file + fsync + rename) with MD5 integrity and a 32 MiB
  per-blob bound. Total storage quota is an operator responsibility
  (monitor the directory; no automatic eviction exists yet). In v0.4.3
  stable uploads and lazer spectator uploads both attach `.osr` blobs;
  `lzma-rs` produces valid but literal-only LZMA (measure and monitor
  growth; see the verification report). Without `NAGOYA_REPLAY_DIR` the
  directory stays empty and downloads answer an honest 404.
- **Ranking recalculation**: after restoring a backup or suspecting
  ranking drift, run `nagoya recalculate-rankings` (optionally with
  `--ruleset/--category/--partition`); it is deterministic and safe to
  re-run.
- **Graceful shutdown**: SIGTERM/Ctrl+C stops acceptance, drains and
  aborts the maintenance task; pending score tokens survive restarts
  in PostgreSQL, so client retries after a restart succeed.
- **Measured baseline** (v0.4.1 lab, 4 cores / 4 GiB, single host;
  details in the verification report): ~230–245 req/s mixed lazer REST
  load with 0 errors; server RSS stabilized at ~90 MB under load;
  full score submissions (accuracy recomputation + pp) p50 ≈ 66 ms.
  Treat these as lab figures, not capacity guarantees.

## Known limitations (v0.4.3)

Summarized here; the authoritative matrix with evidence levels is
`docs/compatibility.md`:

- Stable score submission is implemented when
  `NAGOYA_RIJNDAEL_PROVIDER` points at the isolated Bouncy Castle helper
  (ADR-0013); without it the endpoint answers an honest 404. Provider
  availability is a runtime dependency only for that endpoint.
- Lazer replay upload over SignalR `/signalr/spectator` is implemented
  and actual-client verified (scores 237/238 uploaded; fresh-home
  download/playback of 238); live spectating is not implemented (honest
  error/404). Simultaneous actual Stable + Lazer presence/chat/read
  state and server restart recovery are verified.
- lazer user presence works over the SignalR metadata hub (shared
  presence bridge + authenticated `/api/v2/users/lookup`); multiplayer
  and referee hubs remain honest 404s.
- Replay growth is operator-managed (monitor `NAGOYA_REPLAY_DIR`; no
  automatic eviction yet); `lzma-rs` LZMA is valid but literal-only.
- Audible audio remains NOT TESTED (manual listening/calibrated loopback
  required); `osu-markasread.php` is integration-tested and shares read
  state with Lazer, but a Stable-triggered call was not observed; original
  skin fixture F05 audio is BLOCKED/NOT TESTED and F06 mania actual
  gameplay is NOT TESTED. See `docs/verification/actual-client-report.md`
  final v0.4.3 section and `docs/verification/client-skin-conformance.md`.
