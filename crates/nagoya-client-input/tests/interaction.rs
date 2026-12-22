//! IT-01…IT-10 deterministic interaction feedback tests
//! (`docs/research/client/interaction-feedback.md` §6).

use std::collections::VecDeque;

use nagoya_client_input::interaction::*;
use nagoya_client_input::{
    buttons, ClockSource, InputEvent, InputKind, InputQueue, LogicalPosition,
};

fn ev(id: u64, action: UiAction) -> UiEvent {
    UiEvent {
        source_event_id: id,
        timestamp_ns: id as i64 * 1_000_000,
        action,
    }
}

fn kinds(feedback: &[FeedbackEvent]) -> Vec<FeedbackKind> {
    feedback.iter().map(|f| f.kind).collect()
}

#[test]
fn it01_press_release_single_control_activates_once_same_turn() {
    let mut router = InteractionRouter::default();
    router.set_targets([10, 20, 30]);
    let down = router.handle(&ev(1, UiAction::PointerDown { target: 20 }));
    assert_eq!(kinds(&down), vec![FeedbackKind::Press]);
    assert_eq!(down[0].timestamp_ns, 1_000_000);
    assert_eq!(down[0].target, Some(20));
    let up = router.handle(&ev(2, UiAction::PointerUp { target: 20 }));
    assert_eq!(
        kinds(&up),
        vec![FeedbackKind::Release, FeedbackKind::Activate]
    );
    let again = router.handle(&ev(3, UiAction::PointerUp { target: 20 }));
    assert!(again.is_empty());
    assert_eq!(router.focused(), Some(20));
}

#[test]
fn it02_release_outside_cancels_without_activation() {
    let mut router = InteractionRouter::default();
    router.set_targets([1, 2]);
    router.handle(&ev(1, UiAction::PointerDown { target: 1 }));
    let out = router.handle(&ev(2, UiAction::PointerUp { target: 2 }));
    assert_eq!(kinds(&out), vec![FeedbackKind::Cancel]);
    assert_eq!(out[0].target, Some(1));
    assert!(!kinds(&out).contains(&FeedbackKind::Activate));
}

#[test]
fn it03_rapid_1000_navigation_events_no_drops_and_bounded_turns() {
    let mut router = InteractionRouter::new(InteractionConfig {
        max_batch: 64,
        ..InteractionConfig::default()
    });
    router.set_targets(0..100);
    let mut backlog: VecDeque<UiEvent> = (0..1000u64)
        .map(|i| {
            ev(
                i + 1,
                UiAction::KeyNavigate {
                    forward: true,
                    repeat: false,
                },
            )
        })
        .collect();
    let mut total = 0usize;
    while !backlog.is_empty() {
        let (feedback, processed) = router.handle_turn(&mut backlog);
        assert!(processed <= 64);
        total += processed;
        let _ = feedback;
    }
    assert_eq!(total, 1000);
    assert_eq!(router.stats().processed, 1000);
    assert_eq!(router.focused(), Some((1000 % 100) as u64));
    assert!(!router.has_pending());
}

#[test]
fn it04_navigation_at_transition_progress_retargets_without_loss() {
    let mut router = InteractionRouter::default();
    router.set_targets([1, 2, 3, 4, 5]);
    for (i, forward) in [(1u64, true), (2, true), (3, false), (4, true)] {
        router.handle(&ev(
            i,
            UiAction::KeyNavigate {
                forward,
                repeat: false,
            },
        ));
    }
    assert_eq!(router.focused(), Some(3));
}

#[test]
fn it05_focus_loss_cancels_held_key_and_regain_has_no_synthetic_press() {
    let mut router = InteractionRouter::default();
    router.set_targets([7, 8]);
    router.handle(&ev(
        1,
        UiAction::KeyActivate {
            pressed: true,
            repeat: false,
        },
    ));
    assert_eq!(router.pressed(), Some(7));
    let lost = router.handle(&ev(2, UiAction::FocusLost));
    assert!(kinds(&lost).contains(&FeedbackKind::Blur));
    assert!(kinds(&lost).contains(&FeedbackKind::Cancel));
    assert!(router.auto_pause_gameplay());
    assert_eq!(router.pressed(), None);
    assert!(router
        .handle(&ev(3, UiAction::PointerDown { target: 8 }))
        .is_empty());
    let gained = router.handle(&ev(4, UiAction::FocusGained));
    assert_eq!(kinds(&gained), vec![FeedbackKind::Focus]);
    assert_eq!(router.pressed(), None);
    router.clear_auto_pause();
    assert!(!router.auto_pause_gameplay());
}

#[test]
fn it06_key_repeat_filtered_and_never_duplicates_activation() {
    let mut router = InteractionRouter::default();
    router.set_targets([1, 2, 3]);
    let filtered = router.handle(&ev(
        1,
        UiAction::KeyActivate {
            pressed: true,
            repeat: true,
        },
    ));
    assert_eq!(kinds(&filtered), vec![FeedbackKind::RepeatFiltered]);
    assert_eq!(router.stats().repeats_filtered, 1);
    let down = router.handle(&ev(
        2,
        UiAction::KeyActivate {
            pressed: true,
            repeat: false,
        },
    ));
    assert_eq!(kinds(&down), vec![FeedbackKind::Press]);
    let duplicate = router.handle(&ev(
        3,
        UiAction::KeyActivate {
            pressed: true,
            repeat: false,
        },
    ));
    assert!(duplicate.is_empty());
    let up = router.handle(&ev(
        4,
        UiAction::KeyActivate {
            pressed: false,
            repeat: false,
        },
    ));
    assert_eq!(
        kinds(&up),
        vec![FeedbackKind::Release, FeedbackKind::Activate]
    );
    let cfg = InteractionConfig {
        allow_key_repeat: true,
        ..InteractionConfig::default()
    };
    let mut repeats = InteractionRouter::new(cfg);
    repeats.set_targets([1, 2, 3]);
    repeats.handle(&ev(
        1,
        UiAction::KeyNavigate {
            forward: true,
            repeat: false,
        },
    ));
    repeats.handle(&ev(
        2,
        UiAction::KeyNavigate {
            forward: true,
            repeat: true,
        },
    ));
    assert_eq!(repeats.focused(), Some(3));
    assert_eq!(repeats.stats().repeats_filtered, 0);
}

#[test]
fn it07_deferred_action_pending_indicator_and_coalescing() {
    let mut router = InteractionRouter::default();
    let (token, out) = router.defer_action(
        42,
        DeferralBoundary::SongSelect,
        &ev(1, UiAction::KeyCancel),
    );
    assert_eq!(kinds(&out), vec![FeedbackKind::DeferredPending]);
    assert_eq!(out[0].pending, Some(token));
    assert!(router.has_pending());
    let (same, out2) = router.defer_action(
        42,
        DeferralBoundary::SongSelect,
        &ev(2, UiAction::KeyCancel),
    );
    assert_eq!(same, token);
    assert_eq!(kinds(&out2), vec![FeedbackKind::DeferredCoalesced]);
    assert_eq!(router.stats().deferrals_coalesced, 1);
    let none = router.run_boundary(DeferralBoundary::Results, &ev(3, UiAction::KeyCancel));
    assert!(none.is_empty());
    assert!(router.has_pending());
    let accepted = router.run_boundary(DeferralBoundary::SongSelect, &ev(4, UiAction::KeyCancel));
    assert_eq!(kinds(&accepted), vec![FeedbackKind::DeferredAccepted]);
    assert_eq!(accepted[0].pending, Some(token));
    assert!(!router.has_pending());
    let again = router.run_boundary(DeferralBoundary::SongSelect, &ev(5, UiAction::KeyCancel));
    assert!(again.is_empty());
}

#[test]
fn it08_modal_stack_esc_order_inert_background_focus_restore() {
    let mut router = InteractionRouter::default();
    router.set_targets([1, 2, 3, 4]);
    router.handle(&ev(
        1,
        UiAction::KeyNavigate {
            forward: true,
            repeat: false,
        },
    ));
    assert_eq!(router.focused(), Some(2));
    let opened = router.open_modal(100, vec![101, 102], true, &ev(2, UiAction::KeyCancel));
    assert_eq!(router.modal_depth(), 1);
    assert_eq!(router.focused(), Some(101));
    assert_eq!(kinds(&opened), vec![FeedbackKind::Focus]);
    let bg = router.handle(&ev(3, UiAction::PointerDown { target: 1 }));
    assert!(bg.is_empty());
    assert_eq!(router.stats().modal_inert_ignored, 1);
    router.open_modal(200, vec![201], false, &ev(4, UiAction::KeyCancel));
    let blocked = router.handle(&ev(5, UiAction::KeyCancel));
    assert!(blocked.is_empty());
    assert_eq!(router.modal_depth(), 2);

    let mut r2 = InteractionRouter::default();
    r2.set_targets([1, 2, 3]);
    r2.handle(&ev(
        1,
        UiAction::KeyNavigate {
            forward: true,
            repeat: false,
        },
    ));
    r2.open_modal(100, vec![101], true, &ev(2, UiAction::KeyCancel));
    r2.open_modal(200, vec![201], true, &ev(3, UiAction::KeyCancel));
    let closed = r2.handle(&ev(4, UiAction::KeyCancel));
    assert_eq!(r2.modal_depth(), 1);
    assert!(kinds(&closed).contains(&FeedbackKind::Cancel));
    assert!(kinds(&closed).contains(&FeedbackKind::Focus));
    assert_eq!(r2.focused(), Some(101));
    let closed2 = r2.handle(&ev(5, UiAction::KeyCancel));
    assert_eq!(r2.modal_depth(), 0);
    assert_eq!(r2.focused(), Some(2));
    assert!(kinds(&closed2).contains(&FeedbackKind::Focus));
}

#[test]
fn it09_library_filter_rapid_typing_coalesces_deterministically() {
    let mut router = InteractionRouter::default();
    router.set_targets([1]);
    let mut feedback = Vec::new();
    for (i, ch) in "nagoya".chars().enumerate() {
        feedback.extend(router.handle(&ev(
            i as u64 + 1,
            UiAction::TextInput {
                text: ch.to_string(),
            },
        )));
    }
    assert_eq!(router.text_buffer(), "nagoya");
    assert_eq!(feedback.len(), 6);
    assert!(feedback.iter().all(|f| f.kind == FeedbackKind::TextChanged));
    let mut replay = InteractionRouter::default();
    for (i, ch) in "nagoya".chars().enumerate() {
        replay.handle(&ev(
            i as u64 + 1,
            UiAction::TextInput {
                text: ch.to_string(),
            },
        ));
    }
    assert_eq!(replay.text_buffer(), router.text_buffer());
}

#[test]
fn it10_loading_and_error_states_explicit_with_recovery() {
    let mut router = InteractionRouter::default();
    let start = router.begin_loading(
        "scanning library",
        &ev(
            1,
            UiAction::TextInput {
                text: String::new(),
            },
        ),
    );
    assert_eq!(kinds(&start), vec![FeedbackKind::LoadStart]);
    assert_eq!(router.loading(), Some("scanning library"));
    let end = router.end_loading(&ev(
        2,
        UiAction::TextInput {
            text: String::new(),
        },
    ));
    assert_eq!(kinds(&end), vec![FeedbackKind::LoadEnd]);
    assert_eq!(router.loading(), None);
    let err = router.report_error(
        "invalid skin package",
        &ev(
            3,
            UiAction::TextInput {
                text: String::new(),
            },
        ),
    );
    assert_eq!(kinds(&err), vec![FeedbackKind::Error]);
    assert_eq!(router.last_error(), Some("invalid skin package"));
    router.clear_error();
    assert_eq!(router.last_error(), None);
    router.set_targets([5]);
    router.set_disabled(5, true);
    let down = router.handle(&ev(4, UiAction::PointerDown { target: 5 }));
    assert_eq!(down[0].kind, FeedbackKind::Press);
    assert_eq!(down[0].note.as_deref(), Some("disabled"));
    let up = router.handle(&ev(5, UiAction::PointerUp { target: 5 }));
    assert!(up.is_empty());
}

#[test]
fn bounded_input_queue_instrumentation_and_batch_drain() {
    let mut queue = InputQueue::new(4096);
    for i in 0..300u64 {
        let mut e = InputEvent::synthetic(
            i,
            1,
            InputKind::Press,
            i as i64,
            Some(LogicalPosition::from_units(1, 2)),
            buttons::PRIMARY,
        );
        if i % 2 == 0 {
            e.timestamp_source = ClockSource::OsMonotonic;
        }
        queue.try_push(e).unwrap();
    }
    let first = queue.drain_bounded(1000);
    assert_eq!(first.len(), 256);
    let stats = queue.stats();
    assert_eq!(stats.enqueued, 300);
    assert_eq!(stats.drained, 256);
    assert_eq!(stats.peak_len, 300);
    assert_eq!(stats.os_timestamps, 150);
    assert_eq!(stats.synthetic_timestamps, 150);
    assert_eq!(queue.drain_bounded(1000).len(), 44);
    assert_eq!(queue.stats().drain_calls, 2);
}
