//! The [`Renderer`] trait and the headless deterministic
//! [`RecordingRenderer`].
//!
//! A GPU (wgpu) backend is explicitly NOT part of this milestone (client
//! contracts §6; rendering.md §3 recommends wgpu as the future primary
//! backend). The trait is the seam where it will plug in; the recording
//! renderer serves tests, replay validation and headless/VPS operation
//! (rendering.md §8: "a non-wgpu implementation (e.g. a headless renderer
//! for replay validation)").

use crate::command::DrawCommand;

/// A renderer backend: accepts draw commands for the current frame and
/// presents completed frames.
///
/// [PROPOSED] binding contract shape. Semantics expected of every backend
/// (documented so tests can rely on them):
///
/// - [`Renderer::submit`] appends `commands` to the frame currently being
///   built, preserving order. Multiple submits before one present
///   accumulate into a single frame.
/// - [`Renderer::present`] completes the current frame and makes it visible
///   (for a GPU backend: submits to the queue and presents the swapchain
///   image). After `present`, a new empty frame begins.
/// - The trait never blocks on gameplay state and never feeds information
///   back into the simulation (presentation only, gameplay-engine.md §14).
pub trait Renderer {
    /// Appends `commands` to the frame currently being built.
    fn submit(&mut self, commands: &[DrawCommand]);
    /// Completes the current frame and presents it.
    fn present(&mut self);
    /// Notifies the backend of a logical/physical viewport change.
    fn resize(&mut self, width_px: u32, height_px: u32) {
        let _ = (width_px, height_px);
    }
}

/// A headless renderer that records every submitted frame's commands.
///
/// [PROPOSED] binding contract shape, used for tests and for the VPS (no
/// GPU). Deterministic: two recorders fed the same submit/present call
/// sequence produce identical [`frames`](RecordingRenderer::frames).
///
/// Frame model: every [`Renderer::present`] call records exactly one frame
/// in [`frames`](RecordingRenderer::frames) — including an empty frame when
/// nothing was submitted since the previous present — so the recorded frame
/// index always equals the presentation count.
#[derive(Debug, Default)]
pub struct RecordingRenderer {
    /// Every completed frame's commands, in presentation order.
    pub frames: Vec<Vec<DrawCommand>>,
    /// Commands submitted for the frame currently being built.
    pending: Vec<DrawCommand>,
    /// Last viewport width reported through `Renderer::resize`.
    pub width_px: u32,
    /// Last viewport height reported through `Renderer::resize`.
    pub height_px: u32,
}

impl RecordingRenderer {
    /// Creates an empty recorder.
    pub fn new() -> Self {
        Self::default()
    }

    /// The number of presented (recorded) frames so far.
    pub fn frame_count(&self) -> usize {
        self.frames.len()
    }

    /// The total number of commands across all recorded frames.
    pub fn total_command_count(&self) -> usize {
        self.frames.iter().map(Vec::len).sum()
    }

    /// The number of commands submitted but not yet presented.
    pub fn pending_len(&self) -> usize {
        self.pending.len()
    }
}

impl Renderer for RecordingRenderer {
    fn submit(&mut self, commands: &[DrawCommand]) {
        self.pending.extend_from_slice(commands);
    }

    fn present(&mut self) {
        let frame = std::mem::take(&mut self.pending);
        self.frames.push(frame);
    }

    fn resize(&mut self, width_px: u32, height_px: u32) {
        self.width_px = width_px;
        self.height_px = height_px;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::TextureHandle;

    fn sprite(tag: u8) -> DrawCommand {
        DrawCommand::Sprite {
            texture: TextureHandle {
                package_hash: [tag; 32],
                candidate: format!("tex{tag}.png"),
                scale_denominator: 1,
            },
            x_px: f64::from(tag),
            y_px: 0.0,
            scale: 1.0,
            rotation_rad: 0.0,
            tint: [255, 255, 255, 255],
        }
    }

    fn clear() -> DrawCommand {
        DrawCommand::Clear {
            r: 1,
            g: 2,
            b: 3,
            a: 255,
        }
    }

    #[test]
    fn records_frames_in_submission_order() {
        let mut r = RecordingRenderer::new();
        r.submit(&[clear(), sprite(1)]);
        r.present();
        r.submit(&[sprite(2)]);
        r.submit(&[sprite(3)]);
        r.present();
        assert_eq!(
            r.frames,
            vec![vec![clear(), sprite(1)], vec![sprite(2), sprite(3)],]
        );
        assert_eq!(r.frame_count(), 2);
        assert_eq!(r.total_command_count(), 4);
        assert_eq!(r.pending_len(), 0);
    }

    #[test]
    fn present_without_submit_records_an_empty_frame() {
        let mut r = RecordingRenderer::new();
        r.present();
        r.submit(&[sprite(1)]);
        r.present();
        assert_eq!(r.frames, vec![Vec::new(), vec![sprite(1)]]);
    }

    #[test]
    fn submit_after_present_starts_a_new_frame() {
        let mut r = RecordingRenderer::new();
        r.submit(&[sprite(1)]);
        assert_eq!(r.pending_len(), 1);
        assert_eq!(r.frame_count(), 0);
        r.present();
        r.submit(&[sprite(2)]);
        assert_eq!(r.pending_len(), 1);
        assert_eq!(r.frame_count(), 1);
    }

    #[test]
    fn identical_call_sequences_record_identical_frames() {
        // Determinism: run the same scripted sequence twice and compare.
        let run = || {
            let mut r = RecordingRenderer::new();
            for tag in 0..4u8 {
                r.submit(&[clear(), sprite(tag)]);
                r.present();
            }
            r.frames.clone()
        };
        assert_eq!(run(), run());
    }
}
