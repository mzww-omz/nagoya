//! Deterministic in-code fixture generator for the F00–F11 conformance
//! families.
//!
//! Specification: `docs/research/client/skinning.md` §13.2 (deterministic
//! asset recipes) and §13.3 (fixture families), with expected traces in
//! `docs/research/client/skin-compatibility.md` §5.
//!
//! Every asset is synthesized by formula at test time; **no binary
//! assets are committed** and no recorded sound or third-party pixels
//! are used (AGENTS.md §12, skinning.md §13.1). Every generated package
//! includes a `PROVENANCE` entry stating this.
//!
//! Recipes ([PROPOSED] skinning.md §13.2):
//!
//! - Images: tiny RGBA PNGs with explicit dimensions and per-pixel
//!   values. The SD `marker.png` is 2×2 red/green/blue/transparent at
//!   known coordinates; its `@2x` counterpart is 4×4 with a distinct
//!   alpha pattern so SD/HD selection is observable without visual
//!   comparison. Animation frames are solid 1×1 grayscale values equal
//!   to the frame index.
//! - Audio: mono signed 16-bit PCM at 8000 Hz; sample `n` is
//!   `(((n * 37 + bank_id * 101 + kind_id * 17) % 255) - 128) * 256`
//!   (the "scaled to i16" step of the recipe made explicit). Loop
//!   fixtures use exactly 80 samples (10 ms); a 400-sample fixture
//!   tests duration limits.
//! - Archives: ZIP entries via `nagoya-client-resources`' deterministic
//!   writer (sorted entries, fixed timestamps); malicious fixtures are
//!   generated in memory.
//!
//! Expected values in tests are derived from these recipes and the
//! public rules — never captured from the resolver under test.

use nagoya_client_resources::archive::{self, ZipEntrySpec};

use crate::image;
use crate::package::{ImportLimits, SkinPackage};

/// The provenance statement embedded in every generated package.
pub const PROVENANCE_TEXT: &str = "PROVENANCE: this package was generated in code by \
nagoya-client-skin's deterministic fixture generator (docs/research/client/skinning.md \
§13.2). All pixels and samples are synthesized from mathematical formulas; no \
third-party, recorded, or proprietary assets are included.";

/// The provenance entry bytes.
pub fn provenance_bytes() -> Vec<u8> {
    PROVENANCE_TEXT.as_bytes().to_vec()
}

/// The deterministic sample rate of all synthesized audio (Hz).
pub const SYNTH_SAMPLE_RATE: u32 = 8000;
/// The loop-fixture length in samples (10 ms at 8000 Hz).
pub const LOOP_FIXTURE_SAMPLES: usize = 80;
/// A longer fixture used to test duration limits (50 ms).
pub const LONG_FIXTURE_SAMPLES: usize = 400;

// ---------------------------------------------------------------------------
// Image recipes
// ---------------------------------------------------------------------------

/// Encodes an RGBA PNG from explicit per-pixel values (row-major).
pub fn png_rgba(width: u32, height: u32, pixels: &[[u8; 4]]) -> Vec<u8> {
    assert_eq!(pixels.len(), (width * height) as usize);
    let flat: Vec<u8> = pixels.iter().flatten().copied().collect();
    image::encode_png_rgba(width, height, &flat)
}

/// A solid 1×1 grayscale animation frame whose value equals the frame
/// index (skinning.md §13.2), making the selected frame directly
/// assertable.
pub fn solid_png(value: u8) -> Vec<u8> {
    png_rgba(1, 1, &[[value, value, value, 255]])
}

/// A fully transparent 2×2 PNG (deliberate suppression fixture,
/// skinning.md §7.2 / F08a).
pub fn transparent_png() -> Vec<u8> {
    png_rgba(2, 2, &[[0, 0, 0, 0]; 4])
}

/// The SD marker image: 2×2 red/green/blue/transparent at known
/// coordinates (skinning.md §13.2 example).
pub fn marker_sd_png() -> Vec<u8> {
    png_rgba(
        2,
        2,
        &[
            [255, 0, 0, 255],
            [0, 255, 0, 255],
            [0, 0, 255, 255],
            [0, 0, 0, 0],
        ],
    )
}

/// The HD (`@2x`) marker image: 4×4 with a distinct per-pixel pattern
/// and a checkerboard alpha pattern (never fully transparent), so SD
/// and HD selection are distinguishable by bytes alone.
pub fn marker_hd_png() -> Vec<u8> {
    let mut pixels = [[0u8; 4]; 16];
    for y in 0..4usize {
        for x in 0..4usize {
            pixels[y * 4 + x] = [
                (10 + x * 30) as u8,
                (20 + y * 30) as u8,
                90,
                if (x + y) % 2 == 0 { 255 } else { 128 },
            ];
        }
    }
    png_rgba(4, 4, &pixels)
}

/// An alternative 2×2 opaque marker with different pixels (F11:
/// identical filenames, different content).
pub fn marker_alt_png() -> Vec<u8> {
    png_rgba(2, 2, &[[9, 9, 9, 255]; 4])
}

/// Builds a PNG byte stream consisting of the signature and a single
/// well-formed IHDR chunk claiming `width`×`height` (correct CRC), with
/// no IDAT. Used by F10f: the import must reject the claimed dimensions
/// before any full allocation/decode.
pub fn png_with_ihdr_dimensions(width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    let mut ihdr_data = Vec::with_capacity(13);
    ihdr_data.extend_from_slice(&width.to_be_bytes());
    ihdr_data.extend_from_slice(&height.to_be_bytes());
    ihdr_data.push(8); // bit depth
    ihdr_data.push(6); // color type RGBA
    ihdr_data.push(0); // compression
    ihdr_data.push(0); // filter
    ihdr_data.push(0); // interlace
    out.extend_from_slice(&13u32.to_be_bytes());
    out.extend_from_slice(b"IHDR");
    out.extend_from_slice(&ihdr_data);
    let mut crc_input = b"IHDR".to_vec();
    crc_input.extend_from_slice(&ihdr_data);
    out.extend_from_slice(&crc32_ieee(&crc_input).to_be_bytes());
    out
}

/// CRC-32 (IEEE) used only to craft well-formed fixture chunks.
///
/// This is a non-cryptographic checksum for fixture generation, not a
/// production cryptographic primitive (AGENTS.md §5).
fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

// ---------------------------------------------------------------------------
// Audio recipes
// ---------------------------------------------------------------------------

/// The synthesized PCM sample value for index `n` (skinning.md §13.2):
/// `(((n * 37 + bank_id * 101 + kind_id * 17) % 255) - 128) * 256`.
pub fn synth_sample(n: usize, bank_id: u8, kind_id: u8) -> i16 {
    let mixed = (n as u64 * 37 + u64::from(bank_id) * 101 + u64::from(kind_id) * 17) % 255;
    ((mixed as i32 - 128) * 256) as i16
}

/// Wraps mono 16-bit PCM samples in a deterministic 44-byte-canonical
/// RIFF/WAVE header at `rate` Hz.
pub fn wav_bytes(samples: &[i16], rate: u32) -> Vec<u8> {
    let data_size = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_size as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_size).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes()); // byte rate
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_size.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

/// A synthesized WAV of `sample_count` samples for the given numeric
/// bank/kind ids (skinning.md §13.2 formula; 8000 Hz mono 16-bit).
pub fn wav_pcm(bank_id: u8, kind_id: u8, sample_count: usize) -> Vec<u8> {
    let samples: Vec<i16> = (0..sample_count)
        .map(|n| synth_sample(n, bank_id, kind_id))
        .collect();
    wav_bytes(&samples, SYNTH_SAMPLE_RATE)
}

/// Marker bytes for an `.mp3` fixture entry (the resolver applies only
/// the size bound to mp3; the content is a deterministic formula
/// marker with a sentinel bank id so tests can assert identity).
pub fn mp3_marker_bytes(kind_id: u8) -> Vec<u8> {
    wav_pcm(10, kind_id, LOOP_FIXTURE_SAMPLES)
}

/// Marker bytes for an `.ogg` fixture entry: the required `OggS`
/// capture pattern followed by a deterministic formula marker
/// (sentinel bank id 11).
pub fn ogg_marker_bytes(kind_id: u8) -> Vec<u8> {
    let mut out = b"OggS".to_vec();
    out.extend_from_slice(&wav_pcm(11, kind_id, LOOP_FIXTURE_SAMPLES));
    out
}

// ---------------------------------------------------------------------------
// Package builders
// ---------------------------------------------------------------------------

/// Builds a fixture package from entries, appending the PROVENANCE
/// entry, with default import limits.
pub fn build_package(label: &str, mut entries: Vec<(String, Vec<u8>)>) -> SkinPackage {
    entries.push(("PROVENANCE".to_string(), provenance_bytes()));
    SkinPackage::from_entries(entries, &ImportLimits::default(), label)
        .expect("fixture package must import cleanly")
}

/// Builds a fixture package whose `skin.ini` is `ini` (plus a marker
/// image so texture fallback is observable).
pub fn package_with_ini(label: &str, ini: &str) -> SkinPackage {
    build_package(
        label,
        vec![
            ("skin.ini".to_string(), ini.as_bytes().to_vec()),
            ("marker.png".to_string(), marker_sd_png()),
        ],
    )
}

/// Builds a fixture package whose `skin.ini` is raw (possibly invalid
/// UTF-8) bytes.
pub fn package_with_ini_bytes(label: &str, ini: &[u8]) -> SkinPackage {
    build_package(
        label,
        vec![
            ("skin.ini".to_string(), ini.to_vec()),
            ("marker.png".to_string(), marker_sd_png()),
        ],
    )
}

/// F00: empty `skin.ini`, one SD image.
pub fn f00_empty_ini() -> SkinPackage {
    package_with_ini("f00", "")
}

/// F01: no `skin.ini`; image and audio only.
pub fn f01_no_ini() -> SkinPackage {
    build_package(
        "f01",
        vec![
            ("marker.png".to_string(), marker_sd_png()),
            (
                "normal-hitnormal.wav".to_string(),
                wav_pcm(0, 0, LOOP_FIXTURE_SAMPLES),
            ),
        ],
    )
}

/// F02: the same logical assets under a given `Version` line value
/// (e.g. `"2.0"`, `"latest"`, `"2.7"`).
pub fn f02_version(version: &str) -> SkinPackage {
    package_with_ini("f02", &format!("[General]\nVersion: {version}\n"))
}

/// F03a: user package with both SD and HD marker images.
pub fn f03_user_sd_and_hd() -> SkinPackage {
    build_package(
        "f03-user",
        vec![
            ("marker.png".to_string(), marker_sd_png()),
            ("marker@2x.png".to_string(), marker_hd_png()),
        ],
    )
}

/// F03b: user package with only the SD marker.
pub fn f03_user_sd_only() -> SkinPackage {
    build_package(
        "f03-user",
        vec![("marker.png".to_string(), marker_sd_png())],
    )
}

/// F03c: user package with only the HD marker.
pub fn f03_user_hd_only() -> SkinPackage {
    build_package(
        "f03-user",
        vec![("marker@2x.png".to_string(), marker_hd_png())],
    )
}

/// F03e: beatmap-local package with only the SD marker.
pub fn f03_beatmap_sd_only() -> SkinPackage {
    build_package(
        "f03-beatmap",
        vec![("marker.png".to_string(), marker_sd_png())],
    )
}

/// F04: a package with animation frames `followpoint-{i}.png` for each
/// index in `frames`, each a solid 1×1 grayscale value equal to the
/// frame index.
pub fn f04_frames(label: &str, frames: &[u8]) -> SkinPackage {
    let entries = frames
        .iter()
        .map(|i| (format!("followpoint-{i}.png"), solid_png(*i)))
        .collect();
    build_package(label, entries)
}

/// F04d: a package with only the static `followpoint.png`.
pub fn f04_static_only() -> SkinPackage {
    build_package(
        "f04-static",
        vec![("followpoint.png".to_string(), marker_sd_png())],
    )
}

/// F04e: a package with `AnimationFramerate` configured and two frames.
pub fn f04_framerate(rate: i32) -> SkinPackage {
    let mut entries = vec![(
        "skin.ini".to_string(),
        format!("[General]\nAnimationFramerate: {rate}\n").into_bytes(),
    )];
    entries.push(("followpoint-0.png".to_string(), solid_png(0)));
    entries.push(("followpoint-1.png".to_string(), solid_png(1)));
    build_package("f04-rate", entries)
}

/// F05a: the same logical sample as wav, mp3 and ogg with distinct
/// marker contents.
pub fn f05a_all_extensions() -> SkinPackage {
    build_package(
        "f05a",
        vec![
            (
                "normal-hitnormal.wav".to_string(),
                wav_pcm(0, 0, LOOP_FIXTURE_SAMPLES),
            ),
            ("normal-hitnormal.mp3".to_string(), mp3_marker_bytes(0)),
            ("normal-hitnormal.ogg".to_string(), ogg_marker_bytes(0)),
        ],
    )
}

/// F05b: only the ogg variant exists.
pub fn f05b_ogg_only() -> SkinPackage {
    build_package(
        "f05b",
        vec![("normal-hitnormal.ogg".to_string(), ogg_marker_bytes(0))],
    )
}

/// F05c: normal/soft/drum variants with distinct PCM identities.
pub fn f05c_banks() -> SkinPackage {
    build_package(
        "f05c",
        vec![
            (
                "normal-hitnormal.wav".to_string(),
                wav_pcm(0, 0, LOOP_FIXTURE_SAMPLES),
            ),
            (
                "soft-hitnormal.wav".to_string(),
                wav_pcm(1, 0, LOOP_FIXTURE_SAMPLES),
            ),
            (
                "drum-hitnormal.wav".to_string(),
                wav_pcm(2, 0, LOOP_FIXTURE_SAMPLES),
            ),
        ],
    )
}

/// F05d: only the universal sample carrying the custom-bank suffix.
pub fn f05d_universal_custom_suffix() -> SkinPackage {
    build_package(
        "f05d",
        vec![(
            "hitnormal5.wav".to_string(),
            wav_pcm(0, 0, LOOP_FIXTURE_SAMPLES),
        )],
    )
}

/// F05d (suffix filtering): only the plain universal sample exists.
pub fn f05d_plain_universal() -> SkinPackage {
    build_package(
        "f05d",
        vec![(
            "hitnormal.wav".to_string(),
            wav_pcm(0, 0, LOOP_FIXTURE_SAMPLES),
        )],
    )
}

/// F05e: a user package with a normal-bank hitnormal sample.
pub fn f05e_user_sample() -> SkinPackage {
    build_package(
        "f05e-user",
        vec![(
            "normal-hitnormal.wav".to_string(),
            wav_pcm(0, 0, LOOP_FIXTURE_SAMPLES),
        )],
    )
}

/// F05f: a looping slider slide sample (exactly 80 samples = 10 ms).
pub fn f05f_loop_sample() -> SkinPackage {
    build_package(
        "f05f",
        vec![(
            "normal-sliderslide.wav".to_string(),
            wav_pcm(0, 5, LOOP_FIXTURE_SAMPLES),
        )],
    )
}

/// F08a: a beatmap-local package whose marker is fully transparent.
pub fn f08_transparent_beatmap() -> SkinPackage {
    build_package(
        "f08-beatmap",
        vec![("marker.png".to_string(), transparent_png())],
    )
}

/// F08a/F08b: a user package with an opaque marker.
pub fn f08_opaque_user() -> SkinPackage {
    build_package(
        "f08-user",
        vec![("marker.png".to_string(), marker_sd_png())],
    )
}

/// F08b: an empty beatmap-local package (provenance only).
pub fn f08_empty_beatmap() -> SkinPackage {
    build_package("f08-beatmap", Vec::new())
}

/// F10a: a ZIP whose entry escapes the package root.
pub fn f10a_traversal_zip() -> Vec<u8> {
    archive::write_zip(&[ZipEntrySpec::stored("../outside.png", vec![1])])
}

/// F10a: a ZIP with an absolute entry path.
pub fn f10a_absolute_zip() -> Vec<u8> {
    archive::write_zip(&[ZipEntrySpec::stored("/abs.png", vec![1])])
}

/// F10b: a ZIP with a symlink entry.
pub fn f10b_symlink_zip() -> Vec<u8> {
    let mut spec = ZipEntrySpec::stored("link.png", b"target".to_vec());
    spec.unix_mode = Some(0o120777);
    archive::write_zip(&[spec])
}

/// F10c: a ZIP with case-colliding entry names.
pub fn f10c_case_collision_zip() -> Vec<u8> {
    archive::write_zip(&[
        ZipEntrySpec::stored("A.png", vec![1]),
        ZipEntrySpec::stored("a.png", vec![2]),
    ])
}

/// F10d: a ZIP with duplicate entry names.
pub fn f10d_duplicate_zip() -> Vec<u8> {
    archive::write_zip(&[
        ZipEntrySpec::stored("a.png", vec![1]),
        ZipEntrySpec::stored("a.png", vec![2]),
    ])
}

/// F10e: a declared-tiny ZIP with extreme expansion ratio (deflate
/// bomb of 100 000 zero bytes).
pub fn f10e_bomb_zip() -> Vec<u8> {
    archive::write_zip(&[ZipEntrySpec::deflate("bomb.bin", vec![0u8; 100_000])])
}

/// F10f: a ZIP whose PNG header claims 100000×100000 pixels.
pub fn f10f_huge_header_zip() -> Vec<u8> {
    archive::write_zip(&[ZipEntrySpec::stored(
        "huge.png",
        png_with_ihdr_dimensions(100_000, 100_000),
    )])
}

/// F10g: a package with a truncated PNG and a truncated WAV (both
/// keep their extensions); import must warn, not reject, and publish
/// no partial resource.
pub fn f10g_truncated_package() -> SkinPackage {
    let mut png = marker_sd_png();
    png.truncate(png.len() / 2);
    let mut wav = wav_pcm(0, 0, LOOP_FIXTURE_SAMPLES);
    wav.truncate(wav.len() / 2);
    build_package(
        "f10g",
        vec![
            ("broken.png".to_string(), png),
            ("broken.wav".to_string(), wav),
        ],
    )
}

/// F11a: package A — `marker.png` + `normal-hitnormal.wav` with
/// content set A.
pub fn f11_package_a() -> SkinPackage {
    build_package(
        "f11-a",
        vec![
            ("marker.png".to_string(), marker_sd_png()),
            (
                "normal-hitnormal.wav".to_string(),
                wav_pcm(0, 0, LOOP_FIXTURE_SAMPLES),
            ),
        ],
    )
}

/// F11a: package B — identical filenames, different pixels/PCM.
pub fn f11_package_b() -> SkinPackage {
    build_package(
        "f11-b",
        vec![
            ("marker.png".to_string(), marker_alt_png()),
            (
                "normal-hitnormal.wav".to_string(),
                wav_pcm(1, 0, LOOP_FIXTURE_SAMPLES),
            ),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_formula_matches_recipe() {
        // Independent re-derivation of the §13.2 formula for a few
        // points; expected values computed by hand from the recipe.
        // n=0, bank=0, kind=0: (0 % 255) - 128 = -128 -> -32768.
        assert_eq!(synth_sample(0, 0, 0), -32_768);
        // n=1, bank=0, kind=0: 37 - 128 = -91 -> -23296.
        assert_eq!(synth_sample(1, 0, 0), -91 * 256);
        // n=0, bank=1, kind=0: 101 - 128 = -27 -> -6912.
        assert_eq!(synth_sample(0, 1, 0), -27 * 256);
        // n=0, bank=0, kind=1: 17 - 128 = -111 -> -28416.
        assert_eq!(synth_sample(0, 0, 1), -111 * 256);
        // n=7, bank=2, kind=3: (259 + 202 + 51) % 255 = 512 % 255 = 2
        // -> 2 - 128 = -126 -> -32256.
        assert_eq!(synth_sample(7, 2, 3), -126 * 256);

        // The WAV bytes embed those samples little-endian after the
        // 44-byte header.
        let wav = wav_pcm(0, 0, 4);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(
            u32::from_le_bytes([wav[4], wav[5], wav[6], wav[7]]) as usize + 8,
            wav.len()
        );
        assert_eq!(i16::from_le_bytes([wav[44], wav[45]]), -32_768);
        assert_eq!(i16::from_le_bytes([wav[46], wav[47]]), -91 * 256);
    }

    #[test]
    fn marker_recipes_are_distinct_and_deterministic() {
        assert_eq!(marker_sd_png(), marker_sd_png());
        assert_ne!(marker_sd_png(), marker_hd_png());
        assert_ne!(marker_sd_png(), marker_alt_png());
        // SD is 2x2, HD is 4x4 (observable via IHDR).
        assert_eq!(image::png_ihdr_dimensions(&marker_sd_png()), Some((2, 2)));
        assert_eq!(image::png_ihdr_dimensions(&marker_hd_png()), Some((4, 4)));
        // The transparent fixture decodes as fully transparent; the
        // markers do not.
        let t = image::decode_png_bounded(&transparent_png(), 16, 4096).unwrap();
        assert!(t.all_alpha_zero);
        let s = image::decode_png_bounded(&marker_sd_png(), 16, 4096).unwrap();
        assert!(!s.all_alpha_zero);
        let h = image::decode_png_bounded(&marker_hd_png(), 16, 4096).unwrap();
        assert!(!h.all_alpha_zero);
    }

    #[test]
    fn ihdr_fixture_has_valid_crc_and_claimed_dimensions() {
        let bytes = png_with_ihdr_dimensions(100_000, 100_000);
        assert_eq!(image::png_ihdr_dimensions(&bytes), Some((100_000, 100_000)));
        // The png crate accepts the header (CRC valid) but the pixel
        // limit rejects it before decode.
        assert!(image::decode_png_bounded(&bytes, 16, 1 << 20).is_err());
    }

    #[test]
    fn every_fixture_package_carries_provenance() {
        for pkg in [
            f00_empty_ini(),
            f01_no_ini(),
            f02_version("2.0"),
            f03_user_sd_and_hd(),
            f04_frames("f04", &[0, 1, 2]),
            f05a_all_extensions(),
            f08_opaque_user(),
            f10g_truncated_package(),
            f11_package_a(),
            f11_package_b(),
        ] {
            assert_eq!(pkg.get("PROVENANCE"), Some(PROVENANCE_TEXT.as_bytes()));
        }
    }

    #[test]
    fn f11_packages_differ_only_in_content() {
        let a = f11_package_a();
        let b = f11_package_b();
        assert_ne!(a.hash, b.hash);
        let names_a: Vec<&str> = a.entries().map(|(n, _)| n).collect();
        let names_b: Vec<&str> = b.entries().map(|(n, _)| n).collect();
        assert_eq!(names_a, names_b, "identical filenames");
        assert_ne!(a.get("marker.png"), b.get("marker.png"));
        assert_ne!(a.get("normal-hitnormal.wav"), b.get("normal-hitnormal.wav"));
    }
}
