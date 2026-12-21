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
//! ## Documented gaps for this milestone (client contracts §6)
//!
//! - **No wgpu backend.** The contract explicitly excludes a GPU backend
//!   this milestone (rendering.md §3 recommends wgpu as the future primary
//!   backend; §8's proposed wgpu `Renderer` struct is not implemented). The
//!   [`Renderer`] trait is the seam where it will plug in;
//!   [`RecordingRenderer`] is the only backend and serves tests and
//!   headless/VPS operation.
//! - Only circle presentation is mapped. Sliders/spinners/holds are not
//!   compiled by `nagoya-client-gameplay` this milestone, so no draw
//!   commands exist for them.
//! - HUD/overlay passes (rendering.md §2 passes 2–3: score, combo,
//!   accuracy, health, pause menu) are not mapped; [`DrawCommand`] has no
//!   text primitive yet (rendering.md §7).
//! - Hit-circle overlays (`hitcircleoverlay`), combo numbers and hit
//!   explosion animations are not drawn.
//! - The combo color index is the circle's ordinal in the snapshot's
//!   canonical order ([`snapshot_to_commands`]); a compiled per-object
//!   combo index is a gameplay-milestone gap.
//! - [`TextureHandle::package_hash`] is derived from the resolved provider
//!   label because `nagoya_client_skin::resolver::SkinProvider` exposes no
//!   content hash (see [`crate::snapshot`] module docs).
//! - [`FramePacer`] is a simple deadline computer; it does not sleep, does
//!   not touch any clock itself, and never affects gameplay.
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
pub use command::{BlendMode, DrawCommand, TextAnchor, TextureHandle};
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
