//! Immutable compilation of a parsed beatmap into a playable beatmap.
//!
//! Evidence: `docs/research/client/gameplay-engine.md` §6.1 (immutable
//! compilation: source beatmap + ruleset + profile → immutable playable
//! beatmap → playable-beatmap hash). No background loading, skin switch, or
//! preference change may mutate the compiled beatmap during an attempt; a
//! mid-session change requires a new session generation.
//!
//! This milestone compiles **circles only**. Sliders, spinners and mania
//! holds are parsed by `nagoya-client-beatmap` but are NOT compiled here
//! (documented gap, gameplay-engine.md §5.2/§5.3); [`compile_osu`] rejects
//! beatmaps containing them rather than silently dropping them.

use nagoya_client_beatmap::{Beatmap, HitObject};
use nagoya_client_resources::hash::HashEncoder;
use nagoya_domain::Ruleset;

use crate::windows::{JudgementProfile, JudgementWindows};

/// Fixed-point scale: one logical unit = 1/256 pixel (matches
/// `nagoya_client_input::POSITION_SCALE`).
const POSITION_SCALE: i64 = 256;

/// A compiled hit circle in fixed-point logical coordinates.
///
/// [PROPOSED] binding contract shape. `x`/`y`/`radius_px_x256` are in 1/256-px
/// units so hit geometry is exact integer arithmetic (no floats in anything
/// compared for determinism, client contracts §2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HitCircle {
    /// Stable id: the circle's ordinal among circles in file order
    /// ([PROPOSED]; stable across recompiles of the same source). Canonical
    /// order is `(time_ns, id)`.
    pub id: u32,
    /// X position in 1/256-px units.
    pub x: i32,
    /// Y position in 1/256-px units.
    pub y: i32,
    /// Start time on the beatmap timeline, exact nanoseconds.
    pub time_ns: i64,
    /// Hit radius in 1/256-px units.
    pub radius_px_x256: i32,
}

/// An immutable compiled beatmap ready for play.
///
/// [PROPOSED] binding contract shape; produced only by [`compile_osu`].
/// `circles` is sorted by `(time_ns, id)`, which is the canonical judgement
/// order (gameplay-engine.md §5.1/§6.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayableBeatmap {
    /// Compiled circles, sorted by `(time_ns, id)`.
    pub circles: Vec<HitCircle>,
    /// Judgement windows for this beatmap's OD and profile.
    pub windows: JudgementWindows,
    /// The judgement profile used to compile.
    pub profile: JudgementProfile,
    /// SHA-256 over the canonical encoding documented in [`compile_osu`].
    pub hash: [u8; 32],
    /// The ruleset (always [`Ruleset::Osu`] this milestone).
    pub ruleset: Ruleset,
}

/// Beatmap compilation failures.
///
/// Variant set is [PROPOSED] (the binding contract names the type but not
/// the variants). Compilation fails loudly rather than silently producing a
/// truncated playable beatmap (AGENTS.md §9: no placeholder presented as a
/// finished feature).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CompileError {
    /// The beatmap's `Mode` is not 0 (osu!). Only mode 0 compiles this
    /// milestone ([PROPOSED] client contracts, "Mode handling").
    #[error("unsupported ruleset mode {0}; only mode 0 (osu!) compiles this milestone")]
    UnsupportedMode(u8),
    /// The beatmap contains sliders/spinners/holds, which are not compiled
    /// this milestone (documented gap).
    #[error("beatmap contains {count} non-circle hit object(s); sliders/spinners/holds are not compiled this milestone")]
    NonCircleObjects {
        /// Number of non-circle hit objects found.
        count: usize,
    },
    /// The beatmap contains no circle hit objects. [PROPOSED] A playable
    /// beatmap with zero judgement targets is rejected at compile time so
    /// session completion semantics stay total.
    #[error("beatmap contains no circle hit objects")]
    NoCircles,
    /// The caller-supplied circle radius is not finite and positive, or does
    /// not fit the fixed-point representation.
    #[error("circle radius must be finite, positive, and representable in 1/256-px units")]
    InvalidRadius,
    /// A hit object coordinate is outside the i32 fixed-point range.
    #[error("hit object coordinate outside the 1/256-px fixed-point range")]
    CoordinateOutOfRange,
}

/// Compiles the circles of an osu! (mode 0) beatmap into an immutable
/// [`PlayableBeatmap`].
///
/// [PROPOSED] binding contract signature. Behavior:
///
/// - Rejects non-osu! modes ([`CompileError::UnsupportedMode`]), beatmaps
///   containing non-circle objects ([`CompileError::NonCircleObjects`], the
///   documented slider/spinner/hold gap), and beatmaps with no circles
///   ([`CompileError::NoCircles`]).
/// - `circle_radius_px` is supplied by the caller (the contract explicitly
///   does NOT require a CS-based radius formula, so tests stay independent);
///   it is converted to 1/256-px units with round-half-away-from-zero at this
///   boundary and must be finite and positive.
/// - Circle positions (integer osu! pixels) are converted to 1/256-px units
///   exactly (`× 256`).
/// - Ids are assigned in file order among circles; the circle list is then
///   sorted by `(time_ns, id)` — the canonical judgement order.
/// - `windows` come from [`JudgementProfile::windows`] applied to the
///   beatmap's OD.
/// - `hash` is SHA-256 over this exact [`HashEncoder`] encoding (all
///   integers, little-endian): ruleset stable mode byte (`u8`), profile tag
///   (`u8`), `great_ns`/`ok_ns`/`meh_ns` (`i64` each), circle count (`u32`),
///   then per circle in sorted order: `id` (`u32`), `x` (`i32`), `y` (`i32`),
///   `time_ns` (`i64`), `radius_px_x256` (`i32`). No floats are encoded, so
///   the hash is host-independent.
pub fn compile_osu(
    beatmap: &Beatmap,
    profile: JudgementProfile,
    circle_radius_px: f64,
) -> Result<PlayableBeatmap, CompileError> {
    if beatmap.general.mode != Ruleset::Osu.stable_mode_byte() {
        return Err(CompileError::UnsupportedMode(beatmap.general.mode));
    }
    if !circle_radius_px.is_finite() || circle_radius_px <= 0.0 {
        return Err(CompileError::InvalidRadius);
    }
    // Boundary conversion f64 → fixed point, round half away from zero
    // (`f64::round` rounds half away from zero).
    let radius_units = (circle_radius_px * POSITION_SCALE as f64).round() as i64;
    if radius_units <= 0 || radius_units > i64::from(i32::MAX) {
        return Err(CompileError::InvalidRadius);
    }
    let radius_px_x256 = radius_units as i32;

    let mut non_circle_count: usize = 0;
    let mut circles: Vec<HitCircle> = Vec::new();
    for object in &beatmap.hit_objects {
        match object {
            HitObject::Circle { x, y, time_ns, .. } => {
                let x_units = i64::from(*x) * POSITION_SCALE;
                let y_units = i64::from(*y) * POSITION_SCALE;
                if x_units < i64::from(i32::MIN)
                    || x_units > i64::from(i32::MAX)
                    || y_units < i64::from(i32::MIN)
                    || y_units > i64::from(i32::MAX)
                {
                    return Err(CompileError::CoordinateOutOfRange);
                }
                let id = circles.len() as u32;
                circles.push(HitCircle {
                    id,
                    x: x_units as i32,
                    y: y_units as i32,
                    time_ns: *time_ns,
                    radius_px_x256,
                });
            }
            _ => non_circle_count += 1,
        }
    }
    if non_circle_count > 0 {
        return Err(CompileError::NonCircleObjects {
            count: non_circle_count,
        });
    }
    if circles.is_empty() {
        return Err(CompileError::NoCircles);
    }
    circles.sort_by_key(|c| (c.time_ns, c.id));

    let windows = profile.windows(beatmap.difficulty.od);
    let hash = playable_hash(&circles, profile, windows);
    Ok(PlayableBeatmap {
        circles,
        windows,
        profile,
        hash,
        ruleset: Ruleset::Osu,
    })
}

/// SHA-256 over the canonical playable-beatmap encoding (see
/// [`compile_osu`] docs for the exact field order).
fn playable_hash(
    circles: &[HitCircle],
    profile: JudgementProfile,
    windows: JudgementWindows,
) -> [u8; 32] {
    let mut h = HashEncoder::new();
    h.write_u8(Ruleset::Osu.stable_mode_byte());
    h.write_u8(profile.tag());
    h.write_i64(windows.great_ns);
    h.write_i64(windows.ok_ns);
    h.write_i64(windows.meh_ns);
    h.write_u32(circles.len() as u32);
    for c in circles {
        h.write_u32(c.id);
        h.write_i32(c.x);
        h.write_i32(c.y);
        h.write_i64(c.time_ns);
        h.write_i32(c.radius_px_x256);
    }
    h.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nagoya_client_beatmap::{DifficultySection, GeneralSection, MetadataSection};

    fn beatmap(mode: u8, od: f64, objects: Vec<HitObject>) -> Beatmap {
        Beatmap {
            format_version: 14,
            general: GeneralSection {
                audio_filename: String::new(),
                lead_in_ms: 0,
                countdown: 0,
                sample_set: "Normal".to_string(),
                stack_leniency: 0.0,
                mode,
                letterbox: false,
                widescreen: false,
            },
            metadata: MetadataSection {
                title: String::new(),
                artist: String::new(),
                creator: String::new(),
                version: String::new(),
                source: String::new(),
                tags: String::new(),
                beatmap_id: -1,
                beatmapset_id: -1,
            },
            difficulty: DifficultySection {
                hp: 5.0,
                cs: 4.0,
                od,
                ar: 5.0,
                slider_multiplier: 1.4,
                slider_tick_rate: 1.0,
            },
            timing_points: Vec::new(),
            hit_objects: objects,
            colours: Vec::new(),
        }
    }

    fn circle(x: i32, y: i32, time_ns: i64) -> HitObject {
        HitObject::Circle {
            x,
            y,
            time_ns,
            new_combo: false,
            combo_skip: 0,
        }
    }

    #[test]
    fn compiles_circles_sorted_by_time_then_id() {
        // File order is deliberately not time order.
        let bm = beatmap(
            0,
            5.0,
            vec![
                circle(1, 2, 3_000),
                circle(3, 4, 1_000),
                circle(5, 6, 1_000),
            ],
        );
        let p = compile_osu(&bm, JudgementProfile::Native, 64.0).expect("compile");
        let keys: Vec<(i64, u32)> = p.circles.iter().map(|c| (c.time_ns, c.id)).collect();
        // ids follow file order (0,1,2); sorted by (time_ns, id).
        assert_eq!(keys, [(1_000, 1), (1_000, 2), (3_000, 0)]);
        // Positions converted exactly to 1/256 px.
        assert_eq!(p.circles[0].x, 3 * 256);
        assert_eq!(p.circles[0].y, 4 * 256);
        assert_eq!(p.circles[0].radius_px_x256, 64 * 256);
        assert_eq!(p.ruleset, Ruleset::Osu);
        assert_eq!(
            p.windows,
            JudgementWindows {
                great_ns: 50_000_000,
                ok_ns: 100_000_000,
                meh_ns: 150_000_000,
            }
        );
    }

    #[test]
    fn compile_is_deterministic_and_sensitive_to_inputs() {
        let bm = beatmap(0, 5.0, vec![circle(10, 20, 1_000)]);
        let a = compile_osu(&bm, JudgementProfile::Native, 64.0).expect("compile");
        let b = compile_osu(&bm, JudgementProfile::Native, 64.0).expect("compile");
        assert_eq!(a.hash, b.hash);
        // Different radius → different hash.
        let c = compile_osu(&bm, JudgementProfile::Native, 32.0).expect("compile");
        assert_ne!(a.hash, c.hash);
        // Different profile → different hash.
        let d = compile_osu(&bm, JudgementProfile::LazerReference, 64.0).expect("compile");
        assert_ne!(a.hash, d.hash);
        // Different OD → different windows → different hash.
        let bm_od8 = beatmap(0, 8.0, vec![circle(10, 20, 1_000)]);
        let e = compile_osu(&bm_od8, JudgementProfile::Native, 64.0).expect("compile");
        assert_ne!(a.hash, e.hash);
    }

    #[test]
    fn rejects_unsupported_mode() {
        let bm = beatmap(1, 5.0, vec![circle(10, 20, 1_000)]);
        assert_eq!(
            compile_osu(&bm, JudgementProfile::Native, 64.0),
            Err(CompileError::UnsupportedMode(1))
        );
    }

    #[test]
    fn rejects_non_circle_objects() {
        let slider = HitObject::Slider {
            x: 1,
            y: 2,
            time_ns: 1_000,
            new_combo: false,
            combo_skip: 0,
            curve: "B|1:2".to_string(),
            repeats: 1,
            pixel_length: 100.0,
            edge_sounds: Vec::new(),
            edge_sets: Vec::new(),
        };
        let bm = beatmap(0, 5.0, vec![circle(1, 2, 1_000), slider]);
        assert_eq!(
            compile_osu(&bm, JudgementProfile::Native, 64.0),
            Err(CompileError::NonCircleObjects { count: 1 })
        );
    }

    #[test]
    fn rejects_empty_and_invalid_radius() {
        let empty = beatmap(0, 5.0, Vec::new());
        assert_eq!(
            compile_osu(&empty, JudgementProfile::Native, 64.0),
            Err(CompileError::NoCircles)
        );
        let bm = beatmap(0, 5.0, vec![circle(1, 2, 1_000)]);
        assert_eq!(
            compile_osu(&bm, JudgementProfile::Native, 0.0),
            Err(CompileError::InvalidRadius)
        );
        assert_eq!(
            compile_osu(&bm, JudgementProfile::Native, -1.0),
            Err(CompileError::InvalidRadius)
        );
        assert_eq!(
            compile_osu(&bm, JudgementProfile::Native, f64::NAN),
            Err(CompileError::InvalidRadius)
        );
    }

    #[test]
    fn rejects_out_of_range_coordinates() {
        let bm = beatmap(0, 5.0, vec![circle(i32::MAX, 0, 1_000)]);
        assert_eq!(
            compile_osu(&bm, JudgementProfile::Native, 64.0),
            Err(CompileError::CoordinateOutOfRange)
        );
    }
}
