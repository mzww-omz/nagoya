# Legacy cipher provider

Isolated local helper providing the single legacy operation Nagoya needs
for osu!stable score submission: **Rijndael-256-CBC with PKCS#7 padding
decryption** (256-bit blocks — not AES). It is a narrow non-Rust dependency
admitted under the v0.4.3 Rust-first-not-Rust-only policy (ADR-0005).

## Components

- `LegacyCryptoProvider.csproj` — .NET 10 project pinning
  `BouncyCastle.Cryptography` **2.6.2**.
- `Program.cs` — length-prefixed big-endian stdin/stdout protocol; no
  network listener, no database access, no environment configuration,
  bounded frames (`<= 65536` ciphertext bytes), fixed 32-byte key/IV, one
  decrypt operation.
- `build.sh` — reproducible build producing a NativeAOT single executable
  at `bin/nagoya-legacy-crypto-provider` (falls back to self-contained
  single-file publish when NativeAOT is unavailable). Requires .NET 10 SDK
  at build time only; the NativeAOT executable has no runtime dependency.

## Usage

```sh
tools/legacy-crypto-provider/build.sh
tools/legacy-crypto-provider/bin/nagoya-legacy-crypto-provider --self-test
```

Configure Nagoya with
`NAGOYA_RIJNDAEL_PROVIDER=/path/to/nagoya-legacy-crypto-provider`. Without
it, the stable score submission endpoint stays disabled (honest 404) and
all other features are unaffected.

## Protocol

```text
request  := u32_be body_len, body
body     := version=1:u8, op=1:u8, key:32, iv:32, ct_len:u32_be, ciphertext
response := u32_be body_len, body
body     := status:u8, payload
status   := 0 ok (payload = plaintext)
          | 1 invalid request
          | 2 padding/ciphertext invalid
          | 3 internal failure
```

## Tests and evidence

- `--self-test` verifies the pinned Bouncy Castle build against the
  published Rijndael-256 block-cipher vector from Brian Gladman's vector
  set (as mirrored in Bouncy Castle's `RijndaelTest`).
- `crates/nagoya-legacy-crypto` integration tests verify a CBC/PKCS#7
  known-answer vector derived independently with Bouncy Castle Java 1.87
  (`bcprov-jdk18on-1.87.jar`, SHA-256
  `12d2d3dd82a9ec15e92ec7c7943ee64f6097c6dc12c07e984f1693b77565b9aa`),
  bad-padding rejection without process loss, input bounds, concurrent
  requests over the persistent helper, and missing-helper failure.
- Tests skip with a note when the helper binary has not been built.

License: Bouncy Castle C# is MIT-licensed; compatible with AGPL-3.0-only.
