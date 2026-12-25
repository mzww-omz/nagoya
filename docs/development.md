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
| `NAGOYA_OAUTH_CLIENTS_FILE` | unset | OAuth2 client registry JSON (enforcing mode); unset = open development mode (warned) |
| `NAGOYA_BEATMAP_PROVIDER` | `mock` | `mock` (development) or `official` (needs the `official-api` feature + `NAGOYA_OSU_CLIENT_ID`/`NAGOYA_OSU_CLIENT_SECRET`) |
| `NAGOYA_BEATMAP_CACHE_TTL_SECS` | `3600` | beatmap metadata cache TTL |
| `NAGOYA_BEATMAP_FILE_BASE_URL` | unset | base URL serving `{base}/osu/{id}` .osu files (permitted source); unset = pp calculation unavailable |
| `NAGOYA_CHAT_PM_FRIENDS_ONLY` | `true` | require a friend relationship for direct messages (privacy default) |
| `NAGOYA_CHAT_MESSAGE_MAX_LEN` | `2000` | maximum chat message length in characters |
| `NAGOYA_CHAT_HISTORY_LIMIT` | `1000` | newest messages retained per channel |
| `NAGOYA_SCORE_TOKEN_TTL_SECS` | `3600` | pending lazer score-token lifetime (v0.4.1); expiry enforced at read time |
| `NAGOYA_REPLAY_DIR` | unset | local filesystem replay blob directory (v0.4.1; also receives stable uploads and lazer spectator-transcoded `.osr` in v0.4.3); unset = replay storage/download disabled (404) and `has_replay` stays false |
| `NAGOYA_RIJNDAEL_PROVIDER` | unset | path to the isolated `nagoya-legacy-crypto-provider` binary (v0.4.3); unset = stable score submission disabled (honest 404), other features unaffected |
| `NAGOYA_MAINTENANCE_INTERVAL_SECS` | `300` | periodic purge of expired sessions + score-token expiry transitions (v0.4.1); correctness never depends on it |
| `NAGOYA_NOTIFICATIONS_WS_URL` | unset | public WebSocket URL advertised to lazer clients as `notification_endpoint` (realtime chat socket) |
| `NAGOYA_REGISTRATION_ENABLED` | `true` | self-service registration (`POST /api/v2/users`); `false`/`0` disables |
| `NAGOYA_SHUTDOWN_GRACE_SECS` | `10` | bounded graceful-shutdown connection drain |
| `NAGOYA_TRUSTED_PROXIES` | unset | comma-separated trusted reverse-proxy IPs/CIDRs (e.g. `127.0.0.1,10.0.0.0/8`); `X-Forwarded-For` honored only from these peers (v0.9.0); malformed entries abort startup |
| `NAGOYA_COOKIE_SECURE` | `true` | `Secure` attribute on web session cookies (v0.9.0); set `false` for local HTTP development |
| `NAGOYA_MEDIA_DIR` | unset | local filesystem media directory (v0.10.0, avatars/covers/beatmap/news artwork); unset disables media upload/retrieval honestly (404/503), default fallbacks stay active |
| `NAGOYA_MEDIA_MAX_UPLOAD_BYTES` | `8388608` | maximum media upload/archive bytes (v0.10.0; minimum 1024) |
| `NAGOYA_MEDIA_MAX_SOURCE_PIXELS` | `24000000` | decoded source pixel bound per image (v0.10.0; decompression-bomb guard) |
| `NAGOYA_MEDIA_ORPHAN_GRACE_SECS` | `3600` | unreferenced media younger than this is kept before orphan cleanup (v0.10.0) |
| `NAGOYA_RANK_HISTORY_INTERVAL_SECS` | `3600` | ranking snapshot cadence (v0.10.0; minimum 60 s; first tick records immediately at startup) |
| `NAGOYA_RANK_HISTORY_RETENTION_DAYS` | `365` | ranking snapshot retention window (v0.10.0; older rows pruned each snapshot) |

When `NAGOYA_MEDIA_DIR` and `NAGOYA_BEATMAPS_DIR` are both set, startup
also imports missing beatmap covers from `NAGOYA_BEATMAPS_DIR/<set_id>/cover.{jpg,jpeg,png,webp}`
or `cover.osz` through the same validation pipeline (authorized local
files only; existing covers are not overwritten). Media blobs are written
atomically and require a writable directory. S3-compatible object storage
is not implemented in v0.10.0 (the `MediaBlobStore` port leaves room for a
future adapter).

The server mounts both gateways on one port:

- Bancho (stable): `POST /`, stable web endpoints,
  `POST /web/osu-submit-modular-selector.php` (v0.4.3; enabled when
  `NAGOYA_RIJNDAEL_PROVIDER` is configured)
- Lazer: `POST /oauth/token`, `GET /api/v2/me[/{ruleset}]`,
  `POST /api/v2/beatmaps/{id}/solo/scores`,
  `PUT /api/v2/beatmaps/{id}/solo/scores/{token}` (v0.2.0; v0.4.1:
  server-side accuracy recomputation + persistent tokens),
  `GET /api/v2/scores/{id}/download` (replay download, v0.4.1),
  `PUT /api/v2/chat/channels/{id}/mark-as-read/{message}` (v0.4.1),
  SignalR `/signalr/spectator` replay-upload methods (v0.4.3)

Graceful shutdown on Ctrl+C / SIGTERM.

### Legacy cipher provider (v0.4.3)

Stable score submissions need Rijndael-256-CBC (not AES) decryption. Build
the isolated Bouncy Castle C# helper (requires .NET 10 SDK at build time;
the NativeAOT output has no runtime dependency):

```sh
tools/legacy-crypto-provider/build.sh
tools/legacy-crypto-provider/bin/nagoya-legacy-crypto-provider --self-test

NAGOYA_RIJNDAEL_PROVIDER="$PWD/tools/legacy-crypto-provider/bin/nagoya-legacy-crypto-provider" \
  cargo run -p nagoya-server -- run
```

Without `NAGOYA_RIJNDAEL_PROVIDER` the stable submission endpoint stays
disabled. Provider tests skip cleanly when the helper is not built; build
it to run the known-answer tests in `crates/nagoya-legacy-crypto`.

## Creating development accounts

```sh
# Stable-style account (credential = 32-char lowercase MD5 hex of the password).
# Omit --credential to get an interactive hidden prompt (recommended):
cargo run -p nagoya-server -- create-user --username dev

# Scripted provisioning via env var (avoid argv):
NAGOYA_CREDENTIAL=5f4dcc3b5aa765d61d8327deb882cf99 \
  cargo run -p nagoya-server -- create-user --username dev

# Lazer-style account (raw password):
cargo run -p nagoya-server -- create-user \
  --username dev --kind raw-password --credential 'my password'
```

`--credential` can be supplied via `NAGOYA_CREDENTIAL` to avoid argv
exposure. Account creation requires the same `NAGOYA_DATABASE_URL` as the
server when using PostgreSQL.

## Web frontend (`web/`)

The production SvelteKit SPA consumes the Rust API through `web/src/lib/api.ts`;
the approved component gallery stays in `web/prototype/` as the visual
reference. See `web/README.md` for pages, components, API limitations and
screenshots, and `docs/verification/web-frontend.md` for verification evidence.

```sh
cd web
npm ci
npm run check          # Svelte type check (0 errors / 0 warnings)
npm run build          # static SPA build → web/build
npm run dev            # Vite dev server, proxies /api,/oauth,/health,/ready
# E2E requires a running backend + PostgreSQL; optional env supplies demo credentials:
NAGOYA_E2E_USER=... NAGOYA_E2E_PASSWORD=... \
NAGOYA_E2E_MOD_USER=... NAGOYA_E2E_MOD_PASSWORD=... \
  npm run test:e2e
npm run capture:screens   # production screenshots → web/screenshots/{desktop,mobile}
```

CI runs `npm ci`, `npm run check` and `npm run build` in the `web` job;
Playwright captures and E2E were run locally against the real backend +
PostgreSQL lab database.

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

## OAuth client registry (production hardening)

```sh
# 1. Generate a PHC hash for your client secret (interactive, hidden):
cargo run -p nagoya-server -- oauth-client-secret

# 2. Write oauth-clients.json:
# { "clients": [ { "client_id": "my-client", "confidential": true,
#                  "secret_phc": "$argon2id$...",
#                  "grants": ["password", "refresh_token"] } ] }

# 3. Run with enforcement:
NAGOYA_OAUTH_CLIENTS_FILE=./oauth-clients.json cargo run -p nagoya-server -- run
```

Without the file the gateway runs in open development mode (any
client_id accepted) and logs a warning at startup.

## Score lifecycle (v0.2.0)

With a beatmap provider and file source configured (see the env table),
the lazer solo score flow is:

```sh
# 1. Login (password grant) -> access_token
curl -X POST http://127.0.0.1:8080/oauth/token \
  -d "grant_type=password&client_id=5&client_secret=x&username=dev&password=…"

# 2. Create a score token (beatmap_hash = official .osu MD5)
curl -X POST http://127.0.0.1:8080/api/v2/beatmaps/75/solo/scores \
  -H "Authorization: Bearer $ACCESS" \
  -d "version_hash=abc&beatmap_hash=<md5>&ruleset_id=0"

# 3. Submit the score (JSON per SoloScoreInfo.ForSubmission)
curl -X PUT http://127.0.0.1:8080/api/v2/beatmaps/75/solo/scores/$TOKEN \
  -H "Authorization: Bearer $ACCESS" -H "Content-Type: application/json" \
  -d '{"passed":true,"total_score":1000000,"accuracy":0.99,"max_combo":500,
       "rank":"S","mods":[],"statistics":{"great":990,"miss":10}}'
```

The response contains the stored score with server-computed `pp` and
`ranked`. Repeated PUTs with the same token return the same score
(idempotent). Since v0.4.1 the server recomputes accuracy from the
submitted `statistics` + `maximum_statistics` with pinned
ruleset-specific judgement weights (plays without complete maximum
statistics fall back to client-reported accuracy and are
non-competitive), and tokens persist in PostgreSQL across restarts.
See `docs/protocol/score-submission.md` for the contract and the
stable-endpoint blocker.

## Ranking recalculation (v0.4.1)

```sh
export NAGOYA_DATABASE_URL=postgres://…   # needs persistent storage

# Reproducible full-ranking recalculation (deterministic, idempotent):
nagoya recalculate-rankings

# Optionally filtered:
nagoya recalculate-rankings --ruleset osu --category vanilla --partition lazer
```

Rebuilds every player's ranking row from the stored scores; safe to
re-run. Local operator command (direct storage access, same trust
boundary as the moderation CLI below).

## Administrative CLI (v0.3.0, tier model v0.9.1)

Moderation and channel administration run on the server host with
direct storage access (local operator trust boundary; no web
dashboard). **Authorization**: every admin command acts through a
`--moderator` account whose moderator privilege is enforced by the
same `nagoya-social` service checks that gate gateway operations —
a non-moderator acting account is rejected. Every action is recorded
in the append-only moderation audit log.

Since v0.9.1 the staff model has two tiers: **moderators** and
**administrators** (OWNER/DEVELOPER). Administrators pass every
moderator check; granting/revoking the moderator privilege
(`add-moderator`/`remove-moderator`, and the HTTP
`POST /api/v2/mod/users/{id}/moderator`) requires an acting
**administrator**, and moderation actions cannot target
accounts of a higher tier than the actor (protected accounts).

```sh
export NAGOYA_DATABASE_URL=postgres://…   # admin commands need persistent storage

# Bootstrap the first administrator (operator-trust provisioning):
nagoya create-user --username admin --admin

# Bootstrap a moderator (operator-trust provisioning):
nagoya create-user --username mod --moderator

# Day-to-day moderation (acting moderator required):
nagoya create-channel --moderator admin --name '#staff' --private
nagoya silence-user    --moderator admin --username bob --duration-secs 300 --reason 'spam'

# Moderator grants (acting administrator required, v0.9.1):
nagoya add-moderator   --moderator admin --username bob --reason 'trusted'

nagoya unsilence-user  --moderator admin --username bob --reason 'appeal'
nagoya kick-user       --moderator admin --username bob --channel '#osu' --reason 'rules'
nagoya restrict-account   --moderator admin --username bob --reason 'fraud'
nagoya unrestrict-account --moderator admin --username bob --reason 'appeal'
nagoya revoke-sessions --moderator admin --username bob --reason 'compromised'
nagoya list-reports       --moderator admin [--status open]
nagoya resolve-report     --moderator admin --id 1 --resolution resolved --note 'warned'
nagoya list-moderation-actions --moderator admin [--username bob]
```

Social configuration: `NAGOYA_CHAT_PM_FRIENDS_ONLY` (default true),
`NAGOYA_CHAT_MESSAGE_MAX_LEN` (default 2000), `NAGOYA_CHAT_HISTORY_LIMIT`
(default 1000). The server provisions the default public channels
(`#osu`, `#japanese`) idempotently at startup.

## PostgreSQL integration tests

Tests requiring a database skip cleanly unless `NAGOYA_TEST_DATABASE_URL`
is set:

```sh
docker run --rm -d --name nagoya-test-pg \
  -e POSTGRES_PASSWORD=postgres -e POSTGRES_DB=nagoya_test \
  -p 127.0.0.1:55432:5432 postgres:18-alpine

NAGOYA_TEST_DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55432/nagoya_test \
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

## macOS Stable interoperability laboratory (v0.4.2)

On macOS (Apple Silicon + Rosetta 2) the dedicated runtime manager is
`tools/osu-stable-opener-macos/` and the native debugging laboratory is
`tools/client-lab/macos/` (see their READMEs and
`docs/verification/macos-stable-environment.md`). It uses an isolated
prefix, a pinned Whisky Wine engine, a per-prefix trusted lab CA and a
containerized loopback-only TLS proxy on port 443/8443; no system trust
or DNS changes are made. The stable runbook is in
`docs/manual-verification.md` (§ osu!stable on macOS).

## Operational soak / hardening checks (v0.4.3)

Portable stdlib-only checks against a running server (also suitable for
the Ubuntu VPS; see `tools/client-lab/scripts/soak_test.py` header for all
variables):

```sh
NAGOYA_SOAK_USER=... NAGOYA_SOAK_PASSWORD=... \
NAGOYA_SOAK_BEATMAP_ID=91011 NAGOYA_SOAK_BEATMAP_MD5=<md5> \
NAGOYA_SOAK_PID=<server-pid> \
NAGOYA_SOAK_DATABASE_URL=postgres://... \
NAGOYA_SOAK_REPLAY_DIR=/path/to/replays \
python3 tools/client-lab/scripts/soak_test.py
```

It measures concurrent submissions, duplicate-token races, replay
upload/download storage growth, reconnect after dropped WebSocket, optional
token expiry (`NAGOYA_SOAK_TOKEN_TTL_SECS`, set to match the server), RSS,
file descriptors and PostgreSQL connections and prints JSON. The existing
`tools/client-lab/scripts/load_test.py` remains the high-throughput REST
load generator.

## Web platform development (v0.8.0)

The first-party web frontend lives in `web/` (SvelteKit 2 + Svelte 5 +
TypeScript, static SPA; ADR-0020). It consumes the backend API only.

```sh
cd web
npm ci
npm run dev        # Vite dev server on :5173; proxies /api, /oauth,
                   # /health, /ready to NAGOYA_API_TARGET
                   # (default http://127.0.0.1:8080 — start the backend first)
npm run check      # svelte-kit sync + svelte-check (TypeScript; must be clean)
npm run build      # static production build → web/build
```

Build-time configuration: `VITE_NAGOYA_API_BASE` (API base override),
`VITE_NAGOYA_OAUTH_CLIENT_ID` / `VITE_NAGOYA_OAUTH_CLIENT_SECRET`
(password-grant client identity; register a public client for
production). Serving the build in production is documented in
`docs/self-hosting.md` (same-origin static serving + API proxy).

New v0.8.0 backend endpoints useful during development:
`GET /api/v2/status`, `GET /health`, `GET /ready`,
`POST /api/v2/users` (registration; `NAGOYA_REGISTRATION_ENABLED=false`
disables), `GET /api/v2/news` (publish with `nagoya publish-news`),
`GET /api/v2/openapi.json`, `POST /api/v2/reports`.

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

## Quality engineering and release candidates

See [Quality engineering and release candidates](quality/engineering.md)
for CI gates, dependency policy, native packaging, checksum verification,
reproducibility limitations and the cross-client regression strategy.
