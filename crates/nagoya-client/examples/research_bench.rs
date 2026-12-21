//! Headless research microbenchmarks for the nagoya! client foundation.
//!
//! This example measures **computational** costs of components that exist
//! in the foundation milestone. It does not measure input-to-photon
//! latency, GPU texture upload, audio-device latency, or window-compositor
//! frame pacing because those backends are not implemented yet. Results
//! are printed as JSON lines; they are host-specific measurements, not
//! compatibility claims.

use std::hint::black_box;
use std::time::Instant;

use nagoya_client_audio::{HitsoundCommand, SampleFrameScheduler, TriggerKind};
use nagoya_client_input::{buttons, InputEvent, InputKind, InputQueue, LogicalPosition};
use nagoya_client_render::FramePacer;
use nagoya_client_resources::cache::{ByteBoundedLruCache, CacheKey};
use nagoya_client_skin::default_skin::DefaultSkin;
use nagoya_client_skin::fixtures;
use nagoya_client_skin::registry::{AssetId, Category};
use nagoya_client_skin::resolver::{ResolutionPolicy, Resolver};
use nagoya_domain::Ruleset;

fn emit(name: &str, iterations: u64, elapsed_ns: u128, per_op: &str) {
    let ns = elapsed_ns as f64 / iterations as f64;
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
    let resolver4 = Resolver::new(vec![&pkg_1k], ResolutionPolicy::HighResolution);
    let n_1k = 100u64;
    let start = Instant::now();
    for _ in 0..n_1k {
        let out = resolver4.resolve_texture(&hitcircle);
        black_box(out.status);
    }
    emit(
        "skin_resolver_texture_lookup_1024px",
        n_1k,
        start.elapsed().as_nanos(),
        "lookup",
    );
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
    bench_package_import();
    bench_lru();
}
