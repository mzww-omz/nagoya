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
| `NAGOYA_REGISTRATION_ENABLED` | `true` | v0.8.0: self-service registration (`POST /api/v2/users`); `false`/`0` disables it (403) |
| `NAGOYA_SHUTDOWN_GRACE_SECS` | `10` | v0.8.0: bounded graceful-shutdown connection drain after SIGTERM/Ctrl+C |
| `NAGOYA_WELCOME_MESSAGE` | `Welcome to Nagoya.` | Bancho login welcome notification text |
| `NAGOYA_CHAT_PM_FRIENDS_ONLY` | `true` | v0.3.0: direct messages require friendship |
| `NAGOYA_CHAT_MESSAGE_MAX_LEN` / `NAGOYA_CHAT_HISTORY_LIMIT` | service defaults | Chat message length / history retention bounds |
| `NAGOYA_MULTIPLAYER_MAX_ROOMS` / `NAGOYA_MULTIPLAYER_COUNTDOWN_SECS` / `NAGOYA_MULTIPLAYER_TICK_SECS` | `256` / `5` / `1` | Multiplayer room bound, match countdown, countdown sweeper interval |
| `NAGOYA_AVATARS_DIR` | unset | Operator-provided avatar files served on the legacy avatar host; unset = honest 404 |
| `NAGOYA_MEDIA_DIR` | unset | v0.10.0: writable local filesystem directory for user media (avatars, profile covers, beatmap covers, news artwork); unset disables media uploads/retrieval (honest 404/503) |
| `NAGOYA_MEDIA_MAX_UPLOAD_BYTES` / `NAGOYA_MEDIA_MAX_SOURCE_PIXELS` / `NAGOYA_MEDIA_ORPHAN_GRACE_SECS` | `8388608` / `24000000` / `3600` | Upload/archive byte bound, decoded source-pixel guard and orphan grace period |
| `NAGOYA_MEDIA_PER_USER_BYTES` / `NAGOYA_MEDIA_GLOBAL_BYTES` | `67108864` / `8589934592` | v0.11.0: per-user and global stored media budgets (quota exceeded answers 507) |
| `NAGOYA_MEDIA_UPLOADS_PER_MINUTE` / `NAGOYA_MEDIA_MAX_CONCURRENT_PROCESSING` | `12` / `2` | v0.11.0: per-user upload rate limit (429 when exceeded) and process-wide concurrent image decodes |
| `NAGOYA_WEB_ORIGINS` | unset | v0.11.0: comma-separated allowed `Origin` values for the browser realtime socket (`/api/v2/realtime/ws`); unset = same-host origins only |
| `NAGOYA_RANK_HISTORY_INTERVAL_SECS` / `NAGOYA_RANK_HISTORY_RETENTION_DAYS` | `3600` / `365` | v0.10.0 ranking snapshot cadence (min 60 s) and retention pruning window |

Numeric settings are **validated at startup** (v0.8.0): malformed
values abort with a clear error instead of silently falling back to
defaults, and unknown `NAGOYA_BEATMAP_PROVIDER` values are rejected.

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

Staff provisioning (v0.9.1 tier model): bootstrap the first
**administrator** with `nagoya create-user --username admin --admin`
(operator-trust provisioning on the server host). Administrators pass
every moderator check; granting/revoking the moderator privilege
(`add-moderator`, `POST /api/v2/mod/users/{id}/moderator`) requires an
acting administrator, and moderation actions cannot target accounts
of a higher staff tier than the actor. See `docs/security.md`
("Moderation authorization") and `docs/development.md`
("Administrative CLI").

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
  presence bridge + authenticated `/api/v2/users/lookup`); the
  multiplayer hub (`/signalr/multiplayer`) is implemented since v0.7.0
  (core room methods; matchmaking/ranked/referee remain unsupported
  with explicit errors) and the referee hub remains an honest 404.
- Replay growth is operator-managed (monitor `NAGOYA_REPLAY_DIR`; no
  automatic eviction yet); `lzma-rs` LZMA is valid but literal-only.
- Audible audio remains NOT TESTED (manual listening/calibrated loopback
  required); `osu-markasread.php` is integration-tested and shares read
  state with Lazer, but a Stable-triggered call was not observed. See
  `docs/verification/actual-client-report.md` final v0.4.3 section.

## Health, readiness and status (v0.8.0)

- `GET /health` — liveness: `200 ok` while the process serves HTTP.
- `GET /ready` — readiness: pings the storage backend (real `SELECT 1`
  on PostgreSQL); `200 ready` or `503 not ready: storage unreachable`.
  The process stays alive on 503 so orchestrators can observe the
  transition. Point your container/orchestrator health checks here.
- `GET /api/v2/status` — JSON status document for humans and the web
  platform: version, online player count, uptime, server time, storage
  backend label.
- `GET /api/v2/openapi.json` — curated OpenAPI document for the web
  platform API surface.

## Web platform (v0.8.0, ADR-0020)

The first-party web frontend lives in `web/` (SvelteKit 2 + Svelte 5 +
TypeScript, static SPA). It talks to the API only — no second backend.

```sh
cd web
npm ci
npm run build        # static output → web/build
```

Serve `web/build/` from the **same origin** as the API so browser
calls to `/api/...` need no CORS. Example nginx:

```nginx
location /api/   { proxy_pass http://127.0.0.1:8080; }
location /oauth/ { proxy_pass http://127.0.0.1:8080; }
location /health { proxy_pass http://127.0.0.1:8080; }
location /ready  { proxy_pass http://127.0.0.1:8080; }
location /       { root /srv/nagoya/web/build; try_files $uri /index.html; }
```

Game-client traffic (Bancho `POST /`, SignalR/WebSocket upgrades)
must keep proxying to the backend with Upgrade support, as before.
See `web/README.md` for development (`npm run dev` proxies to
`NAGOYA_API_TARGET`) and build-time configuration.

Self-service registration (`POST /api/v2/users`) is enabled by
default; set `NAGOYA_REGISTRATION_ENABLED=false` to disable it.
Registered accounts use the raw-password credential kind (web +
lazer OAuth login); osu!stable login requires operator-provisioned
stable-MD5 accounts (ADR-0005).

## Media storage and ranking history (v0.10.0)

- **Media directory**: set `NAGOYA_MEDIA_DIR` to a dedicated writable
  directory, separate from application assets and replay storage. Blob
  paths are derived from server-assigned numeric media IDs and normalized
  formats; uploaded filenames are never used as paths. Back up this
  directory together with PostgreSQL: metadata lives in `media_assets` /
  user, beatmap-cover and news references (migration 0019), while bytes
  live in the directory. Monitor disk usage; v0.11.0 adds enforced
  budgets (`NAGOYA_MEDIA_PER_USER_BYTES`, `NAGOYA_MEDIA_GLOBAL_BYTES`)
  and rate limits — see below. Deletion/replacement removes
  unreferenced assets and the maintenance task sweeps old orphans after
  the configured grace period. Serve media through Nagoya itself (the
  public `/api/v2/media/...` responses carry immutable caching headers);
  no CDN is required.

### Media quotas, backup and recovery (v0.11.0)

- **Quota configuration**: `NAGOYA_MEDIA_PER_USER_BYTES` (default
  64 MiB) caps each user's stored media; `NAGOYA_MEDIA_GLOBAL_BYTES`
  (default 8 GiB) caps total storage; `NAGOYA_MEDIA_UPLOADS_PER_MINUTE`
  (default 12) rate-limits uploads per user (429 when exceeded);
  `NAGOYA_MEDIA_MAX_CONCURRENT_PROCESSING` (default 2) bounds concurrent
  image decodes. Quota exhaustion answers **507** with the used/limit
  bytes; rate limiting answers **429** with a retry hint. Uploads by
  the same user serialize so concurrent requests cannot exceed the
  quota.
- **Visibility**: users see their own usage vs limits at
  `GET /api/v2/auth/media-usage`; moderators see global usage, limits
  and the heaviest owners at `GET /api/v2/mod/media/usage` (no
  filesystem paths are exposed) and can run the bounded orphan sweep
  at `POST /api/v2/mod/media/cleanup`.
- **Backup**: back up `NAGOYA_MEDIA_DIR` together with the PostgreSQL
  database (metadata and references live in `media_assets`,
  `beatmapset_covers`, `users.avatar_media_id` /
  `profile_cover_media_id`, `news_posts.art_media_id`). Blob paths are
  `<media_dir>/<media_id>/<variant>.<ext>`; a consistent snapshot of
  both stores is required (stop writes or use filesystem snapshots).
- **Restoration**: restore the database and the media directory
  together; media IDs in metadata must match the restored blob paths.
  Missing blobs answer honest 404s; orphaned metadata rows are removed
  by the orphan sweep after the grace period.
- **Recovery from quota exhaustion**: raise the relevant budget, or
  have users remove media (avatar/cover removal frees quota
  immediately when unreferenced); run the moderator orphan cleanup to
  reclaim unreferenced assets.
- **No S3 dependency**: filesystem storage is the supported self-hosting
  backend in v0.10.0. The `MediaBlobStore` port is the extension point
  for future object-storage adapters.
- **Beatmap artwork**: operators may supply authorized cover images or
  `.osz` archives as `NAGOYA_BEATMAPS_DIR/<set_id>/cover.{jpg,jpeg,png,webp}`
  or `cover.osz`; startup imports missing covers through the normal
  validation bounds. Moderators can also upload/replace/remove covers from
  the API/UI. The server never downloads or scrapes external artwork.
- **Ranking history**: snapshots are recorded periodically into
  `rank_history` (migration 0020) starting at deployment; earlier periods
  are never backfilled. Retention pruning bounds growth
  (`NAGOYA_RANK_HISTORY_RETENTION_DAYS`). Snapshot failures are logged and
  do not affect live rankings.
- **Uploads and CSRF**: avatars/profile covers accept bearer or web cookie
  sessions; cookie writes require `X-CSRF-Token`. Beatmap/news artwork and
  news management require moderator privileges enforced server-side.
  Ensure your reverse proxy allows multipart uploads within the configured
  bound (default 8 MiB; beatmap archive route allows up to 32 MiB body
  limit and the service still enforces its own configured bound).

## News and announcements (v0.8.0)

```sh
# Publish (requires an acting moderator account):
./target/release/nagoya publish-news --moderator admin \
    --title "Scheduled maintenance" --body "…markdown…"

# List:
./target/release/nagoya list-news
```

Posts are served by `GET /api/v2/news` (lazer client contract shape)
and the web platform. Bodies are markdown, emitted verbatim as
`content_markdown`; see `docs/protocol/lazer.md` §8 for the documented
deviations from osu-web. Moderators can also manage drafts/published
posts and artwork through `/api/v2/mod/news` and the web `/mod/news` page
(v0.10.0); both reuse the same news service and require the moderator
privilege.

## Container deployment (v0.8.0)

A multi-stage `Dockerfile` (unprivileged runtime user, curl liveness
healthcheck against `/health`) and `compose.example.yaml`
(PostgreSQL 18 + server, optional nginx for the web build) are
provided:

```sh
docker build -t nagoya:latest .
docker compose -f compose.example.yaml up -d
```

The image contains only the `nagoya` binary; mount operator data
(media directory, replays, beatmap content, OAuth client registry, and
the optional legacy cipher helper for stable score submission) as
volumes and set the corresponding `NAGOYA_*` variables. The example
compose file mounts `nagoya-data` at `/home/nagoya/data` and points
`NAGOYA_MEDIA_DIR` at `/home/nagoya/data/media`; the image creates that
directory owned by the unprivileged runtime user. The example
compose file binds to localhost — terminate TLS on your reverse
proxy as described in the production checklist. Change all example
credentials before any real deployment.
