# Score submission contracts

Evidence levels follow ADR-0006. Stable evidence is **community-verified**
(bancho.py @ `f10c03a3`; the stable client and official Bancho are
closed-source). Lazer evidence is **primary** (ppy/osu @ `88a1332`,
ppy/osu-web @ `110e9d0`, ppy/osu-server-spectator @ `69129dd`).

Nagoya normalizes both contracts into `nagoya_scoring::ScoreSubmission`
at the gateway boundary; all validation lives in `nagoya-scoring` and is
shared (project requirements §5, §8).

## osu!lazer (implemented, integration-tested with a synthetic client)

Flow (ppy/osu `osu.Game/Screens/Play/SoloPlayer.cs`,
`SubmittingPlayer.cs`):

```text
POST /api/v2/beatmaps/{beatmapId}/solo/scores      → { id: scoreToken }
SignalR /spectator BeginPlaySessionV2/SendFrameDataV2 (replay frames; NOT implemented in Nagoya v0.2.0)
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
- Nagoya additions: server-side accuracy recomputation from the mapped
  judgement counts with a 0.01pp cross-check tolerance; scores whose
  statistics include slider ticks (lazer slider-accuracy scoring) are
  recorded with client-reported accuracy and are **not competitive**;
  beatmap identity verified against official metadata (ID + MD5);
  server-computed pp via pinned rosu-pp 4.0.1.
- Replay upload travels over SignalR `/spectator`
  (`BeginPlaySessionV2`/`SendFrameDataV2`/`EndPlaySessionV2`,
  osu-server-spectator `SpectatorHub.cs`, `ScoreUploader.cs`) — **not
  implemented** in Nagoya v0.2.0; `has_replay` is therefore always
  false.
- Pending score tokens are held in a bounded, expiring in-memory store
  (single-instance limitation, documented in docs/security.md).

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
