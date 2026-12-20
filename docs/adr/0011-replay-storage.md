# ADR-0011: Replay storage and availability honesty

- Status: accepted (v0.4.1)
- Date: 2026-12-20

## Context

v0.4.0 reported `has_replay: false` everywhere because no replay
infrastructure existed. v0.4.1 requires a transport-independent replay
service: extensible storage, persistent metadata, score ownership
association, checksums, size limits, atomic writes, safe path handling,
authorization, retrieval, cleanup of incomplete/orphaned uploads, and
— critically — never reporting `has_replay: true` unless a valid,
accessible replay actually exists. The lazer upload transport
(SignalR `/signalr/spectator`) is investigated (primary evidence
recorded in docs/protocol/score-submission.md) but not implemented in
v0.4.1.

## Decision

- A `ReplayBlobStore` port (nagoya-core) abstracts byte storage; the
  `ReplayService` (nagoya-core) orchestrates validation, storage and
  metadata. Gateways never touch blob storage directly.
- **Ordering guarantee**: `attach_replay` writes the blob atomically
  and checksums it FIRST, then updates the score's replay metadata
  (reusing the migration-0004 `replay_format`/`replay_key`/
  `replay_md5` columns via new `set_score_replay` /
  `clear_score_replay` port methods). `has_replay` therefore never
  claims a payload that was not durably stored.
- **Serve-time re-verification**: `get_replay` re-checks blob
  existence and MD5 at download time; a missing or corrupt blob clears
  the score's replay metadata (re-synchronization) and answers 404 —
  `has_replay` never stays true for an inaccessible replay.
- Filesystem backend (`FileReplayBlobStore`, `NAGOYA_REPLAY_DIR`):
  temp-file + fsync + rename atomic writes, storage keys strictly
  validated (`{score_id}.{osr|json}` — no client-controlled path
  components), MD5 integrity on write and read, stale temp-file sweep
  on open, 32 MiB per-blob bound (`MAX_REPLAY_BYTES`).
- Retrieval contract: `GET /api/v2/scores/{id}/download`
  (ppy/osu `DownloadReplayRequest`, osu-web
  `ScoresController@download`): authenticated users may download
  replays that exist; 404 otherwise; view-count bookkeeping is not
  replicated.
- Total replay storage quota remains an operator responsibility
  (documented in docs/self-hosting.md); per-blob bounds and cleanup
  primitives are provided.

## Consequences

- Replay infrastructure is consumable by future transports (spectator
  hub, stable submission path, admin tools) without gateway-specific
  storage code.
- With no upload transport implemented, `has_replay` remains honestly
  false everywhere in v0.4.1; the download endpoint answers an honest
  404 (verified live) and its 200 path is integration-tested.
- The spectator-hub upload transport (MessagePack positional decoding
  of `SpectatorState`/`FrameDataBundle` plus .osr/LZMA encoding) is
  recorded as remaining work with full pinned-source evidence.
