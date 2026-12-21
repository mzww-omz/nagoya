//! The original nagoya! default skin: deterministic synthesized assets
//! guaranteeing fallback completeness with zero external assets.
//!
//! Specification: `docs/research/client/skinning.md` §13.1 (original
//! resource policy) and §13.2 (deterministic recipes), and the
//! contract's `default_skin` module.
//!
//! Policy ([PROPOSED] skinning.md §13.1): the default skin uses original
//! geometric shapes, original color choices and synthesized PCM
//! generated from mathematical formulas. It contains no extracted,
//! traced or redistributed third-party assets, and its visual identity
//! is designed independently of any existing client.
//!
//! Completeness: [`DefaultSkin::generate`] synthesizes an SD PNG for
//! **every** candidate of **every** registry asset (required and
//! optional), plus bank-qualified and universal WAV samples for every
//! sample kind, so a chain ending in the default skin never leaves a
//! registry element unresolved (skin-compatibility.md §7 fallback
//! completeness threshold). Animatable elements resolve to their static
//! asset (single-frame fallback) from the default skin.
//!
//! Image formula: a 2×2 RGBA PNG whose channels derive from the
//! SHA-256 of the candidate name, with alpha forced into 64..=255 so a
//! default asset is never mistaken for deliberate transparency.
//! Audio formula: the skinning.md §13.2 PCM recipe
//! (`fixtures::wav_pcm`); universal samples use the documented
//! sentinel bank id 3.

use std::collections::BTreeMap;

use nagoya_client_resources::hash::sha256;

use crate::fixtures;
use crate::image;
use crate::package::{ImportLimits, SkinPackage};
use crate::registry::{self, Category, SampleBank, SampleKind};
use crate::resolver::SkinProvider;

/// The provider label of the default skin in resolver traces.
pub const DEFAULT_SKIN_PROVIDER_NAME: &str = "nagoya-default";
/// The sentinel numeric bank id used for universal default samples in
/// the PCM formula (banks 0–2 are normal/soft/drum).
pub const UNIVERSAL_BANK_FORMULA_ID: u8 = 3;
/// The synthesized default sample length (10 ms at 8000 Hz).
pub const DEFAULT_SAMPLE_SAMPLES: usize = fixtures::LOOP_FIXTURE_SAMPLES;

/// The original nagoya! default skin, generated in memory.
#[derive(Debug, Clone)]
pub struct DefaultSkin {
    entries: BTreeMap<String, Vec<u8>>,
    hash: [u8; 32],
}

impl DefaultSkin {
    /// Generates the default skin deterministically. Two calls produce
    /// byte-identical entry sets.
    pub fn generate() -> Self {
        let mut entries: BTreeMap<String, Vec<u8>> = BTreeMap::new();

        // One SD asset per candidate and documented format of every
        // registry asset. Sounds receive a synthesized WAV (wav is the
        // preferred extension in lookup order).
        for info in registry::iter_assets() {
            if info.id.category == Category::Sound {
                for candidate in &info.candidates {
                    entries.insert(
                        format!("{candidate}.wav"),
                        fixtures::wav_pcm(
                            UNIVERSAL_BANK_FORMULA_ID,
                            stable_sound_formula_id(candidate),
                            DEFAULT_SAMPLE_SAMPLES,
                        ),
                    );
                }
                continue;
            }
            for candidate in &info.candidates {
                let formats: Vec<&str> = if info.formats.is_empty() {
                    vec!["png"]
                } else {
                    info.formats.iter().map(String::as_str).collect()
                };
                for ext in formats {
                    let filename = format!("{candidate}.{ext}");
                    let bytes = if ext == "jpg" || ext == "jpeg" {
                        formula_jpeg(&filename)
                    } else if let Some(bytes) = geometric_png(candidate) {
                        bytes
                    } else {
                        formula_png(&filename)
                    };
                    entries.insert(filename, bytes);
                }
            }
        }

        // Bank-qualified samples for every bank and kind.
        for bank in SampleBank::ALL {
            for kind in SampleKind::ALL {
                entries.insert(
                    format!("{}-{}.wav", bank.as_str(), kind.as_str()),
                    fixtures::wav_pcm(bank.formula_id(), kind.formula_id(), DEFAULT_SAMPLE_SAMPLES),
                );
            }
        }
        // Universal fallback samples for every kind.
        for kind in SampleKind::ALL {
            entries.insert(
                format!("{}.wav", kind.as_str()),
                fixtures::wav_pcm(
                    UNIVERSAL_BANK_FORMULA_ID,
                    kind.formula_id(),
                    DEFAULT_SAMPLE_SAMPLES,
                ),
            );
        }

        entries.insert("PROVENANCE".to_string(), fixtures::provenance_bytes());
        let mut enc = nagoya_client_resources::hash::HashEncoder::new();
        enc.write_str("nagoya-default-skin-v1");
        for (name, data) in &entries {
            enc.write_str(name);
            enc.write_bytes(data);
        }
        let hash = enc.finish();
        Self { entries, hash }
    }

    /// Looks up a generated entry by exact name.
    pub fn get(&self, name: &str) -> Option<&[u8]> {
        self.entries.get(name).map(Vec::as_slice)
    }

    /// Iterates all generated entries in sorted name order.
    pub fn entries(&self) -> impl Iterator<Item = (&str, &[u8])> + '_ {
        self.entries
            .iter()
            .map(|(name, data)| (name.as_str(), data.as_slice()))
    }

    /// The number of generated entries.
    pub fn entry_count(&self) -> usize {
        self.entries.len()
    }

    /// Wraps the generated entries as an immutable [`SkinPackage`]
    /// (additive helper for wiring the default skin into
    /// [`crate::manager::SkinManager`], whose contract operates on
    /// packages).
    pub fn to_package(&self) -> SkinPackage {
        let entries: Vec<(String, Vec<u8>)> = self
            .entries
            .iter()
            .map(|(name, data)| (name.clone(), data.clone()))
            .collect();
        SkinPackage::from_entries(
            entries,
            &ImportLimits::default(),
            DEFAULT_SKIN_PROVIDER_NAME,
        )
        .expect("the generated default skin must import cleanly")
    }
}

impl SkinProvider for DefaultSkin {
    fn name(&self) -> &str {
        DEFAULT_SKIN_PROVIDER_NAME
    }

    fn get(&self, candidate: &str) -> Option<&[u8]> {
        self.entries.get(candidate).map(Vec::as_slice)
    }

    fn content_hash(&self) -> Option<[u8; 32]> {
        Some(self.hash)
    }
}

/// The default-skin image formula: 2×2 RGBA derived from the SHA-256
/// of the candidate name; alpha is forced into 64..=255 so a default
/// asset is never fully transparent (which would wrongly stop
/// fallback chains as deliberate suppression).
fn formula_pixels(name: &str) -> [u8; 16] {
    let hash = sha256(name.as_bytes());
    let mut pixels = [0u8; 16];
    for (i, px) in pixels.chunks_exact_mut(4).enumerate() {
        px[0] = hash[i * 4];
        px[1] = hash[i * 4 + 1];
        px[2] = hash[i * 4 + 2];
        px[3] = 64 + (hash[i * 4 + 3] % 192) as u8;
    }
    pixels
}

/// Original geometric recipe for the gameplay-critical sprites (128×128
/// for hit circles/approach circles, 64×64 for cursor assets). Shapes are
/// white alpha masks so skin combo/state tints apply cleanly; all edges are
/// computed with exact integer arithmetic (host-independent pixels).
fn geometric_png(candidate: &str) -> Option<Vec<u8>> {
    let (size, kind) = match candidate {
        "hitcircle" => (128u32, Geo::HitCircle),
        "hitcircleoverlay" => (128, Geo::HitCircleOverlay),
        "approachcircle" => (128, Geo::ApproachCircle),
        "sliderstartcircle" | "sliderendcircle" => (128, Geo::HitCircle),
        "cursor" | "cursormiddle" | "cursortrail" => (64, Geo::Cursor),
        "cursor-ripple" => (64, Geo::ApproachCircle),
        _ => return None,
    };
    let mut pixels = vec![0u8; (size * size * 4) as usize];
    let s = size as i32;
    for y in 0..s {
        for x in 0..s {
            // Doubled coordinates centered on the image (exact integer).
            let dx = 2 * x + 1 - s;
            let dy = 2 * y + 1 - s;
            let d2 = dx * dx + dy * dy;
            let (rgb, alpha) = match kind {
                Geo::HitCircle => {
                    if d2 <= 108 * 108 {
                        (255, 232)
                    } else if d2 <= 118 * 118 {
                        (255, 255)
                    } else if d2 <= 126 * 126 {
                        (255, 96)
                    } else {
                        (255, 0)
                    }
                }
                Geo::HitCircleOverlay => {
                    if (114 * 114..=124 * 124).contains(&d2) {
                        (255, 210)
                    } else {
                        (255, 0)
                    }
                }
                Geo::ApproachCircle => {
                    if (112 * 112..=126 * 126).contains(&d2) {
                        (255, 255)
                    } else if d2 <= 108 * 108 {
                        (255, 28)
                    } else {
                        (255, 0)
                    }
                }
                Geo::Cursor => {
                    let cross =
                        (dx.abs() <= 6 && dy.abs() <= 42) || (dy.abs() <= 6 && dx.abs() <= 42);
                    let ring = (36 * 36..=48 * 48).contains(&d2);
                    if cross || ring {
                        (255, 245)
                    } else if d2 <= 10 * 10 {
                        (255, 220)
                    } else {
                        (255, 0)
                    }
                }
            };
            let i = ((y as u32 * size + x as u32) * 4) as usize;
            pixels[i] = rgb;
            pixels[i + 1] = rgb;
            pixels[i + 2] = rgb;
            pixels[i + 3] = alpha;
        }
    }
    Some(image::encode_png_rgba(size, size, &pixels))
}

#[derive(Clone, Copy)]
enum Geo {
    HitCircle,
    HitCircleOverlay,
    ApproachCircle,
    Cursor,
}

fn formula_png(name: &str) -> Vec<u8> {
    image::encode_png_rgba(2, 2, &formula_pixels(name))
}

fn formula_jpeg(name: &str) -> Vec<u8> {
    image::encode_jpeg_rgba(2, 2, &formula_pixels(name))
}

/// Deterministic formula id for a concrete sound asset (bounded 0..=99).
fn stable_sound_formula_id(name: &str) -> u8 {
    let h = sha256(name.as_bytes());
    h[0] % 100
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::{AssetId, Category};
    use crate::resolver::{LookupStatus, ResolutionPolicy, Resolver};
    use nagoya_domain::Ruleset;

    #[test]
    fn generation_is_deterministic() {
        let a = DefaultSkin::generate();
        let b = DefaultSkin::generate();
        let entries_a: Vec<(&str, &[u8])> = a.entries().collect();
        let entries_b: Vec<(&str, &[u8])> = b.entries().collect();
        assert_eq!(entries_a, entries_b);
        assert_eq!(a.to_package().hash, b.to_package().hash);
    }

    #[test]
    fn provenance_entry_present() {
        let skin = DefaultSkin::generate();
        assert_eq!(
            skin.get("PROVENANCE"),
            Some(fixtures::PROVENANCE_TEXT.as_bytes())
        );
    }

    #[test]
    fn resolves_every_registry_asset() {
        // Fallback completeness: with only the default skin in the
        // chain, every registry candidate resolves as Found (never
        // PresentTransparent, never Missing).
        let skin = DefaultSkin::generate();
        let resolver = Resolver::new(vec![&skin], ResolutionPolicy::HighResolution);
        for info in registry::iter_assets() {
            if info.id.category == Category::Sound {
                continue;
            }
            for candidate in &info.candidates {
                let id = AssetId::new(info.id.ruleset, info.id.category, candidate);
                let out = resolver.resolve_texture(&id);
                assert_eq!(
                    out.status,
                    LookupStatus::Found,
                    "asset {} candidate {} did not resolve: {:?}",
                    info.id.name,
                    candidate,
                    out.trace
                );
                assert_eq!(out.provider.as_deref(), Some(DEFAULT_SKIN_PROVIDER_NAME));
                assert_eq!(out.scale_denominator, 1, "default skin is SD-only");
            }
        }
    }

    #[test]
    fn resolves_every_sample_kind_and_bank() {
        let skin = DefaultSkin::generate();
        let resolver = Resolver::new(vec![&skin], ResolutionPolicy::HighResolution);
        for bank in SampleBank::ALL {
            for kind in SampleKind::ALL {
                let req = registry::SampleRequest {
                    bank,
                    kind,
                    custom_bank: None,
                    suffix: String::new(),
                };
                let out = resolver.resolve_sample(&req);
                assert_eq!(
                    out.status,
                    LookupStatus::Found,
                    "sample {bank:?}/{kind:?} did not resolve"
                );
                assert_eq!(
                    out.candidate.as_deref(),
                    Some(format!("{}-{}.wav", bank.as_str(), kind.as_str()).as_str())
                );
                assert_eq!(out.looped, kind.is_looped());
            }
        }
        // Universal fallback also resolves for a custom-bank request
        // only when the suffix matches; a plain request for an
        // unbanked kind falls back to the universal sample.
        let req = registry::SampleRequest {
            bank: SampleBank::Drum,
            kind: SampleKind::SliderWhistle,
            custom_bank: None,
            suffix: String::new(),
        };
        let out = resolver.resolve_sample(&req);
        assert_eq!(out.status, LookupStatus::Found);
    }

    #[test]
    fn default_assets_are_never_transparent() {
        let skin = DefaultSkin::generate();
        for (name, bytes) in skin.entries() {
            if name.ends_with(".png") {
                let decoded =
                    image::decode_png_bounded(bytes, 4096 * 4096, 4096 * 4096 * 4 + 1024 * 1024)
                        .expect("default PNG must decode");
                assert!(!decoded.all_alpha_zero, "{name} must not be transparent");
            }
        }
    }

    #[test]
    fn animatable_elements_resolve_to_static_fallback() {
        let skin = DefaultSkin::generate();
        let resolver = Resolver::new(vec![&skin], ResolutionPolicy::HighResolution);
        let id = AssetId::new(Ruleset::Osu, Category::Gameplay, "followpoint");
        let out = resolver.resolve_animation(&id);
        assert_eq!(out.status, LookupStatus::Found);
        assert_eq!(out.frames, vec!["followpoint.png".to_string()]);
    }
}
