# ADR-0013: Legacy cipher provider for stable score submission (v0.4.3)

- Status: accepted, implemented
- Date: 2026-12-20

## Context

The osu!stable score submission contract encrypts the score payload with
Rijndael-256-CBC and PKCS#7 padding (256-bit blocks; not AES). ADR-0005
amended the engineering policy to "Rust-first, not Rust-only": an
established non-Rust library may be used where a sufficient Rust
implementation is unavailable, behind a narrow, isolated, bounded
interface. The v0.2.0–v0.4.2 investigations found no maintained, audited
Rust implementation with Rijndael-256 decryption.

## Decision

- Use **Bouncy Castle C# 2.6.2** (`BouncyCastle.Cryptography`, MIT) in a
  small isolated helper process at `tools/legacy-crypto-provider/`.
  Bouncy Castle Java was the primary alternative; both expose the same
  `RijndaelEngine(256)` primitive. C# was selected because .NET 10 can
  publish a NativeAOT single executable (no runtime required on the
  server host), while the build requires only the .NET SDK at build time.
- Narrow Rust abstraction: `nagoya-legacy-crypto` exposes only
  `Rijndael256Provider::decrypt_cbc_pkcs7(&key: &[u8;32], &iv: &[u8;32],
  ciphertext)`. No encryption, key generation or other algorithms are
  exposed.
- Wire protocol: length-prefixed big-endian binary frames over stdin/stdout;
  one decrypt operation; fixed 32-byte key/IV; ciphertext bounded to
  64 KiB and block-aligned; helper returns status + payload, never secrets.
- Process isolation: persistent helper spawned lazily with a cleared
  environment, no network listener, no database access, no shell;
  requests serialized; per-request timeout (default 2 s); on timeout or
  protocol failure the child is killed and the next request spawns a
  fresh helper. Absent/misconfigured helper disables the endpoint
  (honest 404); transient provider failure answers 503.
- Deployment is optional: `NAGOYA_RIJNDAEL_PROVIDER` selects the helper
  binary. Without it stable score submission stays disabled; all other
  features are unaffected.
- Tests: published Gladman/NIST-derived Rijndael-256 block vector
  (`--self-test`), independently derived CBC/PKCS#7 vector (Bouncy Castle
  Java 1.87), bad-padding rejection, input bounds, concurrent requests,
  missing helper and timeout-kill/recovery tests.
- Security assessment is recorded in `docs/security.md`: Bouncy Castle
  is widely deployed and maintained, but Rijndael-256 is **not AES** and
  is not covered by AES/FIPS validations; the cipher implementation is a
  table-lookup design without a constant-time claim. The osu! key is
  derived from a fixed public prefix and the public client version; the
  IV is client-controlled; decryption provides no authentication. All
  decrypted fields are treated as untrusted client input and pass through
  the shared score validation.

## Consequences

- Stable score submission is unblocked without hand-written cryptography
  or weakening validation.
- The helper is an extra optional build artifact (`build.sh`), not a
  mandatory runtime dependency of Nagoya itself.
- Non-Rust dependency policy requirements (narrow interface, license,
  pinning, security assessment, reproducible build, integration tests,
  minimal runtime, optional deployment) are met and documented in
  `tools/legacy-crypto-provider/README.md`.
