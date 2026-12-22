//! Runtime skin chain, compatibility configuration and decoded-texture cache.
//!
//! Owns immutable packages (`default` generated + optional user skin +
//! optional beatmap-local provider), rebuilds an owned [`Resolver`] on
//! atomic skin switches (content-keyed caches make stale entries
//! unreachable), and supplies bounded decoded pixels to the GPU backend's
//! texture upload callback.

use std::sync::Arc;

use nagoya_client_render::gpu::{TextureImage, TextureSource};
use nagoya_client_render::TextureHandle;
use nagoya_client_resources::cache::{ByteBoundedLruCache, CacheKey};
use nagoya_client_resources::hash::HashEncoder;
use nagoya_client_skin::cache::CacheStats;
use nagoya_client_skin::config::{SkinConfig, SkinVersion};
use nagoya_client_skin::default_skin::DefaultSkin;
use nagoya_client_skin::image::{decode_image_bounded, DecodedPng};
use nagoya_client_skin::package::SkinPackage;
use nagoya_client_skin::registry::{AssetId, Category};
use nagoya_client_skin::resolver::{
    LookupStatus, ResolutionPolicy, Resolver, SkinProvider, SpinnerStyle,
};

use crate::library::{build_beatmap_skin, load_skin_package, SongEntry};
use crate::settings::{parse_skin_profile, ClientPaths, Settings};

const DEFAULT_DECODED_BUDGET: usize = 64 * 1024 * 1024;
const MAX_IMAGE_PIXELS: u32 = 4096 * 4096;
const MAX_IMAGE_BYTES: usize = 4096 * 4096 * 4 + 1024 * 1024;

/// Resolved summary of the active skin for diagnostics/UI.
#[derive(Debug, Clone)]
pub struct SkinInfo {
    /// Selected user skin label (or "default").
    pub selected: String,
    /// Version resolved from the active config.
    pub version: SkinVersion,
    /// Number of user diagnostics.
    pub diagnostics: usize,
    /// Provider labels in chain order.
    pub chain: Vec<String>,
    /// Active profile label.
    pub profile: String,
    /// Effective combo colour count.
    pub combo_colors: usize,
}

/// Persistent skin runtime with an owned resolver chain and decode cache.
pub struct SkinRuntime {
    default_package: Arc<SkinPackage>,
    user_package: Option<Arc<SkinPackage>>,
    beatmap_package: Option<Arc<nagoya_client_beatmap::BeatmapSkin>>,
    selected: String,
    profile: nagoya_client_skin::config::CompatibilityProfile,
    high_resolution: bool,
    beatmap_colours: bool,
    resolver: Resolver<'static>,
    active_config: SkinConfig,
    diagnostics: Vec<String>,
    generation: u64,
    decode_cache: ByteBoundedLruCache<Arc<DecodedPng>>,
}

impl SkinRuntime {
    /// Creates the runtime with the generated original default skin.
    pub fn new(high_resolution: bool) -> Self {
        let default_package = Arc::new(DefaultSkin::generate().to_package());
        let mut runtime = Self {
            default_package,
            user_package: None,
            beatmap_package: None,
            selected: "default".to_string(),
            profile: nagoya_client_skin::config::CompatibilityProfile::StableCompat,
            high_resolution,
            beatmap_colours: true,
            resolver: Resolver::new_owned(vec![], ResolutionPolicy::HighResolution),
            active_config: SkinConfig::default(),
            diagnostics: Vec::new(),
            generation: 1,
            decode_cache: ByteBoundedLruCache::new(DEFAULT_DECODED_BUDGET),
        };
        runtime.rebuild();
        runtime
    }

    /// Applies skin-related settings, loading the selected user skin with
    /// explicit diagnostics (falls back to default on failure).
    pub fn apply_settings(&mut self, paths: &ClientPaths, settings: &Settings) -> Vec<String> {
        self.high_resolution = settings.high_resolution;
        self.beatmap_colours = settings.beatmap_colours;
        self.profile = parse_skin_profile(&settings.skin_profile);
        let mut warnings = Vec::new();
        if settings.selected_skin == "default" || settings.selected_skin.is_empty() {
            self.user_package = None;
            self.selected = "default".to_string();
            self.diagnostics.clear();
        } else {
            match load_skin_package(paths, &settings.selected_skin, self.profile) {
                Ok(pkg) => {
                    self.diagnostics = pkg
                        .diagnostics
                        .iter()
                        .filter(|d| d.severity == nagoya_client_skin::config::Severity::Warning)
                        .map(|d| {
                            let line = d.line.map(|l| format!("line {l}: ")).unwrap_or_default();
                            format!("{line}{}", d.message)
                        })
                        .collect();
                    if self.diagnostics.len() > 6 {
                        let extra = self.diagnostics.len() - 6;
                        self.diagnostics.truncate(6);
                        self.diagnostics
                            .push(format!("... and {extra} more diagnostics"));
                    }
                    self.user_package = Some(Arc::new(pkg));
                    self.selected = settings.selected_skin.clone();
                    self.generation += 1;
                }
                Err(err) => {
                    warnings.push(format!(
                        "could not load skin '{}': {err}",
                        settings.selected_skin
                    ));
                    self.user_package = None;
                    self.selected = "default".to_string();
                    self.diagnostics = vec![err];
                }
            }
        }
        self.rebuild();
        warnings
    }

    /// Replaces the beatmap-local provider for the current song.
    pub fn set_beatmap_skin(&mut self, skin: Option<Arc<nagoya_client_beatmap::BeatmapSkin>>) {
        self.beatmap_package = skin;
        self.generation += 1;
        self.rebuild();
    }

    /// Builds a beatmap-local provider from a song's resources if any
    /// independent switch is enabled.
    pub fn build_beatmap_for_song(
        &self,
        song: &SongEntry,
        beatmap: &nagoya_client_beatmap::Beatmap,
        entries: Vec<(String, Vec<u8>)>,
        settings: &Settings,
    ) -> Option<Arc<nagoya_client_beatmap::BeatmapSkin>> {
        if !settings.beatmap_skins && !settings.beatmap_hitsounds && !settings.beatmap_colours {
            return None;
        }
        let skin = build_beatmap_skin(
            song,
            beatmap,
            entries,
            settings.beatmap_skins,
            settings.beatmap_colours,
            settings.beatmap_hitsounds,
        );
        Some(Arc::new(skin))
    }

    fn chain(&self) -> Vec<Arc<dyn SkinProvider>> {
        let mut chain: Vec<Arc<dyn SkinProvider>> = Vec::new();
        if let Some(b) = &self.beatmap_package {
            chain.push(b.clone());
        }
        if let Some(u) = &self.user_package {
            chain.push(u.clone());
        }
        chain.push(self.default_package.clone());
        chain
    }

    fn rebuild(&mut self) {
        let chain = self.chain();
        let policy = if self.high_resolution {
            ResolutionPolicy::HighResolution
        } else {
            ResolutionPolicy::LowResolution
        };
        let mut config = self
            .user_package
            .as_ref()
            .map(|p| p.config.clone())
            .unwrap_or_else(|| self.default_package.config.clone());
        // Beatmap-local [Colours] override combo colours when enabled.
        if self.beatmap_colours {
            if let Some(b) = &self.beatmap_package {
                if b.has_combo_colors() {
                    config.combo_colors = b.config.combo_colors;
                    config.appended_combo_colors = b.config.appended_combo_colors.clone();
                    if let Some(sb) = b.config.slider_border {
                        config.slider_border = Some(sb);
                    }
                    if let Some(st) = b.config.slider_track_override {
                        config.slider_track_override = Some(st);
                    }
                    if let Some(sb) = b.config.slider_ball {
                        config.slider_ball = Some(sb);
                    }
                }
            }
        }
        let mut resolver = Resolver::new_owned(chain, policy);
        resolver.apply_config(&config);
        self.resolver = resolver;
        self.active_config = config;
        self.generation += 1;
    }

    /// Current resolver (read-only lookups with content-keyed caches).
    pub fn resolver(&self) -> &Resolver<'static> {
        &self.resolver
    }

    /// Effective configuration used for resolution/colors.
    pub fn config(&self) -> &SkinConfig {
        &self.active_config
    }

    /// Runtime generation (increments on every atomic skin/beatmap switch).
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Selected skin label.
    pub fn selected(&self) -> &str {
        &self.selected
    }

    /// Diagnostic messages for the active user skin.
    pub fn diagnostics(&self) -> &[String] {
        &self.diagnostics
    }

    /// Integration diagnostics (e.g. beatmap skin ignored resources).
    pub fn beatmap_diagnostics(&self) -> Vec<String> {
        self.beatmap_package
            .as_ref()
            .map(|b| b.diagnostics.clone())
            .unwrap_or_default()
    }

    /// Summary for UI/diagnostics.
    pub fn info(&self) -> SkinInfo {
        let chain = self
            .chain()
            .iter()
            .map(|p| p.name().to_string())
            .collect::<Vec<_>>();
        SkinInfo {
            selected: self.selected.clone(),
            version: self.active_config.resolved_version,
            diagnostics: self.diagnostics.len(),
            chain,
            profile: self.active_config.profile.as_str().to_string(),
            combo_colors: {
                let configured = self
                    .active_config
                    .combo_colors
                    .iter()
                    .flatten()
                    .count()
                    .max(self.active_config.appended_combo_colors.len());
                if configured == 0 {
                    // Original default list length (or documented stable list).
                    4
                } else {
                    configured
                }
            },
        }
    }

    /// Resolves a skin texture lookup to a renderer handle.
    pub fn texture_handle_for(&self, id: &AssetId) -> Option<TextureHandle> {
        let out = self.resolver.resolve_texture(id);
        if out.status == LookupStatus::Found {
            Some(nagoya_client_render::texture_handle(
                out.provider.as_deref().unwrap_or(""),
                out.candidate.as_deref().unwrap_or(""),
                out.scale_denominator,
            ))
        } else {
            None
        }
    }

    /// Cache statistics view.
    pub fn cache_stats(&self) -> CacheStats {
        self.resolver.cache_stats()
    }

    /// Spinner family style selected across the chain.
    pub fn spinner_style(&self) -> SpinnerStyle {
        self.resolver.spinner_style()
    }

    /// Looks up raw bytes from the provider whose label matches `provider`
    /// (used for sample decoding/cache).
    pub fn provider_bytes(&self, provider: &str, candidate: &str) -> Option<Vec<u8>> {
        self.chain()
            .into_iter()
            .find(|p| p.name() == provider)
            .and_then(|p| p.get(candidate).map(|b| b.to_vec()))
    }

    /// Resolves a sample and returns decoded WAV PCM if the winning sample
    /// is a WAV file and within limits.
    pub fn resolve_sample_pcm(
        &self,
        req: &nagoya_client_skin::registry::SampleRequest,
    ) -> Option<(String, Arc<nagoya_client_audio::PcmBuffer>)> {
        let out = self.resolver.resolve_sample(req);
        if out.status != LookupStatus::Found {
            return None;
        }
        let provider = out.provider.as_deref()?;
        let candidate = out.candidate.as_deref()?;
        if !candidate.to_lowercase().ends_with(".wav") {
            return None;
        }
        let bytes = self.provider_bytes(provider, candidate)?;
        let pcm =
            nagoya_client_audio::decode_wav(&bytes, &nagoya_client_audio::WavLimits::default())
                .ok()?;
        Some((format!("{provider}/{candidate}"), Arc::new(pcm)))
    }

    fn decode_for_handle(&mut self, handle: &TextureHandle) -> Option<Arc<DecodedPng>> {
        let mut key_enc = HashEncoder::new();
        key_enc.write_str("client-texture-v1");
        key_enc.write_hash(&handle.package_hash);
        key_enc.write_str(&handle.candidate);
        let key = CacheKey::new("client-texture", key_enc.finish());
        if let Some(hit) = self.decode_cache.get(&key) {
            return Some(hit.clone());
        }
        let provider = self.chain().into_iter().find(|p| {
            let mut h = HashEncoder::new();
            h.write_str(p.name());
            h.finish() == handle.package_hash
        })?;
        let bytes = provider.get(&handle.candidate)?;
        let decoded = decode_image_bounded(bytes, MAX_IMAGE_PIXELS, MAX_IMAGE_BYTES).ok()?;
        let accounted = decoded.rgba.len().saturating_add(128);
        let shared = Arc::new(decoded);
        let _ = self.decode_cache.insert(key, shared.clone(), accounted);
        Some(shared)
    }
}

impl TextureSource for SkinRuntime {
    fn texture(&mut self, handle: &TextureHandle) -> Option<TextureImage> {
        let img = self.decode_for_handle(handle)?;
        Some(TextureImage {
            width: img.width,
            height: img.height,
            rgba: img.rgba.clone(),
        })
    }
}

/// Convenience helper for UI preview sprites (hit circle asset id).
pub fn hitcircle_id() -> AssetId {
    AssetId::new(nagoya_domain::Ruleset::Osu, Category::Gameplay, "hitcircle")
}

/// Convenience helper for cursor asset id.
pub fn cursor_id() -> AssetId {
    AssetId::new(nagoya_domain::Ruleset::Osu, Category::Interface, "cursor")
}
