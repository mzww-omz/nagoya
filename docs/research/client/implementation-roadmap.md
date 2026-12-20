# nagoya! client — architecture proposal and implementation roadmap

The capstone document: a practical engineering blueprint for the future
nagoya! client. Defines two original presentation styles sharing common
gameplay infrastructure, the crate architecture, server SDK integration,
theme package system, and a phased implementation roadmap.

Evidence labels: **[OBSERVED]** cited source, **[ESTABLISHED]** standard
practice, **[PROPOSED]** original Nagoya design. Everything in this
document is **[PROPOSED]** unless otherwise noted.

---

## 1. Vision

**nagoya!** is an independent, open-source (AGPL-3.0-only) rhythm game
client built in Rust. It interoperates with the Nagoya server ecosystem
and the broader osu! beatmap ecosystem (`.osu`/`.osz` formats) without
reproducing any proprietary client's UI, assets, or code.

### Two presentation styles, one engine

```text
┌───────────────────────────────────────────────────────┐
│                    nagoya! client                      │
│                                                        │
│  ┌─────────────────┐    ┌──────────────────────────┐  │
│  │ nagoya! old-skool│    │   nagoya! modern         │  │
│  │                  │    │                          │  │
│  │ Lightweight      │    │ Responsive, extensible   │  │
│  │ Compact          │    │ Contemporary             │  │
│  │ Desktop-oriented │    │ Themeable, animated      │  │
│  │ Low-overhead     │    │ Rich transitions         │  │
│  │ egui UI          │    │ Custom retained UI       │  │
│  └────────┬─────────┘    └────────────┬─────────────┘  │
│           │                           │                │
│           └───────────┬───────────────┘                │
│                       ▼                                │
│  ┌──────────────────────────────────────────────────┐  │
│  │        Shared gameplay infrastructure             │  │
│  │  Game loop · Input · Audio clock · Rendering      │  │
│  │  Rulesets · Scoring · Replays · Server SDK        │  │
│  │  Resources · Config · Platform abstraction         │  │
│  └──────────────────────────────────────────────────┘  │
└───────────────────────────────────────────────────────┘
```

The presentation style is selected at startup (command-line flag,
config setting, or first-run choice). Both styles share **all**
gameplay infrastructure — the difference is purely in how menus, song
select, settings, and results are presented. Gameplay rendering is
skin-driven and identical in both styles (a skin can look minimal or
elaborate regardless of the chosen UI style).

---

## 2. nagoya! old-skool

### Design philosophy

Lightweight, compact, desktop-oriented, low-overhead interaction. For
players who want to minimize the distance between launching the client
and playing. Inspired by the efficiency of terminal applications and
classic PC games — not by any specific existing rhythm game client.

### Characteristics

| Aspect | old-skool |
|---|---|
| **UI framework** | egui (immediate mode) |
| **Window** | Single window, resizable, minimal chrome |
| **Startup time** | < 500 ms to main menu |
| **Memory usage** | < 200 MB at idle |
| **Visual style** | Dense, text-forward, minimal animation |
| **Navigation** | Keyboard-first; every screen reachable via hotkeys |
| **Transitions** | Instant or ≤ 50 ms fades |
| **Background** | Static color or single image; no slideshow |
| **Target audience** | Competitive players, low-spec hardware, minimalists |

### Screen flow

```text
Launch → Main Menu (text list)
           ├── Play → Song Select (dense list + preview)
           │             └── Gameplay → Results → Retry/Next/Back
           ├── Edit → Beatmap Editor (future)
           ├── Options → Settings (tabbed panels)
           └── Exit
```

### UI layout principles

- **Information density**: more content visible at once; less
  whitespace. A 1080p screen shows 30+ beatmaps in the song select
  list.
- **Text-first**: information is conveyed through text, not icons.
  Icons are supplementary.
- **No unnecessary animation**: transitions are instant. The only
  animations are gameplay-critical (hit effects, judgement text).
- **Persistent state**: the client remembers exactly where you were —
  scroll position, selected beatmap, active filters — across sessions.

---

## 3. nagoya! modern

### Design philosophy

Responsive, extensible, contemporary presentation. For players who
value visual polish, smooth transitions, and a rich, explorable
interface. The modern style is the showcase for the theme package
system.

### Characteristics

| Aspect | modern |
|---|---|
| **UI framework** | Custom retained-mode UI on wgpu |
| **Window** | Single window with animated transitions |
| **Startup time** | < 1 s to main menu (with animated intro) |
| **Memory usage** | < 500 MB at idle |
| **Visual style** | Spacious, animated, themeable |
| **Navigation** | Keyboard + mouse + touch-friendly targets |
| **Transitions** | 150–300 ms eased transitions between screens |
| **Background** | Animated background with parallax, beatmap artwork |
| **Target audience** | Casual players, content creators, theme enthusiasts |

### Screen flow

```text
Launch → Animated Intro → Main Menu (hero layout)
                           ├── Play → Song Select (card carousel + detail panel)
                           │             └── Gameplay → Results (animated) → Retry/Next/Back
                           ├── Multiplayer → Lobby Browser
                           ├── Edit → Beatmap Editor (future)
                           ├── Profile → User statistics, replays, achievements
                           ├── Options → Settings (categorized, searchable)
                           └── Exit
```

### UI layout principles

- **Visual hierarchy**: clear focus on the primary action per screen.
- **Progressive disclosure**: advanced options are one click away, not
  hidden.
- **Motion with meaning**: animations guide attention and provide
  feedback, never decorate without purpose. All animations respect the
  reduced-motion accessibility setting.
- **Theme-driven**: every visual element (colors, fonts, spacing,
  animations) is defined by the active theme package.

---

## 4. Shared gameplay infrastructure

Both presentation styles share the following crates. This is the
foundation that makes the two-style approach maintainable — gameplay
code is written **once**.

### Crate architecture

```text
nagoya-client                  executable: wiring, CLI, lifecycle
├── nagoya-client-loop         game loop, scene stack, fixed timestep
├── nagoya-client-render       wgpu-based 2D batch renderer
├── nagoya-client-audio        audio clock, streaming, drift correction
├── nagoya-client-input        raw input, event queue, coordinate transform
├── nagoya-client-resources    handle-based registry, job system
├── nagoya-client-config       typed configuration persistence
├── nagoya-client-platform     OS abstraction layer
├── nagoya-client-gameplay     shared gameplay session, scoring, replay
├── nagoya-client-beatmap      .osu/.osz parsing, beatmap management
├── nagoya-client-replay       .osr/JSON/native replay formats
├── nagoya-client-server       Nagoya server SDK (Bancho + Lazer API)
├── nagoya-client-ui           UI abstraction (style-agnostic interface)
│   ├── nagoya-client-ui-oldskool   egui implementation
│   └── nagoya-client-ui-modern     custom retained-mode implementation
├── nagoya-ruleset-osu         osu!standard ruleset plugin
├── nagoya-ruleset-taiko       osu!taiko ruleset plugin
├── nagoya-ruleset-catch       osu!catch ruleset plugin
└── nagoya-ruleset-mania       osu!mania ruleset plugin
```

### Dependency rules (mirroring server architecture)

- `nagoya-client-gameplay` depends only on domain types and traits —
  **no UI types, no rendering types, no platform types**.
- `nagoya-client-ui` defines the interface; style crates implement it.
  Gameplay never knows which UI style is active.
- Ruleset crates depend on `nagoya-client-gameplay` traits only.
- `nagoya-client` (the binary) owns all wiring — same pattern as
  `nagoya-server` (ADR-0001).

### The UI abstraction boundary

**[PROPOSED]** The key enabler for two styles is a style-agnostic UI
interface:

```rust
/// A screen in the application. Implemented by each UI style.
pub trait Screen {
    /// Called when the screen becomes active.
    fn on_enter(&mut self, ctx: &ScreenContext);
    /// Called when the screen is deactivated.
    fn on_exit(&mut self);
    /// Update the screen state (called at fixed update rate).
    fn update(&mut self, dt: Duration, ctx: &ScreenContext);
    /// Handle an input event. Returns true if consumed.
    fn handle_input(&mut self, event: &InputEvent, ctx: &ScreenContext) -> bool;
}

/// Context passed to screens — provided by the UI style.
pub struct ScreenContext {
    /// Access to shared services.
    pub services: &ServiceLocator,
    /// Navigation commands.
    pub navigator: &mut dyn Navigator,
    /// Theme/skin access.
    pub theme: &dyn ThemeProvider,
}

/// Navigation interface — implemented by the scene stack.
pub trait Navigator {
    fn push_screen(&mut self, screen: ScreenId);
    fn pop_screen(&mut self);
    fn replace_screen(&mut self, screen: ScreenId);
}
```

Each UI style crate provides its own implementations of the standard
screens (MainMenu, SongSelect, Settings, Results, etc.) against this
interface. The gameplay screen itself is **shared** — it bypasses the
UI style layer and renders directly through `nagoya-client-render`
with skin-provided elements.

---

## 5. Nagoya server SDK integration

### SDK design

**[PROPOSED]** `nagoya-client-server` provides typed, async access to
Nagoya server interfaces. Design goals:

1. **Protocol-agnostic interface**: the rest of the client works
   against `NagoyaClient` trait methods, not raw HTTP/packets.
2. **Dual protocol support**: Bancho (stable-compatible) and Lazer API
   v2, selectable per server.
3. **Offline-first**: all server features degrade gracefully when
   offline. Local play, local replays, and local beatmap management
   work without a server.
4. **Reusable**: the SDK is a separate crate usable by other tools
   (CLI score submitter, beatmap downloader, etc.).

### Connection lifecycle

```text
┌──────────┐     ┌──────────────┐     ┌─────────────────┐
│  Launch   │────▶│ Server select │────▶│  Authenticate   │
│          │     │ (or offline)  │     │ (Bancho/OAuth)  │
└──────────┘     └──────────────┘     └────────┬────────┘
                                               │
                      ┌────────────────────────┘
                      ▼
              ┌───────────────┐     ┌──────────────────┐
              │  Sync state   │────▶│  Ready (online)   │
              │ (beatmaps,    │     │  or offline mode  │
              │  friends,     │     └──────────────────┘
              │  settings)    │
              └───────────────┘
```

### Server feature matrix

| Feature | Bancho | Lazer API v2 | Offline |
|---|---|---|---|
| Login | Yes | Yes | Local profile |
| Beatmap search | Limited | Full | Local only |
| Beatmap download | Web endpoint | REST API | Manual import |
| Score submission | BLOCKED (Rijndael-256) | Yes | Local scores |
| Leaderboards | Yes | Yes | Local only |
| Chat | Yes | Yes | None |
| Presence | Yes | SignalR | None |
| Replay download | Honest 404 | Honest 404 | Local replays |
| Multiplayer | Not implemented | Not implemented | None |

**[OBSERVED]** Server status from `docs/compatibility.md` (v0.4.2).
Stable score submission is BLOCKED on the Rijndael-256 cipher
(ADR-0005). Lazer solo score submission is fully implemented and
actual-client verified.

---

## 6. Theme and resource packages

### Theme package format

**[PROPOSED]** Themes are ZIP archives (`.nagoya-theme`) containing:

```text
my-theme.nagoya-theme (ZIP)
├── theme.toml              — theme metadata and configuration
├── fonts/
│   ├── primary.ttf
│   └── mono.ttf
├── colors.toml             — color palette definitions
├── layouts/
│   ├── main-menu.toml      — modern style layout overrides
│   ├── song-select.toml
│   └── results.toml
├── gameplay/               — gameplay skin elements
│   ├── hitcircle.png
│   ├── approachcircle.png
│   ├── slider.png
│   ├── hit-300.png
│   ├── hit-100.png
│   ├── hit-50.png
│   ├── hit-miss.png
│   └── ...
├── sounds/
│   ├── hit-normal.wav
│   ├── hit-soft.wav
│   └── ...
└── animations/
    └── transitions.toml    — custom transition definitions
```

### Theme metadata (theme.toml)

```toml
[theme]
name = "My Original Theme"
author = "Designer Name"
version = "1.0.0"
api_version = 1
styles = ["modern", "old-skool"]  # which UI styles this theme supports

[colors]
accent = "#FF66AA"
background = "#1A1A2E"
text_primary = "#FFFFFF"
text_secondary = "#AAAAAA"

[fonts]
primary = "fonts/primary.ttf"
mono = "fonts/mono.ttf"

[gameplay]
# Gameplay skin elements (shared between styles)
hitcircle = "gameplay/hitcircle.png"
approachcircle = "gameplay/approachcircle.png"
# ...
```

### Skin vs. theme distinction

**[PROPOSED]** Two distinct customization layers:

| Concept | Scope | Affects |
|---|---|---|
| **Theme** | UI presentation | Menus, song select, settings, results — the "application chrome" |
| **Skin** | Gameplay presentation | Hit objects, HUD, hit effects, sounds — the "game" |

A user might use the default modern theme with a community gameplay
skin, or an old-skool theme with the default skin. The two systems are
independent. Both use the same package format (ZIP + TOML manifest).

### Resource rules (from AGENTS.md §12)

- **No proprietary assets**: themes and skins must be original works.
  The client must not ship with or download copyrighted game assets.
- **Community packages**: a future community repository may distribute
  user-created themes/skins, subject to the same originality rules.
- **Format compatibility**: the client can import `.osk` (osu! skin)
  files for interoperability, but does not redistribute them.

---

## 7. Implementation roadmap

### Phase 0 — Foundation (research complete)

- [x] Application architecture research (`architecture.md`)
- [x] UX principles research (`ux-principles.md`)
- [x] Input handling research (`input.md`)
- [x] Audio/timing research (`audio-timing.md`)
- [x] Rendering research (`rendering.md`)
- [x] Ruleset architecture + interoperability (`rulesets.md`)
- [x] Framework evaluation (`framework-evaluation.md`)
- [x] This architecture proposal (`implementation-roadmap.md`)

### Phase 1 — Core infrastructure

**Goal**: a window opens, the game loop runs, and a triangle renders.

| Task | Crate | Depends on |
|---|---|---|
| Workspace setup, CI, licensing | `nagoya-client` | — |
| Monotonic clock abstraction | `nagoya-client-platform` | — |
| Window + event loop (winit) | `nagoya-client-platform` | — |
| Game loop with fixed timestep | `nagoya-client-loop` | platform |
| wgpu device + surface setup | `nagoya-client-render` | platform |
| Basic sprite rendering | `nagoya-client-render` | — |
| Configuration persistence | `nagoya-client-config` | — |
| **Milestone**: rendered spinning cube at stable frame rate | | |

### Phase 2 — Input and audio

**Goal**: raw mouse input moves a cursor; audio plays with a visible
clock display.

| Task | Crate | Depends on |
|---|---|---|
| Input event queue + timestamps | `nagoya-client-input` | platform |
| Windows Raw Input backend | `nagoya-client-input` | — |
| Linux evdev backend | `nagoya-client-input` | — |
| macOS CGEventTap backend | `nagoya-client-input` | — |
| Coordinate transformation | `nagoya-client-input` | — |
| cpal audio stream + playback | `nagoya-client-audio` | — |
| Audio clock + correlation | `nagoya-client-audio` | platform |
| Symphonia decoder integration | `nagoya-client-audio` | — |
| **Milestone**: mouse cursor tracks raw input; metronome plays with
  drift display | | |

### Phase 3 — Beatmap loading and gameplay (osu! ruleset)

**Goal**: load a .osu file, play it with circles, sliders, and
spinners; judge inputs; show results.

| Task | Crate | Depends on |
|---|---|---|
| .osu file parser | `nagoya-client-beatmap` | — |
| .osz archive extraction | `nagoya-client-beatmap` | — |
| Ruleset trait system | `nagoya-client-gameplay` | — |
| osu! hit object parser | `nagoya-ruleset-osu` | gameplay |
| osu! score processor | `nagoya-ruleset-osu` | gameplay |
| osu! health processor | `nagoya-ruleset-osu` | gameplay |
| osu! gameplay renderer | `nagoya-ruleset-osu` | render |
| osu! input handler | `nagoya-ruleset-osu` | input |
| Gameplay session (shared) | `nagoya-client-gameplay` | — |
| Replay recording | `nagoya-client-replay` | gameplay |
| Basic HUD (score, combo, acc) | `nagoya-client-gameplay` | render |
| Pause / retry / results flow | `nagoya-client-loop` | gameplay |
| **Milestone**: playable osu!standard gameplay loop with scoring | | |

### Phase 4 — Server integration

**Goal**: log in to a Nagoya server, download beatmaps, submit scores.

| Task | Crate | Depends on |
|---|---|---|
| HTTP client + OAuth2 | `nagoya-client-server` | — |
| Lazer API v2 client | `nagoya-client-server` | — |
| Bancho protocol client | `nagoya-client-server` | — |
| Beatmap download + import | `nagoya-client-beatmap` | server |
| Score submission (lazer flow) | `nagoya-client-server` | gameplay |
| Leaderboard display | `nagoya-client-server` | — |
| **Milestone**: online play against a Nagoya server with score
  submission | | |

### Phase 5 — old-skool UI

**Goal**: complete old-skool presentation style.

| Task | Crate | Depends on |
|---|---|---|
| egui + wgpu integration | `nagoya-client-ui-oldskool` | render |
| Main menu screen | `nagoya-client-ui-oldskool` | — |
| Song select (dense list) | `nagoya-client-ui-oldskool` | beatmap |
| Settings screens | `nagoya-client-ui-oldskool` | config |
| Results screen | `nagoya-client-ui-oldskool` | gameplay |
| Beatmap manager | `nagoya-client-ui-oldskool` | beatmap |
| Command palette | `nagoya-client-ui-oldskool` | — |
| **Milestone**: full old-skool client, online + offline playable | | |

### Phase 6 — Additional rulesets

**Goal**: taiko, catch, and mania rulesets playable.

| Task | Crate | Depends on |
|---|---|---|
| taiko ruleset | `nagoya-ruleset-taiko` | gameplay |
| catch ruleset | `nagoya-ruleset-catch` | gameplay |
| mania ruleset | `nagoya-ruleset-mania` | gameplay |
| Ruleset-specific mods | each ruleset crate | — |
| Convert system (cross-ruleset) | `nagoya-client-gameplay` | rulesets |
| **Milestone**: all four rulesets playable | | |

### Phase 7 — modern UI

**Goal**: complete modern presentation style with theme system.

| Task | Crate | Depends on |
|---|---|---|
| Retained-mode UI toolkit | `nagoya-client-ui-modern` | render |
| Widget library (button, list, slider, etc.) | `nagoya-client-ui-modern` | — |
| Theme package loader | `nagoya-client-resources` | — |
| Main menu (hero layout) | `nagoya-client-ui-modern` | — |
| Song select (card carousel) | `nagoya-client-ui-modern` | beatmap |
| Settings (searchable) | `nagoya-client-ui-modern` | config |
| Results (animated) | `nagoya-client-ui-modern` | gameplay |
| Transition system | `nagoya-client-ui-modern` | — |
| **Milestone**: full modern client with theme support | | |

### Phase 8 — Polish and accessibility

**Goal**: production-ready client.

| Task | Crate | Depends on |
|---|---|---|
| Accessibility settings (colorblind, reduced motion, etc.) | all UI crates | — |
| Offset calibration wizard | `nagoya-client-audio` | — |
| Frame time graph + debug overlays | `nagoya-client-render` | — |
| Replay viewer with seek | `nagoya-client-replay` | gameplay |
| Hit error visualization | `nagoya-client-gameplay` | — |
| Performance optimization pass | all | — |
| Documentation + self-hosting guide | docs | — |
| **Milestone**: v0.1.0 release candidate | | |

### Future phases (not committed)

- **Beatmap editor**: in-client beatmap creation and modification.
- **Multiplayer**: real-time multiplayer lobbies (requires server
  support — `nagoya-multiplayer` is planned but not yet created).
- **Spectator**: watch other players live (requires
  `nagoya-spectator` server crate).
- **Mobile platforms**: Android/iOS ports (major platform abstraction
  work).
- **WebAssembly**: browser-based client via wgpu WebGPU backend.
- **Replay sharing platform**: upload/download replays via server.
- **Tournament client**: specialized client for tournament use
  (referee tools, match management).

---

## 8. Behavioral benchmarks and engineering requirements

Measurable osu!stable behavioral benchmarks (input, timing, audio,
navigation, state transitions, interoperability) and the original
nagoya! engineering requirements derived from them — REQ-IN-01…06,
REQ-TI-01…05, REQ-AU-01…03, REQ-UX-01…07, REQ-ST-01…04,
REQ-INT-01…03, with reproducible measurement procedures M1–M6 — are
specified in [stable-behavioral-study.md](stable-behavioral-study.md).
Phase milestones above should be verified against those targets.

## 9. Risk assessment

| Risk | Likelihood | Impact | Mitigation |
|---|---|---|---|
| **wgpu breaking changes** | Medium | High | Pin versions; abstract behind `nagoya-client-render` |
| **Raw input platform gaps** | High (macOS) | Medium | Best-effort macOS; full support Win/Linux; document limitations |
| **Audio latency on some systems** | Medium | High | Adaptive buffer sizing; calibration wizard; WASAPI exclusive option |
| **Custom UI effort underestimate** | Medium | Medium | Prototype early (Phase 7); fall back to egui for modern if needed |
| **Ruleset API design flaws** | Medium | High | Design traits carefully in Phase 3; compile-time versioning catches issues early |
| **Server protocol changes** | Low | Medium | SDK abstraction layer; versioned API client |
| **Scope creep** | High | High | Strict phase gates; no feature work before milestone acceptance |
| **Community asset licensing** | Medium | High | Clear originality rules; no proprietary asset support in official channels |

---

## 10. Success criteria

The nagoya! client v0.1.0 is successful when:

1. **Playable**: a user can download the client, import a .osz
   beatmap, and play osu!standard with accurate judgement and scoring.
2. **Responsive**: input-to-photon latency is competitive with
   existing clients on equivalent hardware (measured via the
   benchmark method in [audio-timing.md](audio-timing.md) §8.5).
3. **Interoperable**: scores submit successfully to a Nagoya server
   via the lazer API v2 flow; beatmaps download and import correctly.
4. **Extensible**: a community member can create a theme package and
   a ruleset plugin without modifying client source code.
5. **Original**: no proprietary UI layouts, assets, or code are
   reproduced. All visual design is original.
6. **Maintainable**: the crate structure follows Nagoya's modular
   philosophy; new contributors can understand and modify individual
   crates independently.

---

## Open research questions

1. **Style switching at runtime**: Should users be able to switch
   between old-skool and modern without restarting? (Proposed: yes,
   via settings — both UI styles are loaded, switch is instant.)
2. **Shared screen implementations**: Which screens should be shared
   between styles vs. style-specific? (Proposed: gameplay, pause, and
   settings-core are shared; main menu, song select, and results are
   style-specific.)
3. **Theme marketplace**: Should Nagoya operate a curated theme/skin
   repository, or defer to community-run indexes?
4. **Performance target**: What is the minimum hardware specification
   for 60 FPS gameplay? (Proposed target: any x86_64 CPU from 2015+
   with integrated graphics.)
5. **Auto-updater**: Should the client include a self-update
   mechanism, or defer to platform package managers?
