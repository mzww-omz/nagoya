//! Immutable skin package import (directory and `.osk`), content
//! hashing and asset validation.
//!
//! Specification: `docs/research/client/skinning.md` §2.1 (package
//! forms), §10.1 (import pipeline and security limits), §10.4
//! (validation report severity policy), §11 (malformed/incomplete
//! skins) and `docs/research/client/skin-compatibility.md` §5.4
//! (fixtures F10, F11).
//!
//! Pipeline ([PROPOSED] skinning.md §10.1):
//!
//! ```text
//! archive/directory
//!   → enforce entry/byte/ratio/path limits      (resources::archive for .osk;
//!   → normalize names, reject collisions          mirrored checks for directories)
//!   → parse skin.ini with bounded diagnostics
//!   → validate asset headers/decodes within limits
//!   → compute content hash over ALL entries + config
//!   → publish immutable SkinPackage
//! ```
//!
//! Severity policy (§10.4): resource-limit violations and unreadable
//! mandatory configuration are `Error` and reject the import; corrupt
//! individual resources are `Warning` and the package loads (the
//! resolver applies the invalid-asset policy at lookup time); incomplete
//! ordinary skins are valid and use fallbacks.
//!
//! The content hash covers **all** entry bytes plus the canonical
//! config encoding, so image/audio-only changes can never reuse a stale
//! cache ([OBSERVED-REF] skinning.md §10.1 hashing requirement).

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use nagoya_client_resources::archive::{self, ArchiveError, ArchiveLimits};
use nagoya_client_resources::hash::HashEncoder;

use crate::config::{self, CompatibilityProfile, Diagnostic, ParseLimits, Severity, SkinConfig};
use crate::image;
use crate::resolver::SkinProvider;

/// Limits for package import. All fields mandatory ([PROPOSED]
/// skinning.md §10.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportLimits {
    /// Archive (ZIP) security limits for `.osk` import; the entry count,
    /// per-entry byte and name limits are mirrored for directory import.
    pub archive: ArchiveLimits,
    /// `skin.ini` parser limits.
    pub ini: ParseLimits,
    /// Maximum width×height pixels for any PNG image; a header claiming
    /// more rejects the import before decode (fixture F10f).
    pub max_image_pixels: u32,
    /// Maximum bytes for any audio entry (`.wav`/`.mp3`/`.ogg`).
    pub max_audio_bytes: usize,
    /// Explicit compatibility profile used to parse `skin.ini`
    /// (ADR-0017 §5; default [`CompatibilityProfile::Strict`]).
    pub profile: CompatibilityProfile,
}

impl Default for ImportLimits {
    fn default() -> Self {
        Self {
            archive: ArchiveLimits::default_package(),
            ini: ParseLimits::default(),
            max_image_pixels: 4096 * 4096,
            max_audio_bytes: 8 * 1024 * 1024,
            profile: CompatibilityProfile::Strict,
        }
    }
}

impl ImportLimits {
    /// The decoder byte budget derived from `max_image_pixels`
    /// (4 bytes per pixel plus slack for filter/row buffers).
    pub fn image_decoder_bytes(&self) -> usize {
        self.max_image_pixels as usize * 4 + 64 * 1024
    }
}

/// Package import failures. Every variant is a rejection *before*
/// publication; nothing is partially imported.
#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    /// Archive security/limit violation (`.osk`), or the mirrored
    /// path/collision/limit violation for directory import.
    #[error("archive error: {0}")]
    Archive(#[from] ArchiveError),
    /// Filesystem failure during directory import.
    #[error("I/O error while importing directory: {0}")]
    Io(#[from] std::io::Error),
    /// A PNG header claims more pixels than `max_image_pixels`
    /// (rejected before full allocation/decode; fixture F10f).
    #[error("image {0}x{1} exceeds the pixel limit")]
    ImagePixelLimitExceeded(u32, u32),
    /// An audio entry exceeds `max_audio_bytes`.
    #[error("audio entry '{0}' exceeds the audio byte limit")]
    AudioTooLarge(String),
    /// The `skin.ini` parser reported `Error`-severity diagnostics
    /// (resource-limit violations; skinning.md §10.4).
    #[error("skin.ini parser reported errors: {0:?}")]
    ConfigErrors(Vec<Diagnostic>),
}

/// An immutable imported skin package, identified by its content hash.
///
/// Switching skins never mutates a published package (skinning.md §2.1,
/// §10.2); old `Arc<SkinPackage>` handles stay valid for running
/// sessions (see [`crate::manager`]).
#[derive(Debug, Clone)]
pub struct SkinPackage {
    /// SHA-256 over the sorted (name, bytes) of ALL entries plus the
    /// canonical config encoding.
    pub hash: [u8; 32],
    /// The parsed, typed `skin.ini` configuration.
    pub config: SkinConfig,
    /// All parser/validation diagnostics (any severity).
    pub diagnostics: Vec<Diagnostic>,
    /// Provider label used in resolver traces (additive field: required
    /// to implement [`SkinProvider`], whose `name()` returns `&str`).
    pub name: String,
    entries: BTreeMap<String, Vec<u8>>,
    /// Unique case-insensitive index for deterministic case-fallback
    /// lookup (exact match is always tried first; GAP-R09).
    lower_index: BTreeMap<String, String>,
}

impl SkinPackage {
    /// Imports a `.osk` ZIP archive within `limits`.
    ///
    /// All archive security rules of [`archive::read_zip`] apply:
    /// traversal, absolute paths, symlinks, duplicate/case-colliding
    /// names, compression bombs and oversize entries are rejected before
    /// extraction (fixtures F10a–F10e).
    pub fn import_osk(bytes: &[u8], limits: &ImportLimits) -> Result<SkinPackage, ImportError> {
        let entries = archive::read_zip(bytes, &limits.archive)?;
        let pairs: Vec<(String, Vec<u8>)> = entries.into_iter().map(|e| (e.name, e.data)).collect();
        Self::from_entries(pairs, limits, "osk")
    }

    /// Imports a skin directory within `limits`.
    ///
    /// The same safety checks as archives are enforced: symlinks are
    /// rejected (never followed), entry count/byte/name limits are
    /// enforced while walking, names are normalized to forward-slash
    /// relative paths, and case-insensitive collisions are rejected
    /// (skinning.md §3.1, §10.1).
    pub fn import_directory(
        root: &Path,
        limits: &ImportLimits,
    ) -> Result<SkinPackage, ImportError> {
        let mut files: Vec<(String, PathBuf)> = Vec::new();
        let mut total_bytes: u64 = 0;
        walk_directory(root, root, limits, &mut files, &mut total_bytes)?;

        // Case-collision and duplicate check on normalized names.
        let mut seen_exact: HashSet<&str> = HashSet::new();
        let mut seen_lower: HashSet<String> = HashSet::new();
        for (name, _) in &files {
            if !seen_exact.insert(name.as_str()) {
                return Err(ArchiveError::DuplicateEntry.into());
            }
            if !seen_lower.insert(name.to_lowercase()) {
                return Err(ArchiveError::CaseCollision.into());
            }
        }

        let mut pairs: Vec<(String, Vec<u8>)> = Vec::with_capacity(files.len());
        for (name, path) in &files {
            let data = std::fs::read(path)?;
            if data.len() as u64 > limits.archive.max_entry_bytes {
                return Err(ArchiveError::EntryTooLarge.into());
            }
            pairs.push((name.clone(), data));
        }
        Self::from_entries(pairs, limits, "directory")
    }

    /// Builds a package from normalized (name, bytes) entries.
    ///
    /// This is the shared core of [`SkinPackage::import_osk`] and
    /// [`SkinPackage::import_directory`]; it is public so fixture
    /// generators and tests can build packages in memory without the
    /// filesystem ([PROPOSED]). Names must already be normalized
    /// package-relative paths; duplicates and case collisions are
    /// re-checked here (defense in depth).
    pub fn from_entries(
        entries: Vec<(String, Vec<u8>)>,
        limits: &ImportLimits,
        label: &str,
    ) -> Result<SkinPackage, ImportError> {
        // Root-folder normalization policy (GAP-R10, [PROPOSED]): if there
        // is no root `skin.ini` but every entry lives under one safe common
        // top-level folder that contains `skin.ini`, strip that folder and
        // record a warning diagnostic. Anything else keeps the root
        // requirement and fails/diagnoses normally.
        let mut stripped_root: Option<String> = None;
        let mut normalized = entries;
        if !normalized.iter().any(|(n, _)| n == "skin.ini") {
            let mut top: Option<String> = None;
            let mut common = true;
            for (name, _) in &normalized {
                let mut parts = name.split('/');
                let first = parts.next().unwrap_or("");
                let has_child = parts.next().is_some();
                if !has_child
                    || first.is_empty()
                    || first == "."
                    || first == ".."
                    || name.starts_with('/')
                    || first.contains('\\')
                {
                    common = false;
                    break;
                }
                match &top {
                    None => top = Some(first.to_string()),
                    Some(t) if t == first => {}
                    Some(_) => {
                        common = false;
                        break;
                    }
                }
            }
            if common {
                if let Some(top) = top {
                    let prefix = format!("{top}/");
                    if normalized
                        .iter()
                        .any(|(n, _)| n == &format!("{prefix}skin.ini"))
                    {
                        normalized = normalized
                            .into_iter()
                            .map(|(n, d)| (n[prefix.len()..].to_string(), d))
                            .collect();
                        stripped_root = Some(top);
                    }
                }
            }
        }
        let mut sorted = normalized;
        sorted.sort_by(|a, b| a.0.cmp(&b.0));

        let mut seen_exact: HashSet<String> = HashSet::new();
        let mut seen_lower: HashSet<String> = HashSet::new();
        let mut map: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        let mut lower_index: BTreeMap<String, String> = BTreeMap::new();
        for (name, data) in sorted {
            if name.is_empty()
                || name.starts_with('/')
                || name
                    .split('/')
                    .any(|c| c.is_empty() || c == "." || c == "..")
            {
                return Err(ArchiveError::UnsafePath.into());
            }
            if name.len() > limits.archive.max_name_bytes {
                return Err(ArchiveError::NameTooLong.into());
            }
            if !seen_exact.insert(name.clone()) {
                return Err(ArchiveError::DuplicateEntry.into());
            }
            if !seen_lower.insert(name.to_lowercase()) {
                return Err(ArchiveError::CaseCollision.into());
            }
            lower_index.insert(name.to_lowercase(), name.clone());
            map.insert(name, data);
        }

        // --- skin.ini parsing ---
        let (config, mut diagnostics) = match map.get("skin.ini") {
            Some(bytes) => match std::str::from_utf8(bytes) {
                Ok(text) => config::parse_skin_ini_with_profile(text, &limits.ini, limits.profile),
                Err(_) => {
                    // OPEN-02: legacy encodings are unresolved; the
                    // deterministic fallback is lossy UTF-8 substitution
                    // plus a warning (never a silent mis-parse).
                    let text = String::from_utf8_lossy(bytes);
                    let (cfg, mut diags) =
                        config::parse_skin_ini_with_profile(&text, &limits.ini, limits.profile);
                    diags.insert(
                        0,
                        Diagnostic {
                            severity: Severity::Warning,
                            line: None,
                            key: None,
                            message: "skin.ini is not valid UTF-8; parsed with deterministic replacement characters".to_string(),
                        },
                    );
                    (cfg, diags)
                }
            },
            None => SkinConfig::absent_ini(),
        };
        if let Some(top) = stripped_root {
            diagnostics.insert(
                0,
                Diagnostic {
                    severity: Severity::Warning,
                    line: None,
                    key: None,
                    message: format!(
                        "stripped single root folder '{top}/' to locate skin.ini (root-folder normalization policy)"
                    ),
                },
            );
        }

        // Resource-limit violations in the parser reject the import
        // (skinning.md §10.4 error policy).
        if diagnostics.iter().any(|d| d.severity == Severity::Error) {
            return Err(ImportError::ConfigErrors(diagnostics));
        }

        // --- asset validation within limits ---
        for (name, data) in &map {
            validate_entry(name, data, limits, &mut diagnostics)?;
        }

        // --- content hash over ALL entries + config ---
        let mut enc = HashEncoder::new();
        enc.write_str("nagoya-client-skin/package-v1");
        for (name, data) in &map {
            enc.write_str(name);
            enc.write_bytes(data);
        }
        config.encode(&mut enc);
        let hash = enc.finish();

        let name = format!("{label}-{}", hex_prefix(&hash));
        Ok(SkinPackage {
            hash,
            config,
            diagnostics,
            name,
            entries: map,
            lower_index,
        })
    }

    /// Looks up an entry by exact package-relative name, with a
    /// deterministic unique case-insensitive fallback (GAP-R09).
    ///
    /// Exact match always wins; case-colliding packages are rejected at
    /// import so the fallback can never be ambiguous.
    pub fn get(&self, name: &str) -> Option<&[u8]> {
        if let Some(v) = self.entries.get(name) {
            return Some(v.as_slice());
        }
        let actual = self.lower_index.get(&name.to_lowercase())?;
        self.entries.get(actual).map(Vec::as_slice)
    }

    /// Iterates all entries in sorted name order.
    pub fn entries(&self) -> impl Iterator<Item = (&str, &[u8])> + '_ {
        self.entries
            .iter()
            .map(|(name, data)| (name.as_str(), data.as_slice()))
    }

    /// The number of entries in the package.
    pub fn entry_count(&self) -> usize {
        self.entries.len()
    }
}

impl SkinProvider for SkinPackage {
    fn name(&self) -> &str {
        &self.name
    }

    fn get(&self, candidate: &str) -> Option<&[u8]> {
        if let Some(v) = self.entries.get(candidate) {
            return Some(v.as_slice());
        }
        let actual = self.lower_index.get(&candidate.to_lowercase())?;
        self.entries.get(actual).map(Vec::as_slice)
    }

    fn content_hash(&self) -> Option<[u8; 32]> {
        Some(self.hash)
    }
}

fn hex_prefix(hash: &[u8; 32]) -> String {
    hash[..4].iter().map(|b| format!("{b:02x}")).collect()
}

/// Recursive bounded directory walk. Symlinks are rejected, never
/// followed; all archive-mirrored limits are enforced while walking.
fn walk_directory(
    root: &Path,
    dir: &Path,
    limits: &ImportLimits,
    out: &mut Vec<(String, PathBuf)>,
    total_bytes: &mut u64,
) -> Result<(), ImportError> {
    let read_dir = std::fs::read_dir(dir)?;
    for entry in read_dir {
        let entry = entry?;
        let path = entry.path();
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            return Err(ArchiveError::Symlink.into());
        }
        let name = entry.file_name();
        let name_str = name.to_string_lossy().to_string();
        if name_str.len() > limits.archive.max_name_bytes {
            return Err(ArchiveError::NameTooLong.into());
        }
        if file_type.is_dir() {
            walk_directory(root, &path, limits, out, total_bytes)?;
            continue;
        }
        if !file_type.is_file() {
            // Sockets, devices, ... are rejected like symlinks.
            return Err(ArchiveError::UnsafePath.into());
        }
        if out.len() >= limits.archive.max_entries {
            return Err(ArchiveError::TooManyEntries.into());
        }
        let meta = entry.metadata()?;
        let size = meta.len();
        if size > limits.archive.max_entry_bytes {
            return Err(ArchiveError::EntryTooLarge.into());
        }
        *total_bytes = total_bytes.saturating_add(size);
        if *total_bytes > limits.archive.max_total_uncompressed_bytes {
            return Err(ArchiveError::TotalBytesExceeded.into());
        }
        let relative = path
            .strip_prefix(root)
            .map_err(|_| ArchiveError::UnsafePath)?
            .components()
            .map(|c| c.as_os_str().to_string_lossy().to_string())
            .collect::<Vec<_>>()
            .join("/");
        if relative.is_empty() {
            return Err(ArchiveError::UnsafePath.into());
        }
        out.push((relative, path));
    }
    Ok(())
}

/// Validates one entry's resource limits and structure. Limit
/// violations reject the import; corrupt individual resources only
/// produce a `Warning` (the resolver re-validates at lookup time and
/// never publishes a partial decode).
fn validate_entry(
    name: &str,
    data: &[u8],
    limits: &ImportLimits,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<(), ImportError> {
    let lower = name.to_lowercase();
    if lower.ends_with(".png") {
        match image::png_ihdr_dimensions(data) {
            Some((w, h)) => {
                if u64::from(w) * u64::from(h) > u64::from(limits.max_image_pixels) {
                    // F10f: rejected before full allocation/decode.
                    return Err(ImportError::ImagePixelLimitExceeded(w, h));
                }
                if let Err(reason) = image::decode_image_bounded(
                    data,
                    limits.max_image_pixels,
                    limits.image_decoder_bytes(),
                ) {
                    diagnostics.push(Diagnostic {
                        severity: Severity::Warning,
                        line: None,
                        key: None,
                        message: format!("image '{name}' failed bounded decode: {reason}"),
                    });
                }
            }
            None => diagnostics.push(Diagnostic {
                severity: Severity::Warning,
                line: None,
                key: None,
                message: format!("entry '{name}' has a .png extension but no valid PNG header"),
            }),
        }
    } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        if let Err(reason) =
            image::decode_image_bounded(data, limits.max_image_pixels, limits.image_decoder_bytes())
        {
            diagnostics.push(Diagnostic {
                severity: Severity::Warning,
                line: None,
                key: None,
                message: format!("image '{name}' failed bounded decode: {reason}"),
            });
        }
    } else if lower.ends_with(".wav") || lower.ends_with(".mp3") || lower.ends_with(".ogg") {
        if data.len() > limits.max_audio_bytes {
            return Err(ImportError::AudioTooLarge(name.to_string()));
        }
        if lower.ends_with(".wav") {
            validate_wav(name, data, diagnostics);
        } else if lower.ends_with(".ogg") && (data.len() < 4 || &data[0..4] != b"OggS") {
            diagnostics.push(Diagnostic {
                severity: Severity::Warning,
                line: None,
                key: None,
                message: format!("audio entry '{name}' has no OggS capture pattern"),
            });
        }
        // .mp3 receives the size bound only (frame-sync validation is a
        // documented gap; the resolver applies the same light policy).
    }
    Ok(())
}

/// Light deterministic WAV structural check: RIFF/WAVE magic and a
/// declared RIFF size consistent with the actual byte length
/// (truncation detection, fixture F10g). Full PCM validation is a
/// documented gap.
fn validate_wav(name: &str, data: &[u8], diagnostics: &mut Vec<Diagnostic>) {
    fn bad(diagnostics: &mut Vec<Diagnostic>, name: &str, msg: &str) {
        diagnostics.push(Diagnostic {
            severity: Severity::Warning,
            line: None,
            key: None,
            message: format!("audio entry '{name}': {msg}"),
        });
    }
    if data.len() < 12 {
        bad(diagnostics, name, "truncated WAV header");
        return;
    }
    if &data[0..4] != b"RIFF" || &data[8..12] != b"WAVE" {
        bad(diagnostics, name, "missing RIFF/WAVE magic");
        return;
    }
    let riff_size = u32::from_le_bytes([data[4], data[5], data[6], data[7]]) as u64;
    if riff_size + 8 > data.len() as u64 {
        bad(
            diagnostics,
            name,
            "declared RIFF size exceeds the actual data (truncated)",
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;

    fn limits() -> ImportLimits {
        ImportLimits::default()
    }

    #[test]
    fn import_osk_roundtrip_and_hash_determinism() {
        let entries = vec![
            (
                "skin.ini".to_string(),
                b"[General]\nVersion: 2.5\n".to_vec(),
            ),
            ("marker.png".to_string(), fixtures::marker_sd_png()),
            ("PROVENANCE".to_string(), fixtures::provenance_bytes()),
        ];
        let zip = archive::write_zip_stored(&entries);
        let a = SkinPackage::import_osk(&zip, &limits()).unwrap();
        let b = SkinPackage::import_osk(&zip, &limits()).unwrap();
        assert_eq!(a.hash, b.hash, "identical bytes must hash identically");
        assert_eq!(a.config.resolved_version, config::SkinVersion::V2_5);
        assert_eq!(
            a.get("marker.png"),
            Some(fixtures::marker_sd_png().as_slice())
        );
        let names: Vec<&str> = a.entries().map(|(n, _)| n).collect();
        assert_eq!(names, vec!["PROVENANCE", "marker.png", "skin.ini"]);

        // Different pixels -> different hash (F11 primitive).
        let mut entries2 = entries.clone();
        entries2[1].1 = fixtures::marker_hd_png();
        let zip2 = archive::write_zip_stored(&entries2);
        let c = SkinPackage::import_osk(&zip2, &limits()).unwrap();
        assert_ne!(a.hash, c.hash);
    }

    #[test]
    fn absent_ini_resolves_latest_with_info() {
        // F01.
        let entries = vec![
            ("marker.png".to_string(), fixtures::marker_sd_png()),
            ("PROVENANCE".to_string(), fixtures::provenance_bytes()),
        ];
        let pkg = SkinPackage::from_entries(entries, &limits(), "fixture").unwrap();
        assert_eq!(
            pkg.config.declared_version,
            config::DeclaredVersion::AbsentIni
        );
        assert_eq!(pkg.config.resolved_version, config::SkinVersion::V2_7);
        assert!(pkg
            .diagnostics
            .iter()
            .any(|d| d.severity == Severity::Info && d.message.contains("absent")));
    }

    #[test]
    fn empty_ini_is_version_1_0() {
        // F00.
        let entries = vec![
            ("skin.ini".to_string(), Vec::new()),
            ("marker.png".to_string(), fixtures::marker_sd_png()),
        ];
        let pkg = SkinPackage::from_entries(entries, &limits(), "fixture").unwrap();
        assert_eq!(pkg.config.resolved_version, config::SkinVersion::V1_0);
        assert!(!pkg
            .diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error));
    }

    #[test]
    fn invalid_utf8_ini_warns_but_loads() {
        // F09: invalid UTF-8 -> deterministic lossy parse + warning.
        let entries = vec![
            ("skin.ini".to_string(), vec![0xFF, 0xFE, b'\n', b'X']),
            ("marker.png".to_string(), fixtures::marker_sd_png()),
        ];
        let pkg = SkinPackage::from_entries(entries, &limits(), "fixture").unwrap();
        assert!(pkg
            .diagnostics
            .iter()
            .any(|d| d.severity == Severity::Warning && d.message.contains("UTF-8")));
    }

    #[test]
    fn parser_error_severity_rejects_import() {
        let tight = ImportLimits {
            ini: ParseLimits {
                max_ini_bytes: 4,
                ..ParseLimits::default()
            },
            ..limits()
        };
        let entries = vec![(
            "skin.ini".to_string(),
            b"[General]\nCursorCentre: 0\n".to_vec(),
        )];
        let err = SkinPackage::from_entries(entries, &tight, "fixture").unwrap_err();
        assert!(matches!(err, ImportError::ConfigErrors(_)));
    }

    #[test]
    fn f10a_traversal_and_absolute_rejected() {
        for name in ["../outside.png", "a/../../b.png", "/abs.png", "C:/evil.png"] {
            let zip = archive::write_zip(&[archive::ZipEntrySpec::stored(name, vec![1])]);
            let err = SkinPackage::import_osk(&zip, &limits()).unwrap_err();
            assert!(matches!(
                err,
                ImportError::Archive(ArchiveError::UnsafePath)
                    | ImportError::Archive(ArchiveError::AbsolutePath)
            ));
        }
    }

    #[test]
    fn f10b_symlink_rejected() {
        let mut spec = archive::ZipEntrySpec::stored("link.png", b"target".to_vec());
        spec.unix_mode = Some(0o120777);
        let zip = archive::write_zip(&[spec]);
        let err = SkinPackage::import_osk(&zip, &limits()).unwrap_err();
        assert!(matches!(err, ImportError::Archive(ArchiveError::Symlink)));
    }

    #[test]
    fn f10c_case_collision_rejected() {
        let zip = archive::write_zip(&[
            archive::ZipEntrySpec::stored("A.png", vec![1]),
            archive::ZipEntrySpec::stored("a.png", vec![2]),
        ]);
        let err = SkinPackage::import_osk(&zip, &limits()).unwrap_err();
        assert!(matches!(
            err,
            ImportError::Archive(ArchiveError::CaseCollision)
        ));
    }

    #[test]
    fn f10d_duplicate_entries_rejected() {
        let zip = archive::write_zip(&[
            archive::ZipEntrySpec::stored("a.png", vec![1]),
            archive::ZipEntrySpec::stored("a.png", vec![2]),
        ]);
        let err = SkinPackage::import_osk(&zip, &limits()).unwrap_err();
        assert!(matches!(
            err,
            ImportError::Archive(ArchiveError::DuplicateEntry)
        ));
    }

    #[test]
    fn f10e_compression_bomb_rejected() {
        let bomb = vec![0u8; 100_000];
        let zip = archive::write_zip(&[archive::ZipEntrySpec::deflate("bomb.bin", bomb)]);
        let tight = ImportLimits {
            archive: ArchiveLimits {
                max_compression_ratio: 10,
                ..ArchiveLimits::default_package()
            },
            ..limits()
        };
        let err = SkinPackage::import_osk(&zip, &tight).unwrap_err();
        assert!(matches!(
            err,
            ImportError::Archive(ArchiveError::CompressionRatioExceeded)
        ));
    }

    #[test]
    fn f10f_oversized_image_header_rejected_before_decode() {
        let zip = archive::write_zip(&[archive::ZipEntrySpec::stored(
            "huge.png",
            fixtures::png_with_ihdr_dimensions(100_000, 100_000),
        )]);
        let err = SkinPackage::import_osk(&zip, &limits()).unwrap_err();
        match err {
            ImportError::ImagePixelLimitExceeded(w, h) => {
                assert_eq!((w, h), (100_000, 100_000))
            }
            other => panic!("unexpected error: {other}"),
        }
    }

    #[test]
    fn f10g_truncated_resources_warn_but_package_loads() {
        let mut png = fixtures::marker_sd_png();
        png.truncate(png.len() / 2);
        let mut wav = fixtures::wav_pcm(0, 0, 80);
        wav.truncate(wav.len() / 2);
        let entries = vec![
            ("broken.png".to_string(), png),
            ("broken.wav".to_string(), wav),
            ("PROVENANCE".to_string(), fixtures::provenance_bytes()),
        ];
        let pkg = SkinPackage::from_entries(entries, &limits(), "fixture").unwrap();
        let warnings: Vec<_> = pkg
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Warning)
            .collect();
        assert_eq!(
            warnings.len(),
            2,
            "expected two warnings: {:?}",
            pkg.diagnostics
        );
        // No partial resource is published as valid: the resolver will
        // treat these as Invalid at lookup time (tested in resolver).
    }

    #[test]
    fn oversize_audio_rejected() {
        let tight = ImportLimits {
            max_audio_bytes: 16,
            ..limits()
        };
        let entries = vec![("big.wav".to_string(), fixtures::wav_pcm(0, 0, 80))];
        let err = SkinPackage::from_entries(entries, &tight, "fixture").unwrap_err();
        assert!(matches!(err, ImportError::AudioTooLarge(_)));
    }

    #[test]
    fn from_entries_rejects_unsafe_names() {
        for name in ["../x.png", "/abs.png", "a/../b.png", ""] {
            let entries = vec![(name.to_string(), vec![1])];
            let err = SkinPackage::from_entries(entries, &limits(), "fixture").unwrap_err();
            assert!(matches!(
                err,
                ImportError::Archive(ArchiveError::UnsafePath)
            ));
        }
    }

    #[test]
    fn directory_import_matches_memory_import() {
        // Directory import produces the same hash as the equivalent
        // in-memory entries (deterministic namespace).
        let root = std::env::temp_dir().join(format!(
            "nagoya-skin-test-{}-{}",
            std::process::id(),
            "dir-import"
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::write(root.join("skin.ini"), b"[General]\nVersion: 2.0\n").unwrap();
        std::fs::write(root.join("marker.png"), fixtures::marker_sd_png()).unwrap();
        std::fs::write(root.join("sub").join("deep.png"), fixtures::marker_sd_png()).unwrap();

        let from_dir = SkinPackage::import_directory(&root, &limits()).unwrap();
        let from_mem = SkinPackage::from_entries(
            vec![
                (
                    "skin.ini".to_string(),
                    b"[General]\nVersion: 2.0\n".to_vec(),
                ),
                ("marker.png".to_string(), fixtures::marker_sd_png()),
                ("sub/deep.png".to_string(), fixtures::marker_sd_png()),
            ],
            &limits(),
            "directory",
        )
        .unwrap();
        assert_eq!(from_dir.hash, from_mem.hash);
        assert_eq!(
            from_dir.get("sub/deep.png"),
            Some(fixtures::marker_sd_png().as_slice())
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn directory_import_rejects_symlinks() {
        let root = std::env::temp_dir().join(format!(
            "nagoya-skin-test-{}-{}",
            std::process::id(),
            "symlink"
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("real.png"), fixtures::marker_sd_png()).unwrap();
        std::os::unix::fs::symlink(root.join("real.png"), root.join("link.png")).unwrap();
        let err = SkinPackage::import_directory(&root, &limits()).unwrap_err();
        assert!(matches!(err, ImportError::Archive(ArchiveError::Symlink)));
        let _ = std::fs::remove_dir_all(&root);
    }
}
