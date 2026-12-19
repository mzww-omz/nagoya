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
- Constant-time digest comparison (`subtle`).

## Authentication rate limiting

- Token-bucket limiter per `IP + username` pair (default burst 10,
  sustained 1 per 5 s), bounded to 65 536 tracked keys with
  least-recently-seen eviction.
- Unknown-user logins burn a verification against a dummy hash so timing
  does not reveal account existence; error messages do not distinguish
  "unknown user" from "wrong credential".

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
  expose it remotely. Credentials can be passed via the
  `NAGOYA_CREDENTIAL` env var to avoid argv exposure. No hardcoded
  production credentials exist anywhere in the codebase.
- OAuth `client_id`/`client_secret` are accepted but not validated:
  Nagoya is not the issuer of ppy's official client credentials, and
  embedding or validating ppy's secrets is prohibited. Self-hosters
  issue their own client configuration.

## Prohibited practices (project policy)

- Never intercept another user's traffic, collect official account
  credentials, impersonate official servers, or disable security checks.
- Never ship hardcoded production credentials or secrets.
- Never redistribute copyrighted beatmaps, music, skins or branding.
