# Framework evaluation

Evaluation of rendering, audio, input, and UI frameworks for the
nagoya! client. Each framework is assessed on **licensing**,
**maintenance**, **performance**, and **portability** — the four
criteria from the research mandate. Recommendations follow Nagoya's
principles: AGPL-3.0-only project license, safe Rust, small composable
crates, and long-term maintainability.

Evidence labels: **[OBSERVED]** cited source, **[ESTABLISHED]** standard
practice, **[PROPOSED]** original Nagoya design, **[UNVERIFIED]** capability
claim requiring pinned-version documentation or a host benchmark.

---

## 1. Evaluation methodology

Each framework is scored 1–5 on four axes:

| Axis | What it measures |
|---|---|
| **Licensing** | Compatibility with AGPL-3.0-only; permissiveness for the ecosystem |
| **Maintenance** | Release cadence, bus factor, community size, issue response time |
| **Performance** | Runtime efficiency, latency characteristics, resource usage |
| **Portability** | Platform support (Windows, Linux, macOS; tier-2 platforms) |

Scores are **[OBSERVED]** from crate metadata, repository activity, and
community reports as of the research date. They are point-in-time
assessments, not permanent judgments.

---

## 2. Rendering frameworks

| Framework | License | Maintenance | Performance | Portability | Verdict |
|---|---|---|---|---|---|
| **wgpu** | MIT/Apache-2.0 (5/5) | Active, gfx-rs + Mozilla (5/5) | Near-native (4/5) | Vulkan/Metal/D3D12/GL/WebGPU (5/5) | **Primary choice** |
| **vulkano** | MIT/Apache-2.0 (5/5) | Active but smaller (3/5) | Native Vulkan (5/5) | Vulkan only (2/5) | Fallback for Vulkan-specific needs |
| **ash** | MIT/Apache-2.0 (5/5) | Active (4/5) | Raw Vulkan (5/5) | Vulkan only (2/5) | Too low-level for direct use |
| **glium** | Apache-2.0 (5/5) | Maintenance mode (2/5) | OpenGL (3/5) | OpenGL only (3/5) | Not recommended for new projects |
| **macroquad** | MIT (5/5) | Active (4/5) | OpenGL (3/5) | GL/WebGL (3/5) | Prototyping only |
| **bevy** | MIT/Apache-2.0 (5/5) | Very active (5/5) | Good (4/5) | wgpu backends (5/5) | Too heavy; full engine |
| **SDL3** | zlib (5/5) | Very active (5/5) | Good (4/5) | Excellent (5/5) | Alternative windowing/input layer |

### Recommendation: wgpu

**[PROPOSED]** wgpu is the clear primary choice:

- **Licensing**: MIT/Apache-2.0 dual license is fully compatible with
  AGPL-3.0-only (permissive licenses are compatible with copyleft).
- **Maintenance**: backed by Mozilla and the gfx-rs community; used in
  production by Firefox (WebGPU), Bevy, and many others.
- **Performance**: abstraction overhead is negligible for 2D workloads.
  The CPU-side cost is draw call submission, which Nagoya controls
  through batching.
- **Portability**: the only Rust graphics crate that covers all three
  desktop platforms with modern APIs (Vulkan on Windows/Linux, Metal
  on macOS, D3D12 on Windows).

**Risk**: WebGPU spec evolution may cause breaking changes between
wgpu major versions. Mitigation: pin wgpu version and budget for
periodic upgrades.

---

## 3. Audio libraries

| Library | License | Maintenance | Performance | Portability | Verdict |
|---|---|---|---|---|---|
| **cpal** | Apache-2.0/MIT (5/5) | Active (4/5) | Lowest latency (5/5) | Win/Linux/macOS (5/5) | **Backend layer** |
| **rodio** | MIT/Apache-2.0 (5/5) | Active (4/5) | Good (3/5) | Via cpal (5/5) | Too high-level for rhythm game |
| **kira** | MIT/Apache-2.0 (5/5) | Active (4/5) | Good (4/5) | Via cpal (5/5) | Candidate for music playback |
| **bevy_audio** | MIT/Apache-2.0 (5/5) | Active (5/5) | Good (3/5) | Via rodio/cpal (5/5) | Bevy-only; not applicable |
| **fundsp** | MIT/Apache-2.0 (5/5) | Active (3/5) | DSP-focused (4/5) | Pure Rust (5/5) | DSP effects, not playback |
| **symphonia** | MPL-2.0 (4/5) | Active (4/5) | Decoding (4/5) | Pure Rust (5/5) | **Decoder choice** |

### Recommendation: cpal + custom audio engine

**[PROPOSED]** The audio stack has three layers:

1. **Decoder**: `symphonia` (MPL-2.0, compatible with AGPL) for
   MP3/OGG/FLAC/WAV decoding. Pure Rust, no C dependencies.
   Alternative: `lewton` (OGG), `minimp3` (MP3), `claxon` (FLAC) for
   format-specific decoding.
2. **I/O**: `cpal` for cross-platform audio stream access. Provides
   WASAPI (Windows), CoreAudio (macOS), ALSA/JACK (Linux).
   **Limitation to verify**: cpal's pinned-version API may not expose WASAPI
   exclusive mode or hardware timestamps directly — these may need custom
   platform code (see [audio-timing.md](audio-timing.md) §1).
3. **Engine**: custom `nagoya-client-audio` crate implementing the
   audio clock, drift correction, latency compensation, and adaptive
   buffering described in [audio-timing.md](audio-timing.md).

**Why not rodio or kira?** **[UNVERIFIED]** Evaluate their pinned-version
clock-position and buffering APIs before rejecting them; general-purpose
playback alone is not evidence that rhythm-game timing is impossible.
Building on cpal directly is a **[PROPOSED]** way to control the
timing-critical path, subject to backend benchmarks.

**Platform-specific enhancements**:
- Windows: custom WASAPI exclusive mode backend (bypassing cpal) for
  lowest latency.
- Linux: custom ALSA direct backend with `snd_pcm_status_get_tstamp`
  for hardware timestamps.
- macOS: CoreAudio via `coreaudio-rs` with
  `AudioDeviceGetCurrentTime` for hardware clock access.

---

## 4. Input libraries

| Library | License | Maintenance | Performance | Portability | Verdict |
|---|---|---|---|---|---|
| **winit** | Apache-2.0 (5/5) | Very active (5/5) | Good (4/5) | Excellent (5/5) | **Windowing + basic input** |
| **gilrs** | Apache-2.0/MIT (5/5) | Active (3/5) | Good (4/5) | Win/Linux/macOS (4/5) | **Gamepad support** |
| **evdev** | Apache-2.0/MIT (5/5) | Active (3/5) | Raw (5/5) | Linux only (2/5) | Linux raw input backend |
| **rdev** | MIT (5/5) | Moderate (3/5) | Good (3/5) | Win/Linux/macOS (4/5) | Global hotkeys; no timestamps |
| **windows-sys** | MIT/Apache-2.0 (5/5) | Very active (5/5) | Raw (5/5) | Windows only (1/5) | Windows Raw Input backend |
| **core-graphics** | Apache-2.0 (5/5) | Active (3/5) | Raw (4/5) | macOS only (1/5) | macOS CGEventTap backend |

### Recommendation: winit + custom raw input layer

**[PROPOSED]**

- **Windowing and basic input**: `winit` (v0.30+). Handles window
  creation, event loop, keyboard/mouse events, and basic windowing
  across all three platforms.
- **Gamepad**: `gilrs` for gamepad/controller support.
- **Raw input**: custom `nagoya-input-raw` crate with platform-specific
  backends:
  - Windows: `windows-sys` → Raw Input API with `RIDEV_NOLEGACY`.
  - Linux: `evdev` crate → `/dev/input/event*` direct access.
  - macOS: `core-graphics` → `CGEventTap` with `mach_absolute_time`
    timestamps.

**Gap analysis**: no existing Rust crate is assumed to provide unified raw
input with validated source/receipt timestamp provenance across all three
desktop platforms. Verify current crate APIs and host behavior before
claiming the gap; it is a candidate for an independent crate (see
[input.md](input.md) §9).

---

## 5. UI frameworks

| Framework | License | Maintenance | Performance | Portability | Mode | Verdict |
|---|---|---|---|---|---|---|
| **egui** | MIT/Apache-2.0 (5/5) | Very active (5/5) | Fast (4/5) | Excellent incl. WASM (5/5) | Immediate | **old-skool UI** |
| **iced** | MIT/Apache-2.0 (5/5) | Active (4/5) | Good (3/5) | Good (4/5) | Retained (Elm) | Candidate for modern UI |
| **Slint** | GPL-3.0/Proprietary (2/5) | Stable (4/5) | Good (4/5) | Excellent incl. embedded (5/5) | Declarative | License concern |
| **GPUI** | Apache-2.0 (5/5) | Active (Zed/Discord) (4/5) | Fast (4/5) | macOS-first, others evolving (3/5) | Retained | Platform-limited |
| **Tauri** | MIT/Apache-2.0 (5/5) | Very active (5/5) | Web-dependent (3/5) | Excellent (5/5) | Web-based | Not for game UI |
| **Dioxus** | MIT/Apache-2.0 (5/5) | Active (4/5) | Good (3/5) | Excellent incl. mobile (5/5) | Virtual DOM | Overkill for game |
| **Custom** | AGPL-3.0 (5/5) | Nagoya (5/5) | Tunable (5/5) | Full (5/5) | Either | **modern UI** |

### Licensing deep-dive: Slint

**[OBSERVED]** Slint is dual-licensed under GPL-3.0 and a proprietary
license. GPL-3.0 is **incompatible** with AGPL-3.0-only for combined
works (both are strong copyleft with different terms). Using Slint
would require either:
- Purchasing a proprietary Slint license, or
- Relicensing Nagoya under GPL-3.0 (violates project policy), or
- Avoiding Slint entirely.

**Verdict**: Slint is excluded on licensing grounds.

### Recommendation: two UI stacks for two presentation styles

**[PROPOSED]** The two presentation styles (old-skool and modern) have
different UI needs, justifying different frameworks:

#### nagoya! old-skool → egui

- **Immediate mode** matches the lightweight, low-overhead philosophy.
- Renders directly through wgpu (egui-wgpu backend).
- Minimal abstractions; the UI is rebuilt each frame from state —
  simple to reason about.
- Excellent for dense, keyboard-driven interfaces (song select lists,
  settings panels).
- Low binary size contribution.

#### nagoya! modern → custom retained-mode UI on wgpu

**[PROPOSED]** Rather than adopting iced or GPUI, build a lightweight
retained-mode UI toolkit tailored to rhythm game needs:

```rust
pub trait Widget {
    fn layout(&mut self, ctx: &LayoutContext) -> Size;
    fn draw(&self, ctx: &DrawContext);
    fn handle_event(&mut self, event: &UiEvent) -> EventResult;
}

pub struct UiTree {
    root: Box<dyn Widget>,
    focused: Option<WidgetId>,
    // ...
}
```

**Rationale for custom UI:**

- **Specific needs**: rhythm game UIs need animation-driven transitions,
  skinable widgets, and tight integration with the game loop — none of
  which off-the-shelf frameworks prioritize.
- **Theme packages**: the modern style's extensibility requires a UI
  toolkit that supports theme-driven styling at its core, not bolted on.
- **Control**: full control over input handling, focus management, and
  rendering integration.
- **Effort trade-off**: a focused widget set (button, list, slider,
  text input, panel, scroll view) is achievable; a general-purpose UI
  framework is not the goal.

**Alternative considered — iced**: iced's Elm architecture is clean and
productive, but its widget set and styling model don't align with
skinable rhythm game UIs. The abstraction cost (message passing, subtree
reconciliation) is unnecessary for a game UI where the entire screen
is often custom-drawn.

---

## 6. Supporting libraries

| Purpose | Crate | License | Notes |
|---|---|---|---|
| Async runtime | `tokio` | MIT (5/5) | For network I/O, not game loop |
| HTTP client | `reqwest` | MIT/Apache-2.0 (5/5) | Server API communication |
| Serialization | `serde` + `serde_json` | MIT/Apache-2.0 (5/5) | Config, API models |
| Config format | `toml` | MIT/Apache-2.0 (5/5) | User configuration |
| Logging | `tracing` | MIT (5/5) | Structured logging |
| Error handling | `thiserror` | MIT/Apache-2.0 (5/5) | Typed errors (already used) |
| CLI parsing | `clap` | MIT/Apache-2.0 (5/5) | Command-line interface |
| Directory paths | `dirs` | MIT/Apache-2.0 (5/5) | Platform config/data dirs |
| Image decoding | `image` | MIT/Apache-2.0 (5/5) | PNG/JPEG/WebP decoding |
| Audio decoding | `symphonia` | MPL-2.0 (4/5) | MP3/OGG/FLAC/WAV |
| ZIP archives | `zip` | MIT (5/5) | .osz/.osk extraction |
| LZMA | `lzma-rs` | MIT/Apache-2.0 (5/5) | .osr replay decompression |
| MD5 | `md5` | MIT/Apache-2.0 (5/5) | Beatmap/replay checksums |
| Text layout | `cosmic-text` | Apache-2.0 (5/5) | MSDF text rendering |
| Fuzzy search | `nucleo` | MIT (5/5) | Song select search |
| Bitflags | `bitflags` | MIT/Apache-2.0 (5/5) | Mod bitmasks, button states |

All listed licenses are compatible with AGPL-3.0-only. MPL-2.0
(symphonia) is file-level copyleft, compatible with AGPL when the
MPL-licensed files remain under MPL.

---

## 7. Summary: recommended stack

**[PROPOSED]**

```text
┌──────────────────────────────────────────────────┐
│                  nagoya! client                   │
├──────────────────────────────────────────────────┤
│  UI: egui (old-skool) / custom retained (modern)  │
│  Rendering: wgpu + custom 2D batch renderer       │
│  Audio I/O: cpal + custom platform backends       │
│  Audio decode: symphonia                          │
│  Windowing: winit                                 │
│  Raw input: custom (windows-sys / evdev /         │
│             core-graphics backends)               │
│  Gamepad: gilrs                                   │
│  Network: reqwest + tokio                         │
│  Config: serde + toml                             │
│  Text: cosmic-text (MSDF)                         │
│  Search: nucleo                                   │
├──────────────────────────────────────────────────┤
│  Platform: Windows / Linux / macOS (x86_64 +      │
│            aarch64)                               │
│  License: AGPL-3.0-only                           │
│  Rust: 1.85+ (workspace MSRV)                     │
└──────────────────────────────────────────────────┘
```

### Dependency count estimate

| Category | Crates | Approx. transitive deps |
|---|---|---|
| Rendering (wgpu) | 1 | ~30 |
| Windowing (winit) | 1 | ~15 |
| Audio (cpal + symphonia) | 2 | ~10 |
| Input (gilrs + platform) | 4 | ~10 |
| UI (egui) | 1 | ~5 |
| Network (reqwest + tokio) | 2 | ~40 |
| Serialization (serde + toml + json) | 3 | ~10 |
| Utilities (image, zip, lzma, etc.) | 8 | ~20 |
| **Total direct** | **~22** | **~140 transitive** |

This is significantly lighter than a full engine (Bevy has 200+
transitive dependencies) and aligns with Nagoya's philosophy of small,
composable crates.

---

## 8. Frameworks explicitly rejected

| Framework | Reason for rejection |
|---|---|
| **Slint** | GPL-3.0 license incompatible with AGPL-3.0-only |
| **Tauri** | Web-based UI inappropriate for low-latency game rendering |
| **Bevy** | Full ECS engine; too heavy, wrong abstraction level |
| **Unity/Godot** | Not Rust; violates Rust-first principle; proprietary (Unity) |
| **Qt** | C++ framework; licensing complexity (LGPL/GPL/commercial) |
| **SDL2** | C library; SDL3 is preferred for new projects |
| **OpenGL direct** | Legacy API; wgpu's OpenGL backend suffices for fallback |
| **rodio/kira** | Too high-level; don't expose audio clock precision needed |
| **GPUI** | macOS-first; other platforms immature; Zed-specific API |

---

## Open research questions

1. **wgpu version pinning**: How aggressively should wgpu be pinned?
   Too aggressive and security fixes are missed; too loose and
   breaking changes disrupt development.
2. **Custom UI vs. iced for modern**: The custom UI proposal is a
   significant undertaking. Should a prototype be built to validate
   the effort estimate before committing?
3. **cpal limitations**: Do pinned cpal APIs lack exclusive mode /
   hardware timestamp support on each target backend, and at what point does
   that justify maintaining fully custom platform audio backends?
4. **WASM port**: Could the client target browsers via wgpu's WebGPU
   backend and winit's WASM support? What would be lost (raw input,
   file system access)?
5. **Dependency audit process**: What process should govern adding new
   dependencies? (Proposed: same review standard as the server —
   license check, maintenance check, necessity justification.)
