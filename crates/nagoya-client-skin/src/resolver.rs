//! Provider-chain resolution: textures (SD/HD), animations, samples and
//! combo colors.
//!
//! Specification: `docs/research/client/skinning.md` §4 (SD/HD), §5
//! (animations), §6 (audio), §7.2 (transparency states), §8 (fallback
//! and provider order) and `docs/research/client/skin-compatibility.md`
//! §5.2–§5.3 (fixtures F03, F04, F05, F08).
//!
//! Binding semantics implemented here:
//!
//! - **Chain order** is caller-defined, earliest first: beatmap-local
//!   (if enabled) → user skin → original default skin (skinning.md §8).
//!   Independent skin/color/hitsound switches are realized by chain
//!   construction (which providers are included), never by mutating a
//!   package.
//! - **Texture**: any existing `@2x` is stripped from the logical name;
//!   with [`ResolutionPolicy::HighResolution`] `{name}@2x.png` (scale
//!   denominator 2) is tried before `{name}.png` (scale 1); with
//!   [`ResolutionPolicy::LowResolution`] only SD is tried. Providers are
//!   consulted in chain order (provider-major), so a beatmap SD asset
//!   beats a user HD asset (fixture F03e). The first `Found` wins.
//! - **PresentTransparent** (bounded PNG decode, all alpha == 0) stops
//!   the chain with status `PresentTransparent` — an intentionally
//!   transparent asset is never replaced by a default (skinning.md
//!   §7.2, fixture F08a).
//! - **Invalid** (undecodable within limits) records a warning and is
//!   treated as missing; a partially decoded resource is never
//!   executed (skinning.md §7.2, §11).
//! - **Animation** is atomic per provider: the first provider whose
//!   frame-0 or static asset resolves is selected; frames
//!   `name{sep}0,1,2…` are read from that provider only until the first
//!   missing/invalid frame; a gap stops the sequence with a warning and
//!   later frames are reported unused (fixture F04b); frames are never
//!   mixed across providers (fixture F04c); with no frames the static
//!   asset of the selected provider is the fallback (fixture F04d).
//!   HD and SD frames of one sequence are never mixed: the frame-0
//!   lookup chooses the sequence's scale.
//! - **Frame duration**: `1_000_000_000 / 60` ns by default;
//!   `1_000_000_000 / AnimationFramerate` ns when the configured rate
//!   is > 0 (fixture F04e; [OBSERVED-REF] `LegacySkinExtensions`
//!   `SIXTY_FRAME_TIME`).
//! - **Samples**: candidates from [`crate::registry::sample_candidates`]
//!   tried per provider in chain order; `looped` is true for the
//!   looping kinds (slider slide/whistle; spinner/pause kinds are a
//!   documented registry gap).
//! - **Combo colors**: index modulo the available color count
//!   ([OBSERVED-REF] `LegacySkin.GetComboColour`).

use crate::config::{self, Rgba, SkinConfig};
use crate::image;
use crate::registry::{self, AssetId, AssetInfo, SampleRequest};

/// A source of skin assets. Implementations return raw entry bytes for
/// an exact package-relative candidate name; resolution policy lives in
/// [`Resolver`], not in providers.
pub trait SkinProvider {
    /// A stable provider label used in lookup traces.
    fn name(&self) -> &str;
    /// Returns the entry bytes for `candidate`, or `None` when absent.
    fn get(&self, candidate: &str) -> Option<&[u8]>;
}

/// SD/HD selection policy ([PROPOSED] skinning.md §4; the stable
/// 800-pixel threshold and beatmap-local exceptions are OPEN-05 and
/// intentionally not implemented in this milestone).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ResolutionPolicy {
    /// Use SD assets only; ignore `@2x`.
    LowResolution,
    /// Prefer `@2x` (scale denominator 2), fall back to SD (scale 1).
    HighResolution,
}

/// The status of one lookup attempt or final result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LookupStatus {
    /// The asset resolved.
    Found,
    /// The asset is absent from this provider (chain continues).
    Missing,
    /// The asset exists but is fully transparent: deliberate
    /// suppression; the chain stops (skinning.md §7.2).
    PresentTransparent,
    /// The asset exists but failed bounded decode/validation: warning
    /// recorded, treated as missing (never partially executed).
    Invalid,
}

/// One recorded lookup attempt in a trace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceEntry {
    /// The provider that was asked.
    pub provider: String,
    /// The exact candidate filename tried.
    pub candidate: String,
    /// The attempt's status.
    pub status: LookupStatus,
    /// A human-readable reason.
    pub reason: String,
}

/// The result of a texture lookup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextureLookup {
    /// The final status.
    pub status: LookupStatus,
    /// The provider that satisfied the lookup (none when missing).
    pub provider: Option<String>,
    /// The winning candidate filename.
    pub candidate: Option<String>,
    /// The scale denominator of the winning candidate (2 for `@2x`,
    /// 1 for SD; 1 when nothing resolved).
    pub scale_denominator: u32,
    /// Every attempt, in order.
    pub trace: Vec<TraceEntry>,
    /// Warnings produced during the lookup (invalid assets, …).
    ///
    /// Additive field: the binding contract's struct has no place to
    /// carry warnings; they are reported here instead of being dropped.
    pub warnings: Vec<String>,
}

/// The result of an animation lookup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnimationLookup {
    /// The final status.
    pub status: LookupStatus,
    /// The single provider the sequence was read from (atomicity).
    pub provider: Option<String>,
    /// The resolved frame candidate filenames in order. A static
    /// fallback is a single entry without a frame index (e.g.
    /// `name.png`); HD sequences carry the `@2x` marker in each frame
    /// name (the contract's struct has no scale field for animations).
    pub frames: Vec<String>,
    /// Per-frame duration in nanoseconds.
    pub frame_duration_ns: u64,
    /// Every attempt, in order.
    pub trace: Vec<TraceEntry>,
    /// Warnings produced during the lookup (gaps, invalid frames, …).
    /// Additive field (see [`TextureLookup::warnings`]).
    pub warnings: Vec<String>,
}

/// The result of a sample lookup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SampleLookup {
    /// The final status.
    pub status: LookupStatus,
    /// The provider that satisfied the lookup.
    pub provider: Option<String>,
    /// The winning candidate filename.
    pub candidate: Option<String>,
    /// Whether the sample is a looping kind (explicit start/stop
    /// scheduling is the audio scheduler's job, skinning.md §6.2).
    pub looped: bool,
    /// Every attempt, in order.
    pub trace: Vec<TraceEntry>,
    /// Warnings produced during the lookup.
    /// Additive field (see [`TextureLookup::warnings`]).
    pub warnings: Vec<String>,
}

/// Default bound for one animation sequence (resource limit,
/// [PROPOSED]).
pub const MAX_ANIMATION_FRAMES: u32 = 256;
/// How far past a missing frame the resolver probes for later frames to
/// detect and report a gap (fixture F04b; [PROPOSED]).
pub const GAP_PROBE_FRAMES: u32 = 16;
/// Default decode pixel bound used by [`Resolver::new`].
pub const DEFAULT_MAX_IMAGE_PIXELS: u32 = 4096 * 4096;
/// Default audio byte bound used by [`Resolver::new`].
pub const DEFAULT_MAX_AUDIO_BYTES: usize = 8 * 1024 * 1024;

/// The default animation frame rate when `AnimationFramerate <= 0`
/// ([OBSERVED-REF] `SIXTY_FRAME_TIME`).
pub const DEFAULT_ANIMATION_FPS: i32 = 60;

/// Resolves logical asset requests through an ordered provider chain.
///
/// The chain order is chosen by the caller (earliest first): typically
/// beatmap-local resources (if enabled), the selected user skin, then
/// the original nagoya! default skin (skinning.md §8). The resolver
/// never mutates providers and performs no I/O of its own.
pub struct Resolver<'a> {
    providers: Vec<&'a dyn SkinProvider>,
    policy: ResolutionPolicy,
    animation_framerate: i32,
    max_image_pixels: u32,
    max_image_bytes: usize,
    max_audio_bytes: usize,
}

impl<'a> Resolver<'a> {
    /// Creates a resolver over `providers` (earliest first) with the
    /// given SD/HD policy and default decode limits.
    pub fn new(providers: Vec<&'a dyn SkinProvider>, policy: ResolutionPolicy) -> Self {
        Self {
            providers,
            policy,
            animation_framerate: 0,
            max_image_pixels: DEFAULT_MAX_IMAGE_PIXELS,
            max_image_bytes: DEFAULT_MAX_IMAGE_PIXELS as usize * 4 + 64 * 1024,
            max_audio_bytes: DEFAULT_MAX_AUDIO_BYTES,
        }
    }

    /// Creates a resolver with explicit decode limits (additive
    /// constructor; [`Resolver::new`] uses the defaults).
    pub fn with_limits(
        providers: Vec<&'a dyn SkinProvider>,
        policy: ResolutionPolicy,
        max_image_pixels: u32,
        max_audio_bytes: usize,
    ) -> Self {
        Self {
            providers,
            policy,
            animation_framerate: 0,
            max_image_pixels,
            max_image_bytes: max_image_pixels as usize * 4 + 64 * 1024,
            max_audio_bytes,
        }
    }

    /// Applies the animation-relevant settings of a skin configuration
    /// (`AnimationFramerate`). Additive method: the binding contract's
    /// `resolve_animation(&self, id)` signature carries no config
    /// parameter, so the rate is staged on the resolver instead.
    pub fn apply_config(&mut self, config: &SkinConfig) {
        self.animation_framerate = config.general.animation_framerate;
    }

    /// The per-frame duration in nanoseconds for INI-rate animations.
    pub fn frame_duration_ns(&self) -> u64 {
        let rate = if self.animation_framerate > 0 {
            self.animation_framerate
        } else {
            DEFAULT_ANIMATION_FPS
        };
        1_000_000_000u64 / rate as u64
    }

    fn info_for(&self, id: &AssetId) -> AssetInfo {
        registry::lookup(id.ruleset, id.category, &id.name).unwrap_or_else(|| AssetInfo {
            id: id.clone(),
            candidates: vec![id.name.clone()],
            animatable: false,
            frame_separator: "-".to_string(),
            optional: true,
            fallback_group: String::new(),
        })
    }

    /// Resolves a texture through the chain (SD/HD policy, transparency
    /// suppression, invalid-asset policy). See the module docs for the
    /// binding semantics.
    pub fn resolve_texture(&self, id: &AssetId) -> TextureLookup {
        let info = self.info_for(id);
        let mut trace = Vec::new();
        let mut warnings = Vec::new();

        for provider in &self.providers {
            for base in &info.candidates {
                let base = strip_at2x(base);
                let attempts: Vec<(String, u32)> = match self.policy {
                    ResolutionPolicy::HighResolution => {
                        vec![(format!("{base}@2x.png"), 2), (format!("{base}.png"), 1)]
                    }
                    ResolutionPolicy::LowResolution => vec![(format!("{base}.png"), 1)],
                };
                for (candidate, scale) in &attempts {
                    match provider.get(candidate) {
                        None => trace.push(TraceEntry {
                            provider: provider.name().to_string(),
                            candidate: candidate.clone(),
                            status: LookupStatus::Missing,
                            reason: "not present in provider".to_string(),
                        }),
                        Some(bytes) => {
                            match image::decode_png_bounded(
                                bytes,
                                self.max_image_pixels,
                                self.max_image_bytes,
                            ) {
                                Ok(decoded) if decoded.all_alpha_zero => {
                                    trace.push(TraceEntry {
                                        provider: provider.name().to_string(),
                                        candidate: candidate.clone(),
                                        status: LookupStatus::PresentTransparent,
                                        reason: "all pixels fully transparent; fallback stopped"
                                            .to_string(),
                                    });
                                    return TextureLookup {
                                        status: LookupStatus::PresentTransparent,
                                        provider: Some(provider.name().to_string()),
                                        candidate: Some(candidate.clone()),
                                        scale_denominator: *scale,
                                        trace,
                                        warnings,
                                    };
                                }
                                Ok(_) => {
                                    trace.push(TraceEntry {
                                        provider: provider.name().to_string(),
                                        candidate: candidate.clone(),
                                        status: LookupStatus::Found,
                                        reason: format!("resolved at scale denominator {scale}"),
                                    });
                                    return TextureLookup {
                                        status: LookupStatus::Found,
                                        provider: Some(provider.name().to_string()),
                                        candidate: Some(candidate.clone()),
                                        scale_denominator: *scale,
                                        trace,
                                        warnings,
                                    };
                                }
                                Err(reason) => {
                                    trace.push(TraceEntry {
                                        provider: provider.name().to_string(),
                                        candidate: candidate.clone(),
                                        status: LookupStatus::Invalid,
                                        reason: reason.clone(),
                                    });
                                    warnings.push(format!(
                                        "{}: invalid image '{candidate}': {reason}",
                                        provider.name()
                                    ));
                                    // Invalid -> warning + treat as
                                    // missing; the chain continues.
                                }
                            }
                        }
                    }
                }
            }
        }

        TextureLookup {
            status: LookupStatus::Missing,
            provider: None,
            candidate: None,
            scale_denominator: 1,
            trace,
            warnings,
        }
    }

    /// Resolves an animation atomically per provider (see the module
    /// docs). Non-animatable registry elements degenerate to a static
    /// texture lookup.
    pub fn resolve_animation(&self, id: &AssetId) -> AnimationLookup {
        let info = self.info_for(id);
        if !info.animatable {
            let tex = self.resolve_texture(id);
            return AnimationLookup {
                status: tex.status,
                provider: tex.provider,
                frames: tex.candidate.into_iter().collect(),
                frame_duration_ns: self.frame_duration_ns(),
                trace: tex.trace,
                warnings: tex.warnings,
            };
        }

        let sep = info.frame_separator.as_str();
        let mut trace = Vec::new();
        let mut warnings = Vec::new();

        for provider in &self.providers {
            for base in &info.candidates {
                let base = strip_at2x(base);
                // Provider selection: first provider whose frame-0 or
                // static asset resolves. Within a provider, frame 0
                // takes precedence over the static asset; HD before SD
                // under the high-resolution policy.
                let hd_allowed = self.policy == ResolutionPolicy::HighResolution;
                let mut attempts: Vec<(String, bool, SelectionKind)> = Vec::new();
                if hd_allowed {
                    attempts.push((format!("{base}{sep}0@2x.png"), true, SelectionKind::Frames));
                }
                attempts.push((format!("{base}{sep}0.png"), false, SelectionKind::Frames));
                if hd_allowed {
                    attempts.push((format!("{base}@2x.png"), true, SelectionKind::Static));
                }
                attempts.push((format!("{base}.png"), false, SelectionKind::Static));

                let mut selected: Option<(String, bool, SelectionKind)> = None;
                for (candidate, is_hd, kind) in &attempts {
                    match provider.get(candidate) {
                        None => trace.push(TraceEntry {
                            provider: provider.name().to_string(),
                            candidate: candidate.clone(),
                            status: LookupStatus::Missing,
                            reason: "not present in provider".to_string(),
                        }),
                        Some(bytes) => {
                            match image::decode_png_bounded(
                                bytes,
                                self.max_image_pixels,
                                self.max_image_bytes,
                            ) {
                                Ok(decoded) if decoded.all_alpha_zero => {
                                    trace.push(TraceEntry {
                                        provider: provider.name().to_string(),
                                        candidate: candidate.clone(),
                                        status: LookupStatus::PresentTransparent,
                                        reason: "frame-0/static asset fully transparent; fallback stopped"
                                            .to_string(),
                                    });
                                    return AnimationLookup {
                                        status: LookupStatus::PresentTransparent,
                                        provider: Some(provider.name().to_string()),
                                        frames: Vec::new(),
                                        frame_duration_ns: self.frame_duration_ns(),
                                        trace,
                                        warnings,
                                    };
                                }
                                Ok(_) => {
                                    trace.push(TraceEntry {
                                        provider: provider.name().to_string(),
                                        candidate: candidate.clone(),
                                        status: LookupStatus::Found,
                                        reason: "provider selected for animation".to_string(),
                                    });
                                    selected = Some((candidate.clone(), *is_hd, *kind));
                                    break;
                                }
                                Err(reason) => {
                                    trace.push(TraceEntry {
                                        provider: provider.name().to_string(),
                                        candidate: candidate.clone(),
                                        status: LookupStatus::Invalid,
                                        reason: reason.clone(),
                                    });
                                    warnings.push(format!(
                                        "{}: invalid image '{candidate}': {reason}",
                                        provider.name()
                                    ));
                                }
                            }
                        }
                    }
                }

                let Some((selected_candidate, selected_hd, selection_kind)) = selected else {
                    continue;
                };

                match selection_kind {
                    SelectionKind::Static => {
                        // F04d: no frames; static fallback from the
                        // selected provider.
                        return AnimationLookup {
                            status: LookupStatus::Found,
                            provider: Some(provider.name().to_string()),
                            frames: vec![selected_candidate],
                            frame_duration_ns: self.frame_duration_ns(),
                            trace,
                            warnings,
                        };
                    }
                    SelectionKind::Frames => {
                        // Read consecutive frames from THIS provider
                        // only, at the scale chosen by frame 0.
                        let hd_marker = if selected_hd { "@2x" } else { "" };
                        let mut frames: Vec<String> = Vec::new();
                        let mut frame_index: u32 = 0;
                        loop {
                            if frame_index >= MAX_ANIMATION_FRAMES {
                                warnings.push(format!(
                                    "{}: animation reached the {MAX_ANIMATION_FRAMES} frame limit",
                                    provider.name()
                                ));
                                break;
                            }
                            let candidate = format!("{base}{sep}{frame_index}{hd_marker}.png");
                            match provider.get(&candidate) {
                                None => {
                                    trace.push(TraceEntry {
                                        provider: provider.name().to_string(),
                                        candidate: candidate.clone(),
                                        status: LookupStatus::Missing,
                                        reason: format!(
                                            "first missing frame; sequence stops at {frame_index} frames"
                                        ),
                                    });
                                    // Gap detection: probe a bounded
                                    // window past the gap (F04b).
                                    for probe in frame_index + 1..=frame_index + GAP_PROBE_FRAMES {
                                        let probe_cand =
                                            format!("{base}{sep}{probe}{hd_marker}.png");
                                        if provider.get(&probe_cand).is_some() {
                                            warnings.push(format!(
                                                "{}: animation gap at frame {frame_index}: frame {probe} exists but is unused; sequence stopped at the first missing frame",
                                                provider.name()
                                            ));
                                            trace.push(TraceEntry {
                                                provider: provider.name().to_string(),
                                                candidate: probe_cand,
                                                status: LookupStatus::Missing,
                                                reason: "frame after a gap; reported unused"
                                                    .to_string(),
                                            });
                                            break;
                                        }
                                    }
                                    break;
                                }
                                Some(bytes) => {
                                    match image::decode_png_bounded(
                                        bytes,
                                        self.max_image_pixels,
                                        self.max_image_bytes,
                                    ) {
                                        Ok(decoded) if decoded.all_alpha_zero => {
                                            trace.push(TraceEntry {
                                                provider: provider.name().to_string(),
                                                candidate: candidate.clone(),
                                                status: LookupStatus::PresentTransparent,
                                                reason: "frame fully transparent; sequence stops"
                                                    .to_string(),
                                            });
                                            warnings.push(format!(
                                                "{}: frame {frame_index} of '{base}' is fully transparent; sequence stops",
                                                provider.name()
                                            ));
                                            break;
                                        }
                                        Ok(_) => {
                                            trace.push(TraceEntry {
                                                provider: provider.name().to_string(),
                                                candidate: candidate.clone(),
                                                status: LookupStatus::Found,
                                                reason: format!("frame {frame_index}"),
                                            });
                                            frames.push(candidate);
                                            frame_index += 1;
                                        }
                                        Err(reason) => {
                                            trace.push(TraceEntry {
                                                provider: provider.name().to_string(),
                                                candidate: candidate.clone(),
                                                status: LookupStatus::Invalid,
                                                reason: reason.clone(),
                                            });
                                            warnings.push(format!(
                                                "{}: invalid animation frame '{candidate}': {reason}; sequence stops",
                                                provider.name()
                                            ));
                                            break;
                                        }
                                    }
                                }
                            }
                        }
                        return AnimationLookup {
                            status: LookupStatus::Found,
                            provider: Some(provider.name().to_string()),
                            frames,
                            frame_duration_ns: self.frame_duration_ns(),
                            trace,
                            warnings,
                        };
                    }
                }
            }
        }
        AnimationLookup {
            status: LookupStatus::Missing,
            provider: None,
            frames: Vec::new(),
            frame_duration_ns: self.frame_duration_ns(),
            trace,
            warnings,
        }
    }

    /// Resolves a hitsound sample through the chain in candidate order
    /// (bank-qualified then universal, wav/mp3/ogg per name).
    pub fn resolve_sample(&self, req: &SampleRequest) -> SampleLookup {
        let candidates = registry::sample_candidates(req);
        let mut trace = Vec::new();
        let mut warnings = Vec::new();

        for provider in &self.providers {
            for candidate in &candidates {
                match provider.get(candidate) {
                    None => trace.push(TraceEntry {
                        provider: provider.name().to_string(),
                        candidate: candidate.clone(),
                        status: LookupStatus::Missing,
                        reason: "not present in provider".to_string(),
                    }),
                    Some(bytes) => {
                        if let Some(reason) =
                            validate_sample_bytes(candidate, bytes, self.max_audio_bytes)
                        {
                            trace.push(TraceEntry {
                                provider: provider.name().to_string(),
                                candidate: candidate.clone(),
                                status: LookupStatus::Invalid,
                                reason: reason.clone(),
                            });
                            warnings.push(format!(
                                "{}: invalid sample '{candidate}': {reason}",
                                provider.name()
                            ));
                            continue;
                        }
                        trace.push(TraceEntry {
                            provider: provider.name().to_string(),
                            candidate: candidate.clone(),
                            status: LookupStatus::Found,
                            reason: "sample resolved".to_string(),
                        });
                        return SampleLookup {
                            status: LookupStatus::Found,
                            provider: Some(provider.name().to_string()),
                            candidate: Some(candidate.clone()),
                            looped: req.kind.is_looped(),
                            trace,
                            warnings,
                        };
                    }
                }
            }
        }

        SampleLookup {
            status: LookupStatus::Missing,
            provider: None,
            candidate: None,
            looped: req.kind.is_looped(),
            trace,
            warnings,
        }
    }

    /// Selects the combo color for a 0-based combo index: modulo the
    /// available color count ([`config::combo_color`]).
    pub fn combo_color(&self, config: &SkinConfig, index: usize) -> Rgba {
        config::combo_color(config, index)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SelectionKind {
    Frames,
    Static,
}

/// Strips a trailing `@2x` marker from a logical base name
/// ([OBSERVED-REF] `LegacySkin.GetTexture` removes an existing marker
/// before lookup).
fn strip_at2x(name: &str) -> &str {
    name.strip_suffix("@2x").unwrap_or(name)
}

/// Light deterministic sample validation at lookup time (the same
/// policy as package import): size bound plus RIFF/WAVE magic for wav
/// and the OggS capture pattern for ogg. Returns a reason when invalid.
fn validate_sample_bytes(candidate: &str, bytes: &[u8], max_audio_bytes: usize) -> Option<String> {
    if bytes.len() > max_audio_bytes {
        return Some(format!(
            "sample size {} exceeds the {max_audio_bytes} byte limit",
            bytes.len()
        ));
    }
    let lower = candidate.to_lowercase();
    if lower.ends_with(".wav") {
        if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
            return Some("missing RIFF/WAVE magic".to_string());
        }
        let riff_size = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as u64;
        if riff_size + 8 > bytes.len() as u64 {
            return Some("declared RIFF size exceeds the actual data (truncated)".to_string());
        }
    } else if lower.ends_with(".ogg") && (bytes.len() < 4 || &bytes[0..4] != b"OggS") {
        return Some("missing OggS capture pattern".to_string());
    }
    None
}

/// A minimal in-memory provider for tests and wiring (additive helper).
#[derive(Debug, Default)]
pub struct MapProvider {
    name: String,
    entries: std::collections::BTreeMap<String, Vec<u8>>,
}

impl MapProvider {
    /// Creates an empty provider with the given trace label.
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            entries: std::collections::BTreeMap::new(),
        }
    }

    /// Inserts an entry (builder style).
    pub fn with(mut self, candidate: &str, data: Vec<u8>) -> Self {
        self.entries.insert(candidate.to_string(), data);
        self
    }
}

impl SkinProvider for MapProvider {
    fn name(&self) -> &str {
        &self.name
    }

    fn get(&self, candidate: &str) -> Option<&[u8]> {
        self.entries.get(candidate).map(Vec::as_slice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;
    use crate::registry::Category;
    use nagoya_domain::Ruleset;

    fn marker_id() -> AssetId {
        AssetId::new(Ruleset::Osu, Category::Gameplay, "marker")
    }

    fn anim_id() -> AssetId {
        // 'followpoint' is a registered animatable osu! element; the
        // fixture frames use the same base name.
        AssetId::new(Ruleset::Osu, Category::Gameplay, "followpoint")
    }

    #[test]
    fn f03a_hd_preferred_with_scale_2() {
        let user = MapProvider::new("user")
            .with("marker.png", fixtures::marker_sd_png())
            .with("marker@2x.png", fixtures::marker_hd_png());
        let resolver = Resolver::new(vec![&user], ResolutionPolicy::HighResolution);
        let out = resolver.resolve_texture(&marker_id());
        assert_eq!(out.status, LookupStatus::Found);
        assert_eq!(out.provider.as_deref(), Some("user"));
        assert_eq!(out.candidate.as_deref(), Some("marker@2x.png"));
        assert_eq!(out.scale_denominator, 2);
        // SD was never consulted after HD resolved.
        assert!(!out.trace.iter().any(|t| t.candidate == "marker.png"));
    }

    #[test]
    fn f03b_sd_fallback_scale_1() {
        let user = MapProvider::new("user").with("marker.png", fixtures::marker_sd_png());
        let resolver = Resolver::new(vec![&user], ResolutionPolicy::HighResolution);
        let out = resolver.resolve_texture(&marker_id());
        assert_eq!(out.status, LookupStatus::Found);
        assert_eq!(out.candidate.as_deref(), Some("marker.png"));
        assert_eq!(out.scale_denominator, 1);
        // HD was tried first and missed.
        assert_eq!(out.trace[0].candidate, "marker@2x.png");
        assert_eq!(out.trace[0].status, LookupStatus::Missing);
    }

    #[test]
    fn f03c_hd_only_still_resolves_at_scale_2() {
        let user = MapProvider::new("user").with("marker@2x.png", fixtures::marker_hd_png());
        let resolver = Resolver::new(vec![&user], ResolutionPolicy::HighResolution);
        let out = resolver.resolve_texture(&marker_id());
        assert_eq!(out.status, LookupStatus::Found);
        assert_eq!(out.candidate.as_deref(), Some("marker@2x.png"));
        assert_eq!(out.scale_denominator, 2);
    }

    #[test]
    fn f03d_low_resolution_ignores_hd() {
        let user = MapProvider::new("user")
            .with("marker.png", fixtures::marker_sd_png())
            .with("marker@2x.png", fixtures::marker_hd_png());
        let resolver = Resolver::new(vec![&user], ResolutionPolicy::LowResolution);
        let out = resolver.resolve_texture(&marker_id());
        assert_eq!(out.candidate.as_deref(), Some("marker.png"));
        assert_eq!(out.scale_denominator, 1);
        assert!(!out.trace.iter().any(|t| t.candidate.contains("@2x")));

        // HD-only package under low resolution -> missing.
        let user = MapProvider::new("user").with("marker@2x.png", fixtures::marker_hd_png());
        let resolver = Resolver::new(vec![&user], ResolutionPolicy::LowResolution);
        let out = resolver.resolve_texture(&marker_id());
        assert_eq!(out.status, LookupStatus::Missing);
    }

    #[test]
    fn f03e_provider_order_beats_global_hd_first() {
        // Beatmap has SD; user has HD. Provider order wins.
        let beatmap = MapProvider::new("beatmap").with("marker.png", fixtures::marker_sd_png());
        let user = MapProvider::new("user").with("marker@2x.png", fixtures::marker_hd_png());
        let resolver = Resolver::new(vec![&beatmap, &user], ResolutionPolicy::HighResolution);
        let out = resolver.resolve_texture(&marker_id());
        assert_eq!(out.provider.as_deref(), Some("beatmap"));
        assert_eq!(out.candidate.as_deref(), Some("marker.png"));
        assert_eq!(out.scale_denominator, 1);
        // The user provider was never consulted.
        assert!(!out.trace.iter().any(|t| t.provider == "user"));
    }

    #[test]
    fn existing_at2x_marker_is_stripped_from_logical_name() {
        // The logical name carries '@2x'; the resolver strips it before
        // deriving candidates (otherwise it would look for
        // 'marker@2x@2x.png').
        let user = MapProvider::new("user")
            .with("marker.png", fixtures::marker_sd_png())
            .with("marker@2x.png", fixtures::marker_hd_png());
        let resolver = Resolver::new(vec![&user], ResolutionPolicy::HighResolution);
        let id = AssetId::new(Ruleset::Osu, Category::Gameplay, "marker@2x");
        let out = resolver.resolve_texture(&id);
        assert_eq!(out.status, LookupStatus::Found);
        assert_eq!(out.candidate.as_deref(), Some("marker@2x.png"));
        assert_eq!(out.scale_denominator, 2);
        assert!(!out.trace.iter().any(|t| t.candidate.contains("@2x@2x")));
    }

    #[test]
    fn f08a_transparent_stops_the_chain() {
        let beatmap = MapProvider::new("beatmap").with("marker.png", fixtures::transparent_png());
        let user = MapProvider::new("user").with("marker.png", fixtures::marker_sd_png());
        let resolver = Resolver::new(vec![&beatmap, &user], ResolutionPolicy::HighResolution);
        let out = resolver.resolve_texture(&marker_id());
        assert_eq!(out.status, LookupStatus::PresentTransparent);
        assert_eq!(out.provider.as_deref(), Some("beatmap"));
        assert_eq!(out.candidate.as_deref(), Some("marker.png"));
        // User/default not consulted.
        assert!(!out.trace.iter().any(|t| t.provider == "user"));
    }

    #[test]
    fn f08b_missing_beatmap_falls_to_user() {
        let beatmap = MapProvider::new("beatmap");
        let user = MapProvider::new("user").with("marker.png", fixtures::marker_sd_png());
        let resolver = Resolver::new(vec![&beatmap, &user], ResolutionPolicy::HighResolution);
        let out = resolver.resolve_texture(&marker_id());
        assert_eq!(out.status, LookupStatus::Found);
        assert_eq!(out.provider.as_deref(), Some("user"));
        assert!(out
            .trace
            .iter()
            .any(|t| t.provider == "beatmap" && t.status == LookupStatus::Missing));
    }

    #[test]
    fn invalid_image_warns_and_treats_as_missing() {
        let beatmap = MapProvider::new("beatmap").with("marker.png", b"garbage".to_vec());
        let user = MapProvider::new("user").with("marker.png", fixtures::marker_sd_png());
        let resolver = Resolver::new(vec![&beatmap, &user], ResolutionPolicy::HighResolution);
        let out = resolver.resolve_texture(&marker_id());
        assert_eq!(out.status, LookupStatus::Found);
        assert_eq!(out.provider.as_deref(), Some("user"));
        assert_eq!(out.warnings.len(), 1);
        assert!(out
            .trace
            .iter()
            .any(|t| t.status == LookupStatus::Invalid && t.provider == "beatmap"));
    }

    #[test]
    fn f04a_contiguous_frames_from_one_provider() {
        let user = MapProvider::new("user")
            .with("followpoint-0.png", fixtures::solid_png(0))
            .with("followpoint-1.png", fixtures::solid_png(1))
            .with("followpoint-2.png", fixtures::solid_png(2));
        let resolver = Resolver::new(vec![&user], ResolutionPolicy::HighResolution);
        let out = resolver.resolve_animation(&anim_id());
        assert_eq!(out.status, LookupStatus::Found);
        assert_eq!(out.provider.as_deref(), Some("user"));
        assert_eq!(
            out.frames,
            vec![
                "followpoint-0.png".to_string(),
                "followpoint-1.png".to_string(),
                "followpoint-2.png".to_string()
            ]
        );
        assert!(out.warnings.is_empty(), "unexpected: {:?}", out.warnings);
        // Default 60 FPS frame duration: 1e9/60 ns (integer division).
        assert_eq!(out.frame_duration_ns, 1_000_000_000 / 60);
    }

    #[test]
    fn f04b_gap_stops_sequence_and_reports_unused_frame() {
        let user = MapProvider::new("user")
            .with("followpoint-0.png", fixtures::solid_png(0))
            .with("followpoint-1.png", fixtures::solid_png(1))
            .with("followpoint-3.png", fixtures::solid_png(3));
        let resolver = Resolver::new(vec![&user], ResolutionPolicy::HighResolution);
        let out = resolver.resolve_animation(&anim_id());
        assert_eq!(
            out.frames,
            vec![
                "followpoint-0.png".to_string(),
                "followpoint-1.png".to_string()
            ]
        );
        assert_eq!(out.warnings.len(), 1);
        assert!(out.warnings[0].contains("gap"));
        assert!(out.warnings[0].contains('3'));
    }

    #[test]
    fn f04c_no_cross_provider_frame_mixing() {
        // User has frame 0 only; fallback has frames 0 and 1.
        let user = MapProvider::new("user").with("followpoint-0.png", fixtures::solid_png(0));
        let fallback = MapProvider::new("fallback")
            .with("followpoint-0.png", fixtures::solid_png(9))
            .with("followpoint-1.png", fixtures::solid_png(9));
        let resolver = Resolver::new(vec![&user, &fallback], ResolutionPolicy::HighResolution);
        let out = resolver.resolve_animation(&anim_id());
        assert_eq!(out.provider.as_deref(), Some("user"));
        assert_eq!(out.frames, vec!["followpoint-0.png".to_string()]);
        // The fallback provider was never asked for frame 1.
        assert!(!out.trace.iter().any(|t| t.provider == "fallback"));
    }

    #[test]
    fn f04d_static_fallback_when_no_frames() {
        let user = MapProvider::new("user").with("followpoint.png", fixtures::marker_sd_png());
        let resolver = Resolver::new(vec![&user], ResolutionPolicy::HighResolution);
        let out = resolver.resolve_animation(&anim_id());
        assert_eq!(out.status, LookupStatus::Found);
        assert_eq!(out.provider.as_deref(), Some("user"));
        assert_eq!(out.frames, vec!["followpoint.png".to_string()]);
    }

    #[test]
    fn f04e_animation_framerate_config() {
        let user = MapProvider::new("user")
            .with("followpoint-0.png", fixtures::solid_png(0))
            .with("followpoint-1.png", fixtures::solid_png(1));
        let mut resolver = Resolver::new(vec![&user], ResolutionPolicy::HighResolution);
        assert_eq!(resolver.frame_duration_ns(), 1_000_000_000 / 60);

        let mut config = SkinConfig::default();
        config.general.animation_framerate = 20;
        resolver.apply_config(&config);
        assert_eq!(resolver.frame_duration_ns(), 50_000_000);
        let out = resolver.resolve_animation(&anim_id());
        assert_eq!(out.frame_duration_ns, 50_000_000);

        // Non-positive rates fall back to the 60 FPS default.
        config.general.animation_framerate = -1;
        resolver.apply_config(&config);
        assert_eq!(resolver.frame_duration_ns(), 1_000_000_000 / 60);
    }

    #[test]
    fn hd_animation_sequence_uses_hd_frames_consistently() {
        let user = MapProvider::new("user")
            .with("followpoint-0@2x.png", fixtures::solid_png(0))
            .with("followpoint-1@2x.png", fixtures::solid_png(1))
            .with("followpoint-0.png", fixtures::solid_png(7))
            .with("followpoint-1.png", fixtures::solid_png(7));
        let resolver = Resolver::new(vec![&user], ResolutionPolicy::HighResolution);
        let out = resolver.resolve_animation(&anim_id());
        assert_eq!(
            out.frames,
            vec![
                "followpoint-0@2x.png".to_string(),
                "followpoint-1@2x.png".to_string()
            ]
        );
        // No SD/HD mixing within the sequence.
        assert!(!out.frames.iter().any(|f| f == "followpoint-0.png"));
    }

    #[test]
    fn non_animatable_element_degenerates_to_static_lookup() {
        let user = MapProvider::new("user").with("hitcircle.png", fixtures::marker_sd_png());
        let resolver = Resolver::new(vec![&user], ResolutionPolicy::HighResolution);
        let id = AssetId::new(Ruleset::Osu, Category::Gameplay, "hitcircle");
        let out = resolver.resolve_animation(&id);
        assert_eq!(out.status, LookupStatus::Found);
        assert_eq!(out.frames, vec!["hitcircle.png".to_string()]);
    }

    fn sample_req(bank: registry::SampleBank, kind: registry::SampleKind) -> SampleRequest {
        SampleRequest {
            bank,
            kind,
            custom_bank: None,
            suffix: String::new(),
        }
    }

    #[test]
    fn f05a_wav_preferred_over_mp3_ogg() {
        let user = MapProvider::new("user")
            .with("normal-hitnormal.wav", fixtures::wav_pcm(0, 0, 80))
            .with("normal-hitnormal.mp3", b"MP3-MARKER".to_vec())
            .with("normal-hitnormal.ogg", b"OGG-MARKER".to_vec());
        let resolver = Resolver::new(vec![&user], ResolutionPolicy::HighResolution);
        let out = resolver.resolve_sample(&sample_req(
            registry::SampleBank::Normal,
            registry::SampleKind::HitNormal,
        ));
        assert_eq!(out.status, LookupStatus::Found);
        assert_eq!(out.candidate.as_deref(), Some("normal-hitnormal.wav"));
        // Trace records the ordered candidates.
        let tried: Vec<&str> = out.trace.iter().map(|t| t.candidate.as_str()).collect();
        assert_eq!(tried, vec!["normal-hitnormal.wav"]);
        assert!(!out.looped);
    }

    #[test]
    fn f05b_ogg_selected_after_wav_mp3_miss() {
        let user = MapProvider::new("user").with("normal-hitnormal.ogg", b"OggS-MARKER".to_vec());
        let resolver = Resolver::new(vec![&user], ResolutionPolicy::HighResolution);
        let out = resolver.resolve_sample(&sample_req(
            registry::SampleBank::Normal,
            registry::SampleKind::HitNormal,
        ));
        assert_eq!(out.status, LookupStatus::Found);
        assert_eq!(out.candidate.as_deref(), Some("normal-hitnormal.ogg"));
        let tried: Vec<&str> = out.trace.iter().map(|t| t.candidate.as_str()).collect();
        assert_eq!(
            tried,
            vec![
                "normal-hitnormal.wav",
                "normal-hitnormal.mp3",
                "normal-hitnormal.ogg"
            ]
        );
    }

    #[test]
    fn f05c_requested_bank_selected_no_cross_bank_fallback() {
        let user = MapProvider::new("user")
            .with("normal-hitnormal.wav", fixtures::wav_pcm(0, 0, 80))
            .with("soft-hitnormal.wav", fixtures::wav_pcm(1, 0, 80))
            .with("drum-hitnormal.wav", fixtures::wav_pcm(2, 0, 80));
        let resolver = Resolver::new(vec![&user], ResolutionPolicy::HighResolution);

        let out = resolver.resolve_sample(&sample_req(
            registry::SampleBank::Soft,
            registry::SampleKind::HitNormal,
        ));
        assert_eq!(out.candidate.as_deref(), Some("soft-hitnormal.wav"));

        // A drum request does not pick the normal bank's sample: the
        // universal fallback is tried last and is absent here.
        let out = resolver.resolve_sample(&sample_req(
            registry::SampleBank::Drum,
            registry::SampleKind::HitClap,
        ));
        assert_eq!(out.status, LookupStatus::Missing);
    }

    #[test]
    fn f05d_custom_bank_universal_last_resort_and_suffix_filtering() {
        // Only the universal sample with the custom suffix exists.
        let user = MapProvider::new("user").with("hitnormal5.wav", fixtures::wav_pcm(0, 0, 80));
        let resolver = Resolver::new(vec![&user], ResolutionPolicy::HighResolution);
        let mut req = sample_req(
            registry::SampleBank::Normal,
            registry::SampleKind::HitNormal,
        );
        req.custom_bank = Some(5);
        let out = resolver.resolve_sample(&req);
        assert_eq!(out.status, LookupStatus::Found);
        assert_eq!(out.candidate.as_deref(), Some("hitnormal5.wav"));
        let tried: Vec<&str> = out.trace.iter().map(|t| t.candidate.as_str()).collect();
        assert_eq!(
            tried,
            vec![
                "normal-hitnormal5.wav",
                "normal-hitnormal5.mp3",
                "normal-hitnormal5.ogg",
                "hitnormal5.wav"
            ]
        );

        // Suffix filtering: a plain universal sample does NOT satisfy a
        // custom-bank request.
        let user = MapProvider::new("user").with("hitnormal.wav", fixtures::wav_pcm(0, 0, 80));
        let resolver = Resolver::new(vec![&user], ResolutionPolicy::HighResolution);
        let out = resolver.resolve_sample(&req);
        assert_eq!(out.status, LookupStatus::Missing);
    }

    #[test]
    fn f05e_beatmap_provider_skipped_when_not_in_chain() {
        // Independent hitsound switch: the beatmap provider is simply
        // not part of the chain.
        let beatmap =
            MapProvider::new("beatmap").with("normal-hitnormal.wav", fixtures::wav_pcm(9, 9, 80));
        let user =
            MapProvider::new("user").with("normal-hitnormal.wav", fixtures::wav_pcm(0, 0, 80));

        let with_beatmap = Resolver::new(vec![&beatmap, &user], ResolutionPolicy::HighResolution);
        let out = with_beatmap.resolve_sample(&sample_req(
            registry::SampleBank::Normal,
            registry::SampleKind::HitNormal,
        ));
        assert_eq!(out.provider.as_deref(), Some("beatmap"));

        let without_beatmap = Resolver::new(vec![&user], ResolutionPolicy::HighResolution);
        let out = without_beatmap.resolve_sample(&sample_req(
            registry::SampleBank::Normal,
            registry::SampleKind::HitNormal,
        ));
        assert_eq!(out.provider.as_deref(), Some("user"));
        assert!(!out.trace.iter().any(|t| t.provider == "beatmap"));
    }

    #[test]
    fn f05f_loop_metadata() {
        let user = MapProvider::new("user")
            .with("normal-sliderslide.wav", fixtures::wav_pcm(0, 5, 80))
            .with("normal-hitnormal.wav", fixtures::wav_pcm(0, 0, 80));
        let resolver = Resolver::new(vec![&user], ResolutionPolicy::HighResolution);

        let out = resolver.resolve_sample(&sample_req(
            registry::SampleBank::Normal,
            registry::SampleKind::SliderSlide,
        ));
        assert_eq!(out.status, LookupStatus::Found);
        assert!(out.looped);

        let out = resolver.resolve_sample(&sample_req(
            registry::SampleBank::Normal,
            registry::SampleKind::HitNormal,
        ));
        assert!(!out.looped);
    }

    #[test]
    fn invalid_sample_warns_and_continues_chain() {
        let beatmap = MapProvider::new("beatmap").with("normal-hitnormal.wav", b"junk".to_vec());
        let user =
            MapProvider::new("user").with("normal-hitnormal.wav", fixtures::wav_pcm(0, 0, 80));
        let resolver = Resolver::new(vec![&beatmap, &user], ResolutionPolicy::HighResolution);
        let out = resolver.resolve_sample(&sample_req(
            registry::SampleBank::Normal,
            registry::SampleKind::HitNormal,
        ));
        assert_eq!(out.provider.as_deref(), Some("user"));
        assert_eq!(out.warnings.len(), 1);
    }

    #[test]
    fn combo_color_modulo_through_resolver() {
        let user = MapProvider::new("user");
        let resolver = Resolver::new(vec![&user], ResolutionPolicy::HighResolution);
        let mut config = SkinConfig::default();
        config.combo_colors[0] = Some(Rgba {
            r: 1,
            g: 2,
            b: 3,
            a: 255,
        });
        config.combo_colors[2] = Some(Rgba {
            r: 4,
            g: 5,
            b: 6,
            a: 255,
        });
        // Available colors are [c1, c3] in order; index modulo 2.
        assert_eq!(resolver.combo_color(&config, 0).r, 1);
        assert_eq!(resolver.combo_color(&config, 1).r, 4);
        assert_eq!(resolver.combo_color(&config, 2).r, 1);
        assert_eq!(resolver.combo_color(&config, 3).r, 4);
    }

    #[test]
    fn missing_everywhere_reports_missing_with_full_trace() {
        let a = MapProvider::new("a");
        let b = MapProvider::new("b");
        let resolver = Resolver::new(vec![&a, &b], ResolutionPolicy::HighResolution);
        let out = resolver.resolve_texture(&marker_id());
        assert_eq!(out.status, LookupStatus::Missing);
        assert_eq!(out.provider, None);
        assert_eq!(
            out.trace.len(),
            4,
            "two providers x two attempts: {:?}",
            out.trace
        );
    }
}
