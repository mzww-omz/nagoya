//! Provider-chain resolution: textures (SD/HD), animations, samples and
//! combo colors, with bounded content-keyed caches.
//!
//! Specification: `docs/research/client/skinning.md` §4 (SD/HD), §5
//! (animations), §6 (audio), §7.2 (transparency states), §8 (provider
//! chain), §10.3 (caches) and `docs/research/client/skin-compatibility.md`
//! §5.2–§5.3 (fixtures F03, F04, F05, F08, F11c).
//!
//! Binding semantics implemented here:
//!
//! - **Chain order** is caller-defined, earliest first: beatmap-local
//!   (if enabled) → user skin → original default skin (skinning.md §8).
//! - **Texture**: any existing `@2x` is stripped from the logical name;
//!   with [`ResolutionPolicy::HighResolution`] `{name}@2x.{ext}` (scale
//!   denominator 2) is tried before `{name}.{ext}` (scale 1) for each
//!   supported format in registry preference order; with
//!   [`ResolutionPolicy::LowResolution`] only SD is tried. Providers are
//!   consulted in chain order (provider-major), so a beatmap SD asset
//!   beats a user HD asset (fixture F03e). The first `Found` wins.
//! - **Version gates**: elements outside their documented version range
//!   (or the sliderpoint <2.0 gate) are unavailable for the resolver's
//!   applied skin version.
//! - **PresentTransparent** (bounded decode, every alpha zero) stops the
//!   chain with status `PresentTransparent` (fixture F08a).
//! - **Invalid** records a warning and is treated as missing; a partially
//!   decoded resource is never executed.
//! - **Animation** is atomic per provider; HD/SD frames are never mixed;
//!   a gap stops the sequence with a warning; static fallback is emitted
//!   with the selected provider; per-element timing classes and loop
//!   metadata are returned (GAP-R05/R22).
//! - **Samples** probe wav → mp3 → ogg, bank-qualified then universal,
//!   with optional reference-profile taiko prefix and `Gameplay/`
//!   basename fallback (GAP-R07).
//! - **Caching**: decoded images (including negative results), texture,
//!   animation and sample lookup plans are cached in byte-bounded LRUs
//!   keyed by provider content hash/identity, policy, limits, version and
//!   element id. Repeated lookups never re-decode on the hot path
//!   (GAP-R21/R18). Cache stats are exposed through [`Resolver::cache_stats`].

use std::sync::{Arc, Mutex};

use nagoya_client_resources::cache::CacheKey;
use nagoya_client_resources::hash::HashEncoder;

use crate::cache::{CacheStats, DecodeOutcome, ResolverCaches};
use crate::config::{self, CompatibilityProfile, Rgba, SkinConfig, SkinVersion};
use crate::image::{self, DecodedPng};
use crate::registry::{
    self, AssetId, AssetInfo, SampleLookupOptions, SampleRequest, TimingClass, VersionGates,
};

/// A source of skin assets. Implementations return raw entry bytes for
/// an exact package-relative candidate name; resolution policy lives in
/// [`Resolver`], not in providers.
pub trait SkinProvider {
    /// A stable provider label used in lookup traces.
    fn name(&self) -> &str;
    /// Returns the entry bytes for `candidate`, or `None` when absent.
    fn get(&self, candidate: &str) -> Option<&[u8]>;
    /// Optional content hash identifying the provider's immutable
    /// contents for cache keys. Packages return their content hash;
    /// custom providers may leave this `None` (cache keys then use the
    /// provider name and identity).
    fn content_hash(&self) -> Option<[u8; 32]> {
        None
    }

    /// Whether this provider permits `@2x` HD texture lookups. Beatmap
    /// skins override this to false (`LegacyBeatmapSkin` rule).
    fn allows_high_resolution(&self) -> bool {
        true
    }
}

/// SD/HD selection policy ([PROPOSED] skinning.md §4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ResolutionPolicy {
    /// Use SD assets only; ignore `@2x`.
    LowResolution,
    /// Prefer `@2x` (scale denominator 2), fall back to SD (scale 1).
    HighResolution,
}

impl ResolutionPolicy {
    fn tag(self) -> u8 {
        match self {
            ResolutionPolicy::LowResolution => 0,
            ResolutionPolicy::HighResolution => 1,
        }
    }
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
    /// `name.png`).
    pub frames: Vec<String>,
    /// Per-frame duration in nanoseconds for the element's timing class.
    pub frame_duration_ns: u64,
    /// Every attempt, in order.
    pub trace: Vec<TraceEntry>,
    /// Warnings produced during the lookup (gaps, invalid frames, …).
    pub warnings: Vec<String>,
    /// Whether the animation loops as documented (GAP-R05/R22).
    pub looped: bool,
    /// The element's timing class.
    pub timing_class: TimingClass,
    /// Scale denominator of the selected frame sequence (2 for `@2x`, 1 SD).
    pub scale_denominator: u32,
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
    /// Whether the sample is a looping kind.
    pub looped: bool,
    /// Every attempt, in order.
    pub trace: Vec<TraceEntry>,
    /// Warnings produced during the lookup.
    pub warnings: Vec<String>,
}

/// Resolution result with decoded CPU pixels for renderer upload.
#[derive(Debug, Clone)]
pub struct DecodedTexture {
    /// The resolved lookup metadata.
    pub lookup: TextureLookup,
    /// Normalized RGBA pixels when the asset decoded successfully.
    pub image: Option<Arc<DecodedPng>>,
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
/// ([OBSERVED-REF] `SIXTY_FRAME_TIME`), used by fixed-rate elements.
pub const DEFAULT_ANIMATION_FPS: i32 = 60;

/// Documented spinner family selection (catalog §3.2/REFERENCE §9.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpinnerStyle {
    /// Old-style family (`spinner-background` present) forces old style.
    Old,
    /// New-style family (`spinner-top` without background).
    New,
    /// No spinner family skinned; default presentation applies.
    Default,
}

/// One provider entry: either borrowed (test/API compatibility) or owned
/// (long-lived runtime chains with content-keyed caches).
enum ProviderSlot<'a> {
    Borrowed(&'a dyn SkinProvider),
    Owned(Arc<dyn SkinProvider>),
}

impl ProviderSlot<'_> {
    fn as_provider(&self) -> &dyn SkinProvider {
        match self {
            ProviderSlot::Borrowed(p) => *p,
            ProviderSlot::Owned(p) => p.as_ref(),
        }
    }
}

/// Resolves logical asset requests through an ordered provider chain
/// with content-keyed bounded caches.
pub struct Resolver<'a> {
    providers: Vec<ProviderSlot<'a>>,
    policy: ResolutionPolicy,
    animation_framerate: i32,
    light_fps: i32,
    skin_version: SkinVersion,
    version_gates_enabled: bool,
    profile: CompatibilityProfile,
    max_image_pixels: u32,
    max_image_bytes: usize,
    max_audio_bytes: usize,
    caches: Mutex<ResolverCaches>,
}

impl<'a> Resolver<'a> {
    /// Creates a resolver over `providers` (earliest first) with the
    /// given SD/HD policy, default decode limits and default cache budgets.
    pub fn new(providers: Vec<&'a dyn SkinProvider>, policy: ResolutionPolicy) -> Self {
        let slots = providers.into_iter().map(ProviderSlot::Borrowed).collect();
        Self::with_slots(
            slots,
            policy,
            DEFAULT_MAX_IMAGE_PIXELS,
            DEFAULT_MAX_AUDIO_BYTES,
        )
    }

    /// Creates a resolver that owns `Arc` providers (long-lived runtime
    /// chains with persistent caches). Every provider in the chain must be
    /// `'static`; packages and generated/beatmap skins are immutable.
    pub fn new_owned(providers: Vec<Arc<dyn SkinProvider>>, policy: ResolutionPolicy) -> Self {
        let slots = providers.into_iter().map(ProviderSlot::Owned).collect();
        Self::with_slots(
            slots,
            policy,
            DEFAULT_MAX_IMAGE_PIXELS,
            DEFAULT_MAX_AUDIO_BYTES,
        )
    }

    /// Creates a resolver with explicit decode limits (additive
    /// constructor; [`Resolver::new`] uses the defaults).
    pub fn with_limits(
        providers: Vec<&'a dyn SkinProvider>,
        policy: ResolutionPolicy,
        max_image_pixels: u32,
        max_audio_bytes: usize,
    ) -> Self {
        let slots = providers.into_iter().map(ProviderSlot::Borrowed).collect();
        Self::with_slots(slots, policy, max_image_pixels, max_audio_bytes)
    }

    fn with_slots(
        providers: Vec<ProviderSlot<'a>>,
        policy: ResolutionPolicy,
        max_image_pixels: u32,
        max_audio_bytes: usize,
    ) -> Self {
        Self {
            providers,
            policy,
            animation_framerate: 0,
            light_fps: 60,
            skin_version: SkinVersion::LATEST,
            version_gates_enabled: false,
            profile: CompatibilityProfile::Strict,
            max_image_pixels,
            max_image_bytes: max_image_pixels as usize * 4 + 64 * 1024,
            max_audio_bytes,
            caches: Mutex::new(ResolverCaches::new(
                crate::cache::DEFAULT_DECODED_CACHE_BYTES,
                crate::cache::DEFAULT_PLAN_CACHE_BYTES,
            )),
        }
    }

    /// Overrides cache budgets (bytes) for tests and tuning (additive).
    pub fn set_cache_budgets(&mut self, decoded_budget: usize, plan_budget: usize) {
        let caches = self.caches.get_mut().unwrap_or_else(|p| p.into_inner());
        *caches = ResolverCaches::new(decoded_budget, plan_budget);
    }

    /// Applies the resolution-relevant settings of a skin configuration.
    pub fn apply_config(&mut self, config: &SkinConfig) {
        self.animation_framerate = config.general.animation_framerate;
        self.skin_version = config.resolved_version;
        self.version_gates_enabled = true;
        self.profile = config.profile;
        self.light_fps = config
            .mania
            .first()
            .map(|m| m.light_fps() as i32)
            .unwrap_or(60);
        // A config change alters timing/version-dependent results.
        self.clear_cache();
    }

    /// Applies only the animation frame rate (legacy additive helper).
    pub fn apply_animation_framerate(&mut self, rate: i32) {
        self.animation_framerate = rate;
        self.clear_cache();
    }

    /// The resolved skin version used for version gates.
    pub fn skin_version(&self) -> SkinVersion {
        self.skin_version
    }

    /// Compatibility profile active on this resolver (reference profile
    /// enables reference-only sample/candidate rules). Default strict.
    pub fn profile(&self) -> CompatibilityProfile {
        self.profile
    }

    /// Version gates evaluated for the resolver's applied version.
    pub fn version_gates(&self) -> VersionGates {
        VersionGates::for_version(self.skin_version)
    }

    /// The configured INI-rate animation frame duration in nanoseconds
    /// (fixed-rate fallback 60 FPS). Per-element timing classes are applied
    /// in [`Resolver::resolve_animation`].
    pub fn frame_duration_ns(&self) -> u64 {
        let rate = if self.animation_framerate > 0 {
            self.animation_framerate
        } else {
            DEFAULT_ANIMATION_FPS
        };
        1_000_000_000u64 / rate as u64
    }

    /// Returns a snapshot of cache counters and budgets.
    pub fn cache_stats(&self) -> CacheStats {
        self.lock_caches().stats()
    }

    /// Clears all caches (used for explicit reload/generation switches).
    pub fn clear_cache(&self) {
        self.lock_caches().clear();
    }

    fn lock_caches(&self) -> std::sync::MutexGuard<'_, ResolverCaches> {
        self.caches.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn info_for(&self, id: &AssetId) -> AssetInfo {
        registry::lookup(id.ruleset, id.category, &id.name)
            .unwrap_or_else(|| registry::fallback_asset_info(id))
    }

    fn active_for_version(&self, info: &AssetInfo) -> bool {
        if !self.version_gates_enabled {
            return true;
        }
        let sliderpoint_gate = match info.id.name.as_str() {
            "sliderpoint10" | "sliderpoint30" => self.skin_version < SkinVersion::V2_0,
            _ => true,
        };
        sliderpoint_gate && info.available_in(self.skin_version)
    }

    fn write_provider_identity(enc: &mut HashEncoder, provider: &dyn SkinProvider) {
        enc.write_str(provider.name());
        if let Some(hash) = provider.content_hash() {
            enc.write_bool(true);
            enc.write_hash(&hash);
        } else {
            enc.write_bool(false);
            // Identity of the provider object while the resolver chain lives.
            let ptr = provider as *const dyn SkinProvider as *const () as usize;
            enc.write_u64(ptr as u64);
        }
    }

    fn chain_hasher(&self, namespace: &str) -> HashEncoder {
        let mut enc = HashEncoder::new();
        enc.write_str("nagoya-client-skin/resolver-v2");
        enc.write_str(namespace);
        enc.write_u32(self.providers.len() as u32);
        for p in &self.providers {
            Self::write_provider_identity(&mut enc, p.as_provider());
        }
        enc.write_u8(self.policy.tag());
        enc.write_i32(self.animation_framerate);
        enc.write_i32(self.light_fps);
        enc.write_u32(self.skin_version.ordinal());
        enc.write_u32(self.max_image_pixels);
        enc.write_u64(self.max_image_bytes as u64);
        enc.write_u64(self.max_audio_bytes as u64);
        enc
    }

    fn texture_key(&self, id: &AssetId) -> CacheKey {
        let mut enc = self.chain_hasher("texture");
        enc.write_str(&id.name);
        enc.write_str(&format!("{:?}", id.ruleset));
        enc.write_str(&format!("{:?}", id.category));
        enc.write_str(id.variant.as_deref().unwrap_or(""));
        CacheKey::new("skin-texture", enc.finish())
    }

    fn animation_key(&self, id: &AssetId) -> CacheKey {
        let mut enc = self.chain_hasher("animation");
        enc.write_str(&id.name);
        enc.write_str(&format!("{:?}", id.ruleset));
        enc.write_str(&format!("{:?}", id.category));
        enc.write_str(id.variant.as_deref().unwrap_or(""));
        CacheKey::new("skin-animation", enc.finish())
    }

    fn sample_key(&self, tag: &str, candidates: &[String], looped: bool) -> CacheKey {
        let mut enc = self.chain_hasher("sample");
        enc.write_str(tag);
        enc.write_bool(looped);
        enc.write_u32(candidates.len() as u32);
        for c in candidates {
            enc.write_str(c);
        }
        CacheKey::new("skin-sample", enc.finish())
    }

    fn decode_key(&self, provider: &dyn SkinProvider, candidate: &str) -> CacheKey {
        let mut enc = HashEncoder::new();
        enc.write_str("nagoya-client-skin/decode-v1");
        Self::write_provider_identity(&mut enc, provider);
        enc.write_str(candidate);
        enc.write_u32(self.max_image_pixels);
        enc.write_u64(self.max_image_bytes as u64);
        CacheKey::new("skin-decode", enc.finish())
    }

    fn decode_candidate(
        &self,
        provider: &dyn SkinProvider,
        candidate: &str,
        bytes: &[u8],
    ) -> DecodeOutcome {
        let key = self.decode_key(provider, candidate);
        if let Some(hit) = self.lock_caches().decoded_get(&key) {
            return hit;
        }
        let outcome =
            match image::decode_image_bounded(bytes, self.max_image_pixels, self.max_image_bytes) {
                Ok(decoded) => DecodeOutcome::Ok(Arc::new(decoded)),
                Err(reason) => DecodeOutcome::Err(reason),
            };
        self.lock_caches().store_decoded(key, outcome.clone());
        outcome
    }

    /// Resolves a texture through the chain with caching. See module docs.
    pub fn resolve_texture(&self, id: &AssetId) -> TextureLookup {
        let key = self.texture_key(id);
        if let Some(hit) = self.lock_caches().texture_get(&key) {
            return hit;
        }
        let out = self.resolve_texture_uncached(id);
        self.lock_caches().texture_insert(key, out.clone());
        out
    }

    fn resolve_texture_uncached(&self, id: &AssetId) -> TextureLookup {
        let info = self.info_for(id);
        let mut trace = Vec::new();
        let mut warnings = Vec::new();
        if !self.active_for_version(&info) {
            trace.push(TraceEntry {
                provider: "<version-gate>".to_string(),
                candidate: id.name.clone(),
                status: LookupStatus::Missing,
                reason: format!(
                    "element unavailable for resolved skin version {}",
                    self.skin_version.as_str()
                ),
            });
            return TextureLookup {
                status: LookupStatus::Missing,
                provider: None,
                candidate: None,
                scale_denominator: 1,
                trace,
                warnings,
            };
        }

        for provider in &self.providers {
            let provider = provider.as_provider();
            for base in &info.candidates {
                let base = strip_at2x(base);
                let formats: Vec<&str> = if info.formats.is_empty() {
                    vec!["png"]
                } else {
                    info.formats.iter().map(String::as_str).collect()
                };
                let mut attempts: Vec<(String, u32)> = Vec::new();
                let hd_allowed = self.policy == ResolutionPolicy::HighResolution
                    && provider.allows_high_resolution();
                for ext in formats {
                    if hd_allowed {
                        attempts.push((format!("{base}@2x.{ext}"), 2));
                    }
                    attempts.push((format!("{base}.{ext}"), 1));
                }
                for (candidate, scale) in &attempts {
                    match provider.get(candidate) {
                        None => trace.push(TraceEntry {
                            provider: provider.name().to_string(),
                            candidate: candidate.clone(),
                            status: LookupStatus::Missing,
                            reason: "not present in provider".to_string(),
                        }),
                        Some(bytes) => match self.decode_candidate(provider, candidate, bytes) {
                            DecodeOutcome::Ok(decoded) if decoded.all_alpha_zero => {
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
                            DecodeOutcome::Ok(_) => {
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
                            DecodeOutcome::Err(reason) => {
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
                        },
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

    /// Resolves a texture and returns its decoded RGBA pixels (served from
    /// the bounded decode cache on warm lookups). Renderers upload the
    /// pixels into the GPU texture cache keyed by `TextureHandle`.
    pub fn resolve_texture_pixels(&self, id: &AssetId) -> DecodedTexture {
        let lookup = self.resolve_texture(id);
        let image = if matches!(
            lookup.status,
            LookupStatus::Found | LookupStatus::PresentTransparent
        ) {
            let candidate = lookup.candidate.clone().unwrap_or_default();
            let provider_name = lookup.provider.clone().unwrap_or_default();
            let provider = self
                .providers
                .iter()
                .map(ProviderSlot::as_provider)
                .find(|p| p.name() == provider_name);
            match provider.and_then(|p| p.get(&candidate).map(|b| (p, b))) {
                Some((provider, bytes)) => match self.decode_candidate(provider, &candidate, bytes)
                {
                    DecodeOutcome::Ok(img) => Some(img),
                    DecodeOutcome::Err(_) => None,
                },
                None => None,
            }
        } else {
            None
        };
        DecodedTexture { lookup, image }
    }

    fn frame_duration_for(&self, info: &AssetInfo, frame_count: usize, is_static: bool) -> u64 {
        match info.timing {
            TimingClass::ConfigRate => {
                if self.animation_framerate > 0 {
                    1_000_000_000u64 / self.animation_framerate as u64
                } else if !is_static && frame_count > 0 {
                    // Wiki/reference non-positive semantics: all frames in
                    // one second (GAP-P07).
                    1_000_000_000u64 / frame_count as u64
                } else {
                    1_000_000_000u64 / DEFAULT_ANIMATION_FPS as u64
                }
            }
            TimingClass::FixedFps(fps) => 1_000_000_000u64 / u64::from(fps.max(1)),
            TimingClass::ManiaJudgement => 1_000_000_000u64 / 20,
            TimingClass::HoldBody30ms => 30_000_000,
            TimingClass::ColumnLight => 1_000_000_000u64 / u64::from(self.light_fps.max(1) as u32),
            TimingClass::VelocityScaled => 1_000_000_000u64 / DEFAULT_ANIMATION_FPS as u64,
            TimingClass::PippidonBpm => 1_000_000_000u64 / DEFAULT_ANIMATION_FPS as u64,
            TimingClass::Default => {
                if self.animation_framerate > 0 {
                    1_000_000_000u64 / self.animation_framerate as u64
                } else {
                    1_000_000_000u64 / DEFAULT_ANIMATION_FPS as u64
                }
            }
        }
    }

    /// Resolves an animation atomically per provider with caching.
    pub fn resolve_animation(&self, id: &AssetId) -> AnimationLookup {
        let key = self.animation_key(id);
        if let Some(hit) = self.lock_caches().animation_get(&key) {
            return hit;
        }
        let out = self.resolve_animation_uncached(id);
        self.lock_caches().animation_insert(key, out.clone());
        out
    }

    fn resolve_animation_uncached(&self, id: &AssetId) -> AnimationLookup {
        let info = self.info_for(id);
        if !self.active_for_version(&info) {
            return AnimationLookup {
                status: LookupStatus::Missing,
                provider: None,
                frames: Vec::new(),
                frame_duration_ns: self.frame_duration_for(&info, 0, true),
                trace: vec![TraceEntry {
                    provider: "<version-gate>".to_string(),
                    candidate: id.name.clone(),
                    status: LookupStatus::Missing,
                    reason: format!(
                        "element unavailable for resolved skin version {}",
                        self.skin_version.as_str()
                    ),
                }],
                warnings: Vec::new(),
                looped: info.looped,
                timing_class: info.timing,
                scale_denominator: 1,
            };
        }
        if !info.animatable {
            let tex = self.resolve_texture_uncached(id);
            let is_static = tex.status != LookupStatus::Found
                || tex
                    .candidate
                    .as_deref()
                    .map(|c| !c.contains(&format!("{}0", info.frame_separator)))
                    .unwrap_or(true);
            return AnimationLookup {
                status: tex.status,
                provider: tex.provider,
                frames: tex.candidate.into_iter().collect(),
                frame_duration_ns: self.frame_duration_for(&info, 1, is_static),
                trace: tex.trace,
                warnings: tex.warnings,
                looped: info.looped,
                timing_class: info.timing,
                scale_denominator: tex.scale_denominator,
            };
        }

        let sep = info.frame_separator.as_str();
        let mut trace = Vec::new();
        let mut warnings = Vec::new();
        let formats: Vec<&str> = if info.formats.is_empty() {
            vec!["png"]
        } else {
            info.formats.iter().map(String::as_str).collect()
        };

        for provider in &self.providers {
            let provider = provider.as_provider();
            for base in &info.candidates {
                let base = strip_at2x(base);
                let hd_allowed = self.policy == ResolutionPolicy::HighResolution
                    && provider.allows_high_resolution();
                let mut attempts: Vec<(String, bool, SelectionKind)> = Vec::new();
                for ext in &formats {
                    if hd_allowed {
                        attempts.push((
                            format!("{base}{sep}0@2x.{ext}"),
                            true,
                            SelectionKind::Frames,
                        ));
                    }
                    attempts.push((format!("{base}{sep}0.{ext}"), false, SelectionKind::Frames));
                    if hd_allowed {
                        attempts.push((format!("{base}@2x.{ext}"), true, SelectionKind::Static));
                    }
                    attempts.push((format!("{base}.{ext}"), false, SelectionKind::Static));
                }

                let mut selected: Option<(String, bool, SelectionKind)> = None;
                for (candidate, is_hd, kind) in &attempts {
                    match provider.get(candidate) {
                        None => trace.push(TraceEntry {
                            provider: provider.name().to_string(),
                            candidate: candidate.clone(),
                            status: LookupStatus::Missing,
                            reason: "not present in provider".to_string(),
                        }),
                        Some(bytes) => match self.decode_candidate(provider, candidate, bytes) {
                            DecodeOutcome::Ok(decoded) if decoded.all_alpha_zero => {
                                trace.push(TraceEntry {
                                    provider: provider.name().to_string(),
                                    candidate: candidate.clone(),
                                    status: LookupStatus::PresentTransparent,
                                    reason:
                                        "frame-0/static asset fully transparent; fallback stopped"
                                            .to_string(),
                                });
                                return AnimationLookup {
                                    status: LookupStatus::PresentTransparent,
                                    provider: Some(provider.name().to_string()),
                                    frames: Vec::new(),
                                    frame_duration_ns: self.frame_duration_for(&info, 0, false),
                                    trace,
                                    warnings,
                                    looped: info.looped,
                                    timing_class: info.timing,
                                    scale_denominator: if *is_hd { 2 } else { 1 },
                                };
                            }
                            DecodeOutcome::Ok(_) => {
                                trace.push(TraceEntry {
                                    provider: provider.name().to_string(),
                                    candidate: candidate.clone(),
                                    status: LookupStatus::Found,
                                    reason: "provider selected for animation".to_string(),
                                });
                                selected = Some((candidate.clone(), *is_hd, *kind));
                                break;
                            }
                            DecodeOutcome::Err(reason) => {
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
                        },
                    }
                }

                let Some((selected_candidate, selected_hd, selection_kind)) = selected else {
                    continue;
                };
                let selected_ext = selected_candidate
                    .rsplit_once('.')
                    .map(|(_, e)| e)
                    .unwrap_or("png");

                match selection_kind {
                    SelectionKind::Static => {
                        return AnimationLookup {
                            status: LookupStatus::Found,
                            provider: Some(provider.name().to_string()),
                            frames: vec![selected_candidate],
                            frame_duration_ns: self.frame_duration_for(&info, 1, true),
                            trace,
                            warnings,
                            looped: info.looped,
                            timing_class: info.timing,
                            scale_denominator: if selected_hd { 2 } else { 1 },
                        };
                    }
                    SelectionKind::Frames => {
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
                            let candidate =
                                format!("{base}{sep}{frame_index}{hd_marker}.{selected_ext}");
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
                                    for probe in frame_index + 1..=frame_index + GAP_PROBE_FRAMES {
                                        let probe_cand =
                                            format!("{base}{sep}{probe}{hd_marker}.{selected_ext}");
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
                                    match self.decode_candidate(provider, &candidate, bytes) {
                                        DecodeOutcome::Ok(decoded) if decoded.all_alpha_zero => {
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
                                        DecodeOutcome::Ok(_) => {
                                            trace.push(TraceEntry {
                                                provider: provider.name().to_string(),
                                                candidate: candidate.clone(),
                                                status: LookupStatus::Found,
                                                reason: format!("frame {frame_index}"),
                                            });
                                            frames.push(candidate);
                                            frame_index += 1;
                                        }
                                        DecodeOutcome::Err(reason) => {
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
                            frames: frames.clone(),
                            frame_duration_ns: self.frame_duration_for(
                                &info,
                                frames.len(),
                                frames.is_empty(),
                            ),
                            trace,
                            warnings,
                            looped: info.looped,
                            timing_class: info.timing,
                            scale_denominator: if selected_hd { 2 } else { 1 },
                        };
                    }
                }
            }
        }
        AnimationLookup {
            status: LookupStatus::Missing,
            provider: None,
            frames: Vec::new(),
            frame_duration_ns: self.frame_duration_for(&info, 0, true),
            trace,
            warnings,
            looped: info.looped,
            timing_class: info.timing,
            scale_denominator: 1,
        }
    }

    /// Resolves a hitsound sample through the chain in candidate order
    /// (bank-qualified then universal, wav/mp3/ogg per name).
    pub fn resolve_sample(&self, req: &SampleRequest) -> SampleLookup {
        self.resolve_sample_with_options(req, SampleLookupOptions::default())
    }

    /// Resolves a sample with reference-profile taiko/`Gameplay/` options.
    pub fn resolve_sample_with_options(
        &self,
        req: &SampleRequest,
        options: SampleLookupOptions,
    ) -> SampleLookup {
        let mut candidates = registry::sample_candidates_with_options(req, options);
        // Custom-bank filtering (reference): when a custom bank index is
        // requested, candidates that do not carry that suffix are excluded.
        if let Some(n) = req.custom_bank {
            let suffix = format!("{}{}", req.suffix, n);
            candidates = registry::filter_custom_bank_candidates(candidates, &suffix);
        }
        let looped = req.kind.is_looped();
        self.resolve_sample_candidates(&format!("kind:{}", req.kind.as_str()), &candidates, looped)
    }

    /// Resolves a concrete named sound file from the 107-entry catalog
    /// (`wav → mp3 → ogg`).
    pub fn resolve_sample_file(&self, logical_name: &str) -> SampleLookup {
        let candidates = registry::sound_candidates(logical_name);
        let looped = registry::lookup(
            nagoya_domain::Ruleset::Osu,
            registry::Category::Sound,
            logical_name,
        )
        .map(|i| i.looped)
        .unwrap_or(false);
        self.resolve_sample_candidates(&format!("file:{logical_name}"), &candidates, looped)
    }

    fn resolve_sample_candidates(
        &self,
        tag: &str,
        candidates: &[String],
        looped: bool,
    ) -> SampleLookup {
        let key = self.sample_key(tag, candidates, looped);
        if let Some(hit) = self.lock_caches().sample_get(&key) {
            return hit;
        }
        let mut trace = Vec::new();
        let mut warnings = Vec::new();
        for provider in &self.providers {
            let provider = provider.as_provider();
            for candidate in candidates {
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
                        let result = SampleLookup {
                            status: LookupStatus::Found,
                            provider: Some(provider.name().to_string()),
                            candidate: Some(candidate.clone()),
                            looped,
                            trace,
                            warnings,
                        };
                        self.lock_caches().sample_insert(key, result.clone());
                        return result;
                    }
                }
            }
        }
        let result = SampleLookup {
            status: LookupStatus::Missing,
            provider: None,
            candidate: None,
            looped,
            trace,
            warnings,
        };
        self.lock_caches().sample_insert(key, result.clone());
        result
    }

    /// Deterministic spinner style selection across the chain: presence of
    /// `spinner-background` forces the old family; otherwise
    /// `spinner-top` selects the new family (catalog §3.5, GAP-R15).
    pub fn spinner_style(&self) -> SpinnerStyle {
        let has = |name: &str| -> bool {
            self.providers.iter().any(|p| {
                let p = p.as_provider();
                p.get(&format!("{name}.png")).is_some()
                    || p.get(&format!("{name}@2x.png")).is_some()
                    || p.get(&format!("{name}.jpg")).is_some()
                    || p.get(&format!("{name}@2x.jpg")).is_some()
            })
        };
        if has("spinner-background") {
            SpinnerStyle::Old
        } else if has("spinner-top") {
            SpinnerStyle::New
        } else {
            SpinnerStyle::Default
        }
    }

    /// Selects the combo color for a 0-based combo index.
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
        // Config-rate element with non-positive framerate: all 3 frames
        // play in one second (GAP-P07).
        assert_eq!(out.frame_duration_ns, 1_000_000_000 / 3);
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

        // Non-positive rates: config-rate animation plays all frames in
        // one second (2 frames -> 500 ms/frame, GAP-P07).
        config.general.animation_framerate = -1;
        resolver.apply_config(&config);
        let out = resolver.resolve_animation(&anim_id());
        assert_eq!(out.frame_duration_ns, 500_000_000);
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
