# Application architecture

Research into the engineering requirements of a responsive rhythm game
client application architecture. Covers game loop, scene management,
rendering pipeline, input processing, audio synchronization, resource
management, background loading, configuration persistence, and platform
abstraction.

Evidence labels: **[OBSERVED-PUB]** public documentation, **[OBSERVED-REF]**
pinned reference behavior, **[ESTABLISHED]** standard game-dev practice,
**[PROPOSED]** original Nagoya design, **[NOT MEASURED]** missing evidence,
**[UNVERIFIED]** platform claim requiring primary documentation/host tests.

---

## 1. Game loop

### Established pattern: fixed timestep with interpolation

**[ESTABLISHED]** The canonical game loop pattern (Glenn Fiedler,
"Fix Your Timestep!", gafferongames.com) decouples simulation from
rendering:

```text
accumulator += frame_time
while accumulator >= fixed_dt:
    update(fixed_dt)       // non-judgement simulation (physics, etc.)
    accumulator -= fixed_dt
render(alpha)              // alpha = accumulator / fixed_dt for interpolation
```

- **Fixed timestep** can make suitable physics simulations independent of
  render rate, but does **not** by itself make rhythm judgement deterministic:
  input and object deadlines still need explicit logical timestamps and
  ordering. Nagoya therefore uses event-driven judgement, not a fixed-step
  approximation.
- **Variable rendering** with interpolation produces smooth visuals at
  any refresh rate.
- **Spiral of death** prevention: clamp `frame_time` to a maximum (e.g.
  250ms) to avoid the accumulator growing unboundedly after a stall.

### Rhythm-game-specific loop requirements

**[OBSERVED-REF]** The pinned lazer reference does not use a fixed 1000 Hz
judgement simulation: `FrameStabilityContainer` performs frame-stable
catch-up, while `DrawableHitObject.UpdateResult` judges from `Time.Current`.
A frame-rate cap is not evidence of event-timestamp judgement.

**[PROPOSED]** For nagoya!, the game loop should have **three decoupled
rates**:

| Loop | Rate | Responsibility |
|---|---|---|
| **Input** | As fast as OS delivers events (raw, per-event) | Timestamp and queue input events; never block |
| **Update** | Event-driven, audio-correlated | Hit judgement, scoring, replay recording at exact input/deadline times |
| **Render** | Display refresh rate (60–540+ Hz) | Draw current interpolated state |

The event scheduler gives judgement logical timestamp resolution independent
of render rate. Input events carry source timestamps where available and
flagged receipt timestamps otherwise (see [input.md](input.md)); judgement
uses their correlated event time, not frame time or an assumed hardware
clock.

### Rust implementation

**[OBSERVED]** The `winit` crate (v0.30+) uses an `ApplicationHandler`
trait with `about_to_wait` / `window_event` callbacks. The recommended
pattern is `ControlFlow::Poll` with `request_redraw()` each iteration.

**[PROPOSED]** Crate: `nagoya-client-loop`

```rust
pub struct GameLoop {
    input_queue: InputQueue,       // lock-free SPSC ring buffer
    event_scheduler: EventScheduler, // ordered input + object deadlines
    clock_correlation: ClockCorrelation,
    render_interpolation: f64,
}

impl GameLoop {
    pub fn run<A: ApplicationHandler>(mut app: A) -> ! {
        // winit event loop; dispatches to input/update/render
    }
}
```

---

## 2. Scene and screen management

### Established pattern: scene stack with transition

**[ESTABLISHED]** Most game frameworks use a scene/screen stack:

- **Push**: navigate deeper (main menu → song select → gameplay).
- **Pop**: navigate back (gameplay → song select via pause menu).
- **Replace**: switch context (song select → results after play).
- **Overlay**: non-destructive layer (pause menu over gameplay,
  settings over any screen).

**[OBSERVED]** osu!framework (ppy/osu-framework, MIT) uses a
`Drawable` hierarchy with `Screen` stack semantics: screens are pushed,
popped, and can be made non-removable. osu!lazer's screen flow
(`osu.Game/Screens/`) follows this: `IntroScreen` → `MainMenuScreen` →
`SongSelectScreen` → `PlayerLoader` → `Player` → `ResultsScreen`.

### Proposed scene graph for nagoya!

**[PROPOSED]** A typed scene stack with compile-time transition
validation:

```rust
pub enum Scene {
    Bootstrap,              // loading, dependency init
    MainMenu,               // play, edit, options, exit
    SongSelect,             // beatmap browsing, mod selection
    Gameplay,               // active play (owns audio clock)
    PauseOverlay,           // overlay on Gameplay
    Results,                // post-play score screen
    ReplayViewer,           // reuses Gameplay in replay mode
    Settings,               // overlay from any scene
    BeatmapManager,         // import, delete, organize
}

pub struct SceneStack {
    stack: Vec<Box<dyn SceneTrait>>,
    overlays: Vec<Box<dyn OverlayTrait>>,
}

impl SceneStack {
    pub fn push(&mut self, scene: Scene) -> Result<(), TransitionError>;
    pub fn pop(&mut self) -> Option<Scene>;
    pub fn replace(&mut self, scene: Scene) -> Result<(), TransitionError>;
    pub fn push_overlay(&mut self, overlay: Overlay);
    pub fn pop_overlay(&mut self);
}
```

**Key design decisions:**

- **Typed transitions**: invalid transitions (e.g. Results → Gameplay
  directly) are compile-time or runtime errors, not silent failures.
- **Overlays don't own the clock**: a pause overlay pauses the audio
  clock owned by the underlying Gameplay scene.
- **Scene lifecycle hooks**: `on_enter`, `on_exit`, `on_pause`,
  `on_resume` — each scene manages its own resources.

---

## 3. Rendering pipeline

**[ESTABLISHED]** Modern rendering pipelines follow a multi-pass
structure:

```text
┌─────────────────────────────────────────┐
│  Scene graph traversal (CPU)             │
│  ├── Cull invisible objects              │
│  ├── Sort by material/texture            │
│  └── Build draw command buffer           │
├─────────────────────────────────────────┤
│  Command encoding (CPU → GPU)            │
│  ├── Uniform/buffer updates              │
│  ├── Bind pipelines, textures, buffers   │
│  └── Issue draw calls                     │
├─────────────────────────────────────────┤
│  GPU execution                            │
│  ├── Vertex processing                   │
│  ├── Rasterization                       │
│  └── Fragment shading                    │
├─────────────────────────────────────────┤
│  Post-processing (optional)              │
│  ├── Bloom, anti-aliasing                │
│  └── Color grading                       │
└─────────────────────────────────────────┘
```

**[PROPOSED]** For a 2D rhythm game, the pipeline simplifies to:

1. **Background pass**: beatmap background image, dimmed per user
   preference.
2. **Playfield pass**: hit objects, hit effects, judgement text —
   batched by texture atlas.
3. **HUD pass**: score, combo, accuracy, health bar — immediate-mode or
   retained-mode UI.
4. **Overlay pass**: pause menu, settings, notifications.

See [rendering.md](rendering.md) for framework comparison and detailed
pipeline design.

---

## 4. Input event processing

**[ESTABLISHED]** Input handling in responsive games follows a
pipeline:

```text
OS event → timestamp → queue → consume at update step → dispatch to scene
```

Key principles:

- **Never process input during render** — input is consumed at the fixed
  update step.
- **Timestamp at the earliest possible point** — ideally from the OS
  event itself, not when the game reads it.
- **Buffer, don't drop** — a bounded ring buffer absorbs bursts;
  overflow policy is explicit. Menus may drop oldest cursor samples with a
  counter; any gameplay-queue overflow invalidates a ranked session rather
  than silently losing input.

**[UNVERIFIED]** High-polling-rate mice (1000–8000 Hz) can flood the
event queue. Windows may send both raw input and legacy `WM_MOUSEMOVE`
events, doubling processing overhead; validate the exact backend behavior
before relying on it (PH3 Blog, "Things you really should know about Windows
Input"). Linux evdev provides direct device access. macOS raw-input
capabilities require primary-source and host validation.

See [input.md](input.md) for detailed platform analysis and the proposed
`nagoya-input` crate.

---

## 5. Audio synchronization

**[ESTABLISHED]** Rhythm games synchronize gameplay to an **audio
clock**, not a system clock:

- The audio hardware clock is correlated with the system monotonic clock
  during gameplay; fixed offsets and drift are handled explicitly.
- The system monotonic clock (`Instant`, `QueryPerformanceCounter`,
  `mach_absolute_time`) drives menus and non-gameplay scenes.
- **Drift correction**: Nagoya's gentle/hard thresholds are proposed targets,
  not observed client constants.

**[OBSERVED-PUB]** osu! uses a global audio offset (user-calibrated) plus
per-beatmap local offsets. **[OBSERVED-REF]** Pinned lazer constants include
an 80 ms interpolation half-life and conditional suspicious-jump/playback
validation checks; stable drift thresholds remain **[NOT MEASURED]**. See
`audio-timing.md` §3 for exact citations.

See [audio-timing.md](audio-timing.md) for the full timing architecture,
latency compensation design, and reproducible measurement methods.

---

## 6. Resource management

### Established pattern: handle-based resource registry

**[ESTABLISHED]** Game engines use handle-based resource management:

```rust
pub struct ResourceRegistry {
    textures: Slab<Texture>,
    audio_clips: Slab<AudioClip>,
    beatmaps: Slab<Beatmap>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct TextureHandle(u32);  // index + generation
```

- **Handles, not references**: resources can be evicted/reloaded without
  invalidating pointers.
- **Generation counters**: detect stale handles after eviction.
- **Reference counting**: shared resources (e.g. a skin texture used by
  multiple hit objects) are freed when the last user releases them.

### Beatmap-specific resource lifecycle

**[PROPOSED]** Beatmaps have a distinct lifecycle from UI resources:

```text
Directory scan → metadata parse → difficulty calculation → cache
                                                      │
                                              on-demand load:
                                              .osu parse → hit objects
                                              audio decode → streaming
                                              background load → texture
```

- **Metadata** (title, artist, difficulty, SR) is cached aggressively —
  needed for song select.
- **Hit objects** are parsed on demand when a beatmap is selected.
- **Audio** is streamed, not preloaded — a 5-minute song at 44.1 kHz
  stereo 16-bit is ~50 MB decoded.
- **Background images** are loaded at reduced resolution for song
  select thumbnails, full resolution only during gameplay.

---

## 7. Background loading

**[ESTABLISHED]** Responsive applications never block the main thread
on I/O. The standard pattern is a **job system** with priority queues:

```rust
pub enum JobPriority {
    Critical,   // current beatmap audio, hit object textures
    High,       // next beatmap in playlist, skin textures
    Normal,     // background thumbnails, beatmap metadata
    Low,        // prefetching, cache warming
}

pub struct JobSystem {
    workers: Vec<JoinHandle<()>>,
    queues: [SegQueue<Job>; 4],  // one per priority
}
```

**[PROPOSED]** For nagoya!:

- **4 worker threads** for I/O-bound jobs (file reads, audio decode,
  network fetches).
- **1 worker thread** for CPU-bound jobs (difficulty calculation,
  hit object parsing).
- **Priority inheritance**: selecting a beatmap promotes its jobs to
  Critical.
- **Cancellation tokens**: leaving song select cancels pending
  thumbnail loads for beatmaps no longer visible.

---

## 8. Configuration persistence

**[ESTABLISHED]** Game configuration follows a layered model:

```text
Defaults (compiled in)
  └── User config file (~/.config/nagoya/config.toml)
        └── Command-line overrides (--offset=-15)
              └── Per-session runtime changes (not persisted)
```

**[OBSERVED]** osu! stores configuration in a realm database (lazer) or
ini-style files (stable). The osu!framework `ConfigManager` template
pattern provides typed, auto-saving configuration with bindable values.

**[PROPOSED]** For nagoya!:

- **Format**: TOML (human-readable, good Rust ecosystem support via
  `serde` + `toml`).
- **Location**: platform-appropriate config directory
  (`dirs::config_dir()` → `~/.config/nagoya/` on Linux,
  `~/Library/Application Support/nagoya/` on macOS,
  `%APPDATA%/nagoya/` on Windows).
- **Atomic writes**: write to temporary file, then rename — prevents
  corruption on crash.
- **Typed access**: `ConfigValue<T>` wrapper with change notification:

```rust
pub struct ConfigValue<T> {
    value: T,
    listeners: Vec<Box<dyn Fn(&T)>>,
}

impl<T> ConfigValue<T> {
    pub fn set(&mut self, new: T) { /* notify listeners, schedule save */ }
    pub fn bind(&self, listener: impl Fn(&T) + 'static);
}
```

- **Debounced saves**: configuration changes during gameplay (e.g.
  volume) are saved at most once per 5 seconds, not on every keypress.

---

## 9. Platform abstraction

**[ESTABLISHED]** Cross-platform games abstract platform differences
behind a common interface. The main areas of divergence:

| Area | Windows | Linux | macOS |
|---|---|---|---|
| Windowing | Win32 / Winit | X11 / Wayland / Winit | AppKit / Winit |
| Raw input | Raw Input API | evdev | No direct equivalent |
| Audio | WASAPI | ALSA / PulseAudio / PipeWire | CoreAudio |
| File paths | `%APPDATA%` | `~/.config` / XDG | `~/Library/Application Support` |
| High-precision timer | `QueryPerformanceCounter` | `clock_gettime(CLOCK_MONOTONIC)` | `mach_absolute_time` |
| Gamepad | XInput / Raw Input | evdev / SDL | GameController.framework |

**[PROPOSED]** The `nagoya-platform` crate provides:

```rust
pub trait PlatformAbstraction {
    fn monotonic_time_ns(&self) -> u64;
    fn config_directory(&self) -> PathBuf;
    fn data_directory(&self) -> PathBuf;
    fn open_raw_input(&self) -> Result<Box<dyn RawInputSource>>;
    fn audio_backend(&self) -> Box<dyn AudioBackend>;
}
```

**[OBSERVED]** The `winit` crate already abstracts windowing and basic
input across all three platforms. The `cpal` crate abstracts audio I/O.
The gaps are raw input (Windows Raw Input, Linux evdev) and
high-precision timestamping, which need custom platform layers.

---

## 10. Proposed crate structure

**[PROPOSED]** Following Nagoya's modular monolith philosophy (ADR-0001),
the client workspace would be:

```text
nagoya-client          executable: wiring, CLI, lifecycle
 ├── nagoya-client-loop       game loop, scene stack, event scheduler
 ├── nagoya-client-render     rendering pipeline abstraction (wgpu)
 ├── nagoya-client-audio      audio clock, streaming, latency compensation
 ├── nagoya-client-input      raw input, event queue, coordinate transform
 ├── nagoya-client-resources  handle-based resource registry, job system
 ├── nagoya-client-config     typed configuration persistence
 ├── nagoya-client-platform   OS abstraction layer
 ├── nagoya-client-ui         UI framework abstraction (old-skool + modern)
 ├── nagoya-client-gameplay   hit objects, judgement, scoring, replay
 │    ├── nagoya-ruleset-osu   osu! ruleset plugin
 │    ├── nagoya-ruleset-taiko taiko ruleset plugin
 │    ├── nagoya-ruleset-catch catch ruleset plugin
 │    └── nagoya-ruleset-mania mania ruleset plugin
 ├── nagoya-client-server     Nagoya server SDK (Bancho + Lazer API clients)
 └── nagoya-client-domain     shared domain types (reuses nagoya-domain)
```

Each crate is created incrementally as it acquires real responsibilities —
no empty placeholders (AGENTS.md §9).

---

## Open research questions

1. **Event scheduling**: Which ruleset-specific deadline and equal-timestamp
   orderings are required for native and compatibility profiles? Fixed
   1000 Hz updates are not assumed to provide sufficient precision.
2. **Scene serialization**: Should the scene stack be serializable for
   crash recovery (return to song select after a crash)?
3. **Multi-window**: Should beatmap editing or replay viewing support
   separate OS windows, or stay single-window?
4. **Hot reload**: Should skins/themes support hot reload during
   development?
