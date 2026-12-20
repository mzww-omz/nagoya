# ADR-0005: Compatibility-aware credential handling

- Status: accepted
- Date: 2026-12-19

## Context

The osu!stable Bancho login sends the client-side MD5 hex digest of the
password (community-verified: bancho.py `parse_login_data`,
`app/api/domains/cho.py` @ `f10c03a3`), not the raw password. osu!lazer uses
OAuth2 password grant against `/oauth/token` with the raw password over TLS
(primary evidence: ppy/osu `osu.Game/Online/API/OAuth.cs` @ `88a1332`).
Nagoya accounts are fully independent from official osu! accounts.

## Decision

- Passwords are stored as **Argon2id** hashes (via the RustCrypto `argon2`
  crate) of the credential string received at registration.
- For Bancho (stable) logins, the client-supplied MD5 hex digest is treated
  as the credential and verified against the stored Argon2id hash. Nagoya
  never stores raw passwords or unsalted MD5 digests.
- Registration through the Lazer-style flow hashes the raw password;
  registration through the Bancho flow hashes the client MD5 hex. The two
  flows are kept distinct in the domain model (`CredentialKind`) so a
  Bancho-registered account is never silently usable where raw-password
  semantics are expected, and vice versa.
- Session tokens are 256-bit cryptographically random values (via `rand`),
  stored hashed (SHA-256) server-side, expiring and revocable.
- Authentication attempts are rate-limited per account and per IP.

Limitations are documented in `docs/security.md`: the stable client's
MD5-digest credential is a client limitation we cannot fix; TLS termination
is required in front of both gateways in production.

The stable score-submission Rijndael-256 blocker was re-evaluated on
2026-12-20 (v0.4.2). No maintained, audited Rust implementation capable
of Rijndael-256-CBC decryption was found; `commonware-cryptography-aes`
is an empty placeholder, `oqs-native-aes` is encryption-only with no
decryption/CBC, and the pure-Rust alternatives (`tc_misc_block_cipher`,
`simple-rijndael`) are unaudited/unmaintained (the former explicitly
variable-time). The endpoint remains **BLOCKED**; see
`docs/protocol/score-submission.md` for the full evaluation.

## Consequences

No cryptographic primitives are implemented from scratch; established
RustCrypto crates are used. Credential semantics per client are explicit
rather than silently unified.
