# Score submission contracts

Evidence levels follow ADR-0006. Stable evidence is **community-verified**
(bancho.py @ `f10c03a3`; the stable client and official Bancho are
closed-source). Lazer evidence is **primary** (ppy/osu @ `88a1332`,
ppy/osu-web @ `110e9d0`, ppy/osu-server-spectator @ `69129dd`).

Nagoya normalizes both contracts into `nagoya_scoring::ScoreSubmission`
at the gateway boundary; all validation lives in `nagoya-scoring` and is
shared (project requirements §5, §8).

## osu!lazer (implemented; actual-client verified v0.4.0/v0.4.1)

Flow (ppy/osu `osu.Game/Screens/Play/SoloPlayer.cs`,
`SubmittingPlayer.cs`):

```text
POST /api/v2/beatmaps/{beatmapId}/solo/scores      → { id: scoreToken }
SignalR /spectator BeginPlaySessionV2/SendFrameDataV2 (replay frames; NOT implemented)
PUT  /api/v2/beatmaps/{beatmapId}/solo/scores/{token}  (raw JSON)
SignalR EndPlaySessionV2 → spectator ScoreUploader correlates the replay (NOT implemented)
```

- Token creation (`CreateSoloScoreRequest`): form parameters
  `version_hash`, `beatmap_hash`, `ruleset_id`. osu-web
  (`ScoreTokensController@store`, `ScoreToken::assertValid`) requires
  exact beatmap checksum equality and a valid ruleset; Nagoya
  additionally requires the ruleset to match the beatmap exactly
  (osu-web also allows converts — documented difference).
- Submission (`SubmitSoloScoreRequest`): raw JSON, `Content-Type:
  application/json`. osu-web (`Solo\ScoresController@store`,
  `Score::extractParams`, `Score::assertCompleted`) accepts exactly:
  `accuracy`, `max_combo`, `maximum_statistics`, `mods`, `passed`,
  `rank`, `statistics`, `total_score`, `total_score_without_mods`.
  User, beatmap, ruleset and timestamps are derived server-side from
  the token and session — **never trusted from the body**. PP is never
  sent by the client (`SoloScoreInfo.ShouldSerializePP() => false`).
- Idempotency: the server-generated score token is the correlation key;
  osu-web locks the token row and reuses `scoreToken->score_id` on
  repeated PUTs. Nagoya mirrors this: the token is the
  `submission_key`, repeated PUTs return the originally stored score.
- Validation performed by osu-web and mirrored by Nagoya: known rank,
  accuracy in [0,1], total_score in 1..2147483647, max_combo/passed
  present, non-empty normalized statistics (snake_case keys, integer
  values, zero omitted, ≤ 32 entries), mod exclusivity.
- Nagoya additions (v0.4.1, `9eac507`, migration 0008): **server-side
  accuracy recomputation** from the submitted `statistics` +
  `maximum_statistics` using pinned ruleset-specific judgement weights
  (ppy/osu @ `88a1332` `ScoreProcessor.GetBaseScoreForResult`: osu!
  small_tick_hit=10, large_tick_hit=30, slider_tail_hit=150, meh=50,
  ok=100, good=200, great/perfect=300; taiko ok=150; catch
  great/large/small_tick_hit=300, large_bonus=200; mania perfect=305).
  Hard checks: achieved ≤ maximum per judgement, accuracy cross-check
  (0.01 tolerance), combo bound derived from maximum statistics,
  grade-vs-accuracy bounds (ppy/osu `RankFromScore` semantics).
  Soft check: judgement conservation on passed plays → non-competitive
  `inconsistent_statistics` outcome. Plays lacking complete
  `maximum_statistics` fall back to client-reported accuracy and are
  **not competitive** (ADR-0007 policy preserved; validation is never
  weakened to make submissions succeed). Beatmap identity verified
  against official metadata (ID + MD5); server-computed pp via pinned
  rosu-pp 4.0.1. **Actual-client evidence 2026-12-20**: the real client
  submits `maximum_statistics` exactly as the pinned source predicts;
  its submission was stored `server_computed` + competitive.
- Replay upload travels over SignalR `/spectator`
  (`BeginPlaySessionV2`/`SendFrameDataV2`/`EndPlaySessionV2`,
  osu-server-spectator @ `69129dd` `SpectatorHub.cs`, `ScoreUploader.cs`,
  `ScoreBuffer.cs`; MessagePack positional `[Key(n)]` decoding and
  .osr/LZMA replay encoding required) — **not implemented**; the
  transport-independent replay service, blob store and
  `GET /api/v2/scores/{id}/download` landed in v0.4.1 (`f209219`,
  ADR-0011), and `has_replay` is re-verified against actual blob
  existence at serve time (honestly false for client plays until an
  upload transport lands).
- Pending score tokens are persisted via the `ScoreTokenRepository`
  port (v0.4.1, `0b9f1cd`, migration 0009, ADR-0010): PostgreSQL
  adapter in production, in-memory adapter for deterministic
  development/tests; explicit pending/consumed/expired states, atomic
  compare-and-swap consumption, idempotent retries (the token remains
  the `submission_key`), expiry enforced at read time
  (`NAGOYA_SCORE_TOKEN_TTL_SECS`, default 3600 s). Restart recovery
  verified live 2026-12-20: a token created before a server restart
  submitted successfully afterwards; a retry returned the same score;
  an expired token answered 404.

## osu!stable (investigated — endpoint blocked, see below)

Contract (bancho.py @ `f10c03a3` `app/api/domains/osu.py:626-702`,
`app/encryption.py:36-59`, `app/objects/score.py:192-268`):

- Endpoint: `POST /web/osu-submit-modular-selector.php` (multipart).
- Form fields: `x`, `ft`, `fs`, `bmk` (beatmap MD5 cross-check), `sbk`,
  `iv` (base64 IV), `c1` (`unique_id1|unique_id2`), `st`, `pass`
  (password MD5), `osuver` (`YYYYMMDD`), `s` (base64 encrypted client
  hash); header `token`; multipart part `score` exactly twice:
  `[0]` = base64 encrypted score text, `[1]` = replay file.
- Encryption: **Rijndael-CBC with 32-byte (256-bit) blocks**,
  key = ASCII `osu!-scoreburgr---------` + `osuver`, PKCS#7 padding
  with block size 32. This is Rijndael-256, **not** AES (AES is
  Rijndael with 128-bit blocks only).
- Decrypted score fields (colon-delimited): beatmap MD5, username,
  client online checksum, n300, n100, n50, ngeki, nkatu, nmiss, score,
  max_combo, perfect, grade, mods bitfield, passed, vanilla mode,
  client time, osu version (+ client flags in trailing spaces).
- Online checksum: MD5 over the "chickenmcnuggets…" format string
  (bancho.py `app/objects/score.py:236-268`); used by bancho.py as the
  duplicate-detection key.
- Responses (HTTP 200): submission charts (pipe-delimited) on success,
  `error: beatmap` (unknown MD5), `error: no` (duplicate or failed
  play), empty body (auth failure).

### Blocker (honest status)

Nagoya v0.2.0/v0.3.0 does **not** implement the stable submission
endpoint. The blocker is cryptographic, not architectural:

- The stable client encrypts submissions with Rijndael-256-CBC
  (256-bit blocks). No maintained, audited Rust crate implements
  Rijndael with 256-bit blocks.
- ADR-0005 prohibits implementing cryptographic primitives from
  scratch, so Nagoya will not hand-roll the cipher.
- An endpoint that no real stable client can use (e.g. accepting
  unencrypted submissions) would deviate from the verified contract and
  is deliberately not provided.

### Re-investigation (v0.3.0 milestone §2)

Re-examined during the v0.3.0 milestone; the limitation is retained.
Evidence gathered:

| Option | Finding | Verdict |
|---|---|---|
| `rijndael` crate (crates.io, v0.1.1, Jan 2025, BSD-3-Clause, author ericlagergren) | Downloaded and inspected the published crate: `src/lib.rs` is a **5-line WIP stub containing only doc comments** — no cipher implementation at all. The linked GitHub repository contains only `README.md`/`LICENSE` (no source), 1 star, a single commit. | Rejected: not an implementation, no maintenance or security evidence. |
| RustCrypto `aes` crate family | AES is Rijndael restricted to 128-bit blocks; the API cannot express 32-byte blocks. | Rejected: wrong block size. |
| RustCrypto/block-ciphers Rijndael PR (all block/key lengths 16–32 bytes) | Exists as an **unmerged pull request**; not published on crates.io. NIST's SP 800-197 work on wider-block AES may accelerate upstream adoption. | Not available; re-check at future milestones. |
| FFI binding to a C library (e.g. libmcrypt) | libmcrypt is ancient and unmaintained; adds `unsafe` FFI and a non-Rust trust boundary against the project's Rust-first policy. | Rejected for now; documented as a possible future route if a maintained, audited C implementation appears. |
| Hand-rolled Rust implementation | Prohibited by ADR-0005 (no hand-written production cryptography). | Rejected by policy. |

The complete score lifecycle is instead verified end-to-end through
the lazer gateway and through client-agnostic service-level tests that
submit **stable-format** submissions (legacy mod bitmasks, stable
client kind, online-checksum idempotency keys) directly to
`ScoreService` — see `crates/nagoya-storage/tests/score_lifecycle.rs`.
When an audited Rijndael-256 implementation becomes available, the
endpoint maps onto the existing `ScoreService` unchanged.

### Re-investigation (v0.4.2, 2026-12-20)

A fresh crates.io search (`rijndael`, 2026-12-20) and source inspection
of the candidates confirmed the blocker remains; no dependency was
added:

| Candidate | Finding (2026-12-20) | Verdict |
|---|---|---|
| `commonware-cryptography-aes` 0.0.1 (2026-12-16, MIT/Apache-2.0) | Published crate is a 1,190-byte placeholder; docs state "Version 0.0.1 contains no code yet. The first release follows with the next version". | Rejected: no implementation yet. |
| `oqs-native-aes` 0.16.0 (2026-11-10, MIT) | Pure-Rust translation of liboqs/MQOM bitsliced code; provides `Rijndael256` for **ECB encryption only** (two 32-byte blocks, no inverse/decrypt, no CBC or padding); crate requires Rust 1.97 (workspace MSRV is 1.85 / current lab toolchain 1.96); 111 downloads, no independent security audit stated. | Rejected: no decryption/CBC and no audit/maintenance evidence meeting ADR-0005. |
| `tc_misc_block_cipher` 0.1.0 (2026-11-04, MIT/Apache-2.0) | Pure-Rust Rijndael port with 256-bit blocks and keys, no unsafe, KATs from Bouncy Castle; single initial release, 122 downloads, no independent audit, and README documents table-lookup/branching **variable-time** implementation that leaks key timing. | Rejected: not established/audited and variable-time. |
| `simple-rijndael` 0.3.2 (2022-05-17, MIT) | Pure-Rust osu!-oriented Rijndael-CBC with 32-byte blocks, PKCS#7/zero padding and an osu! test vector; last release 2022, single maintainer, no independent audit or security analysis. | Rejected: not maintained/audited under ADR-0005. |
| `aes` (RustCrypto) / existing crates | Remains AES-128-bit-block only; no published RustCrypto wider-block Rijndael crate and no open RustCrypto `block-ciphers` Rijndael PR found. | Unchanged: wrong block size. |

**Decision:** retain the documented blocker and do not implement
`/web/osu-submit-modular-selector.php`. ADR-0005 still prohibits a
hand-written cipher and the candidates above do not meet the
"maintained, audited implementation" bar. Re-check again when an
audited Rijndael-256-CBC implementation lands; the endpoint can then
map onto the existing `ScoreService` unchanged.

Additional stable-contract notes for that future endpoint:

- Authentication: username (score field 1) + form `pass` (password
  MD5) against `CredentialKind::StableMd5Hex` accounts.
- Idempotency key: the client online checksum (score field 2), as in
  bancho.py. Nagoya cannot recompute the checksum for verification
  because it deliberately does not persist client hardware hashes
  (docs/security.md) — documented limitation.
- bancho.py records integrity-check failures (checksum/client-hash
  mismatch) without rejecting; Nagoya's core validation (identity,
  counts, accuracy recomputation, mods) applies regardless.
