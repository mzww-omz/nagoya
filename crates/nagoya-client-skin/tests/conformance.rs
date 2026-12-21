//! Integration conformance suite: assembles the F00–F11 fixture
//! families through the public API and asserts the exact expected
//! traces from `docs/research/client/skin-compatibility.md` §5.
//!
//! Every expected value below is derived from the fixture recipes
//! (skinning.md §13.2) and the public/reference resolution rules —
//! never captured from the resolver under test. The profile exercised
//! here is the crate's documented default (strict parsing +
//! legacy-public resolution + reference-profile fallback order); no
//! stable-compatibility claim is made (ADR-0006 evidence levels).

use nagoya_client_resources::archive::ArchiveError;
use nagoya_client_skin::config::{
    self, DeclaredVersion, Rgba, Severity, SkinVersion, DEFAULT_COMBO_COLORS,
};
use nagoya_client_skin::default_skin::DefaultSkin;
use nagoya_client_skin::fixtures;
use nagoya_client_skin::manager::SkinManager;
use nagoya_client_skin::package::{ImportError, ImportLimits, SkinPackage};
use nagoya_client_skin::registry::{
    self, AssetId, Category, SampleBank, SampleKind, SampleRequest,
};
use nagoya_client_skin::resolver::{LookupStatus, ResolutionPolicy, Resolver, SkinProvider};
use nagoya_domain::Ruleset;

fn marker_id() -> AssetId {
    AssetId::new(Ruleset::Osu, Category::Gameplay, "marker")
}

fn followpoint_id() -> AssetId {
    AssetId::new(Ruleset::Osu, Category::Gameplay, "followpoint")
}

fn sample_request(bank: SampleBank, kind: SampleKind) -> SampleRequest {
    SampleRequest {
        bank,
        kind,
        custom_bank: None,
        suffix: String::new(),
    }
}

fn resolver_for<'a>(providers: Vec<&'a dyn SkinProvider>) -> Resolver<'a> {
    Resolver::new(providers, ResolutionPolicy::HighResolution)
}

// ---------------------------------------------------------------------------
// F00–F02: configuration/version fixtures (skin-compatibility.md §5.1)
// ---------------------------------------------------------------------------

#[test]
fn f00_empty_ini_version_1_0_defaults_and_fallback() {
    let pkg = fixtures::f00_empty_ini();
    assert_eq!(pkg.config.declared_version, DeclaredVersion::Unspecified);
    assert_eq!(pkg.config.resolved_version, SkinVersion::V1_0);
    assert!(!pkg.config.compat_mode);
    assert!(pkg.config.general.layered_hit_sounds);
    assert!(pkg.config.general.cursor_centre);
    assert_eq!(pkg.config.fonts.hit_circle_prefix, "default");
    assert!(!pkg
        .diagnostics
        .iter()
        .any(|d| d.severity == Severity::Error));

    // The one SD image resolves; a missing asset falls back to the
    // original default skin.
    let default = DefaultSkin::generate();
    let resolver = resolver_for(vec![&pkg, &default]);
    let out = resolver.resolve_texture(&marker_id());
    assert_eq!(out.status, LookupStatus::Found);
    assert_eq!(out.provider.as_deref(), Some(pkg.name.as_str()));
    assert_eq!(out.candidate.as_deref(), Some("marker.png"));
    assert_eq!(out.scale_denominator, 1);

    let hitcircle = AssetId::new(Ruleset::Osu, Category::Gameplay, "hitcircle");
    let out = resolver.resolve_texture(&hitcircle);
    assert_eq!(out.status, LookupStatus::Found);
    assert_eq!(out.provider.as_deref(), Some("nagoya-default"));
}

#[test]
fn f01_no_ini_resolves_latest_with_info() {
    let pkg = fixtures::f01_no_ini();
    assert_eq!(pkg.config.declared_version, DeclaredVersion::AbsentIni);
    assert_eq!(pkg.config.resolved_version, SkinVersion::V2_7);
    assert!(pkg
        .diagnostics
        .iter()
        .any(|d| d.severity == Severity::Info && d.message.contains("absent")));
}

#[test]
fn f02_version_semantics() {
    // F02a: explicit versions resolve to themselves.
    for (declared, expected) in [
        ("1.0", SkinVersion::V1_0),
        ("2.0", SkinVersion::V2_0),
        ("2.5", SkinVersion::V2_5),
        ("2.6", SkinVersion::V2_6),
        ("2.7", SkinVersion::V2_7),
    ] {
        let pkg = fixtures::f02_version(declared);
        assert_eq!(pkg.config.resolved_version, expected, "version {declared}");
        assert_eq!(
            pkg.config.declared_version,
            DeclaredVersion::Known(expected)
        );
        assert!(!pkg.config.compat_mode);
    }

    // F02b: 'latest' resolves to the newest supported (2.7) + Info.
    let pkg = fixtures::f02_version("latest");
    assert_eq!(pkg.config.resolved_version, SkinVersion::V2_7);
    assert_eq!(pkg.config.declared_version, DeclaredVersion::Latest);
    assert!(pkg
        .diagnostics
        .iter()
        .any(|d| d.severity == Severity::Info && d.message.contains("latest")));

    // Unknown future version: Warning + newest known in reported compat
    // mode (OPEN-01 profile behavior).
    let pkg = fixtures::f02_version("99.0");
    assert_eq!(pkg.config.resolved_version, SkinVersion::V2_7);
    assert!(pkg.config.compat_mode);
    assert!(pkg
        .diagnostics
        .iter()
        .any(|d| d.severity == Severity::Warning && d.message.contains("99.0")));
}

// ---------------------------------------------------------------------------
// F03: SD/HD fixtures (§5.2)
// ---------------------------------------------------------------------------

#[test]
fn f03a_hd_preferred_scale_2() {
    let user = fixtures::f03_user_sd_and_hd();
    let resolver = resolver_for(vec![&user]);
    let out = resolver.resolve_texture(&marker_id());
    assert_eq!(out.status, LookupStatus::Found);
    assert_eq!(out.provider.as_deref(), Some(user.name.as_str()));
    assert_eq!(out.candidate.as_deref(), Some("marker@2x.png"));
    assert_eq!(out.scale_denominator, 2);
    // SD not consulted after HD resolved.
    assert!(!out.trace.iter().any(|t| t.candidate == "marker.png"));
    // The winning bytes are the HD recipe bytes.
    assert_eq!(
        user.get("marker@2x.png"),
        Some(fixtures::marker_hd_png().as_slice())
    );
}

#[test]
fn f03b_sd_fallback_scale_1() {
    let user = fixtures::f03_user_sd_only();
    let resolver = resolver_for(vec![&user]);
    let out = resolver.resolve_texture(&marker_id());
    assert_eq!(out.candidate.as_deref(), Some("marker.png"));
    assert_eq!(out.scale_denominator, 1);
    assert_eq!(out.trace[0].candidate, "marker@2x.png");
    assert_eq!(out.trace[0].status, LookupStatus::Missing);
}

#[test]
fn f03c_hd_only_resolves_at_scale_2() {
    let user = fixtures::f03_user_hd_only();
    let resolver = resolver_for(vec![&user]);
    let out = resolver.resolve_texture(&marker_id());
    assert_eq!(out.status, LookupStatus::Found);
    assert_eq!(out.candidate.as_deref(), Some("marker@2x.png"));
    assert_eq!(out.scale_denominator, 2);
}

#[test]
fn f03d_low_resolution_uses_sd_only() {
    let user = fixtures::f03_user_sd_and_hd();
    let resolver = Resolver::new(vec![&user], ResolutionPolicy::LowResolution);
    let out = resolver.resolve_texture(&marker_id());
    assert_eq!(out.candidate.as_deref(), Some("marker.png"));
    assert_eq!(out.scale_denominator, 1);
    assert!(!out.trace.iter().any(|t| t.candidate.contains("@2x")));
}

#[test]
fn f03e_provider_order_beats_hd_first() {
    // Beatmap has SD; user has HD. Chain order wins (not global HD-first).
    let beatmap = fixtures::f03_beatmap_sd_only();
    let user = fixtures::f03_user_hd_only();
    let resolver = resolver_for(vec![&beatmap, &user]);
    let out = resolver.resolve_texture(&marker_id());
    assert_eq!(out.provider.as_deref(), Some(beatmap.name.as_str()));
    assert_eq!(out.candidate.as_deref(), Some("marker.png"));
    assert_eq!(out.scale_denominator, 1);
    assert!(!out.trace.iter().any(|t| t.provider == user.name));
}

#[test]
fn resolution_is_deterministic_across_repeated_runs() {
    let user = fixtures::f03_user_sd_and_hd();
    let default = DefaultSkin::generate();
    let resolver = resolver_for(vec![&user, &default]);
    let first = resolver.resolve_texture(&marker_id());
    for _ in 0..100 {
        assert_eq!(first, resolver.resolve_texture(&marker_id()));
    }
}

// ---------------------------------------------------------------------------
// F04: animation fixtures (§5.2)
// ---------------------------------------------------------------------------

#[test]
fn f04a_three_contiguous_frames_from_one_provider() {
    let user = fixtures::f04_frames("f04a", &[0, 1, 2]);
    let resolver = resolver_for(vec![&user]);
    let out = resolver.resolve_animation(&followpoint_id());
    assert_eq!(out.status, LookupStatus::Found);
    assert_eq!(out.provider.as_deref(), Some(user.name.as_str()));
    assert_eq!(
        out.frames,
        vec![
            "followpoint-0.png".to_string(),
            "followpoint-1.png".to_string(),
            "followpoint-2.png".to_string()
        ]
    );
    assert!(out.warnings.is_empty());
    // Config-rate element with non-positive AnimationFramerate: all 3
    // frames in one second (GAP-P07/P12 fixture semantics).
    assert_eq!(out.frame_duration_ns, 1_000_000_000 / 3);
    // Frame index derived from time (rule: index = t / frame_duration).
    let frame_at = |t_ns: u64| (t_ns / out.frame_duration_ns) as usize;
    assert_eq!(frame_at(0), 0);
    assert_eq!(frame_at(out.frame_duration_ns), 1);
    assert_eq!(frame_at(2 * out.frame_duration_ns), 2);
    // Each frame's bytes are the solid-gray recipe value = frame index.
    for (i, frame) in out.frames.iter().enumerate() {
        assert_eq!(
            user.get(frame),
            Some(fixtures::solid_png(i as u8).as_slice()),
            "frame {i} bytes must match the recipe"
        );
    }
}

#[test]
fn f04b_gap_stops_sequence_and_reports_unused_frame() {
    let user = fixtures::f04_frames("f04b", &[0, 1, 3]);
    let resolver = resolver_for(vec![&user]);
    let out = resolver.resolve_animation(&followpoint_id());
    assert_eq!(
        out.frames,
        vec![
            "followpoint-0.png".to_string(),
            "followpoint-1.png".to_string()
        ]
    );
    assert_eq!(out.warnings.len(), 1);
    assert!(out.warnings[0].contains("gap"));
    assert!(out.warnings[0].contains('3'));
}

#[test]
fn f04c_no_cross_provider_frame_mixing() {
    let user = fixtures::f04_frames("f04c-user", &[0]);
    let fallback = fixtures::f04_frames("f04c-fallback", &[0, 1]);
    let resolver = resolver_for(vec![&user, &fallback]);
    let out = resolver.resolve_animation(&followpoint_id());
    assert_eq!(out.provider.as_deref(), Some(user.name.as_str()));
    assert_eq!(out.frames, vec!["followpoint-0.png".to_string()]);
    // The fallback provider was never consulted for frame 1.
    assert!(!out.trace.iter().any(|t| t.provider == fallback.name));
}

#[test]
fn f04d_static_fallback() {
    let user = fixtures::f04_static_only();
    let resolver = resolver_for(vec![&user]);
    let out = resolver.resolve_animation(&followpoint_id());
    assert_eq!(out.status, LookupStatus::Found);
    assert_eq!(out.provider.as_deref(), Some(user.name.as_str()));
    assert_eq!(out.frames, vec!["followpoint.png".to_string()]);
}

#[test]
fn f04e_animation_framerate_config() {
    let pkg = fixtures::f04_framerate(20);
    let mut resolver = resolver_for(vec![&pkg]);
    resolver.apply_config(&pkg.config);
    let out = resolver.resolve_animation(&followpoint_id());
    // 1e9 / 20 = 50 ms per frame (reference profile).
    assert_eq!(out.frame_duration_ns, 50_000_000);
    assert_eq!(out.frames.len(), 2);

    // Default (no config applied): 2 frames in one second (500 ms/frame).
    let resolver = resolver_for(vec![&pkg]);
    let out = resolver.resolve_animation(&followpoint_id());
    assert_eq!(out.frame_duration_ns, 1_000_000_000 / 2);
}

// ---------------------------------------------------------------------------
// F05: audio fixtures (§5.3)
// ---------------------------------------------------------------------------

#[test]
fn f05a_wav_preferred_with_ordered_trace() {
    let pkg = fixtures::f05a_all_extensions();
    let resolver = resolver_for(vec![&pkg]);
    let out = resolver.resolve_sample(&sample_request(SampleBank::Normal, SampleKind::HitNormal));
    assert_eq!(out.status, LookupStatus::Found);
    assert_eq!(out.candidate.as_deref(), Some("normal-hitnormal.wav"));
    // The winning bytes are the bank-0/kind-0 recipe waveform.
    assert_eq!(
        pkg.get("normal-hitnormal.wav"),
        Some(fixtures::wav_pcm(0, 0, fixtures::LOOP_FIXTURE_SAMPLES).as_slice())
    );
    assert!(!out.looped);
}

#[test]
fn f05b_ogg_after_wav_mp3_misses() {
    let pkg = fixtures::f05b_ogg_only();
    let resolver = resolver_for(vec![&pkg]);
    let out = resolver.resolve_sample(&sample_request(SampleBank::Normal, SampleKind::HitNormal));
    assert_eq!(out.status, LookupStatus::Found);
    assert_eq!(out.candidate.as_deref(), Some("normal-hitnormal.ogg"));
    let tried: Vec<&str> = out.trace.iter().map(|t| t.candidate.as_str()).collect();
    assert_eq!(
        tried,
        vec![
            "normal-hitnormal.wav",
            "normal-hitnormal.mp3",
            "normal-hitnormal.ogg"
        ]
    );
}

#[test]
fn f05c_bank_selection_without_cross_bank_fallback() {
    let pkg = fixtures::f05c_banks();
    let resolver = resolver_for(vec![&pkg]);

    let out = resolver.resolve_sample(&sample_request(SampleBank::Soft, SampleKind::HitNormal));
    assert_eq!(out.candidate.as_deref(), Some("soft-hitnormal.wav"));
    // Distinct PCM identity per bank (recipe: bank_id 1).
    assert_eq!(
        pkg.get("soft-hitnormal.wav"),
        Some(fixtures::wav_pcm(1, 0, fixtures::LOOP_FIXTURE_SAMPLES).as_slice())
    );
    assert_ne!(
        pkg.get("soft-hitnormal.wav"),
        pkg.get("normal-hitnormal.wav")
    );

    // A drum clap request finds nothing: no cross-bank pickup.
    let out = resolver.resolve_sample(&sample_request(SampleBank::Drum, SampleKind::HitClap));
    assert_eq!(out.status, LookupStatus::Missing);
}

#[test]
fn f05d_custom_bank_universal_last_resort_and_suffix_filtering() {
    let pkg = fixtures::f05d_universal_custom_suffix();
    let resolver = resolver_for(vec![&pkg]);
    let mut req = sample_request(SampleBank::Normal, SampleKind::HitNormal);
    req.custom_bank = Some(5);
    let out = resolver.resolve_sample(&req);
    assert_eq!(out.status, LookupStatus::Found);
    assert_eq!(out.candidate.as_deref(), Some("hitnormal5.wav"));
    let tried: Vec<&str> = out.trace.iter().map(|t| t.candidate.as_str()).collect();
    assert_eq!(
        tried,
        vec![
            "normal-hitnormal5.wav",
            "normal-hitnormal5.mp3",
            "normal-hitnormal5.ogg",
            "hitnormal5.wav"
        ]
    );

    // Suffix filtering: the plain universal sample must NOT satisfy a
    // custom-bank request.
    let pkg = fixtures::f05d_plain_universal();
    let resolver = resolver_for(vec![&pkg]);
    let out = resolver.resolve_sample(&req);
    assert_eq!(out.status, LookupStatus::Missing);
}

#[test]
fn f05e_beatmap_samples_disabled_by_chain_construction() {
    let beatmap = fixtures::build_package(
        "f05e-beatmap",
        vec![(
            "normal-hitnormal.wav".to_string(),
            fixtures::wav_pcm(9, 9, fixtures::LOOP_FIXTURE_SAMPLES),
        )],
    );
    let user = fixtures::f05e_user_sample();

    // Hitsounds enabled: beatmap provider first in the chain wins.
    let resolver = resolver_for(vec![&beatmap, &user]);
    let out = resolver.resolve_sample(&sample_request(SampleBank::Normal, SampleKind::HitNormal));
    assert_eq!(out.provider.as_deref(), Some(beatmap.name.as_str()));

    // Hitsounds disabled for beatmap: provider simply not in the chain.
    let resolver = resolver_for(vec![&user]);
    let out = resolver.resolve_sample(&sample_request(SampleBank::Normal, SampleKind::HitNormal));
    assert_eq!(out.provider.as_deref(), Some(user.name.as_str()));
    assert!(!out.trace.iter().any(|t| t.provider == beatmap.name));
}

#[test]
fn f05f_loop_metadata_and_recipe_length() {
    let pkg = fixtures::f05f_loop_sample();
    let resolver = resolver_for(vec![&pkg]);
    let out = resolver.resolve_sample(&sample_request(SampleBank::Normal, SampleKind::SliderSlide));
    assert_eq!(out.status, LookupStatus::Found);
    assert!(out.looped);
    assert_eq!(out.candidate.as_deref(), Some("normal-sliderslide.wav"));
    // Recipe: 80 samples * 2 bytes + 44-byte header = 204 bytes (10 ms).
    let bytes = pkg.get("normal-sliderslide.wav").unwrap();
    assert_eq!(bytes.len(), 44 + 80 * 2);

    let out = resolver.resolve_sample(&sample_request(SampleBank::Normal, SampleKind::HitNormal));
    assert_eq!(out.status, LookupStatus::Missing);
}

// ---------------------------------------------------------------------------
// F06/F07: color and mania configuration fixtures (§5.1)
// ---------------------------------------------------------------------------

#[test]
fn f06a_combo_color_rgb_only_alpha_ignored() {
    let pkg = fixtures::package_with_ini("f06a", "[Colours]\nCombo1: 1,2,3,4\n");
    assert_eq!(
        pkg.config.combo_colors[0],
        Some(Rgba {
            r: 1,
            g: 2,
            b: 3,
            a: 255
        })
    );
    assert!(pkg
        .diagnostics
        .iter()
        .any(|d| d.severity == Severity::Info && d.message.contains("alpha")));
}

#[test]
fn f06b_cursor_centre_origin_policy() {
    let pkg = fixtures::package_with_ini("f06b", "[General]\nCursorCentre: 0\n");
    assert!(!pkg.config.general.cursor_centre);
    let pkg = fixtures::package_with_ini("f06b", "[General]\nCursorCentre: 1\n");
    assert!(pkg.config.general.cursor_centre);
}

#[test]
fn f06c_font_prefix_and_overlap() {
    let pkg = fixtures::package_with_ini(
        "f06c",
        "[Fonts]\nHitCirclePrefix: custom\nHitCircleOverlap: -2\n",
    );
    assert_eq!(pkg.config.fonts.hit_circle_prefix, "custom");
    assert_eq!(pkg.config.fonts.hit_circle_overlap, -2);
}

#[test]
fn f06_combo_color_modulo_selection() {
    let pkg = fixtures::package_with_ini("f06", "[Colours]\nCombo1: 10,0,0\nCombo2: 20,0,0\n");
    let default = DefaultSkin::generate();
    let resolver = resolver_for(vec![&pkg, &default]);
    // Available colors: [Combo1, Combo2]; index modulo 2.
    assert_eq!(resolver.combo_color(&pkg.config, 0).r, 10);
    assert_eq!(resolver.combo_color(&pkg.config, 1).r, 20);
    assert_eq!(resolver.combo_color(&pkg.config, 2).r, 10);
    assert_eq!(resolver.combo_color(&pkg.config, 7).r, 20);

    // No configured colors -> original default list modulo its length.
    let empty = fixtures::f00_empty_ini();
    assert_eq!(
        resolver.combo_color(&empty.config, 0),
        DEFAULT_COMBO_COLORS[0]
    );
    assert_eq!(
        resolver.combo_color(&empty.config, 4),
        DEFAULT_COMBO_COLORS[0]
    );
    assert_eq!(
        resolver.combo_color(&empty.config, 5),
        DEFAULT_COMBO_COLORS[1]
    );
}

#[test]
fn f06_rgba_setting_honors_alpha() {
    let pkg = fixtures::package_with_ini("f06", "[CatchTheBeat]\nHyperDash: 1,2,3,4\n");
    assert_eq!(
        pkg.config.catch.hyper_dash,
        Some(Rgba {
            r: 1,
            g: 2,
            b: 3,
            a: 4
        })
    );
}

#[test]
fn f07a_exact_keycount_selection_with_defaults() {
    let pkg = fixtures::package_with_ini(
        "f07a",
        "[Mania]\nKeys: 4\nColumnWidth: 65,66\nNoteImage0: note0.png\n",
    );
    let m = pkg.config.mania_config(4).expect("4K config");
    assert_eq!(m.column_widths, vec![65, 66, 30, 30]);
    assert_eq!(m.note_images[0].as_deref(), Some("note0.png"));
    assert!(pkg.config.mania_config(5).is_none());
    assert!(!pkg
        .diagnostics
        .iter()
        .any(|d| d.severity == Severity::Warning));
}

#[test]
fn f07b_excess_array_entries_ignored_with_warning() {
    let pkg = fixtures::package_with_ini("f07b", "[Mania]\nKeys: 2\nColumnWidth: 10,20,30,40\n");
    let m = pkg.config.mania_config(2).unwrap();
    assert_eq!(m.column_widths, vec![10, 20]);
    assert!(pkg
        .diagnostics
        .iter()
        .any(|d| d.severity == Severity::Warning && d.message.contains("column bound")));
}

#[test]
fn f07c_duplicate_keycount_first_wins() {
    let pkg = fixtures::package_with_ini(
        "f07c",
        "[Mania]\nKeys: 4\nColumnWidth: 11,11,11,11\n[Mania]\nKeys: 4\nColumnWidth: 22,22,22,22\n",
    );
    assert_eq!(pkg.config.mania.len(), 1);
    assert_eq!(
        pkg.config.mania_config(4).unwrap().column_widths,
        vec![11, 11, 11, 11]
    );
    assert!(pkg.diagnostics.iter().any(
        |d| d.severity == Severity::Warning && d.message.contains("duplicate mania keycount 4")
    ));
}

// ---------------------------------------------------------------------------
// F08: provider fixtures (§5.2)
// ---------------------------------------------------------------------------

#[test]
fn f08a_transparent_beatmap_stops_chain() {
    let beatmap = fixtures::f08_transparent_beatmap();
    let user = fixtures::f08_opaque_user();
    let default = DefaultSkin::generate();
    let resolver = resolver_for(vec![&beatmap, &user, &default]);
    let out = resolver.resolve_texture(&marker_id());
    assert_eq!(out.status, LookupStatus::PresentTransparent);
    assert_eq!(out.provider.as_deref(), Some(beatmap.name.as_str()));
    assert_eq!(out.candidate.as_deref(), Some("marker.png"));
    // User and default were never consulted.
    assert!(!out.trace.iter().any(|t| t.provider == user.name));
    assert!(!out.trace.iter().any(|t| t.provider == "nagoya-default"));
}

#[test]
fn f08b_missing_beatmap_falls_through_to_user() {
    let beatmap = fixtures::f08_empty_beatmap();
    let user = fixtures::f08_opaque_user();
    let resolver = resolver_for(vec![&beatmap, &user]);
    let out = resolver.resolve_texture(&marker_id());
    assert_eq!(out.status, LookupStatus::Found);
    assert_eq!(out.provider.as_deref(), Some(user.name.as_str()));
    assert!(out
        .trace
        .iter()
        .any(|t| t.provider == beatmap.name && t.status == LookupStatus::Missing));
}

// ---------------------------------------------------------------------------
// F09: malformed configuration fixtures (§5.1, §5.4)
// ---------------------------------------------------------------------------

#[test]
fn f09a_unknown_section_isolated_valid_settings_survive() {
    let pkg = fixtures::package_with_ini(
        "f09a",
        "[Bogus]\nCursorCentre: 0\n[General]\nCursorCentre: 0\n",
    );
    assert!(!pkg.config.general.cursor_centre);
    let warnings: Vec<_> = pkg
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Warning)
        .collect();
    assert_eq!(warnings.len(), 1, "diagnostics: {:?}", pkg.diagnostics);
    assert!(warnings[0].message.contains("[Bogus]"));
}

#[test]
fn f09b_invalid_color_line_isolated() {
    let pkg = fixtures::package_with_ini("f09b", "[Colours]\nCombo1: 1,2\nCombo2: 4,5,6\n");
    assert!(pkg.config.combo_colors[0].is_none());
    assert_eq!(
        pkg.config.combo_colors[1],
        Some(Rgba {
            r: 4,
            g: 5,
            b: 6,
            a: 255
        })
    );
    let warnings: Vec<_> = pkg
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Warning)
        .collect();
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].line, Some(2));
}

#[test]
fn f09_invalid_utf8_and_unknown_keys_and_long_lines() {
    // Invalid UTF-8: deterministic lossy parse + warning, package loads.
    let pkg = fixtures::package_with_ini_bytes("f09", &[0xFF, 0xFE, b'\n', b'X']);
    assert!(pkg
        .diagnostics
        .iter()
        .any(|d| d.severity == Severity::Warning && d.message.contains("UTF-8")));

    // Unknown key diagnosed; independent valid settings preserved.
    let pkg = fixtures::package_with_ini("f09", "[General]\nNotAKey: 5\nCursorCentre: 0\n");
    assert!(!pkg.config.general.cursor_centre);
    assert!(pkg
        .diagnostics
        .iter()
        .any(|d| d.key.as_deref() == Some("NotAKey")));

    // Over-long line: Error severity -> import rejected (limit policy).
    let tight = ImportLimits {
        ini: config::ParseLimits {
            max_line_bytes: 8,
            ..config::ParseLimits::default()
        },
        ..ImportLimits::default()
    };
    let entries = vec![(
        "skin.ini".to_string(),
        b"[General]\nCursorCentre: 0\n".to_vec(),
    )];
    let err = SkinPackage::from_entries(entries, &tight, "f09").unwrap_err();
    assert!(matches!(err, ImportError::ConfigErrors(_)));
}

#[test]
fn f09_parser_never_panics_on_malformed_input() {
    // A battery of malformed inputs must parse without panic and with
    // bounded diagnostics.
    let cases = [
        "[][",
        ":::",
        "[General",
        "Key",
        "[Mania]\nKeys",
        "[Mania]\nKeys: \nColumnWidth: ,,,",
        "[Colours]\nCombo1: 1,2,3,4,5",
        "[Colours]\nCombo1: a,b,c",
        "[General]\nAnimationFramerate: 99999999999999999999",
        "\u{FEFF}\u{FEFF}[General]\nVersion: \n",
        "[CatchTheBeat]\nHyperDash: 256,0,0",
    ];
    for (i, case) in cases.iter().enumerate() {
        let limits = config::ParseLimits::default();
        let (_config, diagnostics) = config::parse_skin_ini(case, &limits);
        assert!(
            diagnostics.len() <= 64,
            "case {i} produced unbounded diagnostics: {diagnostics:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// F10: archive security fixtures (§5.4)
// ---------------------------------------------------------------------------

#[test]
fn f10a_traversal_and_absolute_paths_rejected() {
    let err = SkinPackage::import_osk(&fixtures::f10a_traversal_zip(), &ImportLimits::default())
        .unwrap_err();
    assert!(matches!(
        err,
        ImportError::Archive(ArchiveError::UnsafePath)
    ));
    let err = SkinPackage::import_osk(&fixtures::f10a_absolute_zip(), &ImportLimits::default())
        .unwrap_err();
    assert!(matches!(
        err,
        ImportError::Archive(ArchiveError::AbsolutePath)
    ));
}

#[test]
fn f10b_symlink_rejected() {
    let err = SkinPackage::import_osk(&fixtures::f10b_symlink_zip(), &ImportLimits::default())
        .unwrap_err();
    assert!(matches!(err, ImportError::Archive(ArchiveError::Symlink)));
}

#[test]
fn f10c_case_collision_rejected() {
    let err = SkinPackage::import_osk(
        &fixtures::f10c_case_collision_zip(),
        &ImportLimits::default(),
    )
    .unwrap_err();
    assert!(matches!(
        err,
        ImportError::Archive(ArchiveError::CaseCollision)
    ));
}

#[test]
fn f10d_duplicate_entries_rejected() {
    let err = SkinPackage::import_osk(&fixtures::f10d_duplicate_zip(), &ImportLimits::default())
        .unwrap_err();
    assert!(matches!(
        err,
        ImportError::Archive(ArchiveError::DuplicateEntry)
    ));
}

#[test]
fn f10e_compression_bomb_rejected_at_ratio_limit() {
    let tight = ImportLimits {
        archive: nagoya_client_resources::archive::ArchiveLimits {
            max_compression_ratio: 10,
            ..nagoya_client_resources::archive::ArchiveLimits::default_package()
        },
        ..ImportLimits::default()
    };
    let err = SkinPackage::import_osk(&fixtures::f10e_bomb_zip(), &tight).unwrap_err();
    assert!(matches!(
        err,
        ImportError::Archive(ArchiveError::CompressionRatioExceeded)
    ));
}

#[test]
fn f10f_oversized_image_header_rejected_before_decode() {
    let err = SkinPackage::import_osk(&fixtures::f10f_huge_header_zip(), &ImportLimits::default())
        .unwrap_err();
    match err {
        ImportError::ImagePixelLimitExceeded(w, h) => assert_eq!((w, h), (100_000, 100_000)),
        other => panic!("unexpected error: {other}"),
    }
}

#[test]
fn f10g_truncated_resources_warn_and_never_publish_partial_data() {
    let pkg = fixtures::f10g_truncated_package();
    let warnings: Vec<_> = pkg
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Warning)
        .collect();
    assert_eq!(warnings.len(), 2, "diagnostics: {:?}", pkg.diagnostics);

    // A truncated image of a *registry* asset falls through to the
    // default skin with a warning; no partial decode is published.
    let mut png = fixtures::marker_sd_png();
    png.truncate(png.len() / 2);
    let pkg = fixtures::build_package("f10g", vec![("hitcircle.png".to_string(), png)]);
    let default = DefaultSkin::generate();
    let resolver = resolver_for(vec![&pkg, &default]);
    let id = AssetId::new(Ruleset::Osu, Category::Gameplay, "hitcircle");
    let out = resolver.resolve_texture(&id);
    assert_eq!(out.status, LookupStatus::Found);
    assert_eq!(out.provider.as_deref(), Some("nagoya-default"));
    assert_eq!(out.warnings.len(), 1);
    assert!(out
        .trace
        .iter()
        .any(|t| t.status == LookupStatus::Invalid && t.provider == pkg.name));
}

// ---------------------------------------------------------------------------
// F11: switching / generation fixtures (§5.4)
// ---------------------------------------------------------------------------

#[test]
fn f11a_generation_isolation_with_identical_filenames() {
    let a = fixtures::f11_package_a();
    let b = fixtures::f11_package_b();
    assert_ne!(a.hash, b.hash, "different content must hash differently");

    let mut manager = SkinManager::new(a);
    let (old_handle, old_gen) = manager.current();
    assert_eq!(old_gen, 0);

    let new_gen = manager.select(b);
    assert_eq!(new_gen, 1);
    let (current, gen) = manager.current();
    assert_eq!(gen, 1);

    // New lookups use B's content...
    let resolver = resolver_for(vec![&*current]);
    let out = resolver.resolve_texture(&marker_id());
    assert_eq!(out.status, LookupStatus::Found);
    assert_eq!(
        current.get("marker.png"),
        Some(fixtures::marker_alt_png().as_slice())
    );

    // ...while the old session's handle still resolves A's content.
    let resolver = resolver_for(vec![&*old_handle]);
    let out = resolver.resolve_texture(&marker_id());
    assert_eq!(out.status, LookupStatus::Found);
    assert_eq!(
        old_handle.get("marker.png"),
        Some(fixtures::marker_sd_png().as_slice())
    );
    assert_ne!(old_handle.hash, current.hash);
}

#[test]
fn f11b_reload_is_generation_atomic_no_mixed_frame() {
    // Reload during gameplay is deferred to a caller-defined pause
    // boundary; the manager only ever publishes whole packages, so a
    // frame can never mix generations.
    let mut manager = SkinManager::new(fixtures::f11_package_a());
    let (session_handle, session_gen) = manager.current();

    // "Gameplay" continues on the old handle while a reload is requested.
    let new_gen = manager.select(fixtures::f11_package_b());
    assert_ne!(session_gen, new_gen);

    let resolver = resolver_for(vec![&*session_handle]);
    let out = resolver.resolve_texture(&marker_id());
    assert_eq!(
        session_handle.get("marker.png"),
        Some(fixtures::marker_sd_png().as_slice()),
        "the running session keeps generation {} content",
        session_gen
    );
    assert_eq!(out.provider.as_deref(), Some(session_handle.name.as_str()));

    // After the pause boundary the caller re-reads current().
    let (current, gen) = manager.current();
    assert_eq!(gen, new_gen);
    assert_eq!(
        current.get("marker.png"),
        Some(fixtures::marker_alt_png().as_slice())
    );
}

#[test]
fn f11c_content_hash_prevents_stale_hits() {
    // Identical filenames with different content produce different
    // hashes, so a cache keyed by (namespace, hash) can never return
    // stale data after a switch.
    let a = fixtures::f11_package_a();
    let b = fixtures::f11_package_b();
    let names_a: Vec<&str> = a.entries().map(|(n, _)| n).collect();
    let names_b: Vec<&str> = b.entries().map(|(n, _)| n).collect();
    assert_eq!(names_a, names_b);
    assert_ne!(a.hash, b.hash);

    // Re-importing identical bytes reproduces the identical hash
    // (deterministic content addressing).
    let a2 = fixtures::f11_package_a();
    assert_eq!(a.hash, a2.hash);
}

// ---------------------------------------------------------------------------
// Default skin completeness (milestone exit criterion)
// ---------------------------------------------------------------------------

#[test]
fn default_skin_resolves_every_required_registry_element() {
    let default = DefaultSkin::generate();
    let resolver = resolver_for(vec![&default]);
    let mut checked = 0usize;
    for info in registry::iter_assets() {
        if info.optional || info.id.category == Category::Sound {
            continue;
        }
        let id = AssetId::new(info.id.ruleset, info.id.category, &info.id.name);
        let out = resolver.resolve_texture(&id);
        assert_eq!(
            out.status,
            LookupStatus::Found,
            "required asset {} unresolved: {:?}",
            info.id.name,
            out.trace
        );
        checked += 1;
    }
    assert!(
        checked >= 250,
        "expected full catalog coverage, checked {checked}"
    );
    // Every concrete sound file resolves through the synthesized default.
    for info in registry::sound_catalog() {
        let out = resolver.resolve_sample_file(&info.id.name);
        assert_eq!(
            out.status,
            LookupStatus::Found,
            "sound {} unresolved: {:?}",
            info.id.name,
            out.trace
        );
    }
    // And every sample kind resolves through the universal fallback.
    for kind in SampleKind::ALL {
        let out = resolver.resolve_sample(&sample_request(SampleBank::Normal, kind));
        assert_eq!(out.status, LookupStatus::Found, "sample {kind:?}");
    }
}
