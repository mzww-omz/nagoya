# ADR-0015: nagoya! client workspace and crate boundaries (foundation milestone)

- Status: accepted, implementation in progress on `feat/client-foundation`
- Date: 2026-12-21

## Context

The client research program (`docs/research/client/`, merged in v0.4.3)
defines the nagoya! client blueprint: an independent, open-source
(AGPL-3.0-only) rhythm game client interoperating with the Nagoya server
ecosystem and the public osu! beatmap/skin/replay formats. The
implementation roadmap (`implementation-roadmap.md` §4, §7) proposes a
crate architecture mirroring the server's modular-monolith rules
(ADR-0001), with skin compatibility, deterministic gameplay, and
verification ahead of extensive UI work.

The foundation milestone must establish the workspace and the
independently testable engine components without creating empty
placeholder crates, and without reproducing any proprietary client's
implementation or assets (AGENTS.md §3, §12).

## Decision

Add client crates to the existing Cargo workspace under `crates/`,
following ADR-0001 dependency rules adapted to the client:

```text
nagoya-client (binary)          wiring, CLI, application lifecycle
nagoya-client-render            renderer abstraction + headless recorder
nagoya-client-replay            native event replay codec
nagoya-client-gameplay          deterministic simulation (no UI/render/audio)
nagoya-client-skin             legacy skin package/config/resolver
nagoya-client-beatmap           .osu/.osz parsing
nagoya-client-audio             clock correlation + hitsound scheduling
nagoya-client-input             timestamped input events + bounded queue
nagoya-client-resources         content hash, bounded LRU, bounded ZIP
nagoya-client-platform          monotonic clocks + clock maps (std only)
```

Binding rules:

- `nagoya-client-platform` depends only on `std`.
- `nagoya-client-gameplay` depends only on platform/input/beatmap/
  `nagoya-domain` — never on render, audio, skin, UI, or network types
  (gameplay-engine.md §2).
- `nagoya-client-skin` resolves immutable content-hashed packages
  through an explicit provider chain; it never mutates judgement state.
- Replay codecs consume canonical gameplay events; gameplay does not
  depend on the replay crate.
- Render/audio consume gameplay and skin outputs; those outputs do not
  depend on render/audio implementations.
- The binary owns all wiring (same pattern as `nagoya-server`).
- All gameplay-relevant time is integer nanoseconds; rates are integer
  parts-per-million; positions are fixed-point 1/256 px; volumes are
  per-mille. No floats inside hashed or determinism-compared state
  (gameplay-engine.md §8.2, §8.4).
- All canonical hashes use SHA-256 over a deterministic little-endian
  length-prefixed encoding (`nagoya-client-resources::hash`).
- Archive import enforces path/collision/ratio/byte limits during
  parsing (skinning.md §10.1, REQ-SK-08); the ZIP container parser
  lives in `nagoya-client-resources` so both skin and beatmap import
  share one audited implementation.

Evidence honesty: everything implemented in this milestone is
**[PROPOSED]** native Nagoya behavior or publicly documented format
parsing. No stable-compatibility claim is made; unresolved compatibility
questions remain tracked in `skin-compatibility.md` §3 and
`gameplay-engine.md` §15.

## Consequences

- The client engine (clocks, input, simulation, skin resolution,
  replay) is testable headless on any host, including the development
  VPS without a GPU or audio device; the first milestone's verification
  is deterministic unit/integration testing, not interactive
  measurement.
- Explicitly deferred (documented gaps, not silent omissions): OS input
  backends, real audio device output, wgpu renderer backend, windowing,
  slider/spinner compilation, mod compilation pipeline, legacy `.osr`
  codec, menus/UI styles (roadmap phases 1–2 and 8–9 remain future
  work).
- Crates are added incrementally as they acquire real responsibilities;
  no empty placeholder crates are created.
