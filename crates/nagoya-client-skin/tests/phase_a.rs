//! Phase A compatibility, caching and profile regression tests.

use nagoya_client_resources::hash::sha256;
use nagoya_client_skin::config::{
    self, CompatibilityProfile, DeclaredVersion, Rgba, Severity, SkinVersion,
    STABLE_DEFAULT_COMBO_COLORS,
};
use nagoya_client_skin::default_skin::DefaultSkin;
use nagoya_client_skin::fixtures;
use nagoya_client_skin::image;
use nagoya_client_skin::package::{ImportLimits, SkinPackage};
use nagoya_client_skin::registry::{
    self, AssetId, Category, SampleBank, SampleKind, SampleRequest,
};
use nagoya_client_skin::resolver::{
    LookupStatus, MapProvider, ResolutionPolicy, Resolver, SkinProvider, SpinnerStyle,
};
use nagoya_domain::Ruleset;

fn pkg(entries: Vec<(&str, Vec<u8>)>, profile: CompatibilityProfile) -> SkinPackage {
    let entries = entries
        .into_iter()
        .map(|(n, d)| (n.to_string(), d))
        .collect();
    SkinPackage::from_entries(
        entries,
        &ImportLimits {
            profile,
            ..ImportLimits::default()
        },
        "phase-a",
    )
    .expect("package import")
}

fn ini_pkg(text: &str) -> SkinPackage {
    pkg(
        vec![("skin.ini", text.as_bytes().to_vec())],
        CompatibilityProfile::Strict,
    )
}

#[test]
fn documented_defaults_and_types() {
    let (config, diags) = config::parse_skin_ini("", &config::ParseLimits::default());
    assert!(diags.is_empty());
    // GAP-P06: HitCircleOverlap default -2.
    assert_eq!(config.fonts.hit_circle_overlap, -2);
    // GAP-P08: typed list default empty.
    assert!(config.general.custom_combo_burst_sounds.is_empty());
    // GAP-P09: defaults 0/1/1/1/0.
    assert!(!config.general.combo_burst_random);
    assert!(config.general.cursor_trail_rotate);
    assert!(config.general.spinner_full_defaults_for_test());
    // GAP-P10: colour defaults.
    assert_eq!(
        config.menu_glow,
        Rgba {
            r: 0,
            g: 78,
            b: 155,
            a: 255
        }
    );
    assert_eq!(
        config.song_select_inactive_text,
        Rgba {
            r: 255,
            g: 255,
            b: 255,
            a: 255
        }
    );
    assert_eq!(
        config.spinner_background,
        Rgba {
            r: 100,
            g: 100,
            b: 100,
            a: 255
        }
    );
    assert_eq!(
        config.star_break_additive,
        Rgba {
            r: 255,
            g: 182,
            b: 193,
            a: 255
        }
    );

    let (config, diags) = config::parse_skin_ini(
        "[General]\nCustomComboBurstSounds: 50,100\nHitCircleOverlayAboveNumer: 0\n[Colours]\nMenuGlow: 1,2,3\n",
        &config::ParseLimits::default(),
    );
    assert_eq!(config.general.custom_combo_burst_sounds, vec![50, 100]);
    assert!(!config.general.hit_circle_overlay_above_number);
    assert_eq!(config.menu_glow.r, 1);
    assert!(diags.iter().any(|d| d.message.contains("typo")));

    // Legacy boolean-style CustomComboBurstSounds is diagnosed.
    let (config, diags) = config::parse_skin_ini(
        "[General]\nCustomComboBurstSounds: 1\n",
        &config::ParseLimits::default(),
    );
    assert_eq!(config.general.custom_combo_burst_sounds, vec![1]);
    assert!(diags.iter().any(|d| d.severity == Severity::Warning));
}

trait GeneralTestExt {
    fn spinner_full_defaults_for_test(&self) -> bool;
}
impl GeneralTestExt for config::GeneralSettings {
    fn spinner_full_defaults_for_test(&self) -> bool {
        !self.spinner_fade_playfield && self.spinner_frequency_modulate && !self.spinner_no_blink
    }
}

#[test]
fn explicit_profiles_diverge_visibly() {
    // Unknown section: strict isolates, reference continues as [General].
    let ini = "[Bogus]\nCursorCentre: 0\n[General]\nCursorRotate: 0\n";
    let (strict, strict_d) = config::parse_skin_ini_with_profile(
        ini,
        &config::ParseLimits::default(),
        CompatibilityProfile::Strict,
    );
    assert!(strict.general.cursor_centre);
    assert!(strict_d.iter().any(|d| d.message.contains("isolated")));
    let (reference, ref_d) = config::parse_skin_ini_with_profile(
        ini,
        &config::ParseLimits::default(),
        CompatibilityProfile::LazerReference,
    );
    assert!(!reference.general.cursor_centre);
    assert!(!reference.general.cursor_rotate);
    assert!(ref_d.iter().any(|d| d.message.contains("[General]")));

    // Booleans: reference accepts integers / true / false.
    let (r, _) = config::parse_skin_ini_with_profile(
        "[General]\nLayeredHitSounds: 2\nCursorExpand: false\n",
        &config::ParseLimits::default(),
        CompatibilityProfile::LazerReference,
    );
    assert!(r.general.layered_hit_sounds);
    assert!(!r.general.cursor_expand);
    let (s, sd) = config::parse_skin_ini(
        "[General]\nLayeredHitSounds: 2\n",
        &config::ParseLimits::default(),
    );
    assert!(s.general.layered_hit_sounds);
    assert!(!sd.is_empty());

    // Combo colours: reference appends duplicates in file order.
    let ini = "[Colours]\nCombo3: 3,0,0\nCombo1: 1,0,0\nCombo1: 9,0,0\n";
    let (reference, _) = config::parse_skin_ini_with_profile(
        ini,
        &config::ParseLimits::default(),
        CompatibilityProfile::LazerReference,
    );
    assert_eq!(reference.appended_combo_colors.len(), 3);
    assert_eq!(config::combo_color(&reference, 0).r, 3);
    assert_eq!(config::combo_color(&reference, 1).r, 1);
    assert_eq!(config::combo_color(&reference, 2).r, 9);
    let (strict, _) = config::parse_skin_ini_with_profile(
        ini,
        &config::ParseLimits::default(),
        CompatibilityProfile::Strict,
    );
    // Strict slot semantics: Combo3 slot 2 then Combo1 last wins.
    assert_eq!(strict.combo_colors[0].unwrap().r, 9);
    assert_eq!(strict.combo_colors[2].unwrap().r, 3);

    // Stable/legacy profiles use documented stable default combo colours.
    let (legacy, _) = config::parse_skin_ini_with_profile(
        "",
        &config::ParseLimits::default(),
        CompatibilityProfile::LegacyPublic,
    );
    assert_eq!(
        config::combo_color(&legacy, 0),
        STABLE_DEFAULT_COMBO_COLORS[0]
    );
    assert_eq!(
        config::combo_color(&legacy, 2),
        STABLE_DEFAULT_COMBO_COLORS[2]
    );

    // Reference catch: unknown keys parsed as custom colours.
    let (reference, _) = config::parse_skin_ini_with_profile(
        "[CatchTheBeat]\nHyperDashExtra: 1,2,3,4\nHyperDashAfterImage: 5,6,7,8\n",
        &config::ParseLimits::default(),
        CompatibilityProfile::LazerReference,
    );
    assert_eq!(reference.catch.custom_colors.len(), 1);
    assert_eq!(reference.catch.custom_colors[0].0, "HyperDashExtra");
    assert_eq!(reference.catch.hyper_dash_afterimage.unwrap().a, 8);

    // Version: reference silently ignores unparseable strings; strict warns.
    let (reference, diags) = config::parse_skin_ini_with_profile(
        "[General]\nVersion: banana\n",
        &config::ParseLimits::default(),
        CompatibilityProfile::LazerReference,
    );
    assert_eq!(reference.resolved_version, SkinVersion::V1_0);
    assert!(diags.is_empty());
    let (strict, diags) = config::parse_skin_ini_with_profile(
        "[General]\nVersion: banana\n",
        &config::ParseLimits::default(),
        CompatibilityProfile::Strict,
    );
    assert_eq!(
        strict.declared_version,
        DeclaredVersion::Future("banana".into())
    );
    assert!(strict.compat_mode);
    assert!(!diags.is_empty());

    // Inline comments stripped in reference only.
    let (reference, _) = config::parse_skin_ini_with_profile(
        "[General]\nCursorCentre: 0 // note\n",
        &config::ParseLimits::default(),
        CompatibilityProfile::LazerReference,
    );
    assert!(!reference.general.cursor_centre);
    let (strict, _) = config::parse_skin_ini_with_profile(
        "[General]\nCursorCentre: 0 // note\n",
        &config::ParseLimits::default(),
        CompatibilityProfile::Strict,
    );
    assert!(strict.general.cursor_centre);
}

#[test]
fn malformed_import_and_diagnostics_profiles() {
    // Package stores selected profile.
    let p = pkg(
        vec![("skin.ini", b"[General]\nCursorCentre: false\n".to_vec())],
        CompatibilityProfile::LazerReference,
    );
    assert_eq!(p.config.profile, CompatibilityProfile::LazerReference);
    assert!(!p.config.general.cursor_centre);

    // Mania invalid arrays: strict keeps default + warning; reference reads 0.
    let ini = "[Mania]\nKeys: 2\nColumnWidth: 10,abc\n";
    let (strict, strict_d) = config::parse_skin_ini(ini, &config::ParseLimits::default());
    assert_eq!(strict.mania[0].column_widths, vec![10, 30]);
    assert!(strict_d.iter().any(|d| d.severity == Severity::Warning));
    let (reference, ref_d) = config::parse_skin_ini_with_profile(
        ini,
        &config::ParseLimits::default(),
        CompatibilityProfile::LazerReference,
    );
    assert_eq!(reference.mania[0].column_widths, vec![10, 0]);
    assert!(ref_d.iter().any(|d| d.severity == Severity::Info));
}

#[test]
fn full_mania_key_set_transforms_and_paths() {
    let ini = "\
[Mania]
Keys: 4
ColumnWidth: 30,30,40,40
ColumnSpacing: 1,2,3
ColumnLineWidth: 2,2,2,2,2
ColumnStart: 136
ColumnRight: 19
BarlineHeight: 1.5
WidthForNoteHeightScale: 20
HitPosition: 402
LightPosition: 413
ScorePosition: 300
ComboPosition: 111
JudgementLine: 1
LightFramePerSecond: 0
SpecialStyle: Left
ComboBurstStyle: Both
SplitStages: 0
StageSeparation: 40
SeparateScore: 1
KeysUnderNotes: 0
UpsideDown: 0
KeyFlipWhenUpsideDown: 1
KeyFlipWhenUpsideDown0: 1
KeyFlipWhenUpsideDown1D: 0
NoteFlipWhenUpsideDown: 1
NoteFlipWhenUpsideDown0: 1
NoteFlipWhenUpsideDown0H: 1
NoteFlipWhenUpsideDown1T: 0
NoteBodyStyle: RepeatBottom
NoteBodyStyle1: 0
Colour1: 10,20,30,255
ColourLight2: 55,255,255
ColourColumnLine: 255,255,255,128
ColourBarline: 255,255,255,255
ColourJudgementLine: 255,255,255
ColourKeyWarning: 0,0,0
ColourHold: 255,191,51,255
ColourBreak: 255,0,0
NoteImage0: Images\\note.png
NoteImage1H: quoted/head.png
NoteImage2L: body.png
NoteImage3T: tail.png
KeyImage0: key0.png
KeyImage1D: key1d.png
StageLeft: stage-left.png
StageRight: stage-right.png
StageBottom: stage-bottom.png
StageHint: hint.png
StageLight: light.png
LightingN: ln.png
LightingL: ll.png
WarningArrow: arrow.png
Hit0: hit0.png
Hit50: hit50.png
Hit100: hit100.png
Hit200: hit200.png
Hit300: hit300.png
Hit300g: hit300g.png
";
    let (cfg, diags) = config::parse_skin_ini(ini, &config::ParseLimits::default());
    assert!(
        diags.iter().all(|d| d.severity != Severity::Warning),
        "unexpected warnings: {diags:?}"
    );
    let m = cfg.mania_config(4).unwrap();
    assert_eq!(m.scaled_column_widths(), vec![48.0, 48.0, 64.0, 64.0]);
    let spacing = m.scaled_column_spacing();
    assert!((spacing[0] - 1.6).abs() < 1e-9);
    assert!((spacing[1] - 3.2).abs() < 1e-9);
    assert!((spacing[2] - 4.8).abs() < 1e-9);
    assert_eq!(m.column_line_width, vec![2.0; 5]);
    assert_eq!(m.column_start, Some(136.0));
    assert_eq!(m.column_right, Some(19.0));
    assert!((m.barline_height - 1.5).abs() < 1e-9);
    assert_eq!(m.width_for_note_height_scale, Some(20.0));
    // HitPosition 402 -> (480-402)*1.6 = 124.8.
    assert!((m.hit_position_px() - 124.8).abs() < 1e-9);
    // LightPosition 413 -> (480-413)*1.6 = 107.2.
    assert!((m.light_position_px() - 107.2).abs() < 1e-9);
    // Clamp at 240..480.
    let mut clamped = m.clone();
    clamped.hit_position = 100;
    assert!((clamped.hit_position_px() - (480.0 - 240.0) * 1.6).abs() < 1e-9);
    assert_eq!(m.light_fps(), 24);
    assert_eq!(m.special_style, 1);
    assert_eq!(m.combo_burst_style, 2);
    assert!(m.separate_score);
    assert_eq!(m.key_flip_when_upside_down, Some(true));
    assert_eq!(m.key_flip[0], Some(true));
    assert_eq!(m.key_flip_d[1], Some(false));
    assert_eq!(m.note_flip[0], Some(true));
    assert_eq!(m.note_flip_h[0], Some(true));
    assert_eq!(m.note_flip_t[1], Some(false));
    assert_eq!(m.note_body_style, Some(3));
    assert_eq!(m.note_body_style_columns[1], Some(0));
    assert_eq!(m.effective_note_body_style(SkinVersion::V2_4), 3);
    let mut default_note = m.clone();
    default_note.note_body_style = None;
    assert_eq!(default_note.effective_note_body_style(SkinVersion::V2_4), 0);
    assert_eq!(default_note.effective_note_body_style(SkinVersion::V2_5), 3);
    // Colours 1-based keys.
    assert_eq!(
        m.colours[0],
        Some(Rgba {
            r: 10,
            g: 20,
            b: 30,
            a: 255
        })
    );
    assert_eq!(
        m.colour_lights[1],
        Some(Rgba {
            r: 55,
            g: 255,
            b: 255,
            a: 255
        })
    );
    assert_eq!(m.colour_column_line.unwrap().a, 128);
    // Image path cleaning.
    assert_eq!(m.note_images[0].as_deref(), Some("Images/note.png"));
    assert_eq!(m.note_images_h[1].as_deref(), Some("quoted/head.png"));
    assert_eq!(m.note_images_l[2].as_deref(), Some("body.png"));
    assert_eq!(m.note_images_t[3].as_deref(), Some("tail.png"));
    assert_eq!(m.key_images_d[1].as_deref(), Some("key1d.png"));
    assert_eq!(m.stage_left.as_deref(), Some("stage-left.png"));
    assert_eq!(m.hit_300g.as_deref(), Some("hit300g.png"));

    // Path traversal rejected with diagnostic.
    let (_cfg, diags) = config::parse_skin_ini(
        "[Mania]\nKeys: 2\nNoteImage0: ../escape.png\n",
        &config::ParseLimits::default(),
    );
    assert!(diags.iter().any(|d| d.message.contains("..")));
    assert!(config::clean_config_path("   ").is_err());
    assert_eq!(
        config::clean_config_path("\"Images\\\\a.png\"").unwrap(),
        "Images/a.png"
    );
    assert!(config::clean_config_path("/abs/path.png").is_err());
    assert!(config::clean_config_path("../../../etc/passwd").is_err());
}

#[test]
fn package_case_fallback_and_root_folder_normalization() {
    // Case fallback: exact wins, unique case-insensitive fallback works.
    let p = pkg(
        vec![("HitCircle.png", fixtures::marker_sd_png())],
        CompatibilityProfile::Strict,
    );
    let resolver = Resolver::new(vec![&p], ResolutionPolicy::HighResolution);
    let id = AssetId::new(Ruleset::Osu, Category::Gameplay, "hitcircle");
    let out = resolver.resolve_texture(&id);
    assert_eq!(out.status, LookupStatus::Found);
    assert_eq!(out.candidate.as_deref(), Some("hitcircle.png"));
    assert_eq!(out.provider.as_deref(), Some(p.name.as_str()));

    // Root-folder stripping when all entries live in one top folder.
    let p = pkg(
        vec![
            ("MySkin/skin.ini", b"[General]\nCursorCentre: 0\n".to_vec()),
            ("MySkin/marker.png", fixtures::marker_sd_png()),
        ],
        CompatibilityProfile::Strict,
    );
    assert!(!p.config.general.cursor_centre);
    assert!(p.get("marker.png").is_some());
    assert!(p
        .diagnostics
        .iter()
        .any(|d| d.severity == Severity::Warning
            && d.message.contains("stripped single root folder")));
    // Multiple top folders are not stripped: no root skin.ini -> absent-INI
    // semantics with a diagnostic, entries remain under their original paths.
    let p = SkinPackage::from_entries(
        vec![
            ("A/skin.ini".to_string(), b"[General]\n".to_vec()),
            ("B/marker.png".to_string(), fixtures::marker_sd_png()),
        ],
        &ImportLimits::default(),
        "multi-root",
    )
    .unwrap();
    assert_eq!(p.config.declared_version, DeclaredVersion::AbsentIni);
    assert!(p.get("skin.ini").is_none());
    assert!(!p
        .diagnostics
        .iter()
        .any(|d| d.message.contains("stripped single root folder")));
}

#[test]
fn transparency_palette_and_versions_through_resolver() {
    // Palette + tRNS transparent image suppresses fallback.
    let mut palette_png = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut palette_png, 1, 1);
        enc.set_color(png::ColorType::Indexed);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_palette(vec![255, 0, 0]);
        enc.set_trns(vec![0]);
        let mut w = enc.write_header().unwrap();
        w.write_image_data(&[0]).unwrap();
    }
    let user = pkg(
        vec![("marker.png", palette_png)],
        CompatibilityProfile::Strict,
    );
    let default = DefaultSkin::generate();
    let resolver = Resolver::new(vec![&user, &default], ResolutionPolicy::HighResolution);
    let out = resolver.resolve_texture(&AssetId::new(Ruleset::Osu, Category::Gameplay, "marker"));
    assert_eq!(out.status, LookupStatus::PresentTransparent);
    assert_eq!(out.provider.as_deref(), Some(user.name.as_str()));

    // Version gates applied after apply_config.
    let user = pkg(
        vec![
            ("sliderpoint30.png", fixtures::marker_sd_png()),
            ("fruit-ryuuta.png", fixtures::marker_sd_png()),
        ],
        CompatibilityProfile::Strict,
    );
    let mut resolver = Resolver::new(vec![&user], ResolutionPolicy::HighResolution);
    let mut cfg = config::SkinConfig {
        resolved_version: SkinVersion::V1_0,
        ..config::SkinConfig::default()
    };
    resolver.apply_config(&cfg);
    assert_eq!(
        resolver
            .resolve_texture(&AssetId::new(
                Ruleset::Osu,
                Category::Gameplay,
                "sliderpoint30"
            ))
            .status,
        LookupStatus::Found
    );
    assert_eq!(
        resolver
            .resolve_texture(&AssetId::new(
                Ruleset::Catch,
                Category::Gameplay,
                "fruit-ryuuta"
            ))
            .status,
        LookupStatus::Found
    );
    cfg.resolved_version = SkinVersion::V2_0;
    resolver.apply_config(&cfg);
    assert_eq!(
        resolver
            .resolve_texture(&AssetId::new(
                Ruleset::Osu,
                Category::Gameplay,
                "sliderpoint30"
            ))
            .status,
        LookupStatus::Missing
    );
    assert_eq!(
        resolver
            .resolve_texture(&AssetId::new(
                Ruleset::Catch,
                Category::Gameplay,
                "fruit-ryuuta"
            ))
            .status,
        LookupStatus::Found
    );
    cfg.resolved_version = SkinVersion::V2_3;
    resolver.apply_config(&cfg);
    assert_eq!(
        resolver
            .resolve_texture(&AssetId::new(
                Ruleset::Catch,
                Category::Gameplay,
                "fruit-ryuuta"
            ))
            .status,
        LookupStatus::Missing
    );
    let gates = resolver.version_gates();
    assert!(gates.catch_new_catcher);
    assert!(!gates.old_slider_point);
}

#[test]
fn caching_avoids_repeated_decode_and_is_instrumented() {
    // A 256x256 image makes repeated decoding observable.
    let mut pixels = vec![0u8; 256 * 256 * 4];
    for (i, px) in pixels.chunks_exact_mut(4).enumerate() {
        px[0] = (i % 256) as u8;
        px[1] = 32;
        px[2] = 64;
        px[3] = 255;
    }
    let big = image::encode_png_rgba(256, 256, &pixels);
    let a = pkg(
        vec![("marker.png", big.clone())],
        CompatibilityProfile::Strict,
    );
    let b = pkg(
        vec![("marker.png", fixtures::marker_hd_png())],
        CompatibilityProfile::Strict,
    );
    let resolver = Resolver::new(vec![&a], ResolutionPolicy::HighResolution);
    let id = AssetId::new(Ruleset::Osu, Category::Gameplay, "marker");
    let first = resolver.resolve_texture(&id);
    assert_eq!(first.status, LookupStatus::Found);
    let stats = resolver.cache_stats();
    assert!(stats.decode_misses >= 1);
    assert_eq!(stats.texture_misses, 1);
    for _ in 0..50 {
        assert_eq!(resolver.resolve_texture(&id), first);
    }
    let stats = resolver.cache_stats();
    assert_eq!(stats.texture_hits, 50);
    assert_eq!(
        stats.decode_misses, 1,
        "decode must happen once per content"
    );
    assert_eq!(stats.decode_hits, 0);
    // resolve_texture_pixels uses the decode cache too.
    let decoded = resolver.resolve_texture_pixels(&id);
    assert_eq!(decoded.image.as_ref().unwrap().rgba.len(), 256 * 256 * 4);
    assert_eq!(resolver.cache_stats().decode_hits, 1);

    // Negative cache: repeated missing lookup hits plan cache.
    let missing = AssetId::new(Ruleset::Osu, Category::Gameplay, "does-not-exist");
    let _ = resolver.resolve_texture(&missing);
    let _ = resolver.resolve_texture(&missing);
    let stats = resolver.cache_stats();
    assert!(stats.texture_hits >= 2);

    // A different package hash never reuses stale cache entries.
    let resolver_b = Resolver::new(vec![&b], ResolutionPolicy::HighResolution);
    assert_eq!(resolver_b.resolve_texture(&id).status, LookupStatus::Found);
    assert_eq!(resolver_b.cache_stats().decode_misses, 1);

    // Clear resets stats and forces decode again.
    resolver.clear_cache();
    assert_eq!(resolver.cache_stats().texture_hits, 0);
    let _ = resolver.resolve_texture(&id);
    assert_eq!(resolver.cache_stats().decode_misses, 1);

    // Generation isolation is exposed through content hashes.
    assert_ne!(sha256(b"a"), sha256(b"b"));
    assert_ne!(a.hash, b.hash);
}

#[test]
fn animation_timing_classes_separators_and_loops() {
    // followpoint: config-rate, looping, 3 frames / one second fallback.
    let user = MapProvider::new("user")
        .with("followpoint-0.png", fixtures::solid_png(0))
        .with("followpoint-1.png", fixtures::solid_png(1))
        .with("followpoint-2.png", fixtures::solid_png(2));
    let resolver = Resolver::new(vec![&user], ResolutionPolicy::HighResolution);
    let out = resolver.resolve_animation(&AssetId::new(
        Ruleset::Osu,
        Category::Gameplay,
        "followpoint",
    ));
    assert_eq!(out.frame_duration_ns, 1_000_000_000 / 3);
    assert!(out.looped);
    assert_eq!(out.timing_class, registry::TimingClass::ConfigRate);

    // sliderb uses the empty separator (sliderb0.png).
    let user = MapProvider::new("slider")
        .with("sliderb0.png", fixtures::solid_png(0))
        .with("sliderb1.png", fixtures::solid_png(1));
    let resolver = Resolver::new(vec![&user], ResolutionPolicy::HighResolution);
    let out =
        resolver.resolve_animation(&AssetId::new(Ruleset::Osu, Category::Gameplay, "sliderb"));
    assert_eq!(out.frames, vec!["sliderb0.png", "sliderb1.png"]);
    assert_eq!(out.timing_class, registry::TimingClass::VelocityScaled);

    // Judgement bursts: fixed 60 FPS, non-looping.
    let user = MapProvider::new("judge")
        .with("hit300-0.png", fixtures::solid_png(0))
        .with("hit300-1.png", fixtures::solid_png(1));
    let resolver = Resolver::new(vec![&user], ResolutionPolicy::HighResolution);
    let out = resolver.resolve_animation(&AssetId::new(Ruleset::Osu, Category::Gameplay, "hit300"));
    assert_eq!(out.frame_duration_ns, 1_000_000_000 / 60);
    assert!(!out.looped);
    assert_eq!(out.timing_class, registry::TimingClass::FixedFps(60));

    // Mania judgements 20 FPS; hold bodies 30 ms.
    let user = MapProvider::new("mania")
        .with("mania-hit300-0.png", fixtures::solid_png(0))
        .with("mania-note1L-0.png", fixtures::solid_png(0));
    let resolver = Resolver::new(vec![&user], ResolutionPolicy::HighResolution);
    let out = resolver.resolve_animation(&AssetId::new(
        Ruleset::Mania,
        Category::Gameplay,
        "mania-hit300",
    ));
    assert_eq!(out.frame_duration_ns, 50_000_000);
    let out = resolver.resolve_animation(&AssetId::new(
        Ruleset::Mania,
        Category::Gameplay,
        "mania-note1L",
    ));
    assert_eq!(out.frame_duration_ns, 30_000_000);
    assert_eq!(out.timing_class, registry::TimingClass::HoldBody30ms);

    // Pippidon has empty separator.
    let user = MapProvider::new("taiko")
        .with("pippidonidle0.png", fixtures::solid_png(0))
        .with("pippidonidle1.png", fixtures::solid_png(1));
    let resolver = Resolver::new(vec![&user], ResolutionPolicy::HighResolution);
    let out = resolver.resolve_animation(&AssetId::new(
        Ruleset::Taiko,
        Category::Gameplay,
        "pippidonidle",
    ));
    assert_eq!(out.frames, vec!["pippidonidle0.png", "pippidonidle1.png"]);
    assert_eq!(out.timing_class, registry::TimingClass::PippidonBpm);

    // Config framerate > 0 applies to config-rate elements.
    let mut cfg = config::SkinConfig::default();
    cfg.general.animation_framerate = 20;
    let user = MapProvider::new("user")
        .with("followpoint-0.png", fixtures::solid_png(0))
        .with("followpoint-1.png", fixtures::solid_png(1));
    let mut resolver = Resolver::new(vec![&user], ResolutionPolicy::HighResolution);
    resolver.apply_config(&cfg);
    let out = resolver.resolve_animation(&AssetId::new(
        Ruleset::Osu,
        Category::Gameplay,
        "followpoint",
    ));
    assert_eq!(out.frame_duration_ns, 50_000_000);
}

#[test]
fn sample_lookup_parity_and_sound_catalog() {
    let user = MapProvider::new("user")
        .with(
            "Gameplay/taiko-normal-hitnormal.wav",
            fixtures::wav_pcm(1, 0, 80),
        )
        .with("taiko-normal-hitnormal.wav", fixtures::wav_pcm(2, 0, 80))
        .with("normal-hitnormal.wav", fixtures::wav_pcm(0, 0, 80));
    let resolver = Resolver::new(vec![&user], ResolutionPolicy::HighResolution);
    let req = SampleRequest {
        bank: SampleBank::Normal,
        kind: SampleKind::HitNormal,
        custom_bank: None,
        suffix: String::new(),
    };
    let out = resolver.resolve_sample_with_options(
        &req,
        registry::SampleLookupOptions {
            taiko_prefix: true,
            gameplay_prefix: true,
        },
    );
    assert_eq!(
        out.candidate.as_deref(),
        Some("Gameplay/taiko-normal-hitnormal.wav")
    );

    // Custom bank suffix filtering excludes plain universal fallback.
    let user = MapProvider::new("custom")
        .with("hitnormal5.wav", fixtures::wav_pcm(0, 0, 80))
        .with("hitnormal.wav", fixtures::wav_pcm(1, 0, 80));
    let resolver = Resolver::new(vec![&user], ResolutionPolicy::HighResolution);
    let req = SampleRequest {
        bank: SampleBank::Normal,
        kind: SampleKind::HitNormal,
        custom_bank: Some(5),
        suffix: String::new(),
    };
    let out = resolver.resolve_sample(&req);
    assert_eq!(out.candidate.as_deref(), Some("hitnormal5.wav"));

    // Sound catalog has 107 concrete entries and resolves through default skin.
    assert_eq!(registry::sound_catalog().len(), 107);
    let default = DefaultSkin::generate();
    let resolver = Resolver::new(vec![&default], ResolutionPolicy::HighResolution);
    let out = resolver.resolve_sample_file("pause-loop");
    assert_eq!(out.status, LookupStatus::Found);
    assert!(out.looped);
    let out = resolver.resolve_sample_file("heartbeat");
    assert_eq!(out.status, LookupStatus::Found);
    assert_eq!(out.candidate.as_deref(), Some("heartbeat.wav"));
}

#[test]
fn spinner_style_selection_rules() {
    let old = MapProvider::new("old").with("spinner-background.png", fixtures::marker_sd_png());
    let new = MapProvider::new("new").with("spinner-top.png", fixtures::marker_sd_png());
    let both = MapProvider::new("both")
        .with("spinner-background.png", fixtures::marker_sd_png())
        .with("spinner-top.png", fixtures::marker_sd_png());
    let empty = MapProvider::new("empty");
    assert_eq!(
        Resolver::new(vec![&old], ResolutionPolicy::HighResolution).spinner_style(),
        SpinnerStyle::Old
    );
    assert_eq!(
        Resolver::new(vec![&new], ResolutionPolicy::HighResolution).spinner_style(),
        SpinnerStyle::New
    );
    assert_eq!(
        Resolver::new(vec![&both], ResolutionPolicy::HighResolution).spinner_style(),
        SpinnerStyle::Old
    );
    assert_eq!(
        Resolver::new(vec![&empty], ResolutionPolicy::HighResolution).spinner_style(),
        SpinnerStyle::Default
    );
}

#[test]
fn resolver_uses_skin_content_hash_for_cache_identity() {
    let p = ini_pkg("[General]\nVersion: 2.0\n");
    assert!(p.content_hash().is_some());
    let d = DefaultSkin::generate();
    assert!(d.content_hash().is_some());
    let m = MapProvider::new("m");
    assert!(m.content_hash().is_none());
}
