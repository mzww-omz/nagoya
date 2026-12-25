//! Operator-configured local beatmap content provider (v0.4.0).
//!
//! Serves beatmapsets from a directory the operator populates with
//! **their own authorized content** (original maps, appropriately
//! licensed maps, or maps they have permission to redistribute to
//! their users). The Nagoya project ships no beatmap content; this
//! provider only reads what the operator places in the configured
//! directory (`NAGOYA_BEATMAPS_DIR`).
//!
//! Directory layout:
//!
//! ```text
//! <root>/
//!   <set_id>/            directory name = the beatmapset ID
//!     set.json           operator-declared set metadata (see below)
//!     <diff_id>.osu      difficulty files; the file stem is the
//!                        beatmap (difficulty) ID
//!     audio.ogg          any other file is packaged into the .osz
//!     ...
//! ```
//!
//! `set.json` declares the metadata Nagoya cannot derive from the
//! files themselves (the MD5 checksums ARE derived — computed from
//! the actual .osu bytes at load time, so the checksums the API
//! reports always match the served content):
//!
//! ```json
//! {
//!   "title": "...", "artist": "...", "creator": "...",
//!   "creator_user_id": 4, "status": "ranked", "bpm": 180.0,
//!   "source": "...", "tags": ["..."], "has_video": false,
//!   "has_storyboard": false,
//!   "beatmaps": [
//!     { "id": 900101, "file": "900101.osu", "version": "Normal",
//!       "ruleset": "osu", "difficulty_rating": 2.1 }
//!   ]
//! }
//! ```
//!
//! The provider implements all three ports — [`BeatmapProvider`]
//! (score-validation lookups), [`BeatmapFileProvider`] (.osu content
//! for performance calculation) and [`BeatmapSetProvider`] (search,
//! details, .osz download) — from one consistent scan, so the
//! checksum a client verified at download time is the checksum the
//! score pipeline validates at submission time.
//!
//! Content is loaded once at startup; operators restart the server
//! after changing the directory. Misconfiguration (duplicate IDs,
//! missing files, invalid JSON) fails startup with a clear error
//! rather than serving inconsistent metadata.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use async_trait::async_trait;
use md5::{Digest, Md5};

/// Lowercase hex encoding of an MD5 digest (md-5 0.11's output type
/// does not implement LowerHex).
fn hex_digest(bytes: &[u8]) -> String {
    Md5::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
use nagoya_domain::{
    BeatmapId, BeatmapMetadata, BeatmapSetMetadata, BeatmapStatus, BeatmapsetId, Ruleset, UserId,
};
use serde::Deserialize;
use thiserror::Error;

use crate::provider::{
    sort_beatmap_sets, BeatmapFileProvider, BeatmapLookupError, BeatmapProvider,
    BeatmapSearchQuery, BeatmapSearchResult, BeatmapSetProvider,
};

/// Maximum total bytes of a single assembled .osz archive.
pub const MAX_ARCHIVE_BYTES: usize = 64 * 1024 * 1024;

/// Maximum number of sets loaded from one directory.
pub const MAX_SETS: usize = 4096;

/// Local provider configuration/loading failures.
#[derive(Debug, Error)]
pub enum LocalProviderError {
    #[error("beatmaps directory {0} does not exist or is not readable")]
    MissingRoot(PathBuf),
    #[error("invalid set directory name '{0}' (expected an integer beatmapset ID)")]
    InvalidSetDir(String),
    #[error("set {0}: {1}")]
    InvalidSet(u64, String),
    #[error("duplicate beatmap ID {0} across sets")]
    DuplicateBeatmapId(u64),
    #[error("duplicate beatmapset ID {0}")]
    DuplicateSetId(u64),
    #[error("too many sets (bound is {MAX_SETS})")]
    TooManySets,
    #[error("set {0} archive exceeds the {MAX_ARCHIVE_BYTES}-byte bound")]
    ArchiveTooLarge(u64),
}

/// Facts parsed out of an .osu file body: the [Difficulty] attributes
/// plus display statistics the lazer set page renders (BPM, drain
/// time, object counts).
///
/// Bounded: at most [`MAX_CONTENT_SCAN_LINES`] lines are scanned and
/// at most [`MAX_TIMING_POINTS`] timing points are retained; counts
/// saturate rather than reading unbounded input.
///
/// Approximations (display statistics only, never score inputs):
/// - BPM is the most common uninherited beat length.
/// - Slider end times use the timing point active at the slider's
///   start; mid-slider SV changes are not integrated.
/// - `total_length_ms` runs from zero to the last object end (audio
///   lead-out is not included).
struct OsuFileFacts {
    hp_drain: f32,
    circle_size: f32,
    overall_difficulty: f32,
    approach_rate: f32,
    bpm: Option<f64>,
    hit_length_ms: u64,
    total_length_ms: u64,
    count_circles: u32,
    count_sliders: u32,
    count_spinners: u32,
}

/// Maximum lines scanned when parsing an .osu file body.
const MAX_CONTENT_SCAN_LINES: usize = 200_000;
/// Maximum timing points retained for BPM/SV lookups.
const MAX_TIMING_POINTS: usize = 8_192;

fn parse_osu_facts(bytes: &[u8]) -> OsuFileFacts {
    let text = String::from_utf8_lossy(bytes);
    let mut facts = OsuFileFacts {
        hp_drain: 5.0,
        circle_size: 5.0,
        overall_difficulty: 5.0,
        approach_rate: f32::NAN,
        bpm: None,
        hit_length_ms: 0,
        total_length_ms: 0,
        count_circles: 0,
        count_sliders: 0,
        count_spinners: 0,
    };
    let mut slider_multiplier = 1.0f64;
    // (time_ms, beat_length_ms, inherited) in file order.
    let mut timing: Vec<(f64, f64, bool)> = Vec::new();
    // Uninherited beat lengths with their occurrence counts, for the
    // BPM mode. Bounded to MAX_TIMING_POINTS distinct entries.
    let mut beat_counts: Vec<(f64, u32)> = Vec::new();
    let mut first_object_ms: Option<f64> = None;
    let mut last_object_end_ms: f64 = 0.0;
    let mut section = "";
    for line in text.lines().take(MAX_CONTENT_SCAN_LINES) {
        let line = line.trim();
        if line.starts_with('[') {
            section = line.trim_start_matches('[').trim_end_matches(']');
            continue;
        }
        if line.is_empty() {
            continue;
        }
        if section.eq_ignore_ascii_case("difficulty") {
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            let Ok(value) = value.trim().parse::<f64>() else {
                continue;
            };
            match key.trim().to_ascii_lowercase().as_str() {
                "hpdrainrate" => facts.hp_drain = value as f32,
                "circlesize" => facts.circle_size = value as f32,
                "overalldifficulty" => facts.overall_difficulty = value as f32,
                "approachrate" => facts.approach_rate = value as f32,
                "slidermultiplier" => slider_multiplier = value.max(0.01),
                _ => {}
            }
        } else if section.eq_ignore_ascii_case("timingpoints") {
            if timing.len() >= MAX_TIMING_POINTS {
                continue;
            }
            let fields: Vec<&str> = line.split(',').collect();
            if fields.len() < 2 {
                continue;
            }
            let (Ok(time), Ok(beat_length)) = (
                fields[0].trim().parse::<f64>(),
                fields[1].trim().parse::<f64>(),
            ) else {
                continue;
            };
            // Field 7 (index 6) is the uninherited flag; absence means
            // uninherited in older file formats.
            let inherited = fields
                .get(6)
                .and_then(|f| f.trim().parse::<i32>().ok())
                .map(|v| v == 0)
                .unwrap_or(false);
            timing.push((time, beat_length, inherited));
            if !inherited && beat_length > 0.0 {
                match beat_counts.iter().position(|(b, _)| *b == beat_length) {
                    Some(idx) => {
                        beat_counts[idx].1 = beat_counts[idx].1.saturating_add(1);
                    }
                    None if beat_counts.len() < MAX_TIMING_POINTS => {
                        beat_counts.push((beat_length, 1));
                    }
                    None => {}
                }
            }
        } else if section.eq_ignore_ascii_case("hitobjects") {
            let fields: Vec<&str> = line.split(',').collect();
            if fields.len() < 4 {
                continue;
            }
            let (Ok(_x), Ok(_y), Ok(time), Ok(type_flags)) = (
                fields[0].trim().parse::<f64>(),
                fields[1].trim().parse::<f64>(),
                fields[2].trim().parse::<f64>(),
                fields[3].trim().parse::<i32>(),
            ) else {
                continue;
            };
            let is_circle = type_flags & 1 != 0;
            let is_slider = type_flags & 2 != 0;
            let is_spinner = type_flags & 8 != 0;
            let end_ms = if is_spinner {
                // x,y,time,type,hitSound,endTime
                fields
                    .get(5)
                    .and_then(|f| f.trim().parse::<f64>().ok())
                    .unwrap_or(time)
            } else if is_slider {
                // x,y,time,type,hitSound,curveType|...|pixelLength,...
                let pixel_length = fields
                    .get(7)
                    .and_then(|f| f.trim().parse::<f64>().ok())
                    .unwrap_or(0.0);
                time + slider_duration_ms(&timing, time, pixel_length, slider_multiplier)
            } else {
                time
            };
            if is_circle {
                facts.count_circles = facts.count_circles.saturating_add(1);
            }
            if is_slider {
                facts.count_sliders = facts.count_sliders.saturating_add(1);
            }
            if is_spinner {
                facts.count_spinners = facts.count_spinners.saturating_add(1);
            }
            let start = first_object_ms.get_or_insert(time);
            *start = start.min(time);
            last_object_end_ms = last_object_end_ms.max(end_ms);
        }
    }
    if facts.approach_rate.is_nan() {
        // Stable falls back to OverallDifficulty for older formats.
        facts.approach_rate = facts.overall_difficulty;
    }
    // BPM = mode of the uninherited beat lengths (ties: last seen,
    // deterministic for a given file).
    if let Some((beat_length, _)) = beat_counts.iter().max_by_key(|(_, count)| *count) {
        facts.bpm = Some(60_000.0 / *beat_length);
    }
    if let Some(first) = first_object_ms {
        facts.hit_length_ms = (last_object_end_ms - first).max(0.0) as u64;
        facts.total_length_ms = last_object_end_ms.max(0.0) as u64;
    }
    facts
}

/// Slider duration in milliseconds using the timing point active at
/// the slider's start: `pixelLength / (SliderMultiplier * 100 * SV) *
/// beatLength`. SV comes from the most recent inherited point
/// (`-100 / beatLength`); the base beat length from the most recent
/// uninherited point. Mid-slider changes are not integrated.
fn slider_duration_ms(
    timing: &[(f64, f64, bool)],
    time: f64,
    pixel_length: f64,
    slider_multiplier: f64,
) -> f64 {
    if pixel_length <= 0.0 {
        return 0.0;
    }
    let mut base_beat = 500.0f64;
    let mut sv = 1.0f64;
    for &(t, beat_length, inherited) in timing {
        if t > time {
            break;
        }
        if inherited {
            if beat_length < 0.0 {
                sv = -100.0 / beat_length;
            }
        } else if beat_length > 0.0 {
            base_beat = beat_length;
            sv = 1.0;
        }
    }
    pixel_length / (slider_multiplier * 100.0 * sv) * base_beat
}

/// Parse an RFC 3339 timestamp from operator-declared set metadata.
fn parse_json_time(s: &str) -> Option<nagoya_domain::Timestamp> {
    nagoya_domain::Timestamp::parse_rfc3339(s)
}

/// The operator-declared `set.json` shape.
#[derive(Debug, Deserialize)]
struct SetFile {
    title: String,
    artist: String,
    creator: String,
    creator_user_id: Option<i32>,
    #[serde(default = "default_status")]
    status: String,
    #[serde(default)]
    bpm: f64,
    #[serde(default)]
    source: String,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    featured_artist: bool,
    #[serde(default)]
    has_video: bool,
    #[serde(default)]
    has_storyboard: bool,
    /// ISO-8601 (RFC 3339) submission date, when the operator knows it.
    #[serde(default)]
    submitted_date: Option<String>,
    /// ISO-8601 (RFC 3339) ranked/approved date, when the status implies one.
    #[serde(default)]
    ranked_date: Option<String>,
    /// ISO-8601 (RFC 3339) last-update marker, when known.
    #[serde(default)]
    last_updated: Option<String>,
    #[serde(default)]
    beatmaps: Vec<DiffFile>,
}

fn default_status() -> String {
    "pending".to_owned()
}

#[derive(Debug, Deserialize)]
struct DiffFile {
    id: u64,
    file: String,
    version: String,
    #[serde(default = "default_ruleset")]
    ruleset: String,
    #[serde(default)]
    difficulty_rating: f64,
}

fn default_ruleset() -> String {
    "osu".to_owned()
}

#[derive(Debug)]
struct SetEntry {
    metadata: BeatmapSetMetadata,
    /// Files packaged into the .osz (relative names + absolute paths),
    /// excluding `set.json`.
    archive_files: Vec<(String, PathBuf)>,
    /// The .osu file path per difficulty, for the file provider.
    osu_files: HashMap<BeatmapId, PathBuf>,
}

/// The local directory provider.
#[derive(Debug)]
pub struct LocalDirectoryProvider {
    sets: HashMap<BeatmapsetId, SetEntry>,
    by_beatmap_id: HashMap<BeatmapId, BeatmapsetId>,
    by_md5: HashMap<String, BeatmapId>,
    /// Canonical client filenames (lowercase) -> beatmap ID, for the
    /// osu!stable `osu-getbeatmapinfo.php` filename contract.
    by_filename: HashMap<String, BeatmapId>,
    /// Sets in deterministic (ID-ascending) order for search.
    order: Vec<BeatmapsetId>,
}

/// Replace characters Windows forbids in filenames with `_` (osu!stable
/// stores each `.osu` under its display filename inside `Songs/`).
fn sanitize_filename_component(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
            out.push('_');
        } else {
            out.push(c);
        }
    }
    out.trim_end_matches([' ', '.']).to_owned()
}

/// The canonical osu!stable filename of a difficulty:
/// `Artist - Title (Creator) [Version].osu` (the format osu!stable
/// creates when importing a beatmap).
pub fn stable_filename(beatmap: &BeatmapMetadata) -> String {
    format!(
        "{} - {} ({}) [{}].osu",
        sanitize_filename_component(&beatmap.artist),
        sanitize_filename_component(&beatmap.title),
        sanitize_filename_component(&beatmap.mapper),
        sanitize_filename_component(&beatmap.version),
    )
}

/// Normalize a filename for case-insensitive lookup (Windows clients
/// treat filenames case-insensitively; the `osu-getbeatmapinfo.php`
/// body carries the local display filename).
fn normalize_filename(filename: &str) -> Option<String> {
    let trimmed = filename.trim();
    if trimmed.is_empty() || trimmed.len() > 512 {
        return None;
    }
    let base = trimmed
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(trimmed)
        .to_lowercase();
    let without_ext = base.strip_suffix(".osu").unwrap_or(&base);
    if without_ext.is_empty() {
        None
    } else {
        Some(without_ext.to_owned())
    }
}

impl LocalDirectoryProvider {
    /// Load and validate a content directory. Failures are fatal and
    /// descriptive (operator misconfiguration must not silently
    /// serve inconsistent metadata).
    pub fn load(root: &Path) -> Result<Self, LocalProviderError> {
        if !root.is_dir() {
            return Err(LocalProviderError::MissingRoot(root.to_path_buf()));
        }
        let mut sets: HashMap<BeatmapsetId, SetEntry> = HashMap::new();
        let mut by_beatmap_id: HashMap<BeatmapId, BeatmapsetId> = HashMap::new();
        let mut by_md5: HashMap<String, BeatmapId> = HashMap::new();
        let mut order: Vec<BeatmapsetId> = Vec::new();

        let mut entries: Vec<PathBuf> = std::fs::read_dir(root)
            .map_err(|_| LocalProviderError::MissingRoot(root.to_path_buf()))?
            .filter_map(|entry| entry.ok().map(|e| e.path()))
            .filter(|path| path.is_dir())
            .collect();
        entries.sort();

        for dir in entries {
            if sets.len() >= MAX_SETS {
                return Err(LocalProviderError::TooManySets);
            }
            let Some(name) = dir.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let set_id_raw: u64 = name
                .parse()
                .map_err(|_| LocalProviderError::InvalidSetDir(name.to_owned()))?;
            let Some(set_id) = BeatmapsetId::new(set_id_raw) else {
                return Err(LocalProviderError::InvalidSetDir(name.to_owned()));
            };
            if sets.contains_key(&set_id) {
                return Err(LocalProviderError::DuplicateSetId(set_id_raw));
            }
            let entry = load_set(&dir, set_id)?;
            for beatmap in &entry.metadata.beatmaps {
                if by_beatmap_id.contains_key(&beatmap.beatmap_id) {
                    return Err(LocalProviderError::DuplicateBeatmapId(
                        beatmap.beatmap_id.get(),
                    ));
                }
                by_beatmap_id.insert(beatmap.beatmap_id, set_id);
                by_md5.insert(beatmap.md5.clone(), beatmap.beatmap_id);
            }
            order.push(set_id);
            sets.insert(set_id, entry);
        }
        order.sort_by_key(|id| id.get());

        let mut by_filename = HashMap::new();
        for set_id in &order {
            let Some(entry) = sets.get(set_id) else {
                continue;
            };
            for beatmap in &entry.metadata.beatmaps {
                if let Some(key) = normalize_filename(&stable_filename(beatmap)) {
                    by_filename.insert(key, beatmap.beatmap_id);
                }
                // Also accept the provider's own content filename
                // (`<diff_id>.osu`) as an operator-friendly alias.
                if let Some(key) = normalize_filename(&format!("{}.osu", beatmap.beatmap_id.get()))
                {
                    by_filename.entry(key).or_insert(beatmap.beatmap_id);
                }
            }
        }

        Ok(Self {
            sets,
            by_beatmap_id,
            by_md5,
            by_filename,
            order,
        })
    }

    fn set_entry(&self, id: BeatmapsetId) -> Result<&SetEntry, BeatmapLookupError> {
        self.sets.get(&id).ok_or(BeatmapLookupError::Unknown)
    }

    fn metadata_for(&self, beatmap_id: BeatmapId) -> Result<BeatmapMetadata, BeatmapLookupError> {
        let set_id = self
            .by_beatmap_id
            .get(&beatmap_id)
            .ok_or(BeatmapLookupError::Unknown)?;
        let entry = self.set_entry(*set_id)?;
        entry
            .metadata
            .beatmaps
            .iter()
            .find(|b| b.beatmap_id == beatmap_id)
            .cloned()
            .ok_or(BeatmapLookupError::Unknown)
    }
}

fn load_set(dir: &Path, set_id: BeatmapsetId) -> Result<SetEntry, LocalProviderError> {
    let set_id_raw = set_id.get();
    let json_path = dir.join("set.json");
    let json_bytes = std::fs::read(&json_path)
        .map_err(|e| LocalProviderError::InvalidSet(set_id_raw, format!("set.json: {e}")))?;
    if json_bytes.len() > 1024 * 1024 {
        return Err(LocalProviderError::InvalidSet(
            set_id_raw,
            "set.json exceeds 1 MiB".to_owned(),
        ));
    }
    let file: SetFile = serde_json::from_slice(&json_bytes)
        .map_err(|e| LocalProviderError::InvalidSet(set_id_raw, format!("set.json: {e}")))?;

    let status = parse_status(&file.status).ok_or_else(|| {
        LocalProviderError::InvalidSet(set_id_raw, format!("unknown status '{}'", file.status))
    })?;

    let mut beatmaps = Vec::with_capacity(file.beatmaps.len());
    let mut osu_files = HashMap::new();
    let mut archive_files: Vec<(String, PathBuf)> = Vec::new();
    let mut archive_bytes: usize = 0;

    // Package every file except set.json into the archive.
    let mut file_entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| LocalProviderError::InvalidSet(set_id_raw, e.to_string()))?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| path.is_file())
        .collect();
    file_entries.sort();
    for path in file_entries {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name == "set.json" {
            continue;
        }
        let size = std::fs::metadata(&path)
            .map(|m| m.len() as usize)
            .unwrap_or(0);
        archive_bytes += size;
        if archive_bytes > MAX_ARCHIVE_BYTES {
            return Err(LocalProviderError::ArchiveTooLarge(set_id_raw));
        }
        archive_files.push((name.to_owned(), path));
    }

    for diff in &file.beatmaps {
        let Some(beatmap_id) = BeatmapId::new(diff.id) else {
            return Err(LocalProviderError::InvalidSet(
                set_id_raw,
                format!("invalid beatmap id {}", diff.id),
            ));
        };
        let ruleset = parse_ruleset(&diff.ruleset).ok_or_else(|| {
            LocalProviderError::InvalidSet(
                set_id_raw,
                format!("unknown ruleset '{}'", diff.ruleset),
            )
        })?;
        // The declared file name must be a plain file inside the set
        // directory (no path traversal).
        let file_name = Path::new(&diff.file)
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|name| *name == diff.file)
            .ok_or_else(|| {
                LocalProviderError::InvalidSet(
                    set_id_raw,
                    format!("invalid difficulty file name '{}'", diff.file),
                )
            })?;
        let path = dir.join(file_name);
        let bytes = std::fs::read(&path)
            .map_err(|e| LocalProviderError::InvalidSet(set_id_raw, format!("{file_name}: {e}")))?;
        let md5 = hex_digest(&bytes);
        let facts = parse_osu_facts(&bytes);
        osu_files.insert(beatmap_id, path);
        beatmaps.push(BeatmapMetadata {
            beatmap_id,
            beatmapset_id: set_id,
            md5,
            status,
            ruleset,
            mapper: file.creator.clone(),
            title: file.title.clone(),
            artist: file.artist.clone(),
            version: diff.version.clone(),
            difficulty_rating: diff.difficulty_rating,
            hp_drain: facts.hp_drain,
            circle_size: facts.circle_size,
            overall_difficulty: facts.overall_difficulty,
            approach_rate: facts.approach_rate,
            // Fall back to the operator-declared set BPM when the file
            // declares no usable timing point.
            bpm: facts.bpm.unwrap_or(file.bpm),
            hit_length_ms: facts.hit_length_ms,
            total_length_ms: facts.total_length_ms,
            count_circles: facts.count_circles,
            count_sliders: facts.count_sliders,
            count_spinners: facts.count_spinners,
            last_updated: file.last_updated.as_deref().and_then(parse_json_time),
            ranked_date: file.ranked_date.as_deref().and_then(parse_json_time),
        });
    }

    if beatmaps.is_empty() {
        return Err(LocalProviderError::InvalidSet(
            set_id_raw,
            "set declares no difficulties".to_owned(),
        ));
    }

    let metadata = BeatmapSetMetadata {
        beatmapset_id: set_id,
        title: file.title,
        artist: file.artist,
        creator: file.creator,
        creator_user_id: file.creator_user_id.and_then(UserId::new),
        status,
        featured_artist: file.featured_artist,
        bpm: file.bpm,
        source: file.source,
        tags: file.tags,
        has_video: file.has_video,
        has_storyboard: file.has_storyboard,
        beatmaps,
        last_updated: file.last_updated.as_deref().and_then(parse_json_time),
        ranked_date: file.ranked_date.as_deref().and_then(parse_json_time),
        submitted_date: file.submitted_date.as_deref().and_then(parse_json_time),
    };

    Ok(SetEntry {
        metadata,
        archive_files,
        osu_files,
    })
}

fn parse_status(status: &str) -> Option<BeatmapStatus> {
    match status.to_ascii_lowercase().as_str() {
        "graveyard" => Some(BeatmapStatus::Graveyard),
        "wip" => Some(BeatmapStatus::Wip),
        "pending" => Some(BeatmapStatus::Pending),
        "ranked" => Some(BeatmapStatus::Ranked),
        "approved" => Some(BeatmapStatus::Approved),
        "qualified" => Some(BeatmapStatus::Qualified),
        "loved" => Some(BeatmapStatus::Loved),
        _ => None,
    }
}

fn parse_ruleset(ruleset: &str) -> Option<Ruleset> {
    match ruleset.to_ascii_lowercase().as_str() {
        "osu" => Some(Ruleset::Osu),
        "taiko" => Some(Ruleset::Taiko),
        "fruits" | "catch" => Some(Ruleset::Catch),
        "mania" => Some(Ruleset::Mania),
        _ => None,
    }
}

#[async_trait]
impl BeatmapProvider for LocalDirectoryProvider {
    async fn beatmap_by_id(&self, id: BeatmapId) -> Result<BeatmapMetadata, BeatmapLookupError> {
        self.metadata_for(id)
    }

    async fn beatmap_by_md5(&self, md5: &str) -> Result<BeatmapMetadata, BeatmapLookupError> {
        let id = self
            .by_md5
            .get(&md5.to_ascii_lowercase())
            .ok_or(BeatmapLookupError::Unknown)?;
        self.metadata_for(*id)
    }
}

#[async_trait]
impl BeatmapFileProvider for LocalDirectoryProvider {
    async fn file_for(&self, beatmap: &BeatmapMetadata) -> Result<Vec<u8>, BeatmapLookupError> {
        let set_id = self
            .by_beatmap_id
            .get(&beatmap.beatmap_id)
            .ok_or(BeatmapLookupError::Unknown)?;
        let entry = self.set_entry(*set_id)?;
        let path = entry
            .osu_files
            .get(&beatmap.beatmap_id)
            .ok_or(BeatmapLookupError::Unknown)?;
        std::fs::read(path).map_err(|e| BeatmapLookupError::Unavailable(e.to_string()))
    }
}

#[async_trait]
impl BeatmapSetProvider for LocalDirectoryProvider {
    async fn search(
        &self,
        query: &BeatmapSearchQuery,
    ) -> Result<BeatmapSearchResult, BeatmapLookupError> {
        let needle = query.query.to_ascii_lowercase();
        let limit = query.limit.clamp(1, 100);
        let mut matched: Vec<BeatmapSetMetadata> = self
            .order
            .iter()
            .filter_map(|id| self.sets.get(id))
            .map(|entry| entry.metadata.clone())
            .filter(|set| {
                if let Some(ruleset) = query.ruleset {
                    if !set.beatmaps.iter().any(|b| b.ruleset == ruleset) {
                        return false;
                    }
                }
                if let Some(statuses) = &query.statuses {
                    if !statuses.contains(&set.status) {
                        return false;
                    }
                }
                if let Some(featured) = query.featured_artist {
                    if set.featured_artist != featured {
                        return false;
                    }
                }
                if let Some(set_ids) = &query.set_ids {
                    if !set_ids.contains(&set.beatmapset_id) {
                        return false;
                    }
                }
                needle.is_empty()
                    || set.title.to_ascii_lowercase().contains(&needle)
                    || set.artist.to_ascii_lowercase().contains(&needle)
                    || set.creator.to_ascii_lowercase().contains(&needle)
                    || set
                        .tags
                        .iter()
                        .any(|tag| tag.to_ascii_lowercase().contains(&needle))
            })
            .collect();
        sort_beatmap_sets(&mut matched, query.sort);
        let total = matched.len();
        let sets = matched.into_iter().skip(query.offset).take(limit).collect();
        Ok(BeatmapSearchResult { sets, total })
    }

    async fn set_by_id(&self, id: BeatmapsetId) -> Result<BeatmapSetMetadata, BeatmapLookupError> {
        Ok(self.set_entry(id)?.metadata.clone())
    }

    async fn download(&self, id: BeatmapsetId) -> Result<Vec<u8>, BeatmapLookupError> {
        let entry = self.set_entry(id)?;
        // Checksum verification (v0.5.0): every difficulty .osu file is
        // re-hashed at serve time and compared against the checksum the
        // metadata advertises. Content that no longer matches its
        // advertised checksum is never served — the client verifies
        // these checksums after download, and serving mismatched bytes
        // would fail that verification (or worse, silently corrupt
        // imports).
        let expected_md5: HashMap<&str, &str> = entry
            .metadata
            .beatmaps
            .iter()
            .filter_map(|beatmap| {
                entry
                    .osu_files
                    .get(&beatmap.beatmap_id)
                    .and_then(|path| path.file_name())
                    .and_then(|name| name.to_str())
                    .map(|name| (name, beatmap.md5.as_str()))
            })
            .collect();
        let mut files: Vec<(String, Vec<u8>)> = Vec::with_capacity(entry.archive_files.len());
        let mut total: usize = 0;
        for (name, path) in &entry.archive_files {
            let bytes =
                std::fs::read(path).map_err(|e| BeatmapLookupError::Unavailable(e.to_string()))?;
            if let Some(expected) = expected_md5.get(name.as_str()) {
                let actual = hex_digest(&bytes);
                if actual != *expected {
                    return Err(BeatmapLookupError::Unavailable(format!(
                        "checksum mismatch for {name}: metadata advertises {expected}, file hashes to {actual}"
                    )));
                }
            }
            total += bytes.len();
            if total > MAX_ARCHIVE_BYTES {
                return Err(BeatmapLookupError::Unavailable(
                    "archive exceeds the size bound".to_owned(),
                ));
            }
            files.push((name.clone(), bytes));
        }
        Ok(build_zip(&files))
    }

    async fn beatmap_by_filename(
        &self,
        filename: &str,
    ) -> Result<Option<BeatmapMetadata>, BeatmapLookupError> {
        let Some(key) = normalize_filename(filename) else {
            return Ok(None);
        };
        let Some(id) = self.by_filename.get(&key).copied() else {
            return Ok(None);
        };
        self.metadata_for(id).map(Some)
    }
}

/// Assemble a .osz (zip) archive with stored (uncompressed) entries.
///
/// osu! archives are plain zip files; stored entries keep the
/// assembly dependency-free (CRC-32 via the `crc` crate) and are
/// read by every zip implementation, including the client's.
fn build_zip(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    use crc::{Crc, CRC_32_ISO_HDLC};
    const CRC: Crc<u32> = Crc::<u32>::new(&CRC_32_ISO_HDLC);

    let mut out: Vec<u8> = Vec::new();
    let mut central: Vec<u8> = Vec::new();
    let mut offset: u32 = 0;

    for (name, data) in files {
        let name_bytes = name.as_bytes();
        let crc = CRC.checksum(data);
        let size = data.len() as u32;

        // Local file header.
        let local_start = out.len() as u32;
        out.extend_from_slice(&0x04034b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed
        out.extend_from_slice(&0u16.to_le_bytes()); // flags
        out.extend_from_slice(&0u16.to_le_bytes()); // method: stored
        out.extend_from_slice(&0u16.to_le_bytes()); // mod time
        out.extend_from_slice(&0x21u16.to_le_bytes()); // mod date (1980-01-01)
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes()); // compressed size
        out.extend_from_slice(&size.to_le_bytes()); // uncompressed size
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra len
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(data);

        // Central directory entry.
        central.extend_from_slice(&0x02014b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes()); // version made by
        central.extend_from_slice(&20u16.to_le_bytes()); // version needed
        central.extend_from_slice(&0u16.to_le_bytes()); // flags
        central.extend_from_slice(&0u16.to_le_bytes()); // method
        central.extend_from_slice(&0u16.to_le_bytes()); // mod time
        central.extend_from_slice(&0x21u16.to_le_bytes()); // mod date
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes()); // extra len
        central.extend_from_slice(&0u16.to_le_bytes()); // comment len
        central.extend_from_slice(&0u16.to_le_bytes()); // disk number
        central.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
        central.extend_from_slice(&0u32.to_le_bytes()); // external attrs
        central.extend_from_slice(&local_start.to_le_bytes());
        central.extend_from_slice(name_bytes);

        offset = out.len() as u32;
    }

    let central_start = out.len() as u32;
    out.extend_from_slice(&central);
    let central_size = out.len() as u32 - central_start;

    // End of central directory.
    out.extend_from_slice(&0x06054b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // disk number
    out.extend_from_slice(&0u16.to_le_bytes()); // central dir disk
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&central_size.to_le_bytes());
    out.extend_from_slice(&central_start.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // comment len

    let _ = offset;
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_test_set(root: &Path, set_id: u64, title: &str, diff_id: u64) -> PathBuf {
        let dir = root.join(set_id.to_string());
        std::fs::create_dir_all(&dir).unwrap();
        let osu = format!(
            "osu file format v14\n\n[General]\nAudioFilename: audio.wav\nMode: 0\n\n[Metadata]\nTitle:{title}\nArtist:Tester\nCreator:Mapper\nVersion:Normal\n\n[Difficulty]\nHPDrainRate:5\nCircleSize:4\nOverallDifficulty:5\nApproachRate:5\nSliderMultiplier:1.4\nSliderTickRate:1\n\n[TimingPoints]\n0,500,4,2,0,100,1,0\n\n[HitObjects]\n256,192,1000,1,0\n256,192,2000,1,0\n"
        );
        std::fs::write(dir.join(format!("{diff_id}.osu")), &osu).unwrap();
        std::fs::write(dir.join("audio.wav"), b"RIFF....WAVEfmt ").unwrap();
        let set_json = format!(
            r#"{{"title":"{title}","artist":"Tester","creator":"Mapper","status":"ranked","bpm":120.0,"tags":["test"],"beatmaps":[{{"id":{diff_id},"file":"{diff_id}.osu","version":"Normal","ruleset":"osu","difficulty_rating":1.5}}]}}"#
        );
        std::fs::write(dir.join("set.json"), set_json).unwrap();
        dir
    }

    #[test]
    fn loads_sets_and_derives_checksums_from_content() {
        let root = std::env::temp_dir().join(format!("nagoya-local-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        write_test_set(&root, 9001, "First Song", 90011);
        write_test_set(&root, 9002, "Second Song", 90021);

        let provider = LocalDirectoryProvider::load(&root).unwrap();

        let set = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(provider.set_by_id(BeatmapsetId::new(9001).unwrap()))
            .unwrap();
        assert_eq!(set.title, "First Song");
        assert_eq!(set.status, BeatmapStatus::Ranked);
        assert_eq!(set.beatmaps.len(), 1);
        let diff = &set.beatmaps[0];
        assert_eq!(diff.beatmap_id.get(), 90011);
        // The checksum is derived from the actual file bytes.
        let expected = hex_digest(&std::fs::read(root.join("9001/90011.osu")).unwrap());
        assert_eq!(diff.md5, expected);

        // Search finds by title, artist, creator and tag.
        let rt = tokio::runtime::Runtime::new().unwrap();
        let result = rt
            .block_on(provider.search(&BeatmapSearchQuery {
                query: "first".to_owned(),
                ruleset: None,
                statuses: None,
                featured_artist: None,
                set_ids: None,
                sort: None,
                limit: 50,
                offset: 0,
            }))
            .unwrap();
        assert_eq!(result.total, 1);
        assert_eq!(result.sets[0].beatmapset_id.get(), 9001);

        let result = rt
            .block_on(provider.search(&BeatmapSearchQuery {
                query: "test".to_owned(),
                ruleset: Some(Ruleset::Osu),
                statuses: None,
                featured_artist: None,
                set_ids: None,
                sort: None,
                limit: 50,
                offset: 0,
            }))
            .unwrap();
        assert_eq!(result.total, 2, "tag match across both sets");

        let result = rt
            .block_on(provider.search(&BeatmapSearchQuery {
                query: String::new(),
                ruleset: Some(Ruleset::Mania),
                statuses: None,
                featured_artist: None,
                set_ids: None,
                sort: None,
                limit: 50,
                offset: 0,
            }))
            .unwrap();
        assert_eq!(result.total, 0, "ruleset filter excludes osu! sets");

        // Lookup ports agree with the set metadata.
        let by_id = rt
            .block_on(provider.beatmap_by_id(BeatmapId::new(90011).unwrap()))
            .unwrap();
        assert_eq!(by_id.md5, diff.md5);
        let by_md5 = rt.block_on(provider.beatmap_by_md5(&diff.md5)).unwrap();
        assert_eq!(by_md5.beatmap_id.get(), 90011);
        let file = rt.block_on(provider.file_for(&by_id)).unwrap();
        assert!(file.starts_with(b"osu file format v14"));

        // The download is a valid zip containing the .osu and audio.
        let archive = rt
            .block_on(provider.download(BeatmapsetId::new(9001).unwrap()))
            .unwrap();
        assert_eq!(&archive[0..4], &0x04034b50u32.to_le_bytes());
        let names = zip_entry_names(&archive);
        assert!(names.contains(&"90011.osu".to_owned()));
        assert!(names.contains(&"audio.wav".to_owned()));
        assert!(!names.contains(&"set.json".to_owned()));

        // Filename lookup accepts the canonical osu!stable display
        // filename (case-insensitively, with or without `.osu`) and
        // the provider's own `<diff_id>.osu` alias.
        let by_filename = rt
            .block_on(provider.beatmap_by_filename("Tester - First Song (Mapper) [Normal].osu"))
            .unwrap()
            .expect("canonical filename resolves");
        assert_eq!(by_filename.beatmap_id.get(), 90011);
        let casefolded = rt
            .block_on(provider.beatmap_by_filename("tester - FIRST song (mapper) [normal]"))
            .unwrap()
            .expect("case-insensitive lookup");
        assert_eq!(casefolded.beatmap_id.get(), 90011);
        let alias = rt
            .block_on(provider.beatmap_by_filename("90011.osu"))
            .unwrap()
            .expect("content alias resolves");
        assert_eq!(alias.beatmap_id.get(), 90011);
        assert!(rt
            .block_on(provider.beatmap_by_filename("unknown - song.osu"))
            .unwrap()
            .is_none());

        let _ = std::fs::remove_dir_all(&root);
    }

    /// Minimal zip central-directory reader for test assertions.
    fn zip_entry_names(archive: &[u8]) -> Vec<String> {
        let mut names = Vec::new();
        let mut pos = 0;
        while pos + 4 <= archive.len() {
            let sig = u32::from_le_bytes([
                archive[pos],
                archive[pos + 1],
                archive[pos + 2],
                archive[pos + 3],
            ]);
            match sig {
                0x04034b50 => {
                    let name_len =
                        u16::from_le_bytes([archive[pos + 26], archive[pos + 27]]) as usize;
                    let extra_len =
                        u16::from_le_bytes([archive[pos + 28], archive[pos + 29]]) as usize;
                    let size = u32::from_le_bytes([
                        archive[pos + 18],
                        archive[pos + 19],
                        archive[pos + 20],
                        archive[pos + 21],
                    ]) as usize;
                    let name_start = pos + 30;
                    names.push(
                        String::from_utf8_lossy(&archive[name_start..name_start + name_len])
                            .into_owned(),
                    );
                    pos = name_start + name_len + extra_len + size;
                }
                0x02014b50 => break,
                _ => break,
            }
        }
        names
    }

    #[test]
    fn misconfiguration_fails_load() {
        let root = std::env::temp_dir().join(format!("nagoya-local-bad-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();

        // Non-integer directory name.
        std::fs::create_dir_all(root.join("notanumber")).unwrap();
        assert!(matches!(
            LocalDirectoryProvider::load(&root),
            Err(LocalProviderError::InvalidSetDir(_))
        ));
        let _ = std::fs::remove_dir_all(&root);

        // Missing set.json.
        std::fs::create_dir_all(root.join("9001")).unwrap();
        assert!(matches!(
            LocalDirectoryProvider::load(&root),
            Err(LocalProviderError::InvalidSet(9001, _))
        ));
        let _ = std::fs::remove_dir_all(&root);

        // Missing root.
        assert!(matches!(
            LocalDirectoryProvider::load(Path::new("/nonexistent/nagoya")),
            Err(LocalProviderError::MissingRoot(_))
        ));
    }

    #[test]
    fn duplicate_beatmap_ids_fail_load() {
        let root = std::env::temp_dir().join(format!("nagoya-local-dup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        write_test_set(&root, 9001, "A", 90011);
        write_test_set(&root, 9002, "B", 90011);
        assert!(matches!(
            LocalDirectoryProvider::load(&root),
            Err(LocalProviderError::DuplicateBeatmapId(90011))
        ));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn parses_content_stats_from_osu_body() {
        // 120 BPM (beatLength 500), SV x2 from t=1000 (inherited
        // beatLength -50), one circle at t=1000, one slider at t=2000
        // (pixelLength 140 -> 140 / (1.4 * 100 * 2) * 500 = 250ms),
        // one spinner t=3000..4000.
        let osu = b"osu file format v14\n\
             \n[Difficulty]\n\
             HPDrainRate:6\nCircleSize:4\nOverallDifficulty:8\n\
             SliderMultiplier:1.4\nSliderTickRate:1\n\
             \n[TimingPoints]\n\
             0,500,4,2,0,100,1,0\n\
             1000,-50,4,2,0,100,0,0\n\
             \n[HitObjects]\n\
             64,64,1000,1,0\n\
             128,64,2000,2,0,B|192:64,1,140\n\
             256,64,3000,8,0,4000\n";
        let facts = parse_osu_facts(osu);
        assert_eq!(facts.hp_drain, 6.0);
        assert_eq!(facts.circle_size, 4.0);
        assert_eq!(facts.overall_difficulty, 8.0);
        // ApproachRate absent -> falls back to OverallDifficulty.
        assert_eq!(facts.approach_rate, 8.0);
        assert_eq!(facts.bpm, Some(120.0));
        assert_eq!(facts.count_circles, 1);
        assert_eq!(facts.count_sliders, 1);
        assert_eq!(facts.count_spinners, 1);
        // First object t=1000; last end = spinner end 4000.
        assert_eq!(facts.hit_length_ms, 3000);
        assert_eq!(facts.total_length_ms, 4000);
    }

    #[test]
    fn content_stats_are_bounded_and_defaulted() {
        // No timing points, no hit objects: defaults, no panic.
        let facts = parse_osu_facts(b"osu file format v14\n\n[Difficulty]\nHPDrainRate:5\n");
        assert_eq!(facts.bpm, None);
        assert_eq!(facts.hit_length_ms, 0);
        assert_eq!(facts.total_length_ms, 0);
        assert_eq!(facts.count_circles, 0);
        // ApproachRate falls back to the default OD of 5.
        assert_eq!(facts.approach_rate, 5.0);

        // Garbage lines are skipped, not fatal.
        let facts = parse_osu_facts(b"[HitObjects]\nnot,a,valid,line\n1,2,3\n");
        assert_eq!(facts.count_circles, 0);
    }
}
