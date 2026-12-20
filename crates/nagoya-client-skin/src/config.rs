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
    /// `CustomComboBurstSounds` — default false.
    pub custom_combo_burst_sounds: bool,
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
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            name: None,
            author: None,
            animation_framerate: 0,
            layered_hit_sounds: true,
            custom_combo_burst_sounds: false,
            cursor_centre: true,
            cursor_expand: true,
            cursor_rotate: true,
            slider_ball_flip: true,
            allow_slider_ball_tint: false,
            hit_circle_overlay_above_number: true,
        }
    }
}

/// Typed `[Fonts]` settings ([OBSERVED-PUB] wiki `Skinning/skin.ini`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontSettings {
    /// `HitCirclePrefix` — default `default`.
    pub hit_circle_prefix: String,
    /// `HitCircleOverlap` — signed overlap in pixels; default 0.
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
            hit_circle_overlap: 0,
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
    /// `HyperDashAfterimage` — afterimage color (RGBA allowed).
    pub hyper_dash_afterimage: Option<Rgba>,
    /// `HyperDashFruit` — fruit trail color (RGBA allowed).
    pub hyper_dash_fruit: Option<Rgba>,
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
#[derive(Debug, Clone, PartialEq, Eq)]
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
}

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
#[derive(Debug, Clone, PartialEq, Eq)]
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
    /// little-endian via [`HashEncoder`]; no float formatting.
    pub fn encode(&self, enc: &mut HashEncoder) {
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
        enc.write_bool(self.general.custom_combo_burst_sounds);
        enc.write_bool(self.general.cursor_centre);
        enc.write_bool(self.general.cursor_expand);
        enc.write_bool(self.general.cursor_rotate);
        enc.write_bool(self.general.slider_ball_flip);
        enc.write_bool(self.general.allow_slider_ball_tint);
        enc.write_bool(self.general.hit_circle_overlay_above_number);
        // Colours.
        for c in &self.combo_colors {
            encode_opt_rgba(enc, *c);
        }
        encode_opt_rgba(enc, self.slider_border);
        encode_opt_rgba(enc, self.slider_track_override);
        encode_opt_rgba(enc, self.slider_ball);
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
        // Mania.
        enc.write_u32(self.mania.len() as u32);
        for m in &self.mania {
            enc.write_u32(m.keys);
            enc.write_u32(m.column_widths.len() as u32);
            for w in &m.column_widths {
                enc.write_i32(*w);
            }
            for img in m.note_images.iter().chain(m.key_images.iter()) {
                match img {
                    Some(s) => {
                        enc.write_bool(true);
                        enc.write_str(s);
                    }
                    None => enc.write_bool(false),
                }
            }
        }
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
/// number of *available* colors. When the skin configures no combo
/// colors, the original nagoya! default list [`DEFAULT_COMBO_COLORS`]
/// is used ([PROPOSED]).
pub fn combo_color(config: &SkinConfig, index: usize) -> Rgba {
    let configured: Vec<Rgba> = config.combo_colors.iter().flatten().copied().collect();
    let list: &[Rgba] = if configured.is_empty() {
        &DEFAULT_COMBO_COLORS
    } else {
        &configured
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

/// Parses `skin.ini` text within `limits`, returning the typed
/// configuration and all diagnostics.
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
    let mut config = SkinConfig::default();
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
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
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
                        diagnostics.push(Diagnostic::new(
                            Severity::Warning,
                            Some(line_no),
                            None,
                            format!("unknown section [{other}]; its keys are isolated"),
                        ));
                        Section::Unknown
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

    let mut column_widths = vec![DEFAULT_MANIA_COLUMN_WIDTH; keys as usize];
    let mut note_images: Vec<Option<String>> = vec![None; keys as usize];
    let mut key_images: Vec<Option<String>> = vec![None; keys as usize];

    for (idx, (k, v, l)) in pending.iter().enumerate() {
        if k == "Keys" {
            if idx != keys_pos {
                diagnostics.push(Diagnostic::new(
                    Severity::Warning,
                    Some(*l),
                    Some("Keys"),
                    "multiple 'Keys:' lines in one [Mania] section; the first wins".to_string(),
                ));
            }
            continue;
        }
        if k == "ColumnWidth" {
            parse_mania_width_array(v, keys, *l, &mut column_widths, diagnostics);
        } else if let Some(col) = k.strip_prefix("NoteImage") {
            match parse_mania_column(col, keys) {
                Ok(idx) => note_images[idx] = Some(v.clone()),
                Err(reason) => diagnostics.push(Diagnostic::new(
                    Severity::Warning,
                    Some(*l),
                    Some(k.as_str()),
                    reason,
                )),
            }
        } else if let Some(col) = k.strip_prefix("KeyImage") {
            match parse_mania_column(col, keys) {
                Ok(idx) => key_images[idx] = Some(v.clone()),
                Err(reason) => diagnostics.push(Diagnostic::new(
                    Severity::Warning,
                    Some(*l),
                    Some(k.as_str()),
                    reason,
                )),
            }
        } else {
            unknown_key(diagnostics, *l, "Mania", k);
        }
    }

    config.mania.push(ManiaKeyConfig {
        keys,
        column_widths,
        note_images,
        key_images,
    });
    pending.clear();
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

fn parse_general_key(
    config: &mut SkinConfig,
    key: &str,
    value: &str,
    line: usize,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match key {
        "Name" => config.general.name = Some(value.to_string()),
        "Author" => config.general.author = Some(value.to_string()),
        "Version" => apply_version(config, value, line, diagnostics),
        "AnimationFramerate" => match value.parse::<i32>() {
            Ok(v) => config.general.animation_framerate = v,
            Err(_) => invalid_value(diagnostics, line, key, "integer", value),
        },
        "LayeredHitSounds" => set_bool(
            &mut config.general.layered_hit_sounds,
            key,
            value,
            line,
            diagnostics,
        ),
        "CustomComboBurstSounds" => set_bool(
            &mut config.general.custom_combo_burst_sounds,
            key,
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
        ),
        "CursorExpand" => set_bool(
            &mut config.general.cursor_expand,
            key,
            value,
            line,
            diagnostics,
        ),
        "CursorRotate" => set_bool(
            &mut config.general.cursor_rotate,
            key,
            value,
            line,
            diagnostics,
        ),
        "SliderBallFlip" => set_bool(
            &mut config.general.slider_ball_flip,
            key,
            value,
            line,
            diagnostics,
        ),
        "AllowSliderBallTint" => set_bool(
            &mut config.general.allow_slider_ball_tint,
            key,
            value,
            line,
            diagnostics,
        ),
        "HitCircleOverlayAboveNumber" => set_bool(
            &mut config.general.hit_circle_overlay_above_number,
            key,
            value,
            line,
            diagnostics,
        ),
        other => unknown_key(diagnostics, line, "General", other),
    }
}

fn set_bool(
    slot: &mut bool,
    key: &str,
    value: &str,
    line: usize,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match parse_bool(value) {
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
        "HyperDashAfterimage" => {
            if let Some(c) = parse_color(value, allow_alpha, key, line, diagnostics) {
                config.catch.hyper_dash_afterimage = Some(c);
            }
        }
        "HyperDashFruit" => {
            if let Some(c) = parse_color(value, allow_alpha, key, line, diagnostics) {
                config.catch.hyper_dash_fruit = Some(c);
            }
        }
        other => unknown_key(diagnostics, line, "CatchTheBeat", other),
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

/// Parses the column suffix of `NoteImage{N}`/`KeyImage{N}` (0-based,
/// bounded by `keys`). Hold-part suffixes (H/L/T) are not yet supported
/// and are reported (documented gap, OPEN-08).
fn parse_mania_column(suffix: &str, keys: u32) -> Result<usize, String> {
    let digits: String = suffix.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return Err(format!(
            "mania column key suffix '{suffix}' has no column index"
        ));
    }
    if digits.len() != suffix.len() {
        return Err(format!(
            "mania column key suffix '{suffix}' uses an unsupported hold-part variant; ignored"
        ));
    }
    let col: usize = digits
        .parse()
        .map_err(|_| format!("mania column index '{digits}' is not a valid number"))?;
    if col >= keys as usize {
        return Err(format!(
            "mania column index {col} is out of bounds for {keys}K; ignored"
        ));
    }
    Ok(col)
}

fn parse_mania_width_array(
    value: &str,
    keys: u32,
    line: usize,
    out: &mut [i32],
    diagnostics: &mut Vec<Diagnostic>,
) {
    let raw: Vec<&str> = value.split(',').map(str::trim).collect();
    if raw.len() > MAX_MANIA_ARRAY_ENTRIES {
        diagnostics.push(Diagnostic::new(
            Severity::Warning,
            Some(line),
            Some("ColumnWidth"),
            format!(
                "ColumnWidth has {} entries; only the first {} are read",
                raw.len(),
                MAX_MANIA_ARRAY_ENTRIES
            ),
        ));
    }
    for (i, part) in raw.iter().take(MAX_MANIA_ARRAY_ENTRIES).enumerate() {
        if i >= keys as usize {
            diagnostics.push(Diagnostic::new(
                Severity::Warning,
                Some(line),
                Some("ColumnWidth"),
                format!(
                    "ColumnWidth entry {} exceeds the {keys} column bound; ignored",
                    i + 1
                ),
            ));
            break;
        }
        match part.parse::<i32>() {
            Ok(v) => out[i] = v,
            Err(_) => diagnostics.push(Diagnostic::new(
                Severity::Warning,
                Some(line),
                Some("ColumnWidth"),
                format!("invalid ColumnWidth entry '{part}'; keeping default (strict profile: not silently zero)"),
            )),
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
