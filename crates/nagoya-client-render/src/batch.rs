//! Deterministic CPU-side command tessellation and batching.
//!
//! Converts the ordered [`DrawCommand`] stream into batches of textured or
//! solid quads, resolving nested transforms, axis-aligned clipping,
//! blend-mode switches and stroke-font text into line quads. The GPU
//! backend uploads these batches; headless tests inspect the same output
//! for determinism and draw-call bounds.
//!
//! Batching only merges **consecutive** compatible quads (same texture,
//! blend and clip region) so painter's order is never violated.

use crate::command::{BlendMode, DrawCommand, TextureHandle};
use crate::font;

/// An axis-aligned clip rectangle in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClipRect {
    /// Left edge.
    pub x: f32,
    /// Top edge.
    pub y: f32,
    /// Width.
    pub width: f32,
    /// Height.
    pub height: f32,
}

impl ClipRect {
    /// Intersects two clip rectangles.
    pub fn intersect(self, other: ClipRect) -> Option<ClipRect> {
        let x0 = self.x.max(other.x);
        let y0 = self.y.max(other.y);
        let x1 = (self.x + self.width).min(other.x + other.width);
        let y1 = (self.y + self.height).min(other.y + other.height);
        if x1 <= x0 || y1 <= y0 {
            None
        } else {
            Some(ClipRect {
                x: x0,
                y: y0,
                width: x1 - x0,
                height: y1 - y0,
            })
        }
    }
}

/// One oriented quad ready for GPU vertex expansion.
#[derive(Debug, Clone, PartialEq)]
pub struct Quad {
    /// Center position in logical pixels.
    pub center: [f32; 2],
    /// Width and height in logical pixels.
    pub size: [f32; 2],
    /// Rotation in radians.
    pub rotation: f32,
    /// Full-quad UV rectangle `[u0, v0, u1, v1]`.
    pub uv: [f32; 4],
    /// Straight-alpha RGBA tint.
    pub tint: [u8; 4],
}

/// Consecutive compatible quads grouped into one draw batch.
#[derive(Debug, Clone, PartialEq)]
pub struct DrawBatch {
    /// Texture for this batch; `None` means the solid white texture.
    pub texture: Option<TextureHandle>,
    /// Blend mode.
    pub blend: BlendMode,
    /// Optional logical-pixel scissor clip.
    pub clip: Option<ClipRect>,
    /// Quads in draw order.
    pub quads: Vec<Quad>,
}

/// Tessellation counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BatchStats {
    /// Number of resulting draw batches.
    pub batches: usize,
    /// Number of quads.
    pub quads: usize,
    /// Number of sprites that referenced an unavailable texture (skipped).
    pub missing_textures: usize,
    /// Number of text glyph stroke quads generated.
    pub text_stroke_quads: usize,
    /// Number of solid rect quads.
    pub rect_quads: usize,
    /// Number of sprite quads emitted.
    pub sprite_quads: usize,
}

/// A fully tessellated frame.
#[derive(Debug, Clone, PartialEq)]
pub struct TessellatedFrame {
    /// Frame clear color (first `Clear` command wins).
    pub clear: Option<[u8; 4]>,
    /// Batched quads in draw order.
    pub batches: Vec<DrawBatch>,
    /// Counters.
    pub stats: BatchStats,
}

#[derive(Debug, Clone, Copy)]
struct Transform {
    tx: f32,
    ty: f32,
    scale: f32,
    rot: f32,
}

impl Transform {
    fn identity() -> Self {
        Self {
            tx: 0.0,
            ty: 0.0,
            scale: 1.0,
            rot: 0.0,
        }
    }

    fn apply(&self, x: f32, y: f32) -> [f32; 2] {
        let (s, c) = self.rot.sin_cos();
        let sx = x * self.scale;
        let sy = y * self.scale;
        [sx * c - sy * s + self.tx, sx * s + sy * c + self.ty]
    }

    /// Composes `local` inside `self` (`self(local(p))`).
    fn compose(&self, local: Transform) -> Transform {
        let (s, c) = self.rot.sin_cos();
        let lx = local.tx * self.scale;
        let ly = local.ty * self.scale;
        Transform {
            tx: lx * c - ly * s + self.tx,
            ty: lx * s + ly * c + self.ty,
            scale: self.scale * local.scale,
            rot: self.rot + local.rot,
        }
    }
}

/// Supplies authored pixel dimensions for a texture handle so sprite
/// quads use the texture's real size.
pub type TextureSizeLookup<'a> = &'a dyn Fn(&TextureHandle) -> Option<(u32, u32)>;

/// Tessellates and batches a command slice.
pub fn tessellate(
    commands: &[DrawCommand],
    texture_size: TextureSizeLookup<'_>,
) -> TessellatedFrame {
    let mut frame = TessellatedFrame {
        clear: None,
        batches: Vec::new(),
        stats: BatchStats::default(),
    };
    let mut transforms = vec![Transform::identity()];
    let mut clips: Vec<Option<ClipRect>> = vec![None];
    let mut blend = BlendMode::Alpha;
    let mut current_batch_key: Option<(Option<TextureHandle>, BlendMode, Option<ClipRect>)> = None;

    let mut push_quad = |frame: &mut TessellatedFrame,
                         texture: Option<TextureHandle>,
                         blend: BlendMode,
                         clip: Option<ClipRect>,
                         quad: Quad| {
        let key = (texture, blend, clip);
        if current_batch_key.as_ref() != Some(&key) {
            frame.batches.push(DrawBatch {
                texture: key.0.clone(),
                blend: key.1,
                clip: key.2,
                quads: Vec::new(),
            });
            current_batch_key = Some(key);
        }
        if let Some(batch) = frame.batches.last_mut() {
            batch.quads.push(quad);
        }
        frame.stats.quads += 1;
    };

    for command in commands {
        match command {
            DrawCommand::Clear { r, g, b, a } => {
                if frame.clear.is_none() {
                    frame.clear = Some([*r, *g, *b, *a]);
                }
            }
            DrawCommand::SetBlend(mode) => blend = *mode,
            DrawCommand::PushClip {
                x_px,
                y_px,
                width_px,
                height_px,
            } => {
                let t = *transforms.last().unwrap_or(&Transform::identity());
                let p0 = t.apply(*x_px as f32, *y_px as f32);
                let p1 = t.apply((*x_px + *width_px) as f32, (*y_px + *height_px) as f32);
                let rect = ClipRect {
                    x: p0[0].min(p1[0]),
                    y: p0[1].min(p1[1]),
                    width: (p1[0] - p0[0]).abs(),
                    height: (p1[1] - p0[1]).abs(),
                };
                let parent = clips.last().copied().flatten();
                let next = match parent {
                    Some(parent) => parent.intersect(rect),
                    None => Some(rect),
                };
                clips.push(next);
            }
            DrawCommand::PopClip => {
                if clips.len() > 1 {
                    clips.pop();
                }
            }
            DrawCommand::PushTransform {
                translate_x,
                translate_y,
                scale,
                rotation_rad,
            } => {
                let parent = *transforms.last().unwrap_or(&Transform::identity());
                let local = Transform {
                    tx: *translate_x as f32,
                    ty: *translate_y as f32,
                    scale: *scale as f32,
                    rot: *rotation_rad as f32,
                };
                transforms.push(parent.compose(local));
            }
            DrawCommand::PopTransform => {
                if transforms.len() > 1 {
                    transforms.pop();
                }
            }
            DrawCommand::Rect {
                x_px,
                y_px,
                width_px,
                height_px,
                tint,
            } => {
                let t = *transforms.last().unwrap_or(&Transform::identity());
                let center = t.apply(
                    (*x_px + *width_px / 2.0) as f32,
                    (*y_px + *height_px / 2.0) as f32,
                );
                let quad = Quad {
                    center,
                    size: [
                        (*width_px as f32 * t.scale).abs(),
                        (*height_px as f32 * t.scale).abs(),
                    ],
                    rotation: t.rot,
                    uv: [0.0, 0.0, 1.0, 1.0],
                    tint: *tint,
                };
                frame.stats.rect_quads += 1;
                push_quad(
                    &mut frame,
                    None,
                    blend,
                    clips.last().copied().flatten(),
                    quad,
                );
            }
            DrawCommand::Text {
                text,
                x_px,
                y_px,
                size_px,
                anchor,
                tint,
            } => {
                let t = *transforms.last().unwrap_or(&Transform::identity());
                let lines =
                    font::text_lines(text, *x_px as f32, *y_px as f32, *size_px as f32, *anchor);
                for line in lines {
                    let a = t.apply(line.x1, line.y1);
                    let b = t.apply(line.x2, line.y2);
                    let dx = b[0] - a[0];
                    let dy = b[1] - a[1];
                    let len = (dx * dx + dy * dy).sqrt();
                    if len <= f32::EPSILON {
                        continue;
                    }
                    let thickness = (line.thickness * t.scale).max(0.5);
                    let quad = Quad {
                        center: [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0],
                        size: [len + thickness, thickness],
                        rotation: dy.atan2(dx),
                        uv: [0.0, 0.0, 1.0, 1.0],
                        tint: *tint,
                    };
                    frame.stats.text_stroke_quads += 1;
                    push_quad(
                        &mut frame,
                        None,
                        blend,
                        clips.last().copied().flatten(),
                        quad,
                    );
                }
            }
            DrawCommand::Sprite {
                texture,
                x_px,
                y_px,
                scale,
                rotation_rad,
                tint,
            } => {
                let Some((tex_w, tex_h)) = texture_size(texture) else {
                    frame.stats.missing_textures += 1;
                    continue;
                };
                let t = *transforms.last().unwrap_or(&Transform::identity());
                let center = t.apply(*x_px as f32, *y_px as f32);
                let w = tex_w as f32 * *scale as f32 * t.scale;
                let h = tex_h as f32 * *scale as f32 * t.scale;
                let quad = Quad {
                    center,
                    size: [w.abs(), h.abs()],
                    rotation: t.rot + *rotation_rad as f32,
                    uv: [0.0, 0.0, 1.0, 1.0],
                    tint: *tint,
                };
                frame.stats.sprite_quads += 1;
                push_quad(
                    &mut frame,
                    Some(texture.clone()),
                    blend,
                    clips.last().copied().flatten(),
                    quad,
                );
            }
        }
    }
    frame.stats.batches = frame.batches.len();
    frame
}

/// Converts one quad into four corner positions in logical pixels
/// (top-left, top-right, bottom-right, bottom-left order).
pub fn quad_corners(quad: &Quad) -> [[f32; 2]; 4] {
    let hw = quad.size[0] / 2.0;
    let hh = quad.size[1] / 2.0;
    let (s, c) = quad.rotation.sin_cos();
    let local = [(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)];
    let mut out = [[0.0f32; 2]; 4];
    for (i, (x, y)) in local.into_iter().enumerate() {
        out[i] = [
            quad.center[0] + x * c - y * s,
            quad.center[1] + x * s + y * c,
        ];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::TextAnchor;

    fn handle(name: &str) -> TextureHandle {
        TextureHandle {
            package_hash: [1; 32],
            candidate: name.to_string(),
            scale_denominator: 1,
        }
    }

    #[test]
    fn clear_and_rect_batching_merges_consecutive_compatible_quads() {
        let commands = vec![
            DrawCommand::Clear {
                r: 1,
                g: 2,
                b: 3,
                a: 255,
            },
            DrawCommand::rect(0.0, 0.0, 10.0, 10.0, [255, 0, 0, 255]),
            DrawCommand::rect(20.0, 0.0, 10.0, 10.0, [0, 255, 0, 255]),
            DrawCommand::SetBlend(BlendMode::Additive),
            DrawCommand::rect(40.0, 0.0, 10.0, 10.0, [0, 0, 255, 255]),
        ];
        let frame = tessellate(&commands, &|_| Some((2, 2)));
        assert_eq!(frame.clear, Some([1, 2, 3, 255]));
        assert_eq!(frame.batches.len(), 2);
        assert_eq!(frame.batches[0].quads.len(), 2);
        assert_eq!(frame.batches[0].blend, BlendMode::Alpha);
        assert_eq!(frame.batches[1].blend, BlendMode::Additive);
        assert_eq!(frame.stats.rect_quads, 3);
        assert_eq!(frame.stats.quads, 3);
    }

    #[test]
    fn sprites_use_authored_texture_size_and_skip_missing_honestly() {
        let h = handle("tex.png");
        let commands = vec![
            DrawCommand::Sprite {
                texture: h.clone(),
                x_px: 100.0,
                y_px: 50.0,
                scale: 0.5,
                rotation_rad: 0.0,
                tint: [255; 4],
            },
            DrawCommand::Sprite {
                texture: handle("missing.png"),
                x_px: 0.0,
                y_px: 0.0,
                scale: 1.0,
                rotation_rad: 0.0,
                tint: [255; 4],
            },
        ];
        let frame = tessellate(&commands, &|h| {
            if h.candidate == "tex.png" {
                Some((128, 64))
            } else {
                None
            }
        });
        assert_eq!(frame.stats.sprite_quads, 1);
        assert_eq!(frame.stats.missing_textures, 1);
        let quad = &frame.batches[0].quads[0];
        assert_eq!(quad.center, [100.0, 50.0]);
        assert_eq!(quad.size, [64.0, 32.0]);
    }

    #[test]
    fn transforms_and_clips_compose_in_order() {
        let commands = vec![
            DrawCommand::PushTransform {
                translate_x: 100.0,
                translate_y: 50.0,
                scale: 2.0,
                rotation_rad: 0.0,
            },
            DrawCommand::PushClip {
                x_px: 0.0,
                y_px: 0.0,
                width_px: 10.0,
                height_px: 10.0,
            },
            DrawCommand::rect(5.0, 5.0, 2.0, 2.0, [255; 4]),
            DrawCommand::PopClip,
            DrawCommand::PopTransform,
            DrawCommand::rect(0.0, 0.0, 1.0, 1.0, [255; 4]),
        ];
        let frame = tessellate(&commands, &|_| Some((1, 1)));
        assert_eq!(frame.batches.len(), 2);
        let clipped = &frame.batches[0];
        assert_eq!(
            clipped.clip,
            Some(ClipRect {
                x: 100.0,
                y: 50.0,
                width: 20.0,
                height: 20.0
            })
        );
        assert_eq!(clipped.quads[0].center, [112.0, 62.0]);
        assert_eq!(clipped.quads[0].size, [4.0, 4.0]);
        assert_eq!(frame.batches[1].clip, None);
    }

    #[test]
    fn text_tessellates_to_stroke_quads_deterministically() {
        let commands = vec![DrawCommand::Text {
            text: "NAGOYA 123".to_string(),
            x_px: 10.0,
            y_px: 20.0,
            size_px: 12.0,
            anchor: TextAnchor::Left,
            tint: [255, 255, 255, 255],
        }];
        let a = tessellate(&commands, &|_| Some((1, 1)));
        let b = tessellate(&commands, &|_| Some((1, 1)));
        assert_eq!(a, b);
        assert!(a.stats.text_stroke_quads > 20);
        assert!(a.batches.iter().all(|b| b.texture.is_none()));
    }

    #[test]
    fn sprite_batches_split_on_texture_or_clip_changes() {
        let a = handle("a.png");
        let b = handle("b.png");
        let commands = vec![
            DrawCommand::Sprite {
                texture: a.clone(),
                x_px: 0.0,
                y_px: 0.0,
                scale: 1.0,
                rotation_rad: 0.0,
                tint: [255; 4],
            },
            DrawCommand::Sprite {
                texture: b.clone(),
                x_px: 0.0,
                y_px: 0.0,
                scale: 1.0,
                rotation_rad: 0.0,
                tint: [255; 4],
            },
            DrawCommand::Sprite {
                texture: a.clone(),
                x_px: 0.0,
                y_px: 0.0,
                scale: 1.0,
                rotation_rad: 0.0,
                tint: [255; 4],
            },
            DrawCommand::PushClip {
                x_px: 0.0,
                y_px: 0.0,
                width_px: 10.0,
                height_px: 10.0,
            },
            DrawCommand::Sprite {
                texture: a,
                x_px: 0.0,
                y_px: 0.0,
                scale: 1.0,
                rotation_rad: 0.0,
                tint: [255; 4],
            },
        ];
        let frame = tessellate(&commands, &|_| Some((4, 4)));
        assert_eq!(frame.batches.len(), 4);
        assert_eq!(frame.stats.batches, 4);
    }
}
