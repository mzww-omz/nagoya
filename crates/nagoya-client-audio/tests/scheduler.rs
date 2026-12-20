//! Integration tests for the public scheduler API.
//!
//! All expected orderings, counts, and stats are derived by hand from
//! the documented rules in `docs/research/client/gameplay-engine.md` §7
//! and this crate's docs — never captured from the implementation under
//! test. Fixtures are generated in code.

use nagoya_client_audio::{HitsoundCommand, SampleFrameScheduler, TriggerKind};

fn command(event_id: u64, due_sample_frame: i64, generation: u64) -> HitsoundCommand {
    HitsoundCommand {
        event_id,
        sample_id: 0x5EED + event_id,
        due_sample_frame,
        volume_pm: 800,
        balance_pm: 0,
        rate_ppm: 1_000_000,
        generation,
        trigger_kind: TriggerKind::PlayerHit,
    }
}

fn event_ids(commands: &[HitsoundCommand]) -> Vec<u64> {
    commands.iter().map(|c| c.event_id).collect()
}

#[test]
fn equal_due_frames_are_ordered_by_event_id() {
    let mut s = SampleFrameScheduler::new(16, 8);
    // Same due frame, scheduled in reverse event_id order.
    for event_id in (1..=5).rev() {
        s.schedule(command(event_id, 1000, 1)).unwrap();
    }
    // Canonical order: (due_sample_frame, event_id) — here purely by
    // event_id since all due frames are equal.
    assert_eq!(event_ids(&s.due_up_to(1000)), vec![1, 2, 3, 4, 5]);
}

#[test]
fn mixed_trigger_kinds_dispatch_in_canonical_order() {
    let mut s = SampleFrameScheduler::new(16, 8);
    let kinds = [
        TriggerKind::LoopStart,
        TriggerKind::PlayerHit,
        TriggerKind::TimeDriven,
        TriggerKind::LoopStop,
    ];
    for (i, kind) in kinds.iter().enumerate() {
        let mut c = command(i as u64, 100 * i as i64, 1);
        c.trigger_kind = *kind;
        s.schedule(c).unwrap();
    }
    let due = s.due_up_to(1000);
    assert_eq!(event_ids(&due), vec![0, 1, 2, 3]);
    assert_eq!(
        due.iter().map(|c| c.trigger_kind).collect::<Vec<_>>(),
        vec![
            TriggerKind::LoopStart,
            TriggerKind::PlayerHit,
            TriggerKind::TimeDriven,
            TriggerKind::LoopStop,
        ]
    );
}

#[test]
fn lateness_stats_follow_the_documented_definition() {
    let mut s = SampleFrameScheduler::new(16, 8);
    s.schedule(command(1, 100, 1)).unwrap();
    s.schedule(command(2, 200, 1)).unwrap();
    s.schedule(command(3, 300, 1)).unwrap();

    // Dispatch everything 50 frames after the last due frame:
    // lateness 250, 150, 50 respectively — all late.
    let due = s.due_up_to(350);
    assert_eq!(event_ids(&due), vec![1, 2, 3]);
    assert_eq!(s.total_late_commands(), 3);
    assert_eq!(s.max_lateness_frames(), 250);

    // Partitioning the due_up_to calls differently must not change the
    // dispatched set or order (frame-rate independence of scheduling).
    let mut s2 = SampleFrameScheduler::new(16, 8);
    for id in 1..=3 {
        s2.schedule(command(id, id as i64 * 100, 1)).unwrap();
    }
    let mut out = Vec::new();
    out.extend(s2.due_up_to(100));
    out.extend(s2.due_up_to(200));
    out.extend(s2.due_up_to(350));
    assert_eq!(event_ids(&out), vec![1, 2, 3]);
    // Same commands, but now only command 3 is late (by 50).
    assert_eq!(s2.total_late_commands(), 1);
    assert_eq!(s2.max_lateness_frames(), 50);
}

#[test]
fn queue_overflow_returns_the_command_unchanged() {
    let mut s = SampleFrameScheduler::new(1, 8);
    s.schedule(command(1, 0, 1)).unwrap();
    let rejected = s.schedule(command(2, 0, 1)).unwrap_err();
    assert_eq!(rejected, command(2, 0, 1));
    assert_eq!(event_ids(&s.due_up_to(0)), vec![1]);
}

#[test]
fn voice_bound_and_stealing_are_deterministic_across_runs() {
    let run = || {
        let mut s = SampleFrameScheduler::new(64, 3);
        // 6 commands, generations cycling 1..=3, all due on frame 0.
        for event_id in 1..=6 {
            s.schedule(command(event_id, 0, (event_id - 1) % 3 + 1))
                .unwrap();
        }
        let due = s.due_up_to(0);
        let voices_after_dispatch = s.active_voices();
        // Stealing is observable through stop_generation counts: with
        // FIFO stealing of the longest-active voice, dispatch order
        // 1..6 on a 3-voice pool leaves voices held by commands 4, 5, 6
        // (generations 1, 2, 3 respectively).
        let stopped_g1 = s.stop_generation(1);
        let stopped_g2 = s.stop_generation(2);
        let stopped_g3 = s.stop_generation(3);
        (
            event_ids(&due),
            voices_after_dispatch,
            stopped_g1,
            stopped_g2,
            stopped_g3,
            s.active_voices(),
        )
    };
    let first = run();
    let second = run();
    assert_eq!(first, second);
    // Hand-derived expectation: pool of 3, dispatch order 1..6, FIFO
    // steal → final voices are commands 4 (gen 1), 5 (gen 2), 6 (gen 3).
    assert_eq!(first.0, vec![1, 2, 3, 4, 5, 6]);
    assert_eq!(first.1, 3);
    assert_eq!((first.2, first.3, first.4), (1, 1, 1));
    assert_eq!(first.5, 0);
}

#[test]
fn stop_generation_isolates_generations() {
    let mut s = SampleFrameScheduler::new(16, 8);
    s.schedule(command(1, 0, 1)).unwrap();
    s.schedule(command(2, 0, 2)).unwrap();
    s.schedule(command(3, 500, 2)).unwrap();
    s.schedule(command(4, 0, 3)).unwrap();

    assert_eq!(event_ids(&s.due_up_to(0)), vec![1, 2, 4]);
    // Generation 2 has one active voice (cmd 2) and one pending (cmd 3).
    assert_eq!(s.stop_generation(2), 2);
    // Other generations untouched.
    assert_eq!(event_ids(&s.due_up_to(500)), Vec::<u64>::new());
    assert_eq!(s.stop_generation(1), 1);
    assert_eq!(s.stop_generation(3), 1);
    assert_eq!(s.active_voices(), 0);
}

#[test]
fn identical_command_sequences_produce_identical_due_output() {
    // Deterministic in-code fixture: an LCG-driven command sequence.
    let fixture = || {
        let mut state = 0xDEAD_BEEF_CAFE_F00Du64;
        let mut next = move || {
            state = state
                .wrapping_mul(2862933555777941757)
                .wrapping_add(3037000493);
            state >> 33
        };
        (0..300)
            .map(|i| HitsoundCommand {
                event_id: i,
                sample_id: next() % 16,
                due_sample_frame: (next() % 128) as i64 * 8,
                volume_pm: 1000,
                balance_pm: 0,
                rate_ppm: 1_000_000,
                generation: next() % 4,
                trigger_kind: match next() % 4 {
                    0 => TriggerKind::PlayerHit,
                    1 => TriggerKind::TimeDriven,
                    2 => TriggerKind::LoopStart,
                    _ => TriggerKind::LoopStop,
                },
            })
            .collect::<Vec<_>>()
    };

    let run = || {
        let mut s = SampleFrameScheduler::new(1024, 16);
        for c in fixture() {
            s.schedule(c).unwrap();
        }
        let mut out = Vec::new();
        // Deliberately awkward partition of the frame axis.
        for frame in [7, 64, 64, 500, 1024, 4096] {
            out.extend(s.due_up_to(frame));
        }
        (
            out,
            s.total_late_commands(),
            s.max_lateness_frames(),
            s.active_voices(),
        )
    };

    let a = run();
    let b = run();
    assert_eq!(a, b);
    // Every command was due by frame 1024 (max due = 127*8 = 1016).
    assert_eq!(a.0.len(), 300);
}
