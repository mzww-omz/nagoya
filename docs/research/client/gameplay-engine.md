# Gameplay engine engineering specification

Research and design document for the future **nagoya!** client. Its purpose is
to define a precise, responsive, deterministic gameplay engine shared by the
original old-skool and modern presentation styles.

> **Status:** specification only. No nagoya! gameplay engine exists yet, and
> no performance or actual-client measurements were performed for this
> document. Numeric targets in section 12 are **[PROPOSED]**, not results.

## 0. Evidence and scope

Labels used below:

- **[OBSERVED-PUB]** — public documentation at ppy/osu-wiki commit
  `f7a76278011d3de649cf1ccf6b2b0b02a0512669`. Community-edited documentation
  is evidence about the documented format/behavior, not proof about every
  closed stable binary.
- **[OBSERVED-REF]** — behavior in pinned ppy/osu commit
  `88a1332373e7a2896d0495dd98c402cdc48ddbe5` (MIT), cited by file and symbol.
  This establishes lazer/reference behavior only; it is not automatically
  stable behavior.
- **[DERIVED]** — arithmetic or logical consequences of cited evidence.
- **[ESTABLISHED]** — established game-engine engineering practice.
- **[PROPOSED]** — original Nagoya design or acceptance target.
- **[UNRESOLVED]** — a compatibility question that requires further evidence.

The engine must provide original gameplay presentation and must not reproduce
proprietary code, screen layouts, visual assets, or animations. Public file
formats and behavioral interoperability are in scope; bypassing integrity
checks and extracting proprietary implementations for reproduction are not.

### Primary source register

| Source | Files / symbols used here |
|---|---|
| ppy/osu-wiki @ `f7a76278011d3de649cf1ccf6b2b0b02a0512669` | `wiki/Gameplay/Judgement/osu!/en.md`; `wiki/Beatmap/Overall_difficulty/en.md`; `wiki/Gameplay/Judgement/Notelock/en.md`; `wiki/Client/File_formats/osr_(file_format)/en.md` |
| ppy/osu @ `88a1332373e7a2896d0495dd98c402cdc48ddbe5` | `OsuHitWindows.cs`; `HitWindows.cs`; `DrawableHitObject.cs`; `DrawableHitCircle.cs`; `DrawableSlider.cs`; `SliderInputManager.cs`; `SliderEventGenerator.cs`; `DrawableSpinner.cs`; `SpinnerRotationTracker.cs`; `FramedBeatmapClock.cs`; `FrameStabilityContainer.cs`; `FramedReplayInputHandler.cs`; `ReplayRecorder.cs`; `LegacyScoreDecoder.cs`; `LegacyScoreEncoder.cs`; `LegacyReplaySoloScoreInfo.cs`; `WorkingBeatmap.cs`; mod and scoring classes cited below |
| Same pinned ppy/osu commit, session/input policies | `HitObjectContainer.cs::Compare`; `StartTimeOrderedHitPolicy.cs`; `LegacyHitPolicy.cs`; `OsuPlayfield.cs::OsuHitObjectLifetimeEntry`; `RulesetInputManager.cs::HandleRepeats`; `OffsetCorrectionClock.cs`; `MasterGameplayClockContainer.cs::checkPlaybackValidity`; `Player.cs`; `SubmittingPlayer.cs` |

---

## 1. Engineering goals and non-goals

### Goals

1. **Timestamp-accurate judgement** — judge the input event's time, not the
   render frame on which it happened to be observed.
2. **Frame-rate independence** — identical input and beatmap produce
   identical judgements, score, health, and results at every render rate.
3. **Deterministic replay** — canonical event ordering and explicit mod,
   offset, ruleset, and engine versions reproduce a session.
4. **Low and measurable latency** — separate input, simulation, rendering,
   and audio queues so each can be measured independently.
5. **Robust object lifecycle** — no duplicate judgements, stuck looping
   samples, or stale state after pause, resume, retry, seek, or focus loss.
6. **Interoperability without copying** — import documented beatmap, skin,
   and replay formats behind explicit compatibility profiles.

### Non-goals for the first engine milestone

- Reproduce any existing client's menus, HUD layout, animations, or assets.
- Claim stable compatibility while boundary behavior remains unresolved.
- Use rendering frame count as a gameplay clock.
- Let audio playback, random hitsound variation, or network activity alter
  judgement state.
- Submit a score whose local simulation overflowed, dropped a button event,
  or could not be reproduced.

---

## 2. Runtime architecture

**[PROPOSED]** Gameplay is a deterministic simulation with render and audio
projections. Neither projection feeds visual frame state back into judgement.

```text
 OS input reports                 audio device / stream
       │                                  │
       ▼                                  ▼
 timestamped input queue          audio clock + output latency
       │                                  │
       └──────────► clock correlation ◄───┘
                            │
                            ▼
 compiled beatmap ─► deterministic gameplay session ◄── replay input
                            │  │  │  │
                            │  │  │  └── score / health / outcome
                            │  │  └───── judgement + canonical event log
                            │  └──────── native replay recorder
                            │
                            ├──► render snapshot (interpolation only)
                            └──► hitsound scheduler ─► audio mixer

 pause / retry / seek / focus ─► explicit session control events
 network / score submission ───► after immutable session summary
```

### Crate responsibilities

| Crate | Responsibility | Must not contain |
|---|---|---|
| `nagoya-client-gameplay` | Clocks, event queue, session state, scheduler, scoring, replay model | Window, GPU, UI, OS input, network types |
| `nagoya-ruleset-*` | Object compilation, hit geometry, judgements, ruleset mods | Presentation-style conditionals |
| `nagoya-client-input` | OS reports, source/receipt timestamps, coordinate conversion | Judgement-window policy |
| `nagoya-client-audio` | Stream clock, output latency, sample scheduling | Score or combo mutation |
| `nagoya-client-render` | Interpolated snapshots, skin drawing, frame pacing | Authoritative hit state |
| `nagoya-client-replay` | Native and legacy replay codecs | Ruleset-specific judgement rules |
| `nagoya-client-server` | Score submission and beatmap metadata | Local simulation state |

**[ESTABLISHED]** This dependency direction keeps domain logic independent of
transport, storage, and presentation, matching Nagoya's server architecture
rules. Gameplay code should be safe Rust; any unavoidable platform `unsafe`
belongs behind the platform/audio/input abstraction and requires a documented
reason.

---

## 3. Clock domains and timestamp conversion

### 3.1 Explicit domains

| Domain | Unit | Meaning |
|---|---|---|
| `M` | integer nanoseconds | Monotonic real time from QPC, `CLOCK_MONOTONIC`, or `mach_absolute_time` |
| `A` | integer sample frames | Audio stream position, tied to the device/sample clock |
| `B` | signed fixed-point or `f64` milliseconds | Beatmap timeline on which object start/end times are stored |
| `R` | milliseconds | Render/presentation time; never authoritative for judgement |

At constant playback rate `r`, with audio/monotonic drift scale `s` near 1,
a correlation segment can be represented as:

```text
B(m) = B0 + r × s × (m - m0) / 1_000_000 - O_B
```

where `m` is monotonic nanoseconds, `B0` is the beatmap position correlated
with `m0`, and `O_B` is the composed judgement offset already expressed in
beatmap milliseconds. Each component declares whether it is a real-time or
beatmap-domain offset; real-time components are multiplied by `r` before
composition. The formula is a **Nagoya design contract**, not a claim about
stable's implementation.

For an object at beatmap time `T`:

```text
e_beatmap = B(input_monotonic_time) - T
e_real_ms ≈ e_beatmap / (r × s)
```

A nominal half-window `W` expressed in beatmap milliseconds therefore occupies
approximately `W / r` real milliseconds. This makes DT/HT scaling testable
without confusing source-audio position, beatmap position, and wall time.

### 3.2 Correlation rules

**[PROPOSED]**

1. Capture input at the earliest available OS/device timestamp and record its
   clock source, local receipt time, and estimated uncertainty.
2. Correlate monotonic time to the audio position **being heard**, including
   measured/estimated output latency, not merely the position submitted to the
   audio API.
3. Use piecewise correlation segments. Start a new segment after seek, pause,
   rate change, device change, or a detected discontinuity; never smooth across
   those boundaries.
4. Compose platform, online, global-user, and per-beatmap offsets explicitly,
   with their domains and rate policy recorded. A positive Nagoya offset
   shall be subtracted from the input's mapped beatmap time, shifting
   judgement earlier, consistent with `audio-timing.md`.
5. Log correlation segment ID, rate, drift estimate, offset components, and
   uncertainty with every judgement in debug/telemetry builds.
6. During pause, `M` continues but `B` remains fixed. Gameplay input is not
   judged while paused; only session-control input is accepted.

**[OBSERVED-REF]** lazer's `FramedBeatmapClock` layers platform, online,
global-user, and per-beatmap offsets; uses an `InterpolatingFramedClock` with
`DriftRecoveryHalfLife = 80`; and adjusts seeks by total applied offset.
`OffsetCorrectionClock.updateOffset` multiplies platform/online/global
offsets by rate to preserve their real-time duration. Its Windows constants
`15 ms` and experimental `-25 ms` are lazer-specific and must not be copied
as stable measurements.

**[OBSERVED-REF]** lazer's `FrameStabilityContainer` targets frame-stable
updates, uses 60 FPS-sized catch-up steps, and limits catch-up work to 10 CPU
ms. This is useful reference evidence for separating clock stability from
rendering, but Nagoya must not discard or postpone judgement events merely to
meet a render budget.

### 3.3 Judgement-window profiles

**[OBSERVED-PUB]** The public osu! judgement page gives nominal osu!
half-windows `80 − 6×OD`, `140 − 8×OD`, and `200 − 10×OD` for GREAT/OK/MEH,
with MISS at `400 ms`, and describes hits using absolute hit error.

**[OBSERVED-REF]** lazer `OsuHitWindows.SetDifficulty` uses ranges
`(80,50,20)`, `(140,100,60)`, `(200,150,100)`, computes `Floor(x) − 0.5`, and
fixes `MISS_WINDOW = 400`. Base `HitWindows.ResultFor` takes the absolute
offset and uses `<=`; `CanBeHit` controls when an unhit object becomes a miss.
For an ordinary pinned osu! circle, auto-miss occurs **after the MEH
successful window**, not after 400 ms. The 400 ms value has lifetime,
positive-result clamping, and Classic note-lock roles; these must be separate
constants in the engine.

| OD | Nominal 300 ± | Nominal 100 ± | Nominal 50 ± | Lazer-reference 300/100/50 ± |
|---:|---:|---:|---:|---:|
| 0 | 80 ms | 140 ms | 200 ms | 79.5 / 139.5 / 199.5 ms |
| 5 | 50 ms | 100 ms | 150 ms | 49.5 / 99.5 / 149.5 ms |
| 8 | 32 ms | 76 ms | 120 ms | 31.5 / 75.5 / 119.5 ms |
| 10 | 20 ms | 60 ms | 100 ms | 19.5 / 59.5 / 99.5 ms |

**[UNRESOLVED]** At the same wiki commit, `Beatmap/Overall_difficulty` says
stable windows may be up to **0.5 ms shorter per side**, while
`Gameplay/Judgement/osu!` describes rounded hit error plus truncated maxima
and says up to **1.5 ms shorter per side**. No stable-compatibility rounding
rule is approved until the boundary procedure in `gameplay-verification.md`
resolves this conflict.

**[PROPOSED]** Support these explicit profiles:

| Profile | Window semantics | Intended use |
|---|---|---|
| `native` | Unquantized nominal `f64`/fixed-point windows; symmetric absolute error with `abs(e) <= W` accepted and later expiry only when `e > W` | Original Nagoya play and server-native scores |
| `stable-compat` | Exactly the measured stable boundary and quantization rule, gated by ruleset/version | Interoperability only after actual-client evidence |
| `lazer-reference` | Optional test profile reproducing pinned `Floor(x) − 0.5` and `<=` semantics | Cross-client comparison, not a stable claim |

The selected profile is part of the replay/score identity. Native and compat
scores must not be silently mixed on one leaderboard.

---

## 4. Input event processing

### 4.1 Event representation

**[OBSERVED-REF]** The pinned lazer gameplay path does **not** judge from
hardware/event timestamps. `DrawableHitObject.UpdateResult` supplies
`Time.Current - HitObject.GetEndTime()`, and `ApplyResult` stores
`Result.RawTime = Time.Current`. Consequently, equivalent reports partitioned
differently across updates can produce different offsets/results; the size and
frequency of that sensitivity are **[NOT MEASURED]**. Nagoya's native
event-timestamp model below is an intentional design difference, not a
description of lazer. A reference-compatibility profile must reproduce any
required frame sampling separately.

**[PROPOSED]** Every gameplay input report becomes an immutable event:

```rust
struct InputEvent {
    source_sequence: u64,       // per-device ordering
    session_generation: u64,    // rejects stale events after retry
    kind: InputKind,            // cursor, press, release, focus, tablet
    timestamp_ns: i64,          // source timestamp, or receipt if unavailable
    receipt_ns: i64,            // local monotonic event-loop receipt time
    timestamp_source: ClockSource,
    timestamp_uncertainty_ns: u64,
    position: RawPosition,      // relative delta or absolute report
    buttons: ButtonState,
}
```

- Button transitions are never judged from a once-per-frame pressed-key
  snapshot.
- Cursor reports may be coalesced only in non-judgement contexts or when a
  ruleset proves the coalescing equivalent. During ranked gameplay, overflow
  of any input event invalidates the session rather than silently dropping or
  reordering input; this refines REQ-IN-06's generic drop-oldest policy.
- Events carry a session generation so a late report from a previous attempt
  cannot affect a retry.
- Keyboard auto-repeat is filtered from gameplay. **[OBSERVED-REF]** pinned
  `RulesetInputManager.RulesetKeyBindingContainer.HandleRepeats` returns
  `false`; pressed/released edges remain distinct.
- Focus loss pauses gameplay and clears pressed state. Regaining focus never
  synthesizes a hit from a key held while unfocused.

**[OBSERVED-REF]** lazer's osu! `DrawableHitCircle.HitReceptor.OnPressed`
checks whether the receptor can still be hit and whether the press position is
hovered; it records the closest press position for hit-position reporting.
`DrawableHitObject.UpdateResult` suppresses judgement while rewinding and
enforces one result per judgable object. These are reference behaviors, not a
license to copy implementation structure.

### 4.2 Coordinate transformation

**[PROPOSED]**

1. Convert each report into the ruleset's logical coordinate space using the
   playfield transform evaluated at the event's simulation time.
2. Keep raw relative motion, absolute tablet position, and transformed logical
   position as separate values for diagnostics.
3. Use a fixed logical playfield for interoperability (osu! replay coordinates
   are publicly documented as 512×384), while allowing original rendering and
   screen layout around it.
4. Test circle hit geometry in logical space with a documented radius and
   boundary rule; do not use a rendered sprite's current animation frame as
   the hit area.
5. Record transform/version identity in native replays so a later renderer
   change cannot alter playback.

### 4.3 Event-loop ordering

**[PROPOSED]** For each next input timestamp `t`:

```text
1. Advance simulation from current B to t, emitting all due scheduled events.
2. Apply cursor/button state changes in source-sequence order.
3. Perform hit testing and continuous-object updates attributable to t.
4. Emit judgements and hitsound commands in canonical order.
5. Publish a render snapshot; rendering may interpolate but never re-judge.
```

Equal-timestamp ordering is specified in section 6. A long render frame may
cause several simulation steps in one host iteration; it must not change their
logical timestamps or ordering.

---

## 5. Hit detection and judgement

### 5.1 Hit circles

**[OBSERVED-PUB]** The wiki states that a circle hit before its MISS window
has no judgement effect other than possible notelock, and an untouched circle
misses after its successful window expires. `Notelock` describes a later
object being locked behind an earlier overlapping object.

**[OBSERVED-REF]** Pinned lazer input order is not a simple stable-ID sort.
`HitObjectContainer.Compare` gives earlier objects input priority and uses
reverse child ID for equal start times. Default osu! `StartTimeOrderedHitPolicy` blocks a
future hit before an unjudged earlier circle's start time and force-misses
earlier unjudged circles after an out-of-order hit. Classic optionally uses
`LegacyHitPolicy`, whose final timing test is strict
`abs(start-time - time) < hittableRange` (normally 400 ms). These policies
are reference-specific and require separate native/classic test profiles.

**[PROPOSED]**

- On press, enumerate eligible, unjudged candidates using logical cursor
  position at the press timestamp.
- Apply notelock and candidate ordering before awarding a result. The canonical
  order is `(object start time, stable object ID)`; compatibility profiles may
  replace it only with cited evidence.
- Award at most one result. Early presses outside every successful window do
  not create a miss; expiry creates the miss at the defined boundary.
- Store signed hit error, cursor position, button/action, profile, rate, and
  correlation segment in the judgement record.
- A press that only breaks combo or shakes an object is a distinct ruleset
  event, not a successful judgement.

Overlapping-object selection and exact notelock behavior remain
cross-client test cases; the proposed ordering must not be represented as an
observed stable rule.

### 5.2 Sliders

**[OBSERVED-REF]** lazer evidence:

- `SliderEventGenerator.Generate` emits Head, Tick, Repeat, LegacyLastTick,
  and Tail descriptors; excludes ticks near the end using `velocity * 10`;
  and defines `TAIL_LENIENCY = -36` for the legacy last tick.
- `SliderInputManager.TryJudgeNestedObject` rejects early ticks/repeats,
  permits tail judgement from the leniency boundary, and prevents the tail
  from overtaking an unjudged previous tick/repeat.
- Tracking requires a valid follow-area position and valid pressed action.
  After a head hit, the initial action can be required until the other action
  has been released; tracking history supports rewind.
- `PostProcessHeadJudgement` handles nested objects passed during a late head
  hit, including forced hit/miss behavior when the cursor left the expanded
  follow area.
- `DrawableSlider.CheckForResult` has distinct classic and non-classic slider
  scoring paths. Classic scoring derives GREAT/OK/MEH/MISS from the fraction
  of nested objects hit.

**[OBSERVED-PUB]** The stable-oriented wiki describes slider completion as
100% GREAT, 50% OK, at least one part MEH, and zero MISS; it also documents
combo-break behavior that differs from an ordinary circle miss and ScoreV2
head-accuracy interaction. Exact stable/lazer profile differences must be
selected explicitly rather than blended.

**[PROPOSED]** Nagoya slider requirements:

1. Compile head, ticks, repeats, tail, and parent result into an immutable
   dependency graph before play.
2. Evaluate follow position at each nested event's logical timestamp using the
   latest cursor sample at or before that timestamp; document any interpolation
   profile separately.
3. Preserve head → nested events → tail → parent-result dependencies.
4. Never allow tail leniency to reorder combo or score awards.
5. Represent tracking transitions as timestamped state history, enabling exact
   seek/replay reconstruction.
6. Test late-head catch-up, self-overlap, reverse spans, zero ticks, very short
   sliders, key handoff, and cursor exit/re-entry independently.

The `-36 ms` value is lazer-reference evidence. It shall not be labeled a
stable constant without a stable-source or actual-client citation.

### 5.3 Spinners

**[OBSERVED-PUB]** The wiki says stable spinner rotation speed is calculated
from cursor velocity and does not necessarily correspond to literal cursor
revolutions; it also documents a historical algorithm change in May 2019 and
version-dependent replay behavior.

**[OBSERVED-REF]** lazer `SpinnerRotationTracker` computes angle deltas from
cursor positions, normalizes deltas to −180…180, scales accepted rotation by
absolute gameplay rate, and reports timestamped rotation history.
`DrawableSpinner.CheckForResult` awards GREAT at required progress, OK above
90%, MEH above 75%, otherwise the minimum result at end time.

**[PROPOSED]** Native Nagoya playback integrates timestamped cursor-angle
changes only while the spinner is active and a valid action is held. Angle
wrap, exact ±180°, rate scaling, and events at start/end boundaries are fixed
by golden tests. A stable-compat spinner algorithm remains **UNRESOLVED** and
must not be inferred from the lazer reference or the wiki's high-level
description.

### 5.4 Judgement record

**[PROPOSED]** Every result contains:

```text
object ID + nested-event ID, result type, signed error, absolute logical time,
real-time-equivalent error, gameplay rate, input source sequence, cursor
position, pressed action, ruleset/profile/mod hash, clock segment, and a
monotonically increasing canonical result sequence.
```

A judgable node accepts its first valid result exactly once. Duplicate input
or duplicate scheduled delivery is idempotent by event ID. Late arrival after
retirement is logged and rejected, never applied as a second result.

---

## 6. Frame-independent simulation and object lifecycle

### 6.1 Immutable compilation

**[PROPOSED]** Before input starts, compile:

```text
source beatmap + ruleset + ordered mods + judgement profile
    → immutable PlayableBeatmap
    → object dependency graph + scheduled-event queue
    → expected judgement count + scoring/health processors
    → playable-beatmap hash
```

No background loading, skin switch, preferences change, or network response
may mutate this compiled beatmap during a ranked attempt. A mid-session change
requires a new session generation.

### 6.2 Canonical event ordering

**[PROPOSED]** Use a stable priority queue keyed by logical time and a
canonical tie-breaker. Dependencies take precedence over arbitrary array
order:

```text
slider head ≺ its ticks/repeats ≺ tail ≺ parent slider result
spinner active interval ≺ spinner ticks ≺ parent spinner result
independent events: (time, stable object ID, nested index, kind, source sequence)
input at equal time: device ID, source sequence, press before release only when
                     the original device report explicitly encodes that order
```

The ruleset may declare additional dependency edges, but may not rely on hash
map iteration, pointer addresses, thread completion order, or render order.
The final canonical event log is hashable and included in the session summary.

**[OBSERVED-REF]** lazer `JudgementProcessor.EnumerateHitObjects` enumerates
nested objects before parents when computing maximum possible scoring, and
`DrawableHitObject.ApplyResult` rejects applying a second result. These support
the general principles of explicit ordering and single-result enforcement;
they do not define every Nagoya runtime tie-breaker.

### 6.3 Lifecycle state machine

```text
Pending ──► Armed ──► Hit ──► Retiring ──► Retired
              │          └──────────────▲
              └──────────► Miss ────────┘

Seek/rewind (replay/editor only) ──► reconstruct prior state from history
Retry ──► destroy entire generation; create a fresh Pending graph
```

**[PROPOSED]** Activation, judgement, visual retirement, and sample cleanup
are separate concerns. A sprite may disappear before its sample finishes, but
score state may not be destroyed with the sprite. Pooled objects reset every
field, including pressed action, tracking history, result, sample handles, and
generation ID.

**[OBSERVED-REF]** lazer `DrawableHitObject` separates `ArmedState.Idle/Hit/
Miss`, computes judgement-dependent transform time from the result, stops
looping samples on death, and calls a final non-user result check. `OnKilled`
recursively handles nested objects. Nagoya should preserve those lifecycle
invariants with its own architecture.

### 6.4 Catch-up and overload

**[PROPOSED]**

- Simulation work is proportional to due events, not rendered frames.
- Rendering may skip intermediate snapshots during catch-up; judgement may
  not skip events.
- Preallocate the scheduled queue and avoid allocation in the judgement hot
  path after warmup.
- If the session cannot consume input without exceeding its bounded queues,
  mark the attempt `invalid_overflow`, stop ranked submission, and surface the
  failure. Never silently slow audio or drop judgements to preserve appearance.
- Seek and rewind reconstruct state from canonical history; ordinary pause is
  not a rewind and must not revert results.

### 6.5 Score, health, and completion

**[OBSERVED-REF]** lazer `JudgementProcessor.ApplyBeatmap` performs
`Reset(false) → SimulateAutoplay → Reset(true)` to determine `MaxHits`;
completion requires all expected judgements and passage of the last result
time. `ScoreProcessor` and health processors implement reversible changes for
rewind.

**[PROPOSED]** Nagoya computes expected results from the compiled graph,
applies score/combo/health changes in canonical result order, and emits an
immutable summary only when all required results are complete. Pass, fail,
quit, and invalid-overflow are distinct outcomes; “all objects judged” alone
does not imply “passed.”

---

## 7. Hitsound and audio-event scheduling

**[OBSERVED-REF]** lazer `DrawableHitObject.UpdateState` calls `PlaySamples`
when entering the hit state; `PlaySamples` applies balance and notifies
`GameplayState`. `StopAllSamples` stops looping samples. `HitSampleInfo`
defines normal/soft/drum banks, additions, suffix-aware lookup names, volume,
and beatmap-local sample selection. `DrawableSpinner` owns looping and bonus
samples and explicitly cleans them up. Ordinary reference hitsounds are
triggered by hit-state updates, **not** by an independent sample-accurate
scheduler; actual output latency and complete stop behavior during seeks are
**[NOT MEASURED]**. Nagoya's scheduler below is therefore a proposal to be
benchmarked, not observed reference behavior.

**[PROPOSED]** Keep two scheduling classes:

| Trigger | Scheduling rule |
|---|---|
| Player-triggered hit | Play as soon as possible after the judgement; do not delay it until the object's original timestamp |
| Time-driven tick/repeat/tail | Schedule against the audio sample-frame clock with bounded lookahead; if late, play immediately and record lateness |
| Looping slider/spinner sound | Explicit start/stop commands tied to object and session generation |
| Pause/retry/quit/fail | Stop or fade according to one session-wide policy; prevent duplicate resume playback |

Additional requirements:

- Hitsound commands carry `event_id`, `sample_id`, `due_sample_frame`,
  `volume`, `balance`, `rate`, `generation`, and `trigger_kind`.
- Audio device latency is measured separately from scheduler lateness.
- Voice count and queued commands are bounded; stealing policy is deterministic
  and never changes judgement.
- Random sample selection or pitch variation uses a recorded seed in native
  replays. Audio randomness must not enter the gameplay RNG stream.
- Skin/hitsound changes apply at a session boundary unless an explicitly
  versioned live-reload profile is being tested.
- Missing or invalid samples follow `skinning.md` fallback rules and produce
  diagnostics; they never block judgement.

**[PROPOSED]** Acceptance measurements distinguish (a) input-to-command
latency, (b) command-to-scheduled-sample latency, and (c) device/output
latency. Only the sum is perceived end-to-end latency.

---

## 8. Replay recording, playback, and determinism

### 8.1 Legacy `.osr` facts

**[OBSERVED-PUB]** The public format documentation specifies little-endian
header fields, LZMA-compressed comma-separated `w|x|y|z` frames, integer
millisecond deltas, coordinates, button bits, and a `-12345|0|0|seed` frame
for versions `20130319` and later. A replay requires the exact corresponding
beatmap.

**[OBSERVED-REF]**

- `LegacyScoreDecoder.readLegacyReplay` accumulates integer deltas, has a
  compatibility path for historical fractional lazer deltas, handles sentinel
  and early frames, removes specific early `(256,-500)` frames, and skips
  backwards frames. Its own comment says backwards-time handling does not
  match stable 100%.
- `LegacyScoreEncoder.replayStringContent` rounds absolute frame times to
  integral milliseconds before writing deltas and appends `-12345|0|0|0`.
- `FramedReplayInputHandler` sorts frames, advances/clamps to exact frame
  times, and has important-section handling around `1.2 × (1000/60)` ms.
- `ReplayRecorder` defaults to 60 FPS, records press/release as important, and
  deduplicates equivalent frames.
- `ReplayStabilityTestScene.RunTest` checks identical expected judgements
  before and after legacy encode/decode.
- The pinned encoder writes judgement counts and max combo as `UInt16`, score
  and legacy mods as `Int32`, and perfect as Boolean; online-ID width depends
  on version. For version `>=30000001`, it appends another LZMA-compressed
  JSON `LegacyReplaySoloScoreInfo` with full `APIMod[]` settings, statistics,
  maximum statistics, client version, rank, user ID, score without mods, and
  pauses. `LATEST_VERSION = 30000019` at the pinned commit. A legacy bitmask
  alone cannot reconstruct custom rate, extra-life, pitch, or other configured
  settings; there is no separate generic lazer JSON frame format here.

### 8.2 Native Nagoya replay

**[PROPOSED]** The native format stores logical events rather than periodic
render samples:

```text
format/version, ruleset/version, playable-beatmap hash, source beatmap hash,
full configured mod list (acronym + settings) + compiled-mod hash,
judgement profile, offset/correlation policy, initial RNG seed, ordered input
events (integer-ns logical time + fixed-point position + buttons),
session-control events, and final canonical result hash.
```

- Integer nanoseconds and fixed-point coordinates avoid accumulated float
  delta error and host locale dependence.
- Playback feeds the same `submit_input` and session-control path as live play;
  it does not directly force judgement results.
- Render interpolation between replay positions is presentation-only.
- Seek reconstructs from a checkpoint plus canonical events; checkpoints are
  validated against the event hash.
- Legacy export is explicitly lossy when integer-ms quantization changes a
  boundary judgement. The exporter must run a verification pass and warn or
  refuse “verified” labeling when results differ.

### 8.3 Legacy decoder robustness

**[PROPOSED]** Bound compressed/uncompressed sizes, frame count, string lengths,
coordinates, and delta accumulation. Reject or quarantine non-finite numbers,
integer overflow, impossible button bits, and trailing ambiguity according to
a versioned policy. Header judgement counts and score are metadata, not
authoritative simulation results; recompute them locally and server-side.

### 8.4 Determinism contract

For the same native replay, compiled beatmap, engine/ruleset version, and
profile, repeated playback at 30/60/144/240/uncapped render rates must produce:

1. identical ordered judgement types and signed logical timestamps;
2. identical combo, score, health, pass/fail/quit outcome;
3. identical canonical event-log hash;
4. no dependence on wall-clock speed, thread scheduling, skin, or audio device.

Legacy cross-client reproducibility is a separate claim requiring an explicit
legacy profile and actual-client comparison; it is not implied by native
determinism.

---

## 9. Mod handling

**[OBSERVED-REF]** `WorkingBeatmap.GetPlayableBeatmap` applies mods in this
order: converter mods → conversion → post-conversion mods → difficulty mods →
processor/preprocess → `ApplyDefaults` (including nested objects) → hit-object
mods → postprocess → beatmap mods.

**[PROPOSED]** Implement the same phase model as a pure compilation pipeline,
with canonical mod ordering and a hash of the resulting playable beatmap.
User click order, hash iteration, and network JSON order must not accidentally
change semantics. If a compatibility profile requires a different order, name
and test that profile.

Reference facts to keep profile-specific:

| Mod | Pinned reference behavior |
|---|---|
| Double Time | `ModDoubleTime.SpeedChange = 1.5`; `ModRateAdjust` multiplies rate and applies frequency adjustment to samples |
| Half Time | `ModHalfTime.SpeedChange = 0.75` |
| osu! Hard Rock | `OsuModHardRock` applies OD/AR ×1.4 capped at 10, CS ×1.3 capped at 10, base HP drain ×1.4 capped at 10, and vertical playfield reflection |
| osu! Easy | `OsuModEasy` additionally halves OD; base `ModEasy` halves CS/AR/HP drain |

Difficulty mods, rate mods, hit-object mods, automated-player mods, and score
mods are separate interfaces. Window scaling is ruleset-specific: pinned
current non-classic mania applies a speed multiplier to map-time windows,
so its real-time windows are only approximately rate-invariant after
quantization; the osu! `W / r` example must not be applied uniformly to every
ruleset. Rate changes affect the mapping between real time and beatmap time;
they must not be implemented by editing every object timestamp after judgement
windows have already been computed.

Required tests cover mod order, incompatibility, caps, custom rate values,
sample frequency, replay identity, and score multiplier/version interaction.

---

## 10. Pause, resume, retry, focus, and results consistency

### 10.1 Session states

**[PROPOSED]**

```text
Loading → Ready → Playing ↔ Paused
                   │          │
                   │          ├──► Retry ──► new Ready generation
                   │          └──► Quit ───► Results(quit)
                   ├──► Failed ──► Results(failed)
                   ├──► Passed ──► Results(passed)
                   └──► Invalid ─► Results(invalid; no ranked submission)
```

**[OBSERVED-REF]** lazer `GameplayState` separately exposes `HasPassed`,
`HasFailed`, and `HasQuit`, with `HasCompleted` as their disjunction.
`Player.Pause` stops the gameplay clock; `Resume` starts it after any resume
sequence. `PauseCooldownDuration` defaults to 1000 ms of gameplay time,
`UIHoldActivationDelay` defaults to 200 ms (range 0–500), and normal results
delay is `RESULTS_DISPLAY_DELAY = 1000 ms`. `SubmittingPlayer` can submit
fail/quit partial scores but rejects invalid playback, no hits, zero score, or
a missing token. These are pinned reference behaviors, not Nagoya targets;
Nagoya's partial-score and ranking policy must be explicit.

### 10.2 Required invariants

**[PROPOSED]**

- **Pause:** freeze `B`; stop gameplay judgement; release/clear held actions;
  stop or fade looping samples; retain score/history; reject stale input.
- **Resume:** continue from the same logical timestamp and correlation
  generation; never replay paused wall time as beatmap time; do not duplicate
  held-key presses or looping samples.
- **Focus loss:** enter pause within one audio-buffer period; no judgement
  while unfocused; focus regain requires an explicit resume action.
- **Retry:** stop all audio voices belonging to the old generation, destroy
  all object/result/replay state, reset RNG and processors, compile or reuse
  the identical immutable playable beatmap, and start a new generation.
- **Quit/fail:** accept no further gameplay judgements; preserve the partial
  canonical log for diagnostics; mark outcome honestly.
- **Results:** derive exclusively from the immutable session summary. Retry,
  watch replay, next attempt, and submission consume that summary rather than
  mutable live objects.
- **Submission:** never submit `quit` or `invalid` as a completed ranked play;
  server-side recomputation remains authoritative.

Pause during replay, seek granularity, resume countdown behavior, and quick
retry gestures are original Nagoya UX decisions. They must not change the
underlying determinism invariants.

---

## 11. Observability and reproducible benchmarking

**[PROPOSED]** Build telemetry into the engine from the first prototype:

- per-event input receipt timestamp, source timestamp, queue wait, and
  simulation timestamp;
- clock correlation segments, drift, offsets, rate, and output latency;
- scheduled versus actual judgement and hitsound times;
- render CPU/GPU/present intervals as separate distributions;
- queue depths, overflow counts, late-event counts, and invalid-session reason;
- replay/result hashes and engine/ruleset/profile versions.

All benchmark runs record host OS, device/backend, client version, beatmap and
fixture hashes, modifier/profile, warmup, duration, and raw CSV/event logs.
A benchmark without those fields is not evidence. Stable and lazer are
comparison baselines; their measurements are never copied into Nagoya result
tables as if they were Nagoya measurements.

---

## 12. Proposed quantitative acceptance targets

These are engineering targets to validate, **not measured achievements**.
Detailed procedures and PASS/FAIL/BLOCKED rules are in
`gameplay-verification.md`.

| Area | Proposed target | Decisive test |
|---|---|---|
| Input timestamp precision | ≤1 ms guaranteed and ≤0.1 ms target on the declared reference host where OS/device support exists | Known-timestamp event injection and clock-correlation tests |
| Judgement boundaries | Exact profile-specific result at `boundary − ε`, `boundary`, `boundary + ε`; native has no inherited rounding bias | G00–G02 across OD 0/5/8/10 and DT/HT |
| Frame-rate independence | Identical canonical result hash at 30/60/144/240/360/uncapped | Same native event trace under synthetic frame schedules |
| Internal input queueing | p99 ≤2 ms and zero input-event loss at 8 kHz on the declared reference host | 10-minute synthetic flood plus real-device run |
| Simulation CPU time | Gameplay simulation p99 ≤2 ms on reference host; render reported separately | 10,000-object and dense-input stress fixtures |
| Frame pacing | No simulation dependence on present interval; render p99/max and spikes recorded at each refresh mode | Controlled 60/144/240 Hz and induced-stall runs |
| Audio correlation | Gentle correction at ≤10 ms error, hard resync/invalidation at ≤50 ms; target residual ≤2 ms after settling | Simulated PPM drift, device steps, 30-minute loopback run |
| Automatic hitsound scheduling | Additional scheduler error p99 ≤1 ms, max ≤3 ms after warmup; device latency reported separately | Sample-frame capture with scheduled marker sounds |
| Replay reproducibility | 100% identical result/event hashes across repeated runs and render rates | Native replay corpus; legacy roundtrip reported separately |
| Pause/resume/retry | Zero duplicate/lost judgements or loop samples; retry initial-state hash identical | State-machine and audio-voice assertions |
| Resource bounds | Zero steady-state allocation in judgement hot path after warmup; bounded queues/voices | Allocator instrumentation and soak test |
| Skin/gameplay integration | All selected skin fixtures resolve without changing judgement hash | Cross-reference `skin-compatibility.md` F00–F12 |

Failure to meet a target is a FAIL for Nagoya only when the test actually ran
on Nagoya. An unavailable device, client restriction, or laboratory limitation
is BLOCKED with evidence, not a fabricated PASS or a server/client FAIL.

---

## 13. Independent deterministic test catalog

Expected traces below are derived from this specification and cited public
formulas, not captured from the encoder or simulator under test.

| ID | Fixture / action | Required assertion |
|---|---|---|
| G00 | Circle at OD 0/5/8/10; presses at each nominal window ±ε and at zero | Native profile returns the independently calculated result; exact boundary inclusivity is explicit; auto-miss after MEH is tested separately from 400 ms lifetime/clamp/note-lock roles |
| G01 | Same boundaries with fractional OD and DT 1.5 / HT 0.75 | Beatmap-domain and real-domain errors obey section 3; no double rate scaling |
| G02 | Stable/lazer comparison fixtures around integer and fractional boundaries | Record actual outcomes; do not close the 0.5/1.5 ms conflict by assumption |
| G03 | 1 ms press+release at 30/60/240/uncapped render schedules | One identical press judgement at every render schedule |
| G04 | Two overlapping circles, equal start times, and default/Classic notelock cases | Canonical candidate order and profile-specific hit policy; only eligible object is judged; no duplicate result |
| G05 | Cursor inside/outside/on circle radius; relative and absolute input | Same logical position gives same spatial result; transform version recorded |
| G06 | Late slider head with nested events already due | Head/nested catch-up follows declared profile; ordering remains canonical |
| G07 | Slider tail around leniency with previous tick unjudged | Tail cannot overtake previous tick/repeat; combo order is stable |
| G08 | Slider key handoff, cursor exit/re-entry, reverse and self-overlap spans | Tracking history reconstructs identical nested results |
| G09 | Spinner angle wrap, ±180°, start/end press, DT/HT | Native rotation total and result match hand-calculated trace |
| G10 | Multiple objects/events at identical timestamps | Result order equals canonical key/dependency order across repeated runs |
| G11 | Pause immediately before/at/after a boundary; resume with keys held | No paused-time judgement; no synthetic press; identical post-resume trace |
| G12 | Retry from playing, paused, failed, and results | New generation; old events/samples rejected; initial hash identical |
| G13 | Focus loss and device disconnect during dense input | Auto-pause/invalid state is explicit; no stuck keys or silent ranked score |
| G14 | Native replay played twice at six render schedules | Identical judgements, score, health, outcome, and event hash |
| G15 | Legacy replay with frames near integer-ms boundaries and version ≥30000001 metadata | Encode/decode comparison reports any changed result; full configured mods/metadata round-trip; no false “verified” claim |
| G16 | Malformed LZMA, negative/overflow deltas, sentinel placement, bad coordinates | Bounded deterministic rejection/quarantine; no panic or unbounded allocation |
| G17 | Combined difficulty/rate/hit-object/beatmap mods, including ruleset-specific mania rate windows | Compiled object graph, window scaling, and hash match phase-by-phase expected fixture |
| G18 | Hit/tick/loop sounds across pause, retry, fail, quit, and voice exhaustion | Correct due frames, bounded voices, no stuck or duplicate loops |
| G19 | Pass, fail, quit, invalid-overflow, partial-score, and zero-object edge cases | Distinct outcomes; completion waits for required results; explicit submission filters and ranking policy hold |
| G20 | Clock drift, backward step, seek, rate/device change, 30-minute soak | New correlation segments; no smoothing across discontinuities; bounded memory |
| G21 | Original skin fixtures from `skinning.md` during G03–G20 | Presentation changes do not alter canonical judgement/result hashes |

---

## 14. Suggested Rust service boundary

**[PROPOSED]** The exact types may evolve, but the dependency boundary should
remain stable:

```rust
trait GameplaySession {
    fn submit_input(&mut self, event: InputEvent) -> Result<(), SessionError>;
    fn control(&mut self, event: SessionControl) -> Result<(), SessionError>;
    fn advance_to(&mut self, beatmap_time: TimeMs) -> Vec<CanonicalEvent>;
    fn render_snapshot(&self, presentation_time: TimeMs) -> RenderSnapshot;
    fn summary(&self) -> Option<SessionSummary>;
}

trait Ruleset {
    fn compile(&self, input: BeatmapInput, mods: &[Mod], profile: Profile)
        -> Result<PlayableBeatmap, CompileError>;
}

trait HitsoundSink {
    fn schedule(&mut self, command: HitsoundCommand);
    fn stop_generation(&mut self, generation: u64);
}
```

`RenderSnapshot` contains no authority to mutate judgement. `HitsoundSink`
returns scheduling metadata for measurement but cannot mutate score.
`SessionSummary` includes the canonical hash and outcome needed by results,
replay, and server submission.

---

## 15. Open research questions

1. **Stable judgement quantization:** resolve the public 0.5 ms versus 1.5 ms
   descriptions with actual boundary fixtures before enabling stable-compat.
2. **Stable input sampling:** determine effective keyboard/mouse sampling and
   timestamp precision at each frame limiter; do not infer it from render FPS.
3. **Stable spinner algorithm:** establish version-dependent rotation and
   judgement behavior, especially pre/post-May-2019 replays.
4. **Slider profile differences:** measure stable tail leniency, late-head
   behavior, classic scoring, combo breaks, and ScoreV2 interactions.
5. **Overlap/notelock selection:** establish exact candidate ordering for
   simultaneous and overlapping objects in each compatibility profile.
6. **Legacy replay edge cases:** determine stable handling of negative deltas,
   early sentinel frames, fractional historical frames, and integer-ms
   quantization near judgement boundaries.
7. **Hitsound timing:** measure stable/lazer input-to-sound and scheduled-tick
   sound latency on controlled audio backends; document random variation seeds.
8. **Mod ordering:** verify combined-mod semantics and score V1/V2 differences
   rather than assuming interface order is sufficient for every ruleset.
9. **Leaderboard fairness:** decide how native, stable-compat, and
   lazer-reference profiles are labeled and separated in Nagoya ranking.
10. **Cross-version replays:** define when engine/ruleset changes require a new
    replay version, compatibility profile, or an honest “cannot verify” result.
11. **Reference update partitioning:** quantify how pinned lazer's
    `Time.Current` judgement changes when the same reports are partitioned
    across updates before claiming reference-compatible determinism. Native
    Nagoya partition invariance is a separate proposed guarantee.
12. **Ruleset-specific rate/score profiles:** verify mania's quantized
    rate-adjusted windows and keep stable/lazer Score V1/V2 multiplier tables
    separate rather than mixing their constants.

These questions block compatibility claims, not construction of the original
native engine. Each needs a bounded experiment in `gameplay-verification.md`.
