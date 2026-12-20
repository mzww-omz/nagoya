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
variable-time).

## Amendment (v0.4.3): Rust-first, not Rust-only

Nagoya is Rust-first, **not** Rust-only. Established non-Rust libraries may
be used where sufficient Rust implementations are unavailable. Admission
requirements for any non-Rust dependency:

1. narrow, documented interface;
2. license compatibility with AGPL-3.0-only;
3. pinned version and reproducible build;
4. recorded security assessment of the specific algorithm (a library-wide
   certification does not cover every algorithm it ships);
5. integration tests at the boundary;
6. minimal additional runtime requirements, with optional deployment where
   practical.

Providers run isolated: no independent database access, no public network
exposure, bounded inputs, request timeouts and safe failure behavior. The
prohibition against hand-written production cryptographic primitives remains.

### Legacy Rijndael-256 provider

The stable score submission contract uses **Rijndael-256-CBC with PKCS#7
padding** (256-bit blocks; this is not AES, which is Rijndael restricted to
128-bit blocks). Established Bouncy Castle implementations were evaluated
for Java and C#:

| Candidate | Assessment |
|---|---|
| Bouncy Castle Java (`bcprov-jdk18on`) | Long-maintained, widely deployed, Rijndael-256 engine present; requires a JVM at runtime. |
| Bouncy Castle C# (`BouncyCastle.Cryptography`) | Long-maintained port of the same cipher, pinned NuGet package; can be published as a self-contained/native single-file helper needing no runtime installed on the host. |

**Decision:** use **Bouncy Castle C# 2.6.2** (`BouncyCastle.Cryptography`
2.6.2) in an isolated local helper process (`tools/legacy-crypto-provider/`)
speaking a narrow length-prefixed binary protocol over stdin/stdout with the
Rust abstraction in `nagoya-legacy-crypto`. The helper has no database
access, no network listener, only decryption capability (Rijndael-256-CBC,
PKCS#7), bounded request sizes, a request timeout, and is killed and
restarted on failure. Deployment is optional: without a configured helper
path the stable submission endpoint stays disabled. Known-answer tests use
published Gladman/NIST-derived Rijndael vectors and independently derived
CBC/PKCS#7 vectors; security properties and limits are recorded in
`docs/security.md`.

## Consequences

No cryptographic primitives are implemented from scratch; established
implementations are used (RustCrypto for Argon2id/session tokens, the
isolated Bouncy Castle C# helper for legacy Rijndael-256). Credential
semantics per client are explicit rather than silently unified.
