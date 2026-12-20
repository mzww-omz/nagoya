//! Integration tests for bounded `.osz` extraction.
//!
//! Fixtures are ZIP archives generated in code via
//! `nagoya_client_resources::archive::write_zip_stored` (deterministic
//! stored entries); expected values are derived from the fixture
//! recipes, never captured from the implementation under test.

use nagoya_client_beatmap::{extract_osz, Beatmap, BeatmapError, ParseLimits};
use nagoya_client_resources::archive::{write_zip_stored, ArchiveLimits};

const ALPHA: &str = "osu file format v14
[Metadata]
Title: Alpha
[HitObjects]
256,192,1000,1,0
";

const BETA: &str = "osu file format v14
[Metadata]
Title: Beta
[Difficulty]
OverallDifficulty: 7
[HitObjects]
256,192,1000,1,0
256,192,2000,1,0
";

fn extract(bytes: &[u8]) -> Result<Vec<Beatmap>, BeatmapError> {
    extract_osz(
        bytes,
        &ArchiveLimits::default_package(),
        &ParseLimits::default(),
    )
}

#[test]
fn osz_roundtrip_with_multiple_difficulties() {
    let zip = write_zip_stored(&[
        (String::from("beta.osu"), BETA.as_bytes().to_vec()),
        (String::from("audio.mp3"), vec![0u8, 1, 2, 3]),
        (String::from("alpha.osu"), ALPHA.as_bytes().to_vec()),
        (String::from("background.jpg"), vec![0xffu8, 0xd8]),
    ]);
    let beatmaps = extract(&zip).expect("roundtrip must succeed");
    // The archive reader returns entries sorted by name, so alpha.osu
    // comes first; non-.osu entries are ignored.
    assert_eq!(beatmaps.len(), 2);
    assert_eq!(beatmaps[0].metadata.title, "Alpha");
    assert_eq!(beatmaps[0].hit_objects.len(), 1);
    assert_eq!(beatmaps[1].metadata.title, "Beta");
    assert_eq!(beatmaps[1].hit_objects.len(), 2);
    // AR falls back to OD inside the extracted beatmap.
    assert_eq!(beatmaps[1].difficulty.od, 7.0);
    assert_eq!(beatmaps[1].difficulty.ar, 7.0);
    // Extracted beatmaps equal directly parsed ones.
    assert_eq!(
        beatmaps[0],
        Beatmap::parse(ALPHA, &ParseLimits::default()).unwrap()
    );
    assert_eq!(
        beatmaps[1],
        Beatmap::parse(BETA, &ParseLimits::default()).unwrap()
    );
}

#[test]
fn osu_suffix_matching_is_case_insensitive() {
    let zip = write_zip_stored(&[(String::from("DIFF.OSU"), ALPHA.as_bytes().to_vec())]);
    let beatmaps = extract(&zip).expect("uppercase .OSU must be extracted");
    assert_eq!(beatmaps.len(), 1);
    assert_eq!(beatmaps[0].metadata.title, "Alpha");
}

#[test]
fn archive_without_osu_entries_yields_empty_vec() {
    let zip = write_zip_stored(&[
        (String::from("audio.mp3"), vec![1u8]),
        (String::from("readme.txt"), b"hello".to_vec()),
    ]);
    let beatmaps = extract(&zip).expect("no .osu entries is not an error");
    assert!(beatmaps.is_empty());
}

#[test]
fn invalid_zip_is_rejected_with_archive_context() {
    match extract(b"this is not a zip archive") {
        Err(BeatmapError::Malformed(msg)) => {
            assert!(msg.contains("archive"), "message was {msg:?}");
        }
        other => panic!("expected Malformed, got {other:?}"),
    }
}

#[test]
fn non_utf8_osu_entry_is_rejected() {
    let zip = write_zip_stored(&[(String::from("bad.osu"), vec![0xffu8, 0xfe, 0x00])]);
    match extract(&zip) {
        Err(BeatmapError::Malformed(msg)) => {
            assert!(msg.contains("bad.osu"), "message was {msg:?}");
            assert!(msg.contains("UTF-8"), "message was {msg:?}");
        }
        other => panic!("expected Malformed, got {other:?}"),
    }
}

#[test]
fn malformed_osu_entry_is_rejected_with_entry_name() {
    let zip = write_zip_stored(&[(String::from("broken.osu"), b"not a beatmap".to_vec())]);
    match extract(&zip) {
        Err(BeatmapError::Malformed(msg)) => {
            assert!(msg.contains("broken.osu"), "message was {msg:?}");
        }
        other => panic!("expected Malformed, got {other:?}"),
    }
}

#[test]
fn parse_error_kinds_are_propagated_from_entries() {
    // TooLarge must survive extraction unchanged (not be wrapped into
    // Malformed).
    let zip = write_zip_stored(&[(String::from("big.osu"), ALPHA.as_bytes().to_vec())]);
    let parse_limits = ParseLimits {
        max_bytes: 4,
        ..ParseLimits::default()
    };
    match extract_osz(&zip, &ArchiveLimits::default_package(), &parse_limits) {
        Err(BeatmapError::TooLarge) => {}
        other => panic!("expected TooLarge, got {other:?}"),
    }

    // UnsupportedMode must survive extraction unchanged.
    let mode9 = "osu file format v14\n[General]\nMode: 9\n";
    let zip = write_zip_stored(&[(String::from("mania.osu"), mode9.as_bytes().to_vec())]);
    match extract(&zip) {
        Err(BeatmapError::UnsupportedMode(9)) => {}
        other => panic!("expected UnsupportedMode(9), got {other:?}"),
    }
}

#[test]
fn archive_limits_are_enforced() {
    let zip = write_zip_stored(&[
        (String::from("a.osu"), ALPHA.as_bytes().to_vec()),
        (String::from("b.osu"), BETA.as_bytes().to_vec()),
    ]);
    let limits = ArchiveLimits {
        max_entries: 1,
        ..ArchiveLimits::default_package()
    };
    match extract_osz(&zip, &limits, &ParseLimits::default()) {
        Err(BeatmapError::Malformed(msg)) => {
            assert!(msg.contains("archive"), "message was {msg:?}");
        }
        other => panic!("expected Malformed (archive), got {other:?}"),
    }
}

#[test]
fn parse_limits_are_enforced_through_osz() {
    let mut objects = String::from("osu file format v14\n[HitObjects]\n");
    for i in 0..5 {
        objects.push_str(&format!("256,192,{},1,0\n", 1000 + i * 1000));
    }
    let zip = write_zip_stored(&[(String::from("many.osu"), objects.into_bytes())]);
    let parse_limits = ParseLimits {
        max_hit_objects: 3,
        ..ParseLimits::default()
    };
    match extract_osz(&zip, &ArchiveLimits::default_package(), &parse_limits) {
        Err(BeatmapError::TooManyObjects) => {}
        other => panic!("expected TooManyObjects, got {other:?}"),
    }
}

#[test]
fn extraction_is_deterministic() {
    let zip = write_zip_stored(&[
        (String::from("beta.osu"), BETA.as_bytes().to_vec()),
        (String::from("alpha.osu"), ALPHA.as_bytes().to_vec()),
    ]);
    assert_eq!(extract(&zip).unwrap(), extract(&zip).unwrap());
}
