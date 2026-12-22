//! # nagoya-client-render
//!
//! Renderer abstraction and headless presentation pipeline for the nagoya!
//! client foundation: renderer-agnostic [`DrawCommand`]s, the [`Renderer`]
//! trait, a deterministic headless [`RecordingRenderer`], the
//! [`snapshot_to_commands`] mapping from a gameplay
//! [`nagoya_client_gameplay::RenderSnapshot`] plus a skin
//! [`nagoya_client_skin::resolver::Resolver`] to draw commands, and a simple
//! [`FramePacer`].
//!
//! Context: `docs/research/client/rendering.md` §1–§4 (pipeline passes,
//! batching) and §6/§8 (frame pacing, proposed crate). The binding public
//! API comes from the client-foundation wave coordination contract, section
//! `nagoya-client-render`.
//!
//! ## Design contract
//!
//! - **Presentation only.** [`snapshot_to_commands`] and [`SnapshotMapper`]
//!   read a gameplay [`nagoya_client_gameplay::RenderSnapshot`] and emit
//!   draw commands; they never feed state back into gameplay
//!   (gameplay-engine.md §14). The mapping is a pure function of (snapshot,
//!   resolver chain, skin config): identical inputs produce
//!   byte-identical command sequences on every host.
//! - **No floats in hashed state.** [`DrawCommand`] carries `f64`
//!   geometry because the binding contract fixes that shape, but nothing in
//!   this crate hashes or stores commands for determinism comparison across
//!   processes; all float values are derived from fixed-point integer
//!   inputs by IEEE-754 basic operations, which are bit-deterministic on
//!   every host (client contracts §2). Tests compare command sequences with
//!   exact equality within one build.
//! - **Failure honesty.** Skin texture resolution failures never panic and
//!   never silently fabricate a texture: unresolved elements are skipped
//!   and counted ([`SnapshotMapper::skipped_texture_count`]), deliberate
//!   transparency ([`nagoya_client_skin::resolver::LookupStatus::PresentTransparent`])
//!   is honored as suppression and counted separately
//!   ([`SnapshotMapper::suppressed_texture_count`]).
//!
//! ## Backend status (Phase B)
//!
//! - [`gpu::GpuRenderer`] (feature `gpu`, default) is a real wgpu-backed
//!   renderer (Metal/Vulkan/DX12/GL) with texture uploads, bounded GPU
//!   texture cache, alpha/additive pipelines, scissor clips, high-DPI
//!   logical viewport, offscreen headless smoke target and readback.
//!   [`RecordingRenderer`] remains for deterministic headless tests and VPS.
//! - [`batch`] tessellates the extended command vocabulary (rects, stroke
//!   font text, blend/clip/transform stacks) into consecutive compatible
//!   batches; [`font`] is the original Nagoya stroke typeface.
//! - Remaining limitations: gameplay snapshot mapping still covers circles
//!   and approach circles (sliders/spinners/holds are not compiled by the
//!   gameplay engine); HUD, menus and results are composed by the client
//!   using the extended command vocabulary; `TextureHandle::package_hash`
//!   remains the documented provider-label hash rather than a package
//!   content hash.
//!
//! Dependency rule: this crate depends only on `nagoya-client-gameplay`,
//! `nagoya-client-skin`, `nagoya-client-resources`, `nagoya-client-input`,
//! `nagoya-domain` (for `Ruleset` only). No async, no unsafe
//! (`#![forbid(unsafe_code)]`).

#![forbid(unsafe_code)]

pub mod batch;
mod command;
pub mod font;
#[cfg(feature = "gpu")]
pub mod gpu;
mod pacer;
mod renderer;
mod snapshot;
pub mod telemetry;

pub use batch::{
    quad_corners, tessellate, BatchStats, ClipRect, DrawBatch, Quad, TessellatedFrame,
};
pub use command::{texture_handle, BlendMode, DrawCommand, TextAnchor, TextureHandle};
#[cfg(feature = "gpu")]
pub use gpu::{
    GpuError, GpuFrameStats, GpuRenderer, NullTextureSource, TextureImage, TextureSource,
};
pub use pacer::FramePacer;
pub use renderer::{RecordingRenderer, Renderer};
pub use snapshot::{
    snapshot_to_commands, SnapshotMapper, APPROACH_CIRCLE_NAME, APPROACH_MAX_SCALE,
    APPROACH_MIN_SCALE, APPROACH_TINT_ALPHA, CLEAR_COLOR, HIT_CIRCLE_NAME, HIT_TINT, MISS_TINT,
    REFERENCE_RADIUS_PX,
};
pub use telemetry::{FrameSample, FrameTimeRecorder, FrameTimeSummary, TextureUploadStats};
