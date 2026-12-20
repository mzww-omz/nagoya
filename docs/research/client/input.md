# Input research

Investigation of input handling requirements for a responsive rhythm
game client: raw and relative mouse input, keyboard latency, tablet
input, coordinate transformation, focus handling, high-polling-rate
devices, OS differences, and timestamp precision. Identifies
opportunities for reusable Rust libraries within the Nagoya ecosystem.

Evidence labels: **[OBSERVED-PUB]** public documentation, **[OBSERVED-REF]**
pinned reference behavior, **[ESTABLISHED]** standard practice,
**[PROPOSED]** original Nagoya design, **[UNVERIFIED]** a platform claim
still requiring primary OS documentation or hardware measurement.

> **Evidence correction:** platform timestamp precision, clock-domain, and
> latency statements in sections 1–2 and 6–8 are not validated measurements.
> Treat the affected tables as research hypotheses until each row is tied to
> primary OS documentation and a reproducible host test. Input events must
> record both source and receipt timestamps; audio remains a separate clock
> domain requiring correlation (see `audio-timing.md` and
> `gameplay-engine.md`).

---

## 1. Raw and relative mouse input

### Why raw input matters for rhythm games

**[ESTABLISHED]** Rhythm games with mouse-based aiming (osu!standard,
osu!catch) require pixel-precise cursor positioning. OS-level mouse
processing introduces three problems:

1. **Mouse acceleration** — OS pointer ballistics alter the
   relationship between physical movement and on-screen distance,
   making muscle memory inconsistent.
2. **Pointer speed scaling** — OS sensitivity settings multiply raw
   counts, reducing effective resolution.
3. **Event coalescing** — OS may merge multiple hardware reports into
   one event, losing intermediate positions.

**[UNVERIFIED]** Raw input can bypass some legacy OS pointer processing;
the exact path and timestamp behavior are platform-dependent:

- **Windows**: Raw Input API (`RegisterRawInputDevices`, `WM_INPUT`)
  delivers unprocessed HID data. The `RIDEV_NOLEGACY` flag suppresses
  legacy `WM_MOUSEMOVE` generation, which is critical at high polling
  rates — without it, each mouse report generates **both** `WM_INPUT`
  and `WM_MOUSEMOVE`, doubling message queue pressure (PH3 Blog,
  "Things you really should know about Windows Input"; Microsoft Learn,
  "Using Raw Input").
- **Linux**: evdev interface (`/dev/input/event*`) provides direct
  kernel-level device access with no userspace processing. The `evdev`
  Xorg driver is preferred over `libinput` for gaming (libinput applies
  pointer acceleration by default).
- **macOS**: No direct raw input API. `CGEventTap` provides the lowest
  latency access to HID events, but macOS always applies some level of
  event processing. Hardware events are timestamped with
  `mach_absolute_time` ticks; synthetic events use nanoseconds — this
  inconsistency must be handled (Apple Developer Documentation,
  `CGEventTimestamp`).

### Proposed raw input abstraction

**[PROPOSED]** Crate: `nagoya-input-raw`

```rust
pub struct RawMouseEvent {
    /// Source timestamp converted to nanoseconds, or receipt time if unavailable.
    pub timestamp_ns: u64,
    /// Origin and estimated quality of `timestamp_ns`.
    pub timestamp_source: TimestampSource,
    /// Relative movement in raw device counts (not pixels).
    pub delta_x: i32,
    pub delta_y: i32,
    /// Button state changes in this report.
    pub buttons: ButtonState,
    /// Source device identifier (for multi-device setups).
    pub device_id: u64,
}

pub trait RawInputSource: Send {
    /// Drain all pending events. Returns up to `max` events.
    fn poll_events(&mut self, max: usize) -> Vec<RawMouseEvent>;
    /// The monotonic clock used for timestamps.
    fn clock(&self) -> &dyn MonotonicClock;
}

#[cfg(target_os = "windows")]
pub struct WindowsRawInput { /* RIDEV_NOLEGACY, GetRawInputBuffer */ }

#[cfg(target_os = "linux")]
pub struct LinuxEvdev { /* /dev/input/event*, EVIOCSCLOCKID */ }

#[cfg(target_os = "macos")]
pub struct MacOSCGEventTap { /* CGEventTap, mach_absolute_time */ }
```

**Key design decisions:**

- **Batch draining**: on Windows, use `GetRawInputBuffer` to drain all
  queued events at once rather than processing one `WM_INPUT` per
  message. On Linux, read all available `input_event` structs per
  `read()` call. This minimizes context switches at 8000 Hz polling.
- **Timestamp provenance**: where the OS provides a trustworthy source
  timestamp, preserve and convert it; otherwise use event-loop receipt time
  and flag its lower quality. Judgement consumes the explicitly correlated
  event time, not an assumed hardware timestamp.
- **Relative counts, not pixels**: raw deltas are in device counts.
  The coordinate transformation layer (section 4) converts to screen
  pixels using the player's sensitivity setting.

---

## 2. Keyboard event latency

### Event path model — planning ranges, not measurements

**[PROPOSED]** Keyboard input can travel through this path; the numeric
ranges below are budgeting hypotheses, not measured host results:

```text
Key press → USB HID report → OS keyboard driver → OS event queue
    → application event loop → game input queue → update step → judgement
```

Each stage can add latency:

| Stage | Typical latency | Notes |
|---|---|---|
| USB HID report | 1 ms (1000 Hz) – 8 ms (125 Hz) | Keyboard polling rate |
| OS driver processing | < 1 ms | Usually negligible |
| OS event queue | 0–16 ms | Depends on system load |
| Application event loop | 0–8 ms | Depends on frame rate |
| Game input queue | 0–1 ms | Event-driven budgeting hypothesis; measure actual wait |
| **Total** | **1–25 ms** | Varies by system |

### Proposed keyboard handling

**[PROPOSED]** Crate: `nagoya-input` (shared with mouse)

```rust
pub struct KeyEvent {
    pub timestamp_ns: u64,       // source timestamp or flagged receipt time
    pub timestamp_source: TimestampSource,
    pub key: KeyCode,            // Physical key (USB HID usage ID)
    pub state: KeyState,         // Pressed / Released / Repeat
    pub modifiers: Modifiers,
}

pub enum KeyState {
    Pressed,
    Released,
    /// Auto-repeat — ignored for gameplay, used for text input.
    Repeat,
}
```

**Key design decisions:**

- **Physical key codes**: use USB HID usage IDs (via `winit`'s
  `KeyCode` or raw platform codes), not layout-dependent characters.
  The physical position of the key matters for muscle memory, not the
  character it produces.
- **Repeat suppression**: OS key repeat events are filtered out for
  gameplay input. A held key produces exactly one `Pressed` and one
  `Released` event.
- **Timestamp at dispatch**: an available OS event timestamp is preserved
  through the queue with its clock source. If the OS does not provide one,
  event-loop receipt time is used and flagged as lower precision.
- **Simultaneous key handling**: rhythm games often require near-
  simultaneous key presses (e.g. `Z`+`X` for jumps). The input queue
  preserves the relative ordering and timing of all events in a batch.

---

## 3. Tablet input

### Observed platform support

**[OBSERVED]** Drawing tablets (Wacom, Huion, XP-Pen) are used by a
significant portion of osu! players for aiming. Tablet input differs
from mouse input:

- **Absolute positioning**: tablets report absolute X/Y coordinates
  within the tablet's active area, not relative movement.
- **Pressure sensitivity**: 2048–8192 pressure levels.
- **Tilt and rotation**: some tablets report pen tilt and barrel rotation.
- **High report rates**: 133–266 Hz typical (lower than gaming mice).

### Platform API comparison

| Platform | API | Absolute pos | Pressure | Tilt | Notes |
|---|---|---|---|---|---|
| Windows | Windows Ink / WinTab32 | Yes | Yes | Yes | WinTab32 is legacy but widely supported |
| Linux | evdev / libinput | Yes | Yes | Yes | Full support via kernel |
| macOS | CGEventTap / NSDrawTablet | Partial | Undocumented fields | Limited | Pressure via `CGEventGetIntegerValueField` |

### Proposal: tablet mode

**[PROPOSED]** Tablet support in `nagoya-input`:

```rust
pub struct TabletEvent {
    pub timestamp_ns: u64,
    /// Normalized position (0.0–1.0) within the tablet active area.
    pub position: (f64, f64),
    /// Pressure (0.0–1.0).
    pub pressure: f32,
    /// Pen tilt in degrees (x, y).
    pub tilt: Option<(f32, f32)>,
    pub button_state: TabletButtonState,
}

pub struct TabletAreaMapping {
    /// Which portion of the tablet maps to the fullscreen play area.
    pub active_area: (f64, f64, f64, f64), // x, y, width, height (normalized)
    /// Whether to apply rotation.
    pub rotation_degrees: f32,
    /// Whether to mirror the X axis.
    pub mirror_x: bool,
}
```

**Key design decisions:**

- **Area mapping**: players can restrict the tablet's active area to a
  portion of the tablet surface (e.g. mapping a 200×120 mm area to the
  full screen for faster arm movement). This is a standard feature in
  osu! tablet configurations.
- **Rotation**: support 0°/90°/180°/270° rotation for players who
  orient their tablet differently.
- **Pressure curves**: configurable pressure-to-size/opacity curves for
  visual feedback (not gameplay-affecting).
- **Unified cursor**: tablet and mouse input feed into the same cursor
  position state. The last-active device wins; switching is seamless.

---

## 4. Coordinate transformation

### The transformation pipeline

**[ESTABLISHED]** Raw input device coordinates must be transformed
through several stages to reach the game's playfield coordinate space:

```text
Raw device counts
    │  × sensitivity multiplier
    ▼
Screen pixels (relative accumulation for mouse, absolute for tablet)
    │  × DPI scaling factor
    │  − window position offset
    ▼
Window client coordinates
    │  − playfield letterbox offset
    │  ÷ playfield scale
    ▼
Playfield coordinates (game space)
    │  ÷ beatmap coordinate space (e.g. 512×384 for osu!)
    ▼
Beatmap coordinates
```

### Proposal: transformation layer

**[PROPOSED]**

```rust
pub struct CoordinateTransformer {
    /// Mouse sensitivity multiplier (0.1–10.0).
    pub sensitivity: f64,
    /// Raw input enabled (bypasses OS pointer speed).
    pub raw_input: bool,
    /// DPI scaling factor from the OS.
    pub dpi_scale: f64,
    /// Window position on screen (for fullscreen: 0,0).
    pub window_offset: (i32, i32),
    /// Playfield rectangle within the window (letterboxing).
    pub playfield_rect: Rect,
    /// Beatmap coordinate space dimensions.
    pub beatmap_space: (f64, f64),
    /// Hardware-to-screen mapping for tablets.
    pub tablet_mapping: Option<TabletAreaMapping>,
}

impl CoordinateTransformer {
    /// Transform a raw mouse delta into a playfield-space position delta.
    pub fn transform_mouse_delta(&self, delta: (i32, i32)) -> (f64, f64);
    /// Transform a tablet absolute position into playfield coordinates.
    pub fn transform_tablet_position(&self, pos: (f64, f64)) -> (f64, f64);
    /// Transform a screen position into beatmap coordinates.
    pub fn screen_to_beatmap(&self, pos: (f64, f64)) -> (f64, f64);
}
```

**Critical correctness requirements:**

- **No accumulation drift**: relative mouse movement is accumulated in
  **f64** (not f32) to prevent floating-point drift over long play
  sessions. At 8000 Hz polling with fast movements, f32 accumulation
  can drift by observable amounts within minutes.
- **Letterbox handling**: when the window aspect ratio doesn't match the
  playfield, the playfield is letterboxed. Input coordinates must be
  transformed through the same letterbox offset used for rendering.
- **Cursor clamping**: the cursor position is clamped to the playfield
  bounds (or window bounds, depending on ruleset) after transformation.

---

## 5. Focus handling

### Observed problems

**[ESTABLISHED]** Focus loss during gameplay is a critical UX and
competitive integrity issue:

- **Alt-tab / focus loss**: the game must pause immediately when focus
  is lost. Continuing to run while unfocused causes unfair deaths.
- **Key stuck**: if a key is held when focus is lost, the `Released`
  event may never arrive. On focus regain, the game must treat all keys
  as released.
- **Mouse escape**: in windowed mode, the cursor can leave the window.
  Raw input prevents this (events continue even outside the window), but
  the game must decide whether to keep processing them.

### Proposal: focus state machine

**[PROPOSED]**

```rust
pub enum FocusState {
    /// Window has focus, input is processed normally.
    Focused,
    /// Window lost focus — gameplay auto-pauses, all keys treated as
    /// released, input queue is flushed.
    Unfocused { paused_gameplay: bool },
    /// Window is focused but the OS is showing a system overlay
    /// (e.g. Windows Game Bar, macOS Mission Control).
    Obscured,
}

pub struct FocusHandler {
    state: FocusState,
    on_focus_lost: Box<dyn FnMut()>,
    on_focus_gained: Box<dyn FnMut()>,
}

impl FocusHandler {
    pub fn handle_focus_event(&mut self, focused: bool) {
        match (self.state, focused) {
            (FocusState::Focused, false) => {
                // Flush input queue, release all keys, auto-pause.
                (self.on_focus_lost)();
                self.state = FocusState::Unfocused { paused_gameplay: true };
            }
            (FocusState::Unfocused { .. }, true) => {
                (self.on_focus_gained)();
                self.state = FocusState::Focused;
            }
            _ => {}
        }
    }
}
```

**Rules:**

- **Auto-pause on focus loss** during gameplay (configurable: always,
  never, or only in ranked/playlisted modes).
- **Key state reset** on focus regain: all keys are treated as released.
  The player must re-press any held keys.
- **Mouse capture**: in fullscreen, raw input continues even if the
  cursor leaves the window. In windowed mode, input outside the window
  is ignored (configurable).
- **Borderless fullscreen** is preferred over exclusive fullscreen on
  Windows — it avoids the focus-loss-on-alt-tab problem of exclusive
  mode while still allowing raw input with `RIDEV_NOLEGACY`.

---

## 6. High-polling-rate devices

### The 8000 Hz problem

**[UNVERIFIED]** Gaming mice are available at 4000–8000 Hz polling rates. At
8000 Hz, a mouse sends an event every **125 microseconds**. This creates
several challenges:

- **Event flood**: 8000 events/second × 2 (raw + legacy on Windows
  without `RIDEV_NOLEGACY`) = 16,000 messages/second overwhelming the
  Windows message queue (PH3 Blog; Godot Engine article, "Fixing high
  polling rate mice on Windows").
- **Queue overflow**: if the consumer drains every 1 ms, 8 mouse events
  arrive per drain at 8000 Hz. The queue must buffer these without dropping;
- **Timestamp precision**: at 125 µs intervals, millisecond timestamps
  are insufficient — microsecond or nanosecond precision is required.

### Proposal: high-polling-rate strategy

**[PROPOSED]**

```rust
pub struct InputQueue {
    /// Bounded SPSC ring buffer. Size: 4096 events (~0.5s at 8000 Hz).
    buffer: RingBuffer<InputEvent, 4096>,
    /// Counter of dropped events (never silent).
    dropped_count: AtomicU64,
    /// Set on any gameplay overflow; invalidates a ranked session.
    gameplay_overflow: AtomicBool,
}

impl InputQueue {
    /// Called from the OS event callback (producer thread).
    pub fn push(&self, event: InputEvent, context: InputContext) {
        if self.buffer.is_full() {
            self.dropped_count.fetch_add(1, Ordering::Relaxed);
            if context == InputContext::Gameplay {
                // Do not overwrite or reorder gameplay events. The session
                // becomes invalid_overflow and is not ranked-submittable.
                self.gameplay_overflow.store(true, Ordering::Release);
            } else {
                // Menus may drop oldest cursor samples with a visible counter.
                self.buffer.force_push(event);
            }
        } else {
            self.buffer.push(event);
        }
    }

    /// Called from the update thread (consumer).
    /// Drains all events with timestamp <= `up_to_ns`.
    pub fn drain_until(&self, up_to_ns: u64) -> Vec<InputEvent>;
}
```

**Strategies:**

1. **Batch processing**: drain all pending events at each consumer step,
   not one at a time. For example, a 1 ms drain interval with an 8000 Hz
   mouse averages ~8 mouse events per drain; judgement still uses each
   event's logical timestamp.
2. **Sub-update judgement**: cursor and button events are processed in
   timestamp order at their correlated source/receipt timestamps. Hit
   detection uses the cursor position and playfield transform at each
   event's logical time, not the final position at the end of a
   render/update step.
3. **Explicit overflow policy**: menus may drop oldest cursor samples with a
   visible counter. Any gameplay-queue overflow marks the session
   `invalid_overflow`; ranked submission is disabled rather than silently
   dropping or reordering input.
4. **RIDEV_NOLEGACY on Windows**: suppress legacy mouse messages to
   halve the message queue pressure.
5. **Dedicated input thread** (optional, advanced): on Windows, raw
   input can be read on a dedicated thread using `GetRawInputBuffer`
   with `PeekMessage` filtering, keeping the main thread free for
   rendering (see aIIison/client issue #1162 for this pattern in a
   production rhythm game client).

---

## 7. macOS, Linux, and Windows differences

### Unverified platform comparison — primary-source validation required

**[UNVERIFIED]** The following rows are research hypotheses, not validated
host capabilities or precision measurements:

| Aspect | Windows | Linux | macOS |
|---|---|---|---|
| **Raw mouse API** | Raw Input API (`WM_INPUT`) | evdev (`/dev/input/event*`) | `CGEventTap` (no true raw mode) |
| **Legacy event suppression** | `RIDEV_NOLEGACY` flag | N/A (evdev is already raw) | N/A |
| **Event timestamp** | `RAWINPUTHEADER` (ms precision) | `input_event.time` (µs, `CLOCK_MONOTONIC`) | `CGEventTimestamp` (mach ticks on Apple Silicon) |
| **Timestamp precision** | Milliseconds | Microseconds | Nanoseconds (mach ticks, variable timebase) |
| **Keyboard API** | `WM_KEYDOWN`/`Raw Input` HID | evdev | `CGEventTap` / `NSEvent` |
| **Physical key codes** | `VK_*` scan codes | evdev `KEY_*` codes | `CGKeyCode` |
| **Tablet API** | WinTab32 / Windows Ink | evdev / libinput | `NSEvent` / `CGEventTap` (limited) |
| **Gamepad API** | XInput / Raw Input | evdev / SDL | GameController.framework |
| **Monotonic clock** | `QueryPerformanceCounter` | `clock_gettime(CLOCK_MONOTONIC)` | `mach_absolute_time` |
| **Clock precision** | ~100 ns (TSC-dependent) | Nanoseconds | Nanoseconds (mach ticks) |
| **High-polling mouse** | Yes (with `RIDEV_NOLEGACY`) | Yes (evdev) | Limited (CGEventTap coalescing) |
| **Borderless fullscreen** | Yes (recommended) | Yes (X11/Wayland) | Yes (native) |
| **Key repeat suppression** | `WM_KEYDOWN` repeat flag | evdev value=2 | `CGEvent` repeat field |

### Notable platform quirks

**[UNVERIFIED]** Windows:

- `WM_INPUT` timestamps have **millisecond precision** — insufficient
  for 8000 Hz mice. The `GetRawInputBuffer` API may provide better
  precision; this needs verification.
- Legacy `WM_MOUSEMOVE` must be suppressed with `RIDEV_NOLEGACY` at
  high polling rates.
- Raw input requires the window to be focused (or `RIDEV_INPUTSINK`
  for background capture).

**[UNVERIFIED]** Linux:

- evdev timestamps use `CLOCK_MONOTONIC` by default with **microsecond
  precision**. The `EVIOCSCLOCKID` ioctl can switch to
  `CLOCK_REALTIME` or `CLOCK_BOOTTIME` (Linux Kernel documentation,
  "Input Subsystem"; SDL issue #17006).
- evdev requires read access to `/dev/input/event*` — typically
  requires the user to be in the `input` group or run with elevated
  privileges. This is a deployment consideration.
- Wayland complicates raw input: Wayland's security model restricts
  direct device access. X11 or running under XWayland may be required
  for raw input.

**[UNVERIFIED]** macOS:

- `CGEventTimestamp` on Apple Silicon uses `mach_absolute_time` ticks
  for hardware events, not nanoseconds. The timebase ratio (e.g. 125/3
  on M1) must be applied for conversion (Apple Developer Documentation).
- No true "raw" mode — `CGEventTap` is the lowest-level access, but
  macOS still applies some event processing.
- Tablet pressure data is available through undocumented
  `CGEventGetIntegerValueField` fields — fragile and may break across
  macOS versions.
- `mach_absolute_time` is the correct clock for correlating input
  timestamps with the game's monotonic clock.

---

## 8. Input timestamp precision

### Precision requirements

**[OBSERVED-PUB]** osu!stable judgement windows (osu! wiki,
`Beatmap/Overall_difficulty`, "Timing" section — table values are the
maximum allowed hit error **centred on the hit object's time**, i.e.
± half-windows):

| Judgement | osu!stable nominal ± (ms) |
|---|---|
| 300 | `80 − 6 × OD` |
| 100 | `140 − 8 × OD` |
| 50 | `200 − 10 × OD` |

**Stable rounding is [UNRESOLVED] because the public pages conflict at
the same wiki snapshot.** `Beatmap/Overall_difficulty` says a hit counts
as inside a window if `hit error < round(hit window)` in osu!/osu!taiko,
making effective windows up to **0.5 ms shorter on both sides** (mania
uses `<=`, up to 0.5 ms longer). `Gameplay/Judgement/osu!` instead says
the hit error is rounded and maximum windows are truncated, making
windows up to **1.5 ms shorter on both sides**. Both pages were present
at ppy/osu-wiki commit `f7a76278011d3de649cf1ccf6b2b0b02a0512669`.
No stable effective-window value is asserted here until an actual-client
boundary test resolves the contradiction.

**[OBSERVED-REF]** osu!lazer implements the same ranges with explicit
rounding (ppy/osu @ `88a1332`):
`osu.Game.Rulesets.Osu/Scoring/OsuHitWindows.cs` —
`GREAT_WINDOW_RANGE = DifficultyRange(80, 50, 20)`,
`OK_WINDOW_RANGE = DifficultyRange(140, 100, 60)`,
`MEH_WINDOW_RANGE = DifficultyRange(200, 150, 100)`,
`MISS_WINDOW = 400` (fixed, independent of OD);
`SetDifficulty` computes `Floor(DifficultyRange(...)) − 0.5`;
`osu.Game/Rulesets/Scoring/HitWindows.cs` `WindowFor` documents the
returned value as "the number of +/- milliseconds allowed … (so the
actual hittable range is double this)";
`osu.Game/Beatmaps/IBeatmapDifficultyInfo.cs` `DifficultyRange` maps OD
[0,10] onto a two-piece linear range (OD0→Min, OD5→Mid, OD10→Max) and
`DifficultyRangeInt` notes the flooring "usually to match osu!stable
spec".

Because both segments of each lazer range have the same slope, the
ranges equal the public nominal formulas exactly (`80−6·OD`,
`140−8·OD`, `200−10·OD`). The following values are **lazer-reference
values only**, computed from `Floor(...) − 0.5`; they are not asserted as
stable's effective values while the public rounding descriptions
conflict:

| OD | 300 nominal ± | 300 lazer ± | 100 lazer ± | 50 lazer ± |
|---|---|---|---|---|
| 0 | 80 ms | 79.5 ms | 139.5 ms | 199.5 ms |
| 5 | 50 ms | 49.5 ms | 99.5 ms | 149.5 ms |
| 8 | 32 ms | 31.5 ms | 75.5 ms | 119.5 ms |
| 10 | 20 ms | 19.5 ms | 59.5 ms | 99.5 ms |

(Lazer's fixed 400 ms `MISS_WINDOW` has lifetime/clamping and Classic
note-lock roles; pinned ordinary circle auto-miss follows the MEH
window through `CanBeHit`, not 400 ms.)

Rate-changing mods scale windows (wiki, same section): Double Time
(50% speed increase) makes hit windows 33% shorter; Half Time (25%
speed decrease) makes them 33% larger. Easy halves OD; Hard Rock
multiplies OD by 1.4 (max 10).

At OD10 the nominal 300 window is ±20 ms and the lazer-reference value
is ±19.5 ms. To judge accurately within that scale of window, input
timestamps need **at least 1 ms precision**, ideally **sub-millisecond**.
The exact stable boundary quantization remains an actual-client measurement
item (see `gameplay-verification.md`); nagoya!'s native mode should not
inherit an unverified rounding bias.

### Timestamp precision claims requiring validation

**[UNVERIFIED]** No row below is an accepted measurement until primary OS
documentation and a reproducible host test establish its clock domain,
resolution, and actual timestamp quality.

| Source | Claimed precision (unverified) | Required validation |
|---|---|---|
| Windows `WM_INPUT` header | 1 ms | Primary API documentation + timestamp comparison on supported Windows versions |
| Windows `QueryPerformanceCounter` at receipt | ~100 ns | Measure resolution and receipt-to-device delay; receipt is not a hardware timestamp |
| Linux evdev `input_event.time` | 1 µs | Verify configured clock ID, actual resolution, and device/backend behavior |
| macOS `CGEventTimestamp` | mach ticks; conversion ratio host-dependent | Verify hardware versus synthetic event domains and timebase on each host |
| `Instant::now()` at event-loop receipt | Host-dependent | Measure resolution and queue delay; never label it a device timestamp |

### Proposal: source timestamps plus explicit clock correlation

**[PROPOSED]** Every input event carries its original source timestamp (when
available), source clock identity, local receipt timestamp, and estimated
uncertainty. The platform layer converts source timestamps to the **system
monotonic** domain; the gameplay layer then correlates that domain to the
separate audio clock:

```rust
pub trait MonotonicClock: Send + Sync {
    /// Current time in nanoseconds since an arbitrary epoch.
    fn now_ns(&self) -> u64;
    /// Convert an OS-specific timestamp to this clock's domain.
    fn convert_timestamp(&self, os_timestamp: u64) -> u64;
    /// Clock frequency (for converting raw ticks).
    fn frequency_hz(&self) -> u64;
}

#[cfg(target_os = "windows")]
pub struct QpcClock { frequency: u64 } // QueryPerformanceFrequency

#[cfg(target_os = "linux")]
pub struct LinuxClock; // clock_gettime(CLOCK_MONOTONIC)

#[cfg(target_os = "macos")]
pub struct MachClock { timebase: mach_timebase_info_data_t }
```

**Critical rule**: the game loop and converted input timestamps use the
system monotonic domain. The audio hardware/stream clock is a separate
domain and requires a versioned correlation mapping; assuming one shared
clock would hide drift and backend-specific offsets. See
[audio-timing.md](audio-timing.md) and `gameplay-engine.md` §3.

---

## 9. Reusable Rust libraries — Nagoya ecosystem opportunities

### Proposed crates

**[PROPOSED]** The following crates could be extracted as reusable
libraries within the Nagoya ecosystem (and potentially published to
crates.io for the broader Rust game development community):

| Crate | Description | Dependencies |
|---|---|---|
| `nagoya-input` | Cross-platform input event types, queue, focus handling | `winit` (optional) |
| `nagoya-input-raw` | Raw mouse/keyboard/tablet platform backends | `windows-sys`, `libc`, `core-graphics` |
| `nagoya-clock` | Monotonic clock abstraction with OS timestamp conversion | `libc`, `mach` (macOS) |
| `nagoya-input-transform` | Coordinate transformation pipeline | `nagoya-clock` |

### Existing Rust ecosystem libraries to evaluate

| Crate | Role | License | Notes |
|---|---|---|---|
| `winit` | Windowing + basic input | Apache-2.0 | Good baseline; timestamp provenance varies by backend |
| `gilrs` | Gamepad input | Apache-2.0 | Standard Rust gamepad library |
| `evdev` | Linux evdev bindings | Apache-2.0/MIT | For Linux raw input backend |
| `windows-sys` | Windows API bindings | MIT/Apache-2.0 | For Raw Input API backend |
| `core-graphics` | macOS CoreGraphics bindings | Apache-2.0 | For CGEventTap backend |
| `rdev` | Cross-platform input listening | MIT | Global hotkeys; may not expose timestamps |

### What Nagoya should build vs. reuse

**[PROPOSED]**

- **Reuse**: `winit` for windowing and basic event loop; `gilrs` for
  gamepad support.
- **Build**: raw input backends (Windows Raw Input, Linux evdev, macOS
  CGEventTap) with explicit source/receipt timestamp provenance — no
  existing Rust crate is assumed to provide a unified validated timestamp
  model across all three desktop platforms.
- **Build**: the input queue with timestamp preservation and
  sub-update judgement support — this is rhythm-game-specific.
- **Build**: the coordinate transformation pipeline — game-specific.
- **Contribute back**: if `nagoya-input-raw` matures, consider
  contributing raw input support upstream to `winit` or publishing as
  an independent crate.

---

## Open research questions

1. **Windows `WM_INPUT` timestamp precision**: Is the millisecond
   precision of `RAWINPUTHEADER` a hard limit, or can
   `GetRawInputBuffer` provide sub-millisecond timestamps? Needs
   empirical testing.
2. **Wayland raw input**: Can raw input work under Wayland without
   XWayland? The Wayland security model may make this impossible —
   needs investigation of the `zwp_input_method` and libei protocols.
3. **macOS tablet pressure**: Are the undocumented
   `CGEventGetIntegerValueField` pressure fields stable across macOS
   versions? Should tablet support on macOS be considered
   best-effort?
4. **Dedicated input thread**: Does reading raw input on a dedicated
   thread (Windows `GetRawInputBuffer` pattern) measurably reduce
   input latency compared to main-thread processing? Needs benchmark.
5. **8 kHz mouse support**: At 8000 Hz polling, does the proposed
   4096-event ring buffer provide sufficient headroom, or should it be
   larger? What is the actual drop rate under load?
