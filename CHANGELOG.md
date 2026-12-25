# Changelog

All notable changes to Nagoya are documented here. Versions follow the
roadmap milestones; compatibility claims carry evidence levels per
ADR-0006 (see [docs/compatibility.md](docs/compatibility.md)).

## [Unreleased] — `feat/v0.11.0` — "Community Operations & Real-time"

v0.11.0 is a production-oriented community operations and real-time
milestone on top of v0.10.0 (merged via PR #22), moving Nagoya toward
its first public release rather than expanding the feature set. All
new browser-facing contracts are **Nagoya extensions** (no upstream
client uses them); existing Stable/Lazer wire contracts are unchanged
and default configurations preserve pre-v0.11.0 behavior exactly.
Full evidence:
[docs/verification/v0.11.0-community-operations.md](docs/verification/v0.11.0-community-operations.md).

### Added

- **Browser realtime socket (Phase A)** — `GET /api/v2/realtime/ws`
  (Nagoya extension): cookie-session or bearer authentication resolved
  before the upgrade, strict Origin validation (`NAGOYA_WEB_ORIGINS`,
  default same-host only), heartbeat with stale-peer close, periodic
  session revalidation (revoked/expired sessions receive close code
  4001), per-send timeouts against slow consumers, bounded source
  queues and graceful-shutdown close (1001). Events reuse the shared
  infrastructure — the nagoya-social per-session outbox (new
  `FriendAdded`/`FriendRemoved`/`NotificationsRead` variants), the
  nagoya-multiplayer outbox (room participant/lifecycle hints) and
  the PresenceService broadcast (friend online/offline) — translated
  to JSON hints (`snapshot`, `notification.new`, `notifications.read`,
  `notifications.count`, `friend.*`, `presence`, `room.*`). The REST
  API remains authoritative; clients reconcile after reconnecting.
- **Frontend realtime manager (Phase A)** — `web/src/lib/realtime.ts`:
  single shared connection, exponential backoff with jitter,
  synthetic `reconnected` reconciliation event, session-ended
  handling. Integrated into the notification bell, notifications
  page, friends page (live presence), multiplayer list and room
  details; bounded polling remains as the fallback while disconnected.
- **Notification & privacy preferences (Phase B)** — persistent,
  server-enforced per-user preferences (migration `0021_user_preferences.sql`,
  memory + PostgreSQL adapters): notification categories (direct
  messages, channel mentions, community/moderation), profile
  visibility, online-presence visibility, direct-message permissions
  and multiplayer-invite permissions. Defaults preserve pre-v0.11.0
  behavior on every axis. Enforcement applies to notification
  generation, PM acceptance (the operator's global `pm_friends_only`
  remains a floor), multiplayer invites (new `InvitePolicy` port),
  profile views (404 like restricted accounts), user search, presence
  indicators across profile/lookup/rankings/room surfaces and
  realtime presence events; moderators retain mandatory access.
  Endpoints: `GET/PUT /api/v2/auth/preferences`; settings UI sections
  with persistent load/save and honest states.
- **Media quotas & abuse prevention (Phase C)** — configurable
  per-user (64 MiB) and global (8 GiB) storage budgets, per-user
  upload rate limit (12/min, bounded token buckets), bounded
  concurrent image processing (decoding moved to `spawn_blocking`
  behind a semaphore) and per-owner upload serialization so quota
  check-and-commit stays correct under concurrency. New errors:
  `RateLimited` (429), `QuotaExceeded` (507). Operator/self
  visibility: `GET /api/v2/auth/media-usage`,
  `GET /api/v2/mod/media/usage` (no filesystem paths),
  `POST /api/v2/mod/media/cleanup` (bounded orphan sweep; referenced
  assets are never deleted). Existing decoded-image validation,
  metadata stripping, pixel limits and archive protections unchanged.
- **Moderation operations (Phase D)** — report resolution/dismissal
  now records audit actions (`report_resolved`/`report_dismissed`
  against the reported user with the bounded moderator note);
  `POST /api/v2/mod/reports/bulk-resolve` (bounded at 50 ids) with
  honest per-item outcomes — partial success is never presented as
  complete success.

### Changed

- Workspace crate version 0.4.2 → 0.5.0; web package aligned to the
  milestone (0.11.0).

### Verification

- See the v0.11.0 verification report for the complete gate status.
  Actual-client laboratory runs are **BLOCKED** in this environment
  (no client binaries; lab tooling targets macOS/Wine) — the
  compatibility gate remains **OPEN**. All v0.11.0 changes are
  behavior-preserving under default configurations, verified by the
  full synthetic suite.

## [Unreleased] — `feat/v0.10.0` — "Media & Community" (2026-12-25)

v0.10.0 builds on the approved web platform (`feat/web-rebuild`) and
`fix/v0.9.1`. Full evidence:
[docs/verification/v0.10.0-media-community.md](docs/verification/v0.10.0-media-community.md).

### Added

- **Media subsystem (P0, migration `0019_media.sql`)** — domain media types
  (`nagoya-domain::media`), `MediaService` + `MediaRepository` /
  `MediaBlobStore` ports (`nagoya-core::media`), memory/PostgreSQL metadata
  adapters and `FileMediaBlobStore` / `MemoryMediaBlobStore`
  (`nagoya-storage`). JPEG/PNG/WebP uploads are decoded with explicit
  dimension/allocation limits, re-encoded to JPEG/PNG (stripping EXIF/GPS
  and all embedded metadata), resized per kind with thumbnails, and stored
  at server-assigned numeric paths using atomic temp+rename writes.
  Bounded untrusted `.osz`/zip cover extraction (512 entries, 8 MiB entry,
  traversal/absolute-name rejection). Public immutable delivery
  `GET /api/v2/media/{id}/{variant}` with long-lived cache headers,
  ETag/304 and `nosniff`. Reference-checked replacement/removal and bounded
  orphan cleanup (`NAGOYA_MEDIA_DIR`, upload/pixel/grace environment
  controls). Filesystem storage is the self-hosting default; optional
  S3-compatible storage remains a documented future adapter (not needed
  for mandatory-infrastructure-free self-hosting).
- **Avatars and profile covers (P0)** — `POST|DELETE /api/v2/auth/avatar`
  and `/api/v2/auth/profile-cover` (bearer or cookie + CSRF), persistent
  user media references, `/api/v2/media/...` URLs in profile/API users,
  default fallbacks preserved, and `ImageUploadField` with live canvas crop
  preview, zoom/pan, upload progress/error states and refresh/remove in
  `/settings` plus profile/public rendering everywhere `Avatar` is used.
- **Beatmap artwork (P0)** — moderator `POST|DELETE
  /api/v2/mod/beatmapsets/{set_id}/cover` (image or bounded archive),
  beatmapset `covers` decoration across search/details/batch/score
  includes/room events, `BeatmapCard` and detail hero rendering, and
  startup import of authorized local `NAGOYA_BEATMAPS_DIR/<set_id>/cover.*`
  or `cover.osz` artwork when a media directory is configured. No scraping
  or remote fetching.
- **Accurate player statistics (P1)** — all-score `grade_counts`
  (SS/S/A/B/C/D/F across the whole bucket, not a best/latest sample),
  true `maximum_combo`, and `country_rank` in profile statistics, via new
  `ScoreRepository`/`RankingService` operations in memory and PostgreSQL.
  Unsupported lifetime play time is omitted, never zero-filled.
- **Rank history (P1, migration `0020_rank_history.sql`)** — periodic
  background snapshots of ranked non-restricted players per ruleset with
  idempotent composite-key storage, bounded retention pruning
  (`NAGOYA_RANK_HISTORY_INTERVAL_SECS` default 3600,
  `NAGOYA_RANK_HISTORY_RETENTION_DAYS` default 365), memory + PostgreSQL
  adapters, public `GET /api/v2/users/{user}/rank-history/{mode}`, and a
  compact themed SVG chart on profiles with honest pre-collection empty
  state.
- **Web notifications (P1)** — real notification bell popover and
  `/notifications` page backed by the existing notification bundle:
  unread badge/count, unread/read states, mark one/mark all read, links to
  associated resources, session-aware loading and focus/poll refresh.
  Existing notification endpoints accept web cookie sessions; cookie
  mark-read writes are CSRF-protected. Lazer notifications WebSocket is
  unchanged.
- **Community & multiplayer web (P1)** — `/friends` page with player
  search, add/remove friend, block/unblock, mute/unmute and an honest
  privacy note; cookie + CSRF support on existing friends/blocks endpoints;
  new `GET/POST /api/v2/mutes` and `DELETE /api/v2/mutes/{id}`; room details
  include full `participants` roster (avatar, team, readiness, mods,
  connection) respecting private-room visibility; new
  `GET /api/v2/rooms/{id}/matches` reads existing durable match results;
  multiplayer playlist cover thumbnails; moderation report/audit identity
  enrichment.
- **News management (P1)** — moderator endpoints under `/api/v2/mod/news`
  (list including drafts, create draft/published, edit, publish/unpublish,
  delete, artwork upload/remove), drafts via existing `visible = false`,
  artwork attachment referencing media assets, public news JSON
  `artwork_url`/`artwork_thumb_url`, artwork in `NewsCard` and article
  view, and `/mod/news` management UI with safe Markdown preview using the
  existing escaping renderer. Existing `publish-news` CLI and `NewNewsPost`
  remain compatible.
- **Archive dependency hardening** — bounded beatmap-archive extraction uses
  `zip` 9.10.1 (clearing the zip 2.6.1 RustSec advisories) and validates
  local/central header consistency before reading entries, in addition to
  bounded sizes and traversal/name checks.
- **OpenAPI/protocol documentation** — curated OpenAPI 3.0.3 extended with
  all v0.10 web/media/moderation/social endpoints and schemas; ADR-0021
  records the media/rank-history/community design.

### Changed

- User JSON adds `avatar_url` media URL (placeholder only when no uploaded
  avatar exists) and profile `cover` media URL; profile `statistics` adds
  `grade_counts`, `country_rank`, `maximum_combo`; news posts add optional
  artwork URLs; room details add `participants`; beatmapset JSON gains
  `covers` when artwork is attached.
- Beatmap/room/score JSON cover decoration is added without changing
  existing field names or client response shapes; unsupported/empty data
  remains honest.
- Search query parameters are URL-decoded server-side (fixes encoded
  usernames from the web search box).
- Web nav bell opens notifications (not news); user/mobile menus link
  friends/notifications/news management; footer links friends.

### Tests

- Core media unit tests (normalization/resize/metadata stripping, corrupt
  and oversized inputs, bounded archive extraction/traversal rejection).
- Storage media service suite (avatar/cover/beatmap/news lifecycle,
  reference cleanup, orphan sweep) and real PostgreSQL + filesystem
  migration/lifecycle test.
- Rank-history/statistics correctness tests (memory + real PostgreSQL):
  all-score grade/combo aggregation, country rank/restricted exclusion,
  idempotent snapshots, restricted-player exclusion before rank assignment,
  retention pruning, reconnect persistence, API response and 404s.
- Gateway HTTP tests for media auth/CSRF/ownership/ETag/304, invalid
  images/archives, beatmap artwork decoration, news draft/publish/artwork
  lifecycle, notification/friends/blocks/mutes cookie auth + CSRF.
- Playwright E2E extended to 27 desktop/mobile tests covering avatar and
  cover upload/replace/remove, profile stats/history, beatmap/news artwork,
  notifications read states, friends/privacy controls, moderator news
  management, media caching and responsive layouts.

### Limitations (honest)

- Optional S3-compatible storage adapter, per-user notification
  preferences, per-user profile privacy settings and per-user media quotas
  are not implemented in this milestone.
- Lifetime play time is not stored and is not shown/zero-filled.
- Rank history collection begins at deployment; earlier periods are never
  fabricated.
- Web notifications use on-open/focus/poll refresh (no new browser
  WebSocket client); lazer keeps its existing notifications socket.

## [Unreleased] — `fix/v0.9.1` — "Verification & Reliability"

v0.9.1 is a verification and defect-correction milestone on top of
v0.9.0 (`feat/v0.9.0`, not yet merged). No client-facing game protocol
contract was modified. Full evidence:
[docs/verification/v0.9.1-verification.md](docs/verification/v0.9.1-verification.md).

### Added

- **Nagoya UI — reference-driven component gallery** — rebuilds the
  rejected dashboard-like gallery in `web/prototype/` as a
  seven-component review build following osu!web's design principles:
  hue-derived tinted surfaces/text/header/state tokens for five section
  themes with per-theme saturation and pinned-header lightness, cover-led
  beatmap cards (six CC0 Art Institute of Chicago artworks), soft individual
  ranking rows with flags and DiceBear Lorelei avatars, expressive grade
  medals with Font Awesome category icons, fixed-column score bands,
  integrated header tabs and soft pagination. Craftsmanship pass: intentional
  Quicksand (display/numerals) + Nunito (body/meta) pairing; beatmap cards
  now pair title/status on the head row, ruleset chips and sorted difficulty
  dots on the foot row, and cover long-title, four-ruleset, nine-difficulty
  and missing-cover fixtures; ranking rows use fixed table layout, aligned
  columns, click/Enter/Space selection and no nested scroll; score rows hold
  a fixed 132px mods segment and aligned accuracy/pp columns regardless of mod
  count; the navigation hero uses a crisp four-panel cover collage with a
  layered theme tint instead of heavy blur, and pins after 28px as a compact
  solid theme-coloured bar (osu!web `nav2` behaviour). Brand logo is the
  owner-supplied `~/Downloads/nagoya.svg`, committed unchanged as
  `assets/img/nagoya-logo.svg` and used for navigation and favicon. All
  interface, ruleset, mod and grade icons come from Font Awesome Free 6.7.2
  Solid (CC BY 4.0; 33 icons, no hand-drawn paths); also uses self-hosted
  Quicksand + Nunito (OFL), MIT flag SVGs and DiceBear Lorelei avatars
  (CC0), fully credited in `web/prototype/assets/CREDITS.md`. No homepage,
  backend calls or production SvelteKit changes; visual approval still
  required. See `docs/research/web-design-direction.md`, `DESIGN.md` and
  `web/prototype/README.md`.

- **Production web frontend on the approved design system** — converts
  the accepted gallery into reusable, typed Svelte 5 components under
  `web/src/lib/components/` (`GlobalNav`, `CompactNav`, `PageHeader`,
  `SectionTabs`, `RulesetTabs`, `Pagination`, `BeatmapCard`, `RankingRow`,
  `ScoreRow`, `GradeIndicator`, `ModIndicator`, `DifficultyIndicator`,
  `RulesetIndicator`, `PlayerIdentity`, `Avatar`, `CountryFlag`, `Icon`,
  `StatePanel`, `NewsCard`, `RoomCard`) backed by frozen tokens in
  `web/src/lib/styles/tokens.css`. Implements production pages for home,
  player profiles, beatmap browser/details, global + country rankings,
  multiplayer rooms, news listing/articles, login/registration, account
  settings + sessions, moderation, server status and error routes using
  real API data, HttpOnly cookie sessions/CSRF and honest empty/unavailable
  states for capabilities the API does not provide (profile covers,
  avatars, beatmap covers, rank history, playlist match history, image
  artwork). Adds Playwright desktop/mobile E2E + visual-system assertions,
  production screenshots in `web/screenshots/`, and keeps the approved
  component gallery in `web/prototype/` as the regression reference.

### Fixed

- **Compose deployment with PostgreSQL 18** — `compose.example.yaml`
  mounted the database volume at the legacy `/var/lib/postgresql/data`
  path, which PostgreSQL 18+ images refuse to start with (data now
  lives in major-version-specific subdirectories, docker-library/
  postgres PR #1259). The mount moved to `/var/lib/postgresql`.
  Found during v0.9.1 deployment verification; fixed and verified
  end-to-end via `docker compose up` (db healthy, migrations applied,
  register/login, data preserved across db restart).
- **Migration test regression (PR #20 CI failure)** — the migration
  upgrade test hardcoded expected versions `1..=17` and broke when
  migration 0018 landed; it now derives expectations from the
  migrations directory and asserts the 0018 column/constraint
  (`6629278`).
- **Trusted-proxy fail-closed** — `TrustedProxies::resolve_client_ip`
  previously dropped malformed `X-Forwarded-For` entries and continued
  (contradicting its documentation); it now fails closed to the peer
  address on ANY malformed entry, preventing spoofed client identity
  via mixed valid/garbage chains (`0fb6868`).
- **Session revocation completeness** — password change previously
  revoked only the newest 100 other sessions; it now revokes ALL other
  sessions. Per-session revocation (`DELETE /auth/sessions/{id}`) now
  resolves ownership by direct ID lookup instead of a bounded listing
  (`c8554d9`).
- **Moderation privilege escalation** — moderator management was
  available to any moderator (self-escalation path); a new
  administrator tier (`ClientPrivileges::is_admin`, CLI
  `create-user --admin`) now gates `set_moderator`, and all
  moderation actions enforce actor-rank ≥ target-rank so moderators
  cannot act on protected/administrator accounts (`55711ff`).

### Changed

- **Beatmapset search sorting** — `GET /api/v2/beatmapsets/search` now
  honors stored-metadata sort orders (`title`, `artist`, `creator`,
  `difficulty`, `ranked`, `updated`, default/`relevance`) in the local and
  mock set providers before pagination, and fails closed with an empty
  result for orderings without stored data (`rating`, `plays`,
  `favourites`, `nominations`) instead of echoing and ignoring `sort`.
  OpenAPI and `docs/protocol/lazer.md` document the subset.
- **Country rankings filter pushdown** — `?country=XX` filtering moved
  from the gateway layer into storage queries
  (`ScoreRepository::global_ranking_sorted_in_country`, memory +
  PostgreSQL adapters): correct pagination after filtering, accurate
  positions, per-entry `country_rank`, total = filtered count,
  restricted users excluded. Global (unfiltered) rankings unchanged
  (`9e52fa9`).

### Verification

- Migration 0018 verified against real PostgreSQL 16 (fresh init,
  0017→0018 upgrade, NULL preservation, CHECK constraint, index).
- Actual osu!lazer client lab run: login, session persistence,
  notifications WebSocket, presence, public chat, news, rankings,
  beatmap metadata, full score-submission chain, disconnect/reconnect
  — PASS. DMs, multiplayer match lifecycle, and the stable client
  remain NOT TESTED.
- Web E2E: 19/19 scenarios PASS in headless Chromium against the live
  backend with PostgreSQL.
- Production web frontend: 20/20 Playwright desktop/mobile E2E + visual-
  system checks PASS against the real local backend + PostgreSQL 16.15
  lab database; `npm run check` (0 errors/0 warnings), `npm run build`,
  Impeccable detector (0 findings on `web/src` and `web/prototype`),
  Rust fmt/clippy and affected-crate tests all pass. Screenshots and honest
  API limitation inventory: `docs/verification/web-frontend.md`,
  `web/screenshots/` and `web/README.md`.
- Release readiness is **not established**: actual-client gaps remain
  (see the verification report).

## [Unreleased] — `feat/v0.9.0` — "Online Services & Web Hardening"

v0.9.0 hardens the web platform's authentication architecture (HttpOnly
cookie sessions replacing localStorage bearer tokens, CSRF protection,
trusted-proxy configuration), exposes the existing moderation service
over a first-party HTTP API, and introduces optional user-controlled
country codes with country-filtered rankings. All new behavior is
integration-tested (synthetic clients over real HTTP); no client-facing
game protocol contract was modified.

### Added

- **Web session architecture (Phase 1)** — HttpOnly cookie sessions
  replacing localStorage bearer tokens:
  - `POST /api/v2/auth/login` — web login; sets `nagoya_session`
    (HttpOnly, SameSite=Lax, Secure in production) + `nagoya_csrf`
    (JS-readable double-submit) cookies. Fresh token per login
    (session-fixation prevention). Account-enumeration-resistant
    errors (no user/credential distinction).
  - `POST /api/v2/auth/logout` — revoke current session, clear cookies.
  - `POST /api/v2/auth/logout-all` — revoke all user sessions.
  - `GET /api/v2/auth/sessions` — list own sessions (with `current`
    marker).
  - `DELETE /api/v2/auth/sessions/{id}` — revoke own session
    (ownership-checked; no cross-user enumeration).
  - `POST /api/v2/auth/password` — safe password change (verifies
    current; revokes other sessions on success; RawPassword accounts
    only per ADR-0005).
  - `GET /api/v2/auth/me` — current web identity (cookie or bearer).
  - CSRF double-submit protection: state-changing cookie-authenticated
    requests must echo `nagoya_csrf` in `X-CSRF-Token`; bearer auth
    exempt (not ambient authority).
- **Trusted proxy configuration (Phase 1)** — `NAGOYA_TRUSTED_PROXIES`
  (comma-separated IPs/CIDRs, fail-fast on malformed entries).
  `X-Forwarded-For` is honored only when the direct peer is a trusted
  proxy (walked right-to-left, skipping trusted hops); otherwise
  forwarding headers are ignored (anti-spoofing). Both gateways
  updated. `nagoya_auth::TrustedProxies` with 9 unit tests.
- **Moderation & administration HTTP API (Phase 3)** — first-party
  moderation dashboard endpoints backed by the shared `nagoya-social`
  service; all authorization enforced server-side
  (`require_moderator`), CSRF-protected for cookie auth:
  - `GET /api/v2/mod/reports` (status/limit filters), `GET
    /api/v2/mod/reports/{id}`, `POST /api/v2/mod/reports/{id}/resolve`
  - `POST /api/v2/mod/users/{id}/restrict` / `unrestrict` / `silence` /
    `unsilence` / `sessions/revoke` / `moderator` (grant/revoke)
  - `GET /api/v2/mod/actions` (audit log), `GET /api/v2/mod/overview`
    (real counts, no fabricated metrics)
- **Country codes & country-filtered rankings (Phase 4)** —
  `nagoya_domain::CountryCode` (validated ISO 3166-1 alpha-2, incl.
  XK); `User.country_code: Option<CountryCode>` (optional,
  user-controlled, never inferred from IP); migration 0018
  (`users.country_code` + format CHECK + partial index);
  `PUT /api/v2/auth/country`; `GET /api/v2/rankings/{mode}/{type}?country=XX`
  filter; `country_code` emitted in `GET /api/v2/me`,
  `GET /api/v2/auth/me` and `user_compact_json`.
- **Web frontend (Phase 1f + 5)** — migrated from localStorage tokens
  to cookie sessions (`credentials: 'include'`, automatic CSRF header);
  new `/settings` page (profile, country selection, password change,
  session management with per-session revoke, logout-all); new `/mod`
  moderation dashboard (overview stats, report queue with
  resolve/dismiss, audit log, quick restrict/silence).
- **Storage ports** — `SessionRepository::list_sessions_by_user` +
  `revoke_all_user_sessions`; `UserRepository::update_credential` +
  `set_country` (memory + PostgreSQL adapters).
- **Services** — `AccountService::change_password` + `set_country`;
  `SessionService::list_by_user` + `revoke_all_for_user`;
  `SocialService::find_report` (moderator-gated).

### Changed

- `client_ip` (both gateways) now takes `&TrustedProxies`; forwarding
  headers ignored from untrusted peers (previously XFF was used as a
  fallback when connect info was absent).
- `User` domain struct gains `country_code: Option<CountryCode>`
  (existing accounts default to `None`; backward compatible).
- Rankings `country` query parameter is now honored (was 400); the
  `country` ranking *type* remains an honest 404 (no country-vs-country
  aggregation stored).
- Web frontend `api.ts` request helper: `credentials: 'include'` +
  automatic `X-CSRF-Token` on mutating methods; `auth.ts` session
  store tracks the user object instead of a raw token.

### Security

- Session tokens no longer accessible to JavaScript (HttpOnly cookies).
- CSRF protection on all cookie-authenticated state-changing endpoints.
- Forwarding-header spoofing prevented via trusted-proxy allowlist.
- Password change requires current password and revokes other sessions.
- Session revocation is ownership-checked (no cross-user enumeration).
- Moderation authorization enforced server-side; UI hiding is not a
  security boundary.

### Verification

- 13 web auth integration tests (cookie attributes, CSRF accept/reject,
  bearer exemption, enumeration resistance, session lifecycle, password
  change flow, fixation prevention).
- 11 moderation integration tests (401/403 boundaries, privilege
  escalation prevention, CSRF, audit trail, full moderation lifecycle).
- 9 trusted-proxy unit tests (IPv4/IPv6, CIDR, chain walking,
  spoofing prevention).
- 3 country-code unit tests (valid/invalid/all-list).
- `cargo fmt --check`, `cargo clippy -D warnings` clean;
  `svelte-check` 0 errors / 0 warnings; web production build succeeds.

## [Unreleased] — `feat/v0.8.0` — "Backend & Web Foundation" (2026-12-24)

v0.8.0 completes the backend gaps found by the phase-0 audit and
establishes the first-party web platform: new web API foundation
endpoints (server status, health/readiness probes, self-service
registration, operator-published news, a curated OpenAPI document), a
reports wire endpoint, and a SvelteKit web frontend (`web/`) that talks
to the Rust backend exclusively through its documented API. All new
behavior is integration-tested (synthetic clients over real HTTP +
live PostgreSQL 18); the web frontend is verified in a real headless
Chromium against the live backend (pages render real API data;
register → auto-login flow passes; zero console/page errors).
Actual game-client behavior is unchanged and remains at its previous
evidence levels.

### Added

- **`GET /api/v2/status`** — public server status document (version,
  online player count from shared presence, uptime, server time,
  optional storage backend label).
- **`GET /health` / `GET /ready`** — plain-text liveness and readiness
  probes; readiness pings the storage backend (real `SELECT 1` on
  PostgreSQL) and answers 503 when unreachable while the process stays
  alive.
- **`POST /api/v2/users`** — self-service registration (Nagoya-defined
  contract; disjoint method from the existing GET batch lookup).
  RawPassword credential kind per ADR-0005 (web + lazer OAuth login;
  stable login keeps requiring operator-provisioned stable-MD5
  accounts). Validated input, consistent `{"error": ...}` responses,
  per-IP rate limiting (bounded bucket map), minimum password length
  8, operator toggle `NAGOYA_REGISTRATION_ENABLED=false`.
- **News system** — migration 0017 `news_posts`, `NewsRepository` port
  (memory + PostgreSQL adapters), `NewsService`, and `nagoya
  publish-news` / `nagoya list-news` CLI commands (publish requires an
  acting moderator). `GET /api/v2/news` now serves real posts in the
  pinned client's `GetNewsResponse` shape (documented deviations:
  Nagoya-defined `(published_at, id)` cursor object, markdown
  `content_markdown` include, omitted `edit_url`/`first_image`,
  preview derived from the body); `GET /api/v2/news/{id}` serves a
  single post. Without a service the pre-v0.8.0 honest empty listing
  is preserved.
- **`GET /api/v2/openapi.json`** — curated OpenAPI 3.0.3 document for
  the web platform surface, built from typed Rust data at request time.
- **`POST /api/v2/reports`** — user and chat-message reports per
  osu-web `ReportsController@store` (ppy/osu-web @ 110e9d0) and ppy/osu
  @ 88a1332 `ChatReportRequest`/`UserReportRequest`; resolves message
  authors via a new `find_message_by_id` storage port; resolves
  compatibility limitation #21 (reports previously had no wire
  endpoint).
- **Web frontend** (`web/`) — SvelteKit 2 + Svelte 5 (runes) +
  TypeScript static SPA: home, rankings, user profiles with score
  listings, beatmap browser + set details, news, server status, login
  and registration. Original Swiss/Metro design (see `web/README.md`).
- **Container deployment** — multi-stage `Dockerfile` (unprivileged
  runtime user, curl liveness healthcheck), `.dockerignore`, and
  `compose.example.yaml` (PostgreSQL + server + optional nginx web).
- **Fail-fast configuration validation** — numeric `NAGOYA_*`
  settings abort startup with clear errors on malformed values
  (previously silent fallback to defaults); unknown
  `NAGOYA_BEATMAP_PROVIDER` values are rejected.
- **Bounded shutdown drain** — `NAGOYA_SHUTDOWN_GRACE_SECS` (default
  10) bounds the graceful-shutdown connection drain.

### Fixed

- **OAuth password grant rate limiting** now keys the shared account
  limiter by the real client IP (peer address with `X-Forwarded-For`
  fallback, mirroring the Bancho gateway) instead of the constant
  `"lazer"`, matching the per-IP+username policy already documented in
  `docs/security.md`.
- Stale metadata-hub comments claiming Nagoya has no multiplayer rooms
  (rooms exist since v0.6.0; the honest empty per-playlist-item stats
  array is retained with a corrected rationale).

### Verification

- Workspace suite green; new integration suites: reports (7
  scenarios), web platform/status/registration/OpenAPI (9), news (5),
  plus PostgreSQL adapter tests for news and message lookup against a
  real PostgreSQL 18 (migration 0017 applies cleanly; the 0014→0017
  upgrade test updated).
- Live binary smoke tests: health/ready/status/register/login
  round-trip; CLI publish-news → API listing/show against PostgreSQL;
  config validation failures; SIGTERM drain (~124 ms).
- Web frontend: `svelte-check` 0 errors / 0 warnings; production build
  succeeds; real headless-Chromium run against the live backend
  (home/rankings/profile/status/news render real API data;
  register → auto-login → session flow passes; zero console/page
  errors).

## [Unreleased] — Backend-only repository restructuring (2026-12-24)

Nagoya is now maintained as a backend-only repository (ADR-0019).
Standalone game-client development continues independently outside this
repository.

### Removed

- Standalone client crates and workspaces (`crates/nagoya-client-*`),
  including client rendering, gameplay, audio, input, motion, skin,
  replay, resources, UI, benchmarks, tests, and embedded assets.
- Client-specific documentation, ADRs, verification reports, implementation
  journals, and skin-research laboratory scripts/fixtures.
- Client-only local/remote branches and worktrees, client system-dependency
  CI setup, and workspace/lockfile entries.
- Client-only commits pruned during the history rewrite; backend changes
  from mixed backend/client commits were preserved.

### Changed

- Repository history rewritten with `git-filter-repo` so no standalone
  client implementation paths remain reachable from retained branches or
  tags (ADR-0019); backend workspaces, migrations, protocol compatibility,
  actual-client verification tooling, and deployment infrastructure are
  preserved.
- Project documentation updated to backend-only scope, with future web
  platform, API, performance, reliability, and maintainability work in
  scope.

## [Unreleased] — `feat/v0.7.0` — "Multiplayer Maturity & Compatibility"

v0.7.0 matures the v0.6.0 multiplayer foundation: 16 audited stable
multiplayer defects fixed, the researched lazer SignalR `/multiplayer`
hub implemented on the shared `MultiplayerService`, the room REST
surface completed, and 7 notification defects fixed. New and changed
behavior is integration-tested (synthetic clients over real
HTTP + WebSocket + live PostgreSQL; codec byte-exact against the
independent research fixtures), and the lazer login, hub connect,
lounge listing and room creation flows are **actual-client verified**
(2026-12-21 lab run, which also found and fixed one real defect —
see Fixed); stable actual-client and full match-journey verification
remain NOT TESTED/BLOCKED (see
`docs/verification/actual-client-report.md`, v0.7.0 section).
Semantics and deviations: `docs/protocol/multiplayer.md` §4, ADR-0016
amendments and ADR-0018.

### Added

- **Realtime room event log** (v0.7.0 follow-up):
  `GET /api/v2/rooms/{room}/events` per osu-web `RoomsController@events`
  / `RealtimeRoomEventTransformer` and osu-server-spectator
  `MultiplayerEventDispatcher`: typed events (`room_created`,
  `room_disbanded`, `player_joined`, `player_left`, `player_kicked`,
  `host_changed`, `game_started` with `room_type`/`slots`/`teams`
  detail, `game_aborted`, `game_completed`), durable memory +
  PostgreSQL repository (migration 0016), ascending event ordering,
  `limit` clamp 1..101, `after` precedence over `before`, private-room
  visibility matching room details and 422 for playlist rooms.
  Response includes referenced `beatmaps`/`beatmapsets`, `playlist_items`
  with `details` and `scores`, base `room`, and referenced `users`.
  2 HTTP integration scenarios + real PostgreSQL persistence test.
  Closed ephemeral rooms retain durable event rows but answer 404 via
  REST (documented deviation).
- **Verified notification generation and live push** (v0.7.0
  follow-up): PM messages generate `channel_message` notifications and
  public-channel `@username` mentions generate `channel_mention`
  notifications per osu-web `Message::dispatchNotification` /
  `ChannelMessage` / `ChannelMention` (fields, truncation, command,
  self/unknown/block/private filters), recipient-scoped idempotency
  per message, best-effort after-commit semantics and reconciliation on
  idempotent sends. `notify_user` now enqueues `SocialEvent::Notification`;
  the notifications WebSocket delivers `{event: "new", data}` as
  `NewPrivateNotificationEvent` regardless of `chat.start` with
  per-session dedup, while the REST bundle remains the reconnect
  catch-up path. Unverified `room_invite`/`report_resolved` persistent
  rows are deliberately not invented.
- **Room playlist scoring and leaderboard** (v0.7.0 follow-up):
  `POST/PUT/GET /api/v2/rooms/{room}/playlist/{item}/scores…`
  (token creation, idempotent submission, high-score listing,
  score detail with `scores_around`, user best) and
  `GET /api/v2/rooms/{room}/leaderboard` (`UserScoreAggregate`),
  backed by shared service validation in `nagoya-multiplayer` and
  migration 0015 (memory + PostgreSQL adapters). Attempt limits are
  enforced atomically, required/allowed mods are validated before
  score storage, freestyle set membership is resolved through the
  beatmap provider, playlist rooms ignore failed high scores and
  realtime rooms accept them, and high scores replace only on strictly
  higher `total_score`. 3 HTTP integration scenarios.

- **Batch beatmap lookup** (v0.7.0 follow-up):
  `GET /api/v2/beatmaps?ids[]=…` (trailing slash included) per
  `GetBeatmapsRequest`/`GetBeatmapsResponse` and osu-web
  `BeatmapsController@index`: up to 50 IDs, response
  `{"beatmaps": [...]}` ordered by beatmap ID with nested
  `beatmapset` metadata; unknown/malformed IDs omitted; provider
  outage answers 503. Addresses the actual-client 404 that degraded
  multiplayer room beatmap metadata.

- **Lazer SignalR `/multiplayer` hub** (P0): negotiate + WebSocket +
  MessagePack on the shared protocol-independent `MultiplayerService`
  (no separate lazer domain model). Methods: CreateRoom, JoinRoom(+
  WithPassword), LeaveRoom, InvitePlayer, TransferHost, KickUser,
  ChangeSettings, ChangeState, ChangeBeatmapAvailability,
  ChangeUserMods, SendMatchRequest (slot/team/lock/roll/countdown),
  StartMatch, AbortMatch, AbortGameplay, Add/Edit/RemovePlaylistItem;
  full snapshot completions; researched client callbacks via a
  per-connection router forwarder; reconnect via the shared grace
  policy with idempotent rejoin snapshots; explicit honest errors for
  unsupported methods (matchmaking, ranked play, referee, style,
  skip-intro, spectating). Typed bounded MessagePack codec validated
  byte-exactly against the independent research fixtures.
- **Domain/service extensions** (shared by both gateways): playlist
  items with validation, room kinds (realtime/playlists), queue
  modes, countdown ids, player-requested countdowns, room-wide slot
  locking, bounded rolls, invite details, router notify hooks for
  push-based gateways.
- **Room REST completion** (P0): `POST /api/v2/rooms` (playlist and
  realtime creation with validation), `PUT/DELETE
  /api/v2/rooms/{room}/users/{user}` (join/part, self only),
  `DELETE /api/v2/rooms/{room}` (owner close; realtime rooms
  rejected per the researched contract); discovery/details made
  public with optional viewer and researched `mode`/`status`/
  `category`/`type_group`/`limit` filters; playlist include in room
  JSON.
- **Operations**: dedicated 1 s multiplayer countdown tick
  (`NAGOYA_MULTIPLAYER_TICK_SECS`) with hub per-countdown timers as
  the primary driver.

### Fixed

- **Stable multiplayer (16 audited defects)**: score-frame burst
  misassociation (each event now relays the frame that produced
  it); host-transfer notification ordering (S50 before S26);
  idle-prune now starts the reconnect grace; `started_at` records
  the actual play start; loading barrier released once per round and
  re-evaluated on departure; final mid-play departure persists its
  result; bounded rate-limiter maps (LRU eviction, both multiplayer
  and social); constant-time room password comparison; full password
  validation on change; private-room invites carry the password;
  `player_no_map` phase guards (validate before mutate); reconnect
  grace deadline enforced; empty-room TTL cleanup reachable; idle
  no-map wire status byte 16; defensive slot-array bounds; forfeits
  only during actual play.
- **Notifications (7 audited defects)**: see the section below
  (malformed mark-read no longer marks everything read, honest
  error responses, honest `has_more`, restricted-user policy,
  details validation, idempotent creation with migration 0014,
  retention prune port).
- **Lazer room creation crashed the actual client** (found during
  the 2026-12-21 actual-client lab run): creation-time playlist
  items were pushed as `PlaylistItemAdded` events while the
  `CreateRoom` invocation was in flight, and upstream clients apply
  such queued pushes on top of the response snapshot — duplicating
  the items and crashing on `CurrentPlaylistItem`'s `Single(...)`.
  Fixed with atomic `create_room_with_playlist` (no per-item pushes
  at creation; hub and REST create both use it), regression-tested,
  and re-verified with the actual client (room creates and renders).

- **v0.7.0 follow-up correctness fixes**: PostgreSQL room-score
  attempt limits serialized per (room, user) to close a concurrent
  over-limit race; private-room playlist scores/leaderboard visibility
  aligned with room details; channel-mention parser aligned with
  osu-web first-match semantics; duplicate score-link query removed
  from the room-events response builder; gateway test temporary
  directories made collision-free under parallel test execution.

### Verification (v0.7.0 follow-up, release readiness)

- **Real PostgreSQL verification (PASS)**: disposable
  `postgres:18-alpine` instance; clean migrations 0001–0016 and
  automated upgrade 0014→0016 with legacy data preserved; full
  `cargo test -p nagoya-storage --all-features` green (11
  `multiplayer_postgres` database-backed tests including concurrent
  attempt limits/completions and notification idempotency). Details:
  `docs/verification/v0.7.0-backend-verification.md`.
- **Audit fixes**: PostgreSQL attempt-limit race fixed with a
  transaction advisory lock; private-room score/leaderboard visibility
  aligned with room details; mention parsing matched to upstream
  first-match semantics; duplicate event score-link query removed.
- **Actual-client verification**: NOT TESTED in this follow-up session;
  no production-readiness claim.

### Notification defect fixes (detail, merged from `fix/v07-notifications`)

Audited defect fixes in the persistent notifications feature (v0.6.0,
migration 0013). Every fix carries regression tests at the service
level, in both storage adapters (memory + live PostgreSQL), and over
real HTTP in the lazer gateway; evidence level remains
**integration-tested** (actual-client NOT TESTED).

### Fixed

- Malformed `POST /api/v2/notifications/mark-read` JSON no longer
  falls back to "acknowledge all" (previously it marked **every**
  notification read); it returns 400 with an `{"error": ...}` body
  and acknowledges nothing. The empty-body mark-all contract is
  unchanged.
- `GET /api/v2/notifications` no longer converts storage failures
  into fake success (empty list / zero count); it returns an honest
  404 (unknown or restricted reader) or 500 with an error body.
- `has_more` is computed honestly (page-size + 1 fetch, 50-row page)
  instead of hardcoded `false`.
- Restricted users are treated as nonexistent (ADR-0008) on every
  notification read/ack path and as notification sources at creation.
- `details` is validated to be a JSON object at creation (typed error
  `InvalidNotificationDetails`) instead of malformed stored text being
  silently rendered as `{}`.

### Added

- Optional caller-supplied idempotency key on notification creation:
  recipient-scoped uniqueness in both adapters (migration 0014 partial
  unique index; migration 0013 untouched), retries return the original
  row, and callers passing no key keep the original behavior.
- `prune_notifications` retention port (keep the newest N per user)
  with memory + PostgreSQL adapters. No scheduled job wires it up
  yet — triggering retention remains the operator's responsibility
  (documented on the port).

## [Unreleased] — `feat/v0.6.0` — "Social & Multiplayer"

Multiplayer foundation (P0), gateway integration (P1) and social
improvements (P2). All new capabilities are **integration-tested**
(synthetic clients over real HTTP + live PostgreSQL); actual-client
verification of multiplayer flows is **NOT TESTED** in this
environment (checklist in `docs/verification/actual-client-report.md`).
Semantics: ADR-0016; contracts + state machines:
`docs/protocol/multiplayer.md`.

### Added

- **`nagoya-multiplayer` crate** — shared, protocol-independent
  multiplayer service: room creation/deletion, discovery with
  filtering, public/private (password) rooms, join/leave/kick, host
  ownership + deterministic migration, 16 slots with lock/move,
  ready states, beatmap selection, ruleset/match settings,
  freemod/required mods, teams, match countdown, match lifecycle,
  validated live score collection with idempotent duplicates,
  transactional match results (pending-retry on storage failure),
  forfeit tracking, disconnect/reconnect grace, periodic cleanup,
  room chat with retention, invites, rate limits, capacity bounds,
  authorization on every operation. Authoritative room state is
  ephemeral; results and chat are durable (migration 0012).
- **Stable Bancho multiplayer** — match structure + scoreframe codec
  (community-verified layouts, golden-byte tests) and gateway
  translation of the lobby/match packet set: lobby listings, create/
  join/part, slots/ready/lock, settings/password, start, raw-forwarded
  score frames, complete/failed/skip, host transfer/migration,
  invites (`osump://` embed), `#multiplayer` match chat. 4 wire-level
  HTTP tests. Tournament/spectator packets remain unsupported.
- **Lazer rooms REST** — `GET /api/v2/rooms` (discovery, `mode`/
  `status` filters, fail-closed) and `GET /api/v2/rooms/{id}`
  (details; private rooms hidden), backed by the shared service; JSON
  per the pinned client contract with documented deviations (empty
  playlist, omitted `channel_id`, open-ended rooms). 6 HTTP tests.
  The SignalR `/multiplayer` hub remains an honest 404.
- **Persistent notifications** — per-recipient rows (migration 0013;
  documented deviation from osu-web's split tables, API shape
  unchanged), unread counts, recipient-scoped idempotent
  acknowledgment; `GET /api/v2/notifications` bundle (real data,
  no-store) and `POST /api/v2/notifications/mark-read` (204).
- **Server wiring** — one shared `MultiplayerService` for both
  gateways; maintenance task ticks match countdowns and runs room
  cleanup (grace expiry, max age, pending result retries);
  `NAGOYA_MULTIPLAYER_MAX_ROOMS` / `NAGOYA_MULTIPLAYER_COUNTDOWN_SECS`.

### Changed

- `GET /api/v2/rooms` is no longer a hardcoded empty list — it is
  backed by the multiplayer service (empty when no rooms exist).
- `GET /api/v2/notifications` serves persistent notifications instead
  of an always-empty bundle.

## [Unreleased] — `feat/v0.5.0-in-app` — "Lazer In-App Experience"

Substantial expansion of the server-side functionality available within
the actual osu!lazer client. All new capabilities are
**integration-tested** (synthetic client over live HTTP + live
PostgreSQL) and the in-app journeys were **verified with the actual
osu!lazer client on `verify/v0.5.0` (2026-12-21)** — dashboard/profiles,
search, score listings, rankings, score details/replay, favourites and
provider-chain checks — with honest gaps for pin/unpin UI and
`include_fails` actual rendering (see
`docs/verification/v0.5.0-in-app.md`). Full capability matrix:
`docs/research/lazer/in-app-audit.md`.

### Added

- **User profiles** — `GET /api/v2/users/{user}/{mode?}` (id,
  `key=username`, `@username`; public; restricted → 404) with real
  stored `statistics` + `statistics_rulesets` + `scores_pinned_count`.
  Fields Nagoya does not store are omitted, never fabricated.
- **User search** — `GET /api/v2/search?mode=user&query=…` with
  deterministic exact/prefix/substring ordering, restricted accounts
  excluded, bounded pagination; unsupported modes answer honest empty
  results.
- **Per-user score listings** — `GET /api/v2/users/{user}/scores/{type}`
  for `best` (one competitive score per beatmap), `recent` (newest
  first, `include_fails`), `firsts` (currently leaderboard position 1)
  and `pinned`, with offset+limit pagination over the real
  (ruleset, Vanilla, Lazer) bucket.
- **Global rankings** — `GET /api/v2/rankings/{mode}/{type}` for
  `performance` (weighted pp) and `score` (ranked score) with page +
  cursor pagination and deterministic ordering; `country` type and
  country/variant/friend filters fail closed (404/400) — Nagoya stores
  no country data.
- **Score details** — `GET /api/v2/scores/{id}` (bearer) with user /
  beatmap / beatmapset includes and the score's real `rank_global`
  leaderboard position.
- **Score pins** — `PUT/DELETE /api/v2/score-pins/{id}` (owner-enforced:
  204 idempotent success, 422 unknown score, 403 foreign score);
  `current_user_attributes.pin` honored in all score JSON; migration
  0011 `score_pins`.
- **Beatmapset favourites** — `POST /api/v2/beatmapsets/{id}/favourites`
  (`action=favourite|unfavourite`, set existence validated against the
  provider), `GET /api/v2/me/beatmapset-favourites`, the `s=favourites`
  search filter (fails closed without a viewer) and real
  `has_favourited`/`favourite_count` in set JSON; migration 0011
  `beatmapset_favourites`; new `nagoya-core::FavouriteService` +
  `FavouriteRepository` port (memory + PostgreSQL adapters).
- **Multiplayer room discovery** — `GET /api/v2/rooms` answers an
  honest empty list (no multiplayer implementation; the SignalR
  multiplayer hub remains an honest 404).
- **Beatmap provider chain** — `nagoya_beatmaps::ProviderChain`:
  priority-ordered interchangeable providers across all three ports,
  first-Ok-wins with Unknown fall-through, Unavailable (incl.
  per-attempt timeout) winning over Unknown, bounded downloads and
  capability discovery; wired via `NAGOYA_BEATMAP_PROVIDERS`
  (`local|official|mock`, priority order) with
  `NAGOYA_BEATMAP_PROVIDER_TIMEOUT_SECS` and
  `NAGOYA_BEATMAP_MAX_ARCHIVE_BYTES`; unset preserves the legacy
  single-provider mode. The local provider now re-verifies every
  difficulty MD5 at download time (never serves content failing the
  client's own checksum verification).
- **Storage ports** — `UserRepository::search_users`,
  `ScoreRepository::user_scores` / `set_score_pinned` / `score_pinned`
  / `score_position` / `global_ranking_sorted`, new `FavouriteRepository`
  port; `MockSetProvider` for deterministic tests.


### Fixed during v0.5.0 actual-client verification (`verify/v0.5.0`)

- **Profile request trailing slash** (`443cabe`): the actual client
  requests `GET /api/v2/users/{id}/?key=id` when no ruleset is selected;
  axum returned 404. Added the trailing-slash route and integration
  coverage.
- **Profile sections not rendered** (`443cabe`): emit `profile_order`
  for the implemented sections (`top_ranks`, `historical`); eliminates
  the stuck profile spinner and avoids unimplemented section panels
  (and the client `Kudosu` null dereference seen with a full default
  order).
- **Profile score counts** (`443cabe`): emit real ruleset-scoped
  `scores_best_count`, `scores_first_count`, `scores_recent_count`,
  `scores_pinned_count` from the listing queries.
- **Laboratory tooling** (`a6a2b9b`, `97f3eef`, `a81aa53`): macOS
  gui_probe modifier-key chords, timestamped/delta mouse events for
  SDL clients and cursor warp sync; no client modifications.

### Testing

- 8 HTTP integration scenarios (`nagoya-lazer-gateway/tests/in_app.rs`),
  7 storage tests incl. live PostgreSQL
  (`nagoya-storage/tests/in_app_listings.rs`), 6 provider-chain unit
  tests; all existing suites preserved.

## [0.4.3] — unreleased (`verify/v0.4.3`; feature branch `feat/v0.4.3` merged to `main`) — "Gameplay Completion & Operational Hardening"

### Added

- **Rust-first, not Rust-only policy** (AGENTS.md §5, ADR-0005): non-Rust
  libraries admitted only with a narrow documented interface, license
  compatibility, version pinning, algorithm-specific security assessment,
  reproducible build, integration tests, minimal runtime requirements and
  optional deployment.
- **Isolated legacy cipher provider** (`tools/legacy-crypto-provider/`,
  `nagoya-legacy-crypto`, ADR-0013): pinned Bouncy Castle C# 2.6.2
  NativeAOT helper doing only Rijndael-256-CBC + PKCS#7 decryption over
  length-prefixed stdin/stdout, fixed 32-byte key/IV, ≤64 KiB bounded
  input, 2 s timeout, kill/restart recovery, no network/DB access;
  published Gladman/NIST vector self-test + independent CBC KAT, bounds,
  concurrency and timeout-recovery tests. Optional deployment via
  `NAGOYA_RIJNDAEL_PROVIDER` (unset keeps endpoint 404).
- **Stable score submission** (`POST /web/osu-submit-modular-selector.php`):
  bounded multipart parsing, reference form/decryption contract, actual
  client observed without `token` header (accepted), 18-field payload
  decoding, online StableMd5Hex auth + presence, beatmap identity,
  shared `ScoreService` validation/server accuracy/pp, idempotent
  online-checksum keys, transactional persistence, ranking/PB update,
  `.osr` replay attach via `ReplayService`, bancho.py-compatible charts
  and error responses. Integration-tested; live actual Stable gameplay
  submissions 235/236/239 were accepted (HTTP 200 charts, PostgreSQL
  `server_computed`/`competitive`, replays stored) with actual-client PB/
  leaderboard rendering; provider failure/recovery (503 → 200) verified
  live (see verification report).
- **Lazer spectator replay upload transport** (ADR-0014): SignalR
  `/signalr/spectator` negotiate + WebSocket, positional MessagePack
  decoding for `BeginPlaySessionV2`/`SendFrameDataV2`/`EndPlaySessionV2`,
  timestamp-extension support in `nagoya-signalr`, bounded frame
  accumulation (4 sessions/connection, 1024 frames/bundle, 300k
  frames/session, 1024 pauses), legacy `.osr` + `LegacyReplaySoloScoreInfo`
  JSON + LZMA (`lzma-rs = 0.3.0`), token→score association, atomic
  `ReplayService` attach, `UserScoreProcessed`, download retrieval,
  `has_replay` truthfulness. Live spectating intentionally not implemented
  (`StartWatchingUser` explicit error). Integration-tested end-to-end;
  actual lab Lazer uploaded scores 237/238 (`bytes=13317 frames=1208`,
  `bytes=9928 frames=1112`) and a fresh-home actual client downloaded
  score 238 (`DownloadReplayRequest` 200) and played it in `ReplayPlayer`.
- **Operational hardening**: portable stdlib-only soak script
  `tools/client-lab/scripts/soak_test.py` (concurrent submissions,
  duplicate-token race, replay storage growth/download, reconnect after
  dropped WebSocket, token expiry, RSS/FD/DB connection sampling);
  measured macOS M5 results in the verification report (128 submissions
  in 0.139 s, 16-way duplicate race one score id, 12 replay uploads
  682 B each, +8184 B store growth, token expiry 404, reconnect PASS,
  SIGTERM graceful exit 0).
- **Stable web/social completion** (`4ab8f45`, `1a4b44b`):
  `GET /web/osu-getreplay.php` (authenticated online Stable replay
  download; actual Stable `Watch Replay` fetched score 239, 200 1453 B,
  replay mode), `GET /web/osu-markasread.php` + shared
  `channel_members.last_read_message_id` exposed as Lazer chat
  `last_read_id`/`last_message_id`/`current_user_attributes.last_read_id`
  with sender auto-read; shared presence bridge into the Lazer metadata
  hub with bounded lag resync; `GET /api/v2/users/lookup/` and
  `/api/v2/users/?ids[]=…` for actual Lazer “Currently online” display.
  Actual Stable + Lazer coexistence showed `labstable Online`, bilateral
  presence/chat/read state, and restart recovery.
- **macOS lab update**: `lab.py` enables the legacy provider and replay
  store, classifies persisted stable submissions, and raises target windows
  on focus; `lazer_lab.py` added for the lab-built Lazer client.

### Verification / quality gates (v0.4.3)

- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets
  --all-features -- -D warnings`, `cargo test --workspace --all-features`
  (472 tests / 52 suites PASS), `cargo build --workspace --release`
  PASS; PostgreSQL integration tests 76 tests / 9 suites PASS against a
  disposable DB; Python macOS lab unit tests 42 PASS; legacy provider
  `--self-test` ok; new user-lookup/replay/read-state integration tests;
  soak script measurements.

### Known limits (honest)

- Audible audio remains **NOT TESTED** (manual listening/calibrated
  loopback required); stable client-triggered `/web/osu-markasread.php`
  was not observed (integration-tested; Lazer shared auto-read marker
  observed); `lastfm.php`/`osu-rate.php` remain honest 404s.
- Live spectating remains out of scope; `lzma-rs` encoder is literal-only
  (compatible LZMA with modest compression); long-duration multi-hour
  soak and Ubuntu VPS execution remain follow-up runs (script is portable).
- Stable Wine startup can still need bounded retries for the
  `Unsupported operating system` modal acknowledgement or intermittent
  startup access violations; no restriction is disabled or bypassed.

## [0.4.2] — 2026-12-20 — "macOS Stable Laboratory & Interoperability"

### Added

- **Stable web endpoints** (`411538c`, `b832fb6`):
  `GET /web/bancho_connect.php` (empty 200 probe),
  `GET /web/osu-getfriends.php` (authenticated friend IDs),
  `POST /web/osu-getbeatmapinfo.php` (canonical stable filename /
  `<diff_id>.osu` alias resolution, status codes, shared-ranking
  grades), `GET /web/osu-osz2-getscores.php` (authenticated Stable-
  partition leaderboard, category-separated ordering, personal best
  with rank, bounded params, honest empty unsupported scopes and
  unknown/needs-update/unranked markers), plus the avatar host
  `a.localhost/{id}` (optional operator `NAGOYA_AVATARS_DIR`, bounded
  numeric ids/default.jpg, honest 404 otherwise). All use shared
  domain services; integration-tested (`web_integration.rs`).
- **Stable filename resolution** in `LocalDirectoryProvider` (`411538c`):
  `BeatmapSetProvider::beatmap_by_filename` indexes canonical
  `Artist - Title (Creator) [Version].osu` (case-insensitive) and the
  provider content alias.
- **PostgreSQL leaderboard ordering + personal-best rank** (`38b8b82`):
  category-specific ordering (Vanilla by pp, Relax/Autopilot by total
  score) and `player_best_with_rank` matching the global total order;
  in-memory/PostgreSQL tests (`services_postgres.rs`).
- **Persisted-session restart recovery** (`ffe2a2c`): session polling
  restores ephemeral presence and social-router registration after a
  Nagoya restart so stats/presence broadcasts and chat delivery resume
  (`restart_recovery.rs`).
- **Native macOS laboratory** `tools/client-lab/macos/`: PostgreSQL/
  Nagoya orchestration, rootless loopback :443 TLS proxy via Docker/
  OrbStack (IPv4+IPv6), observability proxy with correlation IDs,
  TLS/packet decoding/redaction/fixtures, network audit separating lab
  Bancho login traffic from un-intercepted official updater/asset
  sockets, Swift native GUI probe (windows/focus/permissions/
  screenshots/OCR/image stats/physical-key input/AX press/timeline),
  experiment manifests/artifacts under git-ignored work root, bounded
  timeouts, PASS/FAIL/BLOCKED/NOT TESTED classifier, `Unsupported
  operating system` modal detection + normal GUI acknowledgment +
  diagnostic evidence + readiness re-evaluation, peer chat and
  server-restart scenarios, wrong-password login-failure check,
  repeated cold-launch qualification. `213734b`/`caca562` add actual-
  client social/gameplay suites, persistent peer session, proxy
  web/avatar fixture capture + expanded query redaction + server packet
  decoding, timeline key hold support, and configurable synthetic
  beatmap start offset/center layout/countdown.
- **macOS Stable opener** `tools/osu-stable-opener-macos/`: pinned
  Whisky 4.8.11 engine (Wine 11.19 + CrossOver macOS patches, SHA-256
  verified), isolated WoW64 prefix (`.NET 4.8` + native GDI+), client
  binary-only staging, isolated OpenSSL 3 lab CA/prefix-only trust,
  prefix-local lab hosts mapping, commands `setup/doctor/launch/status/
  stop/repair/logs/reset`, config backup/recovery, safe PID lifecycle,
  multi-instance detection, updater monitoring/loop detection,
  structured redacted JSONL logs, Apple Silicon/Rosetta diagnostics,
  stale `.require_update` force-repair marker cleanup, modal-blocked
  readiness classification (stale updater/modal never success).
- **Actual-client verification (macOS, 2026-12-20)** with actual
  osu!stable `b20261118.1` on Apple M5/macOS 27.2.1/Rosetta 2:
  3/3 cold launches PASS, modal acknowledged, main menu rendered, login
  success (`USER_ID=3`) and wrong-password failure (`USER_ID=-1`),
  session persistence, 47/47 PING/PONG cycles, stats/presence packets,
  channel info/auto-join/join/part, friends list/add/remove,
  client-authored public + private chat, peer→client chat/status,
  explicit logout/re-login with peer-observed presence, server-restart
  recovery, observed stable web/avatar endpoints, synthetic beatmap
  import/metadata, gameplay rendering, mouse + keyboard play,
  completion/results screens, and Stable leaderboard retrieval
  (explicitly **lab-seeded synthetic rows**, not online submissions).
  Social suite `20261220-080959-social-suite3` PASS 12/12; gameplay
  suite `20261220-082659-gameplay-suite4` core PASS.
- Docs: `docs/verification/macos-stable-environment.md`,
  `docs/verification/actual-client-report.md` (v0.4.2 section),
  `docs/manual-verification.md`, `docs/compatibility.md`,
  `docs/protocol/score-submission.md` (2026-12-20 Rijndael-256 crate
  re-evaluation), ADR-0005/0007/0012, roadmap, tools READMEs.

### Known limits (honest)

- **Audible audio playback** is NOT TESTED (output device detected; no
  automated audible check).
- **Stable score submission** remains BLOCKED: actual client
  `POST /web/osu-submit-modular-selector.php` observed → 404. The
  2026-12-20 crates.io re-evaluation found `commonware-cryptography-aes`
  is an empty placeholder, `oqs-native-aes` is encryption-only with no
  decryption/CBC, `tc_misc_block_cipher` is variable-time/unaudited and
  `simple-rijndael` is unmaintained/unaudited; ADR-0005 prohibits
  hand-rolling, so the endpoint remains intentionally absent.
- Non-core observed endpoints (`/web/osu-markasread.php`,
  `/web/lastfm.php`, `/web/osu-rate.php`) answer honest 404s.

### Verification

- Quality gates (2026-12-20, macOS host with Rust 1.96.0):
  `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets
  --all-features -- -D warnings`, `cargo test --workspace --all-features`
  (436 passed; includes 54 opener tests and protocol conformance
  suites), `cargo build --workspace --release`, Python macOS lab tests
  (42 passed), and PostgreSQL integration tests via
  `NAGOYA_TEST_DATABASE_URL` (76 passed). Live macOS lab qualification
  3/3 PASS; `login8`, `core-ops2`, `login-failure`, social and gameplay
  suite experiments PASS as reported. See
  `docs/verification/actual-client-report.md` v0.4.2 section.

## [0.4.1] — 2026-12-20 — "Gameplay Integrity & Reliability"

### Added

- **Lazer judgement-weight accuracy recomputation** (`9eac507`,
  migration `0008_score_judgement_statistics`): the server recomputes
  accuracy from the submitted `statistics` + `maximum_statistics`
  using pinned ruleset-specific judgement weights (ppy/osu @ `88a1332`
  `ScoreProcessor` semantics), with conservation, accuracy, combo and
  grade cross-checks and explicit competitive / non-competitive /
  rejected outcomes (ADR-0007 policy preserved). The v0.4.0
  slider-tick limitation is resolved; plays lacking complete maximum
  statistics fall back to client-reported accuracy and are marked
  non-competitive.
- **Persistent score token lifecycle** (`0b9f1cd`, migration
  `0009_score_tokens`, ADR-0010): `ScoreTokenRepository` port with
  in-memory and PostgreSQL adapters; explicit
  pending/consumed/expired states; atomic compare-and-swap
  consumption; idempotent retries; expiry enforced at read time.
  Restart-during-pending-submission recovery **verified live** with
  the actual client's token flow.
- **Replay infrastructure** (`f209219`, ADR-0011): transport-independent
  `ReplayService` + `ReplayBlobStore` port, atomic filesystem and
  in-memory backends, MD5 integrity, strict storage keys, 32 MiB
  per-blob bound, score ownership association, and
  `GET /api/v2/scores/{id}/download`. `has_replay` is re-verified
  against actual blob existence at serve time. The lazer spectator-hub
  upload transport is investigated and documented but **not
  implemented**; `has_replay` remains honestly false for client plays.
- **Ranking recalculation** (`19dd85d`): deterministic personal-best
  selection, double-apply protection, and a reproducible full-ranking
  recalculation via the `nagoya recalculate-rankings` operator CLI
  (`--ruleset/--category/--partition` filters).
- **Chat mark-as-read** (`37df6bc`, migration
  `0010_channel_read_state`): `PUT /api/v2/chat/channels/{id}/mark-as-read/{message}`
  persists per-channel read state; 204 on success; ownership
  enforced. Verified live via REST (204 + persisted
  `last_read_message_id`).
- **Periodic maintenance task** (`32c81b5`):
  `NAGOYA_MAINTENANCE_INTERVAL_SECS` (default 300 s) purges expired
  sessions and transitions expired score tokens; correctness never
  depends on it (expiry is enforced at read time).

### Verification (actual Lazer client + live REST, 2026-12-20)

Actual client: gameplay → token → submission → **200** with
`accuracy_source=server_computed`, competitive; the client confirmed
submitting `maximum_statistics` exactly as the pinned source
predicts; client survived two server restarts (metadata hub + chat
reconnect, no duplicate state); realtime chat push re-verified.
Live REST: restart during a pending submission → pre-restart token
submits → 200; idempotent retry → same score id; expired token →
404; mark-as-read → 204 + persisted; replay download without replay
→ honest 404. Evidence:
`docs/verification/actual-client-report.md` (v0.4.1 section).

### Known remaining gaps

Two-client presence display, client-triggered mark-as-read (endpoint
verified via REST + integration tests), and the spectator-hub replay
upload transport are not yet verified/implemented. osu!stable remains
deferred to v0.4.2 (environmental blockers unchanged).

## [0.4.0] — 2026-12-20 — "Playable Lazer"

**Primary acceptance criterion met**: log in → select a beatmap →
complete gameplay → submit a score → retrieve the personal best and
leaderboard, verified with the **actual osu!lazer client**
(evidence: [docs/verification/actual-client-report.md](docs/verification/actual-client-report.md)).

### Added

- `nagoya-signalr` crate: SignalR negotiate, JSON handshake,
  MessagePack hub protocol (VarInt framing, invocation/completion,
  union-workaround resolver), WebSocket transport, keepalive/timeouts,
  bounded queues, reconnection/cancellation, typed errors (ADR-0009).
- Lazer **metadata hub** (`/signalr/metadata`): presence and status
  contracts; actual-client verified connection
  (`OnlineMetadataClient connected!`). Spectator/multiplayer/referee
  hubs answer an honest 404.
- Beatmap discovery: `GET /api/v2/beatmapsets/search`,
  `GET /api/v2/beatmapsets/{id}`, .osz download,
  `GET /api/v2/beatmaps/lookup` (import-time metadata resolution),
  `GET /api/v2/beatmaps/{id}/scores` leaderboards.
- Local beatmap provider derives difficulty attributes
  (HP/CS/OD/AR from `[Difficulty]`) and content statistics (BPM,
  hit/total length, object counts) from .osu files; operator-declared
  `submitted_date`/`ranked_date`/`last_updated` in set.json.
- Migrations 0006 (difficulty attributes) and 0007 (content
  statistics) for the beatmap cache.
- Honest empty `GET /api/v2/news` (News overlay previously errored on
  404).
- `Timestamp::parse_rfc3339` and `Timestamp::year` (std-only).
- Client laboratory: XTEST mouse input stack for the actual client,
  manual XTEST player (`tools/client-lab/scripts/play.py`), in-bounds
  synthetic map generator, timestamped proxy logs.

### Fixed (actual-client-driven)

- Solo score token endpoint accepts multipart/form-data (`f481b14`).
- Solo score token ids kept within the client's Int64 range (`e5ebf4c`).
- Beatmapset tags emitted as a space-joined string (`fc92354`).
- Unknown non-nullable value-type fields omitted from beatmap JSON
  instead of null (`4d912b7`).
- Search category and featured-artist filters honored honestly
  (`7316156`).
- Set panels render correct CS/AR/OD/HP, dates, length, BPM and object
  counts instead of 0s / "vor 2027 Jahren" (`1213b80`, `15b0478`).
- SignalR completion result kinds and close message layout
  (`38f92fc`).

### Verified with the actual client (2026-12-20)

- Full gameplay chain: manual play (40/40 GREAT, SS, 100.000%) →
  token → submission 200 → PostgreSQL row → PB panel + global
  leaderboard #1 rendered in the client.
- Bidirectional realtime chat regression; history survives server
  restarts; client reconnects automatically (notifications WebSocket +
  metadata hub).
- Beatmap selection with RANKED badge; set page statistics correct.

### Known remaining gaps (honest)

- Replay storage/upload not implemented (`has_replay` always false).
- Lazer judgement-weight accuracy recomputation for slider-tick
  statistics pending (such scores are not competitive).
- Pending score tokens in-memory (single instance).
- Presence display of a second user in the client UI not driven.
- Mark-as-read endpoint not implemented (client treats as
  fire-and-forget).
- osu!stable not actual-client verified (environmental blockers:
  Wine startup crashes, no XTEST mouse input under Wine).
- Spectator/multiplayer hubs not implemented (honest 404).

## [0.3.1] — 2026-12-19

- Actual-client verified lazer login (OAuth password grant) and
  bidirectional realtime chat over the notifications WebSocket.
- Notifications bundle + chat ack heartbeat; channel show shape fix
  (actual-client crash); multipart/form-data parameter parsing on
  social POST endpoints and the OAuth token endpoint; `/api/v2/me/`
  trailing-slash route; seasonal-backgrounds endpoint.
- `tools/osu-stable-opener` launcher; client laboratory established.
- SignalR finding recorded: the actual client is MessagePack-protocol
  only (drove the v0.4.0 metadata hub work).

## [0.3.0] — 2026-12-19

- Shared social layer (`nagoya-social`, ADR-0008): friends, blocks,
  mutes, public/private/PM channels, membership, messages, reports,
  moderation audit log; persistent (migration 0005).
- Bancho social operations; lazer social contracts (chat channels,
  messages, updates, PMs, friends, blocks); admin CLI; cross-client
  integration suite; live PostgreSQL social tests.

## [0.2.0] — 2026-12-19

- Score lifecycle: `nagoya-scoring` (validation states),
  `nagoya-performance` (pinned rosu-pp 4.0.1), `nagoya-ranking`
  (partitions, categories, leaderboards, PBs), score persistence
  (migration 0004), lazer solo score endpoints, OAuth client registry,
  refresh-token rotation with reuse detection.

## [0.1.0] — 2026-12-19

- Initial release: Bancho protocol codec, HTTP transport, login/
  session/presence, lazer OAuth2 + `/api/v2/me`, in-memory +
  PostgreSQL storage, quality gates.
