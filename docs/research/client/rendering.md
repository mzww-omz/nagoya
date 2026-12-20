# Rendering research

Investigation of rendering pipeline architecture for a 2D rhythm game
client: pipeline design, framework comparison, frame pacing, batching,
texture management, and the proposed `nagoya-client-render` crate.

Evidence labels: **[OBSERVED]** cited source, **[ESTABLISHED]** standard
practice, **[PROPOSED]** original Nagoya design.

---

## 1. Rendering requirements for a rhythm game

**[ESTABLISHED]** A 2D rhythm game has distinct rendering requirements
compared to a 3D game:

| Requirement | Details |
|---|---|
| **Primitive types** | Sprites (textured quads), circles, lines, text |
| **Object count** | 100–2000 visible hit objects simultaneously |
| **Frame rate** | 60–1000+ FPS (uncapped for competitive players) |
| **Latency** | Render-to-photon must be minimized; prediction used |
| **Resolution** | 640×480 to 7680×4320 (8K); DPI-aware |
| **Transparency** | Heavy alpha blending (approach circles, fades, dim) |
| **Text rendering** | Score, combo, judgement text — dynamic, high-frequency updates |

**[OBSERVED]** osu!stable renders at up to several thousand FPS on
high-end hardware (uncapped). osu!lazer caps at 1000 Hz ("Basically
Unlimited"). Both use batched 2D sprite rendering with texture atlases.

---

## 2. Pipeline architecture

### Proposed multi-pass pipeline

**[PROPOSED]** The nagoya! rendering pipeline consists of four passes:

```text
┌─────────────────────────────────────────────────────┐
│  Pass 0: Background                                  │
│  ├── Beatmap background image (dimmed)               │
│  ├── Storyboard elements (if enabled)                │
│  └── Fullscreen quad — 1 draw call                   │
├─────────────────────────────────────────────────────┤
│  Pass 1: Playfield                                   │
│  ├── Hit objects (circles, sliders, spinners, notes) │
│  ├── Approach circles / indicators                   │
│  ├── Hit effects (explosions, judgement text)        │
│  └── Batched by texture atlas — target: <50 draws    │
├─────────────────────────────────────────────────────┤
│  Pass 2: HUD                                         │
│  ├── Score, combo, accuracy display                  │
│  ├── Health bar, progress bar                        │
│  ├── Mod icons, key overlay                          │
│  └── UI framework render — target: <20 draws         │
├─────────────────────────────────────────────────────┤
│  Pass 3: Overlay                                     │
│  ├── Pause menu, settings (when open)                │
│  ├── Notifications, tooltips                         │
│  └── FPS counter, debug info                         │
└─────────────────────────────────────────────────────┘
```

Each pass renders to the same swapchain image with load/store ops
configured to preserve previous passes (no intermediate render targets
needed for the default pipeline).

### Draw call budget

**[ESTABLISHED]** Modern GPUs handle thousands of draw calls per frame,
but each draw call has CPU overhead. For consistent frame pacing at
1000+ FPS, the CPU-side render cost must be minimized:

| Pass | Target draw calls | Strategy |
|---|---|---|
| Background | 1–3 | Fullscreen quad + storyboard batch |
| Playfield | < 50 | Texture atlas batching, instanced rendering |
| HUD | < 20 | UI framework batching |
| Overlay | < 10 | Only when visible |
| **Total** | **< 100** | Comfortable at 1000+ FPS |

---

## 3. Framework comparison

### Overview

| Framework | API abstraction | Backends | License | 2D suitability |
|---|---|---|---|---|
| **wgpu** | WebGPU-style | Vulkan, Metal, D3D12, OpenGL, WebGPU | MIT/Apache-2.0 | Excellent |
| **vulkano** | Safe Vulkan wrapper | Vulkan only | MIT/Apache-2.0 | Good (desktop only) |
| **ash** | Raw Vulkan bindings | Vulkan only | MIT/Apache-2.0 | Low-level, manual |
| **glium** | Safe OpenGL wrapper | OpenGL only | Apache-2.0 | Good (legacy) |
| **macroquad** | High-level 2D | OpenGL, WebGL | MIT | Rapid prototyping |
| **bevy** | ECS game engine | wgpu-based | MIT/Apache-2.0 | Full engine |
| **SDL3 + gpu** | C library bindings | Multiple | zlib | Good |

### Detailed analysis

#### wgpu — recommended primary

**[OBSERVED]** wgpu is the most widely adopted Rust graphics crate for
new projects (2024–2025). It provides:

- **Cross-platform**: Vulkan, Metal, D3D12, OpenGL (via
  `wgpu-hal`), and WebGPU for WASM.
- **Safe API**: no `unsafe` required for normal use; validation layers
  catch errors at API time.
- **WGSL shaders**: shaders written in WGSL, translated to SPIR-V,
  MSL, HLSL, or GLSL by Naga. No external shader compiler needed.
- **Modern features**: compute shaders, bind groups, render bundles.
- **Active maintenance**: backed by Mozilla and the gfx-rs community.

**[OBSERVED]** Performance: wgpu is now competitive with native Vulkan
for most workloads. Benchmarks show wgpu closing the gap with Vulkan on
compute workloads (gfx-rs/wgpu discussion #6688). For 2D sprite
rendering, the abstraction overhead is negligible — the bottleneck is
CPU-side draw call submission, not GPU execution.

**Concerns**:
- WebGPU API evolution: wgpu tracks the WebGPU spec, which is still
  evolving. Breaking changes occur between major versions.
- OpenGL backend is limited (no compute shaders on OpenGL).

#### vulkano — alternative for Vulkan-only

**[OBSERVED]** vulkano provides a safer, higher-level Vulkan API with
compile-time validation. Better performance ceiling than wgpu on
Vulkan, but:
- Vulkan-only (no Metal, no D3D12, no web).
- Steeper learning curve.
- Smaller ecosystem and community.

**Verdict**: consider only if wgpu proves insufficient for a specific
performance-critical path. Not recommended as the primary choice.

#### macroquad — rapid prototyping

**[OBSERVED]** macroquad provides a simple, high-level 2D API inspired
by the Love2D framework. Excellent for prototypes and game jams, but:
- OpenGL-only backend (no Vulkan/Metal/D3D12).
- Less control over batching and render passes.
- Not suitable for a high-performance competitive client.

**Verdict**: useful for prototyping gameplay mechanics, not for the
production client.

#### bevy — full engine

**[OBSERVED]** Bevy is a full ECS-based game engine built on wgpu. It
provides rendering, audio, input, UI, and asset management out of the
box. However:
- ECS architecture may not fit the rhythm game's data-oriented needs
  (hit objects are better modeled as a sorted array than ECS entities).
- Large dependency tree and compile times.
- Less control over the render pipeline.
- Bevy's UI system is still maturing.

**Verdict**: overly heavy for a focused 2D rhythm game client. The
Nagoya philosophy of small, composable crates (ADR-0001) favors wgpu
directly over a full engine.

### Recommendation

**[PROPOSED]** Use **wgpu** as the rendering backend with a custom 2D
batch renderer. The abstraction cost is negligible for 2D workloads,
and the cross-platform support (especially Metal on macOS and D3D12 on
Windows) is essential. Build a thin `nagoya-client-render` crate that
wraps wgpu with rhythm-game-specific optimizations.

---

## 4. Batching and instanced rendering

### Texture atlas strategy

**[ESTABLISHED]** 2D games pack sprites into texture atlases to
minimize bind group switches:

```text
┌─────────────────────────────────────────┐
│  Atlas: gameplay.png (2048×2048)        │
│  ┌──────┬──────┬──────┬──────┐          │
│  │circle│approach│slider│spinner│        │
│  ├──────┼──────┼──────┼──────┤          │
│  │hit300│hit100│hit50 │hitmiss│          │
│  ├──────┼──────┼──────┼──────┤          │
│  │combo │score │acc   │health│          │
│  └──────┴──────┴──────┴──────┘          │
└─────────────────────────────────────────┘
```

**[PROPOSED]** The skinning system packs all gameplay sprites into one
or more atlases at load time. Each atlas has a corresponding bind
group. The renderer sorts draw commands by atlas to maximize batching.

### Instanced sprite rendering

**[ESTABLISHED]** The standard high-performance 2D rendering technique:

```rust
#[repr(C)]
struct SpriteInstance {
    /// Position in playfield coordinates.
    position: [f32; 2],
    /// Size in playfield coordinates.
    size: [f32; 2],
    /// UV rectangle within the atlas.
    uv_rect: [f32; 4],
    /// RGBA tint color.
    color: [f32; 4],
    /// Rotation in radians.
    rotation: f32,
    /// Z-order within the batch.
    z_index: f32,
}

// One draw call renders thousands of sprites:
// - Vertex buffer: 6 vertices (2 triangles) for a unit quad.
// - Instance buffer: one SpriteInstance per sprite.
// - Vertex shader: transforms unit quad by instance data.
// - Fragment shader: samples atlas at interpolated UV.
```

**Batching algorithm:**

```rust
fn build_batches(sprites: &[Sprite], atlases: &[Atlas]) -> Vec<DrawBatch> {
    // 1. Sort sprites by (atlas_id, z_index, blend_mode).
    let mut sorted = sprites.to_vec();
    sorted.sort_by_key(|s| (s.atlas_id, s.z_index as u32, s.blend_mode));

    // 2. Group consecutive sprites with the same atlas+blend into batches.
    let mut batches = Vec::new();
    let mut current = DrawBatch::new();
    for sprite in sorted {
        if sprite.atlas_id != current.atlas_id
            || sprite.blend_mode != current.blend_mode
        {
            batches.push(current);
            current = DrawBatch::new();
        }
        current.instances.push(sprite.to_instance());
    }
    batches.push(current);
    batches
}
```

### Pre-allocated buffers

**[PROPOSED]** To avoid allocation during gameplay:

```rust
pub struct SpriteRenderer {
    /// Pre-allocated instance buffer (max 16,384 sprites per frame).
    instance_buffer: wgpu::Buffer,
    /// Staging buffer for CPU→GPU uploads.
    staging_buffer: wgpu::Buffer,
    /// Current frame's instance count.
    instance_count: u32,
}

const MAX_SPRITES_PER_FRAME: u32 = 16_384;
const INSTANCE_SIZE: u64 = 48; // bytes per SpriteInstance

impl SpriteRenderer {
    pub fn new(device: &wgpu::Device) -> Self {
        let instance_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            size: MAX_SPRITES_PER_FRAME as u64 * INSTANCE_SIZE,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            ..Default::default()
        });
        // ...
    }

    pub fn begin_frame(&mut self) {
        self.instance_count = 0; // reuse buffer, no realloc
    }
}
```

---

## 5. Texture management

### Loading and caching

**[PROPOSED]**

```rust
pub struct TextureManager {
    /// Loaded textures by handle.
    textures: Slab<TextureEntry>,
    /// GPU-side texture cache (wgpu textures).
    gpu_textures: HashMap<TextureHandle, wgpu::Texture>,
    /// LRU eviction policy with configurable memory budget.
    memory_budget_bytes: usize,
    current_usage_bytes: usize,
}

struct TextureEntry {
    /// CPU-side pixel data (optional — freed after GPU upload).
    cpu_data: Option<Vec<u8>>,
    /// Dimensions.
    width: u32,
    height: u32,
    /// Source (skin, beatmap background, etc.).
    source: TextureSource,
    /// Last used frame number (for LRU eviction).
    last_used_frame: u64,
}
```

**Strategies:**

- **Skin textures**: loaded at startup, pinned (never evicted). Total
  skin texture memory is typically 10–50 MB.
- **Beatmap backgrounds**: loaded on demand at full resolution during
  gameplay; thumbnail-resolution cached for song select. Evicted via
  LRU when the memory budget is exceeded.
- **Storyboard assets**: streamed during gameplay if enabled; disabled
  by default for competitive play.

### Compressed texture formats

**[PROPOSED]** Support runtime texture compression:

- **Basis Universal / KTX2**: GPU-compressed textures reduce memory
  bandwidth and VRAM usage. Particularly valuable for high-resolution
  backgrounds.
- **PNG/JPEG decoding**: use `image` crate with `rayon` for parallel
  decoding on background threads.

---

## 6. Frame pacing and presentation

### Present modes

**[OBSERVED]** wgpu supports several present modes with different
latency/behavior trade-offs:

| Present mode | Behavior | Latency | Tearing | Use case |
|---|---|---|---|---|
| `Fifo` | Traditional V-Sync | 1–2 frames | None | Menus, casual play |
| `FifoRelaxed` | Adaptive V-Sync | Variable | Possible | General use |
| `Immediate` | No V-Sync | Minimal | Yes | Competitive (no VRR) |
| `Mailbox` | Triple buffering | ~1 frame | None | VRR displays, recommended |

**[PROPOSED]** Present mode selection:

```rust
fn select_present_mode(caps: &SurfaceCapabilities, config: &FramePacingConfig) -> PresentMode {
    match config.mode {
        FrameRateMode::AutoVrr => {
            // Prefer Mailbox for VRR displays.
            if caps.present_modes.contains(&PresentMode::Mailbox) {
                PresentMode::Mailbox
            } else {
                PresentMode::Fifo
            }
        }
        FrameRateMode::Unlimited => PresentMode::Immediate,
        FrameRateMode::Capped { .. } => PresentMode::Fifo,
        FrameRateMode::Custom { .. } => PresentMode::Mailbox,
    }
}
```

See [audio-timing.md](audio-timing.md) §6–7 for the full frame pacing
and high-refresh-rate strategy.

---

## 7. Text rendering

### Requirements

**[ESTABLISHED]** Rhythm games need dynamic text rendering for:
- Score and combo counters (updated every frame).
- Judgement text (300/100/50/Miss) — appears and fades rapidly.
- Accuracy display (updated on each hit).
- UI labels and menus.

### Approaches

| Approach | Quality | Performance | Complexity |
|---|---|---|---|
| **Bitmap font atlas** | Fixed size | Fastest | Low |
| **SDF (signed distance field)** | Scalable | Fast | Medium |
| **MSDF (multi-channel SDF)** | Scalable, sharp corners | Fast | Medium |
| **Glyph rasterization per frame** | Perfect | Slow | High |

**[PROPOSED]** Use **MSDF text rendering** via the `cosmic-text` crate
for layout and a custom MSDF atlas generator. MSDF provides crisp text
at any scale/zoom level, which is essential for a client that supports
UI scaling (accessibility) and high-DPI displays.

For score/combo counters specifically, a **bitmap digit atlas** (0–9
plus symbols) is faster — these change every frame and don't need
arbitrary glyph support. The HUD uses bitmap digits; menus and settings
use MSDF text.

---

## 8. Proposed crate: `nagoya-client-render`

**[PROPOSED]**

```rust
pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: wgpu::Surface,
    config: wgpu::SurfaceConfiguration,

    // Pipelines
    sprite_pipeline: wgpu::RenderPipeline,
    background_pipeline: wgpu::RenderPipeline,
    text_pipeline: wgpu::RenderPipeline,

    // Batchers
    sprite_batcher: SpriteBatcher,
    text_batcher: TextBatcher,

    // Resources
    texture_manager: TextureManager,
    sampler: wgpu::Sampler,
}

impl Renderer {
    pub fn begin_frame(&mut self) -> RenderPass;
    pub fn draw_sprite(&mut self, sprite: &Sprite);
    pub fn draw_text(&mut self, text: &TextCommand);
    pub fn end_frame(&mut self) -> Result<(), RenderError>;
}

pub struct RenderPass<'a> {
    encoder: wgpu::CommandEncoder,
    // ...
}

/// A sprite draw command — the primary rendering primitive.
pub struct Sprite {
    pub texture: TextureHandle,
    pub position: Vec2,
    pub size: Vec2,
    pub uv_rect: Rect,
    pub color: Color,
    pub rotation: f32,
    pub z_index: i32,
    pub blend_mode: BlendMode,
}
```

**Design principles:**

- **No allocations during gameplay**: all buffers pre-allocated; the
  batcher reuses vectors across frames.
- **Explicit over implicit**: the caller decides what to draw and in
  what order; the renderer batches automatically but never reorders
  across z-index boundaries.
- **Backend-agnostic interface**: the `Renderer` trait could theoretically
  have a non-wgpu implementation (e.g. a headless renderer for replay
  validation), though wgpu is the only planned backend.

---

## Open research questions

1. **Render bundles**: Do wgpu render bundles provide measurable
   performance benefits for the playfield pass (which has relatively
   static draw commands between frames)? Needs benchmarking.
2. **Compute shader usage**: Could compute shaders accelerate hit object
   position calculation (thousands of objects × approach rate math)?
   Or is CPU computation fast enough?
3. **Multi-threaded rendering**: Can the HUD pass and playfield pass be
   recorded on separate threads and merged? wgpu's command encoder is
   not thread-safe; this would require separate encoders per thread.
4. **HDR support**: Should the client support HDR rendering (wide color
   gamut, >1.0 luminance) for compatible displays? What tonemapping
   approach preserves the intended visual style?
5. **Backend abstraction cost**: What is the measured CPU overhead of
   wgpu's validation layer in release builds? Can it be disabled for
   competitive play without sacrificing safety in development?
