//! Motion configuration, profiles and accessibility substitutions
//! (motion-system.md §2.2, §6, §7, §8).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::curve::CurveId;

/// Frontend presentation profile (shares all core infrastructure).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FrontendProfile {
    /// Compact old-skool presentation: stepped, fast, minimal chrome.
    OldSkool,
    /// Modern presentation: eased transitions, bounded spring feedback.
    #[default]
    Modern,
}

/// Reduced-motion accessibility level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReducedMotion {
    /// Full configured motion.
    #[default]
    Full,
    /// Durations ×0.4, settle replaced by monotonic snap-out, step count halved.
    Reduced,
    /// Instant state changes, zero interpolation, crossfades become cuts.
    None,
}

/// Focus-regain policy (motion clock always pauses on focus loss).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ResumeOnFocus {
    /// Continue from frozen phase.
    #[default]
    Resume,
    /// Jump every in-flight animation to completion.
    CompleteInstantly,
}

/// Per-category toggles (disabled categories change state instantly).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct CategoryToggles {
    /// Screen transitions.
    pub screen_transitions: bool,
    /// Overlays/pause menus.
    pub overlays: bool,
    /// Judgement popups.
    pub judgement_popups: bool,
    /// Combo milestone bursts.
    pub combo_bursts: bool,
    /// Cursor press/release feedback.
    pub cursor_feedback: bool,
    /// Skin-switch crossfade.
    pub skin_crossfade: bool,
    /// Background parallax/slideshow motion.
    pub background_motion: bool,
}

impl Default for CategoryToggles {
    fn default() -> Self {
        Self {
            screen_transitions: true,
            overlays: true,
            judgement_popups: true,
            combo_bursts: true,
            cursor_feedback: true,
            skin_crossfade: true,
            background_motion: true,
        }
    }
}

/// Motion categories with independent assignments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MotionCategory {
    /// Screen enter.
    ScreenEnter,
    /// Screen exit.
    ScreenExit,
    /// Overlay open.
    OverlayOpen,
    /// Overlay close.
    OverlayClose,
    /// Judgement popup.
    JudgementPopup,
    /// Combo milestone burst.
    ComboBurst,
    /// Cursor press.
    CursorPress,
    /// Cursor release.
    CursorRelease,
    /// Skin-switch crossfade.
    SkinCrossfade,
    /// Value change (slider/checkbox).
    ValueChange,
}

impl MotionCategory {
    /// All categories in canonical order.
    pub const ALL: [MotionCategory; 10] = [
        MotionCategory::ScreenEnter,
        MotionCategory::ScreenExit,
        MotionCategory::OverlayOpen,
        MotionCategory::OverlayClose,
        MotionCategory::JudgementPopup,
        MotionCategory::ComboBurst,
        MotionCategory::CursorPress,
        MotionCategory::CursorRelease,
        MotionCategory::SkinCrossfade,
        MotionCategory::ValueChange,
    ];

    /// Stable string key used in persistence and diagnostics.
    pub fn key(self) -> &'static str {
        match self {
            MotionCategory::ScreenEnter => "screen-enter",
            MotionCategory::ScreenExit => "screen-exit",
            MotionCategory::OverlayOpen => "overlay-open",
            MotionCategory::OverlayClose => "overlay-close",
            MotionCategory::JudgementPopup => "judgement-popup",
            MotionCategory::ComboBurst => "combo-burst",
            MotionCategory::CursorPress => "cursor-press",
            MotionCategory::CursorRelease => "cursor-release",
            MotionCategory::SkinCrossfade => "skin-crossfade",
            MotionCategory::ValueChange => "value-change",
        }
    }
}

/// A curve + duration assignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurveAssignment {
    /// Curve identifier.
    pub curve: CurveId,
    /// Base duration in milliseconds.
    pub duration_ms: u32,
    /// Step count for `StepRetro` (2..=12).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step_count: Option<u8>,
}

impl CurveAssignment {
    /// Creates an assignment.
    pub fn new(curve: CurveId, duration_ms: u32) -> Self {
        Self {
            curve,
            duration_ms,
            step_count: None,
        }
    }

    /// Creates a step-retro assignment.
    pub fn step(duration_ms: u32, steps: u8) -> Self {
        Self {
            curve: CurveId::StepRetro,
            duration_ms,
            step_count: Some(steps.clamp(2, 12)),
        }
    }
}

/// Complete resolved motion configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MotionConfig {
    /// Active frontend profile.
    pub profile: FrontendProfile,
    /// Speed multiplier `0.5..=2.0` (chrome motion only).
    pub speed_multiplier: f32,
    /// Reduced-motion accessibility level.
    pub reduced_motion: ReducedMotion,
    /// Flash-suppression accessibility setting.
    pub flash_suppression: bool,
    /// Focus-regain behavior.
    pub resume_on_focus: ResumeOnFocus,
    /// Per-category toggles.
    pub categories: CategoryToggles,
    /// Combo milestone thresholds.
    pub combo_milestones: Vec<u32>,
    /// Optional user curve overrides per category (deltas from defaults).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub curve_overrides: BTreeMap<MotionCategory, CurveAssignment>,
}

impl Default for MotionConfig {
    fn default() -> Self {
        Self {
            profile: FrontendProfile::Modern,
            speed_multiplier: 1.0,
            reduced_motion: ReducedMotion::Full,
            flash_suppression: true,
            resume_on_focus: ResumeOnFocus::Resume,
            categories: CategoryToggles::default(),
            combo_milestones: vec![100, 250, 500, 1000],
            curve_overrides: BTreeMap::new(),
        }
    }
}

impl MotionConfig {
    /// Returns the profile defaults for a category (motion-system.md §2.2).
    pub fn profile_default(profile: FrontendProfile, category: MotionCategory) -> CurveAssignment {
        use CurveId::*;
        use MotionCategory as C;
        match profile {
            FrontendProfile::Modern => match category {
                C::ScreenEnter => CurveAssignment::new(SnapOut, 120),
                C::ScreenExit => CurveAssignment::new(SnapOut, 90),
                C::OverlayOpen => CurveAssignment::new(GlideOut, 140),
                C::OverlayClose => CurveAssignment::new(GlideOut, 100),
                C::JudgementPopup => CurveAssignment::new(Settle, 450),
                C::ComboBurst => CurveAssignment::new(Settle, 450),
                C::CursorPress => CurveAssignment::new(SnapOut, 60),
                C::CursorRelease => CurveAssignment::new(GlideOut, 90),
                C::SkinCrossfade => CurveAssignment::new(Crossfade, 250),
                C::ValueChange => CurveAssignment::new(GlideOut, 80),
            },
            FrontendProfile::OldSkool => match category {
                C::ScreenEnter => CurveAssignment::step(100, 4),
                C::ScreenExit => CurveAssignment::step(80, 4),
                C::OverlayOpen => CurveAssignment::new(SnapOut, 90),
                C::OverlayClose => CurveAssignment::new(SnapOut, 70),
                C::JudgementPopup => CurveAssignment::new(SnapOut, 200),
                C::ComboBurst => CurveAssignment::step(300, 6),
                C::CursorPress => CurveAssignment::new(SnapOut, 0),
                C::CursorRelease => CurveAssignment::new(SnapOut, 60),
                C::SkinCrossfade => CurveAssignment::new(Crossfade, 120),
                C::ValueChange => CurveAssignment::step(60, 3),
            },
        }
    }

    fn category_enabled(&self, category: MotionCategory) -> bool {
        match category {
            MotionCategory::ScreenEnter | MotionCategory::ScreenExit => {
                self.categories.screen_transitions
            }
            MotionCategory::OverlayOpen | MotionCategory::OverlayClose => self.categories.overlays,
            MotionCategory::JudgementPopup => self.categories.judgement_popups,
            MotionCategory::ComboBurst => self.categories.combo_bursts,
            MotionCategory::CursorPress | MotionCategory::CursorRelease => {
                self.categories.cursor_feedback
            }
            MotionCategory::SkinCrossfade => self.categories.skin_crossfade,
            MotionCategory::ValueChange => true,
        }
    }

    /// Effective assignment after overrides, speed multiplier, reduced motion
    /// and category toggles.
    pub fn effective(&self, category: MotionCategory) -> CurveAssignment {
        let mut a = self
            .curve_overrides
            .get(&category)
            .copied()
            .unwrap_or_else(|| Self::profile_default(self.profile, category));
        if !self.category_enabled(category) || self.reduced_motion == ReducedMotion::None {
            return CurveAssignment {
                curve: a.curve,
                duration_ms: 0,
                step_count: a.step_count,
            };
        }
        let mut duration = a.duration_ms as f64;
        if self.reduced_motion == ReducedMotion::Reduced {
            duration *= 0.4;
            if a.curve == CurveId::Settle {
                a.curve = CurveId::SnapOut;
            }
            if a.curve == CurveId::StepRetro {
                a.step_count = Some((a.step_count.unwrap_or(6) / 2).max(2));
            }
        }
        let speed = if self.speed_multiplier.is_finite() {
            self.speed_multiplier.clamp(0.5, 2.0)
        } else {
            1.0
        };
        a.duration_ms = (duration / f64::from(speed)).round().max(0.0) as u32;
        a
    }

    /// Evaluates the effective curve for a category at normalized time
    /// `t` derived from wall elapsed / duration.
    pub fn evaluate(&self, category: MotionCategory, elapsed_ms: f64) -> f64 {
        let a = self.effective(category);
        if a.duration_ms == 0 {
            return if elapsed_ms > 0.0 { 1.0 } else { 0.0 };
        }
        let t = (elapsed_ms / f64::from(a.duration_ms)).clamp(0.0, 1.0);
        match a.curve {
            CurveId::StepRetro => CurveId::step_retro(t, a.step_count.unwrap_or(6)),
            other => other.evaluate(t, f64::from(a.duration_ms)),
        }
    }

    /// Caps any full-screen luminance flash delta when flash suppression is
    /// enabled (returns a bounded alpha/luminance delta in 0..=0.1).
    pub fn capped_flash_delta(&self, requested: f64) -> f64 {
        let requested = if requested.is_finite() {
            requested.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if self.flash_suppression {
            requested.min(0.1)
        } else {
            requested
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::CurveId;

    #[test]
    fn profiles_match_documented_duration_table() {
        let modern = MotionConfig::default();
        assert_eq!(modern.profile, FrontendProfile::Modern);
        assert_eq!(
            modern.effective(MotionCategory::ScreenEnter),
            CurveAssignment::new(CurveId::SnapOut, 120)
        );
        let mut old = MotionConfig {
            profile: FrontendProfile::OldSkool,
            ..MotionConfig::default()
        };
        assert_eq!(
            old.effective(MotionCategory::OverlayOpen),
            CurveAssignment::new(CurveId::SnapOut, 90)
        );
        // Duration bounds: chrome transitions ≤150 modern / ≤100 old-skool.
        assert!(modern.effective(MotionCategory::ScreenEnter).duration_ms <= 150);
        assert!(old.effective(MotionCategory::ScreenEnter).duration_ms <= 100);
        old.speed_multiplier = 2.0;
        assert_eq!(old.effective(MotionCategory::ScreenEnter).duration_ms, 50);
    }

    #[test]
    fn reduced_motion_substitutions() {
        let mut cfg = MotionConfig {
            reduced_motion: ReducedMotion::Reduced,
            ..MotionConfig::default()
        };
        let popup = cfg.effective(MotionCategory::JudgementPopup);
        assert_eq!(popup.curve, CurveId::SnapOut);
        assert_eq!(popup.duration_ms, 180); // 450 * 0.4
        let step = cfg.effective(MotionCategory::ScreenEnter);
        assert_eq!(step.duration_ms, 48); // 120 * 0.4
        cfg.profile = FrontendProfile::OldSkool;
        let burst = cfg.effective(MotionCategory::ComboBurst);
        assert_eq!(burst.curve, CurveId::StepRetro);
        assert_eq!(burst.step_count, Some(3)); // 6/2
        cfg.reduced_motion = ReducedMotion::None;
        assert_eq!(cfg.effective(MotionCategory::ComboBurst).duration_ms, 0);
        cfg.categories.combo_bursts = false;
        cfg.reduced_motion = ReducedMotion::Full;
        assert_eq!(cfg.effective(MotionCategory::ComboBurst).duration_ms, 0);
    }

    #[test]
    fn flash_suppression_caps_luminance_delta() {
        let cfg = MotionConfig::default();
        assert!(cfg.flash_suppression);
        assert_eq!(cfg.capped_flash_delta(1.0), 0.1);
        assert_eq!(cfg.capped_flash_delta(0.05), 0.05);
        let mut off = cfg.clone();
        off.flash_suppression = false;
        assert_eq!(off.capped_flash_delta(1.0), 1.0);
    }
}
