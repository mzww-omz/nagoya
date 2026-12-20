//! A simple frame pacer: next presentation deadline from a target fps and
//! a monotonic "now".
//!
//! [PROPOSED] binding contract shape (client contracts,
//! `nagoya-client-render`). The pacer is deliberately dumb: it computes
//! deadlines, it never sleeps, never reads a clock itself, and never
//! affects gameplay (rendering.md §6, audio-timing.md §6–7 own the real
//! pacing strategy; this milestone needs only deterministic deadline
//! arithmetic for tests and headless operation).
//!
//! ## Semantics ([PROPOSED], exact)
//!
//! - `interval_ns = 1_000_000_000 / target_fps` (integer floor division).
//!   `target_fps` must be in `1..=1_000_000_000` so the interval is at
//!   least 1 ns.
//! - Deadlines lie on a grid anchored at the first call's `now_ns`:
//!   `deadline_k = anchor + k * interval_ns` for `k >= 1`.
//! - [`FramePacer::next_deadline_ns`] returns the smallest grid deadline
//!   **strictly greater** than the given `now_ns`. Consequences:
//!   - the first call (anchor = `now_ns`) returns `now_ns + interval_ns`;
//!   - calling exactly ON a deadline returns the FOLLOWING deadline (the
//!     current one is due now, so the next presentation is one interval
//!     later) — the exact-boundary rule;
//!   - calling between deadlines returns the upcoming one;
//!   - after a long stall the pacer skips missed deadlines instead of
//!     replaying them in the past (grid arithmetic, no catch-up loop).
//! - All arithmetic uses `i128` intermediates; a deadline that would
//!   exceed `i64` range saturates at `i64::MAX`/`i64::MIN` (documented
//!   degradation near the representable time limit).
//! - A `now_ns` earlier than the anchor (a non-monotonic clock, which the
//!   platform contract forbids) still yields `anchor + interval_ns`, the
//!   first grid deadline after the anchor.

/// A simple frame pacer computing presentation deadlines on a fixed grid.
///
/// [PROPOSED] binding contract shape. Deterministic: a pacer is a pure
/// function of (target fps, first-call anchor, call sequence).
#[derive(Debug, Clone)]
pub struct FramePacer {
    interval_ns: i64,
    anchor_ns: Option<i64>,
}

impl FramePacer {
    /// Creates a pacer targeting `target_fps` frames per second.
    ///
    /// # Panics
    ///
    /// Panics if `target_fps` is `0` or greater than `1_000_000_000`
    /// (either would make the frame interval zero nanoseconds, which is
    /// meaningless for a deadline computer). This mirrors the workspace
    /// convention of asserting constructor invariants
    /// (`Session::new` asserts a positive queue capacity).
    pub fn new(target_fps: u32) -> Self {
        assert!(target_fps > 0, "target_fps must be positive");
        assert!(
            target_fps <= 1_000_000_000,
            "target_fps above 1e9 yields a zero-nanosecond interval"
        );
        Self {
            interval_ns: 1_000_000_000 / i64::from(target_fps),
            anchor_ns: None,
        }
    }

    /// The frame interval in nanoseconds (`1_000_000_000 / target_fps`,
    /// floor division).
    pub fn interval_ns(&self) -> i64 {
        self.interval_ns
    }

    /// Returns the deadline of the next presentation strictly after
    /// `now_ns`, on the grid anchored at the first call (see the module
    /// docs for the exact rules).
    ///
    /// The result is always `> now_ns` except when saturation at
    /// `i64::MAX` makes a strictly-greater deadline unrepresentable.
    pub fn next_deadline_ns(&mut self, now_ns: i64) -> i64 {
        let anchor = *self.anchor_ns.get_or_insert(now_ns);
        let interval = i128::from(self.interval_ns);
        let elapsed = i128::from(now_ns) - i128::from(anchor);
        // Smallest k >= 1 with anchor + k*interval > now_ns.
        let k = if elapsed < 0 {
            1
        } else {
            elapsed / interval + 1
        };
        let deadline = i128::from(anchor) + k * interval;
        deadline.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interval_arithmetic_at_common_refresh_rates() {
        // Expected values derived from 1_000_000_000 / fps (floor):
        // 60 -> 16_666_666 (60 * 16_666_666 = 999_999_960)
        // 144 -> 6_944_444 (144 * 6_944_444 = 999_999_936)
        // 240 -> 4_166_666 (240 * 4_166_666 = 999_999_840)
        assert_eq!(FramePacer::new(60).interval_ns(), 16_666_666);
        assert_eq!(FramePacer::new(144).interval_ns(), 6_944_444);
        assert_eq!(FramePacer::new(240).interval_ns(), 4_166_666);
        assert_eq!(FramePacer::new(1).interval_ns(), 1_000_000_000);
        assert_eq!(FramePacer::new(1_000_000_000).interval_ns(), 1);
    }

    #[test]
    fn first_call_anchors_the_grid_one_interval_ahead() {
        let mut pacer = FramePacer::new(60);
        assert_eq!(pacer.next_deadline_ns(0), 16_666_666);
        // The anchor persists: a later call before the deadline returns it.
        assert_eq!(pacer.next_deadline_ns(1_000), 16_666_666);
        assert_eq!(pacer.next_deadline_ns(16_666_665), 16_666_666);
    }

    #[test]
    fn exact_deadline_boundary_returns_the_following_deadline() {
        let mut pacer = FramePacer::new(60);
        let first = pacer.next_deadline_ns(0);
        assert_eq!(first, 16_666_666);
        // Exactly ON the deadline: it is due now, so the next presentation
        // is one full interval later.
        assert_eq!(pacer.next_deadline_ns(first), first + 16_666_666);
        // One nanosecond before: the upcoming deadline is returned.
        let mut pacer = FramePacer::new(60);
        let first = pacer.next_deadline_ns(0);
        assert_eq!(pacer.next_deadline_ns(first - 1), first);
    }

    #[test]
    fn grid_arithmetic_at_144_and_240_fps() {
        let mut pacer = FramePacer::new(144);
        let i = pacer.interval_ns();
        assert_eq!(pacer.next_deadline_ns(0), i);
        assert_eq!(pacer.next_deadline_ns(i), 2 * i);
        assert_eq!(pacer.next_deadline_ns(2 * i - 1), 2 * i);
        assert_eq!(pacer.next_deadline_ns(2 * i), 3 * i);

        let mut pacer = FramePacer::new(240);
        let i = pacer.interval_ns();
        assert_eq!(pacer.next_deadline_ns(5_000_000_000), {
            // anchor = 5e9; elapsed 0 -> k = 1.
            5_000_000_000 + i
        });
        assert_eq!(
            pacer.next_deadline_ns(5_000_000_000 + i),
            5_000_000_000 + 2 * i
        );
    }

    #[test]
    fn long_stalls_skip_missed_deadlines() {
        // 100 MHz target -> 10 ns interval for easy mental arithmetic.
        let mut pacer = FramePacer::new(100_000_000);
        assert_eq!(pacer.interval_ns(), 10);
        assert_eq!(pacer.next_deadline_ns(0), 10);
        // now = 95: smallest grid point > 95 is 100 (k = 95/10 + 1 = 10).
        assert_eq!(pacer.next_deadline_ns(95), 100);
        // now exactly on a grid point: the following one.
        assert_eq!(pacer.next_deadline_ns(100), 110);
        // A huge jump lands on the next grid point after now, never in
        // the past.
        assert_eq!(pacer.next_deadline_ns(1_000_000), 1_000_010);
    }

    #[test]
    fn non_monotonic_now_still_returns_a_future_deadline() {
        let mut pacer = FramePacer::new(100_000_000);
        assert_eq!(pacer.next_deadline_ns(100), 110);
        // Clock anomaly: now moves before the anchor. The result stays on
        // the grid after the anchor and after `now`.
        assert_eq!(pacer.next_deadline_ns(50), 110);
    }

    #[test]
    fn deadlines_saturate_at_the_i64_limit() {
        let mut pacer = FramePacer::new(60);
        let anchor = i64::MAX - 100;
        assert_eq!(pacer.next_deadline_ns(anchor), i64::MAX);
        // Now beyond any representable deadline: saturates, documented
        // degradation near the time limit.
        assert_eq!(pacer.next_deadline_ns(i64::MAX), i64::MAX);

        let mut pacer = FramePacer::new(60);
        let anchor = i64::MIN + 100;
        assert_eq!(pacer.next_deadline_ns(anchor), anchor + 16_666_666);
    }

    #[test]
    fn identical_call_sequences_yield_identical_deadlines() {
        let run = || {
            let mut pacer = FramePacer::new(144);
            [0, 1_000, 6_944_444, 6_944_445, 100_000_000]
                .map(|now| pacer.next_deadline_ns(now))
                .to_vec()
        };
        assert_eq!(run(), run());
    }

    #[test]
    #[should_panic(expected = "target_fps must be positive")]
    fn zero_fps_is_rejected() {
        let _ = FramePacer::new(0);
    }

    #[test]
    #[should_panic(expected = "zero-nanosecond interval")]
    fn above_one_ghz_is_rejected() {
        let _ = FramePacer::new(1_000_000_001);
    }
}
