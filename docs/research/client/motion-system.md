# Motion system proposal for nagoya!

An **original, configurable motion system** for the nagoya! client. This is
original design work: every curve, state machine, duration, and config shape
below is **[PROPOSED]** — invented for this project, not copied from any
existing client. Nothing here reproduces proprietary animation
implementations, screen compositions, or visual assets.

The design goals are **derived from the findings in
[ux-behavior.md](ux-behavior.md)** ("UXB") and
[stable-behavioral-study.md](stable-behavioral-study.md) ("SBS"); those
documents remain the evidence base. This document adds the nagoya!-side
design. It is deliberately **non-duplicative** with
[ux-principles.md](ux-principles.md) ("UXP"), which proposes screen layouts
and interaction models — this document specifies only *how things move*.

**Layer separation (design constraint).** Legacy skin element animations
(hit circles, judgements, spinners, etc.) are **data-driven from the skin
package** — frame enumeration, frame durations, and versioned semantics are
format contracts documented in [skinning.md](skinning.md) and
`skin-compatibility.md` (DOCUMENTED wiki `Skinning/skin.ini`; REFERENCE ppy/osu
@ `88a1332`). Frontend **chrome** motion (menus, overlays, transitions,
cursors outside gameplay elements) is **nagoya-original** and specified here.
The two layers never mix: a skin package cannot inject chrome motion, and
chrome motion settings cannot alter skin element timing contracts required
for compatibility.

## 0. Evidence labels used in this document

| Label | Meaning |
|---|---|
| **[PROPOSED]** | Original nagoya! design. Not yet implemented or measured. Everything in sections 2–9 is PROPOSED unless otherwise labeled. |
| **[ESTABLISHED]** | Standard engineering / accessibility practice (WCAG, game accessibility guidelines). |
| **[DOCUMENTED]** / **[OBSERVED]** / **[DERIVED]** / **[UNKNOWN]** | Evidence about the legacy client, cited from UXB/SBS (which carry the full citations). Used only in design-goal derivations, never as design content. |

---

## 1. Design goals

Each goal is derived from a UXB/SBS finding (evidence column) and states a
measurable nagoya! target.

| ID | Goal | Derived from | Target [PROPOSED] |
|---|---|---|---|
| G1 | **Responsiveness bound** — motion never gates navigation or input | UXB §4.2 [DERIVED] frame-time spread 1.04–33.3 ms; SBS REQ-UX-07 | Every chrome transition ≤150 ms; every input acknowledged within one frame; judgement/cursor-press handling never waits on an animation |
| G2 | **Defined interruption** — input during a transition has specified, non-destructive behavior | UXB §3 [UNKNOWN] stable mid-transition behavior (procedure M7); UXB §11 [DOCUMENTED] deferral pattern | Newest navigation intent wins; interrupted transitions reverse from current progress; no input is dropped; deferred actions show a pending indicator |
| G3 | **Frame-rate independence** — identical wall-clock behavior at any frame rate | UXB §4.3 [UNKNOWN] stable evaluation model (procedure M8) | Time-based curve evaluation; byte-identical command streams at 30/60/144/960 FPS for identical event logs |
| G4 | **Focus policy: pause, not slowdown** | UXB §4.2 [DOCUMENTED] inactive-window 30 FPS cap; SBS REQ-IN-05/REQ-TI-03 | On focus loss: gameplay auto-pauses, motion clock freezes; on regain: resume or complete instantly per config; never a 30 FPS slowdown mode |
| G5 | **Accessibility by construction** | UXP §14; ESTABLISHED guidance (§6 below) | Reduced-motion modes, flash suppression, speed multiplier, per-category toggles — all persistable and per-profile overridable |
| G6 | **Honest states** — loading/blocking/pending states are explicit | UXB §1.3 [OBSERVED] modal-blocked startup; SBS REQ-ST-04 | Motion system exposes `pending`/`blocked` states to the screen state machine; deferred skin reloads are visible |
| G7 | **Determinism** — motion is a pure function of (event log, config, profile) | SBS §9 lab discipline; nagoya-client-render headless style | Headless command-sequence tests reproduce exact draw-command streams (§9) |

---

## 2. Animation curves

All curves are functions `f(t)` with normalized time `t ∈ [0,1]` (wall-clock
elapsed / duration) and output `p ∈ [0,1]` (animation progress). They are
standard mathematical functions chosen independently for this project.

### 2.1 Curve definitions

| Name | Definition | Character | Used for |
|---|---|---|---|
| `snap-out` | `f(t) = 1 − (1−t)³` (cubic ease-out) | Fast start (slope 3 at t=0), gentle stop; monotonic, no overshoot | Screen enters/exits, button press acknowledgement, old-skool overlay open |
| `glide-out` | `f(t) = 1 − (1−t)⁵` (quintic ease-out) | Softer, longer tail than `snap-out`; monotonic | Modern-profile overlay open/close, panel slides, value changes |
| `settle` | Damped-spring step response with explicit parameters: decay rate `λ = 12 s⁻¹`, damped angular frequency `ω = 16 rad/s` (equivalently `ω₀ = 20 rad/s`, damping ratio `ζ = 0.6`): `f(t) = 1 − e^(−λt)·(cos(ωt) + (λ/ω)·sin(ωt))` for `t` in **seconds**; clamped to `1` once `\|1−f\| < 0.01` or at the cutoff `T = 450 ms`, whichever first | Bounded overshoot ≈ 9.5% (`e^(−πζ/√(1−ζ²))`), settles without oscillation visible after ~450 ms | Judgement popups, combo milestone bursts (modern profile) |
| `step-retro` | `f(t) = floor(t·N) / N` with `N = 6` steps (configurable 2–12); output holds each quantized value for `D/N` ms then jumps | Deliberately quantized, "stepped" motion; no interpolation between steps | Old-skool profile screen changes, counter updates, combo bursts |
| `crossfade` | `f(t) = t²·(3−2t)` (smoothstep); linear `f(t) = t` variant used when reduced motion is active | Symmetric ease-in-out for opacity blends | Skin-switch crossfade, background changes |

### 2.2 Duration table

Durations are per-profile defaults; all are user-overridable via config
(§8). "Old-skool" and "modern" profiles are defined in §7.

| Situation | Curve (modern) | Duration (modern) | Curve (old-skool) | Duration (old-skool) |
|---|---|---|---|---|
| Screen enter | `snap-out` | 120 ms | `step-retro` (N=4) | 100 ms |
| Screen exit | `snap-out` | 90 ms | `step-retro` (N=4) | 80 ms |
| Overlay open | `glide-out` | 140 ms | `snap-out` | 90 ms |
| Overlay close | `glide-out` | 100 ms | `snap-out` | 70 ms |
| Judgement popup (scale + fade) | `settle` | 450 ms | `snap-out` | 200 ms |
| Combo milestone burst | `settle` | 450 ms | `step-retro` (N=6) | 300 ms |
| Cursor press (scale 1.0 → 0.9) | `snap-out` | 60 ms | instant (0 ms) | 0 ms |
| Cursor release | `glide-out` | 90 ms | `snap-out` | 60 ms |
| Skin-switch crossfade | `crossfade` | 250 ms | `crossfade` | 120 ms |
| Setting value change (slider/checkbox) | `glide-out` | 80 ms | `step-retro` (N=3) | 60 ms |

All durations respect G1 (≤150 ms for anything that gates navigation;
judgement popups and combo bursts are non-gating gameplay feedback and may
run longer, but are always interruptible per §4.3/§4.4).

---

## 3. Motion core architecture

```text
MotionCore (shared by both profiles)
 ├── MotionClock        — injectable time source (wall clock in the client,
 │                        synthetic timestamps in headless tests); pauses on
 │                        focus loss (G4)
 ├── CurveRegistry      — the five curves of §2 + user overrides
 ├── StateMachines      — the six machines of §4, driven by timestamped events
 ├── ConfigView         — resolved MotionConfig for the active profile (§8)
 └── CommandSink        — emits draw commands (transform/opacity per element)
                         ; in headless mode a RecordingRenderer-style sink
                          that makes the stream byte-comparable (§9)
```

Profiles select **curve assignments and durations** (§2.2) and chrome styling;
they do not fork the core. [PROPOSED]

---

## 4. State machines

All machines are event-driven with timestamped events (G3, G7). "Progress
`p`" means the current curve output value. Guards are evaluated in order;
the first matching guard wins.

### 4.1 Screen transition machine

States: `idle`, `entering`, `active`, `exiting`, `interrupted`.
Events: `navigate(target)`, `input(class)`, `transition_complete`,
`focus_lost`, `focus_gained`.

| From | Event | Guard | To | Action |
|---|---|---|---|---|
| `idle` | `navigate(target)` | `target ≠ current` | `entering` | start enter curve (duration from §2.2) |
| `entering` | `transition_complete` | — | `active` | — |
| `entering` | `input(navigation)` | — | `interrupted` | acknowledge input within one frame; reverse: run current screen's exit curve **from current progress p** (duration scaled by `1−p`), then enter `target` |
| `entering` | `input(non-navigation)` | — | `entering` | acknowledge visually within one frame; transition continues untouched |
| `active` | `navigate(target)` | — | `exiting` | start exit curve |
| `exiting` | `transition_complete` | — | `entering` (new target) | — |
| `exiting` | `input(navigation)` | — | `interrupted` | newest intent wins: reverse from current `p` toward the new target |
| any | `focus_lost` | — | (state frozen) | motion clock pauses (G4); gameplay auto-pause handled by the screen state machine, not here |
| any (frozen) | `focus_gained` | config `resume_on_focus` | previous state | resume clock; or complete instantly if `resume_on_focus = complete` |

**Interruption rules (G2):** (a) the newest navigation intent always wins;
(b) reversal starts from current visual progress, never from 0 — no visual
jump; (c) acknowledgement (press state) is emitted within one frame
regardless of animation config; (d) no input event is ever dropped —
non-navigation input during transitions is acknowledged and otherwise
ignored by the motion layer (the screen state machine decides semantics).

### 4.2 Overlay open/close machine

States: `closed`, `opening`, `open`, `closing`.
Events: `open`, `close`, `transition_complete`.

| From | Event | Guard | To | Action |
|---|---|---|---|---|
| `closed` | `open` | — | `opening` | start open curve |
| `opening` | `transition_complete` | — | `open` | — |
| `opening` | `close` | — | `closing` | reverse from current `p` (duration scaled by `p`) |
| `open` | `close` | — | `closing` | start close curve |
| `closing` | `transition_complete` | — | `closed` | — |
| `closing` | `open` | — | `opening` | reverse from current `p` |

Guard: `Esc` closes the **topmost** overlay first (design input: UXB §1.1
[DOCUMENTED] `Esc` back/cancel semantics); overlays stack, motion machines
are per-overlay instances.

### 4.3 Judgement popup machine

States: `hidden`, `shown`, `fading`. Events: `judgement(result)`,
`transition_complete`.

| From | Event | Guard | To | Action |
|---|---|---|---|---|
| `hidden` | `judgement` | — | `shown` | start popup curve (§2.2) |
| `shown` | `judgement` | — | `shown` | **restart from current scale** — never queue; newest judgement replaces |
| `shown` | `transition_complete` | — | `fading` | fade-out tail of the curve |
| `fading` | `transition_complete` | — | `hidden` | — |

Guards: at most **8 concurrent popups**; when exceeded the oldest is moved to
`hidden` immediately. Reduced motion (§6): popup appears at final scale for
40% of the duration, then removed — no scale/fade interpolation. Judgement
popups are **non-gating**: they never delay input handling or the next
judgement (G1).

### 4.4 Combo milestone burst machine

States: `idle`, `armed`, `bursting`, `cooldown`. Events: `combo_changed(n)`,
`combo_broken`, `transition_complete`.

| From | Event | Guard | To | Action |
|---|---|---|---|---|
| `idle`/`armed` | `combo_changed(n)` | `n ∈ milestones` (config list, default `[100, 250, 500, 1000]`) | `bursting` | start burst curve; play burst feedback (audio per skin contract, chrome flash per §6 flash suppression) |
| `bursting` | `transition_complete` | — | `cooldown` | — |
| `cooldown` | `transition_complete` | — | `armed` | cooldown ≥200 ms prevents retrigger overlap |
| any | `combo_broken` | — | `idle` | cancel armed/bursting state |

Guard: bursts never stack — a milestone reached during `bursting` is ignored
until `armed` again.

### 4.5 Cursor press/release machine

States: `released`, `pressing`, `pressed`, `releasing`. Events:
`pointer_down`, `pointer_up`, `transition_complete`.

| From | Event | Guard | To | Action |
|---|---|---|---|---|
| `released` | `pointer_down` | — | `pressing` | **input handled immediately**; press curve starts (scale 1.0→0.9, §2.2) |
| `pressing` | `transition_complete` | — | `pressed` | — |
| `pressing`/`pressed` | `pointer_up` | — | `releasing` | release curve from current scale |
| `releasing` | `transition_complete` | — | `released` | — |
| `releasing` | `pointer_down` | — | `pressing` | reverse from current scale |

Guard (G1, accessibility): press **acknowledgement and input handling occur
within one frame even when cursor animations are disabled** (old-skool
default is instant, §2.2) — motion config never delays input.

### 4.6 Skin-switch crossfade machine

States: `stable`, `crossfading`. Events: `skin_changed`, `transition_complete`.

| From | Event | Guard | To | Action |
|---|---|---|---|---|
| `stable` | `skin_changed` | reduced motion = none | `stable` | instant swap, no crossfade |
| `stable` | `skin_changed` | otherwise | `crossfading` | freeze old resolved frame; fade in new via `crossfade` (§2.2) |
| `crossfading` | `skin_changed` | — | `crossfading` | complete current swap instantly, then start new crossfade — never more than 2 layers stacked |
| `crossfading` | `transition_complete` | — | `stable` | — |

Guard (G6, design input UXB §11 [DOCUMENTED]): a skin-switch **request**
received during gameplay or at the results screen is **deferred until return
to song select**, mirroring the documented legacy deferral — but unlike the
legacy behavior, nagoya! shows a **visible pending indicator** (G6) and the
request is never silently dropped. Crossfade applies to **chrome and
resolved skin frames alike**; skin element *animation timing* contracts are
untouched (layer separation, preamble).

---

## 5. Frame-rate independence rules

- **R1 (time-based evaluation).** Every curve is evaluated as
  `f(elapsed_wall_clock / duration)` from the `MotionClock`. No curve
  advances per rendered frame; frame count never appears in any evaluation.
  [PROPOSED]
- **R2 (event timestamps).** State machine transitions are triggered by
  timestamped events, not frame boundaries. [PROPOSED]
- **R3 (behavior across frame rates).** [PROPOSED]

  | Frame rate | Frame time | Effect on motion |
  |---|---|---|
  | 30 FPS | 33.3 ms | Same wall-clock durations; a 90 ms animation spans ~3 frames (coarse sampling, correct duration); press acknowledgement still ≤1 frame (≤33.3 ms) |
  | 60 FPS | 16.7 ms | Reference behavior; 90 ms ≈ 5–6 frames |
  | 144 FPS | 6.9 ms | Same durations, smoother sampling |
  | 960 FPS | 1.04 ms | Same durations; ~86 frames per 90 ms animation; no behavior change vs 60 FPS |

  Judgement windows, hit detection, and audio scheduling are **not** part of
  the motion system and are unaffected by any rule here (SBS REQ-TI-01/02).
- **R4 (inactive-window policy — pause, not slowdown).** On focus loss the
  `MotionClock` pauses (animations freeze mid-flight) and gameplay
  auto-pauses per SBS REQ-IN-05; on focus regain, animations resume or
  complete instantly per config (`resume_on_focus`). nagoya! deliberately
  does **not** implement the legacy 30 FPS inactive cap (UXB §4.2
  [DOCUMENTED]) as a slowdown mode; SBS REQ-TI-03 records the requirement.
  [PROPOSED]
- **R5 (limiter interaction).** The frame limiter affects sampling smoothness
  only, never motion semantics or durations. Uncapped modes carry an explicit
  latency/thermal warning in settings (design input: SBS §4.2 [DOCUMENTED]
  wiki rationale). [PROPOSED]
- **R6 (determinism).** Given an identical (event log, config, profile)
  triple, the emitted draw-command stream is byte-identical at every frame
  rate — this is what makes §9 headless tests meaningful. [PROPOSED]

---

## 6. Accessibility settings

Mapping to guidance is **[ESTABLISHED]**; the nagoya! implementation of each
setting is **[PROPOSED]**. UXP §14 proposed the accessibility feature set;
this section specifies the *motion* half of it precisely.

| Setting | Values / behavior [PROPOSED] | Guidance mapping [ESTABLISHED] |
|---|---|---|
| `reduced_motion` | `full` (default): all curves as configured. `reduced`: all durations ×0.4, overshoot curves (`settle`) replaced by monotonic `snap-out`, `step-retro` step count halved. `none`: instant state changes, zero interpolation, crossfades become cuts | WCAG 2.1 SC 2.3.3 *Animation from Interactions* (AAA); gameaccessibilityguidelines.com "reduce motion"; UXP §14 |
| `flash_suppression` | `true` (default): caps luminance delta rate of any full-screen effect; combo bursts and section effects render without additive full-screen flashes; fail/section-pass flashes replaced by static tint | WCAG 2.1 SC 2.3.1 *Three Flashes or Below Threshold*; photosensitive-epilepsy guidance in gameaccessibilityguidelines.com |
| `animation_speed` | multiplier `0.5–2.0` (default `1.0`) applied to all §2.2 durations. **Never** affects gameplay timing, judgement windows, or audio (motion only) | gameaccessibilityguidelines.com motor/cognitive guidance (adjustable speed); UXP §14 game-speed row (scores flagged at non-1× — that concern applies to *gameplay* speed, not chrome motion) |
| `categories` | per-category toggles: `screen_transitions`, `overlays`, `judgement_popups`, `combo_bursts`, `cursor_feedback`, `skin_crossfade`, `background_motion` (parallax/slideshow). A disabled category renders instant state changes | WCAG 2.1 SC 2.2.2 *Pause, Stop, Hide* for looping/background motion; per-category control per gameaccessibilityguidelines.com |
| `background_motion_pausable` | any looping background motion (menu slideshow, parallax) can be paused via a single visible control | WCAG 2.1 SC 2.2.2 *Pause, Stop, Hide* |

All settings persist (§8), are per-profile overridable, and are exposed in
the settings search (UXP §10). Reduced-motion substitutions are defined per
state machine in §4 (e.g. §4.3 popup rule, §4.6 instant swap).

---

## 7. Two frontend profiles, one motion core

Design input: `implementation-roadmap.md` already establishes the two
presentation styles (old-skool + modern) over shared gameplay
infrastructure; this section defines their **motion** difference only.

| Aspect | `nagoya! old-skool` | `nagoya! modern` |
|---|---|---|
| Interaction model | Compact, traditional rhythm-game UX: fast, keyboard-first, minimal chrome | Contemporary UX: softer feedback, richer transitions (UXP layouts) |
| Curve set | `step-retro`, `snap-out`, instant cursor press | `snap-out`, `glide-out`, `settle`, `crossfade` |
| Screen transitions | Stepped, 80–100 ms | Ease-out, 90–120 ms |
| Overlays | 70–90 ms `snap-out` | 100–140 ms `glide-out` |
| Judgement popups | 200 ms `snap-out`, no overshoot | 450 ms `settle` with bounded overshoot |
| Combo bursts | 300 ms stepped | 450 ms spring |
| Skin switch | 120 ms crossfade | 250 ms crossfade |
| Default reduced motion | `reduced` recommended for competitive play | `full` default |

**Shared-core guarantee [PROPOSED]:** both profiles share the skin package
loader, resource resolver, gameplay engine, audio engine, and compatibility
tests. The motion system and legacy skin compatibility are **separate
layers**: legacy skin element animations are data-driven from the skin
package through the shared resolver (frame enumeration and durations per the
documented format contract); frontend chrome motion is nagoya-original and
per-profile. Neither layer can alter the other's timing contracts.

```text
nagoya! client
│
├── shared core (identical in both profiles)
│   ├── skin package loader        (.osk/dir import, skin.ini parse, validation)
│   ├── resource resolver          (provider chain: beatmap → user → default;
│   │                               SD/HD, animations, samples)
│   ├── gameplay engine            (judgement, timing, object lifecycle)
│   ├── audio engine               (hitsound scheduling, sample banks, mixer)
│   └── compatibility tests        (F00–F11 fixture families, conformance
│                                   traces, golden window tables)
│
├── per-profile presentation
│   ├── frontend profile           (old-skool | modern)
│   │   └── selects curve assignments + durations (§2.2) and chrome styling
│   ├── motion system             (this document: MotionCore §3, curves §2,
│   │                               state machines §4, frame-rate rules §5,
│   │                               accessibility §6, config §8)
│   └── screen chrome             (nagoya-original menus, overlays, HUD
│                                   frames — no proprietary compositions)
│
└── legacy skin element animations (data-driven from the skin package)
    └── resolved by the shared resource resolver; timing contracts per
        skinning.md / skin-compatibility.md; NOT part of chrome motion and
        NOT affected by profile curve choice
```

---

## 8. Config schema sketch and persistence

**[PROPOSED]** Rust struct shapes (illustrative, not final):

```rust
/// Resolved motion configuration for one profile.
pub struct MotionConfig {
    pub profile: FrontendProfile,            // OldSkool | Modern
    pub speed_multiplier: f32,               // 0.5..=2.0, default 1.0
    pub reduced_motion: ReducedMotion,       // Full | Reduced | None
    pub flash_suppression: bool,             // default true
    pub resume_on_focus: ResumeOnFocus,      // Resume | CompleteInstantly
    pub categories: CategoryToggles,
    pub curve_overrides: BTreeMap<MotionCategory, CurveAssignment>,
    pub combo_milestones: Vec<u32>,          // default [100, 250, 500, 1000]
}

pub struct CategoryToggles {
    pub screen_transitions: bool,
    pub overlays: bool,
    pub judgement_popups: bool,
    pub combo_bursts: bool,
    pub cursor_feedback: bool,
    pub skin_crossfade: bool,
    pub background_motion: bool,
}

pub struct CurveAssignment {
    pub curve: CurveId,                      // SnapOut | GlideOut | Settle | StepRetro | Crossfade
    pub duration_ms: u32,
    pub step_count: Option<u8>,              // StepRetro only, 2..=12
}

pub enum MotionCategory {
    ScreenEnter, ScreenExit, OverlayOpen, OverlayClose,
    JudgementPopup, ComboBurst, CursorPress, CursorRelease,
    SkinCrossfade, ValueChange,
}
```

**Persistence [PROPOSED]:**

- Stored as TOML at `motion.toml` in the client config directory; schema
  versioned (`schema = 1`); unknown keys preserved with a warning on load
  (forward-compat posture mirroring the skin.ini parser's tolerance).
- The file stores **deltas from code defaults only**; defaults ship in the
  binary so a missing file yields a fully defined configuration.
- Per-profile overrides live under `[profile.old_skool]` / `[profile.modern]`
  tables; the shared settings (`speed_multiplier`, `reduced_motion`,
  `flash_suppression`, `categories`) live at the top level and apply to both
  profiles unless overridden.
- Writes are **atomic** (temp file + rename) with integrity detection and
  backup rotation — SBS REQ-ST-01; the anti-example is the legacy client's
  truncated-config re-update loops (UXB §8 [OBSERVED] via SBS §5.5).
- Changes apply live: the `ConfigView` in the MotionCore (§3) is swapped
  atomically; in-flight animations keep their original assignment until
  completion (no mid-animation curve switching).

---

## 9. Verification plan

### 9.1 Headless deterministic tests (nagoya-client-render style)

The motion core takes an injectable `MotionClock` (§3). Tests drive
**command-sequence scripts** — ordered, timestamped event lists — and assert
the **exact emitted draw-command stream**, in the style of
`nagoya-client-render`'s `RecordingRenderer`/`snapshot_to_commands`
deterministic mapping and `nagoya-client-skin`'s F00–F11 exact-trace
conformance tests. [PROPOSED] test families:

| Family | What is asserted |
|---|---|
| MT-01 curve math | Golden values: `f(0)=0`, `f(1)=1` for all curves; monotonicity for `snap-out`/`glide-out`/`crossfade`/`step-retro`; `settle` overshoot bounded ≤10% and clamped by 450 ms; `step-retro` output only ever takes the `N+1` quantized values |
| MT-02 frame-rate invariance | The same event log evaluated at simulated 30/60/144/960 FPS produces **byte-identical** command streams with identical wall-clock timestamps (R3/R6) |
| MT-03 interruption guards | Navigation input at 25/50/75% progress through enter/exit reverses from current `p` with duration scaled by `1−p`/`p`; newest intent wins; zero dropped inputs across a 1000-event fuzz log |
| MT-04 overlay stacking | `Esc` closes topmost only; open-during-close reverses from current `p`; stack depth bounded |
| MT-05 popup/burst bounds | ≤8 concurrent popups (oldest evicted); burst cooldown ≥200 ms enforced; combo_broken cancels armed state; restart-from-current-scale on rapid judgements |
| MT-06 cursor acknowledgement | Press input handled within one simulated frame at every frame rate, with cursor animation enabled, disabled, and reduced-motion |
| MT-07 skin crossfade | Instant swap under reduced motion; ≤2 layers stacked under rapid switches; deferred-during-gameplay request produces a pending indicator and executes on return to song select |
| MT-08 accessibility substitution | Each reduced-motion level produces the §6-specified substitutions (durations ×0.4, monotonic replacement, instant categories); flash suppression caps asserted luminance deltas |
| MT-09 config persistence | Round-trip: write → read yields identical `MotionConfig`; corrupt file detected and recovered from backup; unknown keys preserved with warning; atomic-write kill-during-write simulation leaves a valid file (REQ-ST-01) |
| MT-10 profile switching | Switching profile mid-session swaps curve assignments without disturbing in-flight animations; shared-core state (resolver, gameplay) untouched |

### 9.2 Lab verification

- **nagoya! side:** apply UXB procedures M7/M8 (transition timing and
  interruption; time-base verification) to nagoya! builds — high-speed camera
  (≥240 FPS) input-to-photon measurement for press acknowledgement (target
  ≤1 frame) and transition durations (targets: ≤150 ms modern, ≤100 ms
  old-skool screen changes). Record in `docs/verification/`.
- **Legacy comparison:** where lawful and useful, run the same procedures
  against the stable client on the macOS lab host (ADR-0012) to characterize
  the legacy behavior UXB marks UNKNOWN — results inform compat profiles but
  never gate nagoya!'s original design.
- **Accessibility audit:** verify each §6 setting against its mapped WCAG /
  game-accessibility criterion with a checklist run per release.

### 9.3 Acceptance thresholds [PROPOSED]

| Metric | Threshold |
|---|---|
| Input acknowledgement (press/hover) | ≤1 frame at any frame rate ≥30 FPS |
| Screen transition duration | ≤150 ms (modern), ≤100 ms (old-skool) |
| Dropped navigation inputs in MT-03 fuzz | 0 |
| Command-stream equality across 30/60/144/960 FPS | byte-identical |
| `settle` overshoot | ≤10%, settled by 450 ms |
| Config write atomicity | kill-during-write never yields a corrupt active config |

---

## 10. Relationship to other documents

- [ux-behavior.md](ux-behavior.md) — evidence base for the design goals
  (G1–G6 derivations) and the lab procedures (M7–M14) reused in §9.2.
- [stable-behavioral-study.md](stable-behavioral-study.md) — REQ-IN-05,
  REQ-TI-03, REQ-UX-07, REQ-ST-01/04 requirements referenced throughout;
  procedures M1–M6 style extended by UXB M7–M14.
- [ux-principles.md](ux-principles.md) — screen layouts, interaction models,
  and the broader accessibility feature set (§14); this document specifies
  only motion.
- [implementation-roadmap.md](implementation-roadmap.md) — establishes the
  two presentation profiles over shared infrastructure (§7 design input).
- [skinning.md](skinning.md) / [skin-compatibility.md](skin-compatibility.md)
  — the legacy skin animation timing contracts that the layer separation
  (preamble, §7) protects.

**Honesty statement:** all curves, state machines, durations, config shapes,
and thresholds in this document are original proposals ([PROPOSED]); no
proprietary animation implementation, state name, or screen composition was
copied or reverse-engineered. Legacy-client facts appear only as cited
evidence in design-goal derivations, with their evidence labels preserved.

---

## 11. Phase II motion-quality refinement (2026-12-21)

This section turns the Phase II motion-quality questions into explicit,
testable contracts. All items remain **[PROPOSED]** original Nagoya
design unless marked otherwise; they refine, and do not replace, §1–§10.

### 11.1 Curve quality properties

| Property | Requirement | Verification |
|---|---|---|
| Easing continuity | `snap-out`, `glide-out`, `crossfade`, `step-retro` are continuous on `[0,1]` with `f(0)=0`, `f(1)=1`; `settle` is continuous and bounded. | Golden math tests at 0/0.25/0.5/0.75/1; monotonicity checks; derivative sign checks. |
| Acceleration/deceleration | Ease-out curves decelerate monotonically (second derivative ≤0 for `snap-out`/`glide-out`); `settle` overshoot ≤10% and clamp by 450 ms; `step-retro` has deliberate discontinuities only at step boundaries. | Sampled derivative/overshoot bounds; no unintended overshoot in monotonic curves. |
| Duration bounds | Chrome transitions that gate navigation ≤150 ms modern / ≤100 ms old-skool; non-gating judgement/combo feedback may exceed but never blocks input. | State-machine event timestamps + duration table assertions. |
| Continuity under retarget | A retargeted/reversed animation starts from current visual value `p`, never resets to 0; duration scales with remaining distance (`1−p` or `p`). | MT-03 interruption tests at 25/50/75%. |
| Interruptibility | Every navigation/overlay/popup/burst machine accepts the interrupting event at any progress and emits no visual jump; press acknowledgement is always immediate. | Property test over random progress + event order; MT-06. |
| Cancellation | Cancelling a transition/overlay/burst emits no stale completion event and releases its resources; a cancelled judgement popup does not reappear. | Event-log assertions: no completion after cancel; bounded active animations. |
| Concurrent animations | Bounded per category (popups ≤8, crossfade ≤2 layers, one transition per screen, one open/close per overlay instance); bursts never stack; oldest popup evicted deterministically. | MT-05/MT-07 bounds. |
| Retargeting/coalescing | Rapid repeated navigation/selection requests coalesce to newest intent; stale requests do not queue or replay; deferred actions coalesce with visible pending token. | MT-03/MT-07 fuzz logs (1000 events). |
| Inconsistent frame timing | Curves are evaluated from wall-clock elapsed time, never per-frame increments; a long frame jump advances directly to the correct `f(t)` without replaying intermediate steps; focus loss freezes clock and resume policy is explicit. | MT-02 with jittered frame schedules (30/60/144/960 Hz + random 0–100 ms jitter); command stream identical for identical event log/time. |

### 11.2 Timing and refresh-rate behavior

- **Time-base only:** frame count never appears in any curve evaluation
  or state transition; identical event logs at 30/60/120/144/240/960 Hz
  produce identical wall-clock command streams (MT-02).
- **Sub-frame accuracy:** event timestamps (not frame boundaries) drive
  transitions; a 1 ms input is not quantized to the next frame for
  judgement or press acknowledgement (see `interaction-feedback.md`).
- **Long-frame policy:** if a frame takes >2× the target interval, the
  motion clock still reports true elapsed time; animations skip to the
  correct phase; no catch-up loop and no speed-up over subsequent frames.
- **Focus policy:** on focus loss the motion clock pauses and gameplay
  auto-pauses; on focus regain, `resume_on_focus = resume` continues from
  the frozen phase; `complete` jumps to completion; no 30 FPS slowdown
  mode (G4/R4).
- **Reduced motion / accessibility:** substitutions in §6 apply to
  curves, durations and categories; they never alter gameplay timing,
  audio sync or skin element timing classes (layer separation §7).
- **Refresh-rate targets:** 60/120/144/240 Hz budgets and measurement
  procedures are in `perceptual-performance.md`; motion targets are
  ≤1-frame acknowledgement and ≤150 ms gating transitions independent of
  refresh rate.

### 11.3 Additional deterministic test families

| Family | Assertion |
|---|---|
| MT-11 inconsistent frame timing | Jittered/irregular frame schedules with identical event timestamps yield identical wall-clock command streams; long-frame jump lands at true `f(t)`; no catch-up burst. |
| MT-12 retarget/cancel/concurrency fuzz | Random interruption/cancel/retarget/concurrent burst sequences keep bounded layers/popups, no stale completions, no visual jumps, and no dropped navigation input. |

These extend MT-01…MT-10 in §9.1. No motion implementation exists yet
(GAP-I01); all results are **NOT MEASURED** until `MotionCore` is
implemented.
