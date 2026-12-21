//! Bounded `skin.ini` parser and typed skin configuration.
//!
//! Specification: `docs/research/client/skinning.md` §2 (package/config
//! model), §2.2 (lexical semantics), §2.3 (version semantics), §7.1
//! (colors and alpha policy), §9 (mania keycount configs) and
//! `docs/research/client/skin-compatibility.md` §5.1 (fixtures
//! F00–F02, F06, F07, F09).
//!
//! Binding rules implemented here ([PROPOSED] unless noted):
//!
//! - Case-sensitive section names `[General]`, `[Colours]`, `[Fonts]`,
//!   `[CatchTheBeat]`, `[Mania]`; `[Colors]` is **not** accepted
//!   ([OBSERVED-PUB] ppy/osu-wiki `Skinning/skin.ini`).
//! - Parsing starts in `[General]`; key/value pairs split at the **first**
//!   `:` with surrounding whitespace trimmed; empty values stay
//!   distinguishable from absent keys ([OBSERVED-REF] pinned ppy/osu
//!   `LegacyDecoder.SplitKeyVal`).
//! - Blank lines and lines whose first non-whitespace characters are `//`
//!   are skipped. Inline `//` comments are **not** stripped (OPEN-02;
//!   the binding contract for this crate specifies full-line comments
//!   only).
//! - Unknown sections/keys produce a `Warning` diagnostic and are
//!   isolated: they never leak into another section and never abort the
//!   stream.
//! - An invalid typed value keeps the prior/default value, emits a
//!   `Warning` with the line number, and parsing continues with
//!   independent lines.
//! - Duplicate scalar keys: last successfully parsed value wins
//!   (OPEN-03; reference-profile behavior).
//! - Booleans are exactly `0`/`1`; numbers are parsed invariant-culture
//!   (no locale dependence); colors are comma-separated 8-bit RGB or
//!   RGBA with a per-setting alpha policy (see [`SkinConfig`]).
//! - Version semantics ([OBSERVED-PUB] wiki §Versions,
//!   [OBSERVED-REF] `SkinConfiguration.LATEST_VERSION` = 2.7):
//!   absent `skin.ini` → resolved `latest` (2.7) + `Info`;
//!   present without `Version` → 1.0; `latest` → resolves to 2.7 + `Info`;
//!   unknown/future version → `Warning` + newest known version in a
//!   clearly reported compatibility mode ([`SkinConfig::compat_mode`]).
//! - Repeated `[Mania]` sections keyed by `Keys:N`: the first complete
//!   configuration for a keycount wins; duplicates are diagnosed
//!   ([OBSERVED-REF] `LegacyManiaSkinDecoder`, stable result OPEN-08).
//!   Array bounds are enforced; invalid array entries are diagnosed and
//!   defaulted, never silently converted to zero (strict profile,
//!   skinning.md §9).
//!
//! Resource limits ([`ParseLimits`]) bound total bytes, line bytes and
//! line count; violations emit `Severity::Error` diagnostics. Package
//! import rejects any configuration carrying an `Error` diagnostic
//! (skinning.md §10.4).

use nagoya_client_resources::hash::HashEncoder;

/// A recognized legacy skin compatibility version.
///
/// [OBSERVED-PUB] ppy/osu-wiki `Skinning/skin.ini` §Versions;
/// [OBSERVED-REF] ppy/osu `SkinConfiguration.LATEST_VERSION` (2.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SkinVersion {
    /// Original 2007–2013 behavior.
    V1_0,
    /// `@2x` HD assets, new spinner/countdown.
    V2_0,
    /// osu!taiko positioning changes.
    V2_1,
    /// Thumbnail support, panel alignment changes.
    V2_2,
    /// osu!catch catcher/comboburst changes.
    V2_3,
    /// osu!mania combo/hit-burst scaling.
    V2_4,
    /// osu!mania upside-down flipping, hold-body styles.
    V2_5,
    /// `arrow-generic`, `arrow-warning`, `arrow-pause`.
    V2_6,
    /// `comboburst-mania.png`.
    V2_7,
}

impl SkinVersion {
    /// The newest version this crate supports; `latest` resolves to this.
    pub const LATEST: SkinVersion = SkinVersion::V2_7;

    /// The public version string ("1.0" … "2.7").
    pub fn as_str(self) -> &'static str {
        match self {
            SkinVersion::V1_0 => "1.0",
            SkinVersion::V2_0 => "2.0",
            SkinVersion::V2_1 => "2.1",
            SkinVersion::V2_2 => "2.2",
            SkinVersion::V2_3 => "2.3",
            SkinVersion::V2_4 => "2.4",
            SkinVersion::V2_5 => "2.5",
            SkinVersion::V2_6 => "2.6",
            SkinVersion::V2_7 => "2.7",
        }
    }

    /// Parses a public version string exactly ("1.0" … "2.7").
    pub fn parse(s: &str) -> Option<SkinVersion> {
        Some(match s {
            "1.0" => SkinVersion::V1_0,
            "2.0" => SkinVersion::V2_0,
            "2.1" => SkinVersion::V2_1,
            "2.2" => SkinVersion::V2_2,
            "2.3" => SkinVersion::V2_3,
            "2.4" => SkinVersion::V2_4,
            "2.5" => SkinVersion::V2_5,
            "2.6" => SkinVersion::V2_6,
            "2.7" => SkinVersion::V2_7,
            _ => return None,
        })
    }

    /// A stable numeric ordinal (10, 20, … 27) used in canonical encoding.
    pub fn ordinal(self) -> u32 {
        match self {
            SkinVersion::V1_0 => 10,
            SkinVersion::V2_0 => 20,
            SkinVersion::V2_1 => 21,
            SkinVersion::V2_2 => 22,
            SkinVersion::V2_3 => 23,
            SkinVersion::V2_4 => 24,
            SkinVersion::V2_5 => 25,
            SkinVersion::V2_6 => 26,
            SkinVersion::V2_7 => 27,
        }
    }
}

/// The version declaration found in the package, before resolution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeclaredVersion {
    /// No `skin.ini` existed at all; semantics resolve to `latest`.
    AbsentIni,
    /// `skin.ini` exists but has no `Version` key; semantics are 1.0.
    Unspecified,
    /// `Version: latest`; resolved at load time and recorded.
    Latest,
    /// A recognized version string.
    Known(SkinVersion),
    /// An unrecognized or future version string; the newest known version
    /// is used in a reported compatibility mode.
    Future(String),
}

/// Straight-alpha 8-bit RGBA color ([PROPOSED] skinning.md §7.1:
/// straight-alpha RGBA8 internally, converted at the renderer boundary).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgba {
    /// Red channel.
    pub r: u8,
    /// Green channel.
    pub g: u8,
    /// Blue channel.
    pub b: u8,
    /// Alpha channel (255 = opaque).
    pub a: u8,
}

/// Severity of a parser/validation diagnostic (skinning.md §10.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    /// Resource-limit violation or unreadable mandatory configuration;
    /// package import is rejected.
    Error,
    /// Recoverable problem; the package loads in compatibility mode.
    Warning,
    /// Informational note (fallback used, `latest` resolution, …).
    Info,
}

/// A structured parser/validation diagnostic (skinning.md §10.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// How serious the issue is.
    pub severity: Severity,
    /// 1-based `skin.ini` line number, when relevant.
    pub line: Option<usize>,
    /// The configuration key involved, when relevant.
    pub key: Option<String>,
    /// Human-readable message.
    pub message: String,
}

impl Diagnostic {
    fn new(severity: Severity, line: Option<usize>, key: Option<&str>, message: String) -> Self {
        Self {
            severity,
            line,
            key: key.map(str::to_string),
            message,
        }
    }
}

/// Explicit compatibility profile (ADR-0017 §5; skinning.md §2).
///
/// Profiles are selectable by name and never silently blended. `Strict`
/// preserves nagoya!'s safe/default parsing; `LegacyPublic` follows the
/// public wiki vocabulary with documented defaults; `LazerReference`
/// enables reference-profile divergences; `StableCompat` targets the
/// documented stable-compat defaults (currently the legacy-public parsing
/// behaviors with stable default combo colours).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CompatibilityProfile {
    /// Safe strict parsing (0/1 booleans, isolated unknown sections, slot
    /// combo colours, diagnosed invalid mania arrays).
    Strict,
    /// Public wiki vocabulary and defaults (e.g. documented combo colours).
    LegacyPublic,
    /// Lazer reference-profile parsing divergences (integer booleans,
    /// unknown sections become `[General]`, appended combo colours,
    /// reference decimal version handling, permissive catch colours).
    LazerReference,
    /// Stable compatibility profile (documented defaults/aliases).
    StableCompat,
}

impl CompatibilityProfile {
    /// All profiles in canonical order.
    pub const ALL: [CompatibilityProfile; 4] = [
        CompatibilityProfile::Strict,
        CompatibilityProfile::LegacyPublic,
        CompatibilityProfile::LazerReference,
        CompatibilityProfile::StableCompat,
    ];

    /// Profile name used in diagnostics and test reports.
    pub fn as_str(self) -> &'static str {
        match self {
            CompatibilityProfile::Strict => "strict",
            CompatibilityProfile::LegacyPublic => "legacy-public",
            CompatibilityProfile::LazerReference => "lazer-reference",
            CompatibilityProfile::StableCompat => "stable-compat",
        }
    }

    /// Parses a profile name.
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.as_str() == s)
    }

    /// Whether this profile follows reference-profile parser divergences.
    pub fn is_reference(self) -> bool {
        matches!(self, CompatibilityProfile::LazerReference)
    }

    /// Whether documented stable combo-colour defaults apply when a skin
    /// defines no `[Colours] ComboN` keys.
    pub fn uses_stable_combo_defaults(self) -> bool {
        matches!(
            self,
            CompatibilityProfile::LegacyPublic
                | CompatibilityProfile::StableCompat
                | CompatibilityProfile::LazerReference
        )
    }
}

/// Resource limits for the bounded `skin.ini` reader.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParseLimits {
    /// Maximum total `skin.ini` size in bytes.
    pub max_ini_bytes: usize,
    /// Maximum bytes per line.
    pub max_line_bytes: usize,
    /// Maximum number of lines.
    pub max_lines: usize,
}

impl Default for ParseLimits {
    fn default() -> Self {
        Self {
            max_ini_bytes: 256 * 1024,
            max_line_bytes: 4096,
            max_lines: 65_536,
        }
    }
}

/// Typed `[General]` settings.
///
/// Key names follow the public wiki `Skinning/skin.ini` [OBSERVED-PUB].
/// Defaults are the documented stable defaults where public; otherwise
/// [PROPOSED].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneralSettings {
    /// `Name` — skin display name (metadata).
    pub name: Option<String>,
    /// `Author` — skin author (metadata).
    pub author: Option<String>,
    /// `AnimationFramerate` — frames per second for INI-rate animations;
    /// `<= 0` means "client default" (60 FPS in the resolver).
    pub animation_framerate: i32,
    /// `LayeredHitSounds` — default true: the normal layer always plays.
    pub layered_hit_sounds: bool,
    /// `CustomComboBurstSounds` — comma-split list of positive integer
    /// combo milestones (GAP-P08); empty when absent.
    pub custom_combo_burst_sounds: Vec<u32>,
    /// `CursorCentre` — default true (1 = center, 0 = top-left origin).
    pub cursor_centre: bool,
    /// `CursorExpand` — default true.
    pub cursor_expand: bool,
    /// `CursorRotate` — default true.
    pub cursor_rotate: bool,
    /// `SliderBallFlip` — default true.
    pub slider_ball_flip: bool,
    /// `AllowSliderBallTint` — default false.
    pub allow_slider_ball_tint: bool,
    /// `HitCircleOverlayAboveNumber` — default true.
    pub hit_circle_overlay_above_number: bool,
    /// `ComboBurstRandom` — default false (GAP-P09).
    pub combo_burst_random: bool,
    /// `CursorTrailRotate` — default true.
    pub cursor_trail_rotate: bool,
    /// `SpinnerFadePlayfield` — default false.
    pub spinner_fade_playfield: bool,
    /// `SpinnerFrequencyModulate` — default true.
    pub spinner_frequency_modulate: bool,
    /// `SpinnerNoBlink` — default false.
    pub spinner_no_blink: bool,
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            name: None,
            author: None,
            animation_framerate: 0,
            layered_hit_sounds: true,
            custom_combo_burst_sounds: Vec::new(),
            cursor_centre: true,
            cursor_expand: true,
            cursor_rotate: true,
            slider_ball_flip: true,
            allow_slider_ball_tint: false,
            hit_circle_overlay_above_number: true,
            combo_burst_random: false,
            cursor_trail_rotate: true,
            spinner_fade_playfield: false,
            spinner_frequency_modulate: true,
            spinner_no_blink: false,
        }
    }
}

/// Typed `[Fonts]` settings ([OBSERVED-PUB] wiki `Skinning/skin.ini`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontSettings {
    /// `HitCirclePrefix` — default `default`.
    pub hit_circle_prefix: String,
    /// `HitCircleOverlap` — signed overlap in pixels; default -2
    /// ([DOCUMENTED] wiki + [REFERENCE] GAP-P06).
    pub hit_circle_overlap: i32,
    /// `ScorePrefix` — default `score`.
    pub score_prefix: String,
    /// `ScoreOverlap` — default 0.
    pub score_overlap: i32,
    /// `ComboPrefix` — default `score`.
    pub combo_prefix: String,
    /// `ComboOverlap` — default 0.
    pub combo_overlap: i32,
}

impl Default for FontSettings {
    fn default() -> Self {
        Self {
            hit_circle_prefix: "default".to_string(),
            hit_circle_overlap: -2,
            score_prefix: "score".to_string(),
            score_overlap: 0,
            combo_prefix: "score".to_string(),
            combo_overlap: 0,
        }
    }
}

/// Typed `[CatchTheBeat]` settings. Hyper-dash colors accept an alpha
/// component (RGBA policy; [PROPOSED] where the wiki is ambiguous).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CatchSettings {
    /// `HyperDash` — hyper-dash line color (RGBA allowed).
    pub hyper_dash: Option<Rgba>,
    /// `HyperDashAfterimage`/`HyperDashAfterImage` — afterimage color.
    pub hyper_dash_afterimage: Option<Rgba>,
    /// `HyperDashFruit` — fruit trail color (RGBA allowed).
    pub hyper_dash_fruit: Option<Rgba>,
    /// Reference-profile unknown `[CatchTheBeat]` keys stored as custom
    /// colours (GAP-P16); strict profile diagnoses and ignores them.
    pub custom_colors: Vec<(String, Rgba)>,
}

/// Maximum supported mania keycount (public keycounts are 1–10, 12, 14,
/// 16, 18; [OBSERVED-PUB] wiki `Skinning/osu!mania`).
pub const MAX_MANIA_KEYS: u32 = 18;
/// Maximum raw entries accepted in one mania array value before the
/// excess is diagnosed and ignored (resource bound, [PROPOSED]).
pub const MAX_MANIA_ARRAY_ENTRIES: usize = 64;
/// Default mania column width when a `ColumnWidth` entry is missing
/// (30 px per the public wiki; [OBSERVED-PUB]).
pub const DEFAULT_MANIA_COLUMN_WIDTH: i32 = 30;
/// Bound on pending (not yet keyed) mania lines per section ([PROPOSED]).
const MAX_MANIA_PENDING_LINES: usize = 512;

/// One complete `[Mania]` keycount configuration.
///
/// Repeated `[Mania]` sections are keyed by `Keys:N`; the first complete
/// configuration for a keycount wins and duplicates are diagnosed
/// ([OBSERVED-REF] `LegacyManiaSkinDecoder`; stable result OPEN-08).
/// Column indices in `NoteImage{N}`/`KeyImage{N}` are 0-based and bounded
/// by `keys`; out-of-range columns are diagnosed and ignored.
///
/// Raw INI values are stored unscaled; coordinate transforms (`× 1.6`,
/// `HitPosition` clamp/flip) are provided as explicit methods so the single
/// conversion point is testable (GAP-P11/P12/P19).
///
/// Colour indices `Colour#`/`ColourLight#` follow the reference's 1-based
/// `Colour{N+1}` lookup: key `Colour1` addresses column 0.
#[derive(Debug, Clone, PartialEq)]
pub struct ManiaKeyConfig {
    /// The keycount this configuration applies to (1..=18).
    pub keys: u32,
    /// Per-column widths, exactly `keys` entries; missing entries use
    /// [`DEFAULT_MANIA_COLUMN_WIDTH`].
    pub column_widths: Vec<i32>,
    /// Per-column note image paths (0-based), exactly `keys` entries.
    pub note_images: Vec<Option<String>>,
    /// Per-column key image paths (0-based), exactly `keys` entries.
    pub key_images: Vec<Option<String>>,
    /// Per-column hold-note head images (`NoteImage#H`/`NoteImage#L`/
    /// `NoteImage#T`).
    pub note_images_h: Vec<Option<String>>,
    /// Per-column hold-note body images.
    pub note_images_l: Vec<Option<String>>,
    /// Per-column hold-note tail images.
    pub note_images_t: Vec<Option<String>>,
    /// Per-column pressed key images (`KeyImage#D`).
    pub key_images_d: Vec<Option<String>>,
    /// `ColumnSpacing` raw values per gap (multiplied by 1.6 when applied).
    pub column_spacing: Vec<f64>,
    /// `ColumnLineWidth` values (`keys + 1` entries; NOT scaled).
    pub column_line_width: Vec<f64>,
    /// `LightingNWidth` raw values per column (×1.6 when applied).
    pub lighting_n_width: Vec<f64>,
    /// `LightingLWidth` raw values per column.
    pub lighting_l_width: Vec<f64>,
    /// `ColumnStart` raw value.
    pub column_start: Option<f64>,
    /// `ColumnRight` raw value.
    pub column_right: Option<f64>,
    /// `BarlineHeight` raw value (default 1.2).
    pub barline_height: f64,
    /// `WidthForNoteHeightScale` raw value.
    pub width_for_note_height_scale: Option<f64>,
    /// `HitPosition` raw value (default 402); see [`Self::hit_position_px`].
    pub hit_position: i32,
    /// `LightPosition` raw value (default 413).
    pub light_position: i32,
    /// `ScorePosition` raw value, when set.
    pub score_position: Option<i32>,
    /// `ComboPosition` raw value, when set.
    pub combo_position: Option<i32>,
    /// `JudgementLine` flag.
    pub judgement_line: bool,
    /// `LightFramePerSecond` raw value (default 60; <= 0 → 24).
    pub light_frame_per_second: i32,
    /// `SpecialStyle` (0 = None, 1 = Left, 2 = Right).
    pub special_style: u8,
    /// `ComboBurstStyle` (0 = Left, 1 = Right, 2 = Both/random).
    pub combo_burst_style: u8,
    /// `SplitStages` flag.
    pub split_stages: bool,
    /// `StageSeparation` raw value (default 40).
    pub stage_separation: f64,
    /// `SeparateScore` flag (default true).
    pub separate_score: bool,
    /// `KeysUnderNotes` flag.
    pub keys_under_notes: bool,
    /// `UpsideDown` flag.
    pub upside_down: bool,
    /// `KeyFlipWhenUpsideDown` global flag.
    pub key_flip_when_upside_down: Option<bool>,
    /// Per-column `KeyFlipWhenUpsideDown#`.
    pub key_flip: Vec<Option<bool>>,
    /// Per-column `KeyFlipWhenUpsideDown#D`.
    pub key_flip_d: Vec<Option<bool>>,
    /// `NoteFlipWhenUpsideDown` global flag.
    pub note_flip_when_upside_down: Option<bool>,
    /// Per-column `NoteFlipWhenUpsideDown#`.
    pub note_flip: Vec<Option<bool>>,
    /// Per-column `NoteFlipWhenUpsideDown#H`.
    pub note_flip_h: Vec<Option<bool>>,
    /// Per-column `NoteFlipWhenUpsideDown#L`.
    pub note_flip_l: Vec<Option<bool>>,
    /// Per-column `NoteFlipWhenUpsideDown#T`.
    pub note_flip_t: Vec<Option<bool>>,
    /// `NoteBodyStyle` global value (0 Stretch, 1/2 documented variants).
    pub note_body_style: Option<u8>,
    /// Per-column `NoteBodyStyle#`.
    pub note_body_style_columns: Vec<Option<u8>>,
    /// Per-column `Colour#` (1-based key → 0-based column).
    pub colours: Vec<Option<Rgba>>,
    /// Per-column `ColourLight#` (1-based key → 0-based column).
    pub colour_lights: Vec<Option<Rgba>>,
    /// `ColourColumnLine` (RGBA).
    pub colour_column_line: Option<Rgba>,
    /// `ColourBarline` (RGB/RGBA).
    pub colour_barline: Option<Rgba>,
    /// `ColourJudgementLine` (RGB).
    pub colour_judgement_line: Option<Rgba>,
    /// `ColourKeyWarning` (RGB).
    pub colour_key_warning: Option<Rgba>,
    /// `ColourHold` (RGB/RGBA).
    pub colour_hold: Option<Rgba>,
    /// `ColourBreak` (RGB).
    pub colour_break: Option<Rgba>,
    /// Image path overrides.
    pub stage_left: Option<String>,
    /// `StageRight`.
    pub stage_right: Option<String>,
    /// `StageBottom`.
    pub stage_bottom: Option<String>,
    /// `StageHint`.
    pub stage_hint: Option<String>,
    /// `StageLight`.
    pub stage_light: Option<String>,
    /// `LightingN`.
    pub lighting_n: Option<String>,
    /// `LightingL`.
    pub lighting_l: Option<String>,
    /// `WarningArrow`.
    pub warning_arrow: Option<String>,
    /// `Hit0`.
    pub hit_0: Option<String>,
    /// `Hit50`.
    pub hit_50: Option<String>,
    /// `Hit100`.
    pub hit_100: Option<String>,
    /// `Hit200`.
    pub hit_200: Option<String>,
    /// `Hit300`.
    pub hit_300: Option<String>,
    /// `Hit300g`.
    pub hit_300g: Option<String>,
}

impl ManiaKeyConfig {
    /// Column widths after the reference ×1.6 coordinate scale.
    pub fn scaled_column_widths(&self) -> Vec<f64> {
        self.column_widths
            .iter()
            .map(|w| f64::from(*w) * 1.6)
            .collect()
    }

    /// Column gaps after the reference ×1.6 coordinate scale.
    pub fn scaled_column_spacing(&self) -> Vec<f64> {
        self.column_spacing.iter().map(|v| v * 1.6).collect()
    }

    /// `HitPosition`: clamped to [240, 480], flipped `(480 − v) × 1.6`.
    pub fn hit_position_px(&self) -> f64 {
        let clamped = self.hit_position.clamp(240, 480);
        (480 - clamped) as f64 * 1.6
    }

    /// `LightPosition`: `(480 − v) × 1.6` (no clamping, reference).
    pub fn light_position_px(&self) -> f64 {
        (480 - self.light_position) as f64 * 1.6
    }

    /// `LightFramePerSecond`: <= 0 → 24, otherwise the configured value.
    pub fn light_fps(&self) -> u32 {
        if self.light_frame_per_second <= 0 {
            24
        } else {
            self.light_frame_per_second as u32
        }
    }

    /// Note body style effective default by version (reference gate):
    /// Stretch (0) below 2.5, RepeatBottom (2) at 2.5+ (catalog C-20).
    pub fn effective_note_body_style(&self, version: SkinVersion) -> u8 {
        self.note_body_style
            .unwrap_or(if version >= SkinVersion::V2_5 { 3 } else { 0 })
    }
}

/// The documented stable default combo colours ([DOCUMENTED]/[REFERENCE]
/// GAP-R08). Used in legacy-public/stable-compat/reference profiles when a
/// skin defines no combo colours.
pub const STABLE_DEFAULT_COMBO_COLORS: [Rgba; 4] = [
    Rgba {
        r: 255,
        g: 192,
        b: 0,
        a: 255,
    },
    Rgba {
        r: 0,
        g: 202,
        b: 0,
        a: 255,
    },
    Rgba {
        r: 18,
        g: 124,
        b: 255,
        a: 255,
    },
    Rgba {
        r: 242,
        g: 24,
        b: 57,
        a: 255,
    },
];

/// The default combo color list used when a skin configures no combo
/// colors. Original nagoya! choices ([PROPOSED] — skinning.md §13.1
/// requires an independently designed default).
pub const DEFAULT_COMBO_COLORS: [Rgba; 4] = [
    Rgba {
        r: 255,
        g: 255,
        b: 255,
        a: 255,
    },
    Rgba {
        r: 255,
        g: 204,
        b: 0,
        a: 255,
    },
    Rgba {
        r: 102,
        g: 204,
        b: 255,
        a: 255,
    },
    Rgba {
        r: 255,
        g: 102,
        b: 178,
        a: 255,
    },
];

/// Fully typed skin configuration produced by [`parse_skin_ini`].
///
/// Alpha policy per setting ([OBSERVED-PUB] wiki; [PROPOSED] where the
/// public docs are ambiguous — recorded here so it is never global):
///
/// - `Combo1`..`Combo8`, `SliderBorder`, `SliderTrackOverride`,
///   `SliderBall`: **RGB-only** — a supplied fourth component is
///   ignored (alpha forced to 255) with an `Info` diagnostic
///   (fixture F06a).
/// - `[CatchTheBeat]` hyper-dash colors: **RGBA** — alpha honored.
#[derive(Debug, Clone, PartialEq)]
pub struct SkinConfig {
    /// The version declaration as found in the package.
    pub declared_version: DeclaredVersion,
    /// The resolved numeric compatibility version actually applied.
    pub resolved_version: SkinVersion,
    /// True when the declared version was unknown/future and
    /// [`SkinVersion::LATEST`] is used in a reported compatibility mode.
    pub compat_mode: bool,
    /// `[General]` settings.
    pub general: GeneralSettings,
    /// `[Colours]` combo colors, `Combo1`..`Combo8` → indices 0..8.
    pub combo_colors: [Option<Rgba>; 8],
    /// `[Colours]` `SliderBorder` (RGB-only).
    pub slider_border: Option<Rgba>,
    /// `[Colours]` `SliderTrackOverride` (RGB-only).
    pub slider_track_override: Option<Rgba>,
    /// `[Colours]` `SliderBall` (RGB-only).
    pub slider_ball: Option<Rgba>,
    /// `[Fonts]` settings.
    pub fonts: FontSettings,
    /// `[CatchTheBeat]` settings.
    pub catch: CatchSettings,
    /// `[Mania]` keycount configurations in declaration order.
    pub mania: Vec<ManiaKeyConfig>,
    /// Explicit compatibility profile selected at import/parse time.
    pub profile: CompatibilityProfile,
    /// Additional `[Colours]` keys with documented defaults.
    pub input_overlay_text: Rgba,
    /// `MenuGlow` default (0, 78, 155).
    pub menu_glow: Rgba,
    /// `SongSelectActiveText` default (0, 0, 0).
    pub song_select_active_text: Rgba,
    /// `SongSelectInactiveText` default (255, 255, 255).
    pub song_select_inactive_text: Rgba,
    /// `SpinnerBackground` default (100, 100, 100).
    pub spinner_background: Rgba,
    /// `StarBreakAdditive` default (255, 182, 193).
    pub star_break_additive: Rgba,
    /// Ordered combo-colour append list (reference profile duplicates
    /// accumulate in file order; GAP-P04).
    pub appended_combo_colors: Vec<Rgba>,
}

impl Default for SkinConfig {
    /// The configuration of a *present but empty* `skin.ini`:
    /// version 1.0 semantics with all defaults (fixture F00).
    fn default() -> Self {
        Self {
            declared_version: DeclaredVersion::Unspecified,
            resolved_version: SkinVersion::V1_0,
            compat_mode: false,
            general: GeneralSettings::default(),
            combo_colors: [None; 8],
            slider_border: None,
            slider_track_override: None,
            slider_ball: None,
            fonts: FontSettings::default(),
            catch: CatchSettings::default(),
            mania: Vec::new(),
            profile: CompatibilityProfile::Strict,
            input_overlay_text: Rgba {
                r: 0,
                g: 0,
                b: 0,
                a: 255,
            },
            menu_glow: Rgba {
                r: 0,
                g: 78,
                b: 155,
                a: 255,
            },
            song_select_active_text: Rgba {
                r: 0,
                g: 0,
                b: 0,
                a: 255,
            },
            song_select_inactive_text: Rgba {
                r: 255,
                g: 255,
                b: 255,
                a: 255,
            },
            spinner_background: Rgba {
                r: 100,
                g: 100,
                b: 100,
                a: 255,
            },
            star_break_additive: Rgba {
                r: 255,
                g: 182,
                b: 193,
                a: 255,
            },
            appended_combo_colors: Vec::new(),
        }
    }
}

impl SkinConfig {
    /// The configuration for a package with **no** `skin.ini` at all:
    /// resolved `latest` semantics plus an `Info` diagnostic
    /// (fixture F01; [OBSERVED-PUB] wiki §Versions).
    pub fn absent_ini() -> (SkinConfig, Vec<Diagnostic>) {
        let config = SkinConfig {
            declared_version: DeclaredVersion::AbsentIni,
            resolved_version: SkinVersion::LATEST,
            ..SkinConfig::default()
        };
        let diagnostics = vec![Diagnostic::new(
            Severity::Info,
            None,
            None,
            format!(
                "skin.ini is absent; resolved 'latest' to version {}",
                SkinVersion::LATEST.as_str()
            ),
        )];
        (config, diagnostics)
    }

    /// Exact-keycount mania configuration lookup ([PROPOSED] skinning.md
    /// §9: explicit exact match, never the nearest section).
    pub fn mania_config(&self, keys: u32) -> Option<&ManiaKeyConfig> {
        self.mania.iter().find(|c| c.keys == keys)
    }

    /// Deterministic canonical encoding of the whole configuration into
    /// a hash encoder (used for the package content hash). Integer-only,
    /// little-endian via [`HashEncoder`]; floats are encoded by bit pattern
    /// (never locale-formatted).
    pub fn encode(&self, enc: &mut HashEncoder) {
        // Profile.
        enc.write_str(self.profile.as_str());
        // Declared version.
        match &self.declared_version {
            DeclaredVersion::AbsentIni => enc.write_u8(0),
            DeclaredVersion::Unspecified => enc.write_u8(1),
            DeclaredVersion::Latest => enc.write_u8(2),
            DeclaredVersion::Known(v) => {
                enc.write_u8(3);
                enc.write_u32(v.ordinal());
            }
            DeclaredVersion::Future(s) => {
                enc.write_u8(4);
                enc.write_str(s);
            }
        }
        enc.write_u32(self.resolved_version.ordinal());
        enc.write_bool(self.compat_mode);
        // General.
        match &self.general.name {
            Some(s) => {
                enc.write_bool(true);
                enc.write_str(s);
            }
            None => enc.write_bool(false),
        }
        match &self.general.author {
            Some(s) => {
                enc.write_bool(true);
                enc.write_str(s);
            }
            None => enc.write_bool(false),
        }
        enc.write_i32(self.general.animation_framerate);
        enc.write_bool(self.general.layered_hit_sounds);
        enc.write_u32(self.general.custom_combo_burst_sounds.len() as u32);
        for v in &self.general.custom_combo_burst_sounds {
            enc.write_u32(*v);
        }
        enc.write_bool(self.general.cursor_centre);
        enc.write_bool(self.general.cursor_expand);
        enc.write_bool(self.general.cursor_rotate);
        enc.write_bool(self.general.slider_ball_flip);
        enc.write_bool(self.general.allow_slider_ball_tint);
        enc.write_bool(self.general.hit_circle_overlay_above_number);
        enc.write_bool(self.general.combo_burst_random);
        enc.write_bool(self.general.cursor_trail_rotate);
        enc.write_bool(self.general.spinner_fade_playfield);
        enc.write_bool(self.general.spinner_frequency_modulate);
        enc.write_bool(self.general.spinner_no_blink);
        // Colours.
        for c in &self.combo_colors {
            encode_opt_rgba(enc, *c);
        }
        enc.write_u32(self.appended_combo_colors.len() as u32);
        for c in &self.appended_combo_colors {
            encode_opt_rgba(enc, Some(*c));
        }
        encode_opt_rgba(enc, self.slider_border);
        encode_opt_rgba(enc, self.slider_track_override);
        encode_opt_rgba(enc, self.slider_ball);
        encode_opt_rgba(enc, Some(self.input_overlay_text));
        encode_opt_rgba(enc, Some(self.menu_glow));
        encode_opt_rgba(enc, Some(self.song_select_active_text));
        encode_opt_rgba(enc, Some(self.song_select_inactive_text));
        encode_opt_rgba(enc, Some(self.spinner_background));
        encode_opt_rgba(enc, Some(self.star_break_additive));
        // Fonts.
        enc.write_str(&self.fonts.hit_circle_prefix);
        enc.write_i32(self.fonts.hit_circle_overlap);
        enc.write_str(&self.fonts.score_prefix);
        enc.write_i32(self.fonts.score_overlap);
        enc.write_str(&self.fonts.combo_prefix);
        enc.write_i32(self.fonts.combo_overlap);
        // CatchTheBeat.
        encode_opt_rgba(enc, self.catch.hyper_dash);
        encode_opt_rgba(enc, self.catch.hyper_dash_afterimage);
        encode_opt_rgba(enc, self.catch.hyper_dash_fruit);
        enc.write_u32(self.catch.custom_colors.len() as u32);
        for (k, c) in &self.catch.custom_colors {
            enc.write_str(k);
            encode_opt_rgba(enc, Some(*c));
        }
        // Mania.
        enc.write_u32(self.mania.len() as u32);
        for m in &self.mania {
            enc.write_u32(m.keys);
            enc.write_u32(m.column_widths.len() as u32);
            for w in &m.column_widths {
                enc.write_i32(*w);
            }
            let image_lists = [
                &m.note_images,
                &m.key_images,
                &m.note_images_h,
                &m.note_images_l,
                &m.note_images_t,
                &m.key_images_d,
            ];
            for list in image_lists {
                for img in list {
                    encode_opt_str(enc, img.as_deref());
                }
            }
            for v in [
                m.stage_left.as_deref(),
                m.stage_right.as_deref(),
                m.stage_bottom.as_deref(),
                m.stage_hint.as_deref(),
                m.stage_light.as_deref(),
                m.lighting_n.as_deref(),
                m.lighting_l.as_deref(),
                m.warning_arrow.as_deref(),
                m.hit_0.as_deref(),
                m.hit_50.as_deref(),
                m.hit_100.as_deref(),
                m.hit_200.as_deref(),
                m.hit_300.as_deref(),
                m.hit_300g.as_deref(),
            ] {
                encode_opt_str(enc, v);
            }
            for list in [
                &m.column_spacing,
                &m.column_line_width,
                &m.lighting_n_width,
                &m.lighting_l_width,
            ] {
                enc.write_u32(list.len() as u32);
                for v in list {
                    enc.write_u64(v.to_bits());
                }
            }
            for v in [
                m.column_start,
                m.column_right,
                m.width_for_note_height_scale,
            ] {
                match v {
                    Some(v) => {
                        enc.write_bool(true);
                        enc.write_u64(v.to_bits());
                    }
                    None => enc.write_bool(false),
                }
            }
            enc.write_u64(m.barline_height.to_bits());
            enc.write_i32(m.hit_position);
            enc.write_i32(m.light_position);
            encode_opt_i32(enc, m.score_position);
            encode_opt_i32(enc, m.combo_position);
            enc.write_bool(m.judgement_line);
            enc.write_i32(m.light_frame_per_second);
            enc.write_u8(m.special_style);
            enc.write_u8(m.combo_burst_style);
            enc.write_bool(m.split_stages);
            enc.write_u64(m.stage_separation.to_bits());
            enc.write_bool(m.separate_score);
            enc.write_bool(m.keys_under_notes);
            enc.write_bool(m.upside_down);
            for b in [m.key_flip_when_upside_down, m.note_flip_when_upside_down] {
                encode_opt_bool(enc, b);
            }
            for list in [
                &m.key_flip,
                &m.key_flip_d,
                &m.note_flip,
                &m.note_flip_h,
                &m.note_flip_l,
                &m.note_flip_t,
            ] {
                for v in list {
                    encode_opt_bool(enc, *v);
                }
            }
            match m.note_body_style {
                Some(v) => {
                    enc.write_bool(true);
                    enc.write_u8(v);
                }
                None => enc.write_bool(false),
            }
            for v in &m.note_body_style_columns {
                match v {
                    Some(v) => {
                        enc.write_bool(true);
                        enc.write_u8(*v);
                    }
                    None => enc.write_bool(false),
                }
            }
            for list in [&m.colours, &m.colour_lights] {
                for c in list {
                    encode_opt_rgba(enc, *c);
                }
            }
            for c in [
                m.colour_column_line,
                m.colour_barline,
                m.colour_judgement_line,
                m.colour_key_warning,
                m.colour_hold,
                m.colour_break,
            ] {
                encode_opt_rgba(enc, c);
            }
        }
    }
}

fn encode_opt_bool(enc: &mut HashEncoder, v: Option<bool>) {
    match v {
        Some(v) => {
            enc.write_bool(true);
            enc.write_bool(v);
        }
        None => enc.write_bool(false),
    }
}

fn encode_opt_i32(enc: &mut HashEncoder, v: Option<i32>) {
    match v {
        Some(v) => {
            enc.write_bool(true);
            enc.write_i32(v);
        }
        None => enc.write_bool(false),
    }
}

fn encode_opt_str(enc: &mut HashEncoder, v: Option<&str>) {
    match v {
        Some(s) => {
            enc.write_bool(true);
            enc.write_str(s);
        }
        None => enc.write_bool(false),
    }
}

fn encode_opt_rgba(enc: &mut HashEncoder, c: Option<Rgba>) {
    match c {
        Some(c) => {
            enc.write_bool(true);
            enc.write_u8(c.r);
            enc.write_u8(c.g);
            enc.write_u8(c.b);
            enc.write_u8(c.a);
        }
        None => enc.write_bool(false),
    }
}

/// Selects the combo color for a 0-based combo index.
///
/// [OBSERVED-REF] ppy/osu `LegacySkin.GetComboColour`: index modulo the
/// number of *available* colors. Under the reference profile, duplicate
/// `ComboN` keys accumulate in file order ([`SkinConfig::appended_combo_colors`]);
/// under strict/legacy profiles fixed slots are used. When the skin
/// configures no combo colors:
/// - strict: original nagoya! default list [`DEFAULT_COMBO_COLORS`];
/// - legacy-public / stable-compat / lazer-reference: documented stable
///   defaults [`STABLE_DEFAULT_COMBO_COLORS`] (GAP-R08).
pub fn combo_color(config: &SkinConfig, index: usize) -> Rgba {
    let list: Vec<Rgba> =
        if config.profile.is_reference() && !config.appended_combo_colors.is_empty() {
            config.appended_combo_colors.clone()
        } else {
            let configured: Vec<Rgba> = config.combo_colors.iter().flatten().copied().collect();
            if configured.is_empty() {
                if config.profile.uses_stable_combo_defaults() {
                    STABLE_DEFAULT_COMBO_COLORS.to_vec()
                } else {
                    DEFAULT_COMBO_COLORS.to_vec()
                }
            } else {
                configured
            }
        };
    list[index % list.len()]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Section {
    General,
    Colours,
    Fonts,
    CatchTheBeat,
    Mania,
    /// Unknown section: keys are isolated (skipped) until the next header.
    Unknown,
}

/// Parses `skin.ini` text within `limits` using the strict profile,
/// returning the typed configuration and all diagnostics.
///
/// The parser never panics and never aborts the stream on a bad line:
/// every recoverable problem becomes a diagnostic and independent lines
/// keep parsing. `Severity::Error` diagnostics indicate resource-limit
/// violations; package import rejects such configurations.
///
/// A UTF-8 BOM is tolerated. (Invalid UTF-8 cannot reach this function —
/// [`crate::package`] substitutes deterministically and records a
/// warning; see OPEN-02.)
pub fn parse_skin_ini(text: &str, limits: &ParseLimits) -> (SkinConfig, Vec<Diagnostic>) {
    parse_skin_ini_with_profile(text, limits, CompatibilityProfile::Strict)
}

/// Parses `skin.ini` under an explicit [`CompatibilityProfile`]. A profile
/// difference is a named, fixture-tested divergence, never hidden blending
/// (ADR-0017 §5).
pub fn parse_skin_ini_with_profile(
    text: &str,
    limits: &ParseLimits,
    profile: CompatibilityProfile,
) -> (SkinConfig, Vec<Diagnostic>) {
    let mut config = SkinConfig::default();
    config.profile = profile;
    let mut diagnostics: Vec<Diagnostic> = Vec::new();

    if text.len() > limits.max_ini_bytes {
        diagnostics.push(Diagnostic::new(
            Severity::Error,
            None,
            None,
            format!(
                "skin.ini size {} exceeds the {} byte limit",
                text.len(),
                limits.max_ini_bytes
            ),
        ));
        return (config, diagnostics);
    }

    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let mut section = Section::General;
    // Pending mania lines: (key, value, line). Held until `Keys:` arrives
    // ([OBSERVED-REF] LegacyManiaSkinDecoder.flushPendingLines).
    let mut mania_pending: Vec<(String, String, usize)> = Vec::new();

    for (idx, raw_line) in text.lines().enumerate() {
        let line_no = idx + 1;
        if idx >= limits.max_lines {
            diagnostics.push(Diagnostic::new(
                Severity::Error,
                Some(line_no),
                None,
                format!("skin.ini exceeds the {} line limit", limits.max_lines),
            ));
            break;
        }
        if raw_line.len() > limits.max_line_bytes {
            diagnostics.push(Diagnostic::new(
                Severity::Error,
                Some(line_no),
                None,
                format!(
                    "line length {} exceeds the {} byte limit",
                    raw_line.len(),
                    limits.max_line_bytes
                ),
            ));
            continue;
        }
        let mut line = raw_line.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        if profile.is_reference() {
            // Reference profile strips inline `//` comments (GAP-P01).
            if let Some(pos) = line.find("//") {
                line = line[..pos].trim_end();
                if line.is_empty() {
                    continue;
                }
            }
        }

        if line.starts_with('[') {
            // Leaving a section: process the completed [Mania] section.
            flush_mania_section(&mut config, &mut mania_pending, &mut diagnostics);
            if line.ends_with(']') && line.len() >= 2 {
                let name = &line[1..line.len() - 1];
                section = match name {
                    "General" => Section::General,
                    "Colours" => Section::Colours,
                    "Fonts" => Section::Fonts,
                    "CatchTheBeat" => Section::CatchTheBeat,
                    "Mania" => Section::Mania,
                    other => {
                        if profile.is_reference() {
                            diagnostics.push(Diagnostic::new(
                                Severity::Warning,
                                Some(line_no),
                                None,
                                format!(
                                    "unknown section [{other}]; reference profile continues as [General]"
                                ),
                            ));
                            Section::General
                        } else {
                            diagnostics.push(Diagnostic::new(
                                Severity::Warning,
                                Some(line_no),
                                None,
                                format!("unknown section [{other}]; its keys are isolated"),
                            ));
                            Section::Unknown
                        }
                    }
                };
            } else {
                diagnostics.push(Diagnostic::new(
                    Severity::Warning,
                    Some(line_no),
                    None,
                    format!("malformed section header '{line}'; keys are isolated"),
                ));
                section = Section::Unknown;
            }
            continue;
        }

        if section == Section::Unknown {
            continue;
        }

        let Some(colon) = line.find(':') else {
            diagnostics.push(Diagnostic::new(
                Severity::Warning,
                Some(line_no),
                None,
                format!("line has no ':' key/value separator: '{line}'"),
            ));
            continue;
        };
        let key = line[..colon].trim();
        let value = line[colon + 1..].trim();
        if key.is_empty() {
            diagnostics.push(Diagnostic::new(
                Severity::Warning,
                Some(line_no),
                None,
                "empty key before ':'".to_string(),
            ));
            continue;
        }

        match section {
            Section::General => {
                parse_general_key(&mut config, key, value, line_no, &mut diagnostics)
            }
            Section::Colours => {
                parse_colours_key(&mut config, key, value, line_no, &mut diagnostics)
            }
            Section::Fonts => parse_fonts_key(&mut config, key, value, line_no, &mut diagnostics),
            Section::CatchTheBeat => {
                parse_catch_key(&mut config, key, value, line_no, &mut diagnostics)
            }
            Section::Mania => {
                parse_mania_key(&mut mania_pending, key, value, line_no, &mut diagnostics);
            }
            Section::Unknown => unreachable!("unknown sections skip keys above"),
        }
    }
    flush_mania_section(&mut config, &mut mania_pending, &mut diagnostics);
    (config, diagnostics)
}

/// Processes one completed `[Mania]` section: the whole section belongs
/// to a single keycount configuration keyed by its `Keys:` line
/// ([OBSERVED-REF] `LegacyManiaSkinDecoder.flushPendingLines` holds the
/// section's lines until the section ends). The first complete
/// configuration for a keycount wins; duplicates are diagnosed
/// (OPEN-08). Sections without a `Keys:` line are discarded with a
/// warning.
#[allow(clippy::too_many_lines)]
fn flush_mania_section(
    config: &mut SkinConfig,
    pending: &mut Vec<(String, String, usize)>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if pending.is_empty() {
        return;
    }
    let keys_pos = pending.iter().position(|(k, _, _)| k == "Keys");
    let Some(keys_pos) = keys_pos else {
        let first_line = pending[0].2;
        diagnostics.push(Diagnostic::new(
            Severity::Warning,
            Some(first_line),
            Some("Keys"),
            format!(
                "{} mania setting line(s) without a 'Keys:' key were discarded",
                pending.len()
            ),
        ));
        pending.clear();
        return;
    };
    let (_, keys_value, keys_line) = &pending[keys_pos];
    let keys: u32 = match keys_value.parse::<u32>() {
        Ok(v) if (1..=MAX_MANIA_KEYS).contains(&v) => v,
        _ => {
            invalid_value(
                diagnostics,
                *keys_line,
                "Keys",
                &format!("keycount (1-{MAX_MANIA_KEYS})"),
                keys_value,
            );
            pending.clear();
            return;
        }
    };
    if config.mania.iter().any(|c| c.keys == keys) {
        diagnostics.push(Diagnostic::new(
            Severity::Warning,
            Some(*keys_line),
            Some("Keys"),
            format!("duplicate mania keycount {keys}; the first configuration wins"),
        ));
        pending.clear();
        return;
    }

    let n = keys as usize;
    let profile = config.profile;
    let mut m = ManiaKeyConfig {
        keys,
        column_widths: vec![DEFAULT_MANIA_COLUMN_WIDTH; n],
        note_images: vec![None; n],
        key_images: vec![None; n],
        note_images_h: vec![None; n],
        note_images_l: vec![None; n],
        note_images_t: vec![None; n],
        key_images_d: vec![None; n],
        column_spacing: vec![0.0; n.saturating_sub(1)],
        column_line_width: vec![2.0; n + 1],
        lighting_n_width: vec![0.0; n],
        lighting_l_width: vec![0.0; n],
        column_start: None,
        column_right: None,
        barline_height: 1.2,
        width_for_note_height_scale: None,
        hit_position: 402,
        light_position: 413,
        score_position: None,
        combo_position: None,
        judgement_line: true,
        light_frame_per_second: 60,
        special_style: 0,
        combo_burst_style: 1,
        split_stages: false,
        stage_separation: 40.0,
        separate_score: true,
        keys_under_notes: false,
        upside_down: false,
        key_flip_when_upside_down: None,
        key_flip: vec![None; n],
        key_flip_d: vec![None; n],
        note_flip_when_upside_down: None,
        note_flip: vec![None; n],
        note_flip_h: vec![None; n],
        note_flip_l: vec![None; n],
        note_flip_t: vec![None; n],
        note_body_style: None,
        note_body_style_columns: vec![None; n],
        colours: vec![None; n],
        colour_lights: vec![None; n],
        colour_column_line: None,
        colour_barline: None,
        colour_judgement_line: None,
        colour_key_warning: None,
        colour_hold: None,
        colour_break: None,
        stage_left: None,
        stage_right: None,
        stage_bottom: None,
        stage_hint: None,
        stage_light: None,
        lighting_n: None,
        lighting_l: None,
        warning_arrow: None,
        hit_0: None,
        hit_50: None,
        hit_100: None,
        hit_200: None,
        hit_300: None,
        hit_300g: None,
    };

    for (idx, (k, v, l)) in pending.iter().enumerate() {
        let line = *l;
        if k == "Keys" {
            if idx != keys_pos {
                diagnostics.push(Diagnostic::new(
                    Severity::Warning,
                    Some(line),
                    Some("Keys"),
                    "multiple 'Keys:' lines in one [Mania] section; the first wins".to_string(),
                ));
            }
            continue;
        }
        // Image path families with optional H/L/T/D suffix.
        if let Some(suffix) = k.strip_prefix("NoteImage") {
            match parse_mania_indexed(suffix, keys) {
                Ok((col, part)) => match clean_config_path(v) {
                    Ok(path) => match part {
                        None => m.note_images[col] = Some(path),
                        Some('H') => m.note_images_h[col] = Some(path),
                        Some('L') => m.note_images_l[col] = Some(path),
                        Some('T') => m.note_images_t[col] = Some(path),
                        Some(_) => diagnostics.push(Diagnostic::new(
                            Severity::Warning,
                            Some(line),
                            Some(k.as_str()),
                            format!("unsupported NoteImage part suffix in '{k}'; ignored"),
                        )),
                    },
                    Err(reason) => diagnostics.push(Diagnostic::new(
                        Severity::Warning,
                        Some(line),
                        Some(k.as_str()),
                        reason,
                    )),
                },
                Err(reason) => diagnostics.push(Diagnostic::new(
                    Severity::Warning,
                    Some(line),
                    Some(k.as_str()),
                    reason,
                )),
            }
            continue;
        }
        if let Some(suffix) = k.strip_prefix("KeyImage") {
            match parse_mania_indexed(suffix, keys) {
                Ok((col, part)) => match clean_config_path(v) {
                    Ok(path) => match part {
                        None => m.key_images[col] = Some(path),
                        Some('D') => m.key_images_d[col] = Some(path),
                        Some(_) => diagnostics.push(Diagnostic::new(
                            Severity::Warning,
                            Some(line),
                            Some(k.as_str()),
                            format!("unsupported KeyImage part suffix in '{k}'; ignored"),
                        )),
                    },
                    Err(reason) => diagnostics.push(Diagnostic::new(
                        Severity::Warning,
                        Some(line),
                        Some(k.as_str()),
                        reason,
                    )),
                },
                Err(reason) => diagnostics.push(Diagnostic::new(
                    Severity::Warning,
                    Some(line),
                    Some(k.as_str()),
                    reason,
                )),
            }
            continue;
        }
        // Image path overrides.
        let image_slot = match k.as_str() {
            "StageLeft" => Some(&mut m.stage_left),
            "StageRight" => Some(&mut m.stage_right),
            "StageBottom" => Some(&mut m.stage_bottom),
            "StageHint" => Some(&mut m.stage_hint),
            "StageLight" => Some(&mut m.stage_light),
            "LightingN" => Some(&mut m.lighting_n),
            "LightingL" => Some(&mut m.lighting_l),
            "WarningArrow" => Some(&mut m.warning_arrow),
            "Hit0" => Some(&mut m.hit_0),
            "Hit50" => Some(&mut m.hit_50),
            "Hit100" => Some(&mut m.hit_100),
            "Hit200" => Some(&mut m.hit_200),
            "Hit300" => Some(&mut m.hit_300),
            "Hit300g" => Some(&mut m.hit_300g),
            _ => None,
        };
        if let Some(slot) = image_slot {
            match clean_config_path(v) {
                Ok(path) => *slot = Some(path),
                Err(reason) => diagnostics.push(Diagnostic::new(
                    Severity::Warning,
                    Some(line),
                    Some(k.as_str()),
                    reason,
                )),
            }
            continue;
        }
        // Colour keys.
        if let Some(suffix) = k.strip_prefix("ColourLight") {
            match parse_mania_colour_index(suffix, keys) {
                Ok(col) => {
                    if let Some(c) = parse_color(v, true, k, line, diagnostics) {
                        m.colour_lights[col] = Some(c);
                    }
                }
                Err(reason) => diagnostics.push(Diagnostic::new(
                    Severity::Warning,
                    Some(line),
                    Some(k.as_str()),
                    reason,
                )),
            }
            continue;
        }
        if let Some(suffix) = k.strip_prefix("Colour") {
            if !suffix.is_empty() && suffix.chars().all(|c| c.is_ascii_digit()) {
                match parse_mania_colour_index(suffix, keys) {
                    Ok(col) => {
                        if let Some(c) = parse_color(v, true, k, line, diagnostics) {
                            m.colours[col] = Some(c);
                        }
                    }
                    Err(reason) => diagnostics.push(Diagnostic::new(
                        Severity::Warning,
                        Some(line),
                        Some(k.as_str()),
                        reason,
                    )),
                }
                continue;
            }
        }
        // Per-column flip / style families.
        if let Some(suffix) = k.strip_prefix("NoteFlipWhenUpsideDown") {
            if suffix.is_empty() {
                m.note_flip_when_upside_down = parse_bool_profile(profile, v);
                if m.note_flip_when_upside_down.is_none() {
                    invalid_value(diagnostics, line, k, "boolean (0/1)", v);
                }
            } else {
                match parse_mania_indexed(suffix, keys) {
                    Ok((col, part)) => {
                        let b = parse_bool_profile(profile, v);
                        match (part, b) {
                            (None, Some(b)) => m.note_flip[col] = Some(b),
                            (Some('H'), Some(b)) => m.note_flip_h[col] = Some(b),
                            (Some('L'), Some(b)) => m.note_flip_l[col] = Some(b),
                            (Some('T'), Some(b)) => m.note_flip_t[col] = Some(b),
                            (_, Some(_)) => {}
                            (_, None) => invalid_value(diagnostics, line, k, "boolean (0/1)", v),
                        }
                    }
                    Err(reason) => diagnostics.push(Diagnostic::new(
                        Severity::Warning,
                        Some(line),
                        Some(k.as_str()),
                        reason,
                    )),
                }
            }
            continue;
        }
        if let Some(suffix) = k.strip_prefix("KeyFlipWhenUpsideDown") {
            if suffix.is_empty() {
                m.key_flip_when_upside_down = parse_bool_profile(profile, v);
                if m.key_flip_when_upside_down.is_none() {
                    invalid_value(diagnostics, line, k, "boolean (0/1)", v);
                }
            } else {
                match parse_mania_indexed(suffix, keys) {
                    Ok((col, part)) => {
                        let b = parse_bool_profile(profile, v);
                        match (part, b) {
                            (None, Some(b)) => m.key_flip[col] = Some(b),
                            (Some('D'), Some(b)) => m.key_flip_d[col] = Some(b),
                            (_, Some(_)) => {}
                            (_, None) => invalid_value(diagnostics, line, k, "boolean (0/1)", v),
                        }
                    }
                    Err(reason) => diagnostics.push(Diagnostic::new(
                        Severity::Warning,
                        Some(line),
                        Some(k.as_str()),
                        reason,
                    )),
                }
            }
            continue;
        }
        if let Some(suffix) = k.strip_prefix("NoteBodyStyle") {
            if suffix.is_empty() {
                match parse_style_value(v) {
                    Some(style) => m.note_body_style = Some(style),
                    None => invalid_value(diagnostics, line, k, "style (0-2)", v),
                }
            } else {
                match parse_mania_column(suffix, keys) {
                    Ok(col) => match parse_style_value(v) {
                        Some(style) => m.note_body_style_columns[col] = Some(style),
                        None => invalid_value(diagnostics, line, k, "style (0-2)", v),
                    },
                    Err(reason) => diagnostics.push(Diagnostic::new(
                        Severity::Warning,
                        Some(line),
                        Some(k.as_str()),
                        reason,
                    )),
                }
            }
            continue;
        }

        // Ordinary scalar / array keys.
        let handled = match k.as_str() {
            "ColumnWidth" => {
                parse_mania_int_array(
                    v,
                    n,
                    line,
                    "ColumnWidth",
                    profile,
                    &mut m.column_widths,
                    diagnostics,
                );
                true
            }
            "ColumnSpacing" => {
                parse_mania_float_array(
                    v,
                    n.saturating_sub(1),
                    line,
                    "ColumnSpacing",
                    profile,
                    &mut m.column_spacing,
                    diagnostics,
                );
                true
            }
            "ColumnLineWidth" => {
                parse_mania_float_array(
                    v,
                    n + 1,
                    line,
                    "ColumnLineWidth",
                    profile,
                    &mut m.column_line_width,
                    diagnostics,
                );
                true
            }
            "LightingNWidth" => {
                parse_mania_float_array(
                    v,
                    n,
                    line,
                    "LightingNWidth",
                    profile,
                    &mut m.lighting_n_width,
                    diagnostics,
                );
                true
            }
            "LightingLWidth" => {
                parse_mania_float_array(
                    v,
                    n,
                    line,
                    "LightingLWidth",
                    profile,
                    &mut m.lighting_l_width,
                    diagnostics,
                );
                true
            }
            "ColumnStart" => {
                set_opt_f64(&mut m.column_start, v, line, k, diagnostics);
                true
            }
            "ColumnRight" => {
                set_opt_f64(&mut m.column_right, v, line, k, diagnostics);
                true
            }
            "BarlineHeight" => {
                set_f64(&mut m.barline_height, v, line, k, diagnostics);
                true
            }
            "WidthForNoteHeightScale" => {
                set_opt_f64(&mut m.width_for_note_height_scale, v, line, k, diagnostics);
                true
            }
            "HitPosition" => {
                set_i32(&mut m.hit_position, v, line, k, diagnostics);
                true
            }
            "LightPosition" => {
                set_i32(&mut m.light_position, v, line, k, diagnostics);
                true
            }
            "ScorePosition" => {
                m.score_position = parse_opt_i32(v, line, k, diagnostics);
                true
            }
            "ComboPosition" => {
                m.combo_position = parse_opt_i32(v, line, k, diagnostics);
                true
            }
            "JudgementLine" => {
                match parse_bool_profile(profile, v) {
                    Some(b) => m.judgement_line = b,
                    None => invalid_value(diagnostics, line, k, "boolean (0/1)", v),
                }
                true
            }
            "LightFramePerSecond" => {
                set_i32(&mut m.light_frame_per_second, v, line, k, diagnostics);
                true
            }
            "SpecialStyle" => {
                match parse_special_style(v) {
                    Some(s) => m.special_style = s,
                    None => invalid_value(diagnostics, line, k, "SpecialStyle (0-2)", v),
                }
                true
            }
            "ComboBurstStyle" => {
                match parse_combo_burst_style(v) {
                    Some(s) => m.combo_burst_style = s,
                    None => invalid_value(diagnostics, line, k, "style (0-2)", v),
                }
                true
            }
            "SplitStages" => {
                match parse_bool_profile(profile, v) {
                    Some(b) => m.split_stages = b,
                    None => invalid_value(diagnostics, line, k, "boolean (0/1)", v),
                }
                true
            }
            "StageSeparation" => {
                set_f64(&mut m.stage_separation, v, line, k, diagnostics);
                true
            }
            "SeparateScore" => {
                match parse_bool_profile(profile, v) {
                    Some(b) => m.separate_score = b,
                    None => invalid_value(diagnostics, line, k, "boolean (0/1)", v),
                }
                true
            }
            "KeysUnderNotes" => {
                match parse_bool_profile(profile, v) {
                    Some(b) => m.keys_under_notes = b,
                    None => invalid_value(diagnostics, line, k, "boolean (0/1)", v),
                }
                true
            }
            "UpsideDown" => {
                match parse_bool_profile(profile, v) {
                    Some(b) => m.upside_down = b,
                    None => invalid_value(diagnostics, line, k, "boolean (0/1)", v),
                }
                true
            }
            "ColourColumnLine" => {
                m.colour_column_line = parse_color(v, true, k, line, diagnostics);
                true
            }
            "ColourBarline" => {
                m.colour_barline = parse_color(v, true, k, line, diagnostics);
                true
            }
            "ColourJudgementLine" => {
                m.colour_judgement_line = parse_color(v, true, k, line, diagnostics);
                true
            }
            "ColourKeyWarning" => {
                m.colour_key_warning = parse_color(v, true, k, line, diagnostics);
                true
            }
            "ColourHold" => {
                m.colour_hold = parse_color(v, true, k, line, diagnostics);
                true
            }
            "ColourBreak" => {
                m.colour_break = parse_color(v, true, k, line, diagnostics);
                true
            }
            _ => false,
        };
        if !handled {
            if k.contains("Colour")
                || k.starts_with("Hit")
                || k.starts_with("Stage")
                || k.starts_with("Key")
                || k.starts_with("Note")
            {
                // Possible optional/unknown map key: keep actionable diagnostic.
                diagnostics.push(Diagnostic::new(
                    Severity::Warning,
                    Some(line),
                    Some(k.as_str()),
                    format!("unknown or unsupported mania key '{k}'; ignored"),
                ));
            } else {
                unknown_key(diagnostics, line, "Mania", k);
            }
        }
    }

    config.mania.push(m);
    pending.clear();
}

// Small parse helpers returning Option are replaced inline via these wrappers.
// (Rust does not allow `?` in the void helper above, so style parsing is
// inlined through `parse_style_value` below.)

fn parse_style_value(v: &str) -> Option<u8> {
    let t = v.trim();
    match t {
        "0" | "Stretch" | "stretch" => Some(0),
        "1" | "Repeat" | "repeat" => Some(1),
        "2" | "RepeatTop" | "repeatTop" => Some(2),
        "3" | "RepeatBottom" | "repeatBottom" => Some(3),
        "4" | "RepeatTopAndBottom" | "repeatTopAndBottom" => Some(4),
        _ => None,
    }
}

fn parse_special_style(v: &str) -> Option<u8> {
    match v.trim().to_ascii_lowercase().as_str() {
        "0" | "none" => Some(0),
        "1" | "left" => Some(1),
        "2" | "right" => Some(2),
        _ => None,
    }
}

fn parse_combo_burst_style(v: &str) -> Option<u8> {
    match v.trim().to_ascii_lowercase().as_str() {
        "0" | "left" => Some(0),
        "1" | "right" => Some(1),
        "2" | "both" | "both-random" => Some(2),
        _ => None,
    }
}

fn parse_opt_i32(
    v: &str,
    line: usize,
    key: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<i32> {
    match v.trim().parse::<i32>() {
        Ok(v) => Some(v),
        Err(_) => {
            invalid_value(diagnostics, line, key, "integer", v);
            None
        }
    }
}

fn set_i32(slot: &mut i32, v: &str, line: usize, key: &str, diagnostics: &mut Vec<Diagnostic>) {
    match v.trim().parse::<i32>() {
        Ok(x) => *slot = x,
        Err(_) => invalid_value(diagnostics, line, key, "integer", v),
    }
}

fn set_f64(slot: &mut f64, v: &str, line: usize, key: &str, diagnostics: &mut Vec<Diagnostic>) {
    match v.trim().parse::<f64>() {
        Ok(x) if x.is_finite() => *slot = x,
        _ => invalid_value(diagnostics, line, key, "number", v),
    }
}

fn set_opt_f64(
    slot: &mut Option<f64>,
    v: &str,
    line: usize,
    key: &str,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match v.trim().parse::<f64>() {
        Ok(x) if x.is_finite() => *slot = Some(x),
        _ => invalid_value(diagnostics, line, key, "number", v),
    }
}

/// Cleans a configuration-supplied relative image path (GAP-P14):
/// trims surrounding whitespace and quotes, normalizes backslashes to `/`,
/// collapses doubled separators, and rejects absolute/`..` paths so config
/// values can never escape the package root.
pub fn clean_config_path(value: &str) -> Result<String, String> {
    let mut s = value.trim();
    if (s.starts_with('"') && s.ends_with('"') && s.len() >= 2)
        || (s.starts_with('\'') && s.ends_with('\'') && s.len() >= 2)
    {
        s = &s[1..s.len() - 1];
    }
    let normalized = s.trim().replace('\\', "/");
    if normalized.starts_with('/') {
        return Err(format!("config image path '{value}' is absolute; ignored"));
    }
    let mut parts: Vec<&str> = Vec::new();
    for part in normalized.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            return Err(format!(
                "config image path '{value}' contains '..'; ignored"
            ));
        }
        parts.push(part);
    }
    if parts.is_empty() {
        return Err(format!("config image path '{value}' is empty; ignored"));
    }
    Ok(parts.join("/"))
}

fn unknown_key(diagnostics: &mut Vec<Diagnostic>, line: usize, section: &str, key: &str) {
    diagnostics.push(Diagnostic::new(
        Severity::Warning,
        Some(line),
        Some(key),
        format!("unknown key '{key}' in [{section}]; ignored"),
    ));
}

fn invalid_value(
    diagnostics: &mut Vec<Diagnostic>,
    line: usize,
    key: &str,
    expected: &str,
    value: &str,
) {
    diagnostics.push(Diagnostic::new(
        Severity::Warning,
        Some(line),
        Some(key),
        format!("invalid {expected} value '{value}' for '{key}'; keeping prior value"),
    ));
}

fn parse_bool(value: &str) -> Option<bool> {
    match value {
        "0" => Some(false),
        "1" => Some(true),
        _ => None,
    }
}

/// Profile-aware boolean parsing: strict/legacy/stable accept only 0/1;
/// the reference profile accepts `true`/`false` and any integer
/// (`Convert.ToInt32 != 0`, GAP-P03).
fn parse_bool_profile(profile: CompatibilityProfile, value: &str) -> Option<bool> {
    let trimmed = value.trim();
    if let Some(b) = parse_bool(trimmed) {
        return Some(b);
    }
    if profile.is_reference() {
        let lower = trimmed.to_ascii_lowercase();
        if lower == "true" {
            return Some(true);
        }
        if lower == "false" {
            return Some(false);
        }
        if let Ok(n) = trimmed.parse::<i64>() {
            return Some(n != 0);
        }
    }
    None
}

#[allow(clippy::too_many_lines)]
fn parse_general_key(
    config: &mut SkinConfig,
    key: &str,
    value: &str,
    line: usize,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let profile = config.profile;
    match key {
        "Name" => config.general.name = Some(value.to_string()),
        "Author" => config.general.author = Some(value.to_string()),
        "Version" => apply_version(config, value, line, diagnostics),
        "AnimationFramerate" => match value.trim().parse::<i32>() {
            Ok(v) => config.general.animation_framerate = v,
            Err(_) => invalid_value(diagnostics, line, key, "integer", value),
        },
        "LayeredHitSounds" => set_bool(
            &mut config.general.layered_hit_sounds,
            key,
            value,
            line,
            diagnostics,
            profile,
        ),
        "CustomComboBurstSounds" => parse_combo_burst_sounds(
            &mut config.general.custom_combo_burst_sounds,
            value,
            line,
            diagnostics,
        ),
        "CursorCentre" => set_bool(
            &mut config.general.cursor_centre,
            key,
            value,
            line,
            diagnostics,
            profile,
        ),
        "CursorExpand" => set_bool(
            &mut config.general.cursor_expand,
            key,
            value,
            line,
            diagnostics,
            profile,
        ),
        "CursorRotate" => set_bool(
            &mut config.general.cursor_rotate,
            key,
            value,
            line,
            diagnostics,
            profile,
        ),
        "CursorTrailRotate" => set_bool(
            &mut config.general.cursor_trail_rotate,
            key,
            value,
            line,
            diagnostics,
            profile,
        ),
        "SliderBallFlip" => set_bool(
            &mut config.general.slider_ball_flip,
            key,
            value,
            line,
            diagnostics,
            profile,
        ),
        "AllowSliderBallTint" => set_bool(
            &mut config.general.allow_slider_ball_tint,
            key,
            value,
            line,
            diagnostics,
            profile,
        ),
        "HitCircleOverlayAboveNumber" => set_bool(
            &mut config.general.hit_circle_overlay_above_number,
            key,
            value,
            line,
            diagnostics,
            profile,
        ),
        "HitCircleOverlayAboveNumer" => {
            diagnostics.push(Diagnostic::new(
                Severity::Warning,
                Some(line),
                Some(key),
                "legacy typo 'HitCircleOverlayAboveNumer' accepted as 'HitCircleOverlayAboveNumber'"
                    .to_string(),
            ));
            set_bool(
                &mut config.general.hit_circle_overlay_above_number,
                key,
                value,
                line,
                diagnostics,
                profile,
            )
        }
        "ComboBurstRandom" => set_bool(
            &mut config.general.combo_burst_random,
            key,
            value,
            line,
            diagnostics,
            profile,
        ),
        "SpinnerFadePlayfield" => set_bool(
            &mut config.general.spinner_fade_playfield,
            key,
            value,
            line,
            diagnostics,
            profile,
        ),
        "SpinnerFrequencyModulate" => set_bool(
            &mut config.general.spinner_frequency_modulate,
            key,
            value,
            line,
            diagnostics,
            profile,
        ),
        "SpinnerNoBlink" => set_bool(
            &mut config.general.spinner_no_blink,
            key,
            value,
            line,
            diagnostics,
            profile,
        ),
        other => unknown_key(diagnostics, line, "General", other),
    }
}

fn parse_combo_burst_sounds(
    slot: &mut Vec<u32>,
    value: &str,
    line: usize,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        slot.clear();
        return;
    }
    if trimmed == "0" || trimmed == "1" {
        diagnostics.push(Diagnostic::new(
            Severity::Warning,
            Some(line),
            Some("CustomComboBurstSounds"),
            format!(
                "CustomComboBurstSounds value '{trimmed}' looks like the legacy boolean form; expected a comma-separated list of positive integers"
            ),
        ));
        if trimmed == "0" {
            slot.clear();
        } else {
            slot.clear();
            slot.push(1);
        }
        return;
    }
    let mut parsed: Vec<u32> = Vec::new();
    for part in trimmed.split(',').map(str::trim) {
        match part.parse::<u32>() {
            Ok(v) if v > 0 => parsed.push(v),
            _ => {
                diagnostics.push(Diagnostic::new(
                    Severity::Warning,
                    Some(line),
                    Some("CustomComboBurstSounds"),
                    format!(
                        "invalid CustomComboBurstSounds entry '{part}'; expected positive integers"
                    ),
                ));
                return;
            }
        }
    }
    *slot = parsed;
}

fn set_bool(
    slot: &mut bool,
    key: &str,
    value: &str,
    line: usize,
    diagnostics: &mut Vec<Diagnostic>,
    profile: CompatibilityProfile,
) {
    match parse_bool_profile(profile, value) {
        Some(v) => *slot = v,
        None => invalid_value(diagnostics, line, key, "boolean (0/1)", value),
    }
}

fn apply_version(
    config: &mut SkinConfig,
    value: &str,
    line: usize,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let value = value.trim();
    if value.eq_ignore_ascii_case("latest") {
        config.declared_version = DeclaredVersion::Latest;
        config.resolved_version = SkinVersion::LATEST;
        config.compat_mode = false;
        diagnostics.push(Diagnostic::new(
            Severity::Info,
            Some(line),
            Some("Version"),
            format!(
                "Version 'latest' resolved to {} at load time",
                SkinVersion::LATEST.as_str()
            ),
        ));
    } else if let Some(v) = SkinVersion::parse(value) {
        config.declared_version = DeclaredVersion::Known(v);
        config.resolved_version = v;
        config.compat_mode = false;
    } else if config.profile.is_reference() {
        if let Ok(decimal) = value.parse::<f64>() {
            if decimal.is_finite() && decimal > 0.0 {
                config.declared_version = DeclaredVersion::Future(value.to_string());
                config.resolved_version = SkinVersion::LATEST;
                config.compat_mode = false;
                diagnostics.push(Diagnostic::new(
                    Severity::Info,
                    Some(line),
                    Some("Version"),
                    format!(
                        "reference profile accepted decimal version '{value}'; clamped to newest supported {}",
                        SkinVersion::LATEST.as_str()
                    ),
                ));
                return;
            }
        }
        // Reference profile silently ignores unparseable values, leaving
        // the template default (1.0) untouched.
    } else {
        config.declared_version = DeclaredVersion::Future(value.to_string());
        config.resolved_version = SkinVersion::LATEST;
        config.compat_mode = true;
        diagnostics.push(Diagnostic::new(
            Severity::Warning,
            Some(line),
            Some("Version"),
            format!(
                "unknown version '{value}'; using newest known version {} in reported compatibility mode",
                SkinVersion::LATEST.as_str()
            ),
        ));
    }
}

/// Parses a comma-separated 8-bit RGB/RGBA color.
///
/// `allow_alpha` encodes the per-setting alpha policy: when false, a
/// fourth component is ignored (alpha forced to 255) with an `Info`
/// diagnostic (fixture F06a). Returns `None` (after recording a
/// `Warning`) when the color is malformed; the caller keeps the prior
/// value and continues with independent lines.
fn parse_color(
    value: &str,
    allow_alpha: bool,
    key: &str,
    line: usize,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<Rgba> {
    let parts: Vec<&str> = value.split(',').map(str::trim).collect();
    if parts.len() != 3 && parts.len() != 4 {
        invalid_value(diagnostics, line, key, "color (R,G,B[,A])", value);
        return None;
    }
    let mut channels = [0u8; 4];
    for (i, part) in parts.iter().enumerate() {
        match part.parse::<u8>() {
            Ok(v) => channels[i] = v,
            Err(_) => {
                invalid_value(diagnostics, line, key, "color channel (0-255)", value);
                return None;
            }
        }
    }
    let alpha = if parts.len() == 4 {
        if allow_alpha {
            channels[3]
        } else {
            diagnostics.push(Diagnostic::new(
                Severity::Info,
                Some(line),
                Some(key),
                format!(
                    "alpha component {} ignored: '{key}' is an RGB-only setting",
                    channels[3]
                ),
            ));
            255
        }
    } else {
        255
    };
    Some(Rgba {
        r: channels[0],
        g: channels[1],
        b: channels[2],
        a: alpha,
    })
}

fn parse_colours_key(
    config: &mut SkinConfig,
    key: &str,
    value: &str,
    line: usize,
    diagnostics: &mut Vec<Diagnostic>,
) {
    // All [Colours] settings implemented here are RGB-only (alpha policy
    // recorded on SkinConfig; fixture F06a).
    let allow_alpha = false;
    match key {
        "Combo1" | "Combo2" | "Combo3" | "Combo4" | "Combo5" | "Combo6" | "Combo7" | "Combo8" => {
            let index = key.as_bytes()[5] - b'1';
            if let Some(c) = parse_color(value, allow_alpha, key, line, diagnostics) {
                config.combo_colors[index as usize] = Some(c);
                if config.profile.is_reference() {
                    config.appended_combo_colors.push(c);
                }
            }
        }
        "SliderBorder" => {
            if let Some(c) = parse_color(value, allow_alpha, key, line, diagnostics) {
                config.slider_border = Some(c);
            }
        }
        "SliderTrackOverride" => {
            if let Some(c) = parse_color(value, allow_alpha, key, line, diagnostics) {
                config.slider_track_override = Some(c);
            }
        }
        "SliderBall" => {
            if let Some(c) = parse_color(value, allow_alpha, key, line, diagnostics) {
                config.slider_ball = Some(c);
            }
        }
        "InputOverlayText" => {
            if let Some(c) = parse_color(value, allow_alpha, key, line, diagnostics) {
                config.input_overlay_text = c;
            }
        }
        "MenuGlow" => {
            if let Some(c) = parse_color(value, allow_alpha, key, line, diagnostics) {
                config.menu_glow = c;
            }
        }
        "SongSelectActiveText" => {
            if let Some(c) = parse_color(value, allow_alpha, key, line, diagnostics) {
                config.song_select_active_text = c;
            }
        }
        "SongSelectInactiveText" => {
            if let Some(c) = parse_color(value, allow_alpha, key, line, diagnostics) {
                config.song_select_inactive_text = c;
            }
        }
        "SpinnerBackground" => {
            if let Some(c) = parse_color(value, allow_alpha, key, line, diagnostics) {
                config.spinner_background = c;
            }
        }
        "StarBreakAdditive" => {
            if let Some(c) = parse_color(value, allow_alpha, key, line, diagnostics) {
                config.star_break_additive = c;
            }
        }
        other => unknown_key(diagnostics, line, "Colours", other),
    }
}

fn parse_fonts_key(
    config: &mut SkinConfig,
    key: &str,
    value: &str,
    line: usize,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match key {
        "HitCirclePrefix" => config.fonts.hit_circle_prefix = value.to_string(),
        "HitCircleOverlap" => match value.parse::<i32>() {
            Ok(v) => config.fonts.hit_circle_overlap = v,
            Err(_) => invalid_value(diagnostics, line, key, "integer", value),
        },
        "ScorePrefix" => config.fonts.score_prefix = value.to_string(),
        "ScoreOverlap" => match value.parse::<i32>() {
            Ok(v) => config.fonts.score_overlap = v,
            Err(_) => invalid_value(diagnostics, line, key, "integer", value),
        },
        "ComboPrefix" => config.fonts.combo_prefix = value.to_string(),
        "ComboOverlap" => match value.parse::<i32>() {
            Ok(v) => config.fonts.combo_overlap = v,
            Err(_) => invalid_value(diagnostics, line, key, "integer", value),
        },
        other => unknown_key(diagnostics, line, "Fonts", other),
    }
}

fn parse_catch_key(
    config: &mut SkinConfig,
    key: &str,
    value: &str,
    line: usize,
    diagnostics: &mut Vec<Diagnostic>,
) {
    // Hyper-dash colors honor alpha (RGBA policy).
    let allow_alpha = true;
    match key {
        "HyperDash" => {
            if let Some(c) = parse_color(value, allow_alpha, key, line, diagnostics) {
                config.catch.hyper_dash = Some(c);
            }
        }
        "HyperDashAfterimage" | "HyperDashAfterImage" => {
            if let Some(c) = parse_color(value, allow_alpha, key, line, diagnostics) {
                config.catch.hyper_dash_afterimage = Some(c);
            }
        }
        "HyperDashFruit" => {
            if let Some(c) = parse_color(value, allow_alpha, key, line, diagnostics) {
                config.catch.hyper_dash_fruit = Some(c);
            }
        }
        other => {
            if config.profile.is_reference() {
                if let Some(c) = parse_color(value, allow_alpha, key, line, diagnostics) {
                    config.catch.custom_colors.push((other.to_string(), c));
                }
            } else {
                unknown_key(diagnostics, line, "CatchTheBeat", other);
            }
        }
    }
}

/// Accumulates one `[Mania]` section line; the section is processed
/// when it ends (see [`flush_mania_section`]).
fn parse_mania_key(
    pending: &mut Vec<(String, String, usize)>,
    key: &str,
    value: &str,
    line: usize,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if pending.len() >= MAX_MANIA_PENDING_LINES {
        diagnostics.push(Diagnostic::new(
            Severity::Warning,
            Some(line),
            Some(key),
            "too many pending mania lines; section discarded".to_string(),
        ));
        pending.clear();
        return;
    }
    pending.push((key.to_string(), value.to_string(), line));
}

/// Parses a 0-based column index with an optional single-letter part
/// suffix (`H`/`L`/`T`/`D`), bounded by `keys`.
fn parse_mania_indexed(suffix: &str, keys: u32) -> Result<(usize, Option<char>), String> {
    let split = suffix
        .char_indices()
        .find(|(_, c)| !c.is_ascii_digit())
        .map(|(i, _)| i)
        .unwrap_or(suffix.len());
    let digits = &suffix[..split];
    if digits.is_empty() {
        return Err(format!(
            "mania column key suffix '{suffix}' has no column index"
        ));
    }
    let rest = &suffix[split..];
    let part = if rest.is_empty() {
        None
    } else if rest.len() == 1 {
        let ch = rest.chars().next().unwrap();
        if matches!(ch, 'H' | 'L' | 'T' | 'D') {
            Some(ch)
        } else {
            return Err(format!(
                "mania column key suffix '{suffix}' uses an unsupported part letter"
            ));
        }
    } else {
        return Err(format!(
            "mania column key suffix '{suffix}' is malformed; ignored"
        ));
    };
    let col: usize = digits
        .parse()
        .map_err(|_| format!("mania column index '{digits}' is not a valid number"))?;
    if col >= keys as usize {
        return Err(format!(
            "mania column index {col} is out of bounds for {keys}K; ignored"
        ));
    }
    Ok((col, part))
}

fn parse_mania_column(suffix: &str, keys: u32) -> Result<usize, String> {
    let (col, part) = parse_mania_indexed(suffix, keys)?;
    if part.is_some() {
        return Err(format!(
            "mania column key suffix '{suffix}' uses an unsupported part variant; ignored"
        ));
    }
    Ok(col)
}

/// Mania `Colour#`/`ColourLight#` are 1-based in the reference lookup
/// (`Colour{N+1}`); maps key index 1..=keys to column 0..keys.
fn parse_mania_colour_index(suffix: &str, keys: u32) -> Result<usize, String> {
    let n: u32 = suffix
        .parse()
        .map_err(|_| format!("mania colour index '{suffix}' is not a valid number"))?;
    if n == 0 || n > keys {
        return Err(format!(
            "mania colour index {n} is out of bounds for {keys}K (1-based); ignored"
        ));
    }
    Ok((n - 1) as usize)
}

fn parse_mania_int_array(
    value: &str,
    capacity: usize,
    line: usize,
    key: &str,
    profile: CompatibilityProfile,
    out: &mut [i32],
    diagnostics: &mut Vec<Diagnostic>,
) {
    let raw: Vec<&str> = value.split(',').map(str::trim).collect();
    if raw.len() > MAX_MANIA_ARRAY_ENTRIES {
        diagnostics.push(Diagnostic::new(
            Severity::Warning,
            Some(line),
            Some(key),
            format!(
                "{key} has {} entries; only the first {} are read",
                raw.len(),
                MAX_MANIA_ARRAY_ENTRIES
            ),
        ));
    }
    for (i, part) in raw.iter().take(MAX_MANIA_ARRAY_ENTRIES).enumerate() {
        if i >= capacity {
            diagnostics.push(Diagnostic::new(
                Severity::Warning,
                Some(line),
                Some(key),
                format!(
                    "{key} entry {} exceeds the {capacity} column bound; ignored",
                    i + 1
                ),
            ));
            break;
        }
        match part.parse::<i32>() {
            Ok(v) => out[i] = v,
            Err(_) => {
                if profile.is_reference() {
                    out[i] = 0;
                    diagnostics.push(Diagnostic::new(
                        Severity::Info,
                        Some(line),
                        Some(key),
                        format!("reference profile: invalid {key} entry '{part}' read as 0"),
                    ));
                } else {
                    diagnostics.push(Diagnostic::new(
                        Severity::Warning,
                        Some(line),
                        Some(key),
                        format!(
                            "invalid {key} entry '{part}'; keeping default (strict profile: not silently zero)"
                        ),
                    ));
                }
            }
        }
    }
}

fn parse_mania_float_array(
    value: &str,
    capacity: usize,
    line: usize,
    key: &str,
    profile: CompatibilityProfile,
    out: &mut [f64],
    diagnostics: &mut Vec<Diagnostic>,
) {
    let raw: Vec<&str> = value.split(',').map(str::trim).collect();
    if raw.len() > MAX_MANIA_ARRAY_ENTRIES {
        diagnostics.push(Diagnostic::new(
            Severity::Warning,
            Some(line),
            Some(key),
            format!(
                "{key} has {} entries; only the first {} are read",
                raw.len(),
                MAX_MANIA_ARRAY_ENTRIES
            ),
        ));
    }
    for (i, part) in raw.iter().take(MAX_MANIA_ARRAY_ENTRIES).enumerate() {
        if i >= capacity {
            diagnostics.push(Diagnostic::new(
                Severity::Warning,
                Some(line),
                Some(key),
                format!(
                    "{key} entry {} exceeds the {capacity} column bound; ignored",
                    i + 1
                ),
            ));
            break;
        }
        match part.parse::<f64>() {
            Ok(v) if v.is_finite() => out[i] = v,
            _ => {
                if profile.is_reference() {
                    out[i] = 0.0;
                    diagnostics.push(Diagnostic::new(
                        Severity::Info,
                        Some(line),
                        Some(key),
                        format!("reference profile: invalid {key} entry '{part}' read as 0"),
                    ));
                } else {
                    diagnostics.push(Diagnostic::new(
                        Severity::Warning,
                        Some(line),
                        Some(key),
                        format!(
                            "invalid {key} entry '{part}'; keeping default (strict profile: not silently zero)"
                        ),
                    ));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limits() -> ParseLimits {
        ParseLimits::default()
    }

    fn parse(text: &str) -> (SkinConfig, Vec<Diagnostic>) {
        parse_skin_ini(text, &limits())
    }

    fn warnings(diags: &[Diagnostic]) -> Vec<&Diagnostic> {
        diags
            .iter()
            .filter(|d| d.severity == Severity::Warning)
            .collect()
    }

    #[test]
    fn empty_ini_is_version_1_0_with_defaults() {
        // F00: empty INI -> 1.0, defaults, no fatal issue.
        let (config, diags) = parse("");
        assert_eq!(config.declared_version, DeclaredVersion::Unspecified);
        assert_eq!(config.resolved_version, SkinVersion::V1_0);
        assert!(!config.compat_mode);
        assert!(config.general.layered_hit_sounds);
        assert!(config.general.cursor_centre);
        assert_eq!(config.fonts.hit_circle_prefix, "default");
        assert_eq!(config.fonts.score_prefix, "score");
        assert!(config.combo_colors.iter().all(Option::is_none));
        assert!(diags.is_empty(), "unexpected diagnostics: {diags:?}");
    }

    #[test]
    fn absent_ini_resolves_latest_with_info() {
        // F01: no skin.ini -> resolved latest (2.7) + info diagnostic.
        let (config, diags) = SkinConfig::absent_ini();
        assert_eq!(config.declared_version, DeclaredVersion::AbsentIni);
        assert_eq!(config.resolved_version, SkinVersion::V2_7);
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].severity, Severity::Info);
    }

    #[test]
    fn version_key_parsing() {
        // F02a: explicit version.
        let (config, _) = parse("[General]\nVersion: 2.0\n");
        assert_eq!(config.resolved_version, SkinVersion::V2_0);
        assert_eq!(
            config.declared_version,
            DeclaredVersion::Known(SkinVersion::V2_0)
        );
        assert!(!config.compat_mode);

        // F02b: latest resolves and is recorded.
        let (config, diags) = parse("[General]\nVersion: latest\n");
        assert_eq!(config.resolved_version, SkinVersion::V2_7);
        assert_eq!(config.declared_version, DeclaredVersion::Latest);
        assert!(diags.iter().any(|d| d.severity == Severity::Info));

        // Future/unknown version: warning + newest known in compat mode.
        let (config, diags) = parse("[General]\nVersion: 99.0\n");
        assert_eq!(config.resolved_version, SkinVersion::V2_7);
        assert!(config.compat_mode);
        assert_eq!(
            config.declared_version,
            DeclaredVersion::Future("99.0".to_string())
        );
        assert!(warnings(&diags).iter().any(|d| d.line == Some(2)));

        let (config, diags) = parse("[General]\nVersion: banana\n");
        assert!(config.compat_mode);
        assert!(!warnings(&diags).is_empty());
    }

    #[test]
    fn present_ini_without_version_is_1_0() {
        let (config, _) = parse("[General]\nCursorCentre: 0\n");
        assert_eq!(config.resolved_version, SkinVersion::V1_0);
        assert!(!config.general.cursor_centre);
    }

    #[test]
    fn sections_are_case_sensitive() {
        // [Colors] is not [Colours] (SK-F08).
        let (config, diags) = parse("[Colors]\nCombo1: 1,2,3\n");
        assert!(config.combo_colors.iter().all(Option::is_none));
        assert!(warnings(&diags)
            .iter()
            .any(|d| d.message.contains("unknown section")));

        let (config, diags) = parse("[colours]\nCombo1: 1,2,3\n");
        assert!(config.combo_colors.iter().all(Option::is_none));
        assert!(!warnings(&diags).is_empty());

        // Correct spelling works.
        let (config, _) = parse("[Colours]\nCombo1: 1,2,3\n");
        assert_eq!(
            config.combo_colors[0],
            Some(Rgba {
                r: 1,
                g: 2,
                b: 3,
                a: 255
            })
        );
    }

    #[test]
    fn parsing_starts_in_general() {
        let (config, _) = parse("CursorCentre: 0\n");
        assert!(!config.general.cursor_centre);
    }

    #[test]
    fn first_colon_split_and_trimming() {
        // SK-F09: split at first ':'; value keeps later colons.
        let (config, _) = parse("[General]\nName:  a: b  \n");
        assert_eq!(config.general.name.as_deref(), Some("a: b"));
    }

    #[test]
    fn full_line_comments_and_blank_lines_skipped() {
        let (config, diags) =
            parse("// comment\n   // indented comment\n\n[General]\n// x\nCursorCentre: 0\n");
        assert!(!config.general.cursor_centre);
        assert!(diags.is_empty(), "unexpected: {diags:?}");
    }

    #[test]
    fn inline_comment_is_part_of_value() {
        // OPEN-02: only full-line comments are stripped in this profile.
        let (config, diags) = parse("[General]\nCursorCentre: 0 // note\n");
        // "0 // note" is not a valid bool -> prior value kept + warning.
        assert!(config.general.cursor_centre);
        assert!(!warnings(&diags).is_empty());
    }

    #[test]
    fn unknown_section_isolates_keys_but_later_valid_settings_parse() {
        // F09a.
        let (config, diags) = parse("[Bogus]\nCursorCentre: 0\n[General]\nCursorCentre: 0\n");
        assert!(!config.general.cursor_centre);
        let w = warnings(&diags);
        assert_eq!(
            w.len(),
            1,
            "expected exactly the unknown-section warning: {diags:?}"
        );
        assert!(w[0].message.contains("[Bogus]"));
    }

    #[test]
    fn unknown_key_is_diagnosed_and_isolated() {
        let (config, diags) = parse("[General]\nNotAKey: 5\nCursorCentre: 0\n");
        assert!(!config.general.cursor_centre);
        assert!(warnings(&diags)
            .iter()
            .any(|d| d.key.as_deref() == Some("NotAKey")));
    }

    #[test]
    fn invalid_typed_value_keeps_prior_and_continues() {
        let (config, diags) =
            parse("[General]\nCursorCentre: 0\nCursorCentre: 7\nLayeredHitSounds: 0\n");
        // Duplicate scalar: last *successfully parsed* value wins; the
        // invalid '7' keeps the prior parsed value (false).
        assert!(!config.general.cursor_centre);
        assert!(!config.general.layered_hit_sounds);
        let w = warnings(&diags);
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].line, Some(3));
        assert_eq!(w[0].key.as_deref(), Some("CursorCentre"));
    }

    #[test]
    fn duplicate_scalar_last_wins() {
        let (config, diags) = parse("[General]\nCursorCentre: 0\nCursorCentre: 1\n");
        assert!(config.general.cursor_centre);
        assert!(diags.is_empty());
    }

    #[test]
    fn line_without_colon_is_diagnosed() {
        let (_, diags) = parse("[General]\nno colon here\nCursorCentre: 0\n");
        assert!(warnings(&diags).iter().any(|d| d.line == Some(2)));
    }

    #[test]
    fn bom_is_tolerated() {
        let (config, diags) = parse("\u{FEFF}[General]\nCursorCentre: 0\n");
        assert!(!config.general.cursor_centre);
        assert!(diags.is_empty());
    }

    #[test]
    fn combo_colors_rgb_only_alpha_ignored() {
        // F06a: Combo1: 1,2,3,4 in an RGB-only context -> (1,2,3,255).
        let (config, diags) = parse("[Colours]\nCombo1: 1,2,3,4\n");
        assert_eq!(
            config.combo_colors[0],
            Some(Rgba {
                r: 1,
                g: 2,
                b: 3,
                a: 255
            })
        );
        assert!(diags.iter().any(|d| d.severity == Severity::Info));
    }

    #[test]
    fn combo_color_indices_1_to_8() {
        let ini = "[Colours]\nCombo1: 1,1,1\nCombo8: 8,8,8\nCombo9: 9,9,9\n";
        let (config, diags) = parse(ini);
        assert_eq!(config.combo_colors[0].unwrap().r, 1);
        assert_eq!(config.combo_colors[7].unwrap().r, 8);
        assert!(warnings(&diags)
            .iter()
            .any(|d| d.key.as_deref() == Some("Combo9")));
    }

    #[test]
    fn invalid_color_rejected_line_isolated() {
        // F09b: invalid color on one line; valid color on the next.
        let (config, diags) = parse("[Colours]\nCombo1: 1,2\nCombo2: 4,5,6\n");
        assert!(config.combo_colors[0].is_none());
        assert_eq!(
            config.combo_colors[1],
            Some(Rgba {
                r: 4,
                g: 5,
                b: 6,
                a: 255
            })
        );
        let w = warnings(&diags);
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].line, Some(2));
    }

    #[test]
    fn out_of_range_color_channel_rejected() {
        let (config, diags) = parse("[Colours]\nCombo1: 1,2,300\n");
        assert!(config.combo_colors[0].is_none());
        assert!(!warnings(&diags).is_empty());
    }

    #[test]
    fn catch_colors_honor_alpha() {
        let (config, _) = parse("[CatchTheBeat]\nHyperDash: 1,2,3,4\n");
        assert_eq!(
            config.catch.hyper_dash,
            Some(Rgba {
                r: 1,
                g: 2,
                b: 3,
                a: 4
            })
        );
    }

    #[test]
    fn cursor_centre_fixture() {
        // F06b.
        let (config, _) = parse("[General]\nCursorCentre: 0\n");
        assert!(!config.general.cursor_centre);
        let (config, _) = parse("[General]\nCursorCentre: 1\n");
        assert!(config.general.cursor_centre);
    }

    #[test]
    fn font_prefix_and_overlap_fixture() {
        // F06c.
        let (config, _) = parse("[Fonts]\nHitCirclePrefix: custom\nHitCircleOverlap: -2\n");
        assert_eq!(config.fonts.hit_circle_prefix, "custom");
        assert_eq!(config.fonts.hit_circle_overlap, -2);
    }

    #[test]
    fn numbers_are_invariant_culture() {
        // A locale-style decimal comma is not an integer.
        let (config, diags) = parse("[General]\nAnimationFramerate: 1,5\n");
        assert_eq!(config.general.animation_framerate, 0);
        assert!(!warnings(&diags).is_empty());
        // Negative integers parse for overlaps.
        let (config, _) = parse("[Fonts]\nScoreOverlap: -16\n");
        assert_eq!(config.fonts.score_overlap, -16);
    }

    #[test]
    fn mania_exact_keycount_selection_and_defaults() {
        // F07a: Keys: 4 with two column widths; missing entries default.
        let ini = "[Mania]\nKeys: 4\nColumnWidth: 65,66\nNoteImage0: note0.png\n";
        let (config, diags) = parse(ini);
        assert!(diags.is_empty(), "unexpected: {diags:?}");
        let m = config.mania_config(4).expect("4K config");
        assert_eq!(m.keys, 4);
        assert_eq!(m.column_widths, vec![65, 66, 30, 30]);
        assert_eq!(m.note_images[0].as_deref(), Some("note0.png"));
        assert!(m.note_images[1].is_none());
        assert!(config.mania_config(5).is_none());
    }

    #[test]
    fn mania_excess_array_entries_ignored_with_warning() {
        // F07b: width list longer than the column count.
        let ini = "[Mania]\nKeys: 2\nColumnWidth: 10,20,30,40\n";
        let (config, diags) = parse(ini);
        let m = config.mania_config(2).unwrap();
        assert_eq!(m.column_widths, vec![10, 20]);
        assert!(warnings(&diags)
            .iter()
            .any(|d| d.message.contains("exceeds the 2 column bound")));
    }

    #[test]
    fn mania_duplicate_keycount_first_wins() {
        // F07c: two Keys: 4 sections; first configuration remains.
        let ini = "[Mania]\nKeys: 4\nColumnWidth: 11,11,11,11\n[Mania]\nKeys: 4\nColumnWidth: 22,22,22,22\n";
        let (config, diags) = parse(ini);
        assert_eq!(config.mania.len(), 1);
        assert_eq!(
            config.mania_config(4).unwrap().column_widths,
            vec![11, 11, 11, 11]
        );
        assert!(warnings(&diags)
            .iter()
            .any(|d| d.message.contains("duplicate mania keycount 4")));
    }

    #[test]
    fn mania_multiple_keycounts_coexist() {
        let ini = "[Mania]\nKeys: 4\nColumnWidth: 1,2,3,4\n[Mania]\nKeys: 7\nColumnWidth: 5,6,7\n";
        let (config, diags) = parse(ini);
        assert!(diags.is_empty(), "unexpected: {diags:?}");
        assert_eq!(config.mania.len(), 2);
        assert_eq!(
            config.mania_config(7).unwrap().column_widths,
            vec![5, 6, 7, 30, 30, 30, 30]
        );
    }

    #[test]
    fn mania_out_of_bounds_column_and_invalid_array_entry() {
        let ini = "[Mania]\nKeys: 2\nNoteImage5: x.png\nColumnWidth: 10,abc\n";
        let (config, diags) = parse(ini);
        let m = config.mania_config(2).unwrap();
        assert!(m.note_images.iter().all(Option::is_none));
        assert_eq!(m.column_widths, vec![10, 30]);
        let w = warnings(&diags);
        assert_eq!(w.len(), 2, "expected two warnings: {diags:?}");
    }

    #[test]
    fn mania_orphan_lines_without_keys_discarded() {
        let ini = "[Mania]\nColumnWidth: 1,2\n[General]\nCursorCentre: 0\n";
        let (config, diags) = parse(ini);
        assert!(config.mania.is_empty());
        assert!(!config.general.cursor_centre);
        assert!(warnings(&diags)
            .iter()
            .any(|d| d.message.contains("without a 'Keys:' key")));
    }

    #[test]
    fn mania_invalid_keys_value_discards_pending() {
        let ini = "[Mania]\nColumnWidth: 1,2\nKeys: 99\n";
        let (config, diags) = parse(ini);
        assert!(config.mania.is_empty());
        assert!(!warnings(&diags).is_empty());
    }

    #[test]
    fn limits_are_enforced_with_error_severity() {
        // Total byte limit.
        let tight = ParseLimits {
            max_ini_bytes: 8,
            ..limits()
        };
        let (_, diags) = parse_skin_ini("[General]\nCursorCentre: 0\n", &tight);
        assert!(diags.iter().any(|d| d.severity == Severity::Error));

        // Line byte limit: offending line skipped, others parse.
        let tight = ParseLimits {
            max_line_bytes: 16,
            ..limits()
        };
        let (config, diags) = parse_skin_ini(
            "[General]\nCursorCentre: 0\nName: a-very-long-name\n",
            &tight,
        );
        assert!(diags
            .iter()
            .any(|d| d.severity == Severity::Error && d.line == Some(3)));
        assert!(!config.general.cursor_centre);
        assert!(config.general.name.is_none());

        // Line count limit.
        let tight = ParseLimits {
            max_lines: 2,
            ..limits()
        };
        let (config, diags) = parse_skin_ini("[General]\nCursorCentre: 0\nName: x\n", &tight);
        assert!(diags.iter().any(|d| d.severity == Severity::Error));
        assert!(!config.general.cursor_centre);
        assert!(config.general.name.is_none());
    }

    #[test]
    fn combo_color_modulo_over_available_colors() {
        let mut config = SkinConfig::default();
        config.combo_colors[0] = Some(Rgba {
            r: 10,
            g: 0,
            b: 0,
            a: 255,
        });
        config.combo_colors[1] = Some(Rgba {
            r: 20,
            g: 0,
            b: 0,
            a: 255,
        });
        // Index modulo the available (configured) count.
        assert_eq!(combo_color(&config, 0).r, 10);
        assert_eq!(combo_color(&config, 1).r, 20);
        assert_eq!(combo_color(&config, 2).r, 10);
        assert_eq!(combo_color(&config, 5).r, 20);

        // No configured colors -> original default list modulo its length.
        let config = SkinConfig::default();
        assert_eq!(combo_color(&config, 0), DEFAULT_COMBO_COLORS[0]);
        assert_eq!(combo_color(&config, 4), DEFAULT_COMBO_COLORS[0]);
        assert_eq!(combo_color(&config, 5), DEFAULT_COMBO_COLORS[1]);
    }

    #[test]
    fn config_encoding_is_deterministic_and_sensitive() {
        let (a, _) = parse("[General]\nVersion: 2.5\nCursorCentre: 0\n");
        let (b, _) = parse("[General]\nVersion: 2.5\nCursorCentre: 0\n");
        let (c, _) = parse("[General]\nVersion: 2.5\nCursorCentre: 1\n");
        let enc = |cfg: &SkinConfig| {
            let mut e = HashEncoder::new();
            cfg.encode(&mut e);
            e.finish()
        };
        assert_eq!(enc(&a), enc(&b));
        assert_ne!(enc(&a), enc(&c));
    }
}
