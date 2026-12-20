# nagoya! client research

Research foundation for **nagoya!**, a future independent, open-source
(AGPL-3.0-only) rhythm game client that interoperates with the Nagoya
server ecosystem. This directory contains the engineering blueprint:
architecture, UX principles, input handling, audio/timing, rendering,
ruleset extension, framework evaluation, skin compatibility, deterministic
gameplay, verification, and an implementation roadmap.

> **Status:** research only. No production client implementation exists
> yet. Claims are labeled as observed, derived, established, proposed, or
> unresolved as described below. Current implementation priority is skin
> format compatibility and gameplay precision/verification before extensive
> menu or interface development.

## Documents

| Document | Area | Content |
|---|---|---|
| [architecture.md](architecture.md) | Application architecture | Game loop, scene management, rendering pipeline, input processing, audio sync, resource management, background loading, config persistence, platform abstraction |
| [ux-principles.md](ux-principles.md) | UI/UX research | Interaction patterns for menu navigation, song select, search/sort/filter, difficulty/modifier selection, gameplay HUD, pause/retry, results, settings, replays, beatmap management, keyboard shortcuts, accessibility |
| [input.md](input.md) | Input research | Raw/relative mouse, keyboard latency, tablet input, coordinate transformation, focus handling, high-polling-rate devices, OS differences, timestamp precision |
| [audio-timing.md](audio-timing.md) | Timing and audio | Audio clocks, monotonic clocks, frame-independent timing, latency compensation, buffering, render/input/audio sync, high-refresh rendering, frame pacing, measurement methods |
| [rendering.md](rendering.md) | Rendering | Pipeline architecture, framework comparison, frame pacing, batching, texture management |
| [rulesets.md](rulesets.md) | Ruleset extension + interoperability | Ruleset plugin architecture, beatmap/replay format support, Nagoya protocol integration |
| [framework-evaluation.md](framework-evaluation.md) | Framework evaluation | Rendering, audio, input, UI framework comparison with licensing, maintenance, performance, portability analysis |
| [implementation-roadmap.md](implementation-roadmap.md) | Client architecture proposal | Two presentation styles (old-skool + modern), shared gameplay infrastructure, SDK integration, independent theme/skin packages, skin/gameplay/verification-first phased roadmap |
| [stable-behavioral-study.md](stable-behavioral-study.md) | osu!stable behavioral study | Black-box/public-documentation study of stable input, timing, audio, navigation, state transitions and interop; measurable benchmark tables; original nagoya! engineering requirements (REQ-IN/TI/AU/UX/ST/INT); reproducible lab measurement plan (M1–M6) |
| [skinning.md](skinning.md) | Skin format specification | Legacy package and skin.ini semantics, asset lookup, SD/HD, animation, audio, colors/scaling, fallback, rulesets, import/cache/validation, and original fixture recipes |
| [skin-compatibility.md](skin-compatibility.md) | Skin conformance | Feature/evidence matrix, unresolved stable questions, profiles, independent expected traces, acceptance thresholds, and actual-client comparison method |
| [gameplay-engine.md](gameplay-engine.md) | Gameplay engineering | Timestamp/clock domains, hit detection, judgement profiles, deterministic scheduling, object lifecycle, hitsounds, replay, mods, session consistency, quantitative targets, and G00–G21 tests |
| [gameplay-verification.md](gameplay-verification.md) | Gameplay + skin verification | ADR-0006 evidence model, measurable V-metric thresholds, reproducible synthetic/actual-client procedures, stable boundary bracket, uncertainty controls, and milestone exit criteria |

## Evidence labeling convention

Claims carry explicit evidence labels; newer documents refine
`[OBSERVED]` by source type:

- **[OBSERVED-PUB]** — public documentation (repo, commit, file, symbol,
  or URL). Community-edited documentation is not primary evidence about a
  closed binary.
- **[OBSERVED-REF]** — behavior in the pinned open-source reference,
  cited by repository, commit, file, and symbol; reference-client behavior
  is not automatically stable behavior.
- **[OBSERVED-LAB]** — a recorded actual-client laboratory observation
  with run/report provenance.
- **[DERIVED]** — arithmetic derived from cited values.
- **[ESTABLISHED]** — widely accepted engineering practice.
- **[PROPOSED]** — original Nagoya design or acceptance target; not yet
  implemented or validated.
- **[HYPOTHESIS]**, **[NOT MEASURED]**, **[UNRESOLVED]**,
  **[UNVERIFIED]** — an unverified explanation, missing measurement,
  unresolved compatibility question, or platform claim requiring primary
  documentation/host validation. These never support a compatibility claim
  by themselves.

## Guiding constraints (from AGENTS.md)

- **AGPL-3.0-only** licensing for all Nagoya code.
- **Permitted reverse engineering** — lawful, authorized technical and
  interoperability research, including static/dynamic inspection and external
  behavioral analysis, is allowed under AGENTS.md section 3. Findings must be
  independently documented and must not reproduce proprietary game or UI
  implementations.
- **No proprietary asset reproduction** — no extracted UI layouts,
  animations, skins, or branding from existing clients.
- **No bypassing client integrity checks** or other restrictions.
- **Evidence-driven** — protocol behavior must cite repo/commit/file/symbol.
- **Rust-first** — prefer safe Rust; justify every `unsafe`.
- **Interoperability** — the client must work with the existing Nagoya
  server protocol interfaces (`docs/protocol/`).

## Relationship to the Nagoya server

The Nagoya server (v0.4.2) already implements:

- **Bancho protocol** (osu!stable compat): login, session, presence,
  chat, friends, status updates, leaderboard retrieval
  (`docs/protocol/bancho.md`).
- **Lazer API v2** (osu!lazer compat): OAuth2, REST endpoints, solo score
  submission with server-side accuracy recomputation, SignalR metadata
  hub (`docs/protocol/lazer.md`, `docs/protocol/score-submission.md`).
- **Domain model** (`nagoya-domain`): rulesets, beatmap identity, mods,
  judgements, scoring, ranking — transport-independent.

The future nagoya! client will consume these interfaces. The client
research here designs the **client side** of that relationship: how a
Rust-native application presents gameplay, collects input, synchronizes
audio, and communicates with the server.
