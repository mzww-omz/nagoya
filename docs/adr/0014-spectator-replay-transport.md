# ADR-0014: Lazer spectator replay upload and operations hardening (v0.4.3)

- Status: accepted, implemented
- Date: 2026-12-20

## Context

v0.4.1 shipped transport-independent replay storage (`ReplayService`,
atomic blob store, download endpoint) but no upload transport; the
actual lazer client streams replays to the SignalR `/spectator` hub and
expects the server to persist a legacy-compatible `.osr` file associated
with the score token. v0.4.3 also requires operational hardening and
portable measurements.

## Decision

- Implement only the upload half of the official `/spectator` hub
  contract (ppy/osu @ `88a1332` `ISpectatorServer`,
  `OnlineSpectatorClient`, `FrameDataBundle`, `FrameHeader`,
  `SpectatorState`, `LegacyReplayFrame`; ppy/osu-server-spectator @
  `69129dd` `SpectatorHub`, `ScoreBuffer`, `ScoreUploader`,
  `FileScoreStorage`):
  `BeginPlaySessionV2`, `SendFrameDataV2`, `EndPlaySessionV2`.
  `StartWatchingUser` returns an explicit not-implemented error;
  `EndWatchingUser` is a no-op. Live spectating remains out of scope.
- Positional MessagePack decoding (`[Key(0)]` array layouts) lives in the
  lazer gateway; `nagoya-signalr`'s bounded codec now preserves the
  MessagePack timestamp extension (`Value::Ext(-1, …)`) because
  MessagePack-CSharp serializes `FrameHeader.ReceivedTime`
  (`DateTimeOffset`) as `[timestamp-ext, offsetMinutes]`.
- Bounds per connection: 4 concurrent play sessions, 1024 frames per
  bundle, 300 000 frames per session, 1024 pauses per header, coordinate
  and time ranges validated; at most 4 sessions buffered in memory.
  Frame state is discarded on disconnect; no unbounded background queue.
- At `EndPlaySessionV2`, the token is resolved through the shared
  `ScoreTokenRepository` to the persisted score (short bounded retry for
  the completion race), ownership/beatmap/pass/ranked status are checked,
  frames and metadata are encoded as legacy `.osr` with the
  `LegacyReplaySoloScoreInfo` extension (version 30000019) and LZMA
  blocks using pinned pure-Rust `lzma-rs = 0.3.0`, then attached through
  the existing `ReplayService` (`ReplayFormat::StableOsr`; blob written
  atomically + checksummed before metadata update). `UserScoreProcessed`
  is emitted after attachment.
- LZMA layout matches `LegacyScoreEncoder`: 5-byte properties + 8-byte
  uncompressed size + raw stream; `lzma-rs` is pinned and its output is
  verified with independent decoders. `lzma-rs`'s encoder is a literal-only
  encoder (valid compatibility, modest compression ratio); this is
  documented as an operational storage-growth consideration.
- Replay storage growth is bounded per blob (32 MiB) and operator-managed
  by directory quota/monitoring; documentation records measured sizes.
- Portable operational checks live in
  `tools/client-lab/scripts/soak_test.py` (stdlib only): concurrent score
  submissions, concurrent duplicate-token races, replay upload/download
  and storage growth, reconnect after dropped WebSocket, optional token
  expiry, RSS/FD/DB connection sampling. `tools/client-lab/scripts/
  load_test.py` remains the REST load generator.

## Consequences

- Actual lazer gameplay uploads can be stored and retrieved via
  `GET /api/v2/scores/{id}/download`; `has_replay` becomes true only
  after durable blob attachment.
- Synthetic integration tests cover the full HTTP + SignalR + storage +
  download path. Actual-client live re-verification on the macOS host was
  not possible in this session (see verification report: host display
  session locked; no lab-patched lazer endpoint on the host) and is
  recorded honestly as NOT TESTED/BLOCKED rather than claimed.
- Stable submissions use the same replay service to attach uploaded
  `.osr` bytes after the score row exists.
