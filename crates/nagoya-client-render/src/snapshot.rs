//! Snapshot-to-draw-command mapping (presentation only).
//!
//! [`snapshot_to_commands`] / [`SnapshotMapper::map`] translate a gameplay
//! [`RenderSnapshot`] plus a skin [`Resolver`] and [`SkinConfig`] into
//! [`DrawCommand`]s. The mapping is a pure function of its inputs: identical
//! (snapshot, resolver chain, config) produce identical command sequences,
//! which the tests verify by running the mapping twice. Nothing here feeds
//! state back into gameplay (gameplay-engine.md §14).
//!
//! ## Mapping specification ([PROPOSED], binding for this milestone)
//!
//! Every frame produced here starts with exactly one
//! [`DrawCommand::Clear`] using [`CLEAR_COLOR`], then emits commands for
//! each circle in the snapshot's canonical order. For circle `i` (0-based
//! index `i` in `snapshot.circles`):
//!
//! 1. **Approach circle** — only when the circle is
//!    [`CircleVisualState::Pending`] and `approach_progress_pm < 1000`
//!    (at exactly 1000 the approach circle has merged into the hit circle
//!    and is not drawn). The `approachcircle` texture is resolved through
//!    the resolver; on success one sprite is emitted with:
//!    - position = the circle position converted from 1/256-px units to
//!      pixels (`LogicalPosition::to_px`),
//!    - `scale = base_scale(radius, denom) * approach_factor(progress)`,
//!    - `tint = [combo.r, combo.g, combo.b, APPROACH_TINT_ALPHA]` where
//!      `combo = resolver.combo_color(config, i)`.
//! 2. **Hit circle body** — the `hitcircle` texture is resolved; on success
//!    one sprite is emitted at the circle position with
//!    `scale = base_scale(radius, denom)` and a state-dependent tint:
//!    - `Pending` → the combo color at full alpha (`[r, g, b, 255]`),
//!    - `Hit` → [`HIT_TINT`] (white half-alpha fade),
//!    - `Missed` → [`MISS_TINT`] (dark red fade).
//!
//! The three visual states therefore map to distinct, documented command
//! sequences: pending circles emit an approach sprite plus a combo-tinted
//! body, hit circles emit one white-faded body, missed circles emit one
//! dark-red-faded body.
//!
//! ### Formulas (exact, [PROPOSED])
//!
//! - `base_scale(radius_px_x256, denom) = (radius_px_x256 / 256) /
//!   (REFERENCE_RADIUS_PX * max(denom, 1))` — the radius in pixels divided
//!   by the reference radius and by the texture's scale denominator, so an
//!   `@2x` texture is drawn at half scale (skinning.md §4).
//! - `approach_factor(pm) = APPROACH_MAX_SCALE - (APPROACH_MAX_SCALE -
//!   APPROACH_MIN_SCALE) * clamp(pm, 0, 1000) / 1000` — linear from
//!   [`APPROACH_MAX_SCALE`] (progress 0) down to [`APPROACH_MIN_SCALE`]
//!   (progress 1000).
//! - `rotation_rad` is always `0.0` (no rotating elements this milestone).
//!
//! ### Resolution failure policy (never panics, never fabricates)
//!
//! - `LookupStatus::Found` → emit the sprite.
//! - `LookupStatus::PresentTransparent` → deliberate suppression
//!   (skinning.md §7.2): emit nothing, increment
//!   [`SnapshotMapper::suppressed_texture_count`].
//! - `LookupStatus::Missing` / `LookupStatus::Invalid` → emit nothing,
//!   increment [`SnapshotMapper::skipped_texture_count`]. The free function
//!   [`snapshot_to_commands`] uses a fresh mapper per call and therefore
//!   discards the counters; use [`SnapshotMapper`] to observe them.
//!
//! ### `TextureHandle::package_hash` derivation ([PROPOSED] placeholder)
//!
//! `SkinProvider` exposes no content hash, so the handle's `package_hash`
//! is SHA-256 over the resolved provider label (`HashEncoder::write_str`).
//! This is deterministic and collision-free across providers; a wiring
//! layer that knows the real `SkinPackage` may substitute its content hash.
//!
//! ### Combo color index ([PROPOSED] placeholder)
//!
//! The combo color index is the circle's ordinal in the snapshot's
//! canonical order. A compiled per-object combo index is a
//! `nagoya-client-gameplay` milestone gap; the ordinal is deterministic and
//! stable for a given snapshot.

use nagoya_client_gameplay::{CircleVisualState, RenderSnapshot};
use nagoya_client_input::{LogicalPosition, POSITION_SCALE};
use nagoya_client_resources::hash::HashEncoder;
use nagoya_client_skin::config::SkinConfig;
use nagoya_client_skin::registry::{AssetId, Category};
use nagoya_client_skin::resolver::{LookupStatus, Resolver, TextureLookup};
use nagoya_domain::Ruleset;

use crate::command::{DrawCommand, TextureHandle};

/// The logical registry name of the hit-circle body texture.
pub const HIT_CIRCLE_NAME: &str = "hitcircle";
/// The logical registry name of the approach-circle texture.
pub const APPROACH_CIRCLE_NAME: &str = "approachcircle";

/// The constant frame clear color (dark blue-gray, fully opaque).
/// [PROPOSED] original nagoya! choice; independent of any existing client.
pub const CLEAR_COLOR: [u8; 4] = [10, 10, 16, 255];

/// The circle radius in pixels at which a hit-circle sprite is drawn at
/// scale 1.0 (before the scale-denominator adjustment). [PROPOSED]
/// reference size for the milestone; a CS-based radius formula is a later
/// milestone (the gameplay contract deliberately leaves the radius to the
/// caller).
pub const REFERENCE_RADIUS_PX: f64 = 64.0;

/// Tint of a hit circle body after a successful judgement: white at
/// half alpha (a fading hit circle). [PROPOSED].
pub const HIT_TINT: [u8; 4] = [255, 255, 255, 128];
/// Tint of a hit circle body after a miss: dark red at low alpha (a fading
/// missed circle). [PROPOSED].
pub const MISS_TINT: [u8; 4] = [128, 64, 64, 64];
/// Alpha of the approach-circle tint (the combo color at this alpha).
/// [PROPOSED].
pub const APPROACH_TINT_ALPHA: u8 = 128;
/// Approach-circle scale factor at approach progress 1000 per-mille (the
/// approach circle has shrunk onto the hit circle). [PROPOSED].
pub const APPROACH_MIN_SCALE: f64 = 1.0;
/// Approach-circle scale factor at approach progress 0 per-mille.
/// [PROPOSED].
pub const APPROACH_MAX_SCALE: f64 = 4.0;

/// Maps a gameplay [`RenderSnapshot`] + skin [`Resolver`] + [`SkinConfig`]
/// to [`DrawCommand`]s. Presentation only; never feeds state back into
/// gameplay.
///
/// [PROPOSED] binding contract signature. See the module docs for the exact
/// mapping specification. Resolution failures skip the affected sprite
/// rather than panicking; use [`SnapshotMapper`] to count them.
pub fn snapshot_to_commands(
    snapshot: &RenderSnapshot,
    resolver: &Resolver<'_>,
    config: &SkinConfig,
) -> Vec<DrawCommand> {
    SnapshotMapper::new().map(snapshot, resolver, config)
}

/// Stateful variant of [`snapshot_to_commands`] that counts texture
/// resolution outcomes across calls.
///
/// [PROPOSED] additive API: the binding contract's free function has no
/// place to report diagnostics, so the counters live here. All counters
/// are monotonic `u64`s and never overflow silently (they saturate at
/// `u64::MAX`).
#[derive(Debug, Default)]
pub struct SnapshotMapper {
    skipped: u64,
    suppressed: u64,
}

impl SnapshotMapper {
    /// Creates a mapper with zeroed counters.
    pub fn new() -> Self {
        Self::default()
    }

    /// Maps one snapshot to draw commands (see the module docs for the
    /// specification), updating the diagnostic counters.
    pub fn map(
        &mut self,
        snapshot: &RenderSnapshot,
        resolver: &Resolver<'_>,
        config: &SkinConfig,
    ) -> Vec<DrawCommand> {
        let mut commands = Vec::new();
        commands.push(DrawCommand::Clear {
            r: CLEAR_COLOR[0],
            g: CLEAR_COLOR[1],
            b: CLEAR_COLOR[2],
            a: CLEAR_COLOR[3],
        });
        for (index, circle) in snapshot.circles.iter().enumerate() {
            let combo = resolver.combo_color(config, index);
            let (x_px, y_px) = LogicalPosition::from_units(circle.x, circle.y).to_px();

            if circle.state == CircleVisualState::Pending && circle.approach_progress_pm < 1000 {
                let lookup = resolver.resolve_texture(&asset_id(APPROACH_CIRCLE_NAME));
                match lookup.status {
                    LookupStatus::Found => {
                        let scale = base_scale(circle.radius_px_x256, lookup.scale_denominator)
                            * approach_factor(circle.approach_progress_pm);
                        commands.push(DrawCommand::Sprite {
                            texture: texture_handle(&lookup),
                            x_px,
                            y_px,
                            scale,
                            rotation_rad: 0.0,
                            tint: [combo.r, combo.g, combo.b, APPROACH_TINT_ALPHA],
                        });
                    }
                    LookupStatus::PresentTransparent => {
                        self.suppressed = self.suppressed.saturating_add(1);
                    }
                    LookupStatus::Missing | LookupStatus::Invalid => {
                        self.skipped = self.skipped.saturating_add(1);
                    }
                }
            }

            let lookup = resolver.resolve_texture(&asset_id(HIT_CIRCLE_NAME));
            match lookup.status {
                LookupStatus::Found => {
                    let tint = match circle.state {
                        CircleVisualState::Pending => [combo.r, combo.g, combo.b, 255],
                        CircleVisualState::Hit => HIT_TINT,
                        CircleVisualState::Missed => MISS_TINT,
                    };
                    commands.push(DrawCommand::Sprite {
                        texture: texture_handle(&lookup),
                        x_px,
                        y_px,
                        scale: base_scale(circle.radius_px_x256, lookup.scale_denominator),
                        rotation_rad: 0.0,
                        tint,
                    });
                }
                LookupStatus::PresentTransparent => {
                    self.suppressed = self.suppressed.saturating_add(1);
                }
                LookupStatus::Missing | LookupStatus::Invalid => {
                    self.skipped = self.skipped.saturating_add(1);
                }
            }
        }
        commands
    }

    /// Number of texture resolutions that failed (missing or invalid) and
    /// were skipped, across all [`map`](SnapshotMapper::map) calls.
    pub fn skipped_texture_count(&self) -> u64 {
        self.skipped
    }

    /// Number of texture resolutions that were deliberately transparent
    /// (suppressed per skinning.md §7.2), across all
    /// [`map`](SnapshotMapper::map) calls.
    pub fn suppressed_texture_count(&self) -> u64 {
        self.suppressed
    }
}

/// Builds the gameplay-category asset id for an osu! element name.
///
/// [PROPOSED] this milestone compiles osu! (mode 0) only, so gameplay
/// elements are always looked up under [`Ruleset::Osu`].
fn asset_id(name: &str) -> AssetId {
    AssetId::new(Ruleset::Osu, Category::Gameplay, name)
}

/// `base_scale` from the module docs. `denom` is clamped to at least 1 so a
/// malformed lookup can never produce a division by zero.
fn base_scale(radius_px_x256: i32, scale_denominator: u32) -> f64 {
    let radius_px = f64::from(radius_px_x256) / f64::from(POSITION_SCALE);
    radius_px / (REFERENCE_RADIUS_PX * f64::from(scale_denominator.max(1)))
}

/// `approach_factor` from the module docs; `pm` is clamped to 0..=1000 so
/// an out-of-range snapshot value cannot extrapolate the scale.
fn approach_factor(progress_pm: i32) -> f64 {
    let pm = f64::from(progress_pm.clamp(0, 1000));
    APPROACH_MAX_SCALE - (APPROACH_MAX_SCALE - APPROACH_MIN_SCALE) * pm / 1000.0
}

/// Builds the [`TextureHandle`] for a successful lookup, deriving
/// `package_hash` from the provider label (see the module docs).
fn texture_handle(lookup: &TextureLookup) -> TextureHandle {
    let mut h = HashEncoder::new();
    h.write_str(lookup.provider.as_deref().unwrap_or(""));
    TextureHandle {
        package_hash: h.finish(),
        candidate: lookup.candidate.clone().unwrap_or_default(),
        scale_denominator: lookup.scale_denominator,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nagoya_client_gameplay::{CircleSnapshot, SessionState};
    use nagoya_client_skin::config::Rgba;
    use nagoya_client_skin::fixtures;
    use nagoya_client_skin::resolver::{MapProvider, ResolutionPolicy};

    const RADIUS_UNITS: i32 = 64 * 256; // 64 px in 1/256-px units

    fn circle(id: u32, x_units: i32, state: CircleVisualState, pm: i32) -> CircleSnapshot {
        CircleSnapshot {
            id,
            x: x_units,
            y: 0,
            radius_px_x256: RADIUS_UNITS,
            state,
            approach_progress_pm: pm,
        }
    }

    fn snapshot(circles: Vec<CircleSnapshot>) -> RenderSnapshot {
        RenderSnapshot {
            circles,
            time_ns: 0,
            combo: 0,
            score: 0,
            state: SessionState::Playing,
        }
    }

    fn config_with_combo_colors(colors: &[(u8, u8, u8)]) -> SkinConfig {
        let mut config = SkinConfig::default();
        for (i, &(r, g, b)) in colors.iter().enumerate() {
            config.combo_colors[i] = Some(Rgba { r, g, b, a: 255 });
        }
        config
    }

    fn full_provider() -> MapProvider {
        MapProvider::new("user")
            .with("hitcircle.png", fixtures::marker_sd_png())
            .with("approachcircle.png", fixtures::marker_sd_png())
    }

    /// Expected package hash per the documented derivation: SHA-256 over
    /// the provider label via HashEncoder::write_str.
    fn expected_package_hash(provider: &str) -> [u8; 32] {
        let mut h = HashEncoder::new();
        h.write_str(provider);
        h.finish()
    }

    #[test]
    fn clear_is_always_the_first_command() {
        let provider = full_provider();
        let resolver = Resolver::new(vec![&provider], ResolutionPolicy::HighResolution);
        let commands =
            snapshot_to_commands(&snapshot(Vec::new()), &resolver, &SkinConfig::default());
        assert_eq!(
            commands,
            vec![DrawCommand::Clear {
                r: CLEAR_COLOR[0],
                g: CLEAR_COLOR[1],
                b: CLEAR_COLOR[2],
                a: CLEAR_COLOR[3],
            }]
        );
    }

    #[test]
    fn pending_hit_missed_map_to_distinct_documented_commands() {
        let provider = full_provider();
        let resolver = Resolver::new(vec![&provider], ResolutionPolicy::HighResolution);
        let config = config_with_combo_colors(&[(1, 2, 3)]);
        let snap = snapshot(vec![
            circle(0, 256, CircleVisualState::Pending, 500),
            circle(1, 512, CircleVisualState::Hit, 1000),
            circle(2, 768, CircleVisualState::Missed, 1000),
        ]);
        let commands = snapshot_to_commands(&snap, &resolver, &config);

        // 1 clear + (approach + body) + body + body = 5 commands.
        assert_eq!(commands.len(), 5);
        assert!(matches!(commands[0], DrawCommand::Clear { .. }));

        // Pending circle (index 0): approach sprite then combo-tinted body.
        // combo_color(config, 0) = (1,2,3); radius 64px, SD -> base scale 1.0;
        // pm 500 -> factor 4 - 3*0.5 = 2.5; x = 256 units = 1.0 px.
        let expected_handle = TextureHandle {
            package_hash: expected_package_hash("user"),
            candidate: "approachcircle.png".to_string(),
            scale_denominator: 1,
        };
        assert_eq!(
            commands[1],
            DrawCommand::Sprite {
                texture: expected_handle,
                x_px: 1.0,
                y_px: 0.0,
                scale: 2.5,
                rotation_rad: 0.0,
                tint: [1, 2, 3, APPROACH_TINT_ALPHA],
            }
        );
        assert_eq!(
            commands[2],
            DrawCommand::Sprite {
                texture: TextureHandle {
                    candidate: "hitcircle.png".to_string(),
                    ..expected_package_hash_handle("user")
                },
                x_px: 1.0,
                y_px: 0.0,
                scale: 1.0,
                rotation_rad: 0.0,
                tint: [1, 2, 3, 255],
            }
        );

        // Hit circle (index 1): one body sprite with the documented HIT_TINT.
        assert_eq!(
            commands[3],
            DrawCommand::Sprite {
                texture: TextureHandle {
                    candidate: "hitcircle.png".to_string(),
                    ..expected_package_hash_handle("user")
                },
                x_px: 2.0,
                y_px: 0.0,
                scale: 1.0,
                rotation_rad: 0.0,
                tint: HIT_TINT,
            }
        );

        // Missed circle (index 2): one body sprite with the documented MISS_TINT.
        assert_eq!(
            commands[4],
            DrawCommand::Sprite {
                texture: TextureHandle {
                    candidate: "hitcircle.png".to_string(),
                    ..expected_package_hash_handle("user")
                },
                x_px: 3.0,
                y_px: 0.0,
                scale: 1.0,
                rotation_rad: 0.0,
                tint: MISS_TINT,
            }
        );

        // The three states produced pairwise-distinct command sequences.
        assert_ne!(commands[1..3], commands[3..4]);
        assert_ne!(commands[3..4], commands[4..5]);
    }

    fn expected_package_hash_handle(provider: &str) -> TextureHandle {
        TextureHandle {
            package_hash: expected_package_hash(provider),
            candidate: String::new(),
            scale_denominator: 1,
        }
    }

    #[test]
    fn hd_texture_is_drawn_at_half_scale() {
        let provider = MapProvider::new("user").with("hitcircle@2x.png", fixtures::marker_hd_png());
        let resolver = Resolver::new(vec![&provider], ResolutionPolicy::HighResolution);
        let snap = snapshot(vec![circle(0, 0, CircleVisualState::Hit, 1000)]);
        let commands = snapshot_to_commands(&snap, &resolver, &SkinConfig::default());
        assert_eq!(commands.len(), 2);
        match &commands[1] {
            DrawCommand::Sprite {
                texture,
                scale,
                tint,
                ..
            } => {
                assert_eq!(texture.candidate, "hitcircle@2x.png");
                assert_eq!(texture.scale_denominator, 2);
                // base = 64 / (64 * 2) = 0.5 (documented formula).
                assert_eq!(*scale, 0.5);
                assert_eq!(*tint, HIT_TINT);
            }
            other => panic!("expected a sprite, got {other:?}"),
        }
    }

    #[test]
    fn approach_circle_boundaries() {
        let provider = full_provider();
        let resolver = Resolver::new(vec![&provider], ResolutionPolicy::HighResolution);
        let config = SkinConfig::default();

        // pm = 0 -> factor APPROACH_MAX_SCALE (4.0).
        let snap = snapshot(vec![circle(0, 0, CircleVisualState::Pending, 0)]);
        let commands = snapshot_to_commands(&snap, &resolver, &config);
        assert_eq!(commands.len(), 3);
        match &commands[1] {
            DrawCommand::Sprite { scale, .. } => assert_eq!(*scale, 4.0),
            other => panic!("expected a sprite, got {other:?}"),
        }

        // pm = 1000 (boundary) -> no approach sprite at all.
        let snap = snapshot(vec![circle(0, 0, CircleVisualState::Pending, 1000)]);
        let commands = snapshot_to_commands(&snap, &resolver, &config);
        assert_eq!(commands.len(), 2);

        // Out-of-range progress is clamped, never extrapolated.
        let snap = snapshot(vec![circle(0, 0, CircleVisualState::Pending, -5)]);
        let commands = snapshot_to_commands(&snap, &resolver, &config);
        match &commands[1] {
            DrawCommand::Sprite { scale, .. } => assert_eq!(*scale, 4.0),
            other => panic!("expected a sprite, got {other:?}"),
        }
        let snap = snapshot(vec![circle(0, 0, CircleVisualState::Pending, 5000)]);
        let commands = snapshot_to_commands(&snap, &resolver, &config);
        assert_eq!(commands.len(), 2, "pm >= 1000 draws no approach circle");
    }

    #[test]
    fn missing_textures_are_skipped_and_counted_not_panicking() {
        let provider = MapProvider::new("empty");
        let resolver = Resolver::new(vec![&provider], ResolutionPolicy::HighResolution);
        let snap = snapshot(vec![circle(0, 0, CircleVisualState::Pending, 500)]);

        let mut mapper = SnapshotMapper::new();
        let commands = mapper.map(&snap, &resolver, &SkinConfig::default());
        // Only the clear survives; approach + body both failed to resolve.
        assert_eq!(commands.len(), 1);
        assert!(matches!(commands[0], DrawCommand::Clear { .. }));
        assert_eq!(mapper.skipped_texture_count(), 2);
        assert_eq!(mapper.suppressed_texture_count(), 0);

        // The contract free function behaves identically (counters
        // discarded) and also never panics.
        let commands = snapshot_to_commands(&snap, &resolver, &SkinConfig::default());
        assert_eq!(commands.len(), 1);
    }

    #[test]
    fn transparent_textures_are_suppressed_not_counted_as_failures() {
        let provider = MapProvider::new("user")
            .with("hitcircle.png", fixtures::transparent_png())
            .with("approachcircle.png", fixtures::transparent_png());
        let resolver = Resolver::new(vec![&provider], ResolutionPolicy::HighResolution);
        let snap = snapshot(vec![circle(0, 0, CircleVisualState::Pending, 500)]);

        let mut mapper = SnapshotMapper::new();
        let commands = mapper.map(&snap, &resolver, &SkinConfig::default());
        assert_eq!(commands.len(), 1);
        assert_eq!(mapper.skipped_texture_count(), 0);
        assert_eq!(mapper.suppressed_texture_count(), 2);
    }

    #[test]
    fn invalid_textures_are_treated_as_missing() {
        let provider = MapProvider::new("user").with("hitcircle.png", b"garbage".to_vec());
        let resolver = Resolver::new(vec![&provider], ResolutionPolicy::HighResolution);
        let snap = snapshot(vec![circle(0, 0, CircleVisualState::Hit, 1000)]);

        let mut mapper = SnapshotMapper::new();
        let commands = mapper.map(&snap, &resolver, &SkinConfig::default());
        assert_eq!(commands.len(), 1);
        assert_eq!(mapper.skipped_texture_count(), 1);
        assert_eq!(mapper.suppressed_texture_count(), 0);
    }

    #[test]
    fn partial_resolution_skips_only_the_failed_element() {
        // Approach circle missing, hit circle present: the pending circle
        // still draws its body.
        let provider = MapProvider::new("user").with("hitcircle.png", fixtures::marker_sd_png());
        let resolver = Resolver::new(vec![&provider], ResolutionPolicy::HighResolution);
        let snap = snapshot(vec![circle(0, 0, CircleVisualState::Pending, 500)]);

        let mut mapper = SnapshotMapper::new();
        let commands = mapper.map(&snap, &resolver, &SkinConfig::default());
        assert_eq!(commands.len(), 2);
        assert_eq!(mapper.skipped_texture_count(), 1);
        match &commands[1] {
            DrawCommand::Sprite { texture, .. } => {
                assert_eq!(texture.candidate, "hitcircle.png")
            }
            other => panic!("expected a sprite, got {other:?}"),
        }
    }

    #[test]
    fn mapping_is_deterministic_across_runs() {
        let provider = full_provider();
        let resolver = Resolver::new(vec![&provider], ResolutionPolicy::HighResolution);
        let config = config_with_combo_colors(&[(9, 8, 7), (6, 5, 4)]);
        let snap = snapshot(vec![
            circle(0, 256, CircleVisualState::Pending, 250),
            circle(1, 512, CircleVisualState::Hit, 1000),
            circle(2, 768, CircleVisualState::Missed, 1000),
        ]);
        let a = snapshot_to_commands(&snap, &resolver, &config);
        let b = snapshot_to_commands(&snap, &resolver, &config);
        assert_eq!(a, b);

        // A second mapper over the same inputs agrees, and its counters
        // start from zero.
        let mut mapper = SnapshotMapper::new();
        let c = mapper.map(&snap, &resolver, &config);
        assert_eq!(a, c);
        assert_eq!(mapper.skipped_texture_count(), 0);
        assert_eq!(mapper.suppressed_texture_count(), 0);
    }

    #[test]
    fn combo_color_follows_the_circle_ordinal_modulo_available_colors() {
        let provider = full_provider();
        let resolver = Resolver::new(vec![&provider], ResolutionPolicy::HighResolution);
        let config = config_with_combo_colors(&[(10, 0, 0), (20, 0, 0)]);
        let snap = snapshot(vec![
            circle(0, 0, CircleVisualState::Pending, 1000),
            circle(1, 0, CircleVisualState::Pending, 1000),
            circle(2, 0, CircleVisualState::Pending, 1000),
        ]);
        let commands = snapshot_to_commands(&snap, &resolver, &config);
        // Three bodies (pm = 1000 -> no approach circles); available colors
        // are [(10,0,0), (20,0,0)], so indices 0,1,2 map to colors 0,1,0.
        let tints: Vec<[u8; 4]> = commands
            .iter()
            .filter_map(|c| match c {
                DrawCommand::Sprite { tint, .. } => Some(*tint),
                _ => None,
            })
            .collect();
        assert_eq!(
            tints,
            vec![[10, 0, 0, 255], [20, 0, 0, 255], [10, 0, 0, 255]]
        );
    }

    #[test]
    fn position_conversion_uses_fixed_point_units() {
        let provider = full_provider();
        let resolver = Resolver::new(vec![&provider], ResolutionPolicy::HighResolution);
        let mut c = circle(0, 512, CircleVisualState::Hit, 1000);
        c.y = -256;
        let snap = snapshot(vec![c]);
        let commands = snapshot_to_commands(&snap, &resolver, &SkinConfig::default());
        match &commands[1] {
            DrawCommand::Sprite { x_px, y_px, .. } => {
                assert_eq!(*x_px, 2.0);
                assert_eq!(*y_px, -1.0);
            }
            other => panic!("expected a sprite, got {other:?}"),
        }
    }
}
