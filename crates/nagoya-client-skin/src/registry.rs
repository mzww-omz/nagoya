//! Independent logical-asset registry and filename mapper.
//!
//! Specification: `docs/research/client/skinning.md` §3 (asset naming and
//! lookup, esp. §3.2 representative namespaces), §6.1 (sample banks and
//! extension order) and `docs/research/client/skin-compatibility.md`
//! (SK-F21, SK-F38–SK-F41, SK-F51–SK-F54).
//!
//! The registry maps a logical [`AssetId`] to ordered filename candidates
//! so renderers never construct arbitrary filesystem paths (skinning.md
//! §3.1). Coverage here is the **representative** set required by the
//! milestone contract — skinning.md §3.2's families — not the full public
//! wiki catalogs. Documented gaps (full catalog audit is a milestone exit
//! criterion, skin-compatibility.md §9):
//!
//! - osu!: old (pre-2.0) spinner family, particles, selection/ranking
//!   screen elements beyond the representatives below, per-element
//!   origin/anchor/blend/size metadata (SK-F60).
//! - osu!taiko: bar/drum/roll part breadth, tint equations (OPEN-09).
//! - osu!catch: full `fruit-*` list and overlays.
//! - osu!mania: hold-note parts, stage/lighting elements, per-keycount
//!   image mapping (config-side hold parts are also a gap, OPEN-08).
//! - Version ranges per element (SK-F04–SK-F06 gates are applied by
//!   callers; [`AssetInfo`] carries no version range in this milestone).

use nagoya_domain::Ruleset;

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
    /// An optional variant (animation frame, column, grade). Not used by
    /// the v1 resolver (documented gap); carried for future profiles.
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
/// each entry records candidates, animatability, separator, optionality
/// and fallback group).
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
    /// index (commonly `-`; some elements use another separator,
    /// [OBSERVED-PUB] wiki FAQ §Animations).
    pub frame_separator: String,
    /// Whether the element is optional (may resolve to a documented
    /// no-op); required elements fail loudly in validation.
    pub optional: bool,
    /// The fallback group name used by validation reports.
    pub fallback_group: String,
}

/// A static registry row.
struct AssetDef {
    ruleset: Ruleset,
    category: Category,
    name: &'static str,
    candidates: &'static [&'static str],
    animatable: bool,
    separator: &'static str,
    optional: bool,
    group: &'static str,
}

const fn def(
    ruleset: Ruleset,
    category: Category,
    name: &'static str,
    candidates: &'static [&'static str],
    animatable: bool,
    optional: bool,
    group: &'static str,
) -> AssetDef {
    AssetDef {
        ruleset,
        category,
        name,
        candidates,
        animatable,
        separator: "-",
        optional,
        group,
    }
}

/// The representative registry table (skinning.md §3.2 families).
static ASSETS: &[AssetDef] = &[
    // --- osu! circles ---
    def(
        Ruleset::Osu,
        Category::Gameplay,
        "hitcircle",
        &["hitcircle"],
        false,
        false,
        "osu-circle",
    ),
    def(
        Ruleset::Osu,
        Category::Gameplay,
        "hitcircleoverlay",
        &["hitcircleoverlay"],
        false,
        true,
        "osu-circle",
    ),
    def(
        Ruleset::Osu,
        Category::Gameplay,
        "approachcircle",
        &["approachcircle"],
        false,
        false,
        "osu-circle",
    ),
    def(
        Ruleset::Osu,
        Category::Gameplay,
        "hitcircleselect",
        &["hitcircleselect"],
        false,
        true,
        "osu-circle",
    ),
    def(
        Ruleset::Osu,
        Category::Gameplay,
        "followpoint",
        &["followpoint"],
        true,
        true,
        "osu-circle",
    ),
    def(
        Ruleset::Osu,
        Category::Gameplay,
        "lighting",
        &["lighting"],
        true,
        true,
        "osu-circle",
    ),
    // --- osu! sliders ---
    def(
        Ruleset::Osu,
        Category::Gameplay,
        "sliderstartcircle",
        &["sliderstartcircle"],
        false,
        false,
        "osu-slider",
    ),
    def(
        Ruleset::Osu,
        Category::Gameplay,
        "sliderstartcircleoverlay",
        &["sliderstartcircleoverlay"],
        false,
        true,
        "osu-slider",
    ),
    def(
        Ruleset::Osu,
        Category::Gameplay,
        "sliderendcircle",
        &["sliderendcircle"],
        false,
        false,
        "osu-slider",
    ),
    def(
        Ruleset::Osu,
        Category::Gameplay,
        "sliderendcircleoverlay",
        &["sliderendcircleoverlay"],
        false,
        true,
        "osu-slider",
    ),
    def(
        Ruleset::Osu,
        Category::Gameplay,
        "reversearrow",
        &["reversearrow"],
        false,
        true,
        "osu-slider",
    ),
    def(
        Ruleset::Osu,
        Category::Gameplay,
        "sliderfollowcircle",
        &["sliderfollowcircle"],
        false,
        false,
        "osu-slider",
    ),
    def(
        Ruleset::Osu,
        Category::Gameplay,
        "sliderb",
        &["sliderb", "sliderb-nd"],
        false,
        false,
        "osu-slider",
    ),
    def(
        Ruleset::Osu,
        Category::Gameplay,
        "sliderb-nd",
        &["sliderb-nd", "sliderb"],
        false,
        true,
        "osu-slider",
    ),
    def(
        Ruleset::Osu,
        Category::Gameplay,
        "sliderb-spec",
        &["sliderb-spec", "sliderb"],
        false,
        true,
        "osu-slider",
    ),
    def(
        Ruleset::Osu,
        Category::Gameplay,
        "sliderpoint10",
        &["sliderpoint10"],
        false,
        true,
        "osu-slider",
    ),
    def(
        Ruleset::Osu,
        Category::Gameplay,
        "sliderpoint30",
        &["sliderpoint30"],
        false,
        true,
        "osu-slider",
    ),
    // --- osu! spinner / judgement ---
    def(
        Ruleset::Osu,
        Category::Gameplay,
        "spinner-clear",
        &["spinner-clear"],
        false,
        false,
        "osu-spinner",
    ),
    def(
        Ruleset::Osu,
        Category::Gameplay,
        "spinner-spin",
        &["spinner-spin"],
        true,
        false,
        "osu-spinner",
    ),
    def(
        Ruleset::Osu,
        Category::Gameplay,
        "spinner-rpm",
        &["spinner-rpm"],
        false,
        true,
        "osu-spinner",
    ),
    def(
        Ruleset::Osu,
        Category::Gameplay,
        "spinner-approachcircle",
        &["spinner-approachcircle"],
        false,
        true,
        "osu-spinner",
    ),
    def(
        Ruleset::Osu,
        Category::Gameplay,
        "hit0",
        &["hit0"],
        true,
        false,
        "osu-judgement",
    ),
    def(
        Ruleset::Osu,
        Category::Gameplay,
        "hit50",
        &["hit50"],
        true,
        false,
        "osu-judgement",
    ),
    def(
        Ruleset::Osu,
        Category::Gameplay,
        "hit100",
        &["hit100"],
        true,
        false,
        "osu-judgement",
    ),
    def(
        Ruleset::Osu,
        Category::Gameplay,
        "hit300",
        &["hit300"],
        true,
        false,
        "osu-judgement",
    ),
    def(
        Ruleset::Osu,
        Category::Gameplay,
        "hit300g",
        &["hit300g"],
        true,
        true,
        "osu-judgement",
    ),
    def(
        Ruleset::Osu,
        Category::Gameplay,
        "hit300k",
        &["hit300k"],
        true,
        true,
        "osu-judgement",
    ),
    def(
        Ruleset::Osu,
        Category::Gameplay,
        "comboburst",
        &["comboburst"],
        true,
        true,
        "osu-judgement",
    ),
    // --- osu! interface representatives ---
    def(
        Ruleset::Osu,
        Category::Interface,
        "pause-overlay",
        &["pause-overlay"],
        false,
        true,
        "interface",
    ),
    def(
        Ruleset::Osu,
        Category::Interface,
        "fail-background",
        &["fail-background"],
        false,
        true,
        "interface",
    ),
    def(
        Ruleset::Osu,
        Category::Interface,
        "scorebar-bg",
        &["scorebar-bg"],
        false,
        true,
        "interface",
    ),
    def(
        Ruleset::Osu,
        Category::Interface,
        "scorebar-colour",
        &["scorebar-colour"],
        false,
        true,
        "interface",
    ),
    // --- osu!taiko representatives ---
    def(
        Ruleset::Taiko,
        Category::Gameplay,
        "taikohitcircle",
        &["taikohitcircle"],
        false,
        false,
        "taiko-circle",
    ),
    def(
        Ruleset::Taiko,
        Category::Gameplay,
        "taikobigcircle",
        &["taikobigcircle"],
        false,
        false,
        "taiko-circle",
    ),
    def(
        Ruleset::Taiko,
        Category::Gameplay,
        "taikohitcircleoverlay",
        &["taikohitcircleoverlay"],
        false,
        true,
        "taiko-circle",
    ),
    def(
        Ruleset::Taiko,
        Category::Gameplay,
        "taikobigcircleoverlay",
        &["taikobigcircleoverlay"],
        false,
        true,
        "taiko-circle",
    ),
    def(
        Ruleset::Taiko,
        Category::Gameplay,
        "pippidon-idle",
        &["pippidon-idle"],
        true,
        true,
        "taiko-pippidon",
    ),
    def(
        Ruleset::Taiko,
        Category::Gameplay,
        "pippidon-hit",
        &["pippidon-hit"],
        true,
        true,
        "taiko-pippidon",
    ),
    def(
        Ruleset::Taiko,
        Category::Gameplay,
        "pippidon-kiai",
        &["pippidon-kiai"],
        true,
        true,
        "taiko-pippidon",
    ),
    def(
        Ruleset::Taiko,
        Category::Gameplay,
        "taiko-bar-left",
        &["taiko-bar-left"],
        false,
        true,
        "taiko-bar",
    ),
    def(
        Ruleset::Taiko,
        Category::Gameplay,
        "taiko-bar-right",
        &["taiko-bar-right"],
        false,
        true,
        "taiko-bar",
    ),
    // --- osu!catch representatives ---
    def(
        Ruleset::Catch,
        Category::Gameplay,
        "catcher-idle",
        &["catcher-idle"],
        true,
        false,
        "catch-catcher",
    ),
    def(
        Ruleset::Catch,
        Category::Gameplay,
        "catcher-fail",
        &["catcher-fail"],
        true,
        true,
        "catch-catcher",
    ),
    def(
        Ruleset::Catch,
        Category::Gameplay,
        "catcher-kiai",
        &["catcher-kiai"],
        true,
        true,
        "catch-catcher",
    ),
    def(
        Ruleset::Catch,
        Category::Gameplay,
        "comboburst-fruits",
        &["comboburst-fruits"],
        true,
        true,
        "catch-comboburst",
    ),
    def(
        Ruleset::Catch,
        Category::Gameplay,
        "fruit-ryuuta",
        &["fruit-ryuuta"],
        false,
        true,
        "catch-fruit",
    ),
    def(
        Ruleset::Catch,
        Category::Gameplay,
        "hyperdash",
        &["hyperdash"],
        false,
        true,
        "catch-hyperdash",
    ),
    def(
        Ruleset::Catch,
        Category::Gameplay,
        "hyperdash-overlay",
        &["hyperdash-overlay"],
        false,
        true,
        "catch-hyperdash",
    ),
    // --- osu!mania representatives ---
    def(
        Ruleset::Mania,
        Category::Gameplay,
        "mania-note1",
        &["mania-note1"],
        false,
        false,
        "mania-note",
    ),
    def(
        Ruleset::Mania,
        Category::Gameplay,
        "mania-key1",
        &["mania-key1"],
        false,
        false,
        "mania-key",
    ),
    def(
        Ruleset::Mania,
        Category::Gameplay,
        "mania-hit0",
        &["mania-hit0"],
        true,
        true,
        "mania-judgement",
    ),
    def(
        Ruleset::Mania,
        Category::Gameplay,
        "mania-hit50",
        &["mania-hit50"],
        true,
        true,
        "mania-judgement",
    ),
    def(
        Ruleset::Mania,
        Category::Gameplay,
        "mania-hit100",
        &["mania-hit100"],
        true,
        true,
        "mania-judgement",
    ),
    def(
        Ruleset::Mania,
        Category::Gameplay,
        "mania-hit300",
        &["mania-hit300"],
        true,
        true,
        "mania-judgement",
    ),
    def(
        Ruleset::Mania,
        Category::Gameplay,
        "comboburst-mania",
        &["comboburst-mania"],
        true,
        true,
        "mania-comboburst",
    ),
    def(
        Ruleset::Mania,
        Category::Gameplay,
        "lightingN",
        &["lightingN"],
        true,
        true,
        "mania-lighting",
    ),
    def(
        Ruleset::Mania,
        Category::Gameplay,
        "lightingL",
        &["lightingL"],
        true,
        true,
        "mania-lighting",
    ),
];

/// Number-font prefixes handled programmatically (`default-0`…,
/// `score-0`…; [OBSERVED-PUB] wiki `[Fonts]` prefixes).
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
    }
}

/// Looks up registry metadata by (ruleset, category, logical name).
///
/// Returns `None` for names outside the representative registry; the
/// resolver falls back to a default single-candidate info for such
/// names so that conventional filenames still resolve (skinning.md
/// §3.1 — the registry is a floor, not a gate).
pub fn lookup(ruleset: Ruleset, category: Category, name: &str) -> Option<AssetInfo> {
    for d in ASSETS {
        if d.ruleset == ruleset && d.category == category && d.name == name {
            return Some(AssetInfo {
                id: AssetId::new(ruleset, category, d.name),
                candidates: d.candidates.iter().map(|s| s.to_string()).collect(),
                animatable: d.animatable,
                frame_separator: d.separator.to_string(),
                optional: d.optional,
                fallback_group: d.group.to_string(),
            });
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
    let mut out: Vec<AssetInfo> = Vec::new();
    for d in ASSETS {
        out.push(AssetInfo {
            id: AssetId::new(d.ruleset, d.category, d.name),
            candidates: d.candidates.iter().map(|s| s.to_string()).collect(),
            animatable: d.animatable,
            frame_separator: d.separator.to_string(),
            optional: d.optional,
            fallback_group: d.group.to_string(),
        });
    }
    for ruleset in Ruleset::ALL {
        for prefix in FONT_PREFIXES {
            for digit in b'0'..=b'9' {
                out.push(font_number_info(ruleset, prefix, digit));
            }
        }
    }
    out
}

/// A hitsound bank ([OBSERVED-PUB] wiki `Skinning/Sounds`).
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

/// A hitsound sample kind ([OBSERVED-PUB] wiki `Skinning/Sounds`).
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

    /// Whether this kind is a looping sample ([OBSERVED-PUB] wiki:
    /// slider slide/whistle, spinner spin and pause loop are looping;
    /// spinner/pause kinds are not yet in the registry — documented gap).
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

/// The public sample filename extension order ([OBSERVED-PUB] wiki FAQ
/// §Sound format hierarchy: `.wav`, `.mp3`, `.ogg`).
pub const SAMPLE_EXTENSIONS: [&str; 3] = ["wav", "mp3", "ogg"];

/// Maps a sample request to ordered filename candidates.
///
/// Order ([OBSERVED-REF] ppy/osu `LegacySkin.getLegacyLookupNames` /
/// `getFallbackSampleNames`, reference-profile approximation — OPEN-07):
/// for the bank-qualified name then the universal name, each in
/// wav/mp3/ogg order:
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
    let suffix = match req.custom_bank {
        Some(n) => format!("{}{}", req.suffix, n),
        None => req.suffix.clone(),
    };
    let banked = format!("{}-{}{}", req.bank.as_str(), req.kind.as_str(), suffix);
    let universal = format!("{}{}", req.kind.as_str(), suffix);
    let mut out = Vec::with_capacity(2 * SAMPLE_EXTENSIONS.len());
    for base in [banked, universal] {
        for ext in SAMPLE_EXTENSIONS {
            out.push(format!("{base}.{ext}"));
        }
    }
    out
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

        let info = lookup(Ruleset::Osu, Category::Gameplay, "sliderb").unwrap();
        assert_eq!(
            info.candidates,
            vec!["sliderb".to_string(), "sliderb-nd".to_string()]
        );

        let info = lookup(Ruleset::Osu, Category::Gameplay, "hit300").unwrap();
        assert!(info.animatable);
        assert_eq!(info.frame_separator, "-");

        assert!(lookup(Ruleset::Osu, Category::Gameplay, "hitcircle").is_some());
        // Wrong ruleset/category does not match.
        assert!(lookup(Ruleset::Taiko, Category::Gameplay, "hitcircle").is_none());
        assert!(lookup(Ruleset::Osu, Category::Interface, "hitcircle").is_none());
        // Unknown name.
        assert!(lookup(Ruleset::Osu, Category::Gameplay, "no-such-asset").is_none());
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
        assert!(all.len() >= ASSETS.len() + 4 * 2 * 10);
        // Every entry is re-findable through lookup.
        for info in &all {
            let found = lookup(info.id.ruleset, info.id.category, &info.id.name)
                .unwrap_or_else(|| panic!("{} not findable", info.id.name));
            assert_eq!(found.candidates, info.candidates);
        }
    }

    #[test]
    fn sample_candidates_order() {
        // F05a/F05b: wav, mp3, ogg order per name; bank name before
        // universal name (reference profile).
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

        // F05d: custom bank index is appended to the suffix.
        let req = SampleRequest {
            bank: SampleBank::Normal,
            kind: SampleKind::HitNormal,
            custom_bank: Some(5),
            suffix: String::new(),
        };
        let cands = sample_candidates(&req);
        assert_eq!(cands[0], "normal-hitnormal5.wav");
        assert_eq!(cands[3], "hitnormal5.wav");
        // Suffix filtering: the plain universal name is NOT a candidate.
        assert!(!cands.iter().any(|c| c == "hitnormal.wav"));
    }

    #[test]
    fn looped_kinds() {
        assert!(SampleKind::SliderSlide.is_looped());
        assert!(SampleKind::SliderWhistle.is_looped());
        assert!(!SampleKind::HitNormal.is_looped());
        assert!(!SampleKind::SliderTick.is_looped());
    }
}
