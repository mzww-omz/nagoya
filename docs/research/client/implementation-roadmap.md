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
│  │  Event scheduler · Input · Audio · Skin resolver  │  │
│  │  Rulesets · Scoring · Replays · Verification      │  │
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
├── nagoya-client-loop         game loop, scene stack, event scheduler
├── nagoya-client-render       wgpu-based 2D batch renderer
├── nagoya-client-audio        audio clock, streaming, drift correction
├── nagoya-client-input        raw input, event queue, coordinate transform
├── nagoya-client-resources    handle-based registry, job system
├── nagoya-client-config       typed configuration persistence
├── nagoya-client-platform     OS abstraction layer
├── nagoya-client-gameplay     deterministic session + scoring
├── nagoya-client-skin         legacy/original skin resolver and caches
├── nagoya-client-beatmap      .osu/.osz parsing, beatmap management
├── nagoya-client-replay       legacy .osr + native event replays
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
- `nagoya-client-skin` resolves immutable content-hashed packages through an
  explicit provider chain; it never mutates judgement state.
- `nagoya-client-replay` codecs consume canonical gameplay events; gameplay
  does not depend on a replay codec crate.
- Render/audio crates consume gameplay and skin outputs; those outputs do not
  depend on render/audio implementations.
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
    /// Update menu screen state at the UI rate; never gameplay judgement.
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
└── animations/
    └── transitions.toml    — original UI transition definitions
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
```

### Skin vs. theme distinction

**[PROPOSED]** Two distinct customization layers:

| Concept | Scope | Affects |
|---|---|---|
| **Theme** | UI presentation | Menus, song select, settings, results — the "application chrome" |
| **Skin** | Gameplay presentation | Hit objects, HUD, hit effects, sounds — the "game" |

A user might use the default modern theme with a community gameplay
skin, or an old-skool theme with the default skin. The two systems are
independent and use different manifests. Themes use the original
`.nagoya-theme` ZIP + `theme.toml` format above. Gameplay skins use the
legacy `.osk` import profile or an original Nagoya skin package with the
versioned, content-hashed manifest and provider rules in `skinning.md`.
Neither package type may silently redefine the other.

### Resource rules (from AGENTS.md §12)

- **Original Nagoya distribution**: default themes, skins, and fixtures are
  original works. The client must not ship with or download unauthorized
  proprietary assets.
- **User-provided imports**: lawfully obtained `.osk` files and appropriately
  licensed community packages remain local user content and are not
  redistributed by Nagoya.
- **Community packages**: a future community repository may distribute only
  original or appropriately licensed themes/skins.
- **Format compatibility**: the client can import `.osk` (osu! skin)
  files for interoperability, but does not redistribute them.

---

## 7. Implementation roadmap

**Priority rule:** secure skin compatibility, deterministic gameplay, and
verification come before extensive menu or interface development. All
implementation phases below are **[PROPOSED]** and not started; only the
research documents in Phase 0 are complete.

### Phase 0 — Foundation (research complete)

- [x] Application architecture research (`architecture.md`)
- [x] UX principles research (`ux-principles.md`)
- [x] Input handling research (`input.md`)
- [x] Audio/timing research (`audio-timing.md`)
- [x] Rendering research (`rendering.md`)
- [x] Ruleset architecture + interoperability (`rulesets.md`)
- [x] Framework evaluation (`framework-evaluation.md`)
- [x] Stable behavioral study (`stable-behavioral-study.md`)
- [x] Legacy/original skin specification (`skinning.md`)
- [x] Skin compatibility matrix and fixtures (`skin-compatibility.md`)
- [x] Deterministic gameplay engine specification (`gameplay-engine.md`)
- [x] Gameplay/skin verification plan (`gameplay-verification.md`)
- [x] This architecture proposal (`implementation-roadmap.md`)

### Phase 1 — Core infrastructure

**Goal**: a window opens, the event loop runs, and an original test sprite
renders without any menu-framework dependency.

| Task | Crate | Depends on |
|---|---|---|
| Workspace setup, CI, licensing | `nagoya-client` | — |
| Monotonic clock abstraction | `nagoya-client-platform` | — |
| Window + event loop (winit) | `nagoya-client-platform` | — |
| Event scheduler + render projection | `nagoya-client-loop` | platform |
| wgpu device + surface setup | `nagoya-client-render` | platform |
| Basic sprite rendering | `nagoya-client-render` | — |
| Atomic configuration persistence | `nagoya-client-config` | — |
| **Milestone**: original test sprite renders; host stalls do not alter logical event order | | |

### Phase 2 — Input and audio timing

**Goal**: timestamped input moves a cursor; audio plays with a visible,
measured clock-correlation display.

| Task | Crate | Depends on |
|---|---|---|
| Bounded input queue + source/receipt provenance | `nagoya-client-input` | platform |
| Windows Raw Input backend | `nagoya-client-input` | — |
| Linux evdev backend | `nagoya-client-input` | — |
| macOS CGEventTap backend, best-effort | `nagoya-client-input` | — |
| Event-time coordinate transformation | `nagoya-client-input` | — |
| Overflow flag + dropped counter | `nagoya-client-input` | platform |
| Audio stream + playback | `nagoya-client-audio` | — |
| Audio clock + piecewise correlation | `nagoya-client-audio` | platform |
| Output-latency and drift telemetry | `nagoya-client-audio` | — |
| Symphonia decoder integration | `nagoya-client-audio` | — |
| **Milestone**: cursor tracks timestamped input; metronome plays with drift/offset display; overflow is never silent | | |

### Phase 3 — Skin format compatibility and original default skin

**Goal**: securely import legacy skins and resolve an entirely original
default skin through exact, testable provider traces. This phase does not
build application menus.

| Task | Crate | Depends on |
|---|---|---|
| Original synthesized default skin and fixture generator | `nagoya-client-skin` | resources |
| Atomic `.osk` import + traversal/collision/bomb limits | `nagoya-client-skin` | resources |
| Versioned `skin.ini` parser + diagnostics | `nagoya-client-skin` | — |
| Content-hashed immutable package manifest | `nagoya-client-skin` | resources |
| Explicit beatmap/ruleset/user/default provider chain | `nagoya-client-skin` | — |
| SD/HD, animation, color, anchor, and scaling resolver | `nagoya-client-skin` | resources |
| Banked hitsounds and looping-sample metadata | `nagoya-client-skin` | resources |
| Four-ruleset catalog audits + mania keycount configs | tests | skin + public catalogs |
| Missing/malformed fallback + bounded generation caches | `nagoya-client-skin` | resources |
| F00–F11 fixtures + F12 ruleset recipe at S1 | tests | skin |
| **Milestone**: `skin-compatibility.md` §9 exit criteria for the selected profile; no stable claim without same-hash actual-client evidence | | |

### Phase 4 — Deterministic gameplay engine (osu! ruleset)

**Goal**: load an original/.osu beatmap and play circles, sliders, and
spinners through the native event-time profile with deterministic scoring and
replay. Gameplay rendering uses the Phase 3 skin resolver, not a menu UI.

| Task | Crate | Depends on |
|---|---|---|
| `.osu` parser + bounded `.osz` extraction | `nagoya-client-beatmap` | resources |
| Immutable mod compilation pipeline | `nagoya-client-gameplay` | beatmap |
| Ruleset trait system + stable object IDs | `nagoya-client-gameplay` | — |
| Canonical input/deadline scheduler | `nagoya-client-gameplay` | loop/input/clock API |
| osu! object parser + nested dependency graph | `nagoya-ruleset-osu` | gameplay |
| Circle/slider/spinner hit detection + hit policies | `nagoya-ruleset-osu` | gameplay/input |
| Score, combo, health, pass/fail/quit/invalid outcomes | `nagoya-ruleset-osu` | gameplay |
| Native event replay + legacy `.osr` codec | `nagoya-client-replay` | gameplay events |
| Logical hitsound events + generation cleanup | `nagoya-client-gameplay` | skin metadata |
| Sample-frame scheduling + voice cleanup | `nagoya-client-audio` | gameplay events/skin |
| Overflow → `invalid_overflow` + ranked-submission block | `nagoya-client-gameplay` | input |
| Pause/resume/retry/focus/results state machine | `nagoya-client-gameplay` | — |
| Original skin-driven gameplay renderer | `nagoya-client-render` | skin/ruleset |
| **Milestone**: playable native osu!standard loop; identical input produces identical canonical hashes at every render schedule | | |

### Phase 5 — Gameplay and skin verification

**Goal**: prove the Phase 3/4 contracts before investing in extensive UI.

| Task | Crate / tooling | Depends on |
|---|---|---|
| G00–G21 independent deterministic tests | gameplay/ruleset tests | Phases 3–4 |
| V-TIME/V-FPS/V-IN/V-AUD telemetry + CSV export | `nagoya-client` diagnostics | Phases 2–4 |
| Partition-invariance + native replay corpus | `nagoya-client-replay` tests | gameplay |
| Legacy codec/malformed/quantization fixtures | `nagoya-client-replay` tests | replay |
| Frame-pacing/input/audio reference-host benchmarks | `tools/client-lab/` | telemetry |
| Stable/lazer boundary, input, replay, and skin comparisons | `tools/client-lab/` + authorized clients | fixture hashes |
| V-SKIN gameplay-isolation tests under asset load | gameplay/skin tests | Phases 3–4 |
| **Milestone**: `gameplay-verification.md` §7 and `skin-compatibility.md` §9 exit criteria; unresolved items remain explicit limitations | | |

### Phase 6 — Server integration

**Goal**: log in to a Nagoya server, download beatmaps, and submit only valid,
reproducible scores with explicit profile/ranking identity.

| Task | Crate | Depends on |
|---|---|---|
| HTTP client + OAuth2 | `nagoya-client-server` | — |
| Lazer API v2 client | `nagoya-client-server` | — |
| Bancho protocol client | `nagoya-client-server` | — |
| Beatmap download + verified import | `nagoya-client-beatmap` | server |
| Score submission with profile/mod/replay hashes | `nagoya-client-server` | verified gameplay |
| Leaderboard display with separate ranking partitions | `nagoya-client-server` | — |
| **Milestone**: online play against Nagoya; invalid/overflow sessions are never submitted as ranked plays | | |

### Phase 7 — Additional rulesets

**Goal**: taiko, catch, and mania rulesets playable with their own timing,
input, scoring, replay, and skin profiles.

| Task | Crate | Depends on |
|---|---|---|
| taiko ruleset + skin/sample catalog | `nagoya-ruleset-taiko` | verified gameplay/skin |
| catch ruleset + skin/catalog | `nagoya-ruleset-catch` | verified gameplay/skin |
| mania ruleset + keycount/rate-window profiles | `nagoya-ruleset-mania` | verified gameplay/skin |
| Ruleset-specific mods | each ruleset crate | gameplay |
| Conversion system (cross-ruleset) | `nagoya-client-gameplay` | rulesets |
| Per-ruleset G/V verification matrices | ruleset tests | Phase 5 harness |
| **Milestone**: all four rulesets meet their declared native/profile acceptance criteria | | |

### Phase 8 — old-skool UI

**Goal**: complete the original old-skool presentation only after skin,
gameplay, and verification gates pass.

| Task | Crate | Depends on |
|---|---|---|
| egui + wgpu integration | `nagoya-client-ui-oldskool` | render |
| Main menu screen | `nagoya-client-ui-oldskool` | — |
| Song select (dense list) | `nagoya-client-ui-oldskool` | beatmap |
| Settings screens | `nagoya-client-ui-oldskool` | config |
| Results screen | `nagoya-client-ui-oldskool` | verified gameplay |
| Beatmap/skin manager | `nagoya-client-ui-oldskool` | beatmap/skin |
| Command palette + keyboard coverage tests | `nagoya-client-ui-oldskool` | — |
| **Milestone**: full original old-skool client, online + offline playable | | |

### Phase 9 — modern UI

**Goal**: complete the original modern presentation and independent theme
system without changing verified gameplay hashes.

| Task | Crate | Depends on |
|---|---|---|
| Retained-mode UI toolkit | `nagoya-client-ui-modern` | render |
| Widget library (button, list, slider, etc.) | `nagoya-client-ui-modern` | — |
| Original `.nagoya-theme` loader | `nagoya-client-resources` | — |
| Main menu (original hero layout) | `nagoya-client-ui-modern` | — |
| Song select (original card layout) | `nagoya-client-ui-modern` | beatmap |
| Settings (searchable) | `nagoya-client-ui-modern` | config |
| Results (original transitions) | `nagoya-client-ui-modern` | verified gameplay |
| Reduced-motion/transition system | `nagoya-client-ui-modern` | — |
| **Milestone**: full original modern client with independent theme support and unchanged gameplay hashes | | |

### Phase 10 — Polish and accessibility

**Goal**: production-ready client.

| Task | Crate | Depends on |
|---|---|---|
| Accessibility settings (colorblind, reduced motion, etc.) | all UI crates | Phases 8–9 |
| Offset calibration wizard | `nagoya-client-audio` | verified timing |
| Frame time graph + debug overlays | `nagoya-client-render` | telemetry |
| Replay viewer with deterministic seek | `nagoya-client-replay` | verified replay |
| Hit error visualization | `nagoya-client-gameplay` | verified judgement |
| Performance optimization with before/after V-metrics | all | Phase 5 baselines |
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

The primary acceptance contracts are:

- [skin-compatibility.md](skin-compatibility.md) §7–§9 — exact skin traces,
  security/cache requirements, actual-client method, and milestone exit;
- [gameplay-engine.md](gameplay-engine.md) §12–§13 — proposed engineering
  targets and independent G00–G21 deterministic cases;
- [gameplay-verification.md](gameplay-verification.md) §1, §4, and §7 —
  V-metric thresholds, reproducible procedures, evidence levels, and exit
  criteria.

[stable-behavioral-study.md](stable-behavioral-study.md) supplies supplementary
REQ-IN/TI/AU/UX/ST/INT requirements and M1–M6 laboratory procedures. Phases
3–5 must satisfy their declared gates before the extensive UI work in Phases
8–9; unmet items remain explicit limitations rather than invisible debt.

## 9. Risk assessment

| Risk | Likelihood | Impact | Mitigation |
|---|---|---|---|
| **wgpu breaking changes** | Medium | High | Pin versions; abstract behind `nagoya-client-render` |
| **Raw input platform gaps** | High (macOS) | High | Best-effort macOS; validate Win/Linux/macOS timestamp provenance; document limitations |
| **Audio latency on some systems** | Medium | High | Measured backend selection; adaptive buffering; calibration wizard; wired loopback benchmarks |
| **Skin parser/security ambiguity** | Medium | High | Bounded atomic import; independent F-fixtures; explicit profiles; no host-dependent lookup |
| **Timing/replay nondeterminism** | Medium | High | Canonical event ordering; partition-invariance and replay-hash gates before UI |
| **Actual-client measurement limits** | High | Medium | Record uncertainty; classify BLOCKED/NOT TESTED honestly; never infer stable behavior from lazer |
| **Custom UI effort underestimate** | Medium | Medium | Prototype only after Phase 5 gates (Phase 9); fall back to egui for modern if needed |
| **Ruleset API design flaws** | Medium | High | Design traits carefully in Phases 4/7; compile-time versioning and per-ruleset verification |
| **Server protocol changes** | Low | Medium | SDK abstraction layer; versioned API client |
| **Scope creep** | High | High | Strict phase gates; no menu feature work before skin/gameplay/verification acceptance |
| **Community asset licensing** | Medium | High | Original default/distribution; appropriately licensed community packages; no unauthorized redistribution |

---

## 10. Success criteria

The nagoya! client v0.1.0 is successful when:

1. **Playable**: a user can download the client, import a .osz
   beatmap, and play osu!standard with accurate profile-declared judgement
   and scoring.
2. **Responsive**: input-to-photon latency meets the V-IN non-inferiority
   target against a valid same-host baseline, with uncertainty reported.
3. **Deterministic**: native input/replay produces identical canonical hashes
   across supported render schedules and hosts.
4. **Skin-compatible**: selected skin fixtures pass exact S1 traces; every
   stable/lazer compatibility claim has the required actual-client evidence.
5. **Interoperable**: valid scores submit successfully to a Nagoya server
   via the lazer API v2 flow with explicit profile/mod/replay identity;
   beatmaps download and import correctly; invalid sessions are not ranked.
6. **Extensible**: a community member can create an independent theme package
   and a ruleset plugin without modifying client source code.
7. **Original**: no proprietary UI layouts, assets, or code are reproduced.
   Default visual identity, skins, and fixtures are original.
8. **Maintainable**: the crate structure follows Nagoya's modular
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
4. **Performance target**: What minimum host meets the V-FPS/V-IN/V-AUD
   thresholds? No hardware generation is assumed until reference-host
   benchmarks are recorded.
5. **Auto-updater**: Should the client include a self-update
   mechanism, or defer to platform package managers?
6. **Compatibility evidence**: Which stable boundary, spinner, hit-policy,
   and skin OPEN items can be closed with authorized actual-client fixtures?
   Track them in `gameplay-verification.md` §8 and
   `skin-compatibility.md` §3 rather than assuming an answer.

---

## 11. Phase II prioritized implementation roadmap (2026-12-21)

Derived from `skinning.md` §16, `skin-implementation-gap-analysis.md`,
`interaction-feedback.md`, `motion-system.md` §11 and
`perceptual-performance.md`. Priorities: **P0** existing content
compatibility failure; **P1** major presentation/interaction issue;
**P2** uncommon/edge case; **P3** optional modernization. Each item
preserves the crate boundaries of ADR-0015/ADR-0017.

### 11.1 P0 — compatibility correctness

1. **Skin config defaults/types** (GAP-P04, P06, P07, P08, P11/P19,
   P12): fix `HitCircleOverlap` default (-2), `AnimationFramerate`
   timing semantics, combo colour list profiles, `CustomComboBurstSounds`
   collection, full `[Mania]` key set with keyed/optional model and
   coordinate transforms. Tests: extend F00–F09 conformance; profile
   matrix; golden mania transforms.
2. **Registry breadth + metadata** (GAP-R01–R05, R20, R22): full
   catalog tables (47/32/18/33 gameplay + 161 Interface + 107 concrete
   sounds), per-element origin/anchor/blend/size/version/timing/loop
   metadata, correct pippidon/catcher names, cursor family, animation
   timing classes and separators. Tests: catalog-coverage assertions +
   F02/F04/F12/F15–F17 fixtures.
3. **Sample lookup parity** (GAP-R07): `taiko-` prefix, `Gameplay/`
   prefix/basename fallback, custom-bank filtering, layered suppression,
   loop metadata; tests with marker tones.
4. **Beatmap-local skin provider** (GAP-R14): `.osu`-based config,
   disabled HD/version/mania config, offset-inclusive combo index,
   independent skin/colour/hitsound switches; real `.osz` fixtures.

### 11.2 P1 — presentation/interaction quality

5. **Cache-backed resolution** (GAP-R21/R18): encoded/decoded/plan
   caches keyed by package hash/generation; remove per-lookup PNG
   decode from hot path; benchmark before/after (current 1024² lookup
   ~0.73 ms MEASURED).
6. **Motion core** (GAP-I01, `motion-system.md` §11): implement
   `MotionCore`/curves/state machines/config/accessibility with MT-01…MT-12
   headless tests; keep chrome motion separate from skin timing.
7. **Interaction feedback router** (GAP-I02, `interaction-feedback.md`):
   typed feedback events, press/release/focus/repeat/deferral rules,
   pending indicator, loading/error states; IT-01…IT-10 tests.
8. **Backend instrumentation/perceptual targets** (GAP-I03,
   `perceptual-performance.md`): frame-time histogram, input telemetry,
   texture-upload timing, audio lateness/underrun/drift counters,
   PP-01…PP-08 procedures; establish 60/120/144/240 Hz budgets on
   reference hosts.

### 11.3 P2 — edge cases and robustness

9. Profile-selected parsing divergences (GAP-P01–P05, P13, P16):
   explicit `strict` / `legacy-public` / `lazer-reference` /
   `stable-compat` selection; never silently blend.
10. Resolution edge cases (GAP-R09–R13, R15–R17): case fallback,
    root-folder policy, interlaced/palette/16-bit PNG, jpg formats,
    spinner style gates, slider coherence rules.
11. `AllowTransparentColours` (GAP-P17) after evidence; palette/16-bit
    transparency detection (GAP-R12, macOS/Wine F13 corroboration).

### 11.4 P3 — optional modernization / deferred

12. `TriangleColours`/unknown stable maps as diagnostics (GAP-P18);
    reload shortcut UI + M12 reload-scope matrix (GAP-S01, F14
    inconclusive); interface sound wiring; theme/skin selection UI;
    accessibility shortcut editor.

### 11.5 Verification gates

- Headless conformance suite (existing 218 tests across skin/render/
  input/audio) extended with new fixture families and property tests.
- REA/binary evidence index updated when new metadata is acquired; no
  decompilation/asset extraction.
- Actual-client procedures executed per `skin-behavioral-tests.md` §4
  and classified PASS/FAIL/BLOCKED/NOT TESTED; macOS/Wine observations
  remain host-specific, Windows target/readable binary evidence remains
  source of truth.
- No proprietary assets or copied code committed (ADR-0017).


## 12. Phase III implementation status (2026-12-21)

Implementation branch `feat/client-playable-foundation` (from merged Phase II
`main`) delivers the playable foundation described above:

- **Phase A**: full catalog registry (398 rows), typed config + profiles,
  full mania keys/transforms, sample parity, beatmap-local provider,
  bounded content-keyed decode/lookup caches, original geometric default skin.
- **Phase B**: wgpu 30 GPU backend (Metal/Vulkan/DX12/GL) with batched quads,
  alpha/additive blends, clips/transforms, original stroke font, bounded GPU
  texture cache, offscreen smoke/readback; `RecordingRenderer` retained.
- **Phase C**: interactive original winit client — main menu, song library /
  search, import (UI/CLI/drag-drop), skin selector/preview, settings,
  playable original diagnostic map, pause/resume/retry/quit, results + saved
  verified NGRP replay, settings/motion persistence.
- **Phase D**: shared motion core (curves/interruptible machines/focus/
  accessibility) and interaction feedback router; MT/IT headless tests.
- **Phase E**: cpal output backend/mixer/audio clock/bounded WAV decoder and
  skin-supplied sample/music wiring; input telemetry and repeat filtering.

Evidence, performance measurements, runtime observations and explicit
limitations are recorded in `docs/verification/client-playable-foundation.md`.
The research unknowns and deferred items above are not silently closed;
stable actual-client conformance remains subject to ADR-0006/ADR-0017 lab
procedures.
