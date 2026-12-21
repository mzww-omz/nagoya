# nagoya! client research

Research foundation for **nagoya!**, a future independent, open-source
(AGPL-3.0-only) rhythm game client that interoperates with the Nagoya
server ecosystem. This directory contains the engineering blueprint:
architecture, UX principles, input handling, audio/timing, rendering,
ruleset extension, framework evaluation, skin compatibility, deterministic
gameplay, verification, and an implementation roadmap.

> **Status:** research only, alongside the client foundation crates
> (`feat/client-foundation`: `nagoya-client-skin`, `nagoya-client-render`,
> `nagoya-client-gameplay`, … — see ADR-0015). Claims are labeled as
> observed, derived, established, proposed, or unresolved as described
> below. Current implementation priority is skin format compatibility
> and gameplay precision/verification before extensive menu or interface
> development. The 2026-12-20 stable skinning research cycle
> (branch `research/stable-skinning`) extended the skin documents listed
> below; stable actual-client skin observation remains BLOCKED on the
> development host (ADR-0012) with reproducible macOS lab procedures
> defined in `skin-behavioral-tests.md` §4. The separate macOS
> [client skin conformance report](../../verification/client-skin-conformance.md)
> records partial actual Stable/Lazer observations; same-fixture Nagoya
> S2/S3 conformance remains pending.
>
> **Phase II (2026-12-21, branch `research/stable-skinning-phase2`):**
> REA binary evidence is indexed in `binary-evidence-index.md`; the
> normative compatibility contract is `skinning.md` §16; Phase II
> runtime probes (macOS/Wine host-specific) are in
> `client-skin-conformance.md` §7; new original specs are
> `interaction-feedback.md` and `perceptual-performance.md`; culture
> preservation/independence is governed by
> [ADR-0017](../../adr/0017-culture-preservation-and-independent-design.md).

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
| [skinning.md](skinning.md) | Skin format specification | Legacy package and skin.ini semantics, asset lookup, SD/HD, animation, audio, colors/scaling, fallback, rulesets, import/cache/validation, original fixture recipes, and §15 reference-confirmed semantics (2026-12-20 cycle) |
| [skin-compatibility.md](skin-compatibility.md) | Skin conformance | Feature/evidence matrix (SK-F01…SK-F94), unresolved stable questions, profiles, independent expected traces, acceptance thresholds, and actual-client comparison method |
| [skin-resource-catalog.md](skin-resource-catalog.md) | Skin resource catalog (2026-12-20) | Authoritative element catalog: all four rulesets (47/32/18/33 elements), Interface (161), Sounds (107), 104 skin.ini keys with wiki/reference/nagoya default comparison, fallback contracts (F-1…F-32), UNKNOWN/CONFLICTING register |
| [skin-behavioral-tests.md](skin-behavioral-tests.md) | Skin test procedures (2026-12-20) | Reproducible headless conformance procedures (BT-C00…C17) and differential actual-client procedures (BT-D01…D15) with the `tools/client-lab/scripts/skin-lab.py` synthetic fixture toolkit |
| [skin-implementation-gap-analysis.md](skin-implementation-gap-analysis.md) | Skin implementation audit (2026-12-20; Phase II update 2026-12-21) | Discrepancies between the current `nagoya-client-skin`/`render`/`beatmap`/`audio` code and research findings (GAP-P01…P20, GAP-R01…R22, GAP-V01…V04, GAP-A01…A02, GAP-S01, GAP-I01…I03) with evidence, proposed changes, regression tests, priorities |
| [skin-screen-coverage.md](skin-screen-coverage.md) | Full-client screen coverage (2026-12-20) | Per-screen legacy customization surface: startup, main menu, song select, gameplay ×4, pause/fail, ranking/results, replay, multiplayer, settings/skin selection, global overlays — every element filename with evidence class and verification procedure |
| [skin-screen-compatibility-matrix.md](skin-screen-compatibility-matrix.md) | Screen support matrix (2026-12-20) | 53-row supported/partial/unsupported/unverified matrix vs the current implementation, with stable verification status and an 11-step macOS lab roadmap |
| [ux-behavior.md](ux-behavior.md) | UX behavior research (2026-12-20) | Observable interaction characteristics: screen lifecycle, input responsiveness, transitions, scrolling, hover feedback, keyboard navigation, loading/error states, audio feedback, replay controls, skin switching; measurement procedures M7–M14 |
| [stable-assembly-inspection.md](stable-assembly-inspection.md) | Stable binary inspection (2026-12-20) | Static metadata inspection of the actual osu!stable assemblies: architecture, protection mechanisms observed (and the resulting no-deobfuscation blocker), INSPECTED-STABLE functional findings (skin class hierarchy, config field names, enum numeric values convergent with the lazer reference), and the reproducible procedure |
| [binary-evidence-index.md](binary-evidence-index.md) | Binary evidence index (Phase II, 2026-12-21) | REA evidence IDs, artifact hashes/MVIDs, tool/provider versions, coverage/limitations, BINARY-INSPECTED skin/enum/native-boundary findings, source-of-truth policy and reproduction procedure |
| [interaction-feedback.md](interaction-feedback.md) | Input and interaction feedback (Phase II, 2026-12-21) | Original Nagoya specification for input pipeline, feedback taxonomy/timing, navigation/search/scroll/modal/loading/error contracts, keyboard/pointer matrix, IT-01…IT-10 tests |
| [perceptual-performance.md](perceptual-performance.md) | Perceptual performance (Phase II, 2026-12-21) | Measured headless microbenchmarks vs NOT MEASURED end-to-end metrics, 60/120/144/240 Hz budgets, instrumentation and PP-01…PP-08 procedures |
| [motion-system.md](motion-system.md) | Motion system proposal (2026-12-20; Phase II §11) | Original configurable motion system [PROPOSED]: independently designed curves, durations, state machines, frame-rate independence, accessibility settings, old-skool/modern profiles sharing one motion core and the shared skin loader/resolver/gameplay/audio stack; Phase II adds interruption/cancellation/retargeting/concurrency/inconsistent-timing contracts and MT-11/MT-12 |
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
