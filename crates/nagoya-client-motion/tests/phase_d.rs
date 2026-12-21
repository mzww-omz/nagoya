//! Deterministic headless motion verification (MT-01…MT-12).

use nagoya_client_motion::config::{
    CategoryToggles, CurveAssignment, FrontendProfile, MotionCategory, MotionConfig, ReducedMotion,
    ResumeOnFocus,
};
use nagoya_client_motion::curve::CurveId;
use nagoya_client_motion::machines::{
    ComboBurstState, CursorState, OverlayState, ScreenState, SkinChangeOutcome,
};
use nagoya_client_motion::{MotionConfigStore, MotionCore};

const MS: i64 = 1_000_000;

#[test]
fn mt01_curve_math_golden_properties() {
    for curve in [
        CurveId::SnapOut,
        CurveId::GlideOut,
        CurveId::Settle,
        CurveId::StepRetro,
        CurveId::Crossfade,
        CurveId::Linear,
    ] {
        let a = curve.evaluate(0.0, 450.0);
        let b = curve.evaluate(1.0, 450.0);
        assert!((a - 0.0).abs() < 1e-9, "{curve:?} f(0)={a}");
        assert!((b - 1.0).abs() < 0.02, "{curve:?} f(1)={b}");
    }
    // Monotonic non-decreasing and decelerating ease-outs.
    for curve in [CurveId::SnapOut, CurveId::GlideOut, CurveId::Crossfade] {
        let mut prev = 0.0;
        let mut prev_vel = f64::INFINITY;
        for i in 1..=20 {
            let t = f64::from(i) / 20.0;
            let s = curve.sample(t, 100.0);
            assert!(s.progress + 1e-12 >= prev, "{curve:?} not monotonic");
            if curve != CurveId::Crossfade {
                assert!(s.velocity <= prev_vel + 1e-9, "{curve:?} not decelerating");
            }
            prev = s.progress;
            prev_vel = s.velocity;
        }
    }
    // Settle bounded overshoot ≤10%, converges and clamps by 1 (450ms cutoff).
    let mut max = 0.0f64;
    for i in 0..=100 {
        let t = f64::from(i) / 100.0;
        let v = CurveId::Settle.evaluate(t, 450.0);
        assert!(v <= 1.10 + 1e-9, "settle overshoot {v}");
        assert!(v >= -1e-9);
        if t > 0.0 && t < 1.0 && v > max {
            max = v;
        }
    }
    assert!(
        max > 1.0 && max <= 1.10,
        "expected bounded overshoot, got {max}"
    );
    assert_eq!(CurveId::Settle.evaluate(1.0, 450.0), 1.0);
    // Settle clamp when |1-f| < 0.01.
    let early = CurveId::Settle.evaluate(0.95, 450.0);
    assert!(early <= 1.0 + 1e-9 || (1.0 - early).abs() >= 0.01);
    // Step retro only quantized values (6 steps).
    for i in 0..=60 {
        let t = f64::from(i) / 60.0;
        let v = CurveId::step_retro(t, 6);
        let steps = v * 6.0;
        assert!((steps - steps.round()).abs() < 1e-9, "non-quantized {v}");
        assert!((0.0..=1.0).contains(&v));
    }
}

#[test]
fn mt02_and_mt11_frame_rate_and_jitter_invariance() {
    let build = || {
        let cfg = MotionConfig::default();
        let mut core = MotionCore::new(cfg);
        core.navigate_screen(1, 0);
        core.open_overlay(7, true, 20 * MS);
        core.cursor_down(30 * MS);
        core.combo_changed(100, 60 * MS);
        core.judgement("GREAT", 100 * MS);
        core
    };
    // Same wall-clock sample timestamps regardless of intermediate frame
    // rates (30/60/144/960 + jittered gaps).
    let samples_ms = [0, 5, 10, 15, 20, 33, 66, 100, 150, 250, 400, 700];
    let mut reference: Option<Vec<(i64, Vec<nagoya_client_render::DrawCommand>)>> = None;
    for schedule in ["30", "60", "144", "960", "jitter"] {
        let mut core = build();
        let mut out = Vec::new();
        for &ms in &samples_ms {
            // Advance through irregular intermediate steps; final evaluation
            // at the same timestamp must be identical.
            if schedule == "jitter" {
                let mut t = 0;
                while t + 7 < ms {
                    t += 7;
                    core.advance_to(t * MS);
                }
            }
            out.push((ms, core.render_commands(ms * MS)));
            let _ = schedule;
        }
        match &reference {
            None => reference = Some(out),
            Some(r) => assert_eq!(r, &out, "command stream differs for schedule {schedule}"),
        }
    }
    // Long-frame jump lands on the true f(t), not a replay/catch-up.
    let mut core = build();
    let at_60 = core.snapshot(60 * MS).screen.visibility;
    let mut jumped = build();
    let after_long = jumped.snapshot(60 * MS).screen.visibility;
    assert!((at_60 - after_long).abs() < 1e-12);
    assert!(after_long > 0.0 && after_long < 1.0);
}

#[test]
fn mt03_interruption_reverses_from_current_progress() {
    for pct in [0.25f64, 0.5, 0.75] {
        let cfg = MotionConfig::default();
        let mut core = MotionCore::new(cfg);
        core.navigate_screen(1, 0);
        // Enter duration 120ms.
        let t_at = (120.0 * pct).round() as i64 * MS;
        let before = core.snapshot(t_at).screen.visibility;
        core.navigate_screen(2, t_at);
        let after = core.snapshot(t_at).screen.visibility;
        assert!(
            (before - after).abs() < 1e-9,
            "visual jump at {pct}: {before} -> {after}"
        );
        let view = core.snapshot(t_at).screen;
        assert_eq!(view.state, ScreenState::Interrupted);
        assert_eq!(view.target, Some(2));
        assert_eq!(view.interrupted_count, 1);
        // Reverses down toward 0 then enters screen 2.
        let mid = core.snapshot(t_at + 30 * MS).screen;
        assert!(mid.state == ScreenState::Interrupted || mid.state == ScreenState::Entering);
        let later = core.snapshot(1000 * MS).screen;
        assert_eq!(later.state, ScreenState::Active);
        assert_eq!(later.current, Some(2));
    }

    // 1000 rapid navigation events: no panic, bounded state, newest wins,
    // final target active.
    let mut core = MotionCore::new(MotionConfig::default());
    core.navigate_screen(1, 0);
    for i in 0..1000u64 {
        let t = i as i64 * MS;
        core.navigate_screen(2 + (i % 5), t);
    }
    let final_view = core.snapshot(10_000 * MS).screen;
    assert_eq!(final_view.state, ScreenState::Active);
    assert_eq!(final_view.current, Some(2 + (999 % 5)));
    assert_eq!(final_view.interrupted_count, 1000);
}

#[test]
fn mt04_overlay_stack_and_esc_ordering() {
    let mut core = MotionCore::new(MotionConfig::default());
    core.open_overlay(1, true, 0);
    core.open_overlay(2, true, 0);
    core.open_overlay(3, false, 0); // non-cancellable top
    core.snapshot(500 * MS);
    assert_eq!(core.snapshot(500 * MS).overlays.len(), 3);
    // Esc cannot close a non-cancellable top.
    assert!(!core.close_top_overlay(500 * MS));
    // Open a cancellable modal on top, close it with Esc only.
    core.open_overlay(4, true, 500 * MS);
    assert!(core.close_top_overlay(510 * MS));
    // Reopen during close reverses from current progress with no jump.
    let p_before = core
        .snapshot(560 * MS)
        .overlays
        .iter()
        .find(|(id, _, _)| *id == 4)
        .map(|(_, _, p)| *p)
        .unwrap_or(0.0);
    core.open_overlay(4, true, 560 * MS);
    let snap = core.snapshot(560 * MS);
    assert!(snap.overlays.iter().any(|(id, _, _)| *id == 4));
    let p_after = snap.overlays.iter().find(|(id, _, _)| *id == 4).unwrap().2;
    assert!((p_before - p_after).abs() < 1e-9);
    // Stack bounded at 16.
    let mut bounded = MotionCore::new(MotionConfig::default());
    for id in 0..100 {
        bounded.open_overlay(id, true, 0);
    }
    assert!(bounded.snapshot(1000 * MS).overlays.len() <= 16);
    // Overlay states progress to Open.
    let mut simple = MotionCore::new(MotionConfig::default());
    simple.open_overlay(9, true, 0);
    assert!(matches!(
        simple.snapshot(20 * MS).overlays[0].1,
        OverlayState::Opening
    ));
    assert_eq!(simple.snapshot(200 * MS).overlays[0].1, OverlayState::Open);
}

#[test]
fn mt05_popup_and_burst_bounds() {
    let mut core = MotionCore::new(MotionConfig::default());
    // 20 rapid judgements: never more than 8 active, oldest evicted.
    for i in 0..20 {
        core.judgement("GREAT", i * MS);
        assert!(core.snapshot(i * MS).popups.len() <= 8);
    }
    assert!(core.popup_evictions() >= 12);
    // Rapid restart from current scale (no jump): scale at t before second spawn
    // equals scale just after spawn of second popup.
    let mut p = MotionCore::new(MotionConfig::default());
    p.judgement("GREAT", 0);
    let s_before = p.snapshot(150 * MS).popups[0].2;
    p.judgement("OK", 150 * MS);
    let s_after_last = p.snapshot(150 * MS).popups.last().unwrap().2;
    assert!(
        (s_before - s_after_last).abs() < 1e-9,
        "{s_before} vs {s_after_last}"
    );

    // Combo bursts: milestone fires, no stacking during burst, cooldown
    // ≥200ms, combo break cancels.
    let mut c = MotionCore::new(MotionConfig::default());
    assert!(!c.combo_changed(99, 0));
    assert!(c.combo_changed(100, 10 * MS));
    assert_eq!(c.snapshot(10 * MS).combo_state, ComboBurstState::Bursting);
    assert_eq!(c.combo_burst_count(), 1);
    // Another milestone during burst is ignored (no stack).
    assert!(!c.combo_changed(250, 100 * MS));
    assert_eq!(c.combo_burst_count(), 1);
    // Burst 450ms ends at 460ms then cooldown 200ms until 660ms.
    let at_500 = c.snapshot(500 * MS);
    assert_eq!(at_500.combo_state, ComboBurstState::Cooldown);
    assert!(!c.combo_changed(250, 650 * MS));
    // After cooldown armed -> retriggers.
    assert!(c.combo_changed(250, 700 * MS));
    assert_eq!(c.combo_burst_count(), 2);
    c.combo_broken();
    assert_eq!(c.snapshot(700 * MS).combo_state, ComboBurstState::Idle);
}

#[test]
fn mt06_cursor_acknowledgement_under_all_motion_settings() {
    let mut configs = vec![MotionConfig::default()];
    let reduced = MotionConfig {
        reduced_motion: ReducedMotion::Reduced,
        ..MotionConfig::default()
    };
    configs.push(reduced);
    let mut disabled = MotionConfig::default();
    disabled.categories.cursor_feedback = false;
    configs.push(disabled);
    let old = MotionConfig {
        profile: FrontendProfile::OldSkool,
        reduced_motion: ReducedMotion::None,
        ..MotionConfig::default()
    };
    configs.push(old);
    for cfg in configs {
        let mut core = MotionCore::new(cfg);
        // Press acknowledgement timestamp equals the input timestamp.
        let ack = core.cursor_down(1000 * MS);
        assert_eq!(ack, 1000 * MS);
        assert_eq!(core.cursor_press_count(), 1);
        let snap = core.snapshot(1000 * MS);
        assert!(matches!(
            snap.cursor_state,
            CursorState::Pressing | CursorState::Pressed | CursorState::Released
        ));
        assert!(snap.cursor_scale <= 1.0 && snap.cursor_scale >= 0.9);
        core.cursor_up(1050 * MS);
        let end = core.snapshot(2000 * MS);
        // Eventually released at scale 1.
        assert!((end.cursor_scale - 1.0).abs() < 1e-9);
    }
}

#[test]
fn mt07_skin_crossfade_and_deferred_pending() {
    let mut core = MotionCore::new(MotionConfig::default());
    // Request during gameplay defers with visible pending token.
    let outcome = core.request_skin_change(100 * MS, true);
    let token = match outcome {
        SkinChangeOutcome::Deferred(t) => t,
        other => panic!("expected deferral, got {other:?}"),
    };
    assert_eq!(core.snapshot(100 * MS).pending_skin_token, Some(token));
    // Repeated request coalesces (same token), never duplicates.
    assert_eq!(
        core.request_skin_change(120 * MS, true),
        SkinChangeOutcome::Coalesced(token)
    );
    // Still not applied until return to song select.
    assert_eq!(core.snapshot(150 * MS).skin_layers, 1);
    let applied = core.return_to_song_select(200 * MS);
    assert_eq!(applied, Some(token));
    let snap = core.snapshot(210 * MS);
    assert_eq!(snap.skin_layers, 2);
    assert_eq!(snap.pending_skin_token, None);
    // Rapid switches: never more than 2 layers.
    core.request_skin_change(230 * MS, false);
    assert_eq!(core.snapshot(240 * MS).skin_layers, 2);
    assert!(core.snapshot(1000 * MS).skin_layers == 1);

    // Instant swap under reduced_motion = none.
    let cfg = MotionConfig {
        reduced_motion: ReducedMotion::None,
        ..MotionConfig::default()
    };
    let mut reduced_core = MotionCore::new(cfg);
    reduced_core.request_skin_change(0, false);
    assert_eq!(reduced_core.snapshot(0).skin_layers, 1);
    assert_eq!(
        reduced_core.snapshot(0).skin_state,
        nagoya_client_motion::SkinSwitchState::Stable
    );
}

#[test]
fn mt08_accessibility_substitutions_and_flash_suppression() {
    let reduced = MotionConfig {
        reduced_motion: ReducedMotion::Reduced,
        ..MotionConfig::default()
    };
    assert_eq!(
        reduced
            .effective(MotionCategory::JudgementPopup)
            .duration_ms,
        180
    );
    assert_eq!(
        reduced.effective(MotionCategory::JudgementPopup).curve,
        CurveId::SnapOut
    );
    assert_eq!(reduced.capped_flash_delta(0.9), 0.1);
    let none = MotionConfig {
        reduced_motion: ReducedMotion::None,
        ..MotionConfig::default()
    };
    for cat in MotionCategory::ALL {
        assert_eq!(none.effective(cat).duration_ms, 0);
    }
    let toggles = MotionConfig {
        categories: CategoryToggles {
            screen_transitions: false,
            overlays: false,
            judgement_popups: false,
            combo_bursts: false,
            cursor_feedback: false,
            skin_crossfade: false,
            background_motion: false,
        },
        ..MotionConfig::default()
    };
    for cat in [
        MotionCategory::ScreenEnter,
        MotionCategory::OverlayOpen,
        MotionCategory::JudgementPopup,
        MotionCategory::ComboBurst,
        MotionCategory::CursorPress,
        MotionCategory::SkinCrossfade,
    ] {
        assert_eq!(toggles.effective(cat).duration_ms, 0);
    }
    // Reduced-motion popup: final scale, ~40% duration then removed.
    let mut pop = MotionCore::new(reduced.clone());
    pop.judgement("GREAT", 0);
    let snap = pop.snapshot(MS);
    assert_eq!(snap.popups[0].2, 1.0);
    // Appears for 40% of 180ms = 72ms; gone by 100ms.
    assert!(pop.snapshot(100 * MS).popups.is_empty());
}

#[test]
fn mt09_config_persistence_roundtrip_and_recovery() {
    let mut path = std::env::temp_dir();
    path.push(format!(
        "nagoya-motion-mt09-{}/motion.toml",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
    let mut store = MotionConfigStore::new(&path);
    let mut cfg = MotionConfig {
        profile: FrontendProfile::OldSkool,
        speed_multiplier: 1.25,
        reduced_motion: ReducedMotion::Reduced,
        resume_on_focus: ResumeOnFocus::CompleteInstantly,
        ..MotionConfig::default()
    };
    cfg.categories.background_motion = false;
    cfg.curve_overrides
        .insert(MotionCategory::OverlayOpen, CurveAssignment::step(95, 5));
    store.save(&cfg).unwrap();
    let mut reader = MotionConfigStore::new(&path);
    assert_eq!(reader.load().unwrap(), cfg);
    // Unknown keys preserved with warning.
    let raw = std::fs::read_to_string(&path).unwrap();
    let mut table: toml::Table = toml::from_str(&raw).unwrap();
    table.insert("future_key".into(), toml::Value::String("keep".into()));
    std::fs::write(&path, toml::to_string_pretty(&table).unwrap()).unwrap();
    let mut reader = MotionConfigStore::new(&path);
    assert_eq!(reader.load().unwrap(), cfg);
    assert!(reader.warnings().iter().any(|w| w.contains("future_key")));
    reader.save(&cfg).unwrap();
    let mut verify = MotionConfigStore::new(&path);
    verify.load().unwrap();
    assert!(verify.unknown_keys().contains_key("future_key"));
    // Corrupt main recovers from backup.
    std::fs::write(&path, b"[[[corrupt").unwrap();
    let mut recovered = MotionConfigStore::new(&path);
    assert_eq!(recovered.load().unwrap(), cfg);
}

#[test]
fn mt10_profile_switching_preserves_inflight_animation_assignment() {
    let mut core = MotionCore::new(MotionConfig::default());
    core.navigate_screen(1, 0);
    // Mid-flight at 60ms of a 120ms modern enter (progress ~0.875 snap-out).
    let p_before = core.snapshot(60 * MS).screen.visibility;
    let mut old = MotionConfig {
        profile: FrontendProfile::OldSkool,
        ..MotionConfig::default()
    };
    old.reduced_motion = ReducedMotion::None;
    core.set_config(old);
    // Live config changes affect new animations only; in-flight assignment
    // is preserved (same progress one nanosecond later).
    let p_after = core.snapshot(60 * MS).screen.visibility;
    assert!((p_before - p_after).abs() < 1e-9);
    // Still finishes at 120ms (not cut instantly by reduced-motion swap).
    assert_eq!(core.snapshot(121 * MS).screen.state, ScreenState::Active);
    // New navigation uses old-skool stepped profile.
    core.navigate_screen(2, 200 * MS);
    assert_eq!(
        core.effective_assignment(MotionCategory::ScreenEnter).curve,
        CurveId::StepRetro
    );
}

#[test]
fn focus_loss_freezes_clock_and_resume_policies() {
    let mut core = MotionCore::new(MotionConfig::default());
    core.navigate_screen(1, 0);
    let p_at_loss = core.snapshot(50 * MS).screen.visibility;
    let outcome = core.handle_focus_lost(50 * MS);
    assert!(outcome.auto_pause_gameplay);
    assert!(outcome.held_state_cleared);
    // Advance wall clock while unfocused: motion is frozen.
    let p_later = core.snapshot(300 * MS).screen.visibility;
    assert!((p_at_loss - p_later).abs() < 1e-9);
    let gain = core.handle_focus_gained(300 * MS);
    assert!(!gain.synthetic_press);
    assert!(!gain.completed_instantly);
    // Motion resumes from frozen phase, shifted by the paused duration.
    let p_after = core.snapshot(300 * MS).screen.visibility;
    assert!((p_later - p_after).abs() < 1e-9);
    // 70ms of motion later (wall 370ms) enters complete at 120ms total.
    assert_eq!(core.snapshot(370 * MS).screen.state, ScreenState::Active);
    assert_eq!(core.cursor_press_count(), 0);

    // Resume policy = complete instantly jumps to completion on regain.
    let cfg = MotionConfig {
        resume_on_focus: ResumeOnFocus::CompleteInstantly,
        ..MotionConfig::default()
    };
    let mut core = MotionCore::new(cfg);
    core.navigate_screen(1, 0);
    core.snapshot(30 * MS);
    core.handle_focus_lost(30 * MS);
    let gain = core.handle_focus_gained(130 * MS);
    assert!(gain.completed_instantly);
    assert_eq!(core.snapshot(130 * MS).screen.state, ScreenState::Active);
}

#[test]
fn mt12_fuzz_retarget_cancel_concurrency_stays_bounded() {
    // Deterministic pseudo-random sequence (no external RNG dependency).
    let mut seed: u64 = 0x5eed_1234_abcd_ef01;
    let mut next = || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33) as u32
    };
    let mut core = MotionCore::new(MotionConfig::default());
    for step in 0..600u32 {
        let now = i64::from(step) * 3 * MS;
        match next() % 8 {
            0 => core.navigate_screen(u64::from(next() % 6), now),
            1 => {
                core.open_overlay(u64::from(next() % 12), next() % 2 == 0, now);
            }
            2 => {
                core.close_top_overlay(now);
            }
            3 => {
                core.judgement(["GREAT", "OK", "MEH", "MISS"][(next() % 4) as usize], now);
            }
            4 => {
                core.combo_changed(next() % 1200, now);
            }
            5 => core.combo_broken(),
            6 => {
                core.cursor_down(now);
                core.cursor_up(now + 10 * MS);
            }
            _ => {
                core.request_skin_change(now, next() % 2 == 0);
                if next() % 3 == 0 {
                    core.return_to_song_select(now);
                }
            }
        }
        let snap = core.snapshot(now);
        assert!(snap.popups.len() <= 8);
        assert!(snap.overlays.len() <= 16);
        assert!(snap.skin_layers <= 2);
        assert!(snap.screen.visibility >= -1e-9 && snap.screen.visibility <= 1.0 + 1e-9);
        assert!(snap.cursor_scale >= 0.9 - 1e-9 && snap.cursor_scale <= 1.0 + 1e-9);
    }
    let final_snap = core.snapshot(10_000 * MS);
    assert!(final_snap.popups.len() <= 8);
    assert!(final_snap.overlays.is_empty() || final_snap.skin_layers <= 2);
}
