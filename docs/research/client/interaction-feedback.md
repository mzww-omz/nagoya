# Input and interaction feedback specification (Phase II)

Status: research specification and original Nagoya design, 2026-12-21.
This document specifies how the nagoya! client turns input into immediate,
coherent feedback across gameplay, menus, song selection, overlays and
error/loading states. It is **original design** ([PROPOSED]) informed by
the evidence in `input.md`, `ux-behavior.md`, `stable-behavioral-study.md`
and `motion-system.md`; it does not reproduce another client's UI,
animation choreography or proprietary screen design.

## 0. Evidence labels

| Label | Meaning |
|---|---|
| **DOCUMENTED** | Public osu! wiki / pinned references (`ux-behavior.md`). |
| **REFERENCE** | Pinned lazer behavior (`ux-behavior.md`, `input.md`). |
| **OBSERVED** | Existing actual-client evidence in `docs/verification/`. |
| **MEASURED** | Headless Nagoya benchmark on a stated host (`perceptual-performance.md`). |
| **NAGOYA-INSPECTED** | Audited Nagoya implementation (`crates/nagoya-client-input`, `render`, `audio`, `gameplay`). |
| **PROPOSED** | Original Nagoya requirement or design. |
| **UNKNOWN / NOT MEASURED** | No evidence yet; procedure is defined. |

Host-specific macOS/Wine observations are never generalized to Windows;
readable reverse-engineered binary evidence is the source of truth for
closed-client facts where available (ADR-0017).

## 1. Principles

1. **Every input is acknowledged within one frame** at any refresh rate
   ≥30 Hz (target ≤1 frame; at 60 Hz ≤16.7 ms, at 144 Hz ≤6.9 ms).
   Acknowledgement is a state/feedback event, not necessarily completion
   of an animation.
2. **Feedback never gates input handling.** Motion, audio, transition or
   loading states may continue asynchronously; they never delay the
   acceptance of the next input.
3. **Event timestamps, not frame snapshots, judge gameplay.** Gameplay
   input is timestamped at the source where available; receipt timestamps
   are flagged when not; key state is edge-transition based, never polled
   once per frame.
4. **Newest intent wins.** Interrupted navigation/selection uses the
   newest intent, reverses from current visual progress, and never drops
   or queues stale navigation inputs silently.
5. **Defer, don't drop.** Actions that cannot execute in the current
   context (e.g. skin reload during gameplay) are deferred with a
   visible pending indicator and execute at a defined boundary.
6. **Honest states.** Loading, pending, blocked, offline and error states
   are explicit typed states with visible feedback and recovery action.
7. **Keyboard-first, pointer-equivalent.** Every action is reachable by
   keyboard with discoverable shortcuts; pointer hover/focus gives the
   same semantic target and never a different action.
8. **Accessibility by construction.** Reduced motion, flash suppression,
   audio toggles, rebindable keys, focus visibility and non-audio cues
   are part of the feedback contract (`motion-system.md` §6).

## 2. Input pipeline contract

```text
OS backend (future: Raw Input / evdev / CGEventTap)
  │  source timestamp (or receipt time flagged), sequence, uncertainty
  ▼
nagoya-client-input::InputQueue  (bounded 4096; overflow never silent)
  │  batch drain per event-loop turn (bounded max per turn)
  ▼
InteractionRouter  (PROPOSED, pure state machine)
  ├── gameplay route: submit event to gameplay Session at mapped time
  ├── UI route: focus → hover → press/release → click/activate
  └── global route: focus loss, volume, screenshot, pause, skin reload
  ▼
FeedbackSink  (visual state, motion trigger, audio cue, telemetry)
```

### 2.1 Rules

| ID | Rule | Evidence |
|---|---|---|
| IF-01 | Input events carry source timestamp, receipt timestamp, clock source and uncertainty; receipt is never labelled device timestamp. | NAGOYA-INSPECTED `nagoya-client-input`; PROPOSED |
| IF-02 | Queue is bounded (default 4096); overflow returns the event, sets an overflow flag and counts drops; ranked gameplay treats overflow as session invalidation rather than silent loss. | NAGOYA-INSPECTED; PROPOSED |
| IF-03 | Keyboard auto-repeat is filtered at the OS backend; UI navigation may use repeat with an explicit repeat delay/rate policy separate from physical key edges. | REFERENCE `RulesetInputManager.HandleRepeats`; PROPOSED |
| IF-04 | Focus loss immediately transitions gameplay to auto-pause, resets held-key state, freezes motion clock and stops/fades looping ambient audio; focus regain never synthesizes a press from a still-held physical key. | DOCUMENTED/OBSERVED `ux-behavior.md`; PROPOSED |
| IF-05 | Rapid sequential inputs are processed in source order; UI activation is edge-triggered on press or release consistently, never both; double-activation from one physical press is forbidden. | PROPOSED |
| IF-06 | A single event-loop turn drains at most a bounded batch (e.g. 256) and yields; a flood cannot starve rendering/audio. | PROPOSED |
| IF-07 | Input handling and feedback dispatch are pure functions of (event log, UI state, config) for headless determinism. | PROPOSED; mirrors `motion-system.md` G7 |

### 2.2 Dispatch budget

| Stage | Budget [PROPOSED] | Current measured headless cost |
|---|---|---|
| Queue push/pop | ≤100 ns/event | 5.7–6.0 ns/event (MEASURED Apple M5 release; `perceptual-performance.md`) |
| Batch drain 64 | ≤200 ns/event | 7.0–8.6 ns/event (MEASURED) |
| Interaction state transition | ≤1 µs/event | NOT MEASURED (not implemented) |
| Feedback event emit | ≤5 µs/event | NOT MEASURED (not implemented) |
| Input-to-visual acknowledgement | ≤1 frame | NOT MEASURED end-to-end (no OS/render backend) |
| Input-to-audio onset | ≤1 frame + backend latency | NOT MEASURED (no audio backend) |

These are targets, not achieved end-to-end claims. The input queue is
cheap relative to frame budgets; the risk lies in blocking work
(allocation, decode, I/O, lock contention) on the event/render thread.

## 3. Feedback taxonomy and timing

Every interaction emits a typed feedback record so headless tests can
assert behaviour without pixels.

```text
FeedbackEvent {
  source: InputEventId,
  target: UiTargetId,
  kind: Hover | Press | Release | Activate | Cancel | Focus | Blur |
        SelectionChange | DeferredAccepted | Error | LoadStart | LoadEnd,
  visual: VisualFeedback,   // state token + optional motion trigger
  audio: Option<AudioCue>,  // logical sound id resolved via skin/default
  pending: Option<PendingToken>,
}
```

| Interaction | Immediate feedback (≤1 frame) | Follow-through | Audio | Interruptibility |
|---|---|---|---|---|
| Pointer hover on button/list item | Hover state / highlight | optional short transition | hover cue (toggleable) | immediate; leaving cancels |
| Press (mouse/button) | Pressed state (scale/tint token) | release/activate on release | press/confirm cue | release outside cancels |
| Keyboard navigation focus | Focus ring/selection state | smooth scroll only if needed | optional nav cue | newest focus wins |
| Selection change (song/difficulty) | New selection highlight | panel content update; no blocking load | selection cue | rapid changes coalesce; last selected wins |
| Screen transition | Target state entered; old state frozen | motion per `motion-system.md` | optional transition cue | navigation reverses from current progress |
| Back / Esc | Topmost overlay closes or screen exits | stack pop | back cue | closes topmost first |
| Modal open | Focus trapped in modal; background inert | appear motion | modal cue | Esc closes topmost; explicit confirm required for destructive actions |
| Deferred action (e.g. skin reload) | Pending indicator visible | executes at boundary | pending/complete cue | repeated requests coalesce |
| Loading start | Skeleton/progress or honest busy state | completes or errors | optional | navigation not blocked unless explicitly modal |
| Error | Explicit message + recovery action | retry/back | error cue (non-startling) | dismissible where safe |

Rules:
- Hover alone never activates; activation requires an explicit press or
  keyboard confirm.
- Press feedback is emitted before any animation starts; disabled
  controls still acknowledge press with a disabled state and do not
  activate.
- Audio cues respect master/effect/voice toggles and focus loss; a cue
  never blocks visual feedback.
- Feedback for a stale target (e.g. item removed while hovered) is
  cancelled; no ghost activation.

## 4. Navigation and interaction contracts

### 4.1 Song library browsing

| Behaviour | Contract [PROPOSED] |
|---|---|
| Type-to-search | Printable keys focus search; query applied with a short debounce (≤100 ms) or immediately for small libraries; query state is explicit and clearable. |
| Filtering/sorting | Filtering is pure over the library model; repeated keystrokes coalesce; list keeps selection if still present, otherwise selects nearest visible item deterministically. |
| Scrolling | Wheel/drag/keyboard scrolling uses bounded velocity; kinetic scroll decays monotonically; keyboard focus scrolls minimally to reveal item; large libraries use virtualized rows. |
| Rapid input | Holding navigation repeats at configured rate; newest navigation intent wins; no input backlog replay after a slow frame. |
| Selection changes | Selecting a difficulty updates details without blocking audio/threads; audio preview switch is debounced/cancelled cleanly. |
| Empty/error states | No results and library-load failure are distinct explicit states with recovery action. |
| Context preservation | Search, sort/group, scroll and selection survive main menu/options/gameplay round-trips; explicit reset exists. |

### 4.2 Screen transitions and back navigation

- Screen stack is explicit (`ScreenId`, `OverlayStack`); `Esc`/Back pops
  the topmost overlay, then exits the screen, then reaches the exit
  prompt at root.
- Navigation during a transition is accepted; the newest destination
  wins; reversal starts from current progress (see `motion-system.md`
  §4.1).
- Loading a destination never blocks the event loop; a loading state is
  shown if content is not ready, and back navigation cancels the pending
  load where safe.
- Focus restoration on back returns to the invoking control.

### 4.3 Modal interactions

- Modals trap keyboard focus, mark the background inert to input, and
  restore focus on close.
- Destructive actions require explicit confirm/cancel; default focus is
  the safe action.
- Esc closes only if the modal is cancellable; hard blocking states are
  acknowledged explicitly through normal UI (never bypassed).
- Repeated open/close inputs are handled by the overlay motion machine;
  stacking is bounded.

### 4.4 Loading and error states

| State | Required surface |
|---|---|
| Startup/loading | Typed progress state; modal-blocked states explicit; no fake readiness. |
| Library/beatmap load | Non-blocking busy state; cancel/back possible; timeout/failure explicit with retry. |
| Audio device unavailable | Explicit degraded state; visual gameplay still runs; no crash/silent hang. |
| Skin import/validation | Structured diagnostics summary; warnings vs security errors; package remains usable if warnings only. |
| Network/offline | Offline/guest indicator; local features continue; online-only actions visibly disabled with reason. |
| Score submit failure | Explicit failure message and retry/offline handling; never fake success. |

## 5. Keyboard and pointer interaction matrix

| Action | Keyboard | Pointer | Notes |
|---|---|---|---|
| Navigate lists/controls | Arrows / Tab / Shift+Tab | hover + click | Focus visible; hover does not steal keyboard focus |
| Activate | Enter / Space | click | Consistent activation edge |
| Back/cancel | Esc / Backspace where appropriate | back button | Topmost-first |
| Search | Type-to-search / `/` focus | click search field | Clear shortcut |
| Pause (gameplay) | Esc | pause button if visible | Auto-pause on focus loss |
| Retry | Configurable key; optional hold-confirm | results/pause button | Actionable ≤150 ms |
| Skip intro | Space | — | Configurable auto-skip |
| Volume | Master/effect/music hotkeys | overlay if available | Visible/dismissible feedback |
| Skin reload | `Ctrl+Alt+Shift+S` (compatibility shortcut) | settings action | Deferred with pending indicator |
| Accessibility | Rebindable actions; reduced motion toggle | same | 100% keyboard reachability target |

## 6. Interaction test matrix (headless, deterministic)

| ID | Scenario | Assertion |
|---|---|---|
| IT-01 | Press/release single control | Exactly one Activate feedback; press feedback within same turn; no double activate |
| IT-02 | Release outside after press | Cancel feedback; no activation |
| IT-03 | Rapid 1000 navigation events | No dropped input; newest intent wins; bounded per-turn drain; no backlog |
| IT-04 | Navigation at 25/50/75% transition | Reversal from current progress; target newest; state consistent |
| IT-05 | Focus loss during held key | Auto-pause + key reset; focus regain emits no synthetic press |
| IT-06 | Key repeat | Repeat filtered/configured separately from physical edges; no duplicate activation |
| IT-07 | Deferred action request | Pending indicator emitted; executes at boundary; repeated requests coalesce |
| IT-08 | Modal stack Esc ordering | Topmost closes; background inert; focus restored |
| IT-09 | Library filter rapid typing | Coalesced pure filter; deterministic selection; no blocking |
| IT-10 | Error/loading transitions | Explicit typed states; recovery path; no silent swallow |

Status: IT-01/03/05 partially covered by `nagoya-client-input` and
`nagoya-client-gameplay` event-timestamp tests; InteractionRouter and
feedback states are **NOT IMPLEMENTED** (GAP-I02). Actual-client
interaction timing (M7/M8) remains **NOT TESTED** (see
`ux-behavior.md` §12 and `skin-behavioral-tests.md` §4.2).

## 7. Implementation gaps and priorities

See `skin-implementation-gap-analysis.md` GAP-I02 and GAP-I03:

- P1: implement `InteractionRouter`/feedback event model over the
  existing input queue; headless IT tests; focus/repeat contracts.
- P1: instrument input-to-feedback timestamps and per-turn drain cost;
  expose telemetry overlay (event rate, queue depth, dropped count,
  timestamp source).
- P2: OS backends (Raw Input/evdev/CGEventTap) with source timestamps;
  key-repeat policy; tablet mapping; audio backend cue wiring.
- P3: configurable shortcut editor/cheat-sheet overlay.
