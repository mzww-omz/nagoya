//! Bounded, deterministic hitsound scheduling against the audio
//! sample-frame clock.
//!
//! Implements the scheduling rules of
//! `docs/research/client/gameplay-engine.md` §7. All semantics here are
//! **[PROPOSED]** nagoya design: the pinned lazer reference triggers
//! hitsounds from hit-state updates rather than an independent
//! sample-accurate scheduler, so nothing here is observed reference
//! behavior.

/// Why a hitsound command was issued.
///
/// [PROPOSED] gameplay-engine.md §7 scheduling classes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TriggerKind {
    /// Player-triggered hit: play as soon as possible after the
    /// judgement; do not delay it until the object's original timestamp.
    PlayerHit,
    /// Time-driven tick/repeat/tail: scheduled against the audio
    /// sample-frame clock with bounded lookahead; if late, play
    /// immediately and record lateness.
    TimeDriven,
    /// Explicit start of a looping sample (slider slide/whistle,
    /// spinner), tied to the object and session generation.
    LoopStart,
    /// Explicit stop of a looping sample.
    LoopStop,
}

/// A single hitsound request scheduled against the audio sample-frame
/// clock.
///
/// Carries every field gameplay-engine.md §7 requires: `event_id`,
/// `sample_id`, `due_sample_frame`, `volume`, `balance`, `rate`,
/// `generation`, and `trigger_kind`. All fields are integers so commands
/// can be compared, ordered, and hashed deterministically; no float
/// enters scheduled state (gameplay-engine.md §8.2).
///
/// Field ranges (e.g. `volume_pm`/`balance_pm` in per-mille, `rate_ppm`
/// positive) are **not** validated by the scheduler: validation belongs
/// to the caller and the future audio backend ([PROPOSED]). The
/// scheduler's only rejection is queue overflow, which returns the
/// command to the caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HitsoundCommand {
    /// Unique command identifier; the tie-break key for equal due frames.
    pub event_id: u64,
    /// Content hash prefix or registry id of the sample to play.
    pub sample_id: u64,
    /// Audio sample-frame clock position at which the command is due.
    pub due_sample_frame: i64,
    /// Volume in per-mille (1000 = full, 0 = silent).
    pub volume_pm: i32,
    /// Balance in per-mille.
    pub balance_pm: i32,
    /// Playback rate in parts-per-million (1_000_000 = 1.0×).
    pub rate_ppm: i32,
    /// Session generation; commands of a stopped generation are removed
    /// by [`SampleFrameScheduler::stop_generation`].
    pub generation: u64,
    /// What triggered the command.
    pub trigger_kind: TriggerKind,
}

/// A voice slot held by a dispatched command.
///
/// `HitsoundCommand` carries no sample duration in this milestone, so
/// voice lifetime cannot be tied to sample completion: a dispatched
/// command holds its voice until it is stolen (pool full) or until its
/// generation is stopped. Callers must call
/// [`SampleFrameScheduler::stop_generation`] at session boundaries
/// (pause/retry/quit/fail) per gameplay-engine.md §7 and §10.
#[derive(Debug, Clone, Copy)]
struct ActiveVoice {
    generation: u64,
}

/// Bounded sample-frame scheduler for hitsound commands.
///
/// [PROPOSED] gameplay-engine.md §7. Deterministic and non-blocking:
/// identical command sequences always produce identical due output,
/// regardless of how `due_up_to` calls are partitioned.
///
/// - **Ordering.** [`due_up_to`](SampleFrameScheduler::due_up_to)
///   returns due commands sorted by `(due_sample_frame, event_id)` —
///   the canonical order. `event_id` breaks ties between commands due on
///   the same frame.
/// - **Lateness.** Lateness of a dispatched command is
///   `frame - due_sample_frame` (always >= 0 because only commands due
///   at or before `frame` are dispatched). A command with lateness > 0
///   is *late*: it is played immediately and counted in
///   [`total_late_commands`](SampleFrameScheduler::total_late_commands);
///   the worst observed lateness is kept in
///   [`max_lateness_frames`](SampleFrameScheduler::max_lateness_frames).
///   Lateness is recorded, never hidden, and never changes judgement.
/// - **Queue bound.** At most `max_queued` commands are pending;
///   [`schedule`](SampleFrameScheduler::schedule) on a full queue
///   returns the command to the caller (`Err(cmd)`) — never a silent
///   drop. `max_queued == 0` is a valid configuration that rejects
///   every command.
/// - **Voice bound and stealing policy.** At most `max_voices`
///   commands hold a voice. When a due command is dispatched and the
///   pool is full, the **longest-active voice is stolen** (FIFO by
///   claim order): the stolen command's sound is cut and the new
///   command takes its slot. This policy is deterministic (a pure
///   function of the dispatch sequence), never changes judgement, and
///   is observable through [`stop_generation`](SampleFrameScheduler::stop_generation)
///   counts. [PROPOSED] A future milestone may refine the policy (e.g.
///   priority by trigger kind); any refinement must remain deterministic
///   and must not affect gameplay.
/// - **Generation isolation.** [`stop_generation`](SampleFrameScheduler::stop_generation)
///   removes all pending *and* active commands of one generation,
///   freeing their voice slots, and returns the number removed. The
///   scheduler does not remember stopped generations: callers must not
///   schedule stale-generation commands (the gameplay session rejects
///   them upstream).
pub struct SampleFrameScheduler {
    max_queued: usize,
    max_voices: u32,
    /// Pending commands, bounded by `max_queued`.
    pending: Vec<HitsoundCommand>,
    /// Active voices in claim order (front = longest-active), bounded by
    /// `max_voices`.
    active: Vec<ActiveVoice>,
    total_late_commands: u64,
    max_lateness_frames: i64,
}

impl SampleFrameScheduler {
    /// Creates a scheduler with the given queue and voice bounds.
    ///
    /// # Panics
    ///
    /// Panics if `max_voices == 0`: a scheduler that can never hold a
    /// voice cannot dispatch anything meaningfully. `max_queued == 0`
    /// is allowed and makes every [`schedule`](Self::schedule) call
    /// overflow.
    pub fn new(max_queued: usize, max_voices: u32) -> Self {
        assert!(max_voices > 0, "max_voices must be at least 1");
        Self {
            max_queued,
            max_voices,
            pending: Vec::new(),
            active: Vec::new(),
            total_late_commands: 0,
            max_lateness_frames: 0,
        }
    }

    /// Queues a command. Returns `Err(cmd)` with the command unchanged
    /// when the pending queue is full (`max_queued` bound); the command
    /// is never silently dropped.
    pub fn schedule(&mut self, cmd: HitsoundCommand) -> Result<(), HitsoundCommand> {
        if self.pending.len() >= self.max_queued {
            return Err(cmd);
        }
        self.pending.push(cmd);
        Ok(())
    }

    /// Removes and returns every pending command due at or before
    /// `frame`, in canonical `(due_sample_frame, event_id)` order,
    /// recording lateness for each and claiming a voice for each
    /// (stealing the longest-active voice when the pool is full).
    ///
    /// Never blocks. Calling it again with the same or a smaller frame
    /// returns an empty vector (previously returned commands are drained).
    pub fn due_up_to(&mut self, frame: i64) -> Vec<HitsoundCommand> {
        let (mut due, keep): (Vec<HitsoundCommand>, Vec<HitsoundCommand>) = self
            .pending
            .drain(..)
            .partition(|c| c.due_sample_frame <= frame);
        self.pending = keep;

        // Canonical order: (due_sample_frame, event_id). `sort_by_key`
        // is stable, so commands equal on both keys keep their
        // insertion order — still deterministic for a given sequence.
        due.sort_by_key(|c| (c.due_sample_frame, c.event_id));

        for cmd in &due {
            // >= 0 because only commands with due_sample_frame <= frame
            // were partitioned into `due`.
            let lateness = frame - cmd.due_sample_frame;
            if lateness > 0 {
                self.total_late_commands = self.total_late_commands.saturating_add(1);
            }
            if lateness > self.max_lateness_frames {
                self.max_lateness_frames = lateness;
            }
            self.claim_voice(cmd.generation);
        }
        due
    }

    /// Removes all pending and active commands of `generation`, freeing
    /// their voice slots, and returns the number of commands removed.
    ///
    /// Commands of other generations are untouched (generation
    /// isolation). Returns 0 when nothing matches.
    pub fn stop_generation(&mut self, generation: u64) -> usize {
        let pending_before = self.pending.len();
        self.pending.retain(|c| c.generation != generation);
        let active_before = self.active.len();
        self.active.retain(|v| v.generation != generation);
        (pending_before - self.pending.len()) + (active_before - self.active.len())
    }

    /// Number of commands currently holding a voice (<= `max_voices`).
    pub fn active_voices(&self) -> u32 {
        self.active.len() as u32
    }

    /// Total number of dispatched commands whose lateness was > 0.
    pub fn total_late_commands(&self) -> u64 {
        self.total_late_commands
    }

    /// Worst observed lateness in sample frames (0 if no command has
    /// been dispatched late).
    pub fn max_lateness_frames(&self) -> i64 {
        self.max_lateness_frames
    }

    /// Claims a voice for a dispatched command, stealing the
    /// longest-active voice (front of the claim-ordered list) when the
    /// pool is full. Deterministic: a pure function of the dispatch
    /// sequence.
    fn claim_voice(&mut self, generation: u64) {
        if self.active.len() < self.max_voices as usize {
            self.active.push(ActiveVoice { generation });
        } else {
            self.active.remove(0);
            self.active.push(ActiveVoice { generation });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd(event_id: u64, due_sample_frame: i64, generation: u64) -> HitsoundCommand {
        HitsoundCommand {
            event_id,
            sample_id: 0xAB00 + event_id,
            due_sample_frame,
            volume_pm: 1000,
            balance_pm: 0,
            rate_ppm: 1_000_000,
            generation,
            trigger_kind: TriggerKind::PlayerHit,
        }
    }

    fn ids(commands: &[HitsoundCommand]) -> Vec<u64> {
        commands.iter().map(|c| c.event_id).collect()
    }

    #[test]
    fn due_commands_are_ordered_by_due_frame_then_event_id() {
        let mut s = SampleFrameScheduler::new(8, 4);
        // Scheduled out of order on purpose.
        s.schedule(cmd(3, 200, 1)).unwrap();
        s.schedule(cmd(1, 100, 1)).unwrap();
        s.schedule(cmd(2, 100, 1)).unwrap();
        s.schedule(cmd(4, 50, 1)).unwrap();

        // Equal due frames (100) are ordered by event_id; overall order
        // is by due frame first. Expected values derived from the
        // documented sort rule, not from the implementation.
        assert_eq!(ids(&s.due_up_to(200)), vec![4, 1, 2, 3]);
        // Drained: a second call returns nothing.
        assert!(s.due_up_to(200).is_empty());
    }

    #[test]
    fn due_up_to_boundary_is_inclusive_and_on_time_is_not_late() {
        let mut s = SampleFrameScheduler::new(4, 4);
        s.schedule(cmd(1, 100, 1)).unwrap();
        s.schedule(cmd(2, 101, 1)).unwrap();

        // frame == due frame: included, lateness 0, not counted late.
        let due = s.due_up_to(100);
        assert_eq!(ids(&due), vec![1]);
        assert_eq!(s.total_late_commands(), 0);
        assert_eq!(s.max_lateness_frames(), 0);

        // frame just below a due frame: not yet due.
        assert!(s.due_up_to(100).is_empty());
        let due = s.due_up_to(101);
        assert_eq!(ids(&due), vec![2]);
        assert_eq!(s.total_late_commands(), 0);
    }

    #[test]
    fn lateness_is_recorded_not_hidden() {
        let mut s = SampleFrameScheduler::new(4, 4);
        s.schedule(cmd(1, 100, 1)).unwrap();
        s.schedule(cmd(2, 90, 1)).unwrap();

        // Dispatched 7 and 20 frames late respectively.
        let due = s.due_up_to(110);
        assert_eq!(ids(&due), vec![2, 1]); // canonical order by due frame
        assert_eq!(s.total_late_commands(), 2);
        assert_eq!(s.max_lateness_frames(), 20);

        // An on-time command afterwards does not reset the stats.
        s.schedule(cmd(3, 500, 1)).unwrap();
        s.due_up_to(500);
        assert_eq!(s.total_late_commands(), 2);
        assert_eq!(s.max_lateness_frames(), 20);
    }

    #[test]
    fn queue_overflow_returns_the_command() {
        let mut s = SampleFrameScheduler::new(2, 4);
        s.schedule(cmd(1, 0, 1)).unwrap();
        s.schedule(cmd(2, 0, 1)).unwrap();
        // Third command overflows: returned unchanged, never dropped.
        let rejected = s.schedule(cmd(3, 0, 1)).unwrap_err();
        assert_eq!(rejected, cmd(3, 0, 1));
        // The queue still holds the first two.
        assert_eq!(ids(&s.due_up_to(0)), vec![1, 2]);
        // After draining, scheduling works again.
        s.schedule(cmd(4, 0, 1)).unwrap();
        assert_eq!(ids(&s.due_up_to(0)), vec![4]);
    }

    #[test]
    fn zero_queue_bound_rejects_everything() {
        let mut s = SampleFrameScheduler::new(0, 4);
        assert_eq!(s.schedule(cmd(1, 0, 1)).unwrap_err(), cmd(1, 0, 1));
        assert!(s.due_up_to(100).is_empty());
    }

    #[test]
    fn voice_bound_holds_and_stealing_is_deterministic() {
        // max_voices = 2. Dispatch order A(gen 1), B(gen 1), C(gen 2).
        // A claims, B claims, C steals the longest-active voice (A).
        let mut s = SampleFrameScheduler::new(8, 2);
        s.schedule(cmd(1, 0, 1)).unwrap(); // A
        s.schedule(cmd(2, 0, 1)).unwrap(); // B
        s.schedule(cmd(3, 0, 2)).unwrap(); // C
        let due = s.due_up_to(0);
        assert_eq!(ids(&due), vec![1, 2, 3]);
        assert_eq!(s.active_voices(), 2);

        // A was stolen, so stopping generation 1 removes only B's voice.
        assert_eq!(s.stop_generation(1), 1);
        assert_eq!(s.active_voices(), 1);
        // Stopping generation 2 removes C's voice.
        assert_eq!(s.stop_generation(2), 1);
        assert_eq!(s.active_voices(), 0);
    }

    #[test]
    fn stealing_victim_is_the_longest_active_voice() {
        // max_voices = 1: every new dispatch steals the previous voice.
        let mut s = SampleFrameScheduler::new(8, 1);
        for event_id in 1..=4 {
            s.schedule(cmd(event_id, 0, event_id)).unwrap();
        }
        s.due_up_to(0);
        assert_eq!(s.active_voices(), 1);
        // Only the last dispatched command (event_id 4, generation 4)
        // still holds the single voice; generations 1..3 were stolen.
        assert_eq!(s.stop_generation(1), 0);
        assert_eq!(s.stop_generation(2), 0);
        assert_eq!(s.stop_generation(3), 0);
        assert_eq!(s.stop_generation(4), 1);
        assert_eq!(s.active_voices(), 0);
    }

    #[test]
    fn stop_generation_isolates_generations() {
        let mut s = SampleFrameScheduler::new(8, 4);
        s.schedule(cmd(1, 0, 1)).unwrap();
        s.schedule(cmd(2, 0, 2)).unwrap();
        s.schedule(cmd(3, 10, 2)).unwrap(); // pending, not yet due
        s.schedule(cmd(4, 0, 3)).unwrap();

        // Dispatch frame 0: commands 1, 2, 4 claim voices.
        assert_eq!(ids(&s.due_up_to(0)), vec![1, 2, 4]);
        assert_eq!(s.active_voices(), 3);

        // Stopping generation 2 removes its active voice (cmd 2) and its
        // still-pending command (cmd 3): 2 removed, others untouched.
        assert_eq!(s.stop_generation(2), 2);
        assert_eq!(s.active_voices(), 2);
        assert_eq!(ids(&s.due_up_to(10)), Vec::<u64>::new()); // cmd 3 gone
        assert_eq!(s.stop_generation(99), 0); // no match
                                              // Generations 1 and 3 are unaffected.
        assert_eq!(s.stop_generation(1), 1);
        assert_eq!(s.stop_generation(3), 1);
        assert_eq!(s.active_voices(), 0);
    }

    #[test]
    fn stop_generation_before_dispatch_removes_pending_only() {
        let mut s = SampleFrameScheduler::new(8, 4);
        s.schedule(cmd(1, 0, 5)).unwrap();
        s.schedule(cmd(2, 0, 6)).unwrap();
        assert_eq!(s.stop_generation(5), 1);
        assert_eq!(s.active_voices(), 0); // nothing was dispatched
        assert_eq!(ids(&s.due_up_to(0)), vec![2]);
    }

    #[test]
    #[should_panic(expected = "max_voices must be at least 1")]
    fn zero_voice_bound_is_rejected() {
        let _ = SampleFrameScheduler::new(4, 0);
    }

    /// Deterministic pseudo-random command sequence (LCG), generated in
    /// code so the fixture is reproducible and independent of the
    /// implementation under test.
    fn fixture_commands(count: u64) -> Vec<HitsoundCommand> {
        let mut state = 0x1234_5678_9ABC_DEF0u64;
        let mut next = || {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            state >> 33
        };
        (0..count)
            .map(|i| HitsoundCommand {
                event_id: i,
                sample_id: next() % 8,
                due_sample_frame: (next() % 64) as i64 * 10 - 100,
                volume_pm: 1000,
                balance_pm: 0,
                rate_ppm: 1_000_000,
                generation: next() % 3,
                trigger_kind: match next() % 4 {
                    0 => TriggerKind::PlayerHit,
                    1 => TriggerKind::TimeDriven,
                    2 => TriggerKind::LoopStart,
                    _ => TriggerKind::LoopStop,
                },
            })
            .collect()
    }

    #[test]
    fn same_command_sequence_twice_produces_identical_output() {
        let run = || {
            let mut s = SampleFrameScheduler::new(512, 8);
            for c in fixture_commands(200) {
                // Large queue: nothing overflows.
                s.schedule(c).unwrap();
            }
            let mut out = Vec::new();
            for frame in [0, 100, 250, 500, 1000] {
                out.extend(s.due_up_to(frame));
            }
            (
                out,
                s.active_voices(),
                s.total_late_commands(),
                s.max_lateness_frames(),
                s.stop_generation(0),
                s.stop_generation(1),
                s.stop_generation(2),
            )
        };
        assert_eq!(run(), run());
    }
}
