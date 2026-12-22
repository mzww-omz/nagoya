//! wgpu GPU-backed 2D renderer (Phase B).
//!
//! Cross-platform target: Metal (macOS-first development), Vulkan/DX12/GL
//! (Windows/Linux), with an offscreen render target used by backend smoke
//! tests when no window is available.
//!
//! Features:
//! - texture upload and bounded GPU texture cache (byte-budget LRU keyed by
//!   [`TextureHandle`], explicit resource ownership);
//! - batching from [`crate::batch::tessellate`] (consecutive compatible
//!   quads only; alpha and additive pipelines; scissor clipping from
//!   [`DrawCommand::PushClip`]);
//! - uniform viewport transform with logical-pixel coordinates and
//!   high-DPI resize handling;
//! - stroke-font text rendering via the shared CPU tessellator;
//! - upload/eviction instrumentation and explicit error reporting;
//! - offscreen readback for deterministic smoke verification.
//!
//! No blocking I/O or skin decode occurs here: the caller supplies decoded
//! pixels via [`TextureSource`] only on cache misses.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;

use nagoya_client_resources::cache::{ByteBoundedLruCache, CacheKey};
use nagoya_client_resources::hash::HashEncoder;

use crate::batch::{quad_corners, tessellate, BatchStats};
use crate::command::{BlendMode, DrawCommand, TextureHandle};
use crate::telemetry::TextureUploadStats;
use crate::Renderer;

/// Default GPU texture cache byte budget (128 MiB).
pub const DEFAULT_GPU_TEXTURE_BUDGET: usize = 128 * 1024 * 1024;

/// A decoded RGBA image supplied by the client on a GPU cache miss.
pub struct TextureImage {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Normalized 8-bit RGBA pixels (`width * height * 4`).
    pub rgba: Vec<u8>,
}

/// Supplies decoded texture pixels for GPU upload on cache misses.
pub trait TextureSource {
    /// Returns decoded pixels for `handle`, or `None` when unavailable.
    fn texture(&mut self, handle: &TextureHandle) -> Option<TextureImage>;
}

/// A texture source that resolves nothing (sprites are skipped).
pub struct NullTextureSource;
impl TextureSource for NullTextureSource {
    fn texture(&mut self, _handle: &TextureHandle) -> Option<TextureImage> {
        None
    }
}

/// GPU backend errors (reported, never panicked).
#[derive(Debug, thiserror::Error)]
pub enum GpuError {
    /// No compatible graphics adapter was available.
    #[error("no compatible GPU adapter: {0}")]
    NoAdapter(String),
    /// Device creation failed.
    #[error("GPU device request failed: {0}")]
    Device(String),
    /// Surface creation/configuration failed.
    #[error("GPU surface error: {0}")]
    Surface(String),
    /// Swapchain image acquisition timed out.
    #[error("surface acquisition timed out")]
    Timeout,
    /// Window is occluded/minimised.
    #[error("surface is occluded")]
    Occluded,
    /// Surface is outdated and needs reconfiguration.
    #[error("surface outdated; resize/reconfigure required")]
    Outdated,
    /// Surface was lost.
    #[error("surface lost")]
    Lost,
    /// Texture upload rejected invalid dimensions/data.
    #[error("invalid texture upload: {0}")]
    InvalidTexture(String),
    /// Readback requested on a surface-backed renderer.
    #[error("readback is only available for the offscreen headless target")]
    ReadbackUnsupported,
    /// GPU readback mapping failed.
    #[error("GPU readback failed: {0}")]
    Readback(String),
}

/// Statistics for one presented frame.
#[derive(Debug, Clone, PartialEq)]
pub struct GpuFrameStats {
    /// CPU tessellation/batching counters.
    pub tessellation: BatchStats,
    /// Number of draw calls issued.
    pub draw_calls: u32,
    /// Number of vertices submitted.
    pub vertices: u64,
    /// Cumulative upload/cache statistics.
    pub uploads: TextureUploadStats,
    /// GPU-observed frame period in nanoseconds when recorded.
    pub frame_period_ns: Option<u64>,
}

/// Converts one sRGB-encoded 8-bit channel to linear light for the sRGB
/// render target (so palette bytes round-trip to the same displayed bytes).
fn srgb_to_linear(v: u8) -> f64 {
    let c = f64::from(v) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Vertex {
    pos: [f32; 2],
    uv: [f32; 2],
    color: [f32; 4],
}

const VERTEX_ATTRS: [wgpu::VertexAttribute; 3] =
    wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x4];

fn vertex_layout() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<Vertex>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &VERTEX_ATTRS,
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Globals {
    viewport: [f32; 2],
    _pad: [f32; 2],
}

const SHADER: &str = r#"
struct Globals {
    viewport: vec2<f32>,
    _pad: vec2<f32>,
};
@group(0) @binding(0) var<uniform> globals: Globals;
@group(1) @binding(0) var tex: texture_2d<f32>;
@group(1) @binding(1) var samp: sampler;

struct VsIn {
    @location(0) pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
};
struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
};

@vertex
fn vs_main(in: VsIn) -> VsOut {
    var out: VsOut;
    let x = (in.pos.x / globals.viewport.x) * 2.0 - 1.0;
    let y = 1.0 - (in.pos.y / globals.viewport.y) * 2.0;
    out.clip = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = in.uv;
    out.color = in.color;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let t = textureSample(tex, samp, in.uv);
    return t * in.color;
}
"#;

type BatchRange = (
    usize,
    usize,
    Option<TextureHandle>,
    BlendMode,
    Option<crate::ClipRect>,
);

struct GpuTexture {
    bind_group: wgpu::BindGroup,
    width: u32,
    height: u32,
    bytes: usize,
}

enum RenderTarget {
    Surface {
        surface: wgpu::Surface<'static>,
        config: wgpu::SurfaceConfiguration,
    },
    Offscreen {
        texture: wgpu::Texture,
        view: wgpu::TextureView,
        width: u32,
        height: u32,
    },
}

/// The wgpu-backed renderer.
pub struct GpuRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    target: RenderTarget,
    texture_layout: wgpu::BindGroupLayout,
    uniform_buffer: wgpu::Buffer,
    uniform_bind_group: wgpu::BindGroup,
    sampler: wgpu::Sampler,
    alpha_pipeline: wgpu::RenderPipeline,
    additive_pipeline: wgpu::RenderPipeline,
    white: Arc<GpuTexture>,
    textures: ByteBoundedLruCache<Arc<GpuTexture>>,
    texture_budget: usize,
    stats: TextureUploadStats,
    physical_width: u32,
    physical_height: u32,
    logical_width: f32,
    logical_height: f32,
    pixels_per_point: f32,
    pending: Vec<DrawCommand>,
    pending_resize: Option<(u32, u32)>,
    last_frame_stats: Option<GpuFrameStats>,
    adapter_label: String,
    last_instant: Option<Instant>,
}

impl GpuRenderer {
    /// Creates a surface-backed renderer for `window`.
    pub fn new(window: Arc<winit::window::Window>) -> Result<Self, GpuError> {
        let size = window.inner_size();
        let instance = wgpu::Instance::default();
        let surface = instance
            .create_surface(Arc::clone(&window))
            .map_err(|e| GpuError::Surface(e.to_string()))?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .map_err(|e| GpuError::NoAdapter(e.to_string()))?;
        let info = adapter.get_info();
        let adapter_label = format!("{:?} / {}", info.backend, info.name);
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("nagoya-client-gpu"),
            ..Default::default()
        }))
        .map_err(|e| GpuError::Device(e.to_string()))?;
        let width = size.width.max(1);
        let height = size.height.max(1);
        let mut config = surface
            .get_default_config(&adapter, width, height)
            .ok_or_else(|| GpuError::Surface("surface has no default configuration".into()))?;
        config.present_mode = wgpu::PresentMode::AutoVsync;
        config.desired_maximum_frame_latency = 1;
        surface.configure(&device, &config);
        let scale = window.scale_factor() as f32;
        let mut renderer = Self::build(
            device,
            queue,
            RenderTarget::Surface { surface, config },
            width,
            height,
            scale,
            adapter_label,
            DEFAULT_GPU_TEXTURE_BUDGET,
        )?;
        renderer.set_logical_viewport(width as f32 / scale, height as f32 / scale, scale);
        Ok(renderer)
    }

    /// Creates an offscreen GPU renderer (headless smoke tests / capture).
    pub fn new_headless(width: u32, height: u32) -> Result<Self, GpuError> {
        let width = width.max(1);
        let height = height.max(1);
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .map_err(|e| GpuError::NoAdapter(e.to_string()))?;
        let info = adapter.get_info();
        let adapter_label = format!("{:?} / {}", info.backend, info.name);
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("nagoya-client-gpu-headless"),
            ..Default::default()
        }))
        .map_err(|e| GpuError::Device(e.to_string()))?;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("nagoya-offscreen"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut renderer = Self::build(
            device,
            queue,
            RenderTarget::Offscreen {
                texture,
                view,
                width,
                height,
            },
            width,
            height,
            1.0,
            adapter_label,
            DEFAULT_GPU_TEXTURE_BUDGET,
        )?;
        renderer.set_logical_viewport(width as f32, height as f32, 1.0);
        Ok(renderer)
    }

    #[allow(clippy::too_many_arguments)]
    fn build(
        device: wgpu::Device,
        queue: wgpu::Queue,
        target: RenderTarget,
        physical_width: u32,
        physical_height: u32,
        pixels_per_point: f32,
        adapter_label: String,
        texture_budget: usize,
    ) -> Result<Self, GpuError> {
        let format = match &target {
            RenderTarget::Surface { config, .. } => config.format,
            RenderTarget::Offscreen { .. } => wgpu::TextureFormat::Rgba8UnormSrgb,
        };
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("nagoya-sprite-shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let uniform_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("nagoya-uniform-layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("nagoya-texture-layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("nagoya-globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let uniform_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("nagoya-uniform-bind-group"),
            layout: &uniform_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buffer.as_entire_binding(),
            }],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("nagoya-linear-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let layout_entries = [uniform_layout.clone(), texture_layout.clone()];
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("nagoya-pipeline-layout"),
            bind_group_layouts: &[Some(&layout_entries[0]), Some(&layout_entries[1])],
            immediate_size: 0,
        });
        let make_pipeline = |label: &'static str, blend: wgpu::BlendState| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    compilation_options: Default::default(),
                    buffers: &[Some(vertex_layout())],
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    strip_index_format: None,
                    front_face: wgpu::FrontFace::Ccw,
                    cull_mode: None,
                    unclipped_depth: false,
                    polygon_mode: wgpu::PolygonMode::Fill,
                    conservative: false,
                },
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_main"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(blend),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let alpha_pipeline =
            make_pipeline("nagoya-alpha-pipeline", wgpu::BlendState::ALPHA_BLENDING);
        let additive_pipeline = make_pipeline(
            "nagoya-additive-pipeline",
            wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::SrcAlpha,
                    dst_factor: wgpu::BlendFactor::One,
                    operation: wgpu::BlendOperation::Add,
                },
                alpha: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::One,
                    dst_factor: wgpu::BlendFactor::One,
                    operation: wgpu::BlendOperation::Add,
                },
            },
        );
        let white_bytes = [255u8; 4];
        let white = Arc::new(Self::upload_texture(
            &device,
            &queue,
            &texture_layout,
            &sampler,
            1,
            1,
            &white_bytes,
            "nagoya-white",
        )?);
        Ok(Self {
            device,
            queue,
            target,
            texture_layout,
            uniform_buffer,
            uniform_bind_group,
            sampler,
            alpha_pipeline,
            additive_pipeline,
            white,
            textures: ByteBoundedLruCache::new(texture_budget),
            texture_budget,
            stats: TextureUploadStats::default(),
            physical_width,
            physical_height,
            logical_width: physical_width as f32,
            logical_height: physical_height as f32,
            pixels_per_point,
            pending: Vec::new(),
            pending_resize: None,
            last_frame_stats: None,
            adapter_label,
            last_instant: None,
        })
    }

    /// A human-readable adapter label (`Backend / device name`).
    pub fn adapter_label(&self) -> &str {
        &self.adapter_label
    }

    #[allow(clippy::too_many_arguments)]
    fn upload_texture(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        width: u32,
        height: u32,
        rgba: &[u8],
        label: &str,
    ) -> Result<GpuTexture, GpuError> {
        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|v| v.checked_mul(4))
            .ok_or_else(|| GpuError::InvalidTexture("dimension overflow".into()))?;
        if width == 0 || height == 0 {
            return Err(GpuError::InvalidTexture(format!(
                "{label}: zero dimension {width}x{height}"
            )));
        }
        if rgba.len() != expected {
            return Err(GpuError::InvalidTexture(format!(
                "{label}: pixel buffer {} bytes, expected {expected}",
                rgba.len()
            )));
        }
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            texture.as_image_copy(),
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        });
        Ok(GpuTexture {
            bind_group,
            width,
            height,
            bytes: expected,
        })
    }

    fn texture_key(handle: &TextureHandle) -> CacheKey {
        let mut enc = HashEncoder::new();
        enc.write_str("nagoya-gpu-texture-v1");
        enc.write_hash(&handle.package_hash);
        enc.write_str(&handle.candidate);
        enc.write_u32(handle.scale_denominator);
        CacheKey::new("gpu-texture", enc.finish())
    }

    /// Releases all cached GPU textures (skin switch / explicit reload).
    pub fn clear_textures(&mut self) {
        self.textures = ByteBoundedLruCache::new(self.texture_budget);
        self.stats.evictions = 0;
        self.stats.resident_bytes = 0;
    }

    /// Current GPU texture cache statistics.
    pub fn upload_stats(&self) -> TextureUploadStats {
        let mut s = self.stats;
        s.evictions = self.textures.eviction_count();
        s.resident_bytes = self.textures.total_bytes() as u64;
        s
    }

    /// Sets the logical viewport used for command coordinates.
    /// `pixels_per_point` maps logical units to physical pixels for scissor
    /// rectangles and high-DPI windows.
    pub fn set_logical_viewport(&mut self, width: f32, height: f32, pixels_per_point: f32) {
        self.logical_width = width.max(1.0);
        self.logical_height = height.max(1.0);
        self.pixels_per_point = if pixels_per_point.is_finite() && pixels_per_point > 0.0 {
            pixels_per_point
        } else {
            1.0
        };
        let globals = Globals {
            viewport: [self.logical_width, self.logical_height],
            _pad: [0.0, 0.0],
        };
        self.queue
            .write_buffer(&self.uniform_buffer, 0, bytemuck::bytes_of(&globals));
    }

    /// Resizes the render target (physical pixels) and updates logical size
    /// from the current scale factor.
    pub fn resize(&mut self, width_px: u32, height_px: u32) {
        let width = width_px.max(1);
        let height = height_px.max(1);
        self.physical_width = width;
        self.physical_height = height;
        match &mut self.target {
            RenderTarget::Surface { surface, config } => {
                config.width = width;
                config.height = height;
                surface.configure(&self.device, config);
            }
            RenderTarget::Offscreen { .. } => {
                // Offscreen targets are fixed-size; recreate at the new size.
                let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("nagoya-offscreen-resized"),
                    size: wgpu::Extent3d {
                        width,
                        height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8UnormSrgb,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                    view_formats: &[],
                });
                let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
                self.target = RenderTarget::Offscreen {
                    texture,
                    view,
                    width,
                    height,
                };
            }
        }
        let logical_w = width as f32 / self.pixels_per_point;
        let logical_h = height as f32 / self.pixels_per_point;
        self.set_logical_viewport(logical_w, logical_h, self.pixels_per_point);
    }

    fn ensure_textures<S: TextureSource>(
        &mut self,
        commands: &[DrawCommand],
        source: &mut S,
    ) -> Result<HashMap<TextureHandle, Arc<GpuTexture>>, GpuError> {
        let mut seen: HashSet<TextureHandle> = HashSet::new();
        let mut resolved: HashMap<TextureHandle, Arc<GpuTexture>> = HashMap::new();
        for command in commands {
            let DrawCommand::Sprite { texture, .. } = command else {
                continue;
            };
            if !seen.insert(texture.clone()) {
                continue;
            }
            let key = Self::texture_key(texture);
            if let Some(hit) = self.textures.get(&key) {
                self.stats.cache_hits = self.stats.cache_hits.saturating_add(1);
                resolved.insert(texture.clone(), Arc::clone(hit));
                continue;
            }
            self.stats.cache_misses = self.stats.cache_misses.saturating_add(1);
            let Some(image) = source.texture(texture) else {
                continue;
            };
            let bytes = image.rgba.len() as u64;
            let started = Instant::now();
            let gpu = Arc::new(Self::upload_texture(
                &self.device,
                &self.queue,
                &self.texture_layout,
                &self.sampler,
                image.width,
                image.height,
                &image.rgba,
                &texture.candidate,
            )?);
            let elapsed = started.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64;
            let _ = self.textures.insert(key, Arc::clone(&gpu), gpu.bytes);
            let evictions = self.textures.eviction_count();
            let resident = self.textures.total_bytes() as u64;
            self.stats
                .record_upload(bytes, elapsed, evictions, resident);
            resolved.insert(texture.clone(), gpu);
        }
        Ok(resolved)
    }

    /// Renders one frame to the current target and presents it.
    pub fn render<S: TextureSource>(
        &mut self,
        commands: &[DrawCommand],
        source: &mut S,
    ) -> Result<GpuFrameStats, GpuError> {
        let textures = self.ensure_textures(commands, source)?;
        let tessellated = tessellate(commands, &|handle| {
            textures
                .get(handle)
                .map(|t| (t.width, t.height))
                .or_else(|| Some((1, 1)).filter(|_| false))
        });

        // Expand batches into vertices and draw-call metadata.
        let mut vertices: Vec<Vertex> =
            Vec::with_capacity(tessellated.batches.iter().map(|b| b.quads.len() * 6).sum());
        // Rebuild tessellation against batch boundaries: vertex list is
        // ordered exactly as batches, so record ranges.
        let mut ranges: Vec<BatchRange> = Vec::with_capacity(tessellated.batches.len());
        for batch in &tessellated.batches {
            let start = vertices.len();
            for quad in &batch.quads {
                let corners = quad_corners(quad);
                let [u0, v0, u1, v1] = quad.uv;
                let color = [
                    srgb_to_linear(quad.tint[0]) as f32,
                    srgb_to_linear(quad.tint[1]) as f32,
                    srgb_to_linear(quad.tint[2]) as f32,
                    quad.tint[3] as f32 / 255.0,
                ];
                let v = [
                    Vertex {
                        pos: corners[0],
                        uv: [u0, v0],
                        color,
                    },
                    Vertex {
                        pos: corners[1],
                        uv: [u1, v0],
                        color,
                    },
                    Vertex {
                        pos: corners[2],
                        uv: [u1, v1],
                        color,
                    },
                    Vertex {
                        pos: corners[3],
                        uv: [u0, v1],
                        color,
                    },
                ];
                vertices.extend_from_slice(&[v[0], v[1], v[2], v[0], v[2], v[3]]);
            }
            ranges.push((
                start,
                vertices.len(),
                batch.texture.clone(),
                batch.blend,
                batch.clip,
            ));
        }

        let clear = tessellated.clear.unwrap_or([0, 0, 0, 255]);
        let wgpu_clear = wgpu::Color {
            r: srgb_to_linear(clear[0]),
            g: srgb_to_linear(clear[1]),
            b: srgb_to_linear(clear[2]),
            a: f64::from(clear[3]) / 255.0,
        };

        let vertex_buffer = if vertices.is_empty() {
            None
        } else {
            Some(self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("nagoya-frame-vertices"),
                size: (vertices.len() * std::mem::size_of::<Vertex>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: true,
            }))
        };
        if let Some(buffer) = &vertex_buffer {
            let mut view = buffer
                .slice(..)
                .get_mapped_range_mut()
                .map_err(|e| GpuError::InvalidTexture(format!("vertex buffer map failed: {e}")))?;
            view.copy_from_slice(bytemuck::cast_slice(&vertices));
            drop(view);
            buffer.unmap();
        }

        let draw_calls: u32;
        match &self.target {
            RenderTarget::Surface { surface, config } => {
                let frame = match surface.get_current_texture() {
                    wgpu::CurrentSurfaceTexture::Success(t) => t,
                    wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
                    wgpu::CurrentSurfaceTexture::Timeout => return Err(GpuError::Timeout),
                    wgpu::CurrentSurfaceTexture::Occluded => return Err(GpuError::Occluded),
                    wgpu::CurrentSurfaceTexture::Outdated => return Err(GpuError::Outdated),
                    wgpu::CurrentSurfaceTexture::Lost => return Err(GpuError::Lost),
                    wgpu::CurrentSurfaceTexture::Validation => {
                        return Err(GpuError::Surface("surface validation error".into()))
                    }
                };
                let view = frame
                    .texture
                    .create_view(&wgpu::TextureViewDescriptor::default());
                let mut encoder =
                    self.device
                        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                            label: Some("nagoya-frame-encoder"),
                        });
                {
                    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("nagoya-frame-pass"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &view,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu_clear),
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        depth_stencil_attachment: None,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                        multiview_mask: None,
                    });
                    draw_calls = self.draw_batches(
                        &mut pass,
                        &vertex_buffer,
                        &ranges,
                        &textures,
                        config.width,
                        config.height,
                    );
                }
                self.queue.submit(Some(encoder.finish()));
                self.queue.present(frame);
            }
            RenderTarget::Offscreen {
                view,
                width,
                height,
                ..
            } => {
                let mut encoder =
                    self.device
                        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                            label: Some("nagoya-offscreen-encoder"),
                        });
                {
                    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("nagoya-offscreen-pass"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu_clear),
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        depth_stencil_attachment: None,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                        multiview_mask: None,
                    });
                    draw_calls = self.draw_batches(
                        &mut pass,
                        &vertex_buffer,
                        &ranges,
                        &textures,
                        *width,
                        *height,
                    );
                }
                self.queue.submit(Some(encoder.finish()));
            }
        }

        let now = Instant::now();
        let period = self
            .last_instant
            .map(|t| now.duration_since(t).as_nanos().min(u128::from(u64::MAX)) as u64);
        self.last_instant = Some(now);
        let stats = GpuFrameStats {
            tessellation: tessellated.stats,
            draw_calls,
            vertices: vertices.len() as u64,
            uploads: self.upload_stats(),
            frame_period_ns: period,
        };
        self.last_frame_stats = Some(stats.clone());
        Ok(stats)
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_batches<'a>(
        &'a self,
        pass: &mut wgpu::RenderPass<'a>,
        vertex_buffer: &'a Option<wgpu::Buffer>,
        ranges: &[BatchRange],
        textures: &'a HashMap<TextureHandle, Arc<GpuTexture>>,
        target_width: u32,
        target_height: u32,
    ) -> u32 {
        let Some(buffer) = vertex_buffer else {
            return 0;
        };
        let mut draw_calls = 0u32;
        let mut current_blend: Option<BlendMode> = None;
        pass.set_bind_group(0, &self.uniform_bind_group, &[]);
        pass.set_vertex_buffer(0, buffer.slice(..));
        for (start, end, texture, blend, clip) in ranges {
            if end <= start {
                continue;
            }
            if current_blend != Some(*blend) {
                pass.set_pipeline(match blend {
                    BlendMode::Alpha => &self.alpha_pipeline,
                    BlendMode::Additive => &self.additive_pipeline,
                });
                current_blend = Some(*blend);
            }
            let bind_group = match texture {
                Some(handle) => textures
                    .get(handle)
                    .map(|t| &t.bind_group)
                    .unwrap_or(&self.white.bind_group),
                None => &self.white.bind_group,
            };
            pass.set_bind_group(1, bind_group, &[]);
            match clip {
                Some(rect) => {
                    let sx = target_width as f32 / self.logical_width;
                    let sy = target_height as f32 / self.logical_height;
                    let x = (rect.x * sx).floor().max(0.0) as u32;
                    let y = (rect.y * sy).floor().max(0.0) as u32;
                    let w = (rect.width * sx).ceil().max(0.0) as u32;
                    let h = (rect.height * sy).ceil().max(0.0) as u32;
                    if x >= target_width || y >= target_height || w == 0 || h == 0 {
                        continue;
                    }
                    pass.set_scissor_rect(x, y, w.min(target_width - x), h.min(target_height - y));
                }
                None => pass.set_scissor_rect(0, 0, target_width, target_height),
            }
            pass.draw(*start as u32..*end as u32, 0..1);
            draw_calls += 1;
        }
        draw_calls
    }

    /// Reads back the offscreen target as RGBA8 (top-left origin, straight
    /// bytes as rendered into the sRGB target).
    pub fn readback_rgba(&mut self) -> Result<(u32, u32, Vec<u8>), GpuError> {
        let RenderTarget::Offscreen {
            texture,
            width,
            height,
            ..
        } = &self.target
        else {
            return Err(GpuError::ReadbackUnsupported);
        };
        let (width, height) = (*width, *height);
        let bytes_per_row = (width * 4).div_ceil(256) * 256;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("nagoya-readback"),
            size: u64::from(bytes_per_row) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("nagoya-readback-encoder"),
            });
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(Some(encoder.finish()));
        let slice = buffer.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| GpuError::Readback(e.to_string()))?;
        rx.recv()
            .map_err(|e| GpuError::Readback(e.to_string()))?
            .map_err(|e| GpuError::Readback(e.to_string()))?;
        let data = slice
            .get_mapped_range()
            .map_err(|e| GpuError::Readback(e.to_string()))?;
        let mut out = Vec::with_capacity((width * height * 4) as usize);
        for row in 0..height {
            let start = (row * bytes_per_row) as usize;
            let end = start + (width * 4) as usize;
            out.extend_from_slice(&data[start..end]);
        }
        drop(data);
        buffer.unmap();
        Ok((width, height, out))
    }

    /// Statistics for the most recent frame, if any.
    pub fn last_frame_stats(&self) -> Option<&GpuFrameStats> {
        self.last_frame_stats.as_ref()
    }
}

impl Renderer for GpuRenderer {
    fn submit(&mut self, commands: &[DrawCommand]) {
        self.pending.extend_from_slice(commands);
    }

    fn present(&mut self) {
        let commands = std::mem::take(&mut self.pending);
        let mut source = NullTextureSource;
        let _ = self.render(&commands, &mut source);
    }

    fn resize(&mut self, width_px: u32, height_px: u32) {
        self.pending_resize = Some((width_px, height_px));
        GpuRenderer::resize(self, width_px, height_px);
    }
}
