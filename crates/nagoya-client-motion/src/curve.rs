//! Original Nagoya motion curves (motion-system.md §2, §11.1).
//!
//! All curves are pure functions of normalized progress `t ∈ [0,1]`
//! (derived from wall-clock elapsed / duration) and, for `settle`, the
//! duration in milliseconds to convert to the damped-spring time base.
//! No frame count ever enters an evaluation.

/// Curve identifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CurveId {
    /// Cubic ease-out: `1 − (1−t)³`.
    SnapOut,
    /// Quintic ease-out: `1 − (1−t)⁵`.
    GlideOut,
    /// Damped spring step response (bounded overshoot ≤10%, settled by
    /// 450 ms): `1 − e^(−λt)(cos ωt + (λ/ω) sin ωt)`, `λ=12`, `ω=16`.
    Settle,
    /// Quantized step motion with `N` steps (`floor(t·N)/N`).
    StepRetro,
    /// Smoothstep `t²(3−2t)`.
    Crossfade,
    /// Linear ramp `t`.
    Linear,
}

/// One evaluated curve sample.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CurveSample {
    /// Progress (may slightly overshoot 1 for `settle`, bounded ≤10%).
    pub progress: f64,
    /// First derivative with respect to normalized time `t`.
    pub velocity: f64,
}

const SETTLE_LAMBDA: f64 = 12.0;
const SETTLE_OMEGA: f64 = 16.0;

impl CurveId {
    /// Evaluates the curve at normalized progress `t` (`0..=1`).
    /// `duration_ms` is used only by `Settle` for its seconds time base.
    pub fn sample(self, t: f64, duration_ms: f64) -> CurveSample {
        let t = if t.is_finite() {
            t.clamp(0.0, 1.0)
        } else {
            1.0
        };
        match self {
            CurveId::SnapOut => {
                let u = 1.0 - t;
                CurveSample {
                    progress: 1.0 - u * u * u,
                    velocity: 3.0 * u * u,
                }
            }
            CurveId::GlideOut => {
                let u = 1.0 - t;
                CurveSample {
                    progress: 1.0 - u.powi(5),
                    velocity: 5.0 * u.powi(4),
                }
            }
            CurveId::Settle => {
                let duration_s = (duration_ms.max(1.0)) / 1000.0;
                let seconds = t * duration_s;
                let e = (-SETTLE_LAMBDA * seconds).exp();
                let (sin_w, cos_w) = (SETTLE_OMEGA * seconds).sin_cos();
                let raw = 1.0 - e * (cos_w + (SETTLE_LAMBDA / SETTLE_OMEGA) * sin_w);
                let finished = t >= 1.0 || (1.0 - raw).abs() < 0.01;
                let progress = if finished { 1.0 } else { raw };
                // derivative w.r.t. normalized t (seconds scale)
                let deriv_seconds =
                    e * ((SETTLE_LAMBDA * SETTLE_LAMBDA / SETTLE_OMEGA + SETTLE_OMEGA) * sin_w);
                CurveSample {
                    progress,
                    velocity: if finished {
                        0.0
                    } else {
                        deriv_seconds * duration_s
                    },
                }
            }
            CurveId::StepRetro => CurveSample {
                progress: CurveId::step_retro(t, 6),
                velocity: 0.0,
            },
            CurveId::Crossfade => CurveSample {
                progress: t * t * (3.0 - 2.0 * t),
                velocity: 6.0 * t * (1.0 - t),
            },
            CurveId::Linear => CurveSample {
                progress: t,
                velocity: 1.0,
            },
        }
    }

    /// Convenience without velocity.
    pub fn evaluate(self, t: f64, duration_ms: f64) -> f64 {
        self.sample(t, duration_ms).progress
    }

    /// Step-retro with explicit step count (`2..=12`).
    pub fn step_retro(t: f64, steps: u8) -> f64 {
        let t = if t.is_finite() {
            t.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let n = f64::from(steps.clamp(2, 12));
        if t >= 1.0 {
            1.0
        } else {
            ((t * n).floor() / n).clamp(0.0, 1.0)
        }
    }
}
