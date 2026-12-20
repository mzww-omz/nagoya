# Score submission contracts

Evidence levels follow ADR-0006. Stable evidence is **community-verified**
(bancho.py @ `f10c03a3`; the stable client is closed-source) plus actual
client traffic observed in the macOS laboratory on 2026-12-20. Lazer
evidence is **primary** (ppy/osu @ `88a1332`, ppy/osu-web @ `110e9d0`,
ppy/osu-server-spectator @ `69129dd`).

Nagoya normalizes both contracts into `nagoya_scoring::ScoreSubmission`
at the gateway boundary; all validation lives in `nagoya-scoring` and is
shared (AGENTS.md §4, §8).

## osu!lazer (implemented; actual-client verified v0.4.0/v0.4.1)

Flow (ppy/osu `osu.Game/Screens/Play/SoloPlayer.cs`,
`SubmittingPlayer.cs`):

```text
POST /api/v2/beatmaps/{beatmapId}/solo/scores      → { id: scoreToken }
SignalR /spectator BeginPlaySessionV2 / SendFrameDataV2 (replay frames; v0.4.3)
PUT  /api/v2/beatmaps/{beatmapId}/solo/scores/{token}  (raw JSON)
SignalR /spectator EndPlaySessionV2 → replay attached after score exists (v0.4.3)
```

- Token creation (`CreateSoloScoreRequest`): form parameters
  `version_hash`, `beatmap_hash`, `ruleset_id` (multipart/form-data from
  the actual client). osu-web (`ScoreTokensController@store`,
  `ScoreToken::assertValid`) requires exact beatmap checksum equality and
  a valid ruleset; Nagoya additionally requires the ruleset to match the
  beatmap exactly (documented difference).
- Submission (`SubmitSoloScoreRequest`): raw JSON, `Content-Type:
  application/json`, accepted field subset `accuracy`, `max_combo`,
  `maximum_statistics`, `mods`, `passed`, `rank`, `statistics`,
  `total_score`, `total_score_without_mods`. User, beatmap, ruleset and
  timestamps are derived server-side from the token and session — never
  trusted from the body. PP is never read from the client.
- Idempotency: the server-generated score token is the correlation key;
  the token is the `submission_key`, repeated PUTs return the originally
  stored score. Concurrent identical PUTs return the same score id
  (integration-tested; 16-way race in the portable soak check).
- Validation (osu-web contract mirrored): known rank, accuracy in
  [0,1], total_score in 1..2147483647, max_combo/passed present, non-empty
  normalized statistics (snake_case keys, integer values, zero omitted,
  ≤ 32 entries), mod exclusivity.
- Nagoya additions (v0.4.1, migration 0008): server-side accuracy
  recomputation from `statistics` + `maximum_statistics` with pinned
  ruleset-specific judgement weights (ppy/osu @ `88a1332`
  `ScoreProcessor.GetBaseScoreForResult`), hard checks (achieved ≤
  maximum, accuracy cross-check 0.01 pp tolerance, combo bound, grade
  bounds) and conservation soft check; incomplete maximum statistics →
  client-reported, non-competitive. Beatmap identity verified against
  metadata (ID + MD5); server-computed pp via pinned rosu-pp 4.0.1.
- Replay upload (v0.4.3): SignalR `/spectator` hub methods
  `BeginPlaySessionV2(scoreToken, SpectatorState)`,
  `SendFrameDataV2(scoreToken, FrameDataBundle)`,
  `EndPlaySessionV2(scoreToken, SpectatedUserState)` implemented from
  ppy/osu @ `88a1332` and osu-server-spectator @ `69129dd`
  (`SpectatorHub.cs`, `ScoreBuffer.cs`, `ScoreUploader.cs`,
  `FileScoreStorage.cs`). MessagePack is positional (`[Key(n)]` arrays):
  `SpectatorState = [beatmapId?, rulesetId?, APIMod[], state,
  maximumStatistics]`; `FrameDataBundle = [FrameHeader, frames]`;
  `FrameHeader = [totalScore, accuracy, combo, maxCombo, statistics,
  ScoreProcessorStatistics, receivedTime?, mods?,
  totalScoreWithoutMods?, pauses?]`; `LegacyReplayFrame = [time,
  mouseX?, mouseY?, buttonState]`; `APIMod = [acronym, settings?]`.
  `ReceivedTime` is a MessagePack-CSharp `DateTimeOffset` encoded as
  `[timestamp-ext(-1), offsetMinutes]`; `nagoya-signalr` preserves the
  timestamp extension for this. `Statistics`/`MaximumStatistics` map keys
  are HitResult integers (string names also accepted). On
  `EndPlaySessionV2` the token is resolved to the stored score (short
  bounded retry for the upload race), ownership/pass/ranked status are
  verified, frames are accumulated with bounds (4 sessions/connection,
  1024 frames/bundle, 300 000 frames/session, 1024 pauses, coordinate and
  time bounds), serialized to legacy `.osr` (`LegacyScoreEncoder` version
  30000019, LZMA blocks as 5-byte properties + 8-byte size + stream via
  pinned `lzma-rs = 0.3.0`) and attached through `ReplayService` with
  atomic blob write + persistent metadata. Live spectating
  (`StartWatchingUser` broadcast) is intentionally **not implemented**;
  `StartWatchingUser` returns an explicit error and `EndWatchingUser` is
  an idempotent no-op. `UserScoreProcessed` is sent after replay
  attachment. Evidence: synthetic SignalR/HTTP integration test
  (`crates/nagoya-lazer-gateway/tests/spectator_replay.rs`) and portable
  soak script; actual-client replay upload verification on the macOS host
  was BLOCKED/NOT TESTED in this session (see verification report).
- Pending score tokens persist via `ScoreTokenRepository` (v0.4.1,
  migration 0009, ADR-0010): PostgreSQL in production, in-memory for
  tests; explicit pending/consumed/expired states, atomic CAS
  consumption, expiry enforced at read time
  (`NAGOYA_SCORE_TOKEN_TTL_SECS`, default 3600 s); restart recovery
  verified live v0.4.1 and expiry re-verified by the v0.4.3 soak check.

## osu!stable (implemented v0.4.3; integration-tested)

Contract (bancho.py @ `f10c03a3` `app/api/domains/osu.py:626-702`,
`app/encryption.py:36-59`, `app/objects/score.py:192-268`,
`app/services/score_submission.py`), confirmed by captured actual-client
traffic on 2026-12-20:

- Endpoint: `POST /web/osu-submit-modular-selector.php` (multipart).
- Form fields: `x`, `ft`, `fs`, `bmk` (beatmap MD5 cross-check), `sbk`
  (optional storyboard MD5), `iv` (base64 of exactly 32 bytes), `c1`
  (`unique_id1|unique_id2`), `st`, `pass` (password MD5), `osuver`
  (8 digits, `YYYYMMDD`), `s` (base64 encrypted client hash);
  multipart part `score` exactly twice: `[0]` = base64 encrypted score
  text, `[1]` = replay file. The reference declares a `token` header;
  the actual Stable40 build observed here omitted it on the
  POST, so Nagoya accepts its presence (bounded/syntax-checked) but does
  not require it. Authentication is the form credential plus online
  presence.
- Bounds: request body ≤ 16 MiB, ≤ 32 multipart fields, scalar fields
  ≤ 4 KiB, score/client-hash ciphertext ≤ 64 KiB/16 KiB, replay ≤ 8 MiB
  (service cap 32 MiB), strict field shapes and exactly two `score`
  parts.
- Encryption: **Rijndael-CBC with 32-byte (256-bit) blocks**, key =
  ASCII `osu!-scoreburgr---------` + `osuver` (32 bytes), PKCS#7 padding
  with block size 32, IV = decoded `iv` (32 bytes). This is Rijndael-256,
  **not** AES. Decryption runs in the isolated Bouncy Castle C# 2.6.2
  helper via `nagoya-legacy-crypto` (ADR-0013); the helper has no network
  listener/DB access, fixed operation, bounded input, 2 s timeout and
  kill/restart on failure. Provider unavailable → HTTP 503; decrypt or
  malformed input → empty 200 (reference failure shape).
- Decrypted score fields (colon-delimited, 18 fields observed):
  beatmap MD5, username (one trailing supporter space stripped),
  client online checksum, n300, n100, n50, ngeki, nkatu, nmiss, score,
  max_combo, perfect (`True`/`False`), grade (`XH`/`X`/`SH`/`S`/`A`/`B`/
  `C`/`D`/`F`/`N`), mods decimal bitfield, passed (`True`/`False`),
  vanilla mode (0–3), client time `yyMMddHHmmss`, osu version with
  optional trailing client-flag spaces. Decrypted client hash is
  bounded/validated but never stored or logged (privacy policy).
- Server-side processing: bound upstream metadata by MD5 (unknown →
  `error: beatmap`), `bmk` must equal the decrypted beatmap MD5,
  authenticate `Username` + `pass` as `CredentialKind::StableMd5Hex`,
  require online presence, map mods/counts/grade/mode to the shared
  `ScoreService` (beatmap identity, mod validation, statistics/combo
  checks, server-recomputed accuracy, server-computed pp for competitive
  Vanilla), transactional persistence and ranking update. Stable scores
  remain in the Stable partition (ADR-0007). Decryption is **not**
  authenticity: all decrypted fields are untrusted input and validation
  is never weakened.
- Idempotency: submission key = client online checksum (field 2),
  unique per user; duplicate → `error: no` and no second row. Online
  checksum recomputation is not performed because hardware hashes are
  deliberately not persisted (docs/security.md).
- Replay association: for a passed stored score, replay bytes ≥ 24 bytes
  are attached as `ReplayFormat::StableOsr` through `ReplayService`
  after the score row exists (blob written atomically/checksummed before
  metadata update); failed/too-short uploads leave `has_replay=false`.
- Responses (HTTP 200 plain text): pipe-delimited submission charts on
  success (`beatmapId`, `beatmapSetId`, `approvedDate`, `chartId:beatmap`
  before/after rank/rankedScore/totalScore/maxCombo/accuracy/pp,
  `onlineScoreId`, `chartId:overall` before/after, `achievements-new:`);
  `error: beatmap`; `error: no` for duplicate/failed/rejected plays;
  empty body for malformed input or auth failure; 429 rate-limited;
  503 provider/storage unavailable; 404 when the provider is not
  configured (optional deployment).
- Unavailable chart fields (per-beatmap play/pass counters and per-mode
  max combo) are emitted empty rather than fabricated.
- Provider evaluation history: the v0.4.3 decision (Bouncy Castle C#
  native helper) and the earlier rejected Rust candidates are recorded
  in ADR-0005/ADR-0013 and `tools/legacy-crypto-provider/README.md`.
