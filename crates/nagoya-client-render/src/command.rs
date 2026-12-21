//! Renderer-agnostic draw command types.
//!
//! The original foundation set (clear + textured sprite) is preserved for
//! existing snapshot mapping tests. Phase B extends the command vocabulary
//! with solid rectangles, stroke-font text, blend state, axis-aligned
//! clipping and nested transforms (rendering.md §1, §7). Every backend
//! consumes the same ordered command slice; a backend may batch
//! consecutive compatible quads but must never reorder commands.

/// Identifies one resolved skin texture for the renderer.
///
/// A backend keys its GPU texture cache on the full tuple
/// `(package_hash, candidate, scale_denominator)`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TextureHandle {
    /// Identity of the package/provider the texture was resolved from.
    pub package_hash: [u8; 32],
    /// The exact package-relative candidate filename that resolved,
    /// e.g. `hitcircle.png` or `hitcircle@2x.png`.
    pub candidate: String,
    /// Scale denominator of the resolved candidate: `2` for an `@2x` (HD)
    /// asset, `1` for SD. Sprite scales are divided by this value so an HD
    /// texture is drawn at half scale (skinning.md §4).
    pub scale_denominator: u32,
}

/// Blend state for subsequent primitives (until changed).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum BlendMode {
    /// Standard straight-alpha source-over blending.
    #[default]
    Alpha,
    /// Additive blending for glows, lights and sparks.
    Additive,
}

/// Text horizontal anchor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TextAnchor {
    /// `x_px` is the left edge.
    #[default]
    Left,
    /// `x_px` is the horizontal centre.
    Center,
    /// `x_px` is the right edge.
    Right,
}

/// Builds a [`TextureHandle`] using the foundation contract's provider-label
/// hash derivation (SHA-256 over the provider label). Backends and clients
/// use this shared helper so recorded and GPU command streams agree.
pub fn texture_handle(
    provider_label: &str,
    candidate: &str,
    scale_denominator: u32,
) -> TextureHandle {
    use nagoya_client_resources::hash::HashEncoder;
    let mut h = HashEncoder::new();
    h.write_str(provider_label);
    TextureHandle {
        package_hash: h.finish(),
        candidate: candidate.to_string(),
        scale_denominator,
    }
}

/// One renderer-agnostic draw command.
///
/// Commands within one submitted slice execute in slice order.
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
        /// Center X position in logical pixels.
        x_px: f64,
        /// Center Y position in logical pixels.
        y_px: f64,
        /// Uniform scale relative to the texture's authored size,
        /// already divided by [`TextureHandle::scale_denominator`].
        scale: f64,
        /// Rotation in radians around the sprite center.
        rotation_rad: f64,
        /// Straight-alpha RGBA tint multiplied with the texture.
        tint: [u8; 4],
    },
    /// Draws an axis-aligned solid rectangle.
    Rect {
        /// Left edge in logical pixels.
        x_px: f64,
        /// Top edge in logical pixels.
        y_px: f64,
        /// Width in logical pixels.
        width_px: f64,
        /// Height in logical pixels.
        height_px: f64,
        /// Straight-alpha RGBA fill.
        tint: [u8; 4],
    },
    /// Draws a single-line text run with the original Nagoya stroke font.
    Text {
        /// UTF-8 text (ASCII glyphs; other characters render as `?`).
        text: String,
        /// Anchor X position in logical pixels.
        x_px: f64,
        /// Top/em-box Y position in logical pixels.
        y_px: f64,
        /// Cap height in logical pixels (also controls stroke thickness).
        size_px: f64,
        /// Horizontal anchor mode.
        anchor: TextAnchor,
        /// Straight-alpha RGBA color.
        tint: [u8; 4],
    },
    /// Sets the blend mode for subsequent primitives.
    SetBlend(BlendMode),
    /// Pushes an axis-aligned clip rectangle (intersected with the
    /// current clip) in the current transform's coordinate space.
    PushClip {
        /// Left edge.
        x_px: f64,
        /// Top edge.
        y_px: f64,
        /// Width.
        width_px: f64,
        /// Height.
        height_px: f64,
    },
    /// Pops the current clip rectangle.
    PopClip,
    /// Pushes a local transform (`translate + rotate/scale about origin`).
    PushTransform {
        /// X translation.
        translate_x: f64,
        /// Y translation.
        translate_y: f64,
        /// Uniform scale.
        scale: f64,
        /// Rotation in radians.
        rotation_rad: f64,
    },
    /// Pops the current transform.
    PopTransform,
}

impl DrawCommand {
    /// Convenience constructor for a solid rect.
    pub fn rect(x: f32, y: f32, w: f32, h: f32, tint: [u8; 4]) -> Self {
        DrawCommand::Rect {
            x_px: f64::from(x),
            y_px: f64::from(y),
            width_px: f64::from(w),
            height_px: f64::from(h),
            tint,
        }
    }

    /// Convenience constructor for left-anchored text.
    pub fn text(text: impl Into<String>, x: f32, y: f32, size: f32, tint: [u8; 4]) -> Self {
        DrawCommand::Text {
            text: text.into(),
            x_px: f64::from(x),
            y_px: f64::from(y),
            size_px: f64::from(size),
            anchor: TextAnchor::Left,
            tint,
        }
    }
}
