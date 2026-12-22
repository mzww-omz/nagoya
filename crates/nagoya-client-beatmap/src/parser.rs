//! Bounded `.osu` text parser.
//!
//! Format facts are [OBSERVED-PUB] from the public osu! wiki "osu (file
//! format)" as collected in `docs/research/client/rulesets.md` §4;
//! leniency rules, defaults and limits are [PROPOSED] nagoya! decisions
//! recorded here and in the crate docs.

use crate::decimal::parse_decimal_ms_to_ns;
use crate::model::{
    Beatmap, BeatmapColour, BeatmapError, DifficultySection, GeneralSection, HitObject,
    MetadataSection, ParseLimits, TimingPoint,
};

/// Maximum number of characters of a source line embedded in a
/// diagnostic message (bounded diagnostics).
const DIAG_SNIPPET_CHARS: usize = 64;

/// Builds a bounded `Malformed` diagnostic for `line_no`.
fn malformed(line_no: usize, reason: &str, line: &str) -> BeatmapError {
    let snippet: String = line.chars().take(DIAG_SNIPPET_CHARS).collect();
    BeatmapError::Malformed(format!("line {line_no}: {reason} in \"{snippet}\""))
}

/// Sections the parser acts on; everything else is skipped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Section {
    /// Before the first section header (only the format header line is
    /// expected here).
    Preamble,
    General,
    Metadata,
    Difficulty,
    TimingPoints,
    HitObjects,
    /// Beatmap-local skin colours (`[Colours]`, GAP-R14).
    Colours,
    /// `[Editor]`, `[Events]`, `[HitSamples]` and unknown future sections:
    /// lines are skipped ([PROPOSED] forward compatibility).
    Ignored,
}

fn section_from_header(name: &str) -> Section {
    // Case-insensitive matching, mirroring the server-side reader in
    // `nagoya-beatmaps` ([PROPOSED]).
    if name.eq_ignore_ascii_case("general") {
        Section::General
    } else if name.eq_ignore_ascii_case("metadata") {
        Section::Metadata
    } else if name.eq_ignore_ascii_case("difficulty") {
        Section::Difficulty
    } else if name.eq_ignore_ascii_case("timingpoints") {
        Section::TimingPoints
    } else if name.eq_ignore_ascii_case("hitobjects") {
        Section::HitObjects
    } else if name.eq_ignore_ascii_case("colours") {
        Section::Colours
    } else {
        Section::Ignored
    }
}

/// Mutable parser state; resolved into a [`Beatmap`] at the end so that
/// defaults and the AR→OD fallback can be applied in one place.
struct ParseState {
    format_version: Option<u32>,
    // [General]
    audio_filename: String,
    lead_in_ms: i64,
    countdown: i64,
    sample_set: String,
    stack_leniency: f64,
    mode: u8,
    letterbox: bool,
    widescreen: bool,
    // [Metadata]
    title: String,
    artist: String,
    creator: String,
    version: String,
    source: String,
    tags: String,
    beatmap_id: i64,
    beatmapset_id: i64,
    // [Difficulty]
    hp: f64,
    cs: f64,
    od: f64,
    ar: Option<f64>,
    slider_multiplier: f64,
    slider_tick_rate: f64,
    // [TimingPoints] / [HitObjects]
    timing_points: Vec<TimingPoint>,
    hit_objects: Vec<HitObject>,
    colours: Vec<(String, BeatmapColour)>,
}

impl ParseState {
    /// [PROPOSED] defaults for absent keys (documented on
    /// [`Beatmap::parse`]).
    fn new() -> Self {
        Self {
            format_version: None,
            audio_filename: String::new(),
            lead_in_ms: 0,
            countdown: 0,
            sample_set: String::from("Normal"),
            stack_leniency: 0.7,
            mode: 0,
            letterbox: false,
            widescreen: false,
            title: String::new(),
            artist: String::new(),
            creator: String::new(),
            version: String::new(),
            source: String::new(),
            tags: String::new(),
            beatmap_id: -1,
            beatmapset_id: -1,
            hp: 5.0,
            cs: 5.0,
            od: 5.0,
            ar: None,
            slider_multiplier: 1.4,
            slider_tick_rate: 1.0,
            timing_points: Vec::new(),
            hit_objects: Vec::new(),
            colours: Vec::new(),
        }
    }

    fn finish(self, format_version: u32) -> Beatmap {
        Beatmap {
            format_version,
            general: GeneralSection {
                audio_filename: self.audio_filename,
                lead_in_ms: self.lead_in_ms,
                countdown: self.countdown,
                sample_set: self.sample_set,
                stack_leniency: self.stack_leniency,
                mode: self.mode,
                letterbox: self.letterbox,
                widescreen: self.widescreen,
            },
            metadata: MetadataSection {
                title: self.title,
                artist: self.artist,
                creator: self.creator,
                version: self.version,
                source: self.source,
                tags: self.tags,
                beatmap_id: self.beatmap_id,
                beatmapset_id: self.beatmapset_id,
            },
            difficulty: DifficultySection {
                hp: self.hp,
                cs: self.cs,
                od: self.od,
                // [OBSERVED-PUB] stable falls back to OD when AR is absent.
                ar: self.ar.unwrap_or(self.od),
                slider_multiplier: self.slider_multiplier,
                slider_tick_rate: self.slider_tick_rate,
            },
            timing_points: self.timing_points,
            hit_objects: self.hit_objects,
            colours: self.colours,
        }
    }
}

impl Beatmap {
    /// Parses `.osu` text (UTF-8; a leading BOM is tolerated) into a
    /// [`Beatmap`], enforcing `limits` while parsing.
    ///
    /// - Times (hit object times, spinner/hold end times, timing point
    ///   times) are parsed EXACTLY via [`crate::parse_decimal_ms_to_ns`]
    ///   (decimal string arithmetic, no float round-trip).
    /// - The first content line must be the `osu file format vN` header
    ///   ([OBSERVED-PUB]); sections `[General]`, `[Metadata]`,
    ///   `[Difficulty]`, `[TimingPoints]` and `[HitObjects]` are parsed,
    ///   all other sections are skipped. Section and key matching is
    ///   case-insensitive; unknown keys are ignored and duplicate keys
    ///   resolve last-wins ([PROPOSED] forward compatibility).
    /// - Empty lines and lines starting with `//` are skipped
    ///   ([OBSERVED-PUB] `.osu` comments).
    /// - Mode handling ([PROPOSED], client contracts): modes 0–3 (osu!,
    ///   taiko, catch, mania) parse fully — hit objects are parsed
    ///   syntactically into [`HitObject`] for every mode, and
    ///   ruleset-specific semantics beyond the shared line format are
    ///   NOT interpreted here. Any other `Mode` value is rejected with
    ///   [`BeatmapError::UnsupportedMode`]. Gameplay compilation for
    ///   non-osu! modes is out of scope this milestone.
    /// - Absent keys fall back to defaults ([PROPOSED]): empty strings,
    ///   `lead_in_ms`/`countdown` 0, `sample_set` `"Normal"`,
    ///   `stack_leniency` 0.7, `mode` 0, flags false, metadata ids -1,
    ///   `hp`/`cs`/`od` 5.0, `ar` = `od` when `ApproachRate` is absent
    ///   ([OBSERVED-PUB] stable fallback), `slider_multiplier` 1.4,
    ///   `slider_tick_rate` 1.0.
    /// - Malformed input aborts with [`BeatmapError::Malformed`]; the
    ///   message is bounded (line number + fixed reason + at most 64
    ///   characters of the offending line). The parser never panics.
    pub fn parse(text: &str, limits: &ParseLimits) -> Result<Beatmap, BeatmapError> {
        if text.len() > limits.max_bytes {
            return Err(BeatmapError::TooLarge);
        }
        let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
        let mut state = ParseState::new();
        let mut section = Section::Preamble;
        for (idx, raw_line) in text.lines().enumerate() {
            let line_no = idx + 1;
            if raw_line.len() > limits.max_line_bytes {
                return Err(BeatmapError::LineTooLong);
            }
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with("//") {
                continue;
            }
            if line.starts_with('[') {
                if state.format_version.is_none() {
                    return Err(malformed(
                        line_no,
                        "missing 'osu file format vN' header before the first section",
                        line,
                    ));
                }
                if line.len() < 2 || !line.ends_with(']') {
                    return Err(malformed(line_no, "invalid section header", line));
                }
                section = section_from_header(&line[1..line.len() - 1]);
                continue;
            }
            if state.format_version.is_none() {
                state.format_version = Some(parse_format_header(line, line_no)?);
                continue;
            }
            match section {
                Section::General => parse_general_kv(&mut state, line, line_no)?,
                Section::Metadata => parse_metadata_kv(&mut state, line, line_no)?,
                Section::Difficulty => parse_difficulty_kv(&mut state, line, line_no)?,
                Section::TimingPoints => parse_timing_point(&mut state, line, line_no, limits)?,
                Section::HitObjects => parse_hit_object_line(&mut state, line, line_no, limits)?,
                Section::Colours => parse_colours_line(&mut state, line, line_no)?,
                Section::Preamble | Section::Ignored => {}
            }
        }
        let format_version = state.format_version.ok_or_else(|| {
            BeatmapError::Malformed("missing 'osu file format vN' header".to_string())
        })?;
        Ok(state.finish(format_version))
    }
}

/// Parses the `osu file format vN` header line ([OBSERVED-PUB]).
fn parse_format_header(line: &str, line_no: usize) -> Result<u32, BeatmapError> {
    let rest = line
        .strip_prefix("osu file format v")
        .ok_or_else(|| malformed(line_no, "expected 'osu file format vN' header", line))?;
    rest.trim()
        .parse::<u32>()
        .map_err(|_| malformed(line_no, "invalid file format version", line))
}

/// Parses one `[Colours]` line (`Key: R,G,B[,A]`) leniently into the
/// beatmap-local colour list. Malformed colour lines are rejected as
/// malformed input with a bounded diagnostic.
fn parse_colours_line(
    state: &mut ParseState,
    line: &str,
    line_no: usize,
) -> Result<(), BeatmapError> {
    let (key, value) = split_kv(line, line_no)?;
    let parts: Vec<&str> = value.split(',').map(str::trim).collect();
    if parts.len() != 3 && parts.len() != 4 {
        return Err(malformed(line_no, "expected colour R,G,B[,A]", line));
    }
    let mut ch = [0u8; 4];
    for (i, part) in parts.iter().enumerate() {
        ch[i] = part
            .parse::<u8>()
            .map_err(|_| malformed(line_no, "invalid colour channel (0-255)", line))?;
    }
    let alpha = if parts.len() == 4 { ch[3] } else { 255 };
    state.colours.push((
        key.to_string(),
        BeatmapColour {
            r: ch[0],
            g: ch[1],
            b: ch[2],
            a: alpha,
        },
    ));
    Ok(())
}

/// Splits a `Key:Value` line at the first ':' ([OBSERVED-PUB]).
fn split_kv(line: &str, line_no: usize) -> Result<(&str, &str), BeatmapError> {
    let (key, value) = line
        .split_once(':')
        .ok_or_else(|| malformed(line_no, "expected 'Key:Value' pair", line))?;
    Ok((key.trim(), value.trim()))
}

fn parse_i64(value: &str, line: &str, line_no: usize, what: &str) -> Result<i64, BeatmapError> {
    value
        .parse::<i64>()
        .map_err(|_| malformed(line_no, &format!("invalid integer for {what}"), line))
}

fn parse_i32(value: &str, line: &str, line_no: usize, what: &str) -> Result<i32, BeatmapError> {
    value
        .parse::<i32>()
        .map_err(|_| malformed(line_no, &format!("invalid integer for {what}"), line))
}

/// Parses a finite `f64`; `NaN` and infinities are rejected so that no
/// non-deterministic float can enter the model ([PROPOSED]).
fn parse_f64(value: &str, line: &str, line_no: usize, what: &str) -> Result<f64, BeatmapError> {
    match value.parse::<f64>() {
        Ok(v) if v.is_finite() => Ok(v),
        _ => Err(malformed(
            line_no,
            &format!("invalid number for {what}"),
            line,
        )),
    }
}

/// Parses a 0/1-style flag; any non-zero integer means true
/// ([PROPOSED] leniency).
fn parse_flag(value: &str, line: &str, line_no: usize, what: &str) -> Result<bool, BeatmapError> {
    Ok(parse_i64(value, line, line_no, what)? != 0)
}

fn parse_general_kv(
    state: &mut ParseState,
    line: &str,
    line_no: usize,
) -> Result<(), BeatmapError> {
    let (key, value) = split_kv(line, line_no)?;
    if key.eq_ignore_ascii_case("AudioFilename") {
        state.audio_filename = value.to_string();
    } else if key.eq_ignore_ascii_case("AudioLeadIn") {
        state.lead_in_ms = parse_i64(value, line, line_no, "AudioLeadIn")?;
    } else if key.eq_ignore_ascii_case("Countdown") {
        state.countdown = parse_i64(value, line, line_no, "Countdown")?;
    } else if key.eq_ignore_ascii_case("SampleSet") {
        state.sample_set = value.to_string();
    } else if key.eq_ignore_ascii_case("StackLeniency") {
        state.stack_leniency = parse_f64(value, line, line_no, "StackLeniency")?;
    } else if key.eq_ignore_ascii_case("Mode") {
        let mode = value
            .parse::<u8>()
            .map_err(|_| malformed(line_no, "invalid Mode value", line))?;
        if mode > 3 {
            return Err(BeatmapError::UnsupportedMode(mode));
        }
        state.mode = mode;
    } else if key.eq_ignore_ascii_case("LetterboxInBreaks") {
        state.letterbox = parse_flag(value, line, line_no, "LetterboxInBreaks")?;
    } else if key.eq_ignore_ascii_case("WidescreenStoryboard") {
        state.widescreen = parse_flag(value, line, line_no, "WidescreenStoryboard")?;
    }
    // Unknown keys (PreviewTime, special styles, newer fields, ...) are
    // ignored for forward compatibility ([PROPOSED]).
    Ok(())
}

fn parse_metadata_kv(
    state: &mut ParseState,
    line: &str,
    line_no: usize,
) -> Result<(), BeatmapError> {
    let (key, value) = split_kv(line, line_no)?;
    if key.eq_ignore_ascii_case("Title") {
        state.title = value.to_string();
    } else if key.eq_ignore_ascii_case("Artist") {
        state.artist = value.to_string();
    } else if key.eq_ignore_ascii_case("Creator") {
        state.creator = value.to_string();
    } else if key.eq_ignore_ascii_case("Version") {
        state.version = value.to_string();
    } else if key.eq_ignore_ascii_case("Source") {
        state.source = value.to_string();
    } else if key.eq_ignore_ascii_case("Tags") {
        state.tags = value.to_string();
    } else if key.eq_ignore_ascii_case("BeatmapID") {
        state.beatmap_id = parse_i64(value, line, line_no, "BeatmapID")?;
    } else if key.eq_ignore_ascii_case("BeatmapSetID") {
        state.beatmapset_id = parse_i64(value, line, line_no, "BeatmapSetID")?;
    }
    // TitleUnicode/ArtistUnicode and unknown keys are ignored: the
    // binding contract stores a single title/artist ([PROPOSED]).
    Ok(())
}

fn parse_difficulty_kv(
    state: &mut ParseState,
    line: &str,
    line_no: usize,
) -> Result<(), BeatmapError> {
    let (key, value) = split_kv(line, line_no)?;
    if key.eq_ignore_ascii_case("HPDrainRate") {
        state.hp = parse_f64(value, line, line_no, "HPDrainRate")?;
    } else if key.eq_ignore_ascii_case("CircleSize") {
        state.cs = parse_f64(value, line, line_no, "CircleSize")?;
    } else if key.eq_ignore_ascii_case("OverallDifficulty") {
        state.od = parse_f64(value, line, line_no, "OverallDifficulty")?;
    } else if key.eq_ignore_ascii_case("ApproachRate") {
        state.ar = Some(parse_f64(value, line, line_no, "ApproachRate")?);
    } else if key.eq_ignore_ascii_case("SliderMultiplier") {
        state.slider_multiplier = parse_f64(value, line, line_no, "SliderMultiplier")?;
    } else if key.eq_ignore_ascii_case("SliderTickRate") {
        state.slider_tick_rate = parse_f64(value, line, line_no, "SliderTickRate")?;
    }
    Ok(())
}

fn parse_timing_point(
    state: &mut ParseState,
    line: &str,
    line_no: usize,
    limits: &ParseLimits,
) -> Result<(), BeatmapError> {
    // time,beatLength,meter,sampleSet,customSamples,volume,uninherited,effects
    // ([OBSERVED-PUB] osu! wiki); only the first two fields plus the
    // optional uninherited flag (index 6) are retained by the contract.
    let fields: Vec<&str> = line.split(',').collect();
    if fields.len() < 2 {
        return Err(malformed(
            line_no,
            "timing point needs at least time and beat length",
            line,
        ));
    }
    let time_ns = parse_decimal_ms_to_ns(fields[0].trim())
        .ok_or_else(|| malformed(line_no, "invalid timing point time", line))?;
    let beat_length_ms = parse_f64(fields[1].trim(), line, line_no, "beat length")?;
    let uninherited = match fields.get(6) {
        Some(raw) => parse_i64(raw.trim(), line, line_no, "uninherited flag")? != 0,
        // Older files omit the flag; a negative beat length marks an
        // inherited point ([OBSERVED-PUB] osu! wiki).
        None => beat_length_ms >= 0.0,
    };
    if state.timing_points.len() >= limits.max_timing_points {
        return Err(BeatmapError::TooManyTimingPoints);
    }
    state.timing_points.push(TimingPoint {
        time_ns,
        beat_length_ms,
        uninherited,
    });
    Ok(())
}

fn parse_hit_object_line(
    state: &mut ParseState,
    line: &str,
    line_no: usize,
    limits: &ParseLimits,
) -> Result<(), BeatmapError> {
    let object = parse_hit_object(line, line_no)?;
    if state.hit_objects.len() >= limits.max_hit_objects {
        return Err(BeatmapError::TooManyObjects);
    }
    state.hit_objects.push(object);
    Ok(())
}

/// Parses one `[HitObjects]` line:
/// `x,y,time,type,hitSound,objectParams...` ([OBSERVED-PUB] osu! wiki).
fn parse_hit_object(line: &str, line_no: usize) -> Result<HitObject, BeatmapError> {
    let fields: Vec<&str> = line.split(',').collect();
    if fields.len() < 5 {
        return Err(malformed(
            line_no,
            "hit object needs at least x,y,time,type,hitSound",
            line,
        ));
    }
    let x = parse_i32(fields[0].trim(), line, line_no, "x")?;
    let y = parse_i32(fields[1].trim(), line, line_no, "y")?;
    let time_ns = parse_decimal_ms_to_ns(fields[2].trim())
        .ok_or_else(|| malformed(line_no, "invalid hit object time", line))?;
    let type_flags = fields[3]
        .trim()
        .parse::<u32>()
        .map_err(|_| malformed(line_no, "invalid hit object type flags", line))?;
    // hitSound (field 4) is validated but not retained: the binding
    // contract's HitObject enum carries no hitsound field ([PROPOSED]).
    fields[4]
        .trim()
        .parse::<u32>()
        .map_err(|_| malformed(line_no, "invalid hit object hitSound", line))?;

    let new_combo = type_flags & 4 != 0;
    let combo_skip = (type_flags >> 4) & 0x7;

    let is_circle = type_flags & 1 != 0;
    let is_slider = type_flags & 2 != 0;
    let is_spinner = type_flags & 8 != 0;
    let is_hold = type_flags & 128 != 0;
    let kind_count = [is_circle, is_slider, is_spinner, is_hold]
        .into_iter()
        .filter(|&set| set)
        .count();
    if kind_count != 1 {
        return Err(malformed(
            line_no,
            "hit object type must set exactly one of circle/slider/spinner/hold",
            line,
        ));
    }

    if is_circle {
        Ok(HitObject::Circle {
            x,
            y,
            time_ns,
            new_combo,
            combo_skip,
        })
    } else if is_slider {
        // x,y,time,type,hitSound,curve,repeats,pixelLength,edgeSounds,edgeSets,hitSample
        if fields.len() < 8 {
            return Err(malformed(
                line_no,
                "slider needs curve, repeats and pixel length",
                line,
            ));
        }
        let curve = fields[5].trim();
        if curve.is_empty() {
            return Err(malformed(line_no, "slider curve is empty", line));
        }
        let repeats = fields[6]
            .trim()
            .parse::<u32>()
            .map_err(|_| malformed(line_no, "invalid slider repeats", line))?;
        let pixel_length = parse_f64(fields[7].trim(), line, line_no, "slider pixel length")?;
        let edge_sounds =
            parse_u32_list(fields.get(8).copied(), line, line_no, "slider edge sounds")?;
        let edge_sets = parse_edge_sets(fields.get(9).copied(), line, line_no)?;
        Ok(HitObject::Slider {
            x,
            y,
            time_ns,
            new_combo,
            combo_skip,
            curve: curve.to_string(),
            repeats,
            pixel_length,
            edge_sounds,
            edge_sets,
        })
    } else if is_spinner {
        // x,y,time,type,hitSound,endTime,hitSample
        if fields.len() < 6 {
            return Err(malformed(line_no, "spinner needs an end time", line));
        }
        let end_time_ns = parse_decimal_ms_to_ns(fields[5].trim())
            .ok_or_else(|| malformed(line_no, "invalid spinner end time", line))?;
        if end_time_ns < time_ns {
            return Err(malformed(
                line_no,
                "spinner end time precedes its start time",
                line,
            ));
        }
        Ok(HitObject::Spinner {
            x,
            y,
            time_ns,
            end_time_ns,
            new_combo,
            combo_skip,
        })
    } else {
        // Mania hold: x,y,time,type,hitSound,endTime:hitSample — the end
        // time is the first colon-separated component of field 5
        // ([OBSERVED-PUB] osu! wiki).
        if fields.len() < 6 {
            return Err(malformed(line_no, "hold note needs an end time", line));
        }
        let raw_end = fields[5].trim();
        let end_str = match raw_end.find(':') {
            Some(i) => &raw_end[..i],
            None => raw_end,
        };
        let end_time_ns = parse_decimal_ms_to_ns(end_str)
            .ok_or_else(|| malformed(line_no, "invalid hold note end time", line))?;
        if end_time_ns < time_ns {
            return Err(malformed(
                line_no,
                "hold note end time precedes its start time",
                line,
            ));
        }
        Ok(HitObject::Hold {
            x,
            y,
            time_ns,
            end_time_ns,
            new_combo,
            combo_skip,
        })
    }
}

/// Parses an optional `|`-separated list of `u32` (e.g. slider
/// `edgeSounds`); an absent or empty field yields an empty list.
fn parse_u32_list(
    raw: Option<&str>,
    line: &str,
    line_no: usize,
    what: &str,
) -> Result<Vec<u32>, BeatmapError> {
    let Some(raw) = raw else {
        return Ok(Vec::new());
    };
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(Vec::new());
    }
    raw.split('|')
        .map(|token| {
            token
                .trim()
                .parse::<u32>()
                .map_err(|_| malformed(line_no, &format!("invalid {what}"), line))
        })
        .collect()
}

/// Parses the optional slider `edgeSets` field. Each `|`-separated token
/// is a `normalSet:additionSet` pair ([OBSERVED-PUB] osu! wiki); the
/// binding contract stores `Vec<u32>`, so the normal sample set (the
/// component before the first `:`) is retained ([PROPOSED]).
fn parse_edge_sets(
    raw: Option<&str>,
    line: &str,
    line_no: usize,
) -> Result<Vec<u32>, BeatmapError> {
    let Some(raw) = raw else {
        return Ok(Vec::new());
    };
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(Vec::new());
    }
    raw.split('|')
        .map(|token| {
            let token = token.trim();
            let head = match token.find(':') {
                Some(i) => &token[..i],
                None => token,
            };
            head.trim()
                .parse::<u32>()
                .map_err(|_| malformed(line_no, "invalid slider edge set", line))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_ok(text: &str) -> Beatmap {
        Beatmap::parse(text, &ParseLimits::default()).expect("fixture must parse")
    }

    #[test]
    fn section_names_are_case_insensitive() {
        assert_eq!(section_from_header("General"), Section::General);
        assert_eq!(section_from_header("GENERAL"), Section::General);
        assert_eq!(section_from_header("TimingPoints"), Section::TimingPoints);
        assert_eq!(section_from_header("hitobjects"), Section::HitObjects);
        assert_eq!(section_from_header("Events"), Section::Ignored);
        assert_eq!(section_from_header("Future"), Section::Ignored);
    }

    #[test]
    fn format_header_parsing() {
        assert_eq!(parse_format_header("osu file format v14", 1).unwrap(), 14);
        assert!(parse_format_header("osu file format vX", 1).is_err());
        assert!(parse_format_header("osu file format", 1).is_err());
        assert!(parse_format_header("hello", 1).is_err());
    }

    #[test]
    fn hit_object_kinds_and_combo_flags() {
        let circle = parse_hit_object("256,192,1000,1,0", 1).unwrap();
        assert_eq!(
            circle,
            HitObject::Circle {
                x: 256,
                y: 192,
                time_ns: 1_000_000_000,
                new_combo: false,
                combo_skip: 0
            }
        );
        // type 21 = 16 (skip 1) | 4 (new combo) | 1 (circle)
        let skipped = parse_hit_object("256,192,1000,21,0", 1).unwrap();
        assert_eq!(
            skipped,
            HitObject::Circle {
                x: 256,
                y: 192,
                time_ns: 1_000_000_000,
                new_combo: true,
                combo_skip: 1
            }
        );
        let slider =
            parse_hit_object("128,96,2000,2,0,B|300:200|350:250,2,140,2|4,0:0|2:0", 1).unwrap();
        assert_eq!(
            slider,
            HitObject::Slider {
                x: 128,
                y: 96,
                time_ns: 2_000_000_000,
                new_combo: false,
                combo_skip: 0,
                curve: String::from("B|300:200|350:250"),
                repeats: 2,
                pixel_length: 140.0,
                edge_sounds: vec![2, 4],
                edge_sets: vec![0, 2],
            }
        );
        let spinner = parse_hit_object("256,192,3000,12,0,4000", 1).unwrap();
        assert_eq!(
            spinner,
            HitObject::Spinner {
                x: 256,
                y: 192,
                time_ns: 3_000_000_000,
                end_time_ns: 4_000_000_000,
                new_combo: true,
                combo_skip: 0
            }
        );
        let hold = parse_hit_object("64,192,5000,132,0,6000:0:0:0:0:", 1).unwrap();
        assert_eq!(
            hold,
            HitObject::Hold {
                x: 64,
                y: 192,
                time_ns: 5_000_000_000,
                end_time_ns: 6_000_000_000,
                new_combo: true,
                combo_skip: 0
            }
        );
    }

    #[test]
    fn decimal_times_are_exact_through_the_parser() {
        let bm =
            parse_ok("osu file format v14\n[HitObjects]\n256,192,1234.567,1,0\n256,192,-500,1,0\n");
        assert_eq!(bm.hit_objects.len(), 2);
        assert_eq!(
            bm.hit_objects[0],
            HitObject::Circle {
                x: 256,
                y: 192,
                time_ns: 1_234_567_000,
                new_combo: false,
                combo_skip: 0
            }
        );
        assert_eq!(
            bm.hit_objects[1],
            HitObject::Circle {
                x: 256,
                y: 192,
                time_ns: -500_000_000,
                new_combo: false,
                combo_skip: 0
            }
        );
    }

    #[test]
    fn timing_point_flag_inference() {
        let bm = parse_ok(
            "osu file format v14\n[TimingPoints]\n1000,500,4,2,0,50\n2000,-100,4,2,0,50\n3000,600,4,2,0,50,1,0\n",
        );
        assert_eq!(
            bm.timing_points,
            vec![
                TimingPoint {
                    time_ns: 1_000_000_000,
                    beat_length_ms: 500.0,
                    uninherited: true
                },
                TimingPoint {
                    time_ns: 2_000_000_000,
                    beat_length_ms: -100.0,
                    uninherited: false
                },
                TimingPoint {
                    time_ns: 3_000_000_000,
                    beat_length_ms: 600.0,
                    uninherited: true
                },
            ]
        );
    }
}
