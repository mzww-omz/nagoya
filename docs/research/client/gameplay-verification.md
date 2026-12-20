# Gameplay and skin verification plan

Companion to `gameplay-engine.md` and `skin-compatibility.md`. This document
defines reproducible acceptance tests for the independent nagoya! client and
comparison procedures for osu!stable and osu!lazer.

> **Current status:** headless gameplay and skin foundations exist and
> have deterministic unit/integration fixture tests (see ADR-0015 and the
> client foundation addendum in the actual-client report). The complete
> acceptance procedures and reference-host V-metrics below remain
> **NOT TESTED** for Nagoya. Thresholds are
> **[PROPOSED]** acceptance targets, not measured results. Existing
> actual-client observations are cited separately and are not generalized
> beyond their recorded host/build/procedure. Actual-client skin fixture
> comparison results (v0.4.3, original fixtures) are in
> [`docs/verification/client-skin-conformance.md`](../../verification/client-skin-conformance.md);
> F05 audio is BLOCKED/NOT TESTED and F06 mania actual gameplay is NOT
> TESTED.

## 0. Evidence and result model

### 0.1 ADR-0006 evidence levels

`docs/compatibility.md` defines the authoritative levels:

1. **Not investigated**
2. **Investigated** — evidence gathered and cited
3. **Implemented**
4. **Unit-tested**
5. **Integration-tested** — synthetic client against a running service
6. **Verified with an actual client** — osu!stable/osu!lazer binary

Public wiki and pinned-source research in `gameplay-engine.md` is level 2.
It does not become level 4/5/6 because a test procedure is written here.
“Assumed” is not an allowed evidence source for implemented behavior.

### 0.2 Run classifications

| Classification | Meaning |
|---|---|
| **PASS** | The procedure executed and every applicable acceptance criterion passed |
| **FAIL** | The procedure executed and an observed result violated a criterion |
| **BLOCKED** | An external environment, device, permission, client restriction, or measurement-resolution blocker prevented a decisive run |
| **NOT TESTED** | The procedure was not executed |

**NOT MEASURED** is an evidence label, not a substitute run classification.
An inconclusive measurement caused by insufficient device resolution is
**BLOCKED** with the uncertainty recorded; it is not a PASS or a client FAIL.
A laboratory failure is not automatically a server or implementation FAIL
(AGENTS.md laboratory discipline).

### 0.3 Compatibility profiles

Every run names its gameplay and skin profile dimensions explicitly; results
are never blended:

| Profile | Purpose |
|---|---|
| `native` | Original Nagoya event-time simulation and unquantized windows |
| `stable-compat` | Stable behavior enabled feature-by-feature only after actual-client evidence |
| `lazer-reference` | Behavior identified in pinned ppy/osu @ `88a1332373e7a2896d0495dd98c402cdc48ddbe5` |
| `classic-reference` | Explicit Classic hit-policy/scoring behavior where applicable |
| Skin profile dimension | `strict`, `legacy-public`, `lazer-reference`, or `stable-compat`, exactly as defined in `skin-compatibility.md` §4; recorded alongside the gameplay profile |

Passing `lazer-reference` does not prove `stable-compat`; passing native
partition invariance does not prove that lazer or stable is partition
invariant.

---

## 1. Acceptance summary

All thresholds below are proposed. “Reference host” means a fully recorded
hardware/OS/backend configuration, not an unspecified developer machine.

| ID | Area | Proposed acceptance threshold | Procedure | Current |
|---|---|---|---|---|
| V-TIME-01 | Judgement boundaries | 100% of profile-specific cases at `w−ε`, `w`, `w+ε` and negative equivalents match independently derived expected results; native uses `abs(e) <= W` | §4.1, G00–G02 | NOT TESTED |
| V-TIME-02 | Timestamp/conversion error | On the reference host, correlation error p99 ≤0.1 ms target and max ≤1 ms; every event records source, receipt, uncertainty | §4.2 | NOT TESTED |
| V-FPS-01 | Frame-rate independence | Identical canonical judgement/score/health/outcome/logical-hitsound hashes at 30/60/144/240/360/uncapped and under one-jump versus many-step delivery | §4.3, G03/G10/G14 | NOT TESTED |
| V-FPS-02 | Simulation and frame pacing | Simulation CPU p99 ≤2 ms on reference host; zero dropped judgement events; fixed-refresh present-interval p99 deviation ≤0.5 target interval; all max/spike data reported | §4.4 | NOT TESTED |
| V-IN-01 | Input latency | Internal queue wait p99 ≤2 ms at 8 kHz; zero input-event loss; end-to-end p99 no worse than the same-host comparison baseline +2 ms | §4.5 | NOT TESTED |
| V-IN-02 | Tap detection | Every injected 1 ms native tap is detected at every supported render schedule; actual-client detection thresholds are measured, not assumed | §4.5, G03 | NOT TESTED |
| V-AUD-01 | Audio clock/drift | After correction settles, residual correlation error target ≤2 ms; gentle correction at ≤10 ms and hard resync/invalidation at ≤50 ms; 30-minute raw drift log | §4.6 | NOT TESTED |
| V-AUD-02 | Hitsound scheduling | Additional scheduler error p99 ≤1 ms and max ≤3 ms after warmup; device/output latency reported separately; zero stuck/duplicate loops | §4.6, G18 | NOT TESTED |
| V-REP-01 | Native replay reproducibility | 100% identical result/event hashes across repeated runs, six render schedules, and supported host targets | §4.7, G14 | NOT TESTED |
| V-REP-02 | Legacy replay conformance | 100% of independent codec fixtures match expected parsing/encoding; every lossy export is reported and never labeled verified when results change | §4.7, G15/G16 | NOT TESTED |
| V-SESS-01 | Session consistency | Zero duplicate/lost judgements or loop samples across pause/resume/retry/focus/fail/quit; retry initial-state hash identical | §4.8, G11–G13/G19 | NOT TESTED |
| V-MOD-01 | Mod determinism | 100% of phase-ordered mod fixtures match compiled graph, windows, score profile, and replay hash | §4.8, G17 | NOT TESTED |
| V-SKIN-01 | Skin format conformance | 100% of selected S1 fixtures match exact provider/candidate/scale/frame/sample/diagnostic traces; zero panic/security/cache violations | §4.9 and `skin-compatibility.md` §7 | NOT TESTED |
| V-SKIN-02 | Skin/gameplay isolation | Skin/theme changes produce zero change to canonical gameplay hashes; every actual-client skin claim has same-hash evidence | §4.9, G21 | NOT TESTED |

The end-to-end comparative margin in V-IN-01 is a non-inferiority target, not
a claim that existing clients achieve any particular latency. If no valid
same-host baseline exists, only the internal metrics can be classified; the
comparative criterion is **BLOCKED**.

---

## 2. Test provenance and laboratory controls

### 2.1 Required run manifest

Every synthetic or actual-client run records:

```text
run ID and UTC start/end; operator procedure/version;
Nagoya commit/build/features (when implemented);
client name, exact build/version, binary hash, release stream;
host CPU/architecture, OS/version, runtime/Wine version where relevant;
GPU/driver, display resolution, refresh mode, VRR/vsync/frame limiter;
audio device/backend/buffer/sample rate and measured output latency;
input device, polling rate, timestamp source and measured uncertainty;
beatmap/skin/replay fixture hashes and original-generation recipe versions;
ruleset, full configured mods, judgement/skin profiles, all offsets;
warmup, duration, repetition count, random seed, raw-data hashes;
PASS/FAIL/BLOCKED/NOT TESTED per criterion and blocker evidence.
```

Credentials, tokens, private user data, client binaries, proprietary assets,
and runtime prefixes stay in git-ignored laboratory storage. Committed
reports contain only sanitized metadata, hashes, original fixture recipes,
and classifications.

### 2.2 Measurement uncertainty

- Record the resolution and clock domain of every measurement device.
- A 240 FPS camera has 4.166… ms frame spacing; it cannot substantiate 0.1 ms
  latency claims. Use a higher-speed camera, electrical/HID logic capture, or
  sample-accurate audio capture for finer measurements.
- Requested injection time is not observed input time. Record the actual HID
  report/audio sample/client receipt timestamp wherever lawfully available.
- Report mean, p50, p95, p99, max, sample count, and confidence/uncertainty
  interval. Do not report a transition more precisely than the measurement
  system supports.
- Synchronize independent devices with a shared electrical/audio trigger or
  document their clock offset and drift.

### 2.3 Original fixtures and independent expectations

- Beatmaps, skins, PCM/PNG markers, input traces, and replays are generated
  from original recipes. No proprietary assets or screen captures are used as
  golden fixtures.
- Expected judgements, windows, event order, replay bytes, and skin lookup
  traces are derived independently from public formulas/specification text.
  They are never captured from the encoder/resolver/simulator under test.
- Actual-client comparison uses the same fixture hash on each client through
  normal import/input mechanisms. Client binaries, validation, encryption,
  certificate checks, and integrity restrictions are never modified or
  bypassed.

---

## 3. Verification tracks

```text
Track A — deterministic synthetic verification
  original fixtures → independent expected trace → Nagoya implementation
  → exact logical comparison (ADR levels 3–5 when implemented)

Track B — actual-client comparison
  same original fixture hash → normal stable/lazer client operation
  → observable logical outcome + device uncertainty
  → per-feature PASS/FAIL/BLOCKED/NOT TESTED (ADR level 6 only when run)

Track C — same-host responsiveness comparison
  identical host/settings/workload → stable/lazer/Nagoya raw measurements
  → latency/pacing/drift distributions and uncertainty
```

A source-code fact about lazer is Track A reference evidence, not Track B or
C evidence. A single stable laboratory observation is not a universal stable
constant.

---

## 4. Detailed procedures

### 4.1 V-TIME-01 — judgement boundaries and the stable rounding conflict

#### Synthetic boundary matrix

Use an original one-circle beatmap with object time `T = 10000 ms`, no
stacking/notelock confounders, and OD `0`, `5`, `5.7`, `8`, `10`. Repeat with
no rate mod, DT `1.5`, HT `0.75`, and a custom rate in the native profile.
For every GREAT/OK/MEH window `w`, inject signed errors:

```text
−w−ε, −w, −w+ε, −ε, 0, +ε, +w−ε, +w, +w+ε
```

Use `ε = 0.001 ms` for exact synthetic native tests and additionally
`0.01/0.1/0.5/1 ms` for device-limited comparisons. Test early press,
late press, and untouched auto-miss separately. The ordinary pinned osu!
circle auto-miss follows the MEH successful window; the fixed 400 ms value
has lifetime/clamp/Classic note-lock roles and is not the ordinary auto-miss
deadline.

Expected native results use unquantized nominal windows and
`abs(e) <= W`. Expected lazer-reference osu! results use
`Floor(DifficultyRange(...)) − 0.5` and `abs(e) <= window`. Expected stable
results remain unresolved until Track B evidence exists.

A useful discriminating reference case is OD5 GREAT at signed error
`49.75 ms`: it is outside pinned lazer's `49.5 ms` window but inside the
public wiki stable-oriented predicate `hit error < round(50)`. This is a
synthetic discriminator, not an observed stable result.

#### Actual-client boundary bracket (required to close the conflict)

The public pages at wiki commit `f7a76278011d3de649cf1ccf6b2b0b02a0512669`
conflict: `Beatmap/Overall_difficulty` describes up to 0.5 ms shortening per
side, while `Gameplay/Judgement/osu!` describes rounded hit error plus
truncated maxima and up to 1.5 ms shortening per side.

1. Record exact stable build/hash, host, runtime, OD, rate, offsets, input
   device, and normal client options. Use an original one-object map and
   normal GUI play/results readout; do not patch the client.
2. Start with a coarse signed-error sweep around each candidate transition.
   Use a programmable HID source and logic analyzer or equivalent calibrated
   input measurement. Record actual report timestamps, not requested times.
3. Bracket the GREAT/OK/MEH/MISS transitions by halving the step. At each
   candidate offset perform at least 20 bounded repetitions and record the
   result distribution from settled results-screen evidence.
4. Continue only while the measured uncertainty can distinguish the candidate
   models. To resolve a 0.5 ms versus 1.5 ms description, target a 95%
   transition-interval width below 0.5 ms; otherwise classify the run
   **BLOCKED — measurement resolution insufficient** and report the bounded
   interval.
5. Compare the observed transition with explicitly written candidate
   predicates. Do not invent the missing rounding mode for the second wiki
   description. Record which candidate is supported, which is rejected, and
   what remains unresolved.
6. Repeat at fractional OD and at least one rate-mod case. A single OD5
   integer-boundary run cannot resolve fractional hit-error rounding.

**`.osr` limitation:** legacy replay deltas are integer milliseconds. An
`.osr`-only sweep is supplementary and cannot by itself resolve fractional
hit-error rounding. Fractional effective timing must come from a calibrated
live-input method or another independently justified legal mechanism. If the
lab cannot provide it, the stable rounding question remains **NOT TESTED** or
**BLOCKED**, not “resolved by replay.”

### 4.2 V-TIME-02 — timestamp and clock-correlation accuracy

1. Inject events with known logical timestamps into the native input queue;
   include source timestamps, receipt-only timestamps, equal timestamps, and
   out-of-order arrival with later logical time.
2. Record source timestamp, local receipt, queue entry/exit, correlation
   segment, mapped beatmap time, and uncertainty for each event.
3. Simulate audio/monotonic drift of ±10/±100/±1000 PPM, output-latency steps,
   rate changes, pause, seek, backward clock steps, and device changes.
4. Verify a new correlation segment at every discontinuity and no smoothing
   across it. Verify the offset sign: positive Nagoya offset subtracts from
   mapped input beatmap time and shifts judgement earlier.
5. Compare mapped time with independently calculated expected time. Report
   p50/p95/p99/max absolute error and the host/device uncertainty budget.

A backend that cannot provide a trustworthy source timestamp is not a failed
backend by default; receipt-only operation must be labeled with its larger
uncertainty and evaluated against V-TIME-02 on the declared host.

### 4.3 V-FPS-01 — partition and frame-rate independence

Create one native canonical input trace containing circles, overlapping
objects, slider tails, spinner angle wraps, simultaneous press/release,
pauses, and DT/HT mods. Run it under:

- render schedules 30/60/144/240/360 FPS and uncapped;
- one large simulation jump versus 1 ms, 5 ms, and irregular small steps;
- identical events delivered in different host batch sizes while preserving
  logical timestamp and source sequence;
- repeated process runs and supported CPU/OS targets.

Compare ordered judgement types, signed logical errors, combo, score, health,
outcome, logical hitsound events, and canonical hashes. Any difference is a
native FAIL. For `lazer-reference`/`stable-compat`, characterize differences
instead of assuming invariance; pinned lazer judges from `Time.Current`, and
its update-partition sensitivity is **NOT MEASURED**.

### 4.4 V-FPS-02 — simulation cost and frame pacing

1. Use original dense fixtures, including 10,000 objects and sustained 8 kHz
   input, plus a normal representative map. Warm up before measurement.
2. Run 10 minutes at fixed 60/144/240 Hz with vsync on/off and each supported
   limiter. Record simulation CPU, render CPU, GPU/present intervals, audio
   position, queue depths, allocation counts, and judgement hashes separately.
3. Repeat with VRR enabled; report variable present intervals as VRR data and
   do not apply the fixed-refresh deviation threshold blindly.
4. Inject 5/20/100 ms host stalls. Rendering may skip snapshots; judgement
   events may not be dropped or reordered. Queue overflow must produce
   `invalid_overflow` and block ranked submission.
5. Export raw CSV/JSONL and compute p50/p90/p99/max, spike counts, and
   simulation-versus-present correlation. V-FPS-02 passes only if both the
   simulation budget and judgement-integrity criteria pass.

### 4.5 V-IN-01/V-IN-02 — latency and tap detection

**Internal path:** timestamp at source/receipt, queue entry/exit, simulation
start/end, render command, and present. Use seeded click intervals, at least
100 warmup and 1000 measured actions per configuration. Report queue and
end-to-end distributions separately.

**Physical path:** use a programmable HID device plus logic analyzer and a
high-speed camera recording the device and screen. Use ≥240 FPS for coarse
comparisons and sufficiently faster capture for any sub-frame claim. Record
camera frame rate and uncertainty. Compare stable/lazer/Nagoya on the same
host, display, settings, map, and seeded action trace where legally possible.

**Tap sweep:** inject press+release widths `1/2/5/10/15/30/75 ms` at each
render schedule. Native requires every 1 ms tap to be detected with identical
logical results. Actual-client minimum detected widths are measured outcomes;
the existing stable lab observation that 15 ms taps were missed applies only
to that recorded Wine/host/procedure and is not a universal stable limit.

### 4.6 V-AUD-01/V-AUD-02 — drift, output latency, and hitsounds

1. Use a wired/loopback audio path with known input latency; exclude Bluetooth
   from acceptance measurements. Play an original 30-minute tone/marker
   track and record monotonic/audio positions every 100 ms.
2. Estimate drift PPM by linear regression; report initial offset, maximum
   uncorrected error, correction events, residual error, underruns, and raw
   samples. Inject synthetic PPM and discontinuities in deterministic tests.
3. Measure output latency with impulse loopback and subtract documented input
   interface latency. Do not infer audible output from device detection.
4. Schedule original marker hitsounds at known sample frames. Capture the
   resulting PCM and compare due versus observed sample frame. Separately
   measure player-triggered input→command→scheduled sample→output latency.
5. Exercise pause, resume, retry, fail, quit, seek, voice exhaustion, and skin
   fallback. Assert bounded voices and zero stuck or duplicate looping
   samples. Logical hitsound-event tests are required even when audible
   capture is BLOCKED.

Existing stable actual-client report row 18 records audible audio as
**NOT TESTED**. That status remains unchanged until a manual/loopback procedure
actually runs.

### 4.7 V-REP-01/V-REP-02 — replay reproducibility and codec conformance

**Native corpus:** original traces covering every ruleset, nested objects,
simultaneous inputs, custom mods, offsets, pauses, retry generations, RNG seed,
and boundary judgements. Encode→decode→play at all six render schedules and
repeat each run at least 20 times. Require identical canonical hashes and
summaries under V-REP-01.

**Legacy codec fixtures:** independently construct and review:

- header field widths, strings, judgement counts, max combo, perfect flag,
  mods, HP graph, timestamp, compressed lengths, and version-dependent online
  ID width;
- LZMA-compressed invariant-culture ASCII CSV `delta|x|y|buttons,` payloads;
- integer-ms absolute-time rounding before delta encoding;
- `-12345|0|0|seed` sentinel and pinned encoder’s current zero seed;
- early-frame repairs, `(256,-500)` removal, negative/backwards deltas,
  historical fractional deltas, malformed LZMA, overflow, bad coordinates,
  and trailing ambiguity;
- version `>=30000001` appended compressed JSON `LegacyReplaySoloScoreInfo`
  with full configured `APIMod[]`, statistics, maximum statistics, client
  version, rank, user ID, score without mods, and pauses.

For every export, play the original and decoded replay and compare results.
If integer-ms quantization changes a judgement, report the loss and refuse
“verified” labeling. Header counts/scores are metadata, not authoritative
simulation results. Malformed fixtures must be panic-free and allocation
bounded.

### 4.8 V-SESS-01/V-MOD-01 — session and mod consistency

**Session matrix:** pause immediately before/at/after a judgement boundary;
resume with keys held and with a resume-click candidate; retry from playing,
paused, failed, and results; focus loss/device disconnect; fail/quit with
current-frame judgements; rewind during results preparation; zero-object and
zero-score cases. Assert explicit pass/fail/quit/invalid outcomes, no stale
generation input, no resume-press leakage, fresh retry state, and the selected
partial-score/submission policy.

Pinned reference constants—1000 ms pause cooldown, 200 ms default hold delay,
1000 ms results delay, and partial fail/quit submission filters—are comparison
baselines, not automatic Nagoya acceptance values.

**Mod matrix:** independently calculate converter → conversion →
post-conversion → difficulty → preprocess → defaults/nested objects →
hit-object mods → postprocess → beatmap mods. Cover order, incompatibility,
caps, custom rates, sample frequency, EZ extra lives, HR reflection, replay
identity, and score V1/V2 profile separation. Include mania’s ruleset-specific
rate-adjusted/quantized windows; do not apply the osu! `W/r` example uniformly.
Keep stable wiki and pinned lazer score-multiplier constants in separate
fixtures with their own citations.

### 4.9 V-SKIN-01/V-SKIN-02 — skin conformance and gameplay isolation

Execute the original F00–F11 manifests in `skin-compatibility.md` §5 and the
`F12-rulesets` recipe in `skinning.md` §13:

- exact INI version/settings/colors/mania parsing and diagnostics;
- exact provider/candidate/SD-HD scale/animation frame/sample PCM identity;
- no cross-provider animation mixing and explicit transparent/missing fallback;
- traversal, symlink, case-collision, duplicate, compression, image/audio/INI
  limit, malformed decode, atomic import, generation switch, and cache tests;
- 100 repeated resolutions and supported host filesystems with identical
  traces; zero panics, stale hits, budget overruns, or unresolved required
  assets after the original default provider.

For actual-client skin comparisons, import the same original marker package
through normal client UI and compare logical format behavior only. If a field
such as provider or scale is not observable, mark that field **NOT TESTED**.
Do not compare or reproduce proprietary screen design.

Run G03–G20 with multiple original skins/themes. V-SKIN-02 requires identical
canonical gameplay hashes and no change to input timing caused by asset load;
background loading must not introduce judgement stalls or queue overflow.

---

## 5. Stable/lazer comparison matrix

| Area | Stable comparison | Lazer comparison | Current evidence limit |
|---|---|---|---|
| Judgement boundaries | Actual build, calibrated normal HID input, settled results readout, §4.1 bracket | Actual build plus pinned `OsuHitWindows`/`HitWindows` reference vectors | Stable rounding UNRESOLVED; new actual runs NOT TESTED |
| Input sampling | Same-host tap sweep and frame-limiter matrix | Same-host sweep plus separate `Time.Current` partition characterization | Prior stable 15 ms observation is host-specific; lazer partition sensitivity NOT MEASURED |
| Hit policy | Overlap/equal-time/default/Classic fixtures through normal play | Pinned `HitObjectContainer`/default/Classic policies plus actual runs | Exact stable ordering NOT TESTED |
| Audio/drift/hitsounds | Wired loopback and manual/automated audible capture | Same procedure and backend metadata | Stable audible audio already NOT TESTED; no new measurements here |
| Replay | Normal `.osr` import/export/play and results comparison | Legacy codec plus appended JSON metadata and actual playback | Integer-ms export cannot prove fractional boundary behavior |
| Skins | Same original package hash, normal import, marker readout | Same package and profile-specific expected trace | Unobservable provider/scale fields remain NOT TESTED |
| Responsiveness | Same host/display/device/seeded workload | Same host/display/device/seeded workload | No cross-host latency numbers may be compared directly |

No comparison cell may be promoted from public documentation or pinned source
alone to “actual-client verified.”

---

## 6. Synthetic harness and data contracts

**[PROPOSED]** The eventual Rust harness exposes logical traces so expected
results can be reviewed without a renderer:

```rust
struct VerificationCase {
    profile: Profile,
    fixture_hash: String,
    input: EventTrace,
    frame_schedule: FrameSchedule,
    expected: CanonicalTrace,
}

struct CanonicalTrace {
    judgements: Vec<JudgementRecord>,
    score_health_outcome: SessionSummary,
    logical_hitsounds: Vec<HitsoundCommand>,
    canonical_hash: String,
}

fn verify(case: VerificationCase) -> RunResult {
    let actual = GameplaySession::run(case.input, case.frame_schedule);
    compare_independently_derived(case.expected, actual)
}
```

Requirements:

- fixture generation and expected-output derivation are independent of the
  implementation under test;
- exact event order and logical timestamps are compared, not only final score;
- malformed/property tests assert panic freedom and allocation bounds;
- native replay tests compare logical hitsounds as well as judgements;
- actual-client adapters record only observable fields and leave the rest
  explicitly NOT TESTED.

### Minimum raw CSV schemas

```text
input_events:
run_id,source_sequence,source_ns,receipt_ns,queue_exit_ns,simulation_ns,
clock_segment,uncertainty_ns,kind,position_x,position_y,buttons

frame_times:
run_id,frame_index,simulation_cpu_ns,render_cpu_ns,present_ns,
present_interval_ns,audio_position_ns,input_queue_depth

audio_clock:
run_id,sample_index,monotonic_ns,audio_position_ns,correction_ns,
output_latency_ns,underrun_count

run_result:
run_id,case_id,profile,classification,criterion,expected_hash,actual_hash,
uncertainty_ms,evidence_uri,blocker
```

`evidence_uri` points to git-ignored raw evidence in the lab report; only its
sanitized hash/metadata is committed.

---

## 7. Reporting and milestone exit criteria

### 7.1 Report format

Each executed suite produces a table like:

| Case | Profile | Result | Observed metric/hash | Uncertainty | Evidence |
|---|---|---|---|---|---|
| G00-OD5-GREAT | native | NOT TESTED | — | — | — |
| STABLE-BOUNDARY-OD5 | stable-compat | NOT TESTED | — | — | — |
| F04b-animation-gap | legacy-public | NOT TESTED | — | — | — |

The NOT TESTED rows above are templates, not results. Executed reports replace
them with measured values and links to sanitized raw evidence.

### 7.2 Gameplay milestone exit

The first gameplay milestone is complete only when:

- G00–G21 applicable native cases pass at ADR level 4/5 with independent
  expectations and raw traces;
- V-FPS-01 and V-REP-01 pass across every supported render schedule/host;
- V-IN/V-AUD/V-FPS thresholds pass on at least one fully declared reference
  host, or every unmet item remains an explicit limitation;
- pause/retry/results and malformed-input suites show no duplicate judgement,
  stuck sample, panic, unbounded allocation, or silent ranked submission;
- every stable/lazer compatibility claim has same-fixture actual-client
  evidence at level 6; all other claims remain investigated/specified only;
- unresolved stable rounding, spinner, hit-policy, and partition questions are
  carried openly rather than closed by assumption.

### 7.3 Skin + gameplay combined exit

In addition to `skin-compatibility.md` §9:

- V-SKIN-01 and V-SKIN-02 pass for the selected first-milestone profile;
- the original default skin resolves every required element without external
  assets and does not alter gameplay hashes;
- actual-client skin and gameplay claims are recorded independently; passing
  one does not promote the other;
- no menu/UI reproduction work is used as a substitute for skin conformance,
  gameplay precision, or verification.

---

## 8. Current blockers and open measurements

| Question | Current status | Required next action |
|---|---|---|
| Stable 0.5 versus 1.5 ms judgement-window description | **NOT TESTED / UNRESOLVED** | §4.1 calibrated actual-client bracket with sub-ms uncertainty |
| Stable effective input sampling by frame limiter | **NOT TESTED** beyond prior host-specific lab observations | §4.5 same-host tap sweep |
| Lazer update-partition sensitivity | **NOT MEASURED** | §4.3 reference-compat characterization |
| Stable spinner algorithm/version differences | **UNRESOLVED** | Original angle/rate fixtures and actual-client versioned comparison |
| Default/Classic overlap and equal-time ordering | **NOT TESTED** on stable | §4.1/§5 hit-policy matrix |
| Actual hitsound output latency and seek-stop behavior | **NOT TESTED** | §4.6 wired loopback/PCM capture; logical tests meanwhile |
| OS timestamp presence/domain/quality on Win/Linux/macOS | **UNVERIFIED** | Primary OS documentation plus per-host timestamp tests |
| Cross-platform float/slider-path determinism | **NOT MEASURED** | Same native corpus on supported CPU/OS targets |
| Stable audible audio in existing lab | **NOT TESTED** | Manual listening or calibrated loopback; device detection is insufficient |
| Stable score submission | **BLOCKED** by documented Rijndael-256/ADR-0005 server limitation | Do not bypass encryption or integrity checks; unrelated to client-engine test PASS |

These blockers limit compatibility claims, not construction of the original
native engine. No open item may be closed by copying a lazer constant, assuming
a stable rule, or fabricating a measurement.
