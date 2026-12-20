//! Renderer-agnostic draw command types.
//!
//! The command set is intentionally minimal for this milestone (client
//! contracts, `nagoya-client-render` section): a frame clear and a textured
//! sprite. Later milestones add lines, text and atlas/UV rectangles
//! (rendering.md §1, §7); the [`Renderer`](crate::Renderer) trait is the
//! stable seam.
//!
//! Determinism note (client contracts §2): `f64` fields exist because the
//! binding contract fixes this shape. Every float produced by this crate is
//! derived from fixed-point integer inputs through IEEE-754 basic
//! operations, which are bit-deterministic on every host; nothing in this
//! crate hashes command streams.

/// Identifies one resolved skin texture for the renderer.
///
/// [PROPOSED] binding contract shape. A backend keys its GPU texture cache
/// on the full tuple `(package_hash, candidate, scale_denominator)`.
///
/// `package_hash` derivation is a documented milestone placeholder: the
/// `nagoya_client_skin::resolver::SkinProvider` trait exposes no content
/// hash, so [`crate::snapshot_to_commands`] derives it as SHA-256 over the
/// resolved provider label (via
/// `nagoya_client_resources::hash::HashEncoder::write_str`). Handles from
/// different providers therefore never collide, and the derivation is
/// deterministic. When the wiring layer knows the real package (e.g. a
/// `nagoya_client_skin::package::SkinPackage`), it may substitute that
/// package's content hash for `package_hash` when constructing handles
/// outside this crate.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TextureHandle {
    /// Identity of the package/provider the texture was resolved from
    /// (see the struct docs for the milestone derivation).
    pub package_hash: [u8; 32],
    /// The exact package-relative candidate filename that resolved,
    /// e.g. `hitcircle.png` or `hitcircle@2x.png`.
    pub candidate: String,
    /// Scale denominator of the resolved candidate: `2` for an `@2x` (HD)
    /// asset, `1` for SD. Sprite scales are divided by this value so an HD
    /// texture is drawn at half scale (skinning.md §4).
    pub scale_denominator: u32,
}

/// One renderer-agnostic draw command.
///
/// [PROPOSED] binding contract shape. Commands within one submitted slice
/// are executed in slice order; a backend may batch consecutive compatible
/// sprites but must never reorder across commands (rendering.md §8
/// "explicit over implicit").
#[derive(Debug, Clone, PartialEq)]
pub enum DrawCommand {
    /// Clears the whole frame to a constant color. Always the first
    /// command of a frame produced by [`crate::snapshot_to_commands`].
    Clear {
        /// Red channel.
        r: u8,
        /// Green channel.
        g: u8,
        /// Blue channel.
        b: u8,
        /// Alpha channel (255 = opaque).
        a: u8,
    },
    /// Draws one textured quad.
    Sprite {
        /// The resolved texture to sample.
        texture: TextureHandle,
        /// Center X position in playfield pixels (512×384 space,
        /// [OBSERVED-PUB] osu! playfield coordinates).
        x_px: f64,
        /// Center Y position in playfield pixels.
        y_px: f64,
        /// Uniform scale relative to the texture's authored size,
        /// already divided by [`TextureHandle::scale_denominator`].
        scale: f64,
        /// Rotation in radians around the sprite center. Always `0.0`
        /// this milestone (no rotating elements are mapped).
        rotation_rad: f64,
        /// Straight-alpha RGBA tint multiplied with the texture.
        tint: [u8; 4],
    },
}
