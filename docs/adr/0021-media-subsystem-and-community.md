# ADR-0021 — Media subsystem, ranking history and community web surfaces (v0.10.0)

- Status: Accepted
- Date: 2026-12-25

## Context

v0.10.0 fills the approved web platform with real media and community
capabilities without introducing mandatory external infrastructure or
breaking the hexagonal boundaries (ADR-0001, ADR-0003, ADR-0020):

- Users need avatars and profile covers with safe upload, crop, preview,
  replacement and fallback states.
- Beatmapsets need cover artwork from authorized local/operator-supplied
  content (never scraped or mirrored), and news posts need artwork and a
  moderator publishing workflow.
- Player profiles need accurate all-score statistics (not a best/latest
  sample) and persistent ranking history that never fabricates earlier
  periods.
- Web notifications, friends/blocks/mutes, room rosters and durable match
  results must reuse the existing social and multiplayer services rather
  than creating parallel subsystems.

## Decision

### 1. Media follows the storage-port pattern

- Domain types (`MediaId`, `MediaKind`, `ImageFormat`, `MediaVariant`,
  `MediaAsset`, `NewMediaAsset`) live in `nagoya-domain`.
- `MediaService` and the `MediaRepository` / `MediaBlobStore` ports live in
  `nagoya-core`. Validation, normalization, thumbnails, ownership lifecycle
  and orphan cleanup live in the service, never in gateways.
- `nagoya-storage` implements both ports:
  - `MemoryStorage` + `MemoryMediaBlobStore` for tests/ephemeral dev.
  - `PostgresStorage` (migration `0019_media.sql`) + `FileMediaBlobStore`
    (default self-hosting backend).
- **S3-compatible storage is not implemented in v0.10.0.** The
  `MediaBlobStore` port makes an adapter possible without touching the
  service or gateways, but filesystem storage covers self-hosted operators;
  adding an S3 client/dependency now would violate the minimal-infrastructure
  and dependency discipline. This is an explicit non-goal for this milestone.

### 2. Upload safety and delivery

- Accepted input formats: JPEG, PNG, WebP. The decoder is given explicit
  dimension/allocation limits (`NAGOYA_MEDIA_MAX_SOURCE_PIXELS`, default
  24M; source side 8192; default upload bound 8 MiB via
  `NAGOYA_MEDIA_MAX_UPLOAD_BYTES`).
- Every accepted image is re-encoded from decoded pixels to a normalized
  JPEG (opaque) or PNG (alpha), which strips EXIF/GPS and all other embedded
  metadata. Per-kind bounds: avatar 512×512 + 128px thumbnail; profile cover
  and news artwork 1600×1200 + 640px thumbnail; beatmap cover 1024×1024 +
  256px thumbnail.
- Storage keys are derived only from the server-assigned numeric media ID,
  variant and normalized extension. Client filenames and multipart field
  names are never used as paths. Writes use temp file + fsync + rename
  (atomic and safe under concurrent uploads); deletion is confined to the
  numeric asset directory.
- Untrusted `.osz`/zip archives for beatmap artwork are read in memory with
  hard bounds (512 entries, 8 MiB per entry, total upload bound); traversal,
  absolute paths, backslashes, drive prefixes and NULs reject the archive.
  The archive reader uses `zip` 9.10.1 (clearing zip 2.6.1 security
  advisories) and validates local/central header consistency before entry
  inspection; no entry is ever extracted to disk. No remote URL fetching or
  SSRF surface exists.
- `GET /api/v2/media/{id}/{variant}` serves public immutable variants with
  `Cache-Control: public, max-age=31536000, immutable`, ETag/304 and
  `X-Content-Type-Options: nosniff`. Media IDs are immutable and never
  reused.
- Replacement/removal updates references first and only deletes an asset
  when its total reference count across users, beatmap covers and news
  posts reaches zero. A bounded maintenance sweep removes unreferenced
  assets older than the grace period (`NAGOYA_MEDIA_ORPHAN_GRACE_SECS`,
  default 3600 s).

### 3. Authorization and ownership

- Own avatar/profile-cover upload/removal requires authentication (bearer
  or HttpOnly web cookie) plus CSRF for cookie writes. The service only
  changes the authenticated user's own references.
- Beatmap artwork and news management/artwork endpoints are
  moderator-gated server-side by the shared social service
  (`require_moderator`) plus CSRF for cookie writes.
- Avatar/profile-cover references persist on `users`; public profile JSON
  emits `/api/v2/media/{id}/thumb` (or `/original` for covers) when uploaded
  and retains the legacy placeholder/fallback behavior when absent.

### 4. Local beatmap cover import

When both `NAGOYA_MEDIA_DIR` and `NAGOYA_BEATMAPS_DIR` are configured at
startup, the server scans `<set_id>/cover.{jpg,jpeg,png,webp}` or
`<set_id>/cover.osz` for numeric set directories and imports missing covers
through the same validation pipeline as HTTP uploads. Existing covers are
not overwritten. Only operator-supplied, authorized files are read; the
server never downloads or scrapes artwork. Beatmapset JSON gains `covers`
fields wherever sets are emitted (search, details, batch lookup, score
includes, room events).

### 5. Accurate statistics and ranking history

- Grade counts are computed by `ScoreRepository` from **all** stored scores
  in the player's `(ruleset, Vanilla, partition)` bucket, normalized to
  SS/S/A/B/C/D/F (`X`/`XH` → SS; `S`/`SH` → S; `F`/`N` → F), and exposed
  as `statistics.grade_counts`. `statistics.maximum_combo` is the true
  maximum across the same bucket. `statistics.country_rank` is computed
  with the same country filter/restricted-exclusion semantics as
  `?country=XX` rankings. Lifetime play time is not derivable from the
  stored columns and is omitted rather than zero-filled.
- Migration `0020_rank_history.sql` stores periodic snapshots per
  `(user, ruleset, category, partition, recorded_at)` with a composite
  primary key (idempotent writes), indexed per-user history and timestamps.
- `RankHistoryService` snapshots ranked (`weighted_pp > 0`)
  Vanilla/Lazer players for each ruleset at a configurable interval
  (`NAGOYA_RANK_HISTORY_INTERVAL_SECS`, default 3600 s, minimum 60 s),
  excluding restricted accounts **before** rank assignment, and prunes
  points older than the retention window
  (`NAGOYA_RANK_HISTORY_RETENTION_DAYS`, default 365 days). Memory and
  PostgreSQL adapters implement the port.
- `GET /api/v2/users/{user}/rank-history/{mode}` returns chronological
  snapshots. No backfill or fabricated pre-collection values exist;
  restricted profiles answer 404.

### 6. Community and web surfaces reuse existing services

- Notifications: existing persistent bundle and mark-read endpoints accept
  web cookie authentication; cookie writes are CSRF-protected. No new
  notification subsystem or storage table was added.
- Friends/blocks/mutes: existing service; cookie + CSRF support added, plus
  Nagoya-defined `GET/POST /api/v2/mutes` and `DELETE /api/v2/mutes/{id}`
  for the web UI. Privacy restrictions remain enforced by the service.
- Multiplayer room details include `participants` (full roster from the
  existing room view; private-room visibility preserved). New
  `GET /api/v2/rooms/{id}/matches` reads the existing durable match-result
  repository with the same visibility rules.
- News management: drafts use existing `visible = false`; moderator
  endpoints under `/api/v2/mod/news` create/edit/publish/unpublish/delete
  posts and manage artwork via the existing news service/repository and
  media service. Public news JSON adds `artwork_url`/`artwork_thumb_url`
  when attached. Markdown remains the stored format; the web renderer
  escapes HTML and supports only a fixed safe Markdown subset.
- Frontend additions (`ImageUploadField`, `NotificationBell`,
  `NotificationRow`, `RankHistoryChart`, `/friends`, `/notifications`,
  `/mod/news`, profile/multiplayer/news enhancements) use only the
  approved token/component system from `DESIGN.md`; the component gallery
  in `web/prototype/` is unchanged.

## Consequences

- Self-hosted operators get media with no extra service dependency; the
  media directory is operator-managed (backup/monitor/size) like
  `NAGOYA_REPLAY_DIR`. Media and metadata survive restarts via PostgreSQL
  + filesystem.
- S3-compatible storage, per-user notification preferences and per-user
  profile privacy toggles remain future work (no schema/API yet). The UI
  says so honestly instead of implying settings that do not exist.
- Web notifications refresh by fetch on open/focus, 30-second polling and
  window focus; lazer's existing notifications WebSocket is unchanged.
- Rank history begins collecting when v0.10.0 is deployed; charts show only
  recorded snapshots and explain that earlier periods are not reconstructed.
- Game-client compatibility contracts (Bancho, lazer API v2, SignalR) are
  unchanged except additive `covers`/statistics/news fields and the
  v0.10 web/Nagoya-defined endpoints documented in `docs/protocol/lazer.md`.
