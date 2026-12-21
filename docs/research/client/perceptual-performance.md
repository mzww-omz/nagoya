# Perceptual performance specification (Phase II)

Status: research specification, 2026-12-21. This document separates
**computational performance** (measured where the foundation exposes a
component) from **perceived responsiveness** (what a player feels:
input-to-feedback latency, frame pacing, microstutter, audio sync,
loading pauses). It defines original Nagoya budgets, instrumentation and
verification procedures; it does not claim measurements that were not
taken.

## 0. Evidence labels and measurement status

| Label | Meaning |
|---|---|
| **MEASURED** | Headless benchmark run on the stated host/build; numbers are host-specific. |
| **PROPOSED** | Original Nagoya target/budget, not yet achieved or measured. |
| **NOT MEASURED** | Component or backend does not exist yet or measurement was not possible; procedure is defined. |
| **DOCUMENTED / OBSERVED / REFERENCE** | Legacy-client evidence from `stable-behavioral-study.md` / `ux-behavior.md`. |

### 0.1 Measured headless microbenchmarks

Environment: Apple M5 (arm64, 10 CPUs), macOS 27.2.1, Rust release
profile, 2026-12-21. Command:
`cargo run --release -p nagoya-client --example research_bench`.
These measure only existing deterministic components; they do **not**
measure input-to-photon latency, GPU texture upload, compositor frame
pacing or audio-device latency.

| Component / operation | Iterations | ns/op (run 1) | ns/op (run 2) | Unit | Notes |
|---|---:|---:|---:|---|---|
| InputQueue push/pop full ring (4096) | 1,000,000 | 5.7 | 6.0 | event | bounded queue, no allocation after warm-up |
| InputQueue push + batch drain 64 | 1,000,000 | 7.8 | 8.6 | event | batch path |
| FramePacer deadline 60 Hz | 1,000,000 | 5.8 | 5.4 | call | pure arithmetic, no sleep |
| FramePacer deadline 120 Hz | 1,000,000 | 5.1 | 5.9 | call | pure arithmetic |
| FramePacer deadline 144 Hz | 1,000,000 | 4.1 | 4.5 | call | pure arithmetic |
| FramePacer deadline 240 Hz | 1,000,000 | 4.3 | 4.7 | call | pure arithmetic |
| SampleFrameScheduler schedule + due/64 | 100,000 | 22.5 | 25.1 | command | bounded queue/voices |
| Skin resolver texture lookup (tiny fixture) | 50,000 | 1,330.1 | 1,369.2 | lookup | includes PNG decode + transparency scan |
| Skin resolver 3-frame animation lookup | 50,000 | 4,327.1 | 4,488.5 | lookup | contiguous frame probe |
| Skin resolver 512×512 texture lookup | 200 | 195,902.1 (0.196 ms) | 198,434.6 (0.198 ms) | lookup | decode + alpha scan per lookup |
| Skin resolver 1024×1024 texture lookup | 100 | 733,748.8 (0.734 ms) | not run | lookup | decode + alpha scan per lookup |
| SkinPackage from_entries (4 small files) | 5,000 | 3,641.3 | 3,620.4 | import | content hash + validation |
| ByteBoundedLruCache insert+get | 200,000 | 71.5 | 72.9 | op | linear-scan LRU eviction |

Observations:

- Input, pacing and audio-scheduler arithmetic are orders of magnitude
  below one frame at any refresh rate; they are not the perceptual
  bottleneck.
- The resolver currently **decodes the PNG on every lookup** to classify
  transparency; a 1024×1024 texture costs ~0.73 ms per lookup on this
  host. Uncached lookups inside a frame (especially several textures)
  can consume a material fraction of a 60/120/144 Hz frame budget and
  block the render/event thread. Caching/invalidation is required
  (GAP-R21/R18).
- Package import and LRU operations are cheap for small fixtures; real
  skin corpora and GPU upload costs remain unmeasured.

### 0.2 What is NOT MEASURED

| Metric | Why not measured | Required procedure |
|---|---|---|
| Input-to-photon / input-to-feedback latency | No OS input backend, window, GPU renderer or high-speed capture pipeline in the foundation. | PP-01: high-speed camera (≥240/1000 FPS) or hardware latency analyzer; timestamped input script + visual flash; report min/p50/p95/p99/max. |
| Frame pacing / microstutter | No real renderer/swapchain; only deterministic pacer arithmetic exists. | PP-02: render loop with frame-time histogram (p50/p95/p99/max, missed-vsync count, stutter >2× median) per limiter/refresh rate. |
| Main-thread blocking | No event loop/backend; only component costs measured. | PP-03: instrument per-stage event-loop timings (input drain, update, resolve, encode, draw, upload, present); assert no blocking I/O/decode on main thread. |
| Texture upload stalls | No GPU backend. | PP-04: record upload bytes/duration per frame, uploads per frame cap, async/staged upload timing; detect >1 frame stalls. |
| Audio synchronization / output latency | No audio device backend. | PP-05: loopback/wired capture; compare scheduled sample frame vs captured onset; drift PPM and underrun count; exclude Bluetooth for latency claims. |
| Resource loading delays | No real corpus/GPU; only small synthetic import measured. | PP-06: cold/warm load corpus (realistic skin packages, beatmaps, audio) with time-to-first-frame and time-to-interactive; background loading only. |
| Animation consistency across refresh rates | Skin element frame selection is headless; no rendered output. | PP-07: capture animation markers at 30/60/120/144/240 Hz; compare frame durations/phase against timing classes. |
| Legacy client interaction timings | macOS/Wine host differs from Windows; procedures M7–M14 in `ux-behavior.md` not run for Phase II. | Execute M7/M8/M10 on the lab host; classify host-specific only. |

## 1. Frame budgets by refresh rate

Targets are **[PROPOSED]**; they define how work should be scheduled,
not measured results. A frame's budget is the refresh interval; the
recommended apportionment reserves headroom for the compositor and
variance.

| Refresh | Frame interval | Target total app work [PROPOSED] | Target input/feedback ack | Target gameplay simulation step | Notes |
|---:|---:|---:|---:|---:|---|
| 60 Hz | 16.67 ms | ≤10 ms p99 (≤8 ms typical) | ≤1 frame (≤16.7 ms) | event-timestamped; no frame dependence | baseline; avoid >8 ms main-thread stalls |
| 120 Hz | 8.33 ms | ≤5 ms p99 | ≤1 frame (≤8.3 ms) | event-timestamped | common high-refresh laptop/phone |
| 144 Hz | 6.94 ms | ≤4 ms p99 | ≤1 frame (≤6.9 ms) | event-timestamped | avoid per-frame decode/allocation |
| 240 Hz | 4.17 ms | ≤2.5 ms p99 | ≤1 frame (≤4.2 ms) | event-timestamped | competitive displays; cap uploads/allocations |
| 360+ Hz | ≤2.78 ms | ≤1.5 ms p99 | ≤1 frame | event-timestamped | decouple simulation/input from render rate |

Rules:

1. **Input and simulation are not tied to render rate.** Inputs are
   judged at event timestamps; gameplay simulation is partitioned
   deterministically (`gameplay-engine.md`); rendering samples state.
2. **No blocking work on the event/render thread.** Decode, archive
   extraction, filesystem I/O, network and long audio decode run on
   workers with bounded queues; results are published atomically.
3. **No per-frame allocation churn** in hot paths; reuse buffers.
4. **Texture uploads are budgeted and batched.** Cap upload bytes/time
   per frame; prefer small/atlas/streaming uploads and preload visible
   assets before gameplay; never upload a 1024×1024 decode synchronously
   mid-frame when avoidable.
5. **Audio is scheduled against the audio clock** with bounded
   lookahead; visual corrections avoid audible artifacts; rate changes
   (DT/HT/nightcore) are playback-rate state, not PCM rewrites.
6. **Focus loss pauses, not slows.** No legacy-style 30 FPS inactive
   cap as a gameplay mode (`motion-system.md` R4); freeze motion clock
   and auto-pause gameplay.

## 2. Perceived responsiveness model

```text
physical input → OS event timestamp → queue → interaction/gameplay
  → state change + feedback event → render submission → display scanout
  (+ audio sample scheduling → DAC)
```

Perceived latency is the sum of OS/backend latency, queue/dispatch,
state update, render/encode/upload, compositor/display latency, and
(when relevant) audio output latency. A fast frame rate does not fix
blocking work or a stale input path; a slow frame rate can still feel
responsive if input is timestamped and acknowledged without waiting for
the next simulation tick.

### 2.1 Responsiveness checklist

- [ ] Input acknowledgement emitted in the same event-loop turn as
      receipt (or next frame boundary, whichever first).
- [ ] Gameplay judgement uses source/event timestamps, never frame
      sampling.
- [ ] Frame-time histogram instrumented and exposed (p50/p90/p99/max,
      missed vsync, stutter count) with CSV export.
- [ ] Input telemetry: event rate, queue depth, dropped count, timestamp
      source, receipt-vs-source delta.
- [ ] Texture/resource decode never runs on main thread during gameplay.
- [ ] Cache hit/miss metrics and bounded LRU budgets; generation-keyed
      invalidation.
- [ ] Audio: sample-frame scheduling, lateness counters, underrun
      counters, clock-drift segments.
- [ ] Loading states honest and non-blocking; no fake readiness.
- [ ] Accessibility settings (reduced motion, flash suppression,
      animation speed, per-category toggles) applied without changing
      gameplay timing.

## 3. Verification procedures

| ID | Procedure | Metric / threshold [PROPOSED] |
|---|---|---|
| PP-01 | Input-to-feedback latency: timestamped input script drives a visual state change; capture ≥240 FPS (or hardware analyzer). | p99 ≤1 frame at target refresh; report min/p50/p99/max; no dropped input. |
| PP-02 | Frame pacing: run representative menus/song select/gameplay at 60/120/144/240 Hz; log frame times. | p99 ≤ target total app work; missed-vsync rate <0.5%; no >2× median stutter in steady state. |
| PP-03 | Main-thread blocking audit: instrument event loop; inject cold cache/load. | No decode/I/O/lock wait >1 ms on main thread; worst frame ≤2× median after warmup. |
| PP-04 | Texture upload stress: 1/10/100 new textures in a frame; record upload duration/bytes. | Upload work within per-frame budget; no frame >2× budget; visible asset preloaded before gameplay. |
| PP-05 | Audio sync: scheduled tone vs captured output (wired/loopback, not Bluetooth for latency claims). | Onset error p99 ≤1 frame + measured backend latency; drift within configured threshold; zero silent underruns. |
| PP-06 | Resource loading: cold/warm library and skin switch; time to first frame/interactive. | No UI freeze >100 ms without explicit loading state; background load bounded; memory within budget. |
| PP-07 | Animation consistency: skin timing classes and chrome motion at 30/60/120/144/240 Hz. | Wall-clock frame duration within timing class tolerance; no phase jumps on refresh change; deterministic headless command stream (MT-02). |
| PP-08 | Rapid interaction stress: 1000 events over 5 s, interrupted transitions, repeated selection/search/pause/retry. | No dropped navigation input; ≤1 frame acknowledgement; queue overflow visible; newest intent wins. |

Current status: headless component benchmarks **MEASURED** (§0.1);
PP-01…PP-08 end-to-end **NOT MEASURED** because OS/render/audio backends
are not implemented. Deterministic headless pieces exist for pacer,
input queue, scheduler, skin resolver and motion proposal tests.

## 4. Refresh-rate-specific recommendations

| Display class | Recommendation |
|---|---|
| 60 Hz | Default safe path; cap per-frame work ≤10 ms; prioritize no stutter and complete preload before gameplay; avoid synchronous decode on frame. |
| 120/144 Hz | Target p99 ≤5/4 ms app work; preload/stream textures; batch uploads; keep animation time-based so higher sampling does not change wall-clock durations; input ack ≤1 frame. |
| 240 Hz | Avoid per-frame allocations and synchronous I/O; budget uploads; decouple simulation ticks from render samples; ensure frame limiter does not multiply CPU work unnecessarily. |
| 360+ Hz / VRR | Use time-based motion and event-timestamped input; allow adaptive cap/VRR-aware presentation; expose limiter trade-offs (latency vs thermal) with explicit warnings. |

## 5. Risks and gaps

- No GPU renderer, audio device backend or OS input backend exists yet
  (GAP-I03); all end-to-end perceptual numbers are **NOT MEASURED**.
- Skin resolver decodes PNG per lookup; real skin corpus decode/upload
  costs are unmeasured (GAP-R21).
- LRU eviction is linear scan; large caches may need an intrusive list
  later without changing the byte-budget contract.
- macOS/Wine legacy measurements are host-specific and must not be
  generalized to Windows.
- Targets above are proposed budgets for implementation and testing,
  not achieved performance claims.
