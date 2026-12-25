# Security model

## Accounts and credentials

- Nagoya accounts are **completely independent** from official osu!
  accounts. No official credentials are collected, stored or proxied.
- Password storage: **Argon2id** (RustCrypto `argon2` crate, PHC format
  with per-credential random salt). No cryptographic primitives are
  implemented from scratch (ADR-0005).
- **Credential kinds are enforced, never unified** (ADR-0005):
  - `RawPassword` — lazer OAuth2 password grant (raw password over TLS).
  - `StableMd5Hex` — stable Bancho login (client-side MD5 hex digest).
  A stable-registered account cannot authenticate through the lazer
  password grant and vice versa (integration-tested).
- **Client limitation, documented**: the stable client sends only an MD5
  hex digest of the password. Nagoya treats that digest as the credential
  and stores only its Argon2id hash — never the raw password, never the
  bare digest. This is a limitation of the stable client protocol that
  Nagoya cannot fix; deployments **must** terminate TLS in front of the
  gateway so digests are not exposed on the network.

## Sessions and tokens

- Session tokens: 256-bit cryptographically random (`rand`/OsRng),
  base64url-encoded. **Only SHA-256 digests are persisted** (users table
  never sees tokens; sessions table stores `BYTEA` digests).
- Tokens are expiring (configurable TTL, default 24 h) and revocable
  (logout, admin revocation, expiry marking on resolution).
- OAuth refresh tokens (lazer) rotate on use; old access and refresh
  tokens stop resolving immediately (integration-tested).
- **Concurrent refresh-token reuse is detected** (v0.2.0): rotation is
  compare-and-swap on the presented refresh digest (conditional UPDATE
  in PostgreSQL, lock-checked in memory). The loser of a race gets
  `invalid_grant` and the session is **revoked** (OAuth 2.0 Security
  BCP refresh-token-reuse response); a client that retries a refresh
  concurrently with itself will be logged out and must log in again.
- Constant-time digest comparison (`subtle`).

## Authentication rate limiting

- Token-bucket limiter per `IP + username` pair (default burst 10,
  sustained 1 per 5 s), bounded to 65 536 tracked keys with
  least-recently-seen eviction.
- Unknown-user logins burn a verification against a dummy hash so timing
  does not reveal account existence; error messages do not distinguish
  "unknown user" from "wrong credential".
- Both gateways key the limiter by the real client IP (peer address with
  `X-Forwarded-For` fallback; v0.8.0 fixed the lazer OAuth grant, which
  previously passed a constant).
- Self-service registration (`POST /api/v2/users`, v0.8.0) is rate-limited
  per client IP (burst 5, sustained 1/20 s, bounded key map) and can be
  disabled with `NAGOYA_REGISTRATION_ENABLED=false`.

## Input validation and resource limits

- All wire parsing is bounds-checked; malformed input never panics
  (codec property/fuzz tests). Request bodies are size-limited
  (64 KiB default); codec decode limits bound strings, lists, packets
  per buffer and total buffered bytes.
- Presence event outboxes are bounded (256/session, drop-oldest with
  drop counters). Rate-limiter maps are bounded. Session and presence
  state expire.
- Usernames validated (2–32 chars, restricted charset); credentials
  validated per kind (stable: exactly 32 lowercase hex chars).

## Logging and privacy

- Bearer tokens are never logged; only digests are stored. Login logging
  records user ID, username and client kind — not credentials, not
  hardware hashes.
- Stable login hardware hashes (osu! path MD5, adapter MACs, uninstall
  ID, disk signature) are **parsed but discarded** in v0.1.0 — Nagoya
  does not fingerprint clients (documented limitation; a future
  anti-cheat design would need an explicit policy).
- No third-party telemetry. `tracing` logs go to stdout only.

## Deployment security requirements

- **TLS termination is required** in production (reverse proxy in front
  of the gateway) for both stable (credential digests) and lazer (raw
  passwords in the OAuth password grant) traffic.
- Client IPs: the gateway uses the direct peer address when available,
  else `X-Forwarded-For`. Only trust `X-Forwarded-For` from your own
  reverse proxy; direct exposures should rely on the peer address.
- `nagoya create-user` is a **local development/admin command**; never
  expose it remotely. Since v0.2.0 it prompts on the terminal with
  hidden input (with confirmation) when no credential is supplied, and
  refuses when no terminal is available. Scripted provisioning may use
  the `NAGOYA_CREDENTIAL` env var; passing secrets in argv is
  discouraged (process listings, shell history). No hardcoded
  production credentials exist anywhere in the codebase.
- OAuth clients are validated since v0.2.0 against an
  operator-configured registry (`NAGOYA_OAUTH_CLIENTS_FILE`): registered
  clients are **confidential** (Argon2id PHC secret hash, verified on
  every token request) or **public** (no secret), with per-client grant
  allowlists. Unknown clients and bad secrets receive 401
  `invalid_client`; disallowed grants receive 400
  `unauthorized_client`. Generate `secret_phc` values with
  `nagoya oauth-client-secret` (interactive hidden prompt; never argv).
  Without a registry the gateway runs in **open development mode**
  (v0.1.0 behavior) and logs a prominent warning at startup — not
  suitable for production. Nagoya still never embeds or validates ppy's
  official client credentials; self-hosters issue their own clients.

## Prohibited practices (project policy)

- Never intercept another user's traffic, collect official account
  credentials, impersonate official servers, or disable security checks.
- Never ship hardcoded production credentials or secrets.
- Never redistribute copyrighted beatmaps, music, skins or branding.

## Score submission security (v0.2.0)

- **Server-derived identity**: lazer submissions derive user, beatmap
  and ruleset from the server-issued score token and the authenticated
  session, never from the request body. Stable-format submissions
  authenticate with the account credential and verify beatmap identity
  (ID + MD5) against official metadata.
- **Never trust client-derived metrics**: pp is always server-computed
  (pinned rosu-pp 4.0.1, bounded inputs, finite/range-checked results);
  client-provided pp/ranks/positions are never read. Accuracy is
  recomputed from judgement counts and cross-checked (0.01pp) when the
  counts determine it; otherwise the score is recorded as
  client-reported and **not competitive**.
- **Idempotency**: submissions are keyed by a client-unique key
  (stable online checksum / lazer score token) with a UNIQUE database
  index; concurrent duplicates record exactly once.
- **Bounded workloads**: beatmap files are size-bounded (16 MiB) and
  suspicion-checked before pp calculation; statistics, mods and score
  values are range-validated; automation-assisted (autoplay/cinema)
  submissions are rejected.
- **Stable score submissions** (v0.4.3): decrypted fields are still
  untrusted client input. Authentication is the form credential
  (`CredentialKind::StableMd5Hex`) plus online presence; beatmap identity
  is verified by MD5 against official metadata and the form `bmk`
  cross-check; decryption success is never treated as proof of score
  authenticity. Multipart input is bounded (body 16 MiB, ≤32 fields,
  scalar fields ≤4 KiB, ciphertext ≤64 KiB, replay ≤8 MiB), requests are
  rate-limited through the shared account limiter, and provider failure
  answers 503 rather than accepting plaintext. Replay blobs are written
  atomically and checksummed before metadata attachment.
- **Pending score tokens** are persisted through `ScoreTokenRepository`
  (PostgreSQL in production; in-memory adapter for tests/development) with
  explicit pending/consumed/expired states, atomic CAS consumption and
  read-time expiry (`NAGOYA_SCORE_TOKEN_TTL_SECS`).

## Social layer security (v0.3.0)

- **Server-side enforcement**: every permission rule (membership,
  moderated channels, silences, blocks, mutes, friend-only DMs,
  restricted accounts, rate limits) is enforced inside
  `nagoya-social::SocialService`; gateways cannot bypass them, and
  history reads apply the same block/mute sender filters as live
  delivery (no pull-based bypass).
- **Privacy defaults**: friend-only DMs, private channels invite-only,
  restricted users treated as nonexistent, bounded message retention
  (default 1000/channel, configurable), no IP addresses or device
  identifiers stored in the social schema.
- **Moderation authorization**: the moderator privilege is checked
  inside the service for every moderation operation; the admin CLI
  acts through a moderator account (same checks) and every action is
  append-only audit-logged with actor, target, reason and expiry.
- **Abuse limits**: per-user token-bucket rate limits for messages and
  reports; bounded per-session outboxes (256 events, drop-oldest with
  drop counting) bound slow-consumer resource use; message length
  limits reject oversized input.
- **Known gaps** (docs/compatibility.md): presence is not
  block-filtered; mute and reports have no client wire operation yet;
  lazer `chat/updates` has no long-poll hold.

## Legacy cipher provider security assessment (v0.4.3)

The isolated legacy provider implements exactly one operation:
Rijndael-256-CBC decryption with PKCS#7 padding, needed by the stable
score submission contract (ADR-0005/ADR-0013).

- **Algorithm distinction**: Rijndael with 256-bit blocks is **not AES**
  (AES is Rijndael restricted to 128-bit blocks). AES/FIPS validations
  and library-wide cryptographic certifications do **not** automatically
  cover Rijndael-256.
- **Implementation**: Bouncy Castle C# 2.6.2 (`RijndaelEngine(256)`),
  MIT-licensed, pinned by NuGet version and built reproducibly with
  `tools/legacy-crypto-provider/build.sh` as a NativeAOT single binary.
  Bouncy Castle is long-maintained and widely deployed, but the Rijndael
  engine is a lookup-table implementation without a constant-time
  security claim; timing side channels are not mitigated inside the
  cipher. In this protocol the key is derived from a fixed public prefix
  and the public client version string, and the IV is client-supplied,
  so the cipher provides legacy wire obfuscation, not a protected
  long-term secret; the provider is still isolated to bound exposure.
- **Minimal capability**: no encryption/key generation exposed, fixed
  32-byte key and IV, one operation, length-prefixed stdin/stdout frames,
  bounded ciphertext (64 KiB), block alignment enforced, status codes
  only on failure.
- **Isolation**: spawned lazily as a persistent local helper with a
  cleared environment (`env_clear`), no network listener, no database
  credentials/access, no shell, stderr discarded; requests serialized;
  default per-request timeout 2 s; timeout or framing failure kills and
  discards the child and the next request spawns a fresh one. Missing
  helper disables the endpoint (404); transient failure → 503. Deployment
  is optional via `NAGOYA_RIJNDAEL_PROVIDER`.
- **Verification**: `--self-test` against the published Gladman/NIST
  Rijndael-256 vector; Rust integration tests against an independently
  derived CBC/PKCS#7 vector (Bouncy Castle Java 1.87), bad-padding
  rejection without process loss, bounds, concurrent requests, missing
  helper and timeout-kill/recovery.
- **Decrypted data handling**: decrypted score/client-hash text is
  bounded and parsed strictly; malformed input is rejected; neither the
  password digest nor the client hash is logged; secrets never enter
  error messages.

## Operational hardening notes (v0.4.3)

- Replay storage growth: per-blob bound 32 MiB; `FileReplayBlobStore`
  uses atomic temp+fsync+rename; storage is operator-managed via
  `NAGOYA_REPLAY_DIR` quota/monitoring. The pinned `lzma-rs = 0.3.0`
  encoder is literal-only (compatible LZMA, modest compression — measured
  in `docs/verification/actual-client-report.md`).
- Memory/connections: SignalR session buffering is bounded (4 sessions/
  connection, 300 000 frames/session, drop-oldest outbound queues);
  PostgreSQL pool `max_connections(8)`; graceful shutdown flips the hub
  shutdown watch and aborts the maintenance task.
- Portable measurements: `tools/client-lab/scripts/soak_test.py`
  (concurrent submissions, duplicate-token race, replay upload/download,
  reconnect, token expiry, RSS/FD/DB connection sampling).

## Web session security (v0.9.0)

- **HttpOnly session cookies**: the web frontend authenticates with the
  `nagoya_session` cookie (HttpOnly, SameSite=Lax, `Secure` when
  `NAGOYA_COOKIE_SECURE` is enabled — default true). The session token
  never touches JavaScript-readable storage; the v0.8.0 localStorage
  bearer-token pattern is removed.
- **CSRF protection**: state-changing requests authenticated via the
  session cookie must echo the `nagoya_csrf` cookie value in the
  `X-CSRF-Token` header (double-submit cookie pattern). Bearer-token
  authentication is exempt (it is not ambient authority). The CSRF
  cookie is JS-readable by design (the SPA must read it to echo it).
- **Session fixation prevention**: a fresh session token is generated
  at every login; previous tokens are never reused.
- **Safe password change**: `POST /api/v2/auth/password` verifies the
  current password before replacing it and revokes all *other*
  sessions on success (the current session is kept) — since v0.9.1 via
  a single storage operation (`revoke_all_user_sessions_except`), so
  every other session is invalidated, not only the newest page of the
  bounded session listing. Only `RawPassword` accounts can change
  passwords through this flow (stable-MD5 accounts are
  operator-provisioned per ADR-0005).
- **Session management**: users can list (`GET /api/v2/auth/sessions`)
  and revoke (`DELETE /api/v2/auth/sessions/{id}`) their own sessions;
  ownership is verified server-side by direct ID lookup (v0.9.1 — not
  via the bounded session listing, so sessions beyond the newest page
  remain revocable; no cross-user enumeration — foreign session IDs
  answer 404). `POST /api/v2/auth/logout-all` revokes every session
  of the current user.
- **Account enumeration resistance**: web login errors do not
  distinguish "unknown user" from "wrong password" (same 401 shape);
  the shared account service burns a dummy-hash verification on
  unknown users for timing equalization.
- **Known limitation (v0.9.1 review):** `POST /api/v2/auth/login` is
  itself not CSRF-protected (login CSRF — an attacker site cannot read
  responses but may be able to set the session cookie via a cross-site
  POST in browsers without third-party cookie blocking). Mitigations:
  `SameSite=Lax` on both cookies, no CORS headers are emitted anywhere
  (cross-origin reads fail closed), and the CSRF double-submit
  protects every authenticated state-changing endpoint. Tracked as an
  accepted risk for v0.9.1; a pre-auth CSRF token rotation would be
  the follow-up hardening.

## Trusted reverse proxies (v0.9.0)

- `NAGOYA_TRUSTED_PROXIES` declares trusted proxy addresses/ranges
  (comma-separated IPs or CIDRs, e.g. `127.0.0.1,10.0.0.0/8,::1`).
  Malformed entries abort startup (fail-fast).
- `X-Forwarded-For` is honored **only** when the direct peer is a
  trusted proxy: the chain is walked right-to-left, skipping trusted
  hops, and the first untrusted address is the client IP. When the
  peer is not trusted, forwarding headers are ignored entirely so
  clients cannot spoof their IP to evade rate limits or bans.
- Malformed forwarding chains fail closed (v0.9.1): if **any** entry
  in the chain fails to parse, the header is ignored wholesale and
  the direct peer address is used — a partially-parsed chain is never
  walked (the v0.9.0 implementation silently dropped malformed
  entries and kept walking, contradicting this contract).
- When unset, no proxy is trusted and the direct peer address is
  always authoritative.
- Documented deployment configurations (Caddy, Cloudflare) are in
  `docs/self-hosting.md`.

## Moderation authorization (v0.9.0, tier model v0.9.1)

- All moderation endpoints (`/api/v2/mod/*`) enforce the moderator
  privilege **server-side** via `nagoya-social`'s `require_moderator`
  check against the stored user record. The gateway translates HTTP
  only; permission logic is never duplicated in the gateway or the
  frontend. Hidden UI elements are not a security boundary.
- **Privilege tiers (v0.9.1):** staff authorization distinguishes
  moderators from administrators (OWNER/DEVELOPER). Administrators
  pass every moderator check (`ClientPrivileges::is_moderator` =
  moderator bit or admin tier). Granting or revoking the moderator
  privilege is an **administrator-only** action
  (`SocialService::set_moderator` requires the admin tier) — moderators
  cannot escalate privileges by minting new moderators. The first
  administrator is provisioned on the server host with
  `nagoya create-user --admin` (operator-trust bootstrap).
- **Protected accounts (v0.9.1):** moderation actions (restrict,
  silence, unsilence, kick, session revocation, moderator grants)
  require the actor's staff rank to be at least the target's
  (`ClientPrivileges::staff_rank`: 0 none, 1 moderator,
  2 administrator) — insufficiently privileged actors cannot modify
  protected (higher-tier) accounts.
- Every moderation action (restrict, silence, kick, grant/revoke
  moderator, session revocation, report resolution) is recorded in the
  append-only moderation audit log with the acting moderator, target,
  reason and timestamp.
- State-changing moderation endpoints are CSRF-protected when
  cookie-authenticated.


## Media, ranking history and community surfaces (v0.10.0)

- **Decoded-image validation and resource bounds:** uploads accept only
  JPEG/PNG/WebP signatures/format detection; the decoder receives explicit
  dimension and allocation limits (`NAGOYA_MEDIA_MAX_SOURCE_PIXELS`,
  source side 8192) in addition to the upload byte bound
  (`NAGOYA_MEDIA_MAX_UPLOAD_BYTES`, default 8 MiB). Decoding/validation
  failures answer 415/422; no partial metadata or blob survives a failed
  upload.
- **Metadata stripping:** every accepted image is re-encoded from decoded
  pixels to a normalized JPEG (opaque) or PNG (alpha), removing EXIF/GPS
  and all embedded metadata. Only JPEG/PNG are served; no SVG, HTML or
  remote-URL image processing exists, eliminating SSRF/XSS image vectors.
- **Path and filename safety:** client filenames/multipart field names are
  never used for storage paths. Blob paths use server-assigned numeric IDs
  + fixed variant/extension under the configured media root; writes use a
  temp file in the target numeric directory + fsync + rename and reject
  media ID 0. Deletions are confined to the numeric asset directory.
- **Untrusted archives:** `.osz`/zip cover extraction is bounded (512
  entries, 8 MiB per entry, upload byte bound) and performed in memory;
  absolute paths, backslashes, drive prefixes, NULs, `.`/`..` components
  and traversal are rejected; archive header consistency (local vs central
  directory) is validated and no archive entry is ever written to disk.
  The `zip` dependency is pinned to 9.10.1 (clears zip 2.6.1 RustSec
  advisories; enforced by the CI dependency/license policy gate).
- **Authorization:** avatar/profile-cover upload/removal changes only the
  authenticated user's own references (bearer or HttpOnly cookie + CSRF for
  cookie writes). Beatmap artwork and all `/api/v2/mod/news*` operations are
  moderator-gated server-side by the shared social service; cookie writes
  require CSRF. Public media retrieval is read-only by immutable ID/
  variant; unreferenced assets are deleted, referenced assets are
  protected by reference counting across all three ownership domains.
- **Delivery hardening:** media responses set
  `Cache-Control: public, max-age=31536000, immutable`, ETag/304 and
  `X-Content-Type-Options: nosniff` with a fixed `image/jpeg` or
  `image/png` content type. No user-controlled content types or redirects
  are emitted.
- **News content:** Markdown bodies are stored as text and rendered by the
  web client's fixed escaping renderer (HTML is escaped first; only
  headings, lists, blockquotes, code and safe http(s)/relative links are
  converted). News management does not render HTML server-side.
- **Community endpoints:** notification mark-read and friends/blocks/mutes
  mutations accept web cookie sessions only with the CSRF double-submit
  header; recipient/owner scoping is enforced by the social service.
  Room details/participant roster and durable match results follow the
  existing private-room visibility rules (404 to non-participants and
  anonymous viewers); restricted profiles/players are omitted.
- **Rank history:** snapshots exclude restricted accounts before rank
  assignment; the public read endpoint treats restricted profiles as
  nonexistent (404); only ranked non-restricted records are stored.
- **Honest limitations:** per-user profile privacy and notification
  preference settings are not implemented (no schema/API) and the UI says
  so; operators must manage media directory permissions/backups and storage
  growth; no S3 adapter exists in v0.10.0.
