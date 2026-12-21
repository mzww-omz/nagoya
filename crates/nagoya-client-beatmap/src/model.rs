//! Public beatmap model types.
//!
//! The shapes are the binding client-foundation contract
//! (`nagoya-client-beatmap` section of the wave coordination doc);
//! field semantics follow the public osu! file format documentation
//! ([OBSERVED-PUB] osu! wiki "osu (file format)", collected in
//! `docs/research/client/rulesets.md` §4).
//!
//! Note on `f64` fields ([PROPOSED] contract §2): `f64` values are
//! retained here only because the binding contract declares them; they
//! are never hashed or compared for determinism in this crate.
//! Gameplay converts them to fixed representations at its boundary.

use md5::Digest;

/// Settings from the `[General]` section.
#[derive(Debug, Clone, PartialEq)]
pub struct GeneralSection {
    /// `AudioFilename` — audio file name relative to the package root.
    pub audio_filename: String,
    /// `AudioLeadIn` in whole milliseconds ([OBSERVED-PUB] integer field).
    pub lead_in_ms: i64,
    /// `Countdown` value (0–3 in practice; stored as parsed).
    pub countdown: i64,
    /// `SampleSet` name, e.g. `"Normal"`, `"Soft"`, `"Drum"`.
    pub sample_set: String,
    /// `StackLeniency` multiplier.
    pub stack_leniency: f64,
    /// `Mode`: 0 = osu!, 1 = taiko, 2 = catch, 3 = mania
    /// ([OBSERVED-PUB] osu! wiki).
    pub mode: u8,
    /// `LetterboxInBreaks` flag.
    pub letterbox: bool,
    /// `WidescreenStoryboard` flag.
    pub widescreen: bool,
}

/// Settings from the `[Metadata]` section.
#[derive(Debug, Clone, PartialEq)]
pub struct MetadataSection {
    /// `Title` (the non-Unicode variant; `TitleUnicode` is not retained
    /// by the binding contract).
    pub title: String,
    /// `Artist` (the non-Unicode variant).
    pub artist: String,
    /// `Creator` (mapper name).
    pub creator: String,
    /// `Version` (difficulty name).
    pub version: String,
    /// `Source`.
    pub source: String,
    /// `Tags` (space-separated, stored raw).
    pub tags: String,
    /// `BeatmapID`; -1 when absent ([PROPOSED] default, matching the
    /// stable "unknown id" convention).
    pub beatmap_id: i64,
    /// `BeatmapSetID`; -1 when absent ([PROPOSED] default).
    pub beatmapset_id: i64,
}

/// Settings from the `[Difficulty]` section.
#[derive(Debug, Clone, PartialEq)]
pub struct DifficultySection {
    /// `HPDrainRate` (HP).
    pub hp: f64,
    /// `CircleSize` (CS).
    pub cs: f64,
    /// `OverallDifficulty` (OD).
    pub od: f64,
    /// `ApproachRate` (AR); falls back to `od` when the key is absent
    /// ([OBSERVED-PUB] stable fallback for older file formats, mirrored
    /// by the server-side reader in `nagoya-beatmaps`).
    pub ar: f64,
    /// `SliderMultiplier`.
    pub slider_multiplier: f64,
    /// `SliderTickRate`.
    pub slider_tick_rate: f64,
}

/// One line of the `[TimingPoints]` section.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimingPoint {
    /// Point time on the beatmap timeline, parsed EXACTLY from the
    /// decimal-millisecond field via [`crate::parse_decimal_ms_to_ns`].
    pub time_ns: i64,
    /// `beatLength` in milliseconds as written in the file; negative
    /// values mark inherited (SV) points in older files
    /// ([OBSERVED-PUB] osu! wiki). Retained as `f64` per the binding
    /// contract; never hashed here.
    pub beat_length_ms: f64,
    /// `uninherited` flag (field index 6). When the field is absent
    /// (older files) it is inferred from the sign of `beat_length_ms`:
    /// non-negative means uninherited ([OBSERVED-PUB] osu! wiki).
    pub uninherited: bool,
}

/// A parsed hit object line from the `[HitObjects]` section.
///
/// The line type bitfield is [OBSERVED-PUB] (osu! wiki): bit 0 (1) =
/// circle, bit 1 (2) = slider, bit 2 (4) = new combo, bit 3 (8) =
/// spinner, bits 4–6 (16/32/64) = combo colour skip, bit 7 (128) =
/// mania hold note. Exactly one of the circle/slider/spinner/hold bits
/// must be set. Parsing is syntactic and mode-agnostic: objects of all
/// four kinds are parsed for every mode; ruleset-specific semantics
/// beyond the shared line format are not interpreted in this crate
/// ([PROPOSED], client contracts "Mode handling").
#[derive(Debug, Clone, PartialEq)]
pub enum HitObject {
    /// Circle (type bit 0). Trailing hit-sample fields are validated as
    /// present but not retained ([PROPOSED] contract shape).
    Circle {
        /// X position in osu! pixels (playfield 512×384).
        x: i32,
        /// Y position in osu! pixels.
        y: i32,
        /// Start time, exact ns on the beatmap timeline.
        time_ns: i64,
        /// Type bit 2 (4): starts a new combo.
        new_combo: bool,
        /// Type bits 4–6: combo colour skip count.
        combo_skip: u32,
    },
    /// Slider (type bit 1).
    Slider {
        /// X position in osu! pixels.
        x: i32,
        /// Y position in osu! pixels.
        y: i32,
        /// Start time, exact ns on the beatmap timeline.
        time_ns: i64,
        /// Type bit 2 (4): starts a new combo.
        new_combo: bool,
        /// Type bits 4–6: combo colour skip count.
        combo_skip: u32,
        /// Raw curve field, e.g. `"B|300:200|350:250"`
        /// ([OBSERVED-PUB] `curveType|curvePoints`).
        curve: String,
        /// Repeat count (field after the curve).
        repeats: u32,
        /// Pixel length of the curve in osu! pixels.
        pixel_length: f64,
        /// Optional `edgeSounds` field: `|`-separated hitsound integers,
        /// one per edge ([OBSERVED-PUB] osu! wiki).
        edge_sounds: Vec<u32>,
        /// Optional `edgeSets` field. Each `|`-separated token is a
        /// `normalSet:additionSet` pair ([OBSERVED-PUB] osu! wiki); the
        /// binding contract stores `Vec<u32>`, so the normal sample set
        /// (component before the first `:`) is retained and the addition
        /// set is dropped in this milestone ([PROPOSED] simplification).
        edge_sets: Vec<u32>,
    },
    /// Spinner (type bit 3). Line shape:
    /// `x,y,time,type,hitSound,endTime,hitSample` ([OBSERVED-PUB]).
    Spinner {
        /// X position in osu! pixels.
        x: i32,
        /// Y position in osu! pixels.
        y: i32,
        /// Start time, exact ns on the beatmap timeline.
        time_ns: i64,
        /// End time, exact ns; must not precede `time_ns`.
        end_time_ns: i64,
        /// Type bit 2 (4): starts a new combo.
        new_combo: bool,
        /// Type bits 4–6: combo colour skip count.
        combo_skip: u32,
    },
    /// Mania hold note (type bit 7). Line shape:
    /// `x,y,time,type,hitSound,endTime:hitSample` — the end time is the
    /// first colon-separated component of the field after `hitSound`
    /// ([OBSERVED-PUB] osu! wiki).
    Hold {
        /// X position in osu! pixels (column in mania).
        x: i32,
        /// Y position in osu! pixels.
        y: i32,
        /// Start time, exact ns on the beatmap timeline.
        time_ns: i64,
        /// End time, exact ns; must not precede `time_ns`.
        end_time_ns: i64,
        /// Type bit 2 (4): starts a new combo.
        new_combo: bool,
        /// Type bits 4–6: combo colour skip count.
        combo_skip: u32,
    },
}

/// One `[Colours]` entry from a `.osu` beatmap file (8-bit RGBA).
///
/// Beatmap-local skins may provide combo and slider colours directly in
/// the beatmap file (skinning.md §8; GAP-R14).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BeatmapColour {
    /// Red channel.
    pub r: u8,
    /// Green channel.
    pub g: u8,
    /// Blue channel.
    pub b: u8,
    /// Alpha channel (255 when omitted).
    pub a: u8,
}

/// A fully parsed `.osu` beatmap.
///
/// Binding contract shape ([PROPOSED] client contracts,
/// `nagoya-client-beatmap` section). Unlike the earlier sketch in
/// `docs/research/client/rulesets.md` §4, this struct deliberately does
/// NOT retain the `[Events]` section, raw hit object lines, or an MD5
/// field: events are out of scope this milestone, hit objects are
/// parsed eagerly, and the MD5 is available on demand via
/// [`Beatmap::md5_hex`].
#[derive(Debug, Clone, PartialEq)]
pub struct Beatmap {
    /// `osu file format vN` version (e.g. 14).
    pub format_version: u32,
    /// `[General]` settings.
    pub general: GeneralSection,
    /// `[Metadata]` settings.
    pub metadata: MetadataSection,
    /// `[Difficulty]` settings.
    pub difficulty: DifficultySection,
    /// Timing points in file order.
    pub timing_points: Vec<TimingPoint>,
    /// Hit objects in file order (not sorted; gameplay ordering is a
    /// consumer concern).
    pub hit_objects: Vec<HitObject>,
    /// Raw `[Colours]` key/value entries in file order (beatmap-local
    /// skin colour overrides; GAP-R14).
    pub colours: Vec<(String, BeatmapColour)>,
}

impl Beatmap {
    /// Returns the lowercase hex MD5 digest of the raw `.osu` file
    /// bytes.
    ///
    /// This is the beatmap identity used for server interop
    /// ([OBSERVED-PUB] `docs/research/client/rulesets.md` §4 "MD5
    /// preservation": the file MD5 is the identity used by the Nagoya
    /// server, `nagoya-domain::BeatmapIdentity`). MD5 is used here only
    /// as an interop identity checksum, never for security purposes.
    pub fn md5_hex(raw: &[u8]) -> String {
        let digest = md5::Md5::digest(raw);
        hex_encode(&digest)
    }
}

/// Lowercase hex encoding for display only (not a cryptographic
/// primitive; the digest itself comes from the `md-5` crate).
fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(char::from(HEX[usize::from(b >> 4)]));
        out.push(char::from(HEX[usize::from(b & 0x0f)]));
    }
    out
}

/// Parser resource limits. Every bound is enforced while parsing; a
/// violation aborts with the corresponding [`BeatmapError`] variant.
///
/// The default values are [PROPOSED] bounded defaults: generous enough
/// for real beatmaps (marathon maps included) while keeping memory use
/// proportional to a fixed budget rather than to attacker-controlled
/// input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParseLimits {
    /// Maximum total input size in bytes (`str::len`).
    pub max_bytes: usize,
    /// Maximum bytes per line, measured before trimming.
    pub max_line_bytes: usize,
    /// Maximum number of hit objects.
    pub max_hit_objects: usize,
    /// Maximum number of timing points.
    pub max_timing_points: usize,
}

impl Default for ParseLimits {
    fn default() -> Self {
        Self {
            max_bytes: 32 * 1024 * 1024,
            max_line_bytes: 64 * 1024,
            max_hit_objects: 100_000,
            max_timing_points: 100_000,
        }
    }
}

/// Beatmap parsing and extraction failures.
///
/// Variant set is the binding client contract ([PROPOSED] client
/// contracts, `nagoya-client-beatmap` section). Diagnostics are bounded:
/// [`BeatmapError::Malformed`] messages carry a line number, a fixed
/// reason, and at most 64 characters of the offending line.
#[derive(Debug, thiserror::Error)]
pub enum BeatmapError {
    /// I/O failure from a file-based source. No API in this milestone
    /// performs I/O (`parse` takes `&str`, [`crate::extract_osz`] takes
    /// bytes); the variant is part of the binding contract for the
    /// planned file-based convenience helpers.
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    /// Input exceeds [`ParseLimits::max_bytes`].
    #[error("beatmap exceeds the configured byte limit")]
    TooLarge,
    /// A line exceeds [`ParseLimits::max_line_bytes`].
    #[error("beatmap line exceeds the configured line byte limit")]
    LineTooLong,
    /// More hit objects than [`ParseLimits::max_hit_objects`].
    #[error("beatmap has more hit objects than the configured limit")]
    TooManyObjects,
    /// More timing points than [`ParseLimits::max_timing_points`].
    #[error("beatmap has more timing points than the configured limit")]
    TooManyTimingPoints,
    /// Malformed content; the message is bounded (see above).
    #[error("malformed beatmap: {0}")]
    Malformed(String),
    /// A `Mode` value outside 0..=3 (osu!, taiko, catch, mania).
    /// Modes 0–3 themselves parse fully.
    #[error("unsupported ruleset mode {0}")]
    UnsupportedMode(u8),
}

#[cfg(test)]
mod tests {
    use super::Beatmap;

    /// RFC 1321 MD5 test suite vectors (public, independently derived).
    #[test]
    fn md5_known_vectors() {
        assert_eq!(Beatmap::md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(Beatmap::md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(
            Beatmap::md5_hex(b"The quick brown fox jumps over the lazy dog"),
            "9e107d9d372bb6826bd81d3542a419d6"
        );
    }

    #[test]
    fn md5_hex_format() {
        let hex = Beatmap::md5_hex(b"nagoya");
        assert_eq!(hex.len(), 32);
        assert!(hex
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
    }
}
