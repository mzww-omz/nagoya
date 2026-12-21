#![cfg(feature = "gpu")]

use std::sync::Arc;

use nagoya_client_render::{
    BlendMode, DrawCommand, GpuError, GpuRenderer, TextAnchor, TextureHandle, TextureImage,
    TextureSource,
};

struct Source {
    calls: usize,
    width: u32,
    height: u32,
}

impl TextureSource for Source {
    fn texture(&mut self, handle: &TextureHandle) -> Option<TextureImage> {
        self.calls += 1;
        if handle.candidate != "tex.png" {
            return None;
        }
        let mut rgba = Vec::with_capacity((self.width * self.height * 4) as usize);
        for _ in 0..self.width * self.height {
            rgba.extend_from_slice(&[40, 200, 90, 255]);
        }
        Some(TextureImage {
            width: self.width,
            height: self.height,
            rgba,
        })
    }
}

fn handle() -> TextureHandle {
    TextureHandle {
        package_hash: [7; 32],
        candidate: "tex.png".to_string(),
        scale_denominator: 1,
    }
}

#[test]
fn gpu_headless_renders_primitives_textures_and_reads_back() {
    let mut gpu = match GpuRenderer::new_headless(64, 64) {
        Ok(g) => g,
        Err(GpuError::NoAdapter(reason)) => {
            eprintln!("skipping GPU smoke test: no adapter ({reason})");
            return;
        }
        Err(other) => panic!("headless GPU init failed: {other}"),
    };
    assert!(!gpu.adapter_label().is_empty());
    let commands = vec![
        DrawCommand::Clear {
            r: 10,
            g: 12,
            b: 20,
            a: 255,
        },
        DrawCommand::rect(0.0, 0.0, 20.0, 20.0, [220, 30, 30, 255]),
        DrawCommand::PushClip {
            x_px: 0.0,
            y_px: 0.0,
            width_px: 64.0,
            height_px: 64.0,
        },
        DrawCommand::Sprite {
            texture: handle(),
            x_px: 48.0,
            y_px: 48.0,
            scale: 1.0,
            rotation_rad: 0.0,
            tint: [255, 255, 255, 255],
        },
        DrawCommand::SetBlend(BlendMode::Additive),
        DrawCommand::Text {
            text: "NAGOYA".to_string(),
            x_px: 4.0,
            y_px: 40.0,
            size_px: 10.0,
            anchor: TextAnchor::Left,
            tint: [255, 255, 255, 255],
        },
        DrawCommand::PopClip,
    ];
    let mut source = Source {
        calls: 0,
        width: 8,
        height: 8,
    };
    let stats1 = gpu.render(&commands, &mut source).expect("first GPU frame");
    assert_eq!(source.calls, 1);
    assert_eq!(stats1.uploads.uploads, 1);
    assert_eq!(stats1.uploads.cache_misses, 1);
    assert_eq!(stats1.uploads.cache_hits, 0);
    assert_eq!(stats1.uploads.bytes, 8 * 8 * 4);
    assert_eq!(stats1.tessellation.missing_textures, 0);
    assert!(stats1.tessellation.sprite_quads == 1);
    assert!(stats1.draw_calls >= 3);
    assert!(stats1.vertices >= 18);

    let (w, h, pixels) = gpu.readback_rgba().expect("readback");
    assert_eq!((w, h), (64, 64));
    assert_eq!(pixels.len(), 64 * 64 * 4);
    let px = |x: u32, y: u32| -> [u8; 4] {
        let i = ((y * w + x) * 4) as usize;
        [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
    };
    // Red rect at (5,5).
    let red = px(5, 5);
    assert!(red[0] > 180 && red[1] < 140 && red[2] < 140, "red={red:?}");
    // Green texture sprite near center.
    let green = px(48, 48);
    assert!(green[1] > 150 && green[0] < 140, "green={green:?}");
    // Clear color outside all geometry (bottom-left).
    let clear = px(2, 60);
    assert!(clear[2] >= clear[0] && clear[0] < 80, "clear={clear:?}");

    // Second frame reuses the GPU texture cache: no new upload.
    let stats2 = gpu
        .render(&commands, &mut source)
        .expect("second GPU frame");
    assert_eq!(
        source.calls, 1,
        "texture source must not be queried on cache hit"
    );
    assert_eq!(stats2.uploads.uploads, 1);
    assert_eq!(stats2.uploads.cache_hits, 1);
    gpu.clear_textures();
    assert_eq!(gpu.upload_stats().resident_bytes, 0);
}

#[test]
fn gpu_rejects_malformed_upload_and_supports_null_source() {
    let mut gpu = match GpuRenderer::new_headless(16, 16) {
        Ok(g) => g,
        Err(GpuError::NoAdapter(_)) => return,
        Err(other) => panic!("headless GPU init failed: {other}"),
    };
    struct Bad;
    impl TextureSource for Bad {
        fn texture(&mut self, _: &TextureHandle) -> Option<TextureImage> {
            Some(TextureImage {
                width: 4,
                height: 4,
                rgba: vec![0; 3],
            })
        }
    }
    let commands = vec![DrawCommand::Sprite {
        texture: handle(),
        x_px: 8.0,
        y_px: 8.0,
        scale: 1.0,
        rotation_rad: 0.0,
        tint: [255; 4],
    }];
    let err = gpu.render(&commands, &mut Bad).unwrap_err();
    assert!(matches!(err, GpuError::InvalidTexture(_)));
    // Null source skips missing sprite honestly.
    let stats = gpu
        .render(&commands, &mut nagoya_client_render::NullTextureSource)
        .unwrap();
    assert_eq!(stats.tessellation.missing_textures, 1);
    assert_eq!(stats.draw_calls, 0);
    assert!(matches!(gpu.readback_rgba(), Ok(_)));
    let _ = Arc::new(());
}
