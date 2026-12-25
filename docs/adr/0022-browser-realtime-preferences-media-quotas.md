# ADR-0022 — Browser realtime, user preferences and media quotas (v0.11.0)

- Status: Accepted
- Date: 2026-12-25

## Context

v0.11.0 moves Nagoya toward its first public release with
production-oriented community operations instead of feature expansion:

- Community web surfaces (notification bell, friends, rooms) depend on
  polling; operators need reliable browser real-time updates without a
  parallel event system.
- Public operation needs persistent, server-enforced user controls
  over notifications and privacy, enforced consistently across REST,
  realtime events, search and listings.
- The v0.10.0 media subsystem needs abuse prevention (storage budgets,
  upload frequency, bounded processing) and operator visibility before
  public exposure.
- All new browser-facing contracts must be honest **Nagoya
  extensions**: no upstream osu! client uses them, and existing
  Stable/Lazer wire contracts must not change without verified
  evidence (ADR-0006).

## Decision

### 1. Browser realtime reuses the existing event infrastructure

- One Nagoya-extension endpoint, `GET /api/v2/realtime/ws`, serves the
  first-party web frontend. The lazer notifications socket
  (`/api/v2/notifications/ws`, ppy/osu contract) is unchanged.
- Authentication reuses the v0.9.0 web session architecture
  (HttpOnly cookie or bearer, resolved before the upgrade; credentials
  never appear in URLs). Origin validation is strict: an explicit
  `NAGOYA_WEB_ORIGINS` allowlist, defaulting to same-host origins.
- Events come from the shared `nagoya-social` per-session outbox (new
  `FriendAdded`/`FriendRemoved`/`NotificationsRead` domain variants),
  the `nagoya-multiplayer` outbox (room hints) and the
  `PresenceService` broadcast (friend presence). No parallel event
  system is introduced; authorization (blocks, privacy, restricted
  users, private rooms) stays in the delivering services.
- Transport hardening: heartbeat with stale-peer close, periodic
  session revalidation (close code 4001 on revocation/expiry),
  per-send timeouts against slow consumers, bounded source queues,
  graceful-shutdown close (1001). Events are hints; REST remains
  authoritative and clients reconcile after reconnecting.
- The frontend connection manager (`web/src/lib/realtime.ts`) keeps a
  single connection with exponential backoff and jitter; every
  surface retains bounded polling as the fallback.

### 2. Preferences are domain policy with behavior-preserving defaults

- `UserPreferences` and its enums live in `nagoya-domain` with pure
  policy functions; `PreferenceRepository` (memory + PostgreSQL,
  migration 0021) and `PreferenceService` follow the storage-port
  pattern (ADR-0003).
- Defaults preserve pre-v0.11.0 behavior on every axis, so upgrades
  are behavior-preserving; users without a row are served defaults.
- Enforcement points: notification generation (per category), PM
  acceptance (the operator's global `pm_friends_only` remains a
  floor), multiplayer invites (new `InvitePolicy` port implemented in
  the composition root over the friendship graph, keeping
  `nagoya-multiplayer` free of a `nagoya-social` dependency), profile
  visibility (404 like restricted accounts), presence visibility
  across profile/search/lookup/rankings/rooms/realtime, with mandatory
  moderator access preserved.
- Surfaces without viewer context (rankings, room rosters) apply
  presence visibility conservatively (non-public presence shows
  offline); viewer-aware surfaces apply the full policy. Bancho
  packet-level presence broadcast is unchanged in v0.11.0 (documented
  limitation; default `public` preserves existing client behavior).

### 3. Media quotas serialize check-and-commit per owner

- Uploads by the same owner serialize on striped locks, making the
  quota check-and-commit atomic per owner under concurrency; a bounded
  per-user token bucket rate-limits frequency; per-user and global
  budgets are pre-checked with the raw size and re-checked with the
  exact stored size before committing.
- Image decoding runs on `spawn_blocking` behind a process-wide
  semaphore so heavy processing never stalls unrelated async work.
- Operator visibility exposes usage and limits without filesystem
  paths; the orphan sweep never deletes referenced assets.

### 4. Moderation extends the existing audit log

- Report resolution/dismissal records audit actions against the
  reported user (the existing user-targeted schema); bulk resolution
  is bounded (50 ids) with honest per-item outcomes.
- Non-user-targeted audit events (news publication, beatmap artwork
  changes) do not fit the current user-targeted audit schema and are
  deferred to a generic-target audit schema (v0.12.0 scope) rather
  than recorded misleadingly.

## Consequences

- New Nagoya-extension contracts are documented in
  `docs/protocol/lazer.md` and the OpenAPI document; upstream client
  contracts are untouched.
- Default configurations behave exactly as before; operators opt into
  stricter postures via preferences and `NAGOYA_MEDIA_*` /
  `NAGOYA_WEB_ORIGINS` settings.
- Actual-client verification of the new web surfaces is not applicable
  (game clients do not use them); existing actual-client evidence
  remains valid for the unchanged client-facing contracts.
