//! Frame-time, upload and input telemetry primitives.
//!
//! Implements the measurement plumbing behind `perceptual-performance.md`
//! PP-02/PP-03/PP-04: a deterministic frame-time recorder with percentile
//! summaries, missed-vsync/stutter counters and CSV export, plus upload
//! timing counters for the GPU texture cache.

use std::time::Duration;

/// One recorded frame sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameSample {
    /// Frame duration in nanoseconds.
    pub frame_ns: u64,
    /// Target interval in nanoseconds for the limiter/refresh rate.
    pub target_ns: u64,
}

/// Summary statistics for recorded frame times.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FrameTimeSummary {
    /// Number of frames.
    pub frames: u64,
    /// Minimum frame time (ns).
    pub min_ns: u64,
    /// Median (p50) frame time (ns).
    pub p50_ns: u64,
    /// p90 frame time (ns).
    pub p90_ns: u64,
    /// p99 frame time (ns).
    pub p99_ns: u64,
    /// Maximum frame time (ns).
    pub max_ns: u64,
    /// Frames whose duration exceeded the target interval.
    pub missed_vsync: u64,
    /// Frames taking more than twice the median (after warmup).
    pub stutters: u64,
    /// Mean frame time (ns, integer).
    pub mean_ns: u64,
}

/// A bounded ring recorder of frame times.
#[derive(Debug, Clone)]
pub struct FrameTimeRecorder {
    capacity: usize,
    samples: Vec<FrameSample>,
    next: usize,
    total: u64,
}

impl FrameTimeRecorder {
    /// Creates a recorder retaining the last `capacity` samples (0 is
    /// treated as 1).
    pub fn new(capacity: usize) -> Self {
        let capacity = capacity.max(1);
        Self {
            capacity,
            samples: Vec::with_capacity(capacity),
            next: 0,
            total: 0,
        }
    }

    /// Records a frame duration and target interval.
    pub fn record(&mut self, frame: Duration, target: Duration) {
        let sample = FrameSample {
            frame_ns: frame.as_nanos().min(u128::from(u64::MAX)) as u64,
            target_ns: target.as_nanos().min(u128::from(u64::MAX)) as u64,
        };
        if self.samples.len() < self.capacity {
            self.samples.push(sample);
        } else {
            self.samples[self.next] = sample;
            self.next = (self.next + 1) % self.capacity;
        }
        self.total = self.total.saturating_add(1);
    }

    /// Total samples ever recorded.
    pub fn total_recorded(&self) -> u64 {
        self.total
    }

    /// Retained samples in chronological order.
    pub fn samples(&self) -> Vec<FrameSample> {
        if self.samples.len() < self.capacity {
            return self.samples.clone();
        }
        self.samples[self.next..]
            .iter()
            .chain(self.samples[..self.next].iter())
            .copied()
            .collect()
    }

    /// Computes percentile summary over retained samples.
    pub fn summary(&self) -> FrameTimeSummary {
        let samples = self.samples();
        if samples.is_empty() {
            return FrameTimeSummary::default();
        }
        let mut times: Vec<u64> = samples.iter().map(|s| s.frame_ns).collect();
        times.sort_unstable();
        let n = times.len();
        let pct = |p: f64| -> u64 {
            let idx = (((n as f64 - 1.0) * p).round() as usize).min(n - 1);
            times[idx]
        };
        let median = pct(0.5);
        let mean = (times.iter().map(|&t| u128::from(t)).sum::<u128>() / n as u128) as u64;
        let missed = samples
            .iter()
            .filter(|s| s.target_ns > 0 && s.frame_ns > s.target_ns)
            .count() as u64;
        let stutters = samples
            .iter()
            .filter(|s| s.frame_ns > median.saturating_mul(2))
            .count() as u64;
        FrameTimeSummary {
            frames: samples.len() as u64,
            min_ns: times[0],
            p50_ns: median,
            p90_ns: pct(0.90),
            p99_ns: pct(0.99),
            max_ns: *times.last().unwrap_or(&0),
            missed_vsync: missed,
            stutters,
            mean_ns: mean,
        }
    }

    /// Exports retained samples as CSV (`frame_ns,target_ns`).
    pub fn to_csv(&self) -> String {
        let mut out = String::from("frame_ns,target_ns\n");
        for s in self.samples() {
            out.push_str(&format!("{},{}\n", s.frame_ns, s.target_ns));
        }
        out
    }
}

/// Texture upload and GPU-cache instrumentation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TextureUploadStats {
    /// Textures uploaded to the GPU.
    pub uploads: u64,
    /// Total uploaded bytes.
    pub bytes: u64,
    /// Total CPU-side upload time in nanoseconds (includes queue write).
    pub total_ns: u64,
    /// Maximum single upload time in nanoseconds.
    pub max_upload_ns: u64,
    /// GPU cache hits.
    pub cache_hits: u64,
    /// GPU cache misses triggering an upload.
    pub cache_misses: u64,
    /// Entries evicted from the GPU cache by its byte budget.
    pub evictions: u64,
    /// Current GPU cache bytes.
    pub resident_bytes: u64,
}

impl TextureUploadStats {
    /// Records one upload.
    pub fn record_upload(&mut self, bytes: u64, elapsed_ns: u64, evictions: u64, resident: u64) {
        self.uploads = self.uploads.saturating_add(1);
        self.bytes = self.bytes.saturating_add(bytes);
        self.total_ns = self.total_ns.saturating_add(elapsed_ns);
        self.max_upload_ns = self.max_upload_ns.max(elapsed_ns);
        self.evictions = evictions;
        self.resident_bytes = resident;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_summary_percentiles_and_counters() {
        let mut rec = FrameTimeRecorder::new(16);
        let target = Duration::from_nanos(16_666_666);
        for i in 0..10u64 {
            rec.record(Duration::from_nanos((i + 1) * 1_000_000), target);
        }
        // One stutter and missed vsync.
        rec.record(Duration::from_nanos(40_000_000), target);
        let s = rec.summary();
        assert_eq!(s.frames, 11);
        assert_eq!(s.min_ns, 1_000_000);
        assert_eq!(s.max_ns, 40_000_000);
        assert_eq!(s.p50_ns, 6_000_000);
        assert_eq!(s.missed_vsync, 1);
        assert_eq!(s.stutters, 1);
        assert_eq!(rec.total_recorded(), 11);
    }

    #[test]
    fn ring_capacity_and_csv_export() {
        let mut rec = FrameTimeRecorder::new(3);
        for i in 0..5u64 {
            rec.record(Duration::from_nanos(i), Duration::from_nanos(10));
        }
        let samples = rec.samples();
        assert_eq!(samples.len(), 3);
        assert_eq!(samples[0].frame_ns, 2);
        assert_eq!(samples[2].frame_ns, 4);
        let csv = rec.to_csv();
        assert!(csv.starts_with("frame_ns,target_ns\n"));
        assert_eq!(csv.lines().count(), 4);
    }

    #[test]
    fn upload_stats_accumulate() {
        let mut s = TextureUploadStats::default();
        s.record_upload(1024, 100, 0, 1024);
        s.record_upload(2048, 250, 1, 2048);
        assert_eq!(s.uploads, 2);
        assert_eq!(s.bytes, 3072);
        assert_eq!(s.total_ns, 350);
        assert_eq!(s.max_upload_ns, 250);
        assert_eq!(s.evictions, 1);
        assert_eq!(s.resident_bytes, 2048);
    }
}
