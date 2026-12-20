//! Bounded ZIP archive reading and deterministic fixture writing.
//!
//! Security contract ([PROPOSED] skinning.md §10.1, REQ-SK-08;
//! skin-compatibility.md F10): archive import must
//!
//! - reject absolute paths, `..` traversal, backslash-driven traversal,
//!   symlinks, and entries escaping the package root;
//! - reject case-insensitive filename collisions and ambiguous
//!   duplicate entries;
//! - bound entry count, uncompressed bytes, per-file bytes,
//!   compression ratio, and name length;
//! - decompress incrementally with byte limits, never trusting ZIP
//!   headers alone (declared sizes are verified against actual
//!   decompressed output and CRC-32).
//!
//! The container parsing lives in this crate (deflate via `flate2`)
//! so every limit is enforced *during* the read. Zip64, multi-disk
//! archives, encryption, and unsupported compression methods are
//! rejected outright; `.osk`/`.osz` packages in scope for the client
//! foundation do not need them (documented limitation).

use std::collections::HashSet;
use std::io::Read;

use crc32fast::Hasher as Crc32;

/// Security limits for archive import. All fields are mandatory
/// ([PROPOSED] skinning.md §10.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArchiveLimits {
    /// Maximum number of central-directory entries (files + dirs).
    pub max_entries: usize,
    /// Maximum sum of declared uncompressed bytes.
    pub max_total_uncompressed_bytes: u64,
    /// Maximum declared uncompressed bytes per entry.
    pub max_entry_bytes: u64,
    /// Maximum uncompressed/compressed ratio per entry.
    pub max_compression_ratio: u64,
    /// Maximum entry name length in bytes.
    pub max_name_bytes: usize,
}

impl ArchiveLimits {
    /// Default limits for skin/beatmap package import ([PROPOSED]
    /// values; operators can tighten them per deployment).
    pub fn default_package() -> Self {
        Self {
            max_entries: 4096,
            max_total_uncompressed_bytes: 256 * 1024 * 1024,
            max_entry_bytes: 32 * 1024 * 1024,
            max_compression_ratio: 1000,
            max_name_bytes: 512,
        }
    }
}

/// A fully read, validated archive entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveEntry {
    /// Normalized package-relative name (forward slashes, no `..`,
    /// no leading slash).
    pub name: String,
    /// Decompressed contents, CRC-verified against the archive.
    pub data: Vec<u8>,
}

/// Archive import failures. Every variant is a rejection *before*
/// publication; nothing is partially extracted.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ArchiveError {
    /// More entries than `max_entries`.
    #[error("archive has too many entries")]
    TooManyEntries,
    /// Sum of uncompressed bytes exceeds the budget.
    #[error("archive total uncompressed bytes exceed the limit")]
    TotalBytesExceeded,
    /// One entry exceeds `max_entry_bytes`.
    #[error("archive entry exceeds the per-entry byte limit")]
    EntryTooLarge,
    /// Uncompressed/compressed ratio exceeds the limit (bomb guard).
    #[error("archive entry compression ratio exceeds the limit")]
    CompressionRatioExceeded,
    /// Name contains `..` or otherwise escapes the package root.
    #[error("archive entry path escapes the package root")]
    UnsafePath,
    /// Name is absolute (leading slash or drive letter).
    #[error("archive entry path is absolute")]
    AbsolutePath,
    /// Entry is a symlink (unix mode in external attributes).
    #[error("archive entry is a symlink")]
    Symlink,
    /// Two entries share the exact same normalized name.
    #[error("archive contains a duplicate entry name")]
    DuplicateEntry,
    /// Two entries collide case-insensitively (host-dependent lookup
    /// would be ambiguous; skinning.md §3.1).
    #[error("archive contains case-colliding entry names")]
    CaseCollision,
    /// Container is not a readable ZIP (bad signature, Zip64,
    /// multi-disk, encryption, unsupported method, CRC mismatch,
    /// truncated data, non-UTF-8 name, ...).
    #[error("invalid or unsupported ZIP archive: {0}")]
    InvalidZip(&'static str),
    /// Entry name exceeds `max_name_bytes`.
    #[error("archive entry name is too long")]
    NameTooLong,
}

const EOCD_SIG: u32 = 0x0605_4b50;
const CENTRAL_SIG: u32 = 0x0201_4b50;
const LOCAL_SIG: u32 = 0x0403_4b50;
const METHOD_STORED: u16 = 0;
const METHOD_DEFLATE: u16 = 8;
const FLAG_ENCRYPTED: u16 = 1 << 0;
const S_IFMT: u32 = 0o170000;
const S_IFLNK: u32 = 0o120000;

fn le_u16(b: &[u8], at: usize) -> Result<u16, ArchiveError> {
    let s = b
        .get(at..at + 2)
        .ok_or(ArchiveError::InvalidZip("truncated u16"))?;
    Ok(u16::from_le_bytes([s[0], s[1]]))
}

fn le_u32(b: &[u8], at: usize) -> Result<u32, ArchiveError> {
    let s = b
        .get(at..at + 4)
        .ok_or(ArchiveError::InvalidZip("truncated u32"))?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// Validates and normalizes an entry name.
///
/// Returns `Ok(None)` for directory entries (skipped by the reader)
/// and `Ok(Some(name))` for files. Rejects absolute paths, drive
/// letters, `..` components, and empty results.
fn normalize_name(raw: &str) -> Result<Option<String>, ArchiveError> {
    if raw.is_empty() {
        return Err(ArchiveError::UnsafePath);
    }
    if raw.starts_with('/') || raw.starts_with('\\') {
        return Err(ArchiveError::AbsolutePath);
    }
    let bytes = raw.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' {
        return Err(ArchiveError::AbsolutePath);
    }
    let is_dir = raw.ends_with('/') || raw.ends_with('\\');
    let mut components: Vec<&str> = Vec::new();
    for part in raw.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => return Err(ArchiveError::UnsafePath),
            c => components.push(c),
        }
    }
    if components.is_empty() {
        return Err(ArchiveError::UnsafePath);
    }
    if is_dir {
        return Ok(None);
    }
    Ok(Some(components.join("/")))
}

struct CentralEntry {
    flags: u16,
    method: u16,
    crc32: u32,
    compressed_size: u64,
    uncompressed_size: u64,
    name: String,
    external_attrs: u32,
    local_header_offset: u64,
}

/// Reads a ZIP archive fully within `limits`, enforcing every
/// security rule during the parse. Output entries are sorted by
/// normalized name for deterministic downstream processing.
pub fn read_zip(bytes: &[u8], limits: &ArchiveLimits) -> Result<Vec<ArchiveEntry>, ArchiveError> {
    // --- Locate the End Of Central Directory record (scan backwards
    // over the maximum possible comment size). ---
    let search_start = bytes.len().saturating_sub(22 + 65_535);
    let mut eocd_at = None;
    for i in (search_start..bytes.len().saturating_sub(3)).rev() {
        if le_u32(bytes, i)? == EOCD_SIG {
            eocd_at = Some(i);
            break;
        }
    }
    let eocd = eocd_at.ok_or(ArchiveError::InvalidZip("EOCD not found"))?;
    let disk = le_u16(bytes, eocd + 4)?;
    let cd_disk = le_u16(bytes, eocd + 6)?;
    let entries_disk = le_u16(bytes, eocd + 8)?;
    let entries_total = le_u16(bytes, eocd + 10)?;
    let cd_size = le_u32(bytes, eocd + 12)?;
    let cd_offset = le_u32(bytes, eocd + 16)?;
    if disk != 0 || cd_disk != 0 || entries_disk != entries_total {
        return Err(ArchiveError::InvalidZip("multi-disk archive"));
    }
    if entries_total == 0xFFFF || cd_size == 0xFFFF_FFFF || cd_offset == 0xFFFF_FFFF {
        return Err(ArchiveError::InvalidZip("Zip64 archive"));
    }
    let count = entries_total as usize;
    if count > limits.max_entries {
        return Err(ArchiveError::TooManyEntries);
    }
    let cd_end = (cd_offset as usize)
        .checked_add(cd_size as usize)
        .ok_or(ArchiveError::InvalidZip("central directory overflow"))?;
    if cd_end > bytes.len() {
        return Err(ArchiveError::InvalidZip("central directory out of bounds"));
    }

    // --- Parse central directory entries. ---
    let mut central = Vec::with_capacity(count);
    let mut at = cd_offset as usize;
    for _ in 0..count {
        if le_u32(bytes, at)? != CENTRAL_SIG {
            return Err(ArchiveError::InvalidZip("bad central header"));
        }
        let flags = le_u16(bytes, at + 8)?;
        let method = le_u16(bytes, at + 10)?;
        let crc32 = le_u32(bytes, at + 16)?;
        let csize = le_u32(bytes, at + 20)? as u64;
        let usize_ = le_u32(bytes, at + 24)? as u64;
        let name_len = le_u16(bytes, at + 28)? as usize;
        let extra_len = le_u16(bytes, at + 30)? as usize;
        let comment_len = le_u16(bytes, at + 32)? as usize;
        let external_attrs = le_u32(bytes, at + 38)?;
        let local_off = le_u32(bytes, at + 42)? as u64;
        if name_len > limits.max_name_bytes {
            return Err(ArchiveError::NameTooLong);
        }
        let name_start = at + 46;
        let name_end = name_start
            .checked_add(name_len)
            .ok_or(ArchiveError::InvalidZip("name overflow"))?;
        let name_bytes = bytes
            .get(name_start..name_end)
            .ok_or(ArchiveError::InvalidZip("truncated name"))?;
        let name = std::str::from_utf8(name_bytes)
            .map_err(|_| ArchiveError::InvalidZip("non-UTF-8 entry name"))?
            .to_string();
        central.push(CentralEntry {
            flags,
            method,
            crc32,
            compressed_size: csize,
            uncompressed_size: usize_,
            name,
            external_attrs,
            local_header_offset: local_off,
        });
        at = name_end
            .checked_add(extra_len)
            .and_then(|v| v.checked_add(comment_len))
            .ok_or(ArchiveError::InvalidZip("entry overflow"))?;
        if at > cd_end {
            return Err(ArchiveError::InvalidZip("central entry out of bounds"));
        }
    }

    // --- Validate names, collisions, sizes, ratios. ---
    let mut seen_exact: HashSet<String> = HashSet::new();
    let mut seen_lower: HashSet<String> = HashSet::new();
    let mut total_uncompressed: u64 = 0;
    for e in &central {
        if e.flags & FLAG_ENCRYPTED != 0 {
            return Err(ArchiveError::InvalidZip("encrypted entry"));
        }
        if e.method != METHOD_STORED && e.method != METHOD_DEFLATE {
            return Err(ArchiveError::InvalidZip("unsupported compression method"));
        }
        let unix_mode = e.external_attrs >> 16;
        if unix_mode & S_IFMT == S_IFLNK {
            return Err(ArchiveError::Symlink);
        }
        let normalized = match normalize_name(&e.name)? {
            Some(n) => n,
            None => continue, // directory entry: validated, then skipped
        };
        if !seen_exact.insert(normalized.clone()) {
            return Err(ArchiveError::DuplicateEntry);
        }
        if !seen_lower.insert(normalized.to_lowercase()) {
            return Err(ArchiveError::CaseCollision);
        }
        if e.uncompressed_size > limits.max_entry_bytes {
            return Err(ArchiveError::EntryTooLarge);
        }
        if e.compressed_size == 0 && e.uncompressed_size > 0 {
            return Err(ArchiveError::CompressionRatioExceeded);
        }
        if e.compressed_size > 0
            && e.uncompressed_size
                > e.compressed_size
                    .saturating_mul(limits.max_compression_ratio)
        {
            return Err(ArchiveError::CompressionRatioExceeded);
        }
        // The compressed read itself is bounded as well: deflate output
        // can slightly exceed the input for tiny payloads, so allow a
        // small constant slack over the per-entry budget.
        let read_cap = limits.max_entry_bytes.saturating_add(4096);
        if e.compressed_size > read_cap {
            return Err(ArchiveError::EntryTooLarge);
        }
        total_uncompressed = total_uncompressed.saturating_add(e.uncompressed_size);
        if total_uncompressed > limits.max_total_uncompressed_bytes {
            return Err(ArchiveError::TotalBytesExceeded);
        }
    }

    // --- Extract and verify each file entry. ---
    let mut out: Vec<ArchiveEntry> = Vec::new();
    for e in &central {
        let name = match normalize_name(&e.name)? {
            Some(n) => n,
            None => continue,
        };
        let data = read_entry_data(bytes, e, limits)?;
        out.push(ArchiveEntry { name, data });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

fn read_entry_data(
    bytes: &[u8],
    e: &CentralEntry,
    limits: &ArchiveLimits,
) -> Result<Vec<u8>, ArchiveError> {
    let local_at = e.local_header_offset as usize;
    if le_u32(bytes, local_at)? != LOCAL_SIG {
        return Err(ArchiveError::InvalidZip("bad local header"));
    }
    let local_name_len = le_u16(bytes, local_at + 26)? as usize;
    let local_extra_len = le_u16(bytes, local_at + 28)? as usize;
    let data_start = local_at
        .checked_add(30 + local_name_len + local_extra_len)
        .ok_or(ArchiveError::InvalidZip("local header overflow"))?;
    let data_end = data_start
        .checked_add(e.compressed_size as usize)
        .ok_or(ArchiveError::InvalidZip("entry data overflow"))?;
    let compressed = bytes
        .get(data_start..data_end)
        .ok_or(ArchiveError::InvalidZip("truncated entry data"))?;

    let expected = e.uncompressed_size as usize;
    let data: Vec<u8> = match e.method {
        METHOD_STORED => {
            if compressed.len() != expected {
                return Err(ArchiveError::InvalidZip("stored size mismatch"));
            }
            compressed.to_vec()
        }
        METHOD_DEFLATE => {
            // Decompress incrementally with a hard cap one byte above
            // the declared size: a lying header can never make us
            // allocate or produce more than declared (+1 to detect).
            let decoder = flate2::read::DeflateDecoder::new(compressed);
            let mut limited = decoder.take(expected as u64 + 1);
            let mut buf = Vec::with_capacity(expected.min(1 << 20));
            limited
                .read_to_end(&mut buf)
                .map_err(|_| ArchiveError::InvalidZip("deflate decompression failed"))?;
            if buf.len() != expected {
                return Err(ArchiveError::InvalidZip("decompressed size mismatch"));
            }
            buf
        }
        _ => return Err(ArchiveError::InvalidZip("unsupported compression method")),
    };

    let mut hasher = Crc32::new();
    hasher.update(&data);
    if hasher.finalize() != e.crc32 {
        return Err(ArchiveError::InvalidZip("CRC-32 mismatch"));
    }
    let _ = limits; // limits already enforced on declared sizes above
    Ok(data)
}

/// Compression method for [`write_zip`] fixture entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZipMethod {
    /// Stored (uncompressed).
    Stored,
    /// Deflate (via `flate2`, default compression level).
    Deflate,
}

/// A raw fixture entry for [`write_zip`]. The writer performs NO
/// validation: it exists to generate deterministic archives, including
/// deliberately malicious ones (traversal names, symlinks, duplicates,
/// bombs) for security tests.
#[derive(Debug, Clone)]
pub struct ZipEntrySpec {
    /// Entry name exactly as written into the archive.
    pub name: String,
    /// Entry payload.
    pub data: Vec<u8>,
    /// Compression method.
    pub method: ZipMethod,
    /// Optional unix mode placed in the external attributes high word
    /// (e.g. `0o120777` for a symlink fixture).
    pub unix_mode: Option<u32>,
}

impl ZipEntrySpec {
    /// A stored, regular-file entry.
    pub fn stored(name: &str, data: Vec<u8>) -> Self {
        Self {
            name: name.to_string(),
            data,
            method: ZipMethod::Stored,
            unix_mode: None,
        }
    }

    /// A deflate-compressed, regular-file entry.
    pub fn deflate(name: &str, data: Vec<u8>) -> Self {
        Self {
            name: name.to_string(),
            data,
            method: ZipMethod::Deflate,
            unix_mode: None,
        }
    }
}

/// Deterministic ZIP writer for fixtures.
///
/// Entries are written in the given order (NOT sorted — malicious
/// fixtures need duplicates and specific orders) with a fixed
/// modification time (1980-01-01 00:00:00), no extra fields, no
/// comments, and no data descriptors. Output bytes are therefore
/// identical across runs and hosts.
pub fn write_zip(entries: &[ZipEntrySpec]) -> Vec<u8> {
    struct Written {
        name: String,
        method: u16,
        crc32: u32,
        compressed: Vec<u8>,
        uncompressed_size: u32,
        external_attrs: u32,
        local_offset: u32,
    }

    let mut out: Vec<u8> = Vec::new();
    let mut written: Vec<Written> = Vec::with_capacity(entries.len());

    for spec in entries {
        let (method, compressed) = match spec.method {
            ZipMethod::Stored => (METHOD_STORED, spec.data.clone()),
            ZipMethod::Deflate => {
                use std::io::Write;
                let mut encoder =
                    flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
                encoder
                    .write_all(&spec.data)
                    .expect("writing to a Vec cannot fail");
                (
                    METHOD_DEFLATE,
                    encoder
                        .finish()
                        .expect("finishing a Vec encoder cannot fail"),
                )
            }
        };
        let mut hasher = Crc32::new();
        hasher.update(&spec.data);
        let crc32 = hasher.finalize();
        let local_offset = out.len() as u32;
        let name_bytes = spec.name.as_bytes();

        // Local file header.
        out.extend_from_slice(&LOCAL_SIG.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed
        out.extend_from_slice(&0u16.to_le_bytes()); // flags
        out.extend_from_slice(&method.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // mod time (fixed)
        out.extend_from_slice(&0x21u16.to_le_bytes()); // mod date 1980-01-01
        out.extend_from_slice(&crc32.to_le_bytes());
        out.extend_from_slice(&(compressed.len() as u32).to_le_bytes());
        out.extend_from_slice(&(spec.data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra len
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(&compressed);

        written.push(Written {
            name: spec.name.clone(),
            method,
            crc32,
            compressed,
            uncompressed_size: spec.data.len() as u32,
            external_attrs: spec.unix_mode.unwrap_or(0o100644) << 16,
            local_offset,
        });
    }

    // Central directory.
    let cd_offset = out.len() as u32;
    for w in &written {
        let name_bytes = w.name.as_bytes();
        out.extend_from_slice(&CENTRAL_SIG.to_le_bytes());
        out.extend_from_slice(&0x0314u16.to_le_bytes()); // version made by (unix, 2.0)
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed
        out.extend_from_slice(&0u16.to_le_bytes()); // flags
        out.extend_from_slice(&w.method.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // mod time
        out.extend_from_slice(&0x21u16.to_le_bytes()); // mod date
        out.extend_from_slice(&w.crc32.to_le_bytes());
        out.extend_from_slice(&(w.compressed.len() as u32).to_le_bytes());
        out.extend_from_slice(&w.uncompressed_size.to_le_bytes());
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra len
        out.extend_from_slice(&0u16.to_le_bytes()); // comment len
        out.extend_from_slice(&0u16.to_le_bytes()); // disk start
        out.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
        out.extend_from_slice(&w.external_attrs.to_le_bytes());
        out.extend_from_slice(&w.local_offset.to_le_bytes());
        out.extend_from_slice(name_bytes);
    }
    let cd_size = out.len() as u32 - cd_offset;

    // End of central directory.
    out.extend_from_slice(&EOCD_SIG.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // disk
    out.extend_from_slice(&0u16.to_le_bytes()); // cd disk
    out.extend_from_slice(&(written.len() as u16).to_le_bytes());
    out.extend_from_slice(&(written.len() as u16).to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // comment len
    out
}

/// Deterministic ZIP writer for well-formed fixture packages: entries
/// sorted by name, stored (uncompressed), regular files.
pub fn write_zip_stored(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut specs: Vec<ZipEntrySpec> = entries
        .iter()
        .map(|(n, d)| ZipEntrySpec::stored(n, d.clone()))
        .collect();
    specs.sort_by(|a, b| a.name.cmp(&b.name));
    write_zip(&specs)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limits() -> ArchiveLimits {
        ArchiveLimits {
            max_entries: 16,
            max_total_uncompressed_bytes: 1_000_000,
            max_entry_bytes: 100_000,
            max_compression_ratio: 100,
            max_name_bytes: 256,
        }
    }

    #[test]
    fn roundtrip_stored_and_deflate() {
        let entries = vec![
            ZipEntrySpec::stored("b.txt", b"hello".to_vec()),
            ZipEntrySpec::deflate("a.txt", b"world world world".to_vec()),
        ];
        let bytes = write_zip(&entries);
        let read = read_zip(&bytes, &limits()).unwrap();
        assert_eq!(read.len(), 2);
        // Output is sorted by name.
        assert_eq!(read[0].name, "a.txt");
        assert_eq!(read[0].data, b"world world world");
        assert_eq!(read[1].name, "b.txt");
        assert_eq!(read[1].data, b"hello");
    }

    #[test]
    fn writer_output_is_deterministic() {
        let entries = vec![ZipEntrySpec::stored("x.png", vec![1, 2, 3])];
        assert_eq!(write_zip(&entries), write_zip(&entries));
    }

    #[test]
    fn rejects_traversal() {
        for name in [
            "../outside.png",
            "a/../../b.png",
            "..\\win.png",
            "a/../b.png",
        ] {
            let bytes = write_zip(&[ZipEntrySpec::stored(name, vec![0])]);
            assert_eq!(
                read_zip(&bytes, &limits()),
                Err(ArchiveError::UnsafePath),
                "name={name}"
            );
        }
    }

    #[test]
    fn rejects_absolute_paths() {
        for name in ["/etc/passwd", "\\abs.png", "C:/evil.png", "C:\\evil.png"] {
            let bytes = write_zip(&[ZipEntrySpec::stored(name, vec![0])]);
            assert_eq!(
                read_zip(&bytes, &limits()),
                Err(ArchiveError::AbsolutePath),
                "name={name}"
            );
        }
    }

    #[test]
    fn rejects_symlink_entries() {
        let mut spec = ZipEntrySpec::stored("link.png", b"target".to_vec());
        spec.unix_mode = Some(0o120777);
        let bytes = write_zip(&[spec]);
        assert_eq!(read_zip(&bytes, &limits()), Err(ArchiveError::Symlink));
    }

    #[test]
    fn rejects_duplicate_and_case_collisions() {
        let dup = write_zip(&[
            ZipEntrySpec::stored("a.png", vec![1]),
            ZipEntrySpec::stored("a.png", vec![2]),
        ]);
        assert_eq!(read_zip(&dup, &limits()), Err(ArchiveError::DuplicateEntry));

        let case = write_zip(&[
            ZipEntrySpec::stored("A.png", vec![1]),
            ZipEntrySpec::stored("a.png", vec![2]),
        ]);
        assert_eq!(read_zip(&case, &limits()), Err(ArchiveError::CaseCollision));
    }

    #[test]
    fn rejects_compression_bomb_by_ratio() {
        // Highly compressible payload deflate-compressed.
        let bomb = vec![0u8; 100_000];
        let bytes = write_zip(&[ZipEntrySpec::deflate("bomb.bin", bomb)]);
        let strict = ArchiveLimits {
            max_compression_ratio: 10,
            ..limits()
        };
        assert_eq!(
            read_zip(&bytes, &strict),
            Err(ArchiveError::CompressionRatioExceeded)
        );
        // The same archive passes with a sane ratio limit (100 KB of
        // zeros deflates to roughly 100:1..1000:1 depending on level).
        let permissive = ArchiveLimits {
            max_compression_ratio: 10_000,
            ..limits()
        };
        assert!(read_zip(&bytes, &permissive).is_ok());
    }

    #[test]
    fn rejects_oversize_and_count_limits() {
        let big = write_zip(&[ZipEntrySpec::stored("big.bin", vec![0; 200_000])]);
        assert_eq!(read_zip(&big, &limits()), Err(ArchiveError::EntryTooLarge));

        let many: Vec<ZipEntrySpec> = (0..20)
            .map(|i| ZipEntrySpec::stored(&format!("f{i}.txt"), vec![i as u8]))
            .collect();
        let bytes = write_zip(&many);
        assert_eq!(
            read_zip(&bytes, &limits()),
            Err(ArchiveError::TooManyEntries)
        );
    }

    #[test]
    fn rejects_total_byte_budget() {
        let entries: Vec<ZipEntrySpec> = (0..4)
            .map(|i| ZipEntrySpec::stored(&format!("f{i}.bin",), vec![0; 400_000]))
            .collect();
        let bytes = write_zip(&entries);
        let tight = ArchiveLimits {
            max_total_uncompressed_bytes: 1_000_000,
            max_entry_bytes: 500_000,
            ..limits()
        };
        assert_eq!(
            read_zip(&bytes, &tight),
            Err(ArchiveError::TotalBytesExceeded)
        );
    }

    #[test]
    fn rejects_garbage_and_truncation() {
        assert!(matches!(
            read_zip(b"not a zip", &limits()),
            Err(ArchiveError::InvalidZip(_))
        ));
        let bytes = write_zip(&[ZipEntrySpec::stored("a.txt", b"hello".to_vec())]);
        let truncated = &bytes[..bytes.len() - 10];
        assert!(matches!(
            read_zip(truncated, &limits()),
            Err(ArchiveError::InvalidZip(_))
        ));
    }

    #[test]
    fn rejects_crc_corruption() {
        let mut bytes = write_zip(&[ZipEntrySpec::stored("a.txt", b"hello".to_vec())]);
        // Flip a byte inside the stored payload (after the local header
        // and name): local header 30 + name 5 = payload at 35.
        bytes[35] ^= 0xFF;
        assert!(matches!(
            read_zip(&bytes, &limits()),
            Err(ArchiveError::InvalidZip("CRC-32 mismatch"))
        ));
    }

    #[test]
    fn directory_entries_are_validated_and_skipped() {
        let bytes = write_zip(&[
            ZipEntrySpec::stored("sub/", Vec::new()),
            ZipEntrySpec::stored("sub/a.txt", b"x".to_vec()),
        ]);
        let read = read_zip(&bytes, &limits()).unwrap();
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].name, "sub/a.txt");

        let evil = write_zip(&[ZipEntrySpec::stored("../", Vec::new())]);
        assert_eq!(read_zip(&evil, &limits()), Err(ArchiveError::UnsafePath));
    }

    #[test]
    fn backslash_names_are_normalized() {
        let bytes = write_zip(&[ZipEntrySpec::stored("sub\\a.txt", b"x".to_vec())]);
        let read = read_zip(&bytes, &limits()).unwrap();
        assert_eq!(read[0].name, "sub/a.txt");
    }

    #[test]
    fn cross_validates_with_zip_crate() {
        // Our writer's output must be readable by the mature zip crate,
        // and its output readable by our bounded reader.
        let entries = vec![
            ZipEntrySpec::stored("a.txt", b"alpha".to_vec()),
            ZipEntrySpec::deflate("dir/b.txt", b"beta beta beta".to_vec()),
        ];
        let ours = write_zip(&entries);

        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(&ours)).unwrap();
        assert_eq!(archive.len(), 2);
        let mut s = String::new();
        use std::io::Read as _;
        archive
            .by_name("dir/b.txt")
            .unwrap()
            .read_to_string(&mut s)
            .unwrap();
        assert_eq!(s, "beta beta beta");

        // zip crate writer -> our reader.
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut w = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            w.start_file("c.txt", opts).unwrap();
            use std::io::Write as _;
            w.write_all(b"gamma").unwrap();
            w.finish().unwrap();
        }
        let read = read_zip(&buf.into_inner(), &limits()).unwrap();
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].name, "c.txt");
        assert_eq!(read[0].data, b"gamma");
    }
}
