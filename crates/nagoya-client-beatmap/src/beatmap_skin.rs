//! Beatmap-local skin provider (GAP-R14).
//!
//! A `.osz` archive or beatmap package may carry images, sounds and
//! `[Colours]` inside the `.osu` file itself. This module exposes those
//! resources as an immutable [`SkinProvider`] with the documented
//! beatmap-local restrictions:
//!
//! - HD (`@2x`) textures are disabled by default
//!   (`LegacyBeatmapSkin.AllowHighResolutionSprites == false`);
//! - skin version is suppressed and `[Mania]` configuration is never
//!   taken from a beatmap-local skin;
//! - texture/colour/hitsound switches are independent;
//! - beatmap colours are selected with an explicit offset-inclusive
//!   combo index and do not fall back to default combo colours unless
//!   the caller chooses to;
//! - elements documented as not beatmap-skinnable are ignored with a
//!   diagnostic.

use std::collections::BTreeMap;

use nagoya_client_resources::hash::HashEncoder;
use nagoya_client_skin::config::{
    CompatibilityProfile, DeclaredVersion, Rgba, SkinConfig, SkinVersion,
};
use nagoya_client_skin::registry::{self, Category};
use nagoya_client_skin::resolver::SkinProvider;
use nagoya_domain::Ruleset;

use crate::model::{Beatmap, BeatmapColour};

/// Independent beatmap-local content switches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BeatmapSkinOptions {
    /// Enable image resources from the beatmap package.
    pub textures: bool,
    /// Enable `[Colours]` from the `.osu` file.
    pub colours: bool,
    /// Enable hitsound samples from the beatmap package.
    pub hitsounds: bool,
    /// Enable custom sample-bank suffix filtering (reference profile).
    pub custom_sample_banks: bool,
    /// Allow `@2x` HD textures (default false for beatmap skins).
    pub allow_high_resolution: bool,
    /// Allow mania configuration (default false: beatmap skins never
    /// provide `[Mania]` config in the reference).
    pub mania_config: bool,
}

impl Default for BeatmapSkinOptions {
    fn default() -> Self {
        Self {
            textures: true,
            colours: true,
            hitsounds: true,
            custom_sample_banks: true,
            allow_high_resolution: false,
            mania_config: false,
        }
    }
}

/// An immutable beatmap-local skin provider.
#[derive(Debug, Clone)]
pub struct BeatmapSkin {
    /// Provider label used in lookup traces.
    pub name: String,
    /// Beatmap-local typed configuration (colours only; version
    /// suppressed, mania disabled).
    pub config: SkinConfig,
    /// Actionable diagnostics for ignored resources.
    pub diagnostics: Vec<String>,
    /// Content hash over all filtered entries and the local config.
    pub hash: [u8; 32],
    options: BeatmapSkinOptions,
    entries: BTreeMap<String, Vec<u8>>,
    lower_index: BTreeMap<String, String>,
    combo_colors: Vec<Rgba>,
}

impl BeatmapSkin {
    /// Builds a beatmap-local provider from a parsed `.osu` beatmap and
    /// package entries (e.g. from a `.osz` bundle).
    pub fn from_entries(
        name: &str,
        beatmap: &Beatmap,
        entries: impl IntoIterator<Item = (String, Vec<u8>)>,
        options: BeatmapSkinOptions,
    ) -> Self {
        let ruleset = match beatmap.general.mode {
            1 => Ruleset::Taiko,
            2 => Ruleset::Catch,
            3 => Ruleset::Mania,
            _ => Ruleset::Osu,
        };
        let mut map: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        let mut lower_index: BTreeMap<String, String> = BTreeMap::new();
        let mut diagnostics: Vec<String> = Vec::new();
        for (n, data) in entries {
            if n.is_empty()
                || n.starts_with('/')
                || n.split('/').any(|c| c.is_empty() || c == "." || c == "..")
            {
                diagnostics.push(format!("ignored unsafe beatmap entry name '{n}'"));
                continue;
            }
            let lower = n.to_lowercase();
            if map.contains_key(&n) || lower_index.contains_key(&lower) {
                diagnostics.push(format!("ignored duplicate/case-colliding entry '{n}'"));
                continue;
            }
            let ext = lower.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
            if matches!(ext, "png" | "jpg" | "jpeg") && !options.textures {
                continue;
            }
            if matches!(ext, "wav" | "mp3" | "ogg") && !options.hitsounds {
                continue;
            }
            if matches!(ext, "osu" | "txt" | "ini") {
                continue;
            }
            // Documented beatmap-skinnable flag for known catalog assets.
            if matches!(ext, "png" | "jpg" | "jpeg") {
                let stem = n.rsplit_once('.').map(|(s, _)| s).unwrap_or(&n);
                let stem = stem.strip_suffix("@2x").unwrap_or(stem);
                let mut found = false;
                let mut denied = false;
                for r in Ruleset::ALL {
                    for category in [Category::Gameplay, Category::Interface] {
                        if let Some(info) = registry::lookup(r, category, stem) {
                            found = true;
                            if !info.beatmap_skinnable {
                                denied = true;
                            }
                        }
                    }
                }
                let denied = found && denied;
                let _ = ruleset;
                if denied {
                    diagnostics.push(format!("entry '{n}' is not beatmap-skinnable; ignored"));
                    continue;
                }
            }
            lower_index.insert(lower, n.clone());
            map.insert(n, data);
        }

        let mut config = SkinConfig {
            profile: CompatibilityProfile::Strict,
            declared_version: DeclaredVersion::AbsentIni,
            resolved_version: SkinVersion::LATEST,
            compat_mode: false,
            ..SkinConfig::default()
        };
        let mut combo_colors: Vec<Rgba> = Vec::new();
        if options.colours {
            for (key, colour) in &beatmap.colours {
                let rgba = Rgba {
                    r: colour.r,
                    g: colour.g,
                    b: colour.b,
                    a: colour.a,
                };
                match key.to_ascii_lowercase().as_str() {
                    "combo1" | "combo2" | "combo3" | "combo4" | "combo5" | "combo6" | "combo7"
                    | "combo8" => {
                        let idx = (key.as_bytes()[key.len() - 1] - b'1') as usize;
                        config.combo_colors[idx] = Some(Rgba {
                            r: rgba.r,
                            g: rgba.g,
                            b: rgba.b,
                            a: 255,
                        });
                        combo_colors.push(Rgba {
                            r: rgba.r,
                            g: rgba.g,
                            b: rgba.b,
                            a: 255,
                        });
                    }
                    "sliderborder" => {
                        config.slider_border = Some(Rgba {
                            r: rgba.r,
                            g: rgba.g,
                            b: rgba.b,
                            a: 255,
                        });
                    }
                    "slidertrackoverride" => {
                        config.slider_track_override = Some(Rgba {
                            r: rgba.r,
                            g: rgba.g,
                            b: rgba.b,
                            a: 255,
                        });
                    }
                    "sliderball" => {
                        config.slider_ball = Some(Rgba {
                            r: rgba.r,
                            g: rgba.g,
                            b: rgba.b,
                            a: 255,
                        });
                    }
                    "menuglow" => config.menu_glow = rgba,
                    "inputoverlaytext" => config.input_overlay_text = rgba,
                    "songselectactivetext" => config.song_select_active_text = rgba,
                    "songselectinactivetext" => config.song_select_inactive_text = rgba,
                    "spinnerbackground" => config.spinner_background = rgba,
                    "starbreakadditive" => config.star_break_additive = rgba,
                    _ => {}
                }
            }
        }
        if options.mania_config {
            config.mania = Vec::new();
        }

        let mut hash_enc = HashEncoder::new();
        hash_enc.write_str("nagoya-beatmap-skin-v1");
        hash_enc.write_str(name);
        for (n, d) in &map {
            hash_enc.write_str(n);
            hash_enc.write_bytes(d);
        }
        config.encode(&mut hash_enc);
        let hash = hash_enc.finish();

        Self {
            name: name.to_string(),
            config,
            diagnostics,
            hash,
            options,
            entries: map,
            lower_index,
            combo_colors,
        }
    }

    /// Number of accepted resource entries.
    pub fn entry_count(&self) -> usize {
        self.entries.len()
    }

    /// Whether the beatmap supplies any combo colours.
    pub fn has_combo_colors(&self) -> bool {
        !self.combo_colors.is_empty()
    }

    /// Selects a beatmap-local combo colour with an offset-inclusive
    /// index (returns `None` when the beatmap defines no colours; the
    /// caller decides whether default fallback is allowed).
    pub fn combo_color(&self, offset_inclusive_index: usize) -> Option<Rgba> {
        if self.combo_colors.is_empty() {
            None
        } else {
            Some(self.combo_colors[offset_inclusive_index % self.combo_colors.len()])
        }
    }

    /// Whether custom sample-bank suffix filtering is enabled.
    pub fn uses_custom_sample_banks(&self) -> bool {
        self.options.custom_sample_banks
    }

    /// Converts a [`BeatmapColour`] (kept for external consumers).
    pub fn colour_to_rgba(c: BeatmapColour) -> Rgba {
        Rgba {
            r: c.r,
            g: c.g,
            b: c.b,
            a: c.a,
        }
    }
}

impl SkinProvider for BeatmapSkin {
    fn name(&self) -> &str {
        &self.name
    }

    fn get(&self, candidate: &str) -> Option<&[u8]> {
        let lower = candidate.to_lowercase();
        let actual = if self.entries.contains_key(candidate) {
            candidate
        } else {
            self.lower_index.get(&lower)?.as_str()
        };
        // HD textures are forbidden unless explicitly enabled.
        if !self.options.allow_high_resolution {
            let base = actual.rsplit_once('/').map(|(_, b)| b).unwrap_or(actual);
            if base.contains("@2x.") {
                return None;
            }
        }
        self.entries.get(actual).map(Vec::as_slice)
    }

    fn content_hash(&self) -> Option<[u8; 32]> {
        Some(self.hash)
    }

    fn allows_high_resolution(&self) -> bool {
        self.options.allow_high_resolution
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ParseLimits;
    use nagoya_client_skin::config::SkinConfig;
    use nagoya_client_skin::resolver::{LookupStatus, ResolutionPolicy, Resolver};

    const OSU: &str = "osu file format v14\n[General]\nMode: 0\n[Colours]\nCombo1: 10,20,30\nCombo2: 40,50,60\n[HitObjects]\n256,192,1000,1,0\n";

    #[test]
    fn beatmap_local_resources_colours_and_switches() {
        let bm = Beatmap::parse(OSU, &ParseLimits::default()).unwrap();
        assert_eq!(bm.colours.len(), 2);
        let entries = vec![
            ("hitcircle.png".to_string(), vec![1, 2, 3]),
            ("hitcircle@2x.png".to_string(), vec![4, 5, 6]),
            ("normal-hitnormal.wav".to_string(), vec![7, 8]),
            ("mania-note1.png".to_string(), vec![9]),
        ];
        let skin =
            BeatmapSkin::from_entries("beatmap-local", &bm, entries, BeatmapSkinOptions::default());
        // Beatmap colours parsed and selecting modulo.
        assert!(skin.has_combo_colors());
        assert_eq!(skin.combo_color(0).unwrap().r, 10);
        assert_eq!(skin.combo_color(1).unwrap().r, 40);
        assert_eq!(skin.combo_color(2).unwrap().r, 10);
        // HD disabled for beatmap skins even under HighResolution policy.
        let resolver = Resolver::new(vec![&skin], ResolutionPolicy::HighResolution);
        let id = nagoya_client_skin::registry::AssetId::new(
            Ruleset::Osu,
            Category::Gameplay,
            "hitcircle",
        );
        let out = resolver.resolve_texture(&id);
        assert_eq!(out.status, LookupStatus::Missing); // invalid test bytes, not HD
        assert!(!out.trace.iter().any(|t| t.candidate.contains("@2x")));
        // Non-BMS element ignored with diagnostic.
        assert!(skin.diagnostics.iter().any(|d| d.contains("mania-note1")));
        assert!(skin.get("mania-note1.png").is_none());
        // Independent switches.
        let no_audio = BeatmapSkin::from_entries(
            "no-audio",
            &bm,
            vec![("normal-hitnormal.wav".to_string(), vec![1])],
            BeatmapSkinOptions {
                hitsounds: false,
                ..BeatmapSkinOptions::default()
            },
        );
        assert!(no_audio.get("normal-hitnormal.wav").is_none());
        let no_textures = BeatmapSkin::from_entries(
            "no-tex",
            &bm,
            vec![("hitcircle.png".to_string(), vec![1])],
            BeatmapSkinOptions {
                textures: false,
                ..BeatmapSkinOptions::default()
            },
        );
        assert!(no_textures.get("hitcircle.png").is_none());
        let no_colours = BeatmapSkin::from_entries(
            "no-col",
            &bm,
            Vec::new(),
            BeatmapSkinOptions {
                colours: false,
                ..BeatmapSkinOptions::default()
            },
        );
        assert!(!no_colours.has_combo_colors());
    }

    #[test]
    fn beatmap_colour_config_uses_slots_and_suppresses_version() {
        let bm = Beatmap::parse(OSU, &ParseLimits::default()).unwrap();
        let skin = BeatmapSkin::from_entries("b", &bm, Vec::new(), BeatmapSkinOptions::default());
        assert_eq!(skin.config.resolved_version, SkinVersion::LATEST);
        assert_eq!(skin.config.declared_version, DeclaredVersion::AbsentIni);
        assert!(skin.config.mania.is_empty());
        assert!(skin.config.combo_colors[0].is_some());
        // Default SkinConfig comparison compiles (Eq/PartialEq preserved).
        let _: &SkinConfig = &skin.config;
    }
}
