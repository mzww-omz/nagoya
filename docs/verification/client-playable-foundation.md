# Client playable foundation — implementation and runtime evidence

Date: 2026-12-21
Branch: `feat/client-playable-foundation` (based on merged Phase II `origin/main`,
commit `d26f33a`).

Evidence labels follow ADR-0006/ADR-0017: **MEASURED** = command output from
this host; **OBSERVED-RUNTIME** = actual locally executed client/GUI on this
host; **PASS (headless)** = deterministic automated test; **NOT TESTED** =
not executed; **LIMITATION** = explicit remaining gap. Nothing in this
document claims actual-client compatibility against osu!stable or osu!lazer;
those lab procedures remain separate and unchanged.

## 1. Delivered functionality (summary)

### Phase A — skin engine completion

- **Configuration model** (`nagoya-client-skin::config`):
  - documented defaults/types corrected: `HitCircleOverlap` default −2;
    `CustomComboBurstSounds` parsed as a bounded positive-integer list with
    legacy-boolean diagnostics; added `ComboBurstRandom`, `CursorTrailRotate`,
    `SpinnerFadePlayfield`, `SpinnerFrequencyModulate`, `SpinnerNoBlink`;
    added the six `[Colours]` keys with documented defaults;
  - explicit compatibility profiles (`strict`, `legacy-public`,
    `lazer-reference`, `stable-compat`) with selectable divergences
    (boolean parsing, unknown-section handling, inline comments, appended
    combo-colour lists, catch custom colours, version handling, mania array
    read-as-zero); no silent blending;
  - full `[Mania]` key set with typed per-keycount model (61 documented keys:
    arrays, scalars, colours, flip maps, note/body/tail/key image paths,
    stage/lighting/warning/hit paths), keyed/optional per-column fields,
    deterministic raw storage plus explicit coordinate transforms
    (`×(1.6)`, `HitPosition` clamp/flip, `LightFramePerSecond` ≤0→24,
    note-body-style version defaults), and config-path cleaning confining
    paths to the package root.
- **Resource registry** (`registry`, generated `catalog_data.rs` from the
  public catalog): 398 catalog rows — 47 osu!, 32 taiko, 18 catch, 33 mania,
  161 Interface, 107 concrete sounds (+3 templates not instantiated) — with
  origin, blend, timing class, loop flag, formats, version range, suggested
  size, BMS flag and fallback group. Naming defects corrected
  (`pippidon*`, `fruit-catcher-*`, cursor family, no undocumented
  `hyperdash` image); version gates exposed and applied.
- **Resolution** (`resolver`, `cache`):
  - provider chain precedence, SD/HD with per-provider `allows_high_resolution`
    (beatmap skins disable HD), format probing (`png`/`jpg`, sound
    `wav→mp3→ogg`), transparency suppression, invalid handling, animation
    atomicity/gap reporting/HD consistency, per-element timing classes and
    loop metadata, sample lookup parity (taiko prefix, `Gameplay/` basename
    fallback, custom-bank suffix filtering), spinner style selection;
  - **bounded caches**: byte-bounded LRU decode cache (including negative
    results), texture/animation/sample lookup-plan caches keyed by provider
    content hashes, policy, limits, version and element id; hit/miss/eviction
    instrumentation; cache invalidation/config swap clears entries; content
    hashes make old-skin entries unreachable after atomic switches.
- **Assets/package**: interlaced/palette+tRNS/16-bit PNG and JPEG decoding
  with alpha transparency detection; case-insensitive fallback in packages;
  single-root-folder normalization with diagnostics; explicit profile stored
  in `ImportLimits`.
- **Beatmap-local skin provider** (`nagoya-client-beatmap`): `.osu`
  `[Colours]` parsing, `BeatmapSkin` provider with independent
  texture/colour/hitsound switches, version suppressed, mania config
  disabled, non-BMS elements diagnosed/ignored; `extract_osz_bundle` retains
  validated archive entries for local skin resources.
- **Original default skin**: generated in memory with 128×128 geometric hit
  circle/approach circle sprites and 64×64 cursor assets (integer arithmetic,
  white alpha masks for tinting), plus fallback coverage for every registry
  asset and sound.

### Phase B — GPU rendering backend

- Extended `DrawCommand`: solid rects, stroke-font text, alpha/additive blend
  state, nested transforms, axis-aligned clipping; original
  `RecordingRenderer` retained.
- Deterministic CPU tessellator/batcher (`batch.rs`) merging only consecutive
  compatible quads, with clip/transform handling and stats; original Nagoya
  stroke font (`font.rs`, ASCII + common symbols, no external font/assets).
- Real wgpu 30 backend (`gpu.rs`, default feature `gpu`): Metal/Vulkan/DX12/GL
  surface creation, offscreen headless target, alpha/additive pipelines,
  RGBA texture upload, byte-bounded GPU texture LRU with eviction/cache
  instrumentation, scissor clipping, logical viewport/high-DPI scaling,
  explicit errors, readback for smoke tests/captures.
- Telemetry: frame-time ring recorder with percentiles/missed-vsync/stutter
  counters and CSV export; texture upload/cache stats.
- `runner` note: `GpuRenderer` also implements `Renderer` (submit/present with
  the null texture source) while the app uses `render()` with the skin
  texture source.

### Phase C — functional original client

- Interactive winit + wgpu desktop app (`nagoya-client play`) with original
  layouts/typography/palette: main menu, song library/search, skin selector
  with live preview from resolved textures, settings, local import screen,
  gameplay HUD/pause overlay, results screen with replay verification.
- First-run original diagnostic map (`Nagoya Pulse (Original Diagnostic)`,
  20 circles) and synthesized original WAV audio generated in code; no
  bundled third-party assets.
- Local library scan/import: `.osz` archives via bounded extractor +
  `.osu` files + beatmap folders, `.osk` skins + skin folders; CLI `import`
  and UI path entry and OS drag-and-drop; bounded file/size limits; explicit
  diagnostics/errors.
- Skin selection applies packages atomically via rebuilt owned resolver
  chains and persists selection; preview consumes live skin textures; gameplay
  renders hit circles, approach circles and cursor from the active skin
  (default generated or imported/beatmap-local overrides) through the cached
  resolver and GPU texture cache.
- Gameplay uses the deterministic `Session` (identity clock + explicit
  offset), live keyboard/mouse input recording, pause/resume/retry/quit,
  focus-loss auto-pause with frozen motion clock, results summary, saved and
  verified native NGRP replay.
- Settings persisted atomically (`settings.toml` with rotating backup) plus
  shared motion config persistence (`motion.toml`) with unknown-key
  preservation and backup recovery.
- CLI commands: `play` (default), `capture` (headless GPU screenshot through
  the real UI model), `import`, `selftest`, `verify-replay`, `help`.

### Phase D — motion and interaction

- New pure `nagoya-client-motion` crate: time-based curves (`snap-out`,
  `glide-out`, bounded `settle`, `step-retro`, `crossfade`, linear),
  interruptible screen/overlay/popup/combo-burst/cursor/skin-switch machines,
  bounded concurrency (≤8 popups, bounded overlay stack, ≤2 skin layers,
  burst cooldown), focus freeze and resume/complete policy, reduced-motion
  substitutions, flash suppression, category toggles, profile presets,
  deterministic render command stream and MT-01…MT-12 tests.
- `nagoya-client-input::interaction`: deterministic interaction feedback
  router (hover/press/release/activate/cancel/focus/blur/selection,
  modal focus trap/restore and inert background, separate repeat policy,
  deferred action coalescing and boundary execution, explicit loading/error
  states), bounded per-turn drain, input queue timestamp/peak/drain telemetry;
  IT-01…IT-10 plus queue instrumentation tests.

### Phase E — audio and input

- `nagoya-client-audio::engine`: cpal 0.18 output stream with graceful
  device failure, f32/i16/u16 formats and fixed-buffer fallback; deterministic
  bounded mixer (fixed voices/schedule capacity, looped voices, FIFO stealing,
  group gains, linear resampling); explicit sample-frame `AudioClock`;
  configurable latency compensation; telemetry; offline-testable mixer core.
- WAV decoder (8/16/24/32-bit PCM + float32) with explicit bounds; original
  WAV encoder for diagnostic content.
- Client wires preloaded skin hitsound PCM (cached per attempt, not decoded
  per hit), beatmap WAV music with pause stop/resume-from-position, volume and
  offset settings, and visible audio device status (`AUDIO ONLINE` /
  `AUDIO OFFLINE` degraded silent mode).
- Input: existing raw abstractions unchanged; winit app maps receipt
  timestamps, focus events, keyboard/mouse edges to the interaction router and
  gameplay session; key repeat filter is applied before gameplay activation.

## 2. Test results — PASS (headless)

Commands run on 2026-12-21 (Apple M5, macOS 27.2.1, Rust 1.96.0):

| Gate | Result |
|---|---|
| `cargo fmt --all -- --check` | PASS |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | PASS |
| `cargo test --workspace --all-features` | **PASS: 1,003 tests across 98 suites, 0 failed** |
| `cargo build --workspace --release` | PASS |

Relevant new suites/tests include:
- skin: 103 lib tests (unit/config/registry/cache/resolver/default skin),
  45 F00–F11 conformance tests, 11 Phase A fixture/profile/cache/mania tests;
- render: 35 unit tests (commands/batching/font/telemetry/pacer/recorder),
  6 original pipeline tests, 2 GPU smoke tests (Metal offscreen render,
  readback, texture cache hit, malformed upload rejection);
- motion: 5 unit tests + 12 MT test families;
- input: 8 unit tests + 11 interaction/queue tests;
- audio: 29 lib tests (mixer/clock/WAV) + 6 correlation + 7 scheduler;
- client binary: 8 tests (lifecycle selftest, library diagnostic generation
  and import validation, live diagnostic map to results with verified replay,
  plus 5 state-flow tests covering full UI flow, pause/focus/deferred reload,
  settings persistence, skin import/switch stress (20 atomic switches) and
  search/import error states);
- existing workspace server/gateway/social/multiplayer/storage suites pass.

`nagoya-client selftest` observed output: `SELFTEST: ALL 15 CHECKS PASSED`;
`verify-replay` on the emitted recording prints
`VERIFY: PASS (reproduced canonical hash matches the recording)` (counts
`[15, 0, 0, 1]`, score 4500).

## 3. Performance measurements — MEASURED (host-specific)

Command:
`cargo run --release -p nagoya-client --example research_bench`
(Apple M5, macOS 27.2.1; release profile; JSON lines). Numbers are
host-specific and are **not** perceptual/end-to-end latency measurements.

| Operation | Iterations | ns/op | Notes |
|---|---:|---:|---|
| InputQueue push/pop full ring | 1,000,000 | 9.8 | bounded queue |
| InputQueue push + batch drain 64 | 1,000,000 | 9.3 | bounded drain |
| FramePacer 60/120/144/240 Hz deadline | 1,000,000 each | 5.5 / 5.7 / 5.1 / 4.7 | pure arithmetic |
| SampleFrameScheduler schedule + due/64 | 100,000 | 27.9 | bounded scheduler |
| Resolver hitcircle (tiny fixture, cached plan) | 50,000 | 1,312.6 | first lookup decoded, rest plan/cache hits |
| Resolver 3-frame animation (warm plan cache) | 200,000 | 1,205.4 | vs 4,327 ns Phase II cold |
| Resolver 1024×1024 **cold** (decode + RGBA normalize) | 20 | 1,628,493.8 (~1.63 ms) | previous Phase II decode path ~0.73 ms for smaller decode; now full RGBA normalization + cache accounting |
| Resolver 1024×1024 **warm cache** | 1,000,000 | 929.9 (~0.00093 ms) | content-keyed plan cache hit; cache stats: 1,000,000 hits / 1 miss, 1 decode |
| Skin package import (4 files) | 5,000 | 7,782.9 | content hash + validation |
| Resource LRU insert+get | 200,000 | 135.8 | byte-bounded cache |
| GPU headless first frame (1280×800, 40 sprites + text, 1st upload) | 1 | 1.71 ms total | Metal / Apple M5; 80 draw calls, 1 upload |
| GPU headless warm frame (same) | 200 | 472,214.4 (~0.47 ms/frame) | 40 sprites + text, CPU batching + submit (offscreen, no compositor/vsync) |
| GPU texture cache | — | — | 1 upload / 65,536 bytes; 200 cache hits; max upload 0.298 ms |
| Offscreen GPU readback (1280×800 RGBA) | 1 | 94.1 ms total | test/capture utility only, not a frame-path operation |

**Interpretation**: warm content-keyed lookup removes PNG decode/alpha scan
from the render/audio hot path (the central P0 requirement); cold decode
remains bounded and only occurs on first use per content/provider. The GPU
backend adds one-time texture upload (~0.3 ms for the benchmark texture) and
sub-millisecond offscreen draw+submit for the benchmark scene on this host.
End-to-end input-to-photon, hardware audio latency and compositor frame
pacing remain **NOT MEASURED** by these unit benchmarks.

### Actual GUI observation — OBSERVED-RUNTIME

Executed `target/debug/nagoya-client play --data-dir /tmp/nagoya-gui-data`
on the macOS host window server (screenshots stored in git-ignored
`target/captures/`, not committed):

- Window created via winit + Metal wgpu surface; main menu rendered with
  original layout/type.
- Audio device reported **AUDIO ONLINE** (`MacBook Air` output) in the status
  panel; frame telemetry displayed **62.5 FPS, p50 16.37 ms, p99 21.91 ms**
  (compositor/vsync-limited observation, not a benchmark).
- Real keyboard events navigated Main Menu → Song Select → Gameplay
  (`Enter` twice); gameplay screen loaded the original diagnostic map WAV
  (`MUSIC LOADED (WAV)`, `AUDIO ONLINE`), advanced deterministic objects
  (`2 / 20 OBJECTS`), and rendered skin hit circles/approach circles/cursor
  from the generated default skin. A synthetic keyboard Z stream produced
  misses as expected while the cursor remained central (no hit claim made).
- Headless `capture --screen …` rendered all seven screens through the same
  state/UI/GPU pipeline; observed e.g. `gameplay` capture: 11 draw calls,
  3 GPU texture uploads, 3 skin decodes, second frame 3 GPU cache hits
  (decode misses unchanged); `results` capture displays Passed, 20 GREAT,
  grade SS, canonical hash and replay verification state.

## 4. Skin compatibility coverage (honest classification)

**Implemented and headless-tested (PASS):** public catalog breadth and
metadata; config defaults/typing; version gates; full mania key parsing and
transforms; malformed/unknown/duplicate diagnostics; explicit profiles;
SD/HD provider-major precedence; transparency suppression including palette
tRNS; invalid asset fallback; animation atomicity/gaps/separators; timing
classes and loops; sample lookup order/taiko prefix/basename/custom-bank
filtering; sound catalog 107 files; case fallback; root-folder normalization;
beatmap-local `[Colours]`/resources/independent switches; cache behavior and
content-keyed invalidation; skin-switch generation/atomicity; default skin
fallback completeness; original default skin consumed in UI/gameplay.

**Remaining unresolved/not claimed (same as catalog §9 / gap analysis):**
exact stable-vs-lazer behavior for inline comments/boolean integers/version
strings and combo colour ordering (profiles exist; stable ground truth needs
actual-client differential fixtures); `AllowTransparentColours` and
`TriangleColours` semantics; legacy text encodings; custom-bank suffix edge
rules; exact root-folder/importer parity; stable actual-client conformance
for F10–F14 (macOS/Wine observations are host-specific). No
stable-compatibility claim is made from these tests; ADR-0006/0017 evidence
rules remain in force.

## 5. Known limitations

- Gameplay compiles **circles only** (osu!standard mode 0); sliders,
  spinners, taiko/catch/mania gameplay and mods are not implemented in the
  deterministic gameplay engine, so maps containing them are marked
  unplayable in the library rather than silently partially played.
- Audio decodes WAV only; MP3/OGG files are probed by skin lookup but cannot
  be decoded in this build (gameplay continues silently with explicit
  status). Hardware latency is not measured; audio callback has a short
  mutex.
- GPU backend verified on this host's Metal backend only; Windows
  (Vulkan/DX12) and Linux (Vulkan/GL) code paths compile but were not
  runtime-tested here. No input-to-photon or compositor pacing measurements.
- UI uses the original Nagoya stroke font (ASCII/common symbols; other
  glyphs render as fallback box) and has no touch/IME/accessibility screen
  reader support yet; reduced-motion/flash settings and keyboard navigation
  are implemented.
- Theme package (`.nagoya-theme`) system, editor, multiplayer UI, replay
  viewer/seek, and server login remain out of scope / not implemented.
- Input timestamps on this host are receipt-based (winit provides no device
  hardware timestamp); uncertainty is documented rather than claiming raw
  device timing.
- No actual osu!stable/lazer client runs were part of this milestone; all
  compatibility evidence above is headless/fixture-based plus local client
  runtime observation.
