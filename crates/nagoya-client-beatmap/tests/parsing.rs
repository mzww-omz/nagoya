//! Integration tests for the bounded `.osu` parser.
//!
//! All fixtures are generated in code and all expected values are
//! derived by hand from the public osu! file format documentation
//! ([OBSERVED-PUB] osu! wiki, `docs/research/client/rulesets.md` §4)
//! and the binding client contracts — never captured from the
//! implementation under test.

use nagoya_client_beatmap::{
    parse_decimal_ms_to_ns, Beatmap, BeatmapError, HitObject, ParseLimits, TimingPoint,
};

/// A full mode-0 fixture exercising every parsed section, all four hit
/// object kinds, combo flags, edge sounds/sets, comments, an ignored
/// section and CRLF-free (LF) line endings.
const FULL: &str = "osu file format v14

[General]
AudioFilename: audio.mp3
AudioLeadIn: 0
PreviewTime: 12345
Countdown: 1
SampleSet: Soft
StackLeniency: 0.7
Mode: 0
LetterboxInBreaks: 0
WidescreenStoryboard: 1

[Editor]
Bookmarks: 1000,2000

[Metadata]
Title: Song Title
TitleUnicode: Song Title
Artist: Artist Name
ArtistUnicode: Artist Name
Creator: Mapper Name
Version: Insane
Source: Game/Source
Tags: tag1 tag2
BeatmapID: 12345
BeatmapSetID: 6789

[Difficulty]
HPDrainRate: 5
CircleSize: 4
OverallDifficulty: 8
ApproachRate: 9
SliderMultiplier: 1.4
SliderTickRate: 1

[Events]
// Background and storyboard events
0,0,\"background.jpg\",0,0

[TimingPoints]
1000,500,4,2,0,50,1,0
2000,-100,4,2,0,50,0,0

[HitObjects]
256,192,1000,1,0,0:0:0:0:
256,192,1500,5,0,0:0:0:0:
128,96,2000,2,0,B|300:200|350:250,2,140,2|4,0:0|2:0,0:0:0:0:
256,192,2500,21,0,0:0:0:0:
256,192,3000,12,0,4000,0:0:0:0:
64,192,5000,132,0,6000:0:0:0:0:
";

fn parse_ok(text: &str) -> Beatmap {
    Beatmap::parse(text, &ParseLimits::default()).expect("fixture must parse")
}

fn parse_err(text: &str) -> BeatmapError {
    Beatmap::parse(text, &ParseLimits::default()).expect_err("fixture must not parse")
}

fn malformed_message(text: &str) -> String {
    match parse_err(text) {
        BeatmapError::Malformed(msg) => msg,
        other => panic!("expected Malformed, got {other:?}"),
    }
}

#[test]
fn full_fixture_parses_with_hand_derived_values() {
    let bm = parse_ok(FULL);
    assert_eq!(bm.format_version, 14);

    assert_eq!(bm.general.audio_filename, "audio.mp3");
    assert_eq!(bm.general.lead_in_ms, 0);
    assert_eq!(bm.general.countdown, 1);
    assert_eq!(bm.general.sample_set, "Soft");
    assert_eq!(bm.general.stack_leniency, 0.7);
    assert_eq!(bm.general.mode, 0);
    assert!(!bm.general.letterbox);
    assert!(bm.general.widescreen);

    assert_eq!(bm.metadata.title, "Song Title");
    assert_eq!(bm.metadata.artist, "Artist Name");
    assert_eq!(bm.metadata.creator, "Mapper Name");
    assert_eq!(bm.metadata.version, "Insane");
    assert_eq!(bm.metadata.source, "Game/Source");
    assert_eq!(bm.metadata.tags, "tag1 tag2");
    assert_eq!(bm.metadata.beatmap_id, 12345);
    assert_eq!(bm.metadata.beatmapset_id, 6789);

    assert_eq!(bm.difficulty.hp, 5.0);
    assert_eq!(bm.difficulty.cs, 4.0);
    assert_eq!(bm.difficulty.od, 8.0);
    assert_eq!(bm.difficulty.ar, 9.0);
    assert_eq!(bm.difficulty.slider_multiplier, 1.4);
    assert_eq!(bm.difficulty.slider_tick_rate, 1.0);

    // 1000 ms = 1_000_000_000 ns exactly; flag field present.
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
        ]
    );

    assert_eq!(
        bm.hit_objects,
        vec![
            HitObject::Circle {
                x: 256,
                y: 192,
                time_ns: 1_000_000_000,
                new_combo: false,
                combo_skip: 0
            },
            // type 5 = circle | new combo
            HitObject::Circle {
                x: 256,
                y: 192,
                time_ns: 1_500_000_000,
                new_combo: true,
                combo_skip: 0
            },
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
                // edgeSets tokens "0:0" and "2:0" keep the normal set.
                edge_sets: vec![0, 2],
            },
            // type 21 = circle | new combo | combo skip 1
            HitObject::Circle {
                x: 256,
                y: 192,
                time_ns: 2_500_000_000,
                new_combo: true,
                combo_skip: 1
            },
            // type 12 = spinner | new combo
            HitObject::Spinner {
                x: 256,
                y: 192,
                time_ns: 3_000_000_000,
                end_time_ns: 4_000_000_000,
                new_combo: true,
                combo_skip: 0
            },
            // type 132 = hold | new combo; end time before the first ':'
            HitObject::Hold {
                x: 64,
                y: 192,
                time_ns: 5_000_000_000,
                end_time_ns: 6_000_000_000,
                new_combo: true,
                combo_skip: 0
            },
        ]
    );
}

#[test]
fn parsing_is_deterministic() {
    assert_eq!(parse_ok(FULL), parse_ok(FULL));
}

#[test]
fn bom_is_tolerated() {
    let with_bom = format!("\u{FEFF}{FULL}");
    assert_eq!(parse_ok(&with_bom), parse_ok(FULL));
}

#[test]
fn crlf_line_endings_parse_identically() {
    let crlf = FULL.replace('\n', "\r\n");
    assert_eq!(parse_ok(&crlf), parse_ok(FULL));
}

#[test]
fn header_only_file_yields_documented_defaults() {
    let bm = parse_ok("osu file format v14\n");
    assert_eq!(bm.format_version, 14);
    assert_eq!(bm.general.audio_filename, "");
    assert_eq!(bm.general.lead_in_ms, 0);
    assert_eq!(bm.general.countdown, 0);
    assert_eq!(bm.general.sample_set, "Normal");
    assert_eq!(bm.general.stack_leniency, 0.7);
    assert_eq!(bm.general.mode, 0);
    assert!(!bm.general.letterbox);
    assert!(!bm.general.widescreen);
    assert_eq!(bm.metadata.title, "");
    assert_eq!(bm.metadata.beatmap_id, -1);
    assert_eq!(bm.metadata.beatmapset_id, -1);
    assert_eq!(bm.difficulty.hp, 5.0);
    assert_eq!(bm.difficulty.cs, 5.0);
    assert_eq!(bm.difficulty.od, 5.0);
    // AR falls back to OD when ApproachRate is absent.
    assert_eq!(bm.difficulty.ar, 5.0);
    assert_eq!(bm.difficulty.slider_multiplier, 1.4);
    assert_eq!(bm.difficulty.slider_tick_rate, 1.0);
    assert!(bm.timing_points.is_empty());
    assert!(bm.hit_objects.is_empty());
}

#[test]
fn approach_rate_falls_back_to_overall_difficulty() {
    let bm = parse_ok("osu file format v14\n[Difficulty]\nOverallDifficulty: 8\n");
    assert_eq!(bm.difficulty.od, 8.0);
    assert_eq!(bm.difficulty.ar, 8.0);
    let bm =
        parse_ok("osu file format v14\n[Difficulty]\nOverallDifficulty: 8\nApproachRate: 9.5\n");
    assert_eq!(bm.difficulty.ar, 9.5);
}

#[test]
fn duplicate_keys_resolve_last_wins() {
    let bm = parse_ok("osu file format v14\n[Metadata]\nTitle: First\nTitle: Second\n");
    assert_eq!(bm.metadata.title, "Second");
}

#[test]
fn unknown_sections_and_keys_are_ignored() {
    let text = "osu file format v14\n[General]\nFutureKey: 1\nMode: 0\n[Colours]\nCombo1: 255,255,255\n[FutureSection]\nWhatever: x\n[Metadata]\nTitle: T\n";
    let bm = parse_ok(text);
    assert_eq!(bm.metadata.title, "T");
    assert_eq!(bm.general.mode, 0);
}

#[test]
fn comments_and_blank_lines_are_skipped() {
    let text = "osu file format v14\n// comment\n\n[HitObjects]\n// another comment\n256,192,1000,1,0\n   \n";
    let bm = parse_ok(text);
    assert_eq!(bm.hit_objects.len(), 1);
}

#[test]
fn section_and_key_matching_is_case_insensitive() {
    let text = "osu file format v14\n[general]\nmode: 2\n[metadata]\ntitle: Lower\n";
    let bm = parse_ok(text);
    assert_eq!(bm.general.mode, 2);
    assert_eq!(bm.metadata.title, "Lower");
}

#[test]
fn modes_zero_to_three_parse_fully() {
    for mode in 0u8..=3 {
        let text = format!("osu file format v14\n[General]\nMode: {mode}\n[HitObjects]\n64,192,1000,128,0,2000:0:0:0:0:\n");
        let bm = parse_ok(&text);
        assert_eq!(bm.general.mode, mode);
        // Hold notes parse syntactically for every mode.
        assert_eq!(
            bm.hit_objects[0],
            HitObject::Hold {
                x: 64,
                y: 192,
                time_ns: 1_000_000_000,
                end_time_ns: 2_000_000_000,
                new_combo: false,
                combo_skip: 0
            }
        );
    }
}

#[test]
fn mode_out_of_range_is_unsupported() {
    for mode in [4u8, 9, 255] {
        let text = format!("osu file format v14\n[General]\nMode: {mode}\n");
        match parse_err(&text) {
            BeatmapError::UnsupportedMode(m) => assert_eq!(m, mode),
            other => panic!("expected UnsupportedMode({mode}), got {other:?}"),
        }
    }
}

#[test]
fn exact_decimal_times_through_the_parser() {
    assert_eq!(parse_decimal_ms_to_ns("1234.567"), Some(1_234_567_000));
    let bm = parse_ok("osu file format v14\n[TimingPoints]\n1234.567,500\n[HitObjects]\n256,192,1234.567,1,0\n256,192,-500,1,0\n");
    assert_eq!(bm.timing_points[0].time_ns, 1_234_567_000);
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
fn slider_without_optional_edge_fields() {
    let bm = parse_ok("osu file format v14\n[HitObjects]\n128,96,2000,2,0,B|300:200,1,140\n");
    match &bm.hit_objects[0] {
        HitObject::Slider {
            edge_sounds,
            edge_sets,
            repeats,
            pixel_length,
            ..
        } => {
            assert!(edge_sounds.is_empty());
            assert!(edge_sets.is_empty());
            assert_eq!(*repeats, 1);
            assert_eq!(*pixel_length, 140.0);
        }
        other => panic!("expected slider, got {other:?}"),
    }
}

#[test]
fn spinner_and_hold_end_equal_to_start_is_accepted_boundary() {
    let bm = parse_ok(
        "osu file format v14\n[HitObjects]\n256,192,1000,8,0,1000\n256,192,1000,128,0,1000:0:0\n",
    );
    assert_eq!(bm.hit_objects.len(), 2);
}

// ---- malformed input: error paths, no panic, bounded diagnostics ----

#[test]
fn missing_or_invalid_header() {
    assert!(malformed_message("").contains("header"));
    assert!(malformed_message("hello\n").contains("header"));
    assert!(malformed_message("osu file format vX\n").contains("version"));
    assert!(malformed_message("osu file format v14 extra\n").contains("version"));
    // Section before the header.
    assert!(malformed_message("[General]\nMode: 0\n").contains("header"));
}

#[test]
fn malformed_general_lines() {
    let header = "osu file format v14\n[General]\n";
    assert!(malformed_message(&format!("{header}AudioLeadIn 0\n")).contains("Key:Value"));
    assert!(malformed_message(&format!("{header}AudioLeadIn: abc\n")).contains("AudioLeadIn"));
    assert!(malformed_message(&format!("{header}Countdown: 1.5\n")).contains("Countdown"));
    assert!(malformed_message(&format!("{header}StackLeniency: NaN\n")).contains("StackLeniency"));
    assert!(malformed_message(&format!("{header}StackLeniency: inf\n")).contains("StackLeniency"));
    assert!(malformed_message(&format!("{header}Mode: abc\n")).contains("Mode"));
    assert!(malformed_message(&format!("{header}Mode: 300\n")).contains("Mode"));
    assert!(malformed_message(&format!("{header}LetterboxInBreaks: x\n")).contains("Letterbox"));
}

#[test]
fn malformed_metadata_and_difficulty_lines() {
    let header = "osu file format v14\n";
    assert!(
        malformed_message(&format!("{header}[Metadata]\nBeatmapID: abc\n")).contains("BeatmapID")
    );
    assert!(
        malformed_message(&format!("{header}[Metadata]\nBeatmapSetID: 1.5\n"))
            .contains("BeatmapSetID")
    );
    assert!(
        malformed_message(&format!("{header}[Difficulty]\nCircleSize: NaN\n"))
            .contains("CircleSize")
    );
    assert!(
        malformed_message(&format!("{header}[Difficulty]\nApproachRate: -inf\n"))
            .contains("ApproachRate")
    );
    assert!(
        malformed_message(&format!("{header}[Difficulty]\nSliderMultiplier: abc\n"))
            .contains("SliderMultiplier")
    );
    assert!(
        malformed_message(&format!("{header}[Difficulty]\nno colon here\n")).contains("Key:Value")
    );
}

#[test]
fn malformed_timing_points() {
    let header = "osu file format v14\n[TimingPoints]\n";
    assert!(malformed_message(&format!("{header}1000\n")).contains("beat length"));
    assert!(malformed_message(&format!("{header}abc,500\n")).contains("time"));
    assert!(malformed_message(&format!("{header}1000,abc\n")).contains("beat length"));
    assert!(malformed_message(&format!("{header}1000,NaN\n")).contains("beat length"));
    assert!(malformed_message(&format!("{header}1000,500,4,2,0,50,x,0\n")).contains("uninherited"));
}

#[test]
fn malformed_hit_objects() {
    let header = "osu file format v14\n[HitObjects]\n";
    let cases = [
        ("256,192,1000\n", "at least"),
        ("abc,192,1000,1,0\n", "x"),
        ("256,abc,1000,1,0\n", "y"),
        ("256,192,abc,1,0\n", "time"),
        ("256,192,1000,abc,0\n", "type"),
        ("256,192,1000,1,abc\n", "hitSound"),
        ("256,192,1000,0,0\n", "exactly one"),
        ("256,192,1000,3,0\n", "exactly one"),
        ("256,192,1000,10,0\n", "exactly one"),
        ("256,192,1000,129,0\n", "exactly one"),
        ("256,192,1000,2,0,B|1:1\n", "slider needs"),
        ("256,192,1000,2,0,,2,140\n", "curve is empty"),
        ("256,192,1000,2,0,B|1:1,x,140\n", "repeats"),
        ("256,192,1000,2,0,B|1:1,2,abc\n", "pixel length"),
        ("256,192,1000,2,0,B|1:1,2,NaN\n", "pixel length"),
        ("256,192,1000,2,0,B|1:1,2,140,2|x\n", "edge sounds"),
        ("256,192,1000,2,0,B|1:1,2,140,2|4,0:0|x:0\n", "edge set"),
        ("256,192,1000,8,0\n", "spinner needs"),
        ("256,192,1000,8,0,abc\n", "spinner end time"),
        ("256,192,1000,8,0,500\n", "precedes"),
        ("256,192,1000,128,0\n", "hold note needs"),
        ("256,192,1000,128,0,abc:0:0\n", "hold note end time"),
        ("256,192,1000,128,0,500:0:0\n", "precedes"),
    ];
    for (line, expected) in cases {
        let msg = malformed_message(&format!("{header}{line}"));
        assert!(
            msg.contains(expected),
            "line {line:?}: expected {expected:?} in {msg:?}"
        );
    }
}

#[test]
fn invalid_section_header_is_rejected() {
    let msg = malformed_message("osu file format v14\n[General\nMode: 0\n");
    assert!(msg.contains("section header"));
}

#[test]
fn diagnostics_are_bounded() {
    // A 200-character garbage x coordinate must not produce an
    // unbounded error message.
    let line = format!("{},192,1000,1,0", "1".repeat(200));
    let msg = malformed_message(&format!("osu file format v14\n[HitObjects]\n{line}\n"));
    assert!(msg.contains("line 3"), "message was {msg:?}");
    assert!(
        msg.len() <= 160,
        "diagnostic too long ({} bytes): {msg:?}",
        msg.len()
    );
}

// ---- limits enforcement ----

#[test]
fn max_bytes_limit_with_boundary() {
    let at_boundary = ParseLimits {
        max_bytes: FULL.len(),
        ..ParseLimits::default()
    };
    assert!(Beatmap::parse(FULL, &at_boundary).is_ok());
    let below_boundary = ParseLimits {
        max_bytes: FULL.len() - 1,
        ..ParseLimits::default()
    };
    assert!(matches!(
        Beatmap::parse(FULL, &below_boundary),
        Err(BeatmapError::TooLarge)
    ));
}

#[test]
fn max_line_bytes_limit_with_boundary() {
    let text = "osu file format v14\n[HitObjects]\n1,2,3,1,0\n";
    // Longest line is the 19-byte header.
    let at_boundary = ParseLimits {
        max_line_bytes: 19,
        ..ParseLimits::default()
    };
    assert!(Beatmap::parse(text, &at_boundary).is_ok());
    let below_boundary = ParseLimits {
        max_line_bytes: 18,
        ..ParseLimits::default()
    };
    assert!(matches!(
        Beatmap::parse(text, &below_boundary),
        Err(BeatmapError::LineTooLong)
    ));
}

#[test]
fn max_hit_objects_limit_with_boundary() {
    let text = "osu file format v14\n[HitObjects]\n1,2,3,1,0\n1,2,4,1,0\n1,2,5,1,0\n";
    let at_boundary = ParseLimits {
        max_hit_objects: 3,
        ..ParseLimits::default()
    };
    assert!(Beatmap::parse(text, &at_boundary).is_ok());
    let below_boundary = ParseLimits {
        max_hit_objects: 2,
        ..ParseLimits::default()
    };
    assert!(matches!(
        Beatmap::parse(text, &below_boundary),
        Err(BeatmapError::TooManyObjects)
    ));
}

#[test]
fn max_timing_points_limit_with_boundary() {
    let text = "osu file format v14\n[TimingPoints]\n1000,500\n2000,500\n3000,500\n";
    let at_boundary = ParseLimits {
        max_timing_points: 3,
        ..ParseLimits::default()
    };
    assert!(Beatmap::parse(text, &at_boundary).is_ok());
    let below_boundary = ParseLimits {
        max_timing_points: 2,
        ..ParseLimits::default()
    };
    assert!(matches!(
        Beatmap::parse(text, &below_boundary),
        Err(BeatmapError::TooManyTimingPoints)
    ));
}

#[test]
fn default_limits_are_sensible_and_bounded() {
    let d = ParseLimits::default();
    assert!(d.max_bytes > 0 && d.max_bytes <= 64 * 1024 * 1024);
    assert!(d.max_line_bytes > 0 && d.max_line_bytes <= 1024 * 1024);
    assert!(d.max_hit_objects > 0 && d.max_hit_objects <= 1_000_000);
    assert!(d.max_timing_points > 0 && d.max_timing_points <= 1_000_000);
}
