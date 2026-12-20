//! Judgement-window profiles and window computation.
//!
//! Evidence: `docs/research/client/gameplay-engine.md` §3.3 and
//! `docs/research/client/gameplay-verification.md` §4.1 (V-TIME-01).
//!
//! - [OBSERVED-PUB] The public osu! judgement page gives nominal osu!
//!   half-windows `80 − 6×OD`, `140 − 8×OD`, `200 − 10×OD` ms for
//!   GREAT/OK/MEH, described with absolute hit error.
//! - [OBSERVED-REF] Pinned ppy/osu `OsuHitWindows.SetDifficulty` uses the
//!   ranges `(80,50,20)`, `(140,100,60)`, `(200,150,100)` (values at OD
//!   0/5/10, collinear), computes `Floor(x) − 0.5` ms, and base
//!   `HitWindows.ResultFor` accepts `abs(offset) <= window`.
//! - [UNRESOLVED] The stable rounding/quantization rule is explicitly not
//!   implemented here (public wiki descriptions conflict by 0.5 ms vs 1.5 ms
//!   per side; see gameplay-verification.md §4.1). No `stable-compat` profile
//!   exists in this crate.

/// A judgement-window profile.
///
/// The profile is part of the replay/score identity: native and reference
/// scores must never be silently mixed on one leaderboard ([PROPOSED]
/// gameplay-engine.md §3.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum JudgementProfile {
    /// Original Nagoya profile: unquantized nominal windows
    /// `80 − 6×OD` / `140 − 8×OD` / `200 − 10×OD` ms computed in `f64` and
    /// rounded half-away-from-zero to nanoseconds; acceptance is
    /// `abs(error) <= window` (boundary inclusive).
    ///
    /// [PROPOSED] gameplay-engine.md §3.3 "native" row; native behavior is
    /// [PROPOSED] until verified, never labeled stable-compatible.
    Native,
    /// Reproduces the pinned ppy/osu `OsuHitWindows` computation
    /// (`Floor(x) − 0.5` ms per window, acceptance `abs(error) <= window`)
    /// for cross-client comparison only.
    ///
    /// [OBSERVED-REF] pinned ppy/osu `OsuHitWindows.SetDifficulty` /
    /// `HitWindows.ResultFor` (gameplay-engine.md §3.3). This is a reference
    /// profile, not a stable-compatibility claim.
    LazerReference,
}

impl JudgementProfile {
    /// Stable tag used in canonical hash encodings.
    pub(crate) fn tag(self) -> u8 {
        match self {
            Self::Native => 0,
            Self::LazerReference => 1,
        }
    }

    /// Computes the GREAT/OK/MEH half-windows for `od`.
    ///
    /// `od` is clamped to `0.0..=10.0` before the formula ([PROPOSED]
    /// contract: "OD is clamped 0..=10"); `NaN` maps to `0.0` and infinities
    /// clamp to the nearest bound ([PROPOSED] edge-case policy, documented
    /// because the contract does not specify non-finite input).
    ///
    /// - [`JudgementProfile::Native`]: each window is `base − k×OD` ms
    ///   computed in `f64`, multiplied by 1_000_000 and rounded
    ///   half-away-from-zero to nanoseconds (`f64::round` rounds half away
    ///   from zero, so the conversion is a single correctly-rounded step).
    /// - [`JudgementProfile::LazerReference`]: each window is
    ///   `Floor(base − k×OD) − 0.5` ms, i.e. `floor(x) * 1_000_000 − 500_000`
    ///   ns ([OBSERVED-REF] pinned ppy/osu `OsuHitWindows.SetDifficulty`).
    ///
    /// Acceptance for both profiles is `abs(error_ns) <= window_ns`
    /// (boundary inclusive), applied by [`crate::Session`].
    pub fn windows(&self, od: f64) -> JudgementWindows {
        let od = if od.is_nan() {
            0.0
        } else {
            od.clamp(0.0, 10.0)
        };
        let great_ms = 80.0 - 6.0 * od;
        let ok_ms = 140.0 - 8.0 * od;
        let meh_ms = 200.0 - 10.0 * od;
        match self {
            Self::Native => JudgementWindows {
                great_ns: (great_ms * 1_000_000.0).round() as i64,
                ok_ns: (ok_ms * 1_000_000.0).round() as i64,
                meh_ns: (meh_ms * 1_000_000.0).round() as i64,
            },
            Self::LazerReference => JudgementWindows {
                great_ns: lazer_reference_ns(great_ms),
                ok_ns: lazer_reference_ns(ok_ms),
                meh_ns: lazer_reference_ns(meh_ms),
            },
        }
    }
}

/// `Floor(x) − 0.5` ms expressed in nanoseconds.
///
/// [OBSERVED-REF] pinned ppy/osu `OsuHitWindows.SetDifficulty`. `ms` is
/// positive here (OD is clamped to `0..=10`, so every window is at least
/// 20 ms), so `floor` is exact and the result is exact integer arithmetic.
fn lazer_reference_ns(ms: f64) -> i64 {
    (ms.floor() as i64) * 1_000_000 - 500_000
}

/// GREAT/OK/MEH half-windows in nanoseconds on the beatmap timeline.
///
/// All values are integers so they can be hashed and compared
/// deterministically ([PROPOSED] client contracts §2: no floats inside
/// anything hashed or compared for determinism).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct JudgementWindows {
    /// Half-window for [`crate::HitResult::Great`].
    pub great_ns: i64,
    /// Half-window for [`crate::HitResult::Ok`].
    pub ok_ns: i64,
    /// Half-window for [`crate::HitResult::Meh`]; also the auto-miss
    /// deadline (`time_ns + meh_ns`, strict: a circle misses when the
    /// simulation time exceeds this value).
    pub meh_ns: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    // All expected values below are hand-derived from the spec formulas
    // (gameplay-engine.md §3.3 table), not captured from the implementation.

    #[test]
    fn native_windows_match_public_nominal_table() {
        let p = JudgementProfile::Native;
        // OD 0: 80 / 140 / 200 ms.
        assert_eq!(
            p.windows(0.0),
            JudgementWindows {
                great_ns: 80_000_000,
                ok_ns: 140_000_000,
                meh_ns: 200_000_000,
            }
        );
        // OD 5: 50 / 100 / 150 ms.
        assert_eq!(
            p.windows(5.0),
            JudgementWindows {
                great_ns: 50_000_000,
                ok_ns: 100_000_000,
                meh_ns: 150_000_000,
            }
        );
        // OD 8: 32 / 76 / 120 ms.
        assert_eq!(
            p.windows(8.0),
            JudgementWindows {
                great_ns: 32_000_000,
                ok_ns: 76_000_000,
                meh_ns: 120_000_000,
            }
        );
        // OD 10: 20 / 60 / 100 ms.
        assert_eq!(
            p.windows(10.0),
            JudgementWindows {
                great_ns: 20_000_000,
                ok_ns: 60_000_000,
                meh_ns: 100_000_000,
            }
        );
    }

    #[test]
    fn native_windows_fractional_od_exact_in_binary() {
        let p = JudgementProfile::Native;
        // OD 5.5: 80−33=47, 140−44=96, 200−55=145 ms (exact in f64).
        assert_eq!(
            p.windows(5.5),
            JudgementWindows {
                great_ns: 47_000_000,
                ok_ns: 96_000_000,
                meh_ns: 145_000_000,
            }
        );
        // OD 5.25: 80−31.5=48.5, 140−42=98, 200−52.5=147.5 ms (exact in f64).
        assert_eq!(
            p.windows(5.25),
            JudgementWindows {
                great_ns: 48_500_000,
                ok_ns: 98_000_000,
                meh_ns: 147_500_000,
            }
        );
    }

    #[test]
    fn lazer_reference_windows_match_pinned_floor_minus_half_ms() {
        let p = JudgementProfile::LazerReference;
        // OD 0: floor(80)−0.5 = 79.5 / 139.5 / 199.5 ms.
        assert_eq!(
            p.windows(0.0),
            JudgementWindows {
                great_ns: 79_500_000,
                ok_ns: 139_500_000,
                meh_ns: 199_500_000,
            }
        );
        // OD 5: 49.5 / 99.5 / 149.5 ms.
        assert_eq!(
            p.windows(5.0),
            JudgementWindows {
                great_ns: 49_500_000,
                ok_ns: 99_500_000,
                meh_ns: 149_500_000,
            }
        );
        // OD 8: floor(32)−0.5 = 31.5 / 75.5 / 119.5 ms.
        assert_eq!(
            p.windows(8.0),
            JudgementWindows {
                great_ns: 31_500_000,
                ok_ns: 75_500_000,
                meh_ns: 119_500_000,
            }
        );
        // OD 10: 19.5 / 59.5 / 99.5 ms.
        assert_eq!(
            p.windows(10.0),
            JudgementWindows {
                great_ns: 19_500_000,
                ok_ns: 59_500_000,
                meh_ns: 99_500_000,
            }
        );
        // OD 5.5 (exact in f64): floor(47)−0.5 = 46.5 / 95.5 / 144.5 ms.
        assert_eq!(
            p.windows(5.5),
            JudgementWindows {
                great_ns: 46_500_000,
                ok_ns: 95_500_000,
                meh_ns: 144_500_000,
            }
        );
    }

    #[test]
    fn od_is_clamped_to_0_through_10() {
        let native = JudgementProfile::Native;
        assert_eq!(native.windows(-3.0), native.windows(0.0));
        assert_eq!(native.windows(15.0), native.windows(10.0));
        assert_eq!(native.windows(f64::INFINITY), native.windows(10.0));
        assert_eq!(native.windows(f64::NEG_INFINITY), native.windows(0.0));
        // [PROPOSED] NaN policy: treated as OD 0.
        assert_eq!(native.windows(f64::NAN), native.windows(0.0));
        let lazer = JudgementProfile::LazerReference;
        assert_eq!(lazer.windows(-3.0), lazer.windows(0.0));
        assert_eq!(lazer.windows(15.0), lazer.windows(10.0));
    }

    #[test]
    fn windows_are_ordered_great_ok_meh() {
        for profile in [JudgementProfile::Native, JudgementProfile::LazerReference] {
            for od in [0.0, 2.5, 5.0, 7.5, 10.0] {
                let w = profile.windows(od);
                assert!(w.great_ns < w.ok_ns);
                assert!(w.ok_ns < w.meh_ns);
                assert!(w.great_ns > 0);
            }
        }
    }
}
