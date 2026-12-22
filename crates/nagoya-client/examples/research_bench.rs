//! Headless research microbenchmarks for the nagoya! client foundation.
//!
//! Phase II/III measurements: deterministic skin/input/audio components,
//! cold vs warm cached resolver lookups, and headless GPU render/upload
//! timing. These remain host-specific computational measurements; they do
//! not claim input-to-photon, hardware audio latency or compositor pacing.

use std::hint::black_box;
use std::time::Instant;

use nagoya_client_audio::{HitsoundCommand, SampleFrameScheduler, TriggerKind};
use nagoya_client_input::{buttons, InputEvent, InputKind, InputQueue, LogicalPosition};
use nagoya_client_render::gpu::{GpuRenderer, TextureImage, TextureSource};
use nagoya_client_render::{DrawCommand, FramePacer, TextureHandle};
use nagoya_client_resources::cache::{ByteBoundedLruCache, CacheKey};
use nagoya_client_skin::default_skin::DefaultSkin;
use nagoya_client_skin::fixtures;
use nagoya_client_skin::registry::{AssetId, Category};
use nagoya_client_skin::resolver::{ResolutionPolicy, Resolver};
use nagoya_domain::Ruleset;

fn emit(name: &str, iterations: u64, elapsed_ns: u128, per_op: &str) {
    let ns = elapsed_ns as f64 / iterations.max(1) as f64;
    println!(
        "{{\"benchmark\":\"{name}\",\"iterations\":{iterations},\"total_ms\":{:.3},\"ns_per_op\":{:.1},\"unit\":\"{per_op}\"}}",
        elapsed_ns as f64 / 1_000_000.0,
        ns
    );
}

fn input_event(seq: u64) -> InputEvent {
    InputEvent::synthetic(
        seq,
        1,
        InputKind::Press,
        1_000_000 * seq as i64,
        Some(LogicalPosition::from_px(256.0, 192.0)),
        buttons::PRIMARY,
    )
}

fn bench_input_queue() {
    let n = 1_000_000u64;
    let mut q = InputQueue::new(4096);
    let start = Instant::now();
    for i in 0..n {
        let _ = q.try_push(input_event(i));
        if q.len() == 4096 {
            let _ = black_box(q.pop());
        }
    }
    emit(
        "input_queue_push_pop_full_ring",
        n,
        start.elapsed().as_nanos(),
        "event",
    );

    let mut q = InputQueue::new(4096);
    let start = Instant::now();
    for i in 0..n {
        let _ = q.try_push(input_event(i));
        if q.len() == 64 {
            let _ = black_box(q.drain(64));
        }
    }
    emit(
        "input_queue_push_batch_drain_64",
        n,
        start.elapsed().as_nanos(),
        "event",
    );
}

fn bench_pacer() {
    for fps in [60u32, 120, 144, 240] {
        let mut pacer = FramePacer::new(fps);
        let n = 1_000_000u64;
        let start = Instant::now();
        let mut now = 0i64;
        for _ in 0..n {
            now = pacer.next_deadline_ns(now);
            black_box(now);
        }
        emit(
            &format!("frame_pacer_{fps}fps_deadline"),
            n,
            start.elapsed().as_nanos(),
            "call",
        );
    }
}

fn bench_audio_scheduler() {
    let mut sched = SampleFrameScheduler::new(4096, 64);
    let n = 100_000u64;
    let start = Instant::now();
    for i in 0..n {
        let cmd = HitsoundCommand {
            event_id: i,
            sample_id: i % 7,
            due_sample_frame: i as i64,
            volume_pm: 1000,
            balance_pm: 0,
            rate_ppm: 1_000_000,
            generation: 1,
            trigger_kind: TriggerKind::PlayerHit,
        };
        let _ = sched.schedule(cmd);
        if i % 64 == 63 {
            let _ = black_box(sched.due_up_to(i as i64));
        }
    }
    emit(
        "audio_scheduler_schedule_due_64",
        n,
        start.elapsed().as_nanos(),
        "command",
    );
}

fn bench_skin_resolver() {
    let user = fixtures::f03_user_sd_and_hd();
    let default = DefaultSkin::generate();
    let resolver = Resolver::new(vec![&user, &default], ResolutionPolicy::HighResolution);
    let hitcircle = AssetId::new(Ruleset::Osu, Category::Gameplay, "hitcircle");
    let n = 50_000u64;
    let start = Instant::now();
    for _ in 0..n {
        let out = resolver.resolve_texture(&hitcircle);
        black_box(out.status);
    }
    emit(
        "skin_resolver_texture_lookup_hitcircle",
        n,
        start.elapsed().as_nanos(),
        "lookup",
    );

    let follow = AssetId::new(Ruleset::Osu, Category::Gameplay, "followpoint");
    let frames = fixtures::f04_frames("frames", &[0, 1, 2]);
    let resolver2 = Resolver::new(vec![&frames], ResolutionPolicy::HighResolution);
    let start = Instant::now();
    for _ in 0..n {
        let out = resolver2.resolve_animation(&follow);
        black_box(out.frames.len());
    }
    emit(
        "skin_resolver_animation_lookup_3_frames",
        n,
        start.elapsed().as_nanos(),
        "lookup",
    );

    // A representative 512x512 texture exercises PNG decode + alpha scan.
    let pixels = vec![[128u8, 64, 32, 255]; 512 * 512];
    let large_png = fixtures::png_rgba(512, 512, &pixels);
    let large = fixtures::build_package("large", vec![("hitcircle.png".to_string(), large_png)]);
    let resolver3 = Resolver::new(vec![&large], ResolutionPolicy::HighResolution);
    let n_large = 200u64;
    let start = Instant::now();
    for _ in 0..n_large {
        let out = resolver3.resolve_texture(&hitcircle);
        black_box(out.status);
    }
    emit(
        "skin_resolver_texture_lookup_512px",
        n_large,
        start.elapsed().as_nanos(),
        "lookup",
    );

    let pixels_1k = vec![[128u8, 64, 32, 255]; 1024 * 1024];
    let large_1k = fixtures::png_rgba(1024, 1024, &pixels_1k);
    let pkg_1k = fixtures::build_package("large-1k", vec![("hitcircle.png".to_string(), large_1k)]);
    // Cold: fresh resolver (empty cache) per lookup measures decode + alpha scan.
    let n_cold = 20u64;
    let start = Instant::now();
    for _ in 0..n_cold {
        let resolver = Resolver::new(vec![&pkg_1k], ResolutionPolicy::HighResolution);
        let out = resolver.resolve_texture(&hitcircle);
        black_box(out.status);
    }
    emit(
        "skin_resolver_texture_lookup_1024px_cold",
        n_cold,
        start.elapsed().as_nanos(),
        "lookup",
    );
    // Warm: content-keyed cache hit on the same resolver (the hot path).
    let resolver_warm = Resolver::new(vec![&pkg_1k], ResolutionPolicy::HighResolution);
    let first = resolver_warm.resolve_texture(&hitcircle);
    black_box(first.status);
    let n_warm = 1_000_000u64;
    let start = Instant::now();
    for _ in 0..n_warm {
        let out = resolver_warm.resolve_texture(&hitcircle);
        black_box(out.status);
    }
    let stats = resolver_warm.cache_stats();
    emit(
        "skin_resolver_texture_lookup_1024px_warm_cache",
        n_warm,
        start.elapsed().as_nanos(),
        "lookup",
    );
    println!(
        "{{\"metric\":\"skin_cache_stats\",\"texture_hits\":{},\"texture_misses\":{},\"decode_hits\":{},\"decode_misses\":{},\"decoded_bytes\":{},\"evictions\":{}}}",
        stats.texture_hits, stats.texture_misses, stats.decode_hits, stats.decode_misses, stats.decoded_bytes, stats.evictions
    );
    let n_anim_warm = 200_000u64;
    let resolver_anim = Resolver::new(vec![&frames], ResolutionPolicy::HighResolution);
    let _ = resolver_anim.resolve_animation(&follow);
    let start = Instant::now();
    for _ in 0..n_anim_warm {
        let out = resolver_anim.resolve_animation(&follow);
        black_box(out.frames.len());
    }
    emit(
        "skin_resolver_animation_lookup_3_frames_warm_cache",
        n_anim_warm,
        start.elapsed().as_nanos(),
        "lookup",
    );
}

struct BenchTextureSource {
    skin: DefaultSkin,
    decoded: std::collections::BTreeMap<String, TextureImage>,
}

impl TextureSource for BenchTextureSource {
    fn texture(&mut self, handle: &TextureHandle) -> Option<TextureImage> {
        if let Some(img) = self.decoded.get(&handle.candidate) {
            return Some(TextureImage {
                width: img.width,
                height: img.height,
                rgba: img.rgba.clone(),
            });
        }
        let bytes = self.skin.get(&handle.candidate)?;
        let decoded =
            nagoya_client_skin::image::decode_image_bounded(bytes, 4096 * 4096, 4096 * 4096 * 4)
                .ok()?;
        let img = TextureImage {
            width: decoded.width,
            height: decoded.height,
            rgba: decoded.rgba.clone(),
        };
        self.decoded.insert(handle.candidate.clone(), img);
        Some(TextureImage {
            width: decoded.width,
            height: decoded.height,
            rgba: decoded.rgba,
        })
    }
}

fn bench_gpu_headless() {
    let mut gpu = match GpuRenderer::new_headless(1280, 800) {
        Ok(g) => g,
        Err(err) => {
            println!("{{\"metric\":\"gpu_headless_unavailable\",\"reason\":\"{err}\"}}");
            return;
        }
    };
    println!(
        "{{\"metric\":\"gpu_adapter\",\"adapter\":\"{}\"}}",
        gpu.adapter_label()
    );
    let skin = DefaultSkin::generate();
    let handle = nagoya_client_render::texture_handle("nagoya-default", "hitcircle.png", 1);
    let mut commands = vec![
        DrawCommand::Clear {
            r: 11,
            g: 16,
            b: 24,
            a: 255,
        },
        DrawCommand::rect(0.0, 0.0, 1280.0, 72.0, [15, 22, 34, 255]),
        DrawCommand::text(
            "NAGOYA FRAME BENCHMARK",
            64.0,
            24.0,
            24.0,
            [242, 184, 75, 255],
        ),
    ];
    for i in 0..40 {
        let x = 120.0 + (i % 10) as f32 * 100.0;
        let y = 180.0 + (i / 10) as f32 * 140.0;
        commands.push(DrawCommand::rect(x, y, 76.0, 76.0, [26, 39, 60, 255]));
        commands.push(DrawCommand::Sprite {
            texture: handle.clone(),
            x_px: f64::from(x + 38.0),
            y_px: f64::from(y + 38.0),
            scale: 0.45,
            rotation_rad: 0.0,
            tint: [242, 184, 75, 255],
        });
    }
    let mut source = BenchTextureSource {
        skin,
        decoded: std::collections::BTreeMap::new(),
    };
    // Cold frame includes first upload.
    let start = Instant::now();
    let first = gpu.render(&commands, &mut source).expect("first frame");
    let first_ns = start.elapsed().as_nanos();
    println!(
        "{{\"metric\":\"gpu_frame_cold\",\"ns\":{},\"draw_calls\":{},\"vertices\":{},\"uploads\":{},\"cache_miss\":{}}}",
        first_ns, first.draw_calls, first.vertices, first.uploads.uploads, first.uploads.cache_misses
    );
    let frames = 200u64;
    let start = Instant::now();
    for _ in 0..frames {
        let stats = gpu.render(&commands, &mut source).expect("warm frame");
        black_box(stats.draw_calls);
    }
    let elapsed = start.elapsed().as_nanos();
    emit(
        "gpu_headless_frame_warm_40_sprites_text",
        frames,
        elapsed,
        "frame",
    );
    let stats = gpu.upload_stats();
    println!(
        "{{\"metric\":\"gpu_texture_cache\",\"uploads\":{},\"bytes\":{},\"cache_hits\":{},\"cache_misses\":{},\"evictions\":{},\"max_upload_ns\":{}}}",
        stats.uploads, stats.bytes, stats.cache_hits, stats.cache_misses, stats.evictions, stats.max_upload_ns
    );
    let start = Instant::now();
    let readback = gpu.readback_rgba();
    let readback_ns = start.elapsed().as_nanos();
    if let Ok((w, h, pixels)) = readback {
        println!(
            "{{\"metric\":\"gpu_readback\",\"width\":{w},\"height\":{h},\"bytes\":{},\"ns\":{readback_ns}}}",
            pixels.len()
        );
    }
}

fn bench_package_import() {
    let entries = vec![
        (
            "skin.ini".to_string(),
            b"[General]\nVersion: 2.0\n".to_vec(),
        ),
        ("hitcircle.png".to_string(), fixtures::marker_sd_png()),
        ("hitcircle@2x.png".to_string(), fixtures::marker_hd_png()),
        ("PROVENANCE".to_string(), fixtures::provenance_bytes()),
    ];
    let limits = nagoya_client_skin::package::ImportLimits::default();
    let n = 5_000u64;
    let start = Instant::now();
    for i in 0..n {
        let pkg = nagoya_client_skin::package::SkinPackage::from_entries(
            entries.clone(),
            &limits,
            &format!("bench-{i}"),
        )
        .expect("fixture package imports");
        black_box(pkg.hash);
    }
    emit(
        "skin_package_from_entries_4_files",
        n,
        start.elapsed().as_nanos(),
        "import",
    );
}

fn bench_lru() {
    let mut cache: ByteBoundedLruCache<u32> = ByteBoundedLruCache::new(1024 * 1024);
    let n = 200_000u64;
    let start = Instant::now();
    for i in 0..n {
        let key = CacheKey::new("bench", [(i % 1000) as u8; 32]);
        let _ = cache.insert(key.clone(), i as u32, 64);
        let _ = cache.get(&key);
    }
    emit(
        "resource_lru_insert_get",
        n,
        start.elapsed().as_nanos(),
        "op",
    );
}

fn main() {
    bench_input_queue();
    bench_pacer();
    bench_audio_scheduler();
    bench_skin_resolver();
    bench_gpu_headless();
    bench_package_import();
    bench_lru();
}
