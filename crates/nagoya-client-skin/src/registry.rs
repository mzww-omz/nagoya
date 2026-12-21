//! Independent logical-asset registry and filename mapper.
//!
//! Specification: `docs/research/client/skinning.md` §3 (asset naming and
//! lookup, §3.2 namespaces), §6.1 (sample banks and extension order) and
//! `docs/research/client/skin-resource-catalog.md` (full public catalog:
//! 47 osu!, 32 osu!taiko, 18 osu!catch, 33 osu!mania, 161 Interface and
//! 107 concrete sound filenames + 3 templates).
//!
//! The registry maps a logical [`AssetId`] to ordered filename candidates
//! so renderers never construct arbitrary filesystem paths (skinning.md
//! §3.1). Every element carries independent metadata: origin/anchor,
//! blend mode, animation timing class and loop flag, supported format list,
//! version range, suggested SD size and beatmap-skinnability. Metadata is
//! [DOCUMENTED]/[REFERENCE] guidance, not a stable-behavior claim.
//!
//! Version gates from the reference (§2 of the catalog) are exposed through
//! [`VersionGates`] and [`AssetInfo::available_in`]; the latter checks the
//! per-element version range and the former carries behavioral gates that
//! are not represented as simple element availability.

use nagoya_domain::Ruleset;

use crate::config::SkinVersion;

mod catalog {
    include!("catalog_data.rs");
}

/// The asset category of a logical asset id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Category {
    /// In-gameplay elements (circles, sliders, spinners, judgement…).
    Gameplay,
    /// Interface/HUD elements (pause overlay, score bar…).
    Interface,
    /// Sound samples.
    Sound,
    /// Font/number textures (`default-0`…`default-9`, `score-0`…).
    Font,
}

/// Anchor/origin semantics of an element ([DOCUMENTED], catalog §4–§5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Origin {
    /// Centered on the authored coordinate.
    Centre,
    /// Top-left anchored.
    TopLeft,
    /// Top-right anchored.
    TopRight,
    /// Bottom-left anchored.
    BottomLeft,
    /// Bottom-right anchored.
    BottomRight,
    /// Top edge anchored, horizontally centered.
    Top,
    /// Bottom edge anchored, horizontally centered.
    Bottom,
    /// Left edge anchored, vertically centered.
    Left,
    /// Right edge anchored, vertically centered.
    Right,
}

/// Documented blend mode of an element.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BlendMode {
    /// Straight alpha blending.
    Normal,
    /// Multiplicative blending.
    Multiplicative,
    /// Additive blending.
    Additive,
}

/// Per-element animation timing class (catalog §4–§5; GAP-R05/R22).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TimingClass {
    /// Default 60 FPS fixed (or renderer-default) sequence.
    Default,
    /// Frame rate follows `[General] AnimationFramerate` when positive;
    /// non-positive uses the element's documented fallback.
    ConfigRate,
    /// Fixed frames-per-second sequence (e.g. 60 FPS judgement bursts).
    FixedFps(u32),
    /// Mania judgement: 20 FPS reference timing.
    ManiaJudgement,
    /// Hold-note body: 30 ms per frame.
    HoldBody30ms,
    /// Pippidon: BPM-dependent/state-driven sequence.
    PippidonBpm,
    /// Slider ball: velocity-scaled frame delay.
    VelocityScaled,
    /// Column lighting: `[Mania] LightFramePerSecond` (<= 0 → 24).
    ColumnLight,
}

/// Internal ruleset tag for generated catalog rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum RulesetTag {
    /// osu!standard.
    Osu,
    /// osu!taiko.
    Taiko,
    /// osu!catch.
    Catch,
    /// osu!mania.
    Mania,
}

impl RulesetTag {
    fn to_ruleset(self) -> Ruleset {
        match self {
            RulesetTag::Osu => Ruleset::Osu,
            RulesetTag::Taiko => Ruleset::Taiko,
            RulesetTag::Catch => Ruleset::Catch,
            RulesetTag::Mania => Ruleset::Mania,
        }
    }
}

/// Internal category tag for generated catalog rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum CategoryTag {
    /// Gameplay elements.
    Gameplay,
    /// Interface elements.
    Interface,
    /// Sound files.
    Sound,
}

impl CategoryTag {
    fn to_category(self) -> Category {
        match self {
            CategoryTag::Gameplay => Category::Gameplay,
            CategoryTag::Interface => Category::Interface,
            CategoryTag::Sound => Category::Sound,
        }
    }
}

/// One generated catalog row (used by the generated `catalog_data.rs`).
pub(crate) struct CatalogDef {
    pub(crate) ruleset: RulesetTag,
    pub(crate) category: CategoryTag,
    pub(crate) name: &'static str,
    pub(crate) animatable: bool,
    pub(crate) separator: &'static str,
    pub(crate) looped: bool,
    pub(crate) beatmap_skinnable: bool,
    pub(crate) optional: bool,
    pub(crate) blend: BlendMode,
    pub(crate) origin: Origin,
    pub(crate) timing: TimingClass,
    pub(crate) formats: &'static [&'static str],
    pub(crate) version_min: u32,
    pub(crate) version_max: u32,
    pub(crate) suggested_size: Option<(u32, u32)>,
    pub(crate) group: &'static str,
}

/// A logical asset request. Renderers resolve through this id, never
/// through raw paths ([PROPOSED] skinning.md §3.1).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AssetId {
    /// The ruleset the asset belongs to.
    pub ruleset: Ruleset,
    /// The asset category.
    pub category: Category,
    /// The logical name, e.g. `hitcircle` or `normal-hitnormal`.
    pub name: String,
    /// An optional variant (animation frame, column, grade).
    pub variant: Option<String>,
}

impl AssetId {
    /// Creates an id without a variant.
    pub fn new(ruleset: Ruleset, category: Category, name: &str) -> Self {
        Self {
            ruleset,
            category,
            name: name.to_string(),
            variant: None,
        }
    }
}

/// Registry metadata for one logical asset ([PROPOSED] skinning.md §3.2:
/// each entry records candidates, animatability, separator, optionality,
/// fallback group, plus the catalog metadata: origin, blend, timing class,
/// loop flag, formats, version range, suggested size and BMS).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetInfo {
    /// The logical id this info describes.
    pub id: AssetId,
    /// Ordered logical base-name candidates (no extension, no `@2x`).
    /// The resolver tries them in order, per provider.
    pub candidates: Vec<String>,
    /// Whether the element supports numbered animation frames.
    pub animatable: bool,
    /// The frame separator used between the base name and the frame
    /// index (commonly `-`; `sliderb` and pippidon use `""`).
    pub frame_separator: String,
    /// Whether the element is optional (may resolve to a documented
    /// no-op); required elements fail loudly in validation.
    pub optional: bool,
    /// The fallback group name used by validation reports.
    pub fallback_group: String,
    /// Documented origin/anchor.
    pub origin: Origin,
    /// Documented blend mode.
    pub blend: BlendMode,
    /// Documented animation timing class.
    pub timing: TimingClass,
    /// Whether the animation sequence loops as documented.
    pub looped: bool,
    /// Whether a beatmap-local skin may provide this element.
    pub beatmap_skinnable: bool,
    /// Supported file extensions in preference order.
    pub formats: Vec<String>,
    /// Minimum supported skin version for this element.
    pub version_min: SkinVersion,
    /// Maximum supported skin version for this element.
    pub version_max: SkinVersion,
    /// Suggested SD pixel size (width, height), when documented.
    pub suggested_size: Option<(u32, u32)>,
}

impl AssetInfo {
    /// Whether the element is available for the given resolved skin version.
    /// Elements outside their version range are treated as absent by the
    /// resolver ([OBSERVED-REF] version gates; catalog §2).
    pub fn available_in(&self, version: SkinVersion) -> bool {
        version >= self.version_min && version <= self.version_max
    }
}

/// Behavioral version gates from the reference (catalog §3.7; eight gates).
///
/// These are documented reference-profile behaviors; a compatibility profile
/// applies them explicitly rather than silently blending across versions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VersionGates {
    /// Skin version the gates are evaluated for.
    pub version: SkinVersion,
    /// `sliderpoint10`/`sliderpoint30` lookups are used only below 2.0.
    pub old_slider_point: bool,
    /// Hit-circle number fade timing differs above 1.0.
    pub hit_circle_number_fade: bool,
    /// Reverse-arrow rotation applies at or below 1.0.
    pub reverse_arrow_rotates: bool,
    /// Ranking-screen new layout applies above 1.0.
    pub ranking_new_layout: bool,
    /// New-style catcher applies at 2.3 and above (old `fruit-ryuuta` below).
    pub catch_new_catcher: bool,
    /// Taiko drum layout uses the 2.1+ arrangement at 2.1 and above.
    pub taiko_new_drum_layout: bool,
    /// Mania right column separator line applies at 2.4 and above.
    pub mania_right_column_line: bool,
    /// Mania default note-body style: Stretch below 2.5, RepeatBottom at 2.5+.
    pub mania_repeat_bottom_default: bool,
    /// Mania explosion scale default: forced 1 below 2.5.
    pub mania_explosion_scale_forced: bool,
    /// Pippidon/mania old-style catcher etc. gates are element-level via
    /// [`AssetInfo::available_in`].
    pub mania_stage_customisation: bool,
}

impl VersionGates {
    /// Evaluates every documented gate for `version`.
    pub fn for_version(version: SkinVersion) -> Self {
        Self {
            version,
            old_slider_point: version < SkinVersion::V2_0,
            hit_circle_number_fade: version > SkinVersion::V1_0,
            reverse_arrow_rotates: version <= SkinVersion::V1_0,
            ranking_new_layout: version > SkinVersion::V1_0,
            catch_new_catcher: version >= SkinVersion::V2_3,
            taiko_new_drum_layout: version >= SkinVersion::V2_1,
            mania_right_column_line: version >= SkinVersion::V2_4,
            mania_repeat_bottom_default: version >= SkinVersion::V2_5,
            mania_explosion_scale_forced: version < SkinVersion::V2_5,
            mania_stage_customisation: version >= SkinVersion::V2_5,
        }
    }
}

fn version_from_ordinal(ordinal: u32) -> SkinVersion {
    match ordinal {
        10 => SkinVersion::V1_0,
        20 => SkinVersion::V2_0,
        21 => SkinVersion::V2_1,
        22 => SkinVersion::V2_2,
        23 => SkinVersion::V2_3,
        24 => SkinVersion::V2_4,
        25 => SkinVersion::V2_5,
        26 => SkinVersion::V2_6,
        _ => SkinVersion::V2_7,
    }
}

fn ruleset_matches(a: Ruleset, b: Ruleset) -> bool {
    a == b
}

fn candidates_for(name: &str) -> Vec<String> {
    match name {
        // Documented alternate candidate order (sliderb before sliderb-nd).
        "sliderb" => vec!["sliderb".to_string(), "sliderb-nd".to_string()],
        _ => vec![name.to_string()],
    }
}

fn info_from_def(d: &CatalogDef) -> AssetInfo {
    let category = d.category.to_category();
    let ruleset = d.ruleset.to_ruleset();
    AssetInfo {
        id: AssetId::new(ruleset, category, d.name),
        candidates: candidates_for(d.name),
        animatable: d.animatable,
        frame_separator: d.separator.to_string(),
        optional: d.optional,
        fallback_group: d.group.to_string(),
        origin: d.origin,
        blend: d.blend,
        timing: d.timing,
        looped: d.looped,
        beatmap_skinnable: d.beatmap_skinnable,
        formats: d.formats.iter().map(|s| s.to_string()).collect(),
        version_min: version_from_ordinal(d.version_min),
        version_max: version_from_ordinal(d.version_max),
        suggested_size: d.suggested_size,
    }
}

/// Fallback metadata for logical names outside the catalog: conventional
/// filename resolution still applies (registry is a floor, not a gate).
pub(crate) fn fallback_asset_info(id: &AssetId) -> AssetInfo {
    AssetInfo {
        id: id.clone(),
        candidates: vec![id.name.clone()],
        animatable: false,
        frame_separator: "-".to_string(),
        optional: true,
        fallback_group: String::new(),
        origin: Origin::Centre,
        blend: BlendMode::Normal,
        timing: TimingClass::Default,
        looped: false,
        beatmap_skinnable: true,
        formats: vec!["png".to_string()],
        version_min: SkinVersion::V1_0,
        version_max: SkinVersion::LATEST,
        suggested_size: None,
    }
}

/// Number-font prefixes handled programmatically (`default-0`…,
/// `score-0`…; [DOCUMENTED] wiki `[Fonts]` prefixes).
const FONT_PREFIXES: &[&str] = &["default", "score"];

fn font_number_info(ruleset: Ruleset, prefix: &str, digit: u8) -> AssetInfo {
    let name = format!("{prefix}-{}", digit as char);
    AssetInfo {
        id: AssetId::new(ruleset, Category::Font, &name),
        candidates: vec![name],
        animatable: false,
        frame_separator: "-".to_string(),
        optional: false,
        fallback_group: "font-numbers".to_string(),
        origin: Origin::Centre,
        blend: BlendMode::Normal,
        timing: TimingClass::Default,
        looped: false,
        beatmap_skinnable: true,
        formats: vec!["png".to_string()],
        version_min: SkinVersion::V1_0,
        version_max: SkinVersion::LATEST,
        suggested_size: None,
    }
}

/// Looks up registry metadata by (ruleset, category, logical name).
///
/// Returns `None` for names outside the registry; the resolver falls back to
/// a default single-candidate info for such names so that conventional
/// filenames still resolve (skinning.md §3.1 — the registry is a floor, not
/// a gate).
pub fn lookup(ruleset: Ruleset, category: Category, name: &str) -> Option<AssetInfo> {
    for d in catalog::CATALOG {
        if !ruleset_matches(d.ruleset.to_ruleset(), ruleset) {
            continue;
        }
        if d.category.to_category() != category || d.name != name {
            continue;
        }
        return Some(info_from_def(d));
    }
    // Shared judgement bursts live in the Interface catalog but are
    // requested through the osu! gameplay namespace by gameplay renderers.
    if category == Category::Gameplay && ruleset == Ruleset::Osu {
        if matches!(
            name,
            "hit0" | "hit50" | "hit100" | "hit100k" | "hit300" | "hit300g" | "hit300k"
        ) {
            if let Some(mut info) = lookup(ruleset, Category::Interface, name) {
                info.id = AssetId::new(ruleset, Category::Gameplay, name);
                return Some(info);
            }
        }
    }
    if category == Category::Font {
        for prefix in FONT_PREFIXES {
            if let Some(rest) = name.strip_prefix(*prefix).and_then(|r| r.strip_prefix('-')) {
                if rest.len() == 1 && rest.as_bytes()[0].is_ascii_digit() {
                    return Some(font_number_info(ruleset, prefix, rest.as_bytes()[0]));
                }
            }
        }
    }
    None
}

/// Returns every registry entry, including the programmatic number-font
/// entries. Used by the default skin to guarantee fallback completeness
/// and by validation audits.
pub fn iter_assets() -> Vec<AssetInfo> {
    let mut out: Vec<AssetInfo> = catalog::CATALOG.iter().map(info_from_def).collect();
    for ruleset in Ruleset::ALL {
        for prefix in FONT_PREFIXES {
            for digit in b'0'..=b'9' {
                out.push(font_number_info(ruleset, prefix, digit));
            }
        }
    }
    out
}

/// Number of generated catalog rows (public catalog coverage audit).
pub fn catalog_len() -> usize {
    catalog::CATALOG.len()
}

/// Iterates the concrete sound catalog entries (logical stems, 107 entries).
pub fn sound_catalog() -> Vec<AssetInfo> {
    catalog::CATALOG
        .iter()
        .filter(|d| d.category == CategoryTag::Sound)
        .map(info_from_def)
        .collect()
}

/// Maps a concrete sound logical stem to its ordered filename candidates
/// (wav → mp3 → ogg; [DOCUMENTED] FAQ §9.4, [REFERENCE] `Skin.RecycleSamples`).
pub fn sound_candidates(name: &str) -> Vec<String> {
    SAMPLE_EXTENSIONS
        .iter()
        .map(|ext| format!("{name}.{ext}"))
        .collect()
}

/// A hitsound bank ([DOCUMENTED] wiki `Skinning/Sounds`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SampleBank {
    /// The `normal` bank.
    Normal,
    /// The `soft` bank.
    Soft,
    /// The `drum` bank.
    Drum,
}

impl SampleBank {
    /// The filename bank prefix.
    pub fn as_str(self) -> &'static str {
        match self {
            SampleBank::Normal => "normal",
            SampleBank::Soft => "soft",
            SampleBank::Drum => "drum",
        }
    }

    /// The deterministic numeric bank id used by the synthesized PCM
    /// fixture formula (skinning.md §13.2).
    pub fn formula_id(self) -> u8 {
        match self {
            SampleBank::Normal => 0,
            SampleBank::Soft => 1,
            SampleBank::Drum => 2,
        }
    }

    /// All banks in canonical order.
    pub const ALL: [SampleBank; 3] = [SampleBank::Normal, SampleBank::Soft, SampleBank::Drum];
}

/// A hitsound sample kind ([DOCUMENTED] wiki `Skinning/Sounds`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SampleKind {
    /// `hitnormal`.
    HitNormal,
    /// `hitclap`.
    HitClap,
    /// `hitfinish`.
    HitFinish,
    /// `hitwhistle`.
    HitWhistle,
    /// `slidertick`.
    SliderTick,
    /// `sliderslide` (looping).
    SliderSlide,
    /// `sliderwhistle` (looping).
    SliderWhistle,
}

impl SampleKind {
    /// The filename kind stem.
    pub fn as_str(self) -> &'static str {
        match self {
            SampleKind::HitNormal => "hitnormal",
            SampleKind::HitClap => "hitclap",
            SampleKind::HitFinish => "hitfinish",
            SampleKind::HitWhistle => "hitwhistle",
            SampleKind::SliderTick => "slidertick",
            SampleKind::SliderSlide => "sliderslide",
            SampleKind::SliderWhistle => "sliderwhistle",
        }
    }

    /// The deterministic numeric kind id used by the synthesized PCM
    /// fixture formula (skinning.md §13.2).
    pub fn formula_id(self) -> u8 {
        match self {
            SampleKind::HitNormal => 0,
            SampleKind::HitClap => 1,
            SampleKind::HitFinish => 2,
            SampleKind::HitWhistle => 3,
            SampleKind::SliderTick => 4,
            SampleKind::SliderSlide => 5,
            SampleKind::SliderWhistle => 6,
        }
    }

    /// Whether this kind is a looping sample ([DOCUMENTED] wiki:
    /// slider slide/whistle are looping).
    pub fn is_looped(self) -> bool {
        matches!(self, SampleKind::SliderSlide | SampleKind::SliderWhistle)
    }

    /// All kinds in canonical order.
    pub const ALL: [SampleKind; 7] = [
        SampleKind::HitNormal,
        SampleKind::HitClap,
        SampleKind::HitFinish,
        SampleKind::HitWhistle,
        SampleKind::SliderTick,
        SampleKind::SliderSlide,
        SampleKind::SliderWhistle,
    ];
}

/// A hitsound resolution request ([PROPOSED] skinning.md §6.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SampleRequest {
    /// The requested sample bank.
    pub bank: SampleBank,
    /// The requested sample kind.
    pub kind: SampleKind,
    /// An optional custom sample-bank index; when set, the index is
    /// appended to the suffix for candidate names (reference-profile
    /// approximation; OPEN-07).
    pub custom_bank: Option<u32>,
    /// An additional filename suffix (e.g. beatmap sample set suffix).
    pub suffix: String,
}

/// The public sample filename extension order ([DOCUMENTED] wiki FAQ
/// §Sound format hierarchy: `.wav`, `.mp3`, `.ogg`).
pub const SAMPLE_EXTENSIONS: [&str; 3] = ["wav", "mp3", "ogg"];

/// Optional lookup context for ruleset-specific sample rules (GAP-R07).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SampleLookupOptions {
    /// Prepend `taiko-` after the last `/` of every candidate (taiko rule).
    pub taiko_prefix: bool,
    /// Expand candidates with a `Gameplay/` prefix and basename fallback
    /// (reference profile).
    pub gameplay_prefix: bool,
}

/// Maps a sample request to ordered filename candidates.
///
/// Order ([OBSERVED-REF] ppy/osu `LegacySkin.getLegacyLookupNames` /
/// `getFallbackSampleNames`):
///
/// ```text
/// {bank}-{kind}{suffix}.wav, {bank}-{kind}{suffix}.mp3, {bank}-{kind}{suffix}.ogg,
/// {kind}{suffix}.wav,        {kind}{suffix}.mp3,        {kind}{suffix}.ogg
/// ```
///
/// A custom-bank request only matches candidates carrying the custom
/// index in the suffix, so it cannot accidentally pick an unrelated
/// bank's sample (skinning.md §6.1).
pub fn sample_candidates(req: &SampleRequest) -> Vec<String> {
    sample_candidates_with_options(req, SampleLookupOptions::default())
}

/// Extended candidate generation with taiko-prefix and `Gameplay/`
/// prefix/basename fallback ([REFERENCE] catalog §6.6; GAP-R07).
pub fn sample_candidates_with_options(
    req: &SampleRequest,
    opts: SampleLookupOptions,
) -> Vec<String> {
    let suffix = match req.custom_bank {
        Some(n) => format!("{}{}", req.suffix, n),
        None => req.suffix.clone(),
    };
    let banked = format!("{}-{}{}", req.bank.as_str(), req.kind.as_str(), suffix);
    let universal = format!("{}{}", req.kind.as_str(), suffix);
    let bases = [banked, universal];
    let mut out: Vec<String> = Vec::new();
    let mut push_unique = |s: String| {
        if !out.contains(&s) {
            out.push(s);
        }
    };
    for base in bases {
        let prefixed: Vec<String> = if opts.gameplay_prefix {
            vec![format!("Gameplay/{base}"), base.clone()]
        } else {
            vec![base.clone()]
        };
        for name in prefixed {
            for ext in SAMPLE_EXTENSIONS {
                // taiko inserts `taiko-` after the last `/`.
                let with_taiko = if opts.taiko_prefix {
                    match name.rsplit_once('/') {
                        Some((dir, last)) => format!("{dir}/taiko-{last}.{ext}"),
                        None => format!("taiko-{name}.{ext}"),
                    }
                } else {
                    format!("{name}.{ext}")
                };
                push_unique(with_taiko);
                push_unique(format!("{name}.{ext}"));
            }
        }
    }
    out
}

/// Filters candidates for custom sample banks: with a custom suffix a
/// candidate must end with that suffix (before extension); otherwise the
/// plain non-suffix candidate is kept. [REFERENCE] `LegacySkin.GetSample`.
pub fn filter_custom_bank_candidates(candidates: Vec<String>, suffix: &str) -> Vec<String> {
    if suffix.is_empty() {
        return candidates;
    }
    candidates
        .into_iter()
        .filter(|c| {
            let stem = c.rsplit_once('.').map(|(s, _)| s).unwrap_or(c.as_str());
            stem.ends_with(suffix)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_representative_assets() {
        let info = lookup(Ruleset::Osu, Category::Gameplay, "hitcircle").unwrap();
        assert_eq!(info.candidates, vec!["hitcircle".to_string()]);
        assert!(!info.animatable);
        assert!(!info.optional);
        assert_eq!(info.origin, Origin::Centre);
        assert_eq!(info.blend, BlendMode::Multiplicative);
        assert_eq!(info.suggested_size, Some((118, 118)));

        let info = lookup(Ruleset::Osu, Category::Gameplay, "sliderb").unwrap();
        assert_eq!(
            info.candidates,
            vec!["sliderb".to_string(), "sliderb-nd".to_string()]
        );
        assert!(info.animatable);
        assert_eq!(info.frame_separator, "");
        assert_eq!(info.timing, TimingClass::VelocityScaled);

        let info = lookup(Ruleset::Osu, Category::Gameplay, "hit300").unwrap();
        assert!(info.animatable);
        assert_eq!(info.frame_separator, "-");
        assert_eq!(info.timing, TimingClass::FixedFps(60));

        assert!(lookup(Ruleset::Osu, Category::Gameplay, "hitcircle").is_some());
        assert!(lookup(Ruleset::Taiko, Category::Gameplay, "hitcircle").is_none());
        assert!(lookup(Ruleset::Osu, Category::Interface, "hitcircle").is_none());
        assert!(lookup(Ruleset::Osu, Category::Gameplay, "no-such-asset").is_none());
    }

    #[test]
    fn catalog_coverage_counts() {
        // Catalog ground truth: 47/32/18/33 gameplay + 161 Interface + 107 sounds.
        assert_eq!(catalog_len(), 47 + 32 + 18 + 33 + 161 + 107);
        let counts = |ruleset: Ruleset, category: Category| {
            catalog::CATALOG
                .iter()
                .filter(|d| {
                    d.ruleset.to_ruleset() == ruleset && d.category.to_category() == category
                })
                .count()
        };
        assert_eq!(counts(Ruleset::Osu, Category::Gameplay), 47);
        assert_eq!(counts(Ruleset::Taiko, Category::Gameplay), 32);
        assert_eq!(counts(Ruleset::Catch, Category::Gameplay), 18);
        assert_eq!(counts(Ruleset::Mania, Category::Gameplay), 33);
        assert_eq!(counts(Ruleset::Osu, Category::Interface), 161);
        assert_eq!(counts(Ruleset::Osu, Category::Sound), 107);

        // Public catalog defects fixed: pippidon/catcher names, cursor family,
        // no undocumented hyperdash.png element.
        assert!(lookup(Ruleset::Taiko, Category::Gameplay, "pippidonidle").is_some());
        assert!(lookup(Ruleset::Taiko, Category::Gameplay, "pippidon-idle").is_none());
        assert_eq!(
            lookup(Ruleset::Taiko, Category::Gameplay, "pippidonidle")
                .unwrap()
                .frame_separator,
            ""
        );
        assert!(lookup(Ruleset::Catch, Category::Gameplay, "fruit-catcher-idle").is_some());
        assert!(lookup(Ruleset::Catch, Category::Gameplay, "catcher-idle").is_none());
        assert!(lookup(Ruleset::Catch, Category::Gameplay, "hyperdash").is_none());
        for cursor in [
            "cursor",
            "cursormiddle",
            "cursor-smoke",
            "cursortrail",
            "cursor-ripple",
        ] {
            assert!(
                lookup(Ruleset::Osu, Category::Interface, cursor).is_some(),
                "cursor family missing {cursor}"
            );
        }
    }

    #[test]
    fn format_and_metadata_fixtures() {
        // menu-background is .jpg only; pause-overlay prefers png then jpg.
        let bg = lookup(Ruleset::Osu, Category::Interface, "menu-background").unwrap();
        assert_eq!(bg.formats, vec!["jpg".to_string()]);
        let pause = lookup(Ruleset::Osu, Category::Interface, "pause-overlay").unwrap();
        assert_eq!(pause.formats, vec!["png".to_string(), "jpg".to_string()]);
        // Version ranges.
        let ryuuta = lookup(Ruleset::Catch, Category::Gameplay, "fruit-ryuuta").unwrap();
        assert_eq!(ryuuta.version_max, SkinVersion::V2_2);
        assert!(ryuuta.available_in(SkinVersion::V2_2));
        assert!(!ryuuta.available_in(SkinVersion::V2_3));
        let new_catcher = lookup(Ruleset::Catch, Category::Gameplay, "fruit-catcher-idle").unwrap();
        assert_eq!(new_catcher.version_min, SkinVersion::V2_3);
        assert!(!new_catcher.available_in(SkinVersion::V2_2));
        let arrow = lookup(Ruleset::Osu, Category::Interface, "arrow-pause").unwrap();
        assert_eq!(arrow.version_min, SkinVersion::V2_6);
        // Timing classes.
        assert_eq!(
            lookup(Ruleset::Osu, Category::Gameplay, "followpoint")
                .unwrap()
                .timing,
            TimingClass::ConfigRate
        );
        assert!(
            lookup(Ruleset::Osu, Category::Gameplay, "followpoint")
                .unwrap()
                .looped
        );
        assert_eq!(
            lookup(Ruleset::Mania, Category::Gameplay, "mania-hit300")
                .unwrap()
                .timing,
            TimingClass::ManiaJudgement
        );
        assert_eq!(
            lookup(Ruleset::Mania, Category::Gameplay, "mania-note1L")
                .unwrap()
                .timing,
            TimingClass::HoldBody30ms
        );
        assert_eq!(
            lookup(Ruleset::Taiko, Category::Gameplay, "pippidonclear")
                .unwrap()
                .timing,
            TimingClass::PippidonBpm
        );
        // Version gates.
        let g10 = VersionGates::for_version(SkinVersion::V1_0);
        assert!(g10.old_slider_point);
        assert!(g10.reverse_arrow_rotates);
        assert!(!g10.hit_circle_number_fade);
        assert!(!g10.catch_new_catcher);
        assert!(g10.mania_explosion_scale_forced);
        let g25 = VersionGates::for_version(SkinVersion::V2_5);
        assert!(!g25.old_slider_point);
        assert!(!g25.reverse_arrow_rotates);
        assert!(g25.catch_new_catcher);
        assert!(g25.taiko_new_drum_layout);
        assert!(g25.mania_right_column_line);
        assert!(g25.mania_repeat_bottom_default);
        assert!(!g25.mania_explosion_scale_forced);
        assert!(g25.mania_stage_customisation);
    }

    #[test]
    fn font_number_assets_are_programmatic() {
        let info = lookup(Ruleset::Osu, Category::Font, "default-7").unwrap();
        assert_eq!(info.candidates, vec!["default-7".to_string()]);
        let info = lookup(Ruleset::Mania, Category::Font, "score-0").unwrap();
        assert_eq!(info.candidates, vec!["score-0".to_string()]);
        assert!(lookup(Ruleset::Osu, Category::Font, "default-10").is_none());
        assert!(lookup(Ruleset::Osu, Category::Font, "default-x").is_none());
    }

    #[test]
    fn iter_assets_covers_table_and_numbers() {
        let all = iter_assets();
        assert!(all.len() >= catalog_len() + 4 * 2 * 10);
        // Every entry is re-findable through lookup.
        for info in &all {
            let found = lookup(info.id.ruleset, info.id.category, &info.id.name)
                .unwrap_or_else(|| panic!("{} not findable", info.id.name));
            assert_eq!(found.candidates, info.candidates);
        }
        assert_eq!(sound_catalog().len(), 107);
    }

    #[test]
    fn sample_candidates_order() {
        let req = SampleRequest {
            bank: SampleBank::Normal,
            kind: SampleKind::HitNormal,
            custom_bank: None,
            suffix: String::new(),
        };
        assert_eq!(
            sample_candidates(&req),
            vec![
                "normal-hitnormal.wav",
                "normal-hitnormal.mp3",
                "normal-hitnormal.ogg",
                "hitnormal.wav",
                "hitnormal.mp3",
                "hitnormal.ogg",
            ]
        );
    }

    #[test]
    fn sample_candidates_bank_suffix_and_custom_bank() {
        let req = SampleRequest {
            bank: SampleBank::Soft,
            kind: SampleKind::HitClap,
            custom_bank: None,
            suffix: "2".to_string(),
        };
        assert_eq!(sample_candidates(&req)[0], "soft-hitclap2.wav".to_string());
        assert_eq!(sample_candidates(&req)[3], "hitclap2.wav".to_string());

        let req = SampleRequest {
            bank: SampleBank::Normal,
            kind: SampleKind::HitNormal,
            custom_bank: Some(5),
            suffix: String::new(),
        };
        let cands = sample_candidates(&req);
        assert_eq!(cands[0], "normal-hitnormal5.wav");
        assert_eq!(cands[3], "hitnormal5.wav");
        assert!(!cands.iter().any(|c| c == "hitnormal.wav"));
        let filtered = filter_custom_bank_candidates(cands.clone(), "5");
        assert_eq!(filtered, cands);
        let plain = filter_custom_bank_candidates(
            vec!["hitnormal.wav".to_string(), "hitnormal5.wav".to_string()],
            "5",
        );
        assert_eq!(plain, vec!["hitnormal5.wav".to_string()]);
    }

    #[test]
    fn sample_candidates_taiko_prefix_and_gameplay_fallback() {
        let req = SampleRequest {
            bank: SampleBank::Normal,
            kind: SampleKind::HitNormal,
            custom_bank: None,
            suffix: String::new(),
        };
        let cands = sample_candidates_with_options(
            &req,
            SampleLookupOptions {
                taiko_prefix: true,
                gameplay_prefix: true,
            },
        );
        // Reference order: taiko-prefixed variants are inserted before each
        // plain candidate, inside Gameplay/ and bare basename namespaces.
        assert!(cands.contains(&"Gameplay/taiko-normal-hitnormal.wav".to_string()));
        assert!(cands.contains(&"Gameplay/normal-hitnormal.wav".to_string()));
        assert!(cands.contains(&"taiko-normal-hitnormal.wav".to_string()));
        assert!(cands.contains(&"normal-hitnormal.wav".to_string()));
        let pos = |s: &str| cands.iter().position(|c| c == s).unwrap();
        assert!(pos("Gameplay/taiko-normal-hitnormal.wav") < pos("Gameplay/normal-hitnormal.wav"));
        assert!(pos("Gameplay/normal-hitnormal.wav") < pos("taiko-normal-hitnormal.wav"));
    }

    #[test]
    fn looped_kinds() {
        assert!(SampleKind::SliderSlide.is_looped());
        assert!(SampleKind::SliderWhistle.is_looped());
        assert!(!SampleKind::HitNormal.is_looped());
        assert!(!SampleKind::SliderTick.is_looped());
    }
}
