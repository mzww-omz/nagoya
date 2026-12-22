//! Local song library, bounded content import and the original diagnostic
//! beatmap generator.
//!
//! No third-party assets are bundled or downloaded: the first-run
//! diagnostic beatmap and its audio are synthesized in code from original
//! mathematical recipes. User-owned `.osz` archives / `.osu` files /
//! directories and `.osk` skins are imported locally under the client data
//! directory, preserving archive security limits.

use std::path::{Path, PathBuf};

use nagoya_client_audio::{encode_wav_i16, PcmBuffer, WavLimits};
use nagoya_client_beatmap::{
    extract_osz_bundle, Beatmap, BeatmapSkin, BeatmapSkinOptions, ParseLimits,
};
use nagoya_client_resources::archive::ArchiveLimits;
use nagoya_client_resources::hash::{sha256, HashEncoder};
use nagoya_client_skin::config::CompatibilityProfile;
use nagoya_client_skin::package::{ImportLimits, SkinPackage};

use crate::settings::ClientPaths;

/// Maximum `.osz` archive bytes accepted from disk.
const MAX_ARCHIVE_FILE_BYTES: usize = 64 * 1024 * 1024;
/// Maximum `.osu` text bytes accepted.
const MAX_OSU_BYTES: usize = 4 * 1024 * 1024;
/// Maximum media siblings copied for a folder import.
const MAX_IMPORT_MEDIA_BYTES: u64 = 64 * 1024 * 1024;
/// Maximum media files copied for a folder import.
const MAX_IMPORT_MEDIA_FILES: usize = 512;

/// One scanned playable (or listed) local song.
#[derive(Debug, Clone, PartialEq)]
pub struct SongEntry {
    /// Stable id (normalized relative `.osu` path under the library).
    pub id: String,
    /// Path to the `.osu` file.
    pub osu_path: PathBuf,
    /// Directory containing the beatmap and its local resources.
    pub song_dir: PathBuf,
    /// Title metadata.
    pub title: String,
    /// Artist metadata.
    pub artist: String,
    /// Mapper/creator metadata.
    pub creator: String,
    /// Difficulty/version name.
    pub version: String,
    /// Ruleset mode byte.
    pub mode: u8,
    /// Team/combo difficulty OD.
    pub od: f64,
    /// Circle size CS.
    pub cs: f64,
    /// Circle object count.
    pub circles: usize,
    /// Non-circle object count (currently not compiled by gameplay).
    pub non_circles: usize,
    /// Estimated duration from first/last object (ms).
    pub length_ms: i64,
    /// Audio filename declared by the beatmap.
    pub audio_filename: String,
}

impl SongEntry {
    /// Whether the deterministic circle-only gameplay compiler can play it.
    pub fn playable(&self) -> bool {
        self.mode == 0 && self.circles > 0 && self.non_circles == 0
    }

    /// Display label.
    pub fn display_title(&self) -> String {
        if self.version.is_empty() {
            self.title.clone()
        } else {
            format!("{} [{}]", self.title, self.version)
        }
    }
}

/// Summary returned by an import operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportSummary {
    /// Human-readable source label.
    pub label: String,
    /// Number of `.osu` beatmaps discovered/imported.
    pub beatmaps: usize,
    /// Number of non-beatmap files written.
    pub files: usize,
    /// Diagnostics/warnings (empty on clean import).
    pub diagnostics: Vec<String>,
}

/// Reads the raw `.osu` text of a song with a bounded read.
pub fn read_song_text(path: &Path) -> Result<String, String> {
    let meta =
        std::fs::metadata(path).map_err(|e| format!("cannot stat {}: {e}", path.display()))?;
    if meta.len() as usize > MAX_OSU_BYTES {
        return Err(format!("beatmap file exceeds {MAX_OSU_BYTES} bytes"));
    }
    std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))
}

fn song_from_path(library_root: &Path, path: &Path) -> Option<Result<SongEntry, String>> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) if t.len() <= MAX_OSU_BYTES => t,
        Ok(_) => return Some(Err(format!("{}: too large", path.display()))),
        Err(e) => return Some(Err(format!("{}: {e}", path.display()))),
    };
    let beatmap = match Beatmap::parse(&text, &ParseLimits::default()) {
        Ok(b) => b,
        Err(e) => return Some(Err(format!("{}: invalid .osu ({e})", path.display()))),
    };
    let mut circles = 0usize;
    let mut non_circles = 0usize;
    let mut min_t = i64::MAX;
    let mut max_t = i64::MIN;
    for obj in &beatmap.hit_objects {
        let (t, end, is_circle) = match obj {
            nagoya_client_beatmap::HitObject::Circle { time_ns, .. } => (*time_ns, *time_ns, true),
            nagoya_client_beatmap::HitObject::Slider { time_ns, .. } => {
                (*time_ns, *time_ns + 1_000_000_000, false)
            }
            nagoya_client_beatmap::HitObject::Spinner {
                time_ns,
                end_time_ns,
                ..
            } => (*time_ns, *end_time_ns, false),
            nagoya_client_beatmap::HitObject::Hold {
                time_ns,
                end_time_ns,
                ..
            } => (*time_ns, *end_time_ns, false),
        };
        if is_circle {
            circles += 1;
        } else {
            non_circles += 1;
        }
        min_t = min_t.min(t);
        max_t = max_t.max(end);
    }
    let length_ms = if max_t > min_t {
        (max_t - min_t) / 1_000_000
    } else {
        0
    };
    let id = path
        .strip_prefix(library_root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/");
    let song_dir = path.parent().unwrap_or(library_root).to_path_buf();
    Some(Ok(SongEntry {
        id,
        osu_path: path.to_path_buf(),
        song_dir,
        title: beatmap.metadata.title,
        artist: beatmap.metadata.artist,
        creator: beatmap.metadata.creator,
        version: beatmap.metadata.version,
        mode: beatmap.general.mode,
        od: beatmap.difficulty.od,
        cs: beatmap.difficulty.cs,
        circles,
        non_circles,
        length_ms,
        audio_filename: beatmap.general.audio_filename,
    }))
}

/// Scans `library_dir` recursively (bounded) for `.osu` files and returns
/// sorted song entries plus non-fatal diagnostics.
pub fn scan_library(library_dir: &Path) -> (Vec<SongEntry>, Vec<String>) {
    let mut files: Vec<PathBuf> = Vec::new();
    let mut diagnostics = Vec::new();
    collect_files(library_dir, &mut files, &mut diagnostics, 0);
    files.sort();
    let mut songs = Vec::new();
    for path in files {
        if path
            .extension()
            .map(|e| e.eq_ignore_ascii_case("osu"))
            .unwrap_or(false)
        {
            match song_from_path(library_dir, &path) {
                Some(Ok(song)) => songs.push(song),
                Some(Err(msg)) => diagnostics.push(msg),
                None => {}
            }
        }
    }
    songs.sort_by(|a, b| {
        a.title
            .to_lowercase()
            .cmp(&b.title.to_lowercase())
            .then_with(|| a.version.to_lowercase().cmp(&b.version.to_lowercase()))
            .then_with(|| a.id.cmp(&b.id))
    });
    (songs, diagnostics)
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>, diagnostics: &mut Vec<String>, depth: u32) {
    if depth > 5 || out.len() >= 4096 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let path = entry.path();
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            diagnostics.push(format!("skipped symlink {}", path.display()));
            continue;
        }
        if ft.is_dir() {
            collect_files(&path, out, diagnostics, depth + 1);
        } else if ft.is_file() {
            out.push(path);
        }
    }
}

/// Generates the original first-run diagnostic beatmap + synthesized audio.
/// Returns Ok(true) if files were created, Ok(false) if already present.
pub fn ensure_diagnostic_content(paths: &ClientPaths) -> Result<bool, String> {
    let dir = paths.library_dir.join("diagnostic-original");
    let osu_path = dir.join("diagnostic.osu");
    let wav_path = dir.join("diagnostic-pulse.wav");
    if osu_path.exists() && wav_path.exists() {
        return Ok(false);
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;

    // Original 20-circle diagnostic map: 400 ms beat spacing, 2 s lead-in.
    let count = 20usize;
    let first_ms = 2000i64;
    let spacing_ms = 400i64;
    let mut osu = String::from(
        "osu file format v14\n\n\
         [General]\n\
         AudioFilename: diagnostic-pulse.wav\n\
         AudioLeadIn: 0\n\
         PreviewTime: -1\n\
         Countdown: 0\n\
         SampleSet: Normal\n\
         StackLeniency: 0.7\n\
         Mode: 0\n\
         LetterboxInBreaks: 0\n\
         WidescreenStoryboard: 0\n\n\
         [Editor]\n\
         DistanceSpacing: 1.0\n\
         BeatDivisor: 4\n\
         GridSize: 4\n\n\
         [Metadata]\n\
         Title: Nagoya Pulse (Original Diagnostic)\n\
         TitleUnicode: Nagoya Pulse (Original Diagnostic)\n\
         Artist: nagoya! project\n\
         ArtistUnicode: nagoya! project\n\
         Creator: nagoya! self-test\n\
         Version: Foundation\n\
         Source: original\n\
         Tags: nagoya original diagnostic\n\
         BeatmapID: -1\n\
         BeatmapSetID: -1\n\n\
         [Difficulty]\n\
         HPDrainRate: 5\n\
         CircleSize: 4\n\
         OverallDifficulty: 5\n\
         ApproachRate: 7\n\
         SliderMultiplier: 1.4\n\
         SliderTickRate: 1\n\n\
         [Events]\n\
         //Background and Video events\n\
         //Break Periods\n\
         //Storyboard Layer 0 (Background)\n\
         //Storyboard Layer 1 (Fail)\n\
         //Storyboard Layer 2 (Pass)\n\
         //Storyboard Layer 3 (Foreground)\n\
         //Storyboard Sound Samples\n\n\
         [TimingPoints]\n\
         0,400,4,2,0,100,1,0\n\n\
         [HitObjects]\n",
    );
    // Original geometric pinwheel path within the 512x384 playfield.
    for i in 0..count {
        let t = first_ms + i as i64 * spacing_ms;
        let angle = i as f64 * std::f64::consts::TAU / 10.0;
        let radius = 70.0 + 30.0 * ((i / 5) % 2) as f64;
        let x = (256.0 + radius * angle.cos()).round() as i32;
        let y = (192.0 + radius * angle.sin() * 0.72).round() as i32;
        let new_combo = if i % 5 == 0 { 4 } else { 0 };
        osu.push_str(&format!("{x},{y},{t},1,0,0:0:0:0:\n"));
        let _ = new_combo;
    }
    std::fs::write(&osu_path, osu).map_err(|e| e.to_string())?;

    // Original synthesized pulse track (48 kHz, 16-bit mono, ~14 s):
    // soft pentatonic tones on beats + a tick aligned with each circle.
    let sr = 48_000u32;
    let total_ms = (first_ms + (count as i64 - 1) * spacing_ms + 2500) as usize;
    let total_samples = total_ms * sr as usize / 1000;
    let mut samples = vec![0i16; total_samples];
    let notes = [
        196.0f64, 233.08, 293.66, 329.63, 392.0, 440.0, 392.0, 329.63,
    ];
    for i in 0..count {
        let onset_ms = first_ms + i as i64 * spacing_ms;
        let onset = onset_ms * sr as i64 / 1000;
        // Circle tick: short high sine burst.
        let tick_freq = 880.0 + 110.0 * (i % 4) as f64;
        let tick_len = (sr as usize / 50).min(total_samples); // 20 ms
        for j in 0..tick_len {
            let idx = onset as usize + j;
            if idx >= total_samples {
                break;
            }
            let t = j as f64 / sr as f64;
            let env = (-t * 140.0).exp();
            let s = (t * tick_freq * std::f64::consts::TAU).sin() * env * 0.25;
            samples[idx] = (samples[idx] as f64 + s * 32767.0).clamp(-32767.0, 32767.0) as i16;
        }
    }
    // Background bass/melody every 800 ms (original pentatonic sequence).
    let beat_samples = (sr as usize * 400) / 1000;
    let mut pos = 0usize;
    let mut step = 0usize;
    while pos < total_samples {
        let freq = notes[step % notes.len()];
        let note_len = (beat_samples * 2).min(total_samples - pos);
        for j in 0..note_len {
            let t = j as f64 / sr as f64;
            let attack = (t * 40.0).min(1.0);
            let decay = (-t * 2.5).exp();
            let s = ((t * freq * std::f64::consts::TAU).sin() * 0.12
                + (t * freq * 2.0 * std::f64::consts::TAU).sin() * 0.03)
                * attack
                * decay;
            samples[pos + j] =
                (samples[pos + j] as f64 + s * 32767.0).clamp(-32767.0, 32767.0) as i16;
        }
        pos += beat_samples;
        step += 1;
    }
    let wav = encode_wav_i16(sr, 1, &samples);
    if wav.len() > MAX_ARCHIVE_FILE_BYTES {
        return Err("generated diagnostic audio unexpectedly large".into());
    }
    std::fs::write(&wav_path, wav).map_err(|e| e.to_string())?;
    Ok(true)
}

/// Imports a user-owned `.osz` archive, `.osu` file or beatmap folder into
/// the library. Returns an explicit error for unsupported/corrupt input.
pub fn import_beatmap_path(path: &Path, paths: &ClientPaths) -> Result<ImportSummary, String> {
    let meta =
        std::fs::metadata(path).map_err(|e| format!("cannot stat {}: {e}", path.display()))?;
    if meta.is_dir() {
        import_beatmap_dir(path, paths)
    } else {
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        match ext.as_str() {
            "osz" => import_osz(path, paths),
            "osu" => import_osu(path, paths),
            _ => Err(format!(
                "unsupported beatmap file type '.{ext}' (expected .osz, .osu or a folder)"
            )),
        }
    }
}

fn import_osz(path: &Path, paths: &ClientPaths) -> Result<ImportSummary, String> {
    let len = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if len as usize > MAX_ARCHIVE_FILE_BYTES {
        return Err(format!("archive exceeds {MAX_ARCHIVE_FILE_BYTES} bytes"));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("cannot read archive: {e}"))?;
    let bundle = extract_osz_bundle(
        &bytes,
        &ArchiveLimits::default_package(),
        &ParseLimits::default(),
    )
    .map_err(|e| format!("invalid .osz archive: {e}"))?;
    if bundle.beatmaps.is_empty() {
        return Err("archive contains no .osu beatmaps".into());
    }
    let hash = sha256(&bytes);
    let tag: String = hash[..4].iter().map(|b| format!("{b:02x}")).collect();
    let target = paths.library_dir.join(format!("imported-{tag}"));
    if !target.exists() {
        let temp = paths.library_dir.join(format!(".import-{tag}.tmp"));
        let _ = std::fs::remove_dir_all(&temp);
        std::fs::create_dir_all(&temp).map_err(|e| e.to_string())?;
        let mut files = 0usize;
        for (name, data) in &bundle.entries {
            let safe = sanitize_relative(name)?;
            let dest = temp.join(&safe);
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            std::fs::write(&dest, data).map_err(|e| e.to_string())?;
            files += 1;
        }
        if target.exists() {
            let _ = std::fs::remove_dir_all(&temp);
        } else {
            std::fs::rename(&temp, &target).map_err(|e| e.to_string())?;
        }
        return Ok(ImportSummary {
            label: path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "archive".into()),
            beatmaps: bundle.beatmaps.len(),
            files,
            diagnostics: Vec::new(),
        });
    }
    Ok(ImportSummary {
        label: path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "archive".into()),
        beatmaps: bundle.beatmaps.len(),
        files: bundle.entries.len(),
        diagnostics: vec!["archive already imported; existing copy reused".into()],
    })
}

fn import_osu(path: &Path, paths: &ClientPaths) -> Result<ImportSummary, String> {
    let text = read_song_text(path)?;
    let beatmap = Beatmap::parse(&text, &ParseLimits::default())
        .map_err(|e| format!("invalid .osu file: {e}"))?;
    let mut hash_enc = HashEncoder::new();
    hash_enc.write_str("nagoya-import-osu");
    hash_enc.write_str(&text);
    let hash = hash_enc.finish();
    let tag: String = hash[..4].iter().map(|b| format!("{b:02x}")).collect();
    let target = paths.library_dir.join(format!("imported-{tag}"));
    std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
    let filename = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "beatmap.osu".into());
    std::fs::write(target.join(&filename), &text).map_err(|e| e.to_string())?;
    let mut files = 1usize;
    let mut diagnostics = Vec::new();
    // Copy declared audio + sibling images if present (bounded).
    if let Some(parent) = path.parent() {
        if !beatmap.general.audio_filename.is_empty() {
            let audio_name = beatmap.general.audio_filename.replace('\\', "/");
            if let Ok(safe) = sanitize_relative(&audio_name) {
                let source = parent.join(&safe);
                if let Ok(meta) = std::fs::metadata(&source) {
                    if meta.is_file() && meta.len() <= MAX_IMPORT_MEDIA_BYTES {
                        if let Ok(data) = std::fs::read(&source) {
                            let _ = std::fs::write(target.join(&safe), data);
                            files += 1;
                        }
                    } else {
                        diagnostics
                            .push("declared audio missing or too large; playable silently".into());
                    }
                }
            }
        }
        copy_media_siblings(parent, &target, 32, &mut files, &mut diagnostics);
    }
    Ok(ImportSummary {
        label: filename,
        beatmaps: 1,
        files,
        diagnostics,
    })
}

fn import_beatmap_dir(path: &Path, paths: &ClientPaths) -> Result<ImportSummary, String> {
    let mut files: Vec<PathBuf> = Vec::new();
    let mut diagnostics = Vec::new();
    collect_files(path, &mut files, &mut diagnostics, 0);
    let osu_files: Vec<&PathBuf> = files
        .iter()
        .filter(|p| {
            p.extension()
                .map(|e| e.eq_ignore_ascii_case("osu"))
                .unwrap_or(false)
        })
        .collect();
    if osu_files.is_empty() {
        return Err("folder contains no .osu beatmaps".into());
    }
    let mut hash_enc = HashEncoder::new();
    hash_enc.write_str("nagoya-import-folder");
    for p in &files {
        let rel = p
            .strip_prefix(path)
            .unwrap_or(p)
            .to_string_lossy()
            .replace('\\', "/");
        hash_enc.write_str(&rel);
        if let Ok(data) = std::fs::read(p) {
            hash_enc.write_bytes(&data);
        }
    }
    let hash = hash_enc.finish();
    let tag: String = hash[..4].iter().map(|b| format!("{b:02x}")).collect();
    let target = paths.library_dir.join(format!("imported-{tag}"));
    let mut total = 0u64;
    let mut written = 0usize;
    let mut beatmaps = 0usize;
    for p in &files {
        let rel = p.strip_prefix(path).unwrap_or(p);
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        let safe = sanitize_relative(&rel_str)?;
        let ext = p
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if !matches!(
            ext.as_str(),
            "osu" | "png" | "jpg" | "jpeg" | "wav" | "mp3" | "ogg"
        ) {
            continue;
        }
        let meta = std::fs::metadata(p).map_err(|e| e.to_string())?;
        if total.saturating_add(meta.len()) > MAX_IMPORT_MEDIA_BYTES
            || written >= MAX_IMPORT_MEDIA_FILES
        {
            diagnostics.push("folder import hit file/size limit; remaining files skipped".into());
            break;
        }
        total += meta.len();
        let data = std::fs::read(p).map_err(|e| e.to_string())?;
        let dest = target.join(&safe);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(&dest, data).map_err(|e| e.to_string())?;
        written += 1;
        if ext == "osu" {
            beatmaps += 1;
        }
    }
    Ok(ImportSummary {
        label: path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "folder".into()),
        beatmaps,
        files: written,
        diagnostics,
    })
}

fn copy_media_siblings(
    from: &Path,
    to: &Path,
    max_files: usize,
    files: &mut usize,
    diagnostics: &mut Vec<String>,
) {
    let Ok(rd) = std::fs::read_dir(from) else {
        return;
    };
    let mut copied = 0usize;
    for entry in rd.flatten() {
        if copied >= max_files {
            break;
        }
        let path = entry.path();
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if !ft.is_file() || ft.is_symlink() {
            continue;
        }
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "wav" | "mp3" | "ogg") {
            continue;
        }
        let Ok(meta) = std::fs::metadata(&path) else {
            continue;
        };
        if meta.len() > MAX_IMPORT_MEDIA_BYTES {
            diagnostics.push(format!("skipped oversized media {}", path.display()));
            continue;
        }
        if let Some(name) = path.file_name() {
            if let Ok(data) = std::fs::read(&path) {
                if std::fs::write(to.join(name), data).is_ok() {
                    *files += 1;
                    copied += 1;
                }
            }
        }
    }
}

fn sanitize_relative(name: &str) -> Result<PathBuf, String> {
    let normalized = name.replace('\\', "/");
    let mut out = PathBuf::new();
    for part in normalized.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            return Err(format!("unsafe path '{name}'"));
        }
        out.push(part);
    }
    if out.as_os_str().is_empty() {
        return Err("empty entry name".into());
    }
    Ok(out)
}

/// Imports a user `.osk` archive or skin folder into the skins directory.
/// Returns the stored skin folder/file name.
pub fn import_skin_path(path: &Path, paths: &ClientPaths) -> Result<String, String> {
    std::fs::create_dir_all(&paths.skins_dir).map_err(|e| e.to_string())?;
    let meta =
        std::fs::metadata(path).map_err(|e| format!("cannot stat {}: {e}", path.display()))?;
    let container = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "skin".into());
    if meta.is_dir() {
        let pkg = SkinPackage::import_directory(path, &ImportLimits::default())
            .map_err(|e| format!("invalid skin folder: {e}"))?;
        let prefix: String = pkg.hash[..4].iter().map(|b| format!("{b:02x}")).collect();
        let safe_name = format!("{}-{prefix}", sanitize_name(&container));
        let target = paths.skins_dir.join(&safe_name);
        if target.exists() {
            return Ok(safe_name);
        }
        copy_dir_skin(path, &target)?;
        return Ok(safe_name);
    }
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if ext != "osk" {
        return Err(format!(
            "unsupported skin file type '.{ext}' (expected .osk or a skin folder)"
        ));
    }
    let len = meta.len() as usize;
    if len > MAX_ARCHIVE_FILE_BYTES {
        return Err(format!(
            "skin archive exceeds {MAX_ARCHIVE_FILE_BYTES} bytes"
        ));
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let pkg = SkinPackage::import_osk(&bytes, &ImportLimits::default())
        .map_err(|e| format!("invalid .osk skin: {e}"))?;
    let prefix: String = pkg.hash[..4].iter().map(|b| format!("{b:02x}")).collect();
    let safe_name = format!("{}-{prefix}.osk", sanitize_name(&container));
    let target = paths.skins_dir.join(&safe_name);
    if !target.exists() {
        std::fs::write(&target, &bytes).map_err(|e| e.to_string())?;
    }
    Ok(safe_name)
}

fn sanitize_name(name: &str) -> String {
    let stem = name.rsplit_once('.').map(|(s, _)| s).unwrap_or(name);
    let mut out = String::new();
    for ch in stem.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_') {
            out.push(ch);
        } else if ch.is_whitespace() {
            out.push('-');
        }
    }
    if out.is_empty() {
        "skin".to_string()
    } else {
        out.chars().take(48).collect()
    }
}

fn copy_dir_skin(from: &Path, to: &Path) -> Result<(), String> {
    let mut files = Vec::new();
    let mut diagnostics = Vec::new();
    collect_files(from, &mut files, &mut diagnostics, 0);
    let mut total = 0u64;
    for p in files {
        let meta = std::fs::metadata(&p).map_err(|e| e.to_string())?;
        total = total.saturating_add(meta.len());
        if total > MAX_IMPORT_MEDIA_BYTES {
            return Err("skin folder exceeds size limit".into());
        }
        let rel = p.strip_prefix(from).map_err(|e| e.to_string())?;
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        let safe = sanitize_relative(&rel_str)?;
        let dest = to.join(&safe);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::copy(&p, &dest).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Lists importable skins in the skins directory (`default` plus files/folders).
pub fn list_available_skins(paths: &ClientPaths) -> Vec<String> {
    let mut out = vec!["default".to_string()];
    if let Ok(rd) = std::fs::read_dir(&paths.skins_dir) {
        let mut names: Vec<String> = rd
            .flatten()
            .filter_map(|e| {
                let path = e.path();
                let ft = e.file_type().ok()?;
                if ft.is_file() {
                    let ext = path
                        .extension()
                        .map(|x| x.to_string_lossy().to_ascii_lowercase())
                        .unwrap_or_default();
                    if ext == "osk" {
                        return path.file_name().map(|n| n.to_string_lossy().to_string());
                    }
                } else if ft.is_dir() && path.join("skin.ini").exists() {
                    return path.file_name().map(|n| n.to_string_lossy().to_string());
                }
                None
            })
            .collect();
        names.sort();
        out.extend(names);
    }
    out
}

fn find_skin_path(paths: &ClientPaths, name: &str) -> Option<PathBuf> {
    if name == "default" {
        return None;
    }
    let direct = paths.skins_dir.join(name);
    if direct.exists() {
        return Some(direct);
    }
    let mut candidates: Vec<PathBuf> = std::fs::read_dir(&paths.skins_dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .map(|n| n.to_string_lossy() == name)
                .unwrap_or(false)
        })
        .collect();
    candidates.sort();
    candidates.into_iter().next()
}

/// Loads a skin package by name under the configured compatibility profile.
pub fn load_skin_package(
    paths: &ClientPaths,
    name: &str,
    profile: CompatibilityProfile,
) -> Result<SkinPackage, String> {
    let Some(path) = find_skin_path(paths, name) else {
        if name == "default" {
            return Err("default skin is generated in memory".into());
        }
        return Err(format!(
            "selected skin '{name}' not found in skins directory"
        ));
    };
    let limits = ImportLimits {
        profile,
        ..ImportLimits::default()
    };
    if path.is_dir() {
        SkinPackage::import_directory(&path, &limits).map_err(|e| format!("skin load failed: {e}"))
    } else {
        let bytes = std::fs::read(&path).map_err(|e| format!("cannot read skin: {e}"))?;
        SkinPackage::import_osk(&bytes, &limits).map_err(|e| format!("skin import failed: {e}"))
    }
}

/// Beatmap-local resource entries `(relative name, bytes)`.
pub type SongResources = Vec<(String, Vec<u8>)>;

/// Loads the full local beatmap picture while reading all sibling media as
/// potential beatmap-local skin resources (bounded).
pub fn load_song_bundle(song: &SongEntry) -> Result<(Beatmap, SongResources), String> {
    let text = read_song_text(&song.osu_path)?;
    let beatmap = Beatmap::parse(&text, &ParseLimits::default())
        .map_err(|e| format!("beatmap parse: {e}"))?;
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    let mut total = 0u64;
    let mut files = Vec::new();
    let mut diagnostics = Vec::new();
    collect_files(&song.song_dir, &mut files, &mut diagnostics, 0);
    files.sort();
    for path in files {
        if entries.len() >= 512 || total > MAX_IMPORT_MEDIA_BYTES {
            break;
        }
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "wav" | "mp3" | "ogg") {
            continue;
        }
        let Ok(meta) = std::fs::metadata(&path) else {
            continue;
        };
        if meta.len() > MAX_ARCHIVE_FILE_BYTES as u64 {
            continue;
        }
        let Ok(data) = std::fs::read(&path) else {
            continue;
        };
        total = total.saturating_add(data.len() as u64);
        if let Ok(rel) = path.strip_prefix(&song.song_dir) {
            entries.push((rel.to_string_lossy().replace('\\', "/"), data));
        }
    }
    Ok((beatmap, entries))
}

/// Builds a beatmap-local skin provider for a song using the independent
/// texture/colour/hitsound switches.
pub fn build_beatmap_skin(
    song: &SongEntry,
    beatmap: &Beatmap,
    entries: Vec<(String, Vec<u8>)>,
    textures: bool,
    colours: bool,
    hitsounds: bool,
) -> BeatmapSkin {
    let name = format!("beatmap:{}", song.id);
    BeatmapSkin::from_entries(
        &name,
        beatmap,
        entries,
        BeatmapSkinOptions {
            textures,
            colours,
            hitsounds,
            custom_sample_banks: true,
            allow_high_resolution: false,
            mania_config: false,
        },
    )
}

/// Resolves a song audio file under its directory (case-insensitive) and
/// decodes WAV audio with bounds. Returns explicit errors for unsupported
/// formats / missing files.
pub fn load_song_audio(song: &SongEntry, beatmap: &Beatmap) -> Result<PcmBuffer, String> {
    let raw_name = beatmap.general.audio_filename.replace('\\', "/");
    if raw_name.trim().is_empty() {
        return Err("beatmap declares no audio file".into());
    }
    let safe = sanitize_relative(&raw_name)?;
    let mut candidate = song.song_dir.join(&safe);
    if !candidate.exists() {
        // Case-insensitive fallback within the song directory.
        let target_lower = raw_name.to_lowercase();
        let mut found = None;
        let mut files = Vec::new();
        let mut diagnostics = Vec::new();
        collect_files(&song.song_dir, &mut files, &mut diagnostics, 0);
        for p in files {
            if let Ok(rel) = p.strip_prefix(&song.song_dir) {
                if rel.to_string_lossy().replace('\\', "/").to_lowercase() == target_lower {
                    found = Some(p);
                    break;
                }
            }
        }
        candidate = found.ok_or_else(|| format!("audio file '{raw_name}' not found"))?;
    }
    let bytes = std::fs::read(&candidate).map_err(|e| format!("cannot read audio: {e}"))?;
    let ext = candidate
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if ext != "wav" {
        return Err(format!(
            "audio format '.{ext}' is not decoded in this build (WAV supported; gameplay runs without sync)"
        ));
    }
    nagoya_client_audio::decode_wav(&bytes, &WavLimits::default())
        .map_err(|e| format!("WAV decode failed: {e}"))
}

/// Sanitizes a song id into a safe replay filename stem.
pub fn sanitize_replay_name(id: &str) -> String {
    let mut out = String::new();
    for ch in id.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_') {
            out.push(ch);
        } else if ch == '/' || ch == ' ' || ch == '.' {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "song".to_string()
    } else {
        trimmed.chars().take(64).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_paths(tag: &str) -> ClientPaths {
        let mut root = std::env::temp_dir();
        root.push(format!(
            "nagoya-client-library-test-{}-{}-{}",
            std::process::id(),
            tag,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        ClientPaths::from_root(root)
    }

    #[test]
    fn generates_and_scans_original_diagnostic_map() {
        let paths = temp_paths("diag");
        paths.ensure_dirs().unwrap();
        assert!(ensure_diagnostic_content(&paths).unwrap());
        assert!(!ensure_diagnostic_content(&paths).unwrap());
        let (songs, diagnostics) = scan_library(&paths.library_dir);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(songs.len(), 1);
        let song = &songs[0];
        assert_eq!(song.title, "Nagoya Pulse (Original Diagnostic)");
        assert_eq!(song.mode, 0);
        assert_eq!(song.circles, 20);
        assert_eq!(song.non_circles, 0);
        assert!(song.playable());
        let (beatmap, entries) = load_song_bundle(song).unwrap();
        assert!(!entries.is_empty());
        let audio = load_song_audio(song, &beatmap).unwrap();
        assert_eq!(audio.channels, 1);
        assert_eq!(audio.sample_rate, 48_000);
        assert!(audio.frames() > 48_000 * 10);
        assert!(audio.samples.iter().any(|s| s.abs() > 0.01));
        let skin = build_beatmap_skin(song, &beatmap, entries, true, true, true);
        assert!(skin.entry_count() >= 1);
        let _ = std::fs::remove_dir_all(&paths.root);
    }

    #[test]
    fn imports_osz_and_skin_with_validation() {
        let src_paths = temp_paths("import-src");
        src_paths.ensure_dirs().unwrap();
        // Build an original minimal .osz using the client-lab-safe archive writer.
        let osu = "osu file format v14\n[General]\nAudioFilename: tone.wav\nMode: 0\n[Metadata]\nTitle:Import Test\nArtist:Original\nCreator:Test\nVersion:Easy\n[Difficulty]\nOD:5\nCS:4\n[TimingPoints]\n0,500,4,2,0,100,1,0\n[HitObjects]\n256,192,1000,1,0\n";
        let wav = encode_wav_i16(8000, 1, &[0i16; 80]);
        let archive = nagoya_client_resources::archive::write_zip(&[
            nagoya_client_resources::archive::ZipEntrySpec::stored(
                "map.osu",
                osu.as_bytes().to_vec(),
            ),
            nagoya_client_resources::archive::ZipEntrySpec::stored("tone.wav", wav),
        ]);
        let osz_path = src_paths.root.join("test.osz");
        std::fs::write(&osz_path, &archive).unwrap();
        let dst_paths = temp_paths("import-dst");
        dst_paths.ensure_dirs().unwrap();
        let summary = import_beatmap_path(&osz_path, &dst_paths).unwrap();
        assert_eq!(summary.beatmaps, 1);
        let (songs, _) = scan_library(&dst_paths.library_dir);
        assert_eq!(songs.len(), 1);
        assert_eq!(songs[0].title, "Import Test");

        // Reject non-skin file.
        let bad = src_paths.root.join("bad.txt");
        std::fs::write(&bad, b"nope").unwrap();
        assert!(import_skin_path(&bad, &dst_paths).is_err());

        // Valid skin folder with skin.ini imports.
        let skin_src = src_paths.root.join("my-skin");
        std::fs::create_dir_all(&skin_src).unwrap();
        std::fs::write(
            skin_src.join("skin.ini"),
            "[General]\nVersion: 2.6\nName: My Skin\n",
        )
        .unwrap();
        std::fs::write(
            skin_src.join("hitcircle.png"),
            nagoya_client_skin::fixtures::marker_sd_png(),
        )
        .unwrap();
        let stored = import_skin_path(&skin_src, &dst_paths).unwrap();
        assert!(stored.starts_with("my-skin-"));
        let skins = list_available_skins(&dst_paths);
        assert!(skins.iter().any(|s| s == &stored));
        let pkg =
            load_skin_package(&dst_paths, &stored, CompatibilityProfile::StableCompat).unwrap();
        assert_eq!(pkg.config.general.name.as_deref(), Some("My Skin"));
        let _ = std::fs::remove_dir_all(&src_paths.root);
        let _ = std::fs::remove_dir_all(&dst_paths.root);
    }

    #[test]
    fn rejects_unsafe_archive_and_bad_paths() {
        let paths = temp_paths("bad");
        paths.ensure_dirs().unwrap();
        assert!(import_beatmap_path(Path::new("/no/such/file.osz"), &paths).is_err());
        let bad = paths.root.join("bad.osz");
        std::fs::write(&bad, b"not a zip").unwrap();
        assert!(import_beatmap_path(&bad, &paths).is_err());
        assert!(sanitize_relative("../evil").is_err());
        assert!(sanitize_relative("ok/path.png").is_ok());
        let _ = std::fs::remove_dir_all(&paths.root);
    }
}
