//! Bounded `.osz` (ZIP) extraction, reusing
//! [`nagoya_client_resources::archive::read_zip`].

use nagoya_client_resources::archive::{self, ArchiveLimits};

use crate::model::{Beatmap, BeatmapError, ParseLimits};

/// Maximum number of characters of an entry name embedded in a
/// diagnostic message (bounded diagnostics).
const DIAG_NAME_CHARS: usize = 64;

fn truncate(s: &str, max_chars: usize) -> String {
    s.chars().take(max_chars).collect()
}

/// Case-insensitive `.osu` suffix check (packages in the wild use both
/// `.osu` and `.OSU`).
fn is_osu_entry(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".osu")
}

/// Extracts and parses every `.osu` entry of a `.osz` (ZIP) archive
/// within the given limits.
///
/// - Archive structure, paths, sizes and counts are validated by
///   [`archive::read_zip`] (path traversal, absolute paths, symlinks,
///   duplicate/case-colliding names, compression bombs and oversize
///   entries are rejected while reading). Archive failures are reported
///   as [`BeatmapError::Malformed`] with an `"archive: ..."` message
///   (the binding [`BeatmapError`] variant set has no archive variant;
///   reported as a contract note).
/// - Entries whose name does not end in `.osu` (case-insensitive) —
///   audio, images, ... — are ignored.
/// - Each `.osu` entry must be valid UTF-8 and parse within
///   `parse_limits`; the first failing entry aborts the extraction.
///   [`BeatmapError::Malformed`] messages gain the entry name (truncated
///   to 64 characters); all other error kinds (`TooLarge`,
///   `LineTooLong`, `TooManyObjects`, `TooManyTimingPoints`,
///   `UnsupportedMode`) are propagated unchanged.
/// - Beatmaps are returned in archive name order (the reader sorts
///   entries deterministically). An archive without `.osu` entries
///   yields an empty vector.
///
/// [PROPOSED] client contracts, `nagoya-client-beatmap` section.
pub fn extract_osz(
    bytes: &[u8],
    limits: &ArchiveLimits,
    parse_limits: &ParseLimits,
) -> Result<Vec<Beatmap>, BeatmapError> {
    Ok(extract_osz_bundle(bytes, limits, parse_limits)?.beatmaps)
}

/// A parsed `.osz` archive retaining its resource entries for
/// beatmap-local skin interpretation (GAP-R14).
#[derive(Debug, Clone, PartialEq)]
pub struct OszBundle {
    /// Parsed `.osu` beatmaps in archive name order.
    pub beatmaps: Vec<Beatmap>,
    /// All archive entries (name, bytes) in deterministic archive order.
    pub entries: Vec<(String, Vec<u8>)>,
}

/// Extracts and parses every `.osu` entry of a `.osz` archive while also
/// returning all bounded archive entries for beatmap-local skins.
pub fn extract_osz_bundle(
    bytes: &[u8],
    limits: &ArchiveLimits,
    parse_limits: &ParseLimits,
) -> Result<OszBundle, BeatmapError> {
    let entries = archive::read_zip(bytes, limits)
        .map_err(|e| BeatmapError::Malformed(format!("archive: {e}")))?;
    let mut beatmaps = Vec::new();
    let mut all_entries = Vec::with_capacity(entries.len());
    for entry in entries {
        all_entries.push((entry.name.clone(), entry.data.clone()));
        if !is_osu_entry(&entry.name) {
            continue;
        }
        let name = truncate(&entry.name, DIAG_NAME_CHARS);
        let text = std::str::from_utf8(&entry.data).map_err(|e| {
            BeatmapError::Malformed(format!("archive entry \"{name}\" is not UTF-8: {e}"))
        })?;
        let beatmap = Beatmap::parse(text, parse_limits).map_err(|e| match e {
            BeatmapError::Malformed(msg) => {
                BeatmapError::Malformed(format!("archive entry \"{name}\": {msg}"))
            }
            other => other,
        })?;
        beatmaps.push(beatmap);
    }
    Ok(OszBundle {
        beatmaps,
        entries: all_entries,
    })
}

#[cfg(test)]
mod tests {
    use super::is_osu_entry;

    #[test]
    fn osu_suffix_matching() {
        assert!(is_osu_entry("diff.osu"));
        assert!(is_osu_entry("DIFF.OSU"));
        assert!(is_osu_entry("set/Diff.Osu"));
        assert!(!is_osu_entry("audio.mp3"));
        assert!(!is_osu_entry("osu"));
        assert!(!is_osu_entry("diff.osu.bak"));
        assert!(!is_osu_entry(""));
    }
}
