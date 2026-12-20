//! Deterministic playback and verification of [`NativeReplay`]s.
//!
//! Evidence: `docs/research/client/gameplay-engine.md` §8.2 ("playback feeds
//! the same `submit_input` and session-control path as live play; it does not
//! directly force judgement results") and §8.4 (determinism contract:
//! repeated playback must produce identical judgements, combo, score,
//! outcome and canonical event-log hash regardless of render/advance
//! partitioning).
//!
//! ## Playback procedure (canonical, [PROPOSED])
//!
//! [`NativeReplay::playback`] re-simulates the recording on a fresh
//! [`Session`] built from the caller-supplied playable beatmap and clock map:
//!
//! 1. Every recorded input is submitted in recorded order via
//!    [`Session::submit_input`] while the session is still `Ready`.
//!    Submission only enqueues; each event is *applied* at its own mapped
//!    beatmap time when [`Session::advance_to`] drains the queue, exactly
//!    like live play. Submitting upfront (rather than interleaved with
//!    controls) also reproduces recordings where a device-timestamped input
//!    was accepted just before a pause but carries a later beatmap time.
//! 2. Every recorded control is applied in recorded order: the session is
//!    advanced to the control's recorded beatmap timestamp and the control
//!    is issued through [`Session::control`] — the same path as live play.
//!    While paused, `advance_to` is a no-op, so a `Resume` takes effect at
//!    the frozen logical time, exactly as it did live.
//! 3. The session is advanced once to a target past every input/control
//!    time and past every circle's auto-miss expiry
//!    (`max circle time + meh window + 1 ns`), so an honest recording always
//!    reaches its terminal state. Because the gameplay log is
//!    partition-invariant (§8.4), this single jump emits exactly the events
//!    the recorded session emitted under its own advance partitioning.
//! 4. If the trace left the session non-terminal (e.g. it ends while
//!    paused — only possible for divergent/tampered traces), the session is
//!    retired with a `Quit` control so that a summary always exists.
//!
//! Inputs or controls the fresh session rejects (stale generation,
//! out-of-order timestamps, invalid state) are **skipped**, never applied by
//! force; such divergence makes [`NativeReplay::verify`] return `false`
//! because the recomputed canonical hash differs from the recorded one.
//! Playback never writes judgement results directly (§8.2).
//!
//! ## Known limitations (documented gaps)
//!
//! - The session input-queue capacity of the original live session is not
//!   stored in the format; playback sizes the queue to the recorded input
//!   count so playback itself cannot overflow. A recording whose live
//!   outcome was `Invalid` due to queue overflow therefore does not
//!   reproduce bit-exactly.
//! - A replay covers a single session generation. A retry chain is recorded
//!   as separate replays (one per generation); inputs tagged with a
//!   different generation than [`NativeReplay::generation`] are rejected by
//!   the fresh session and skipped.

use std::sync::Arc;

use nagoya_client_gameplay::{PlayableBeatmap, Session, SessionControl, SessionSummary};
use nagoya_client_platform::ClockMap;

use crate::codec::NativeReplay;

impl NativeReplay {
    /// Re-simulates this recording on a fresh [`Session`] built from
    /// `playable` and `clock`, and returns the resulting summary.
    ///
    /// The procedure is the canonical one documented in the module docs:
    /// inputs are submitted in recorded order through
    /// [`Session::submit_input`], controls are applied in recorded order
    /// through [`Session::control`] after advancing to their recorded
    /// beatmap timestamps, and the session is finally advanced past every
    /// event time and every auto-miss expiry. No judgement result is ever
    /// forced (gameplay-engine.md §8.2); judgement happens exactly as in
    /// live play.
    ///
    /// The caller must supply the same playable beatmap and [`ClockMap`] the
    /// recording was made with: input timestamps are in the monotonic domain
    /// and are mapped through `clock` at playback. `playback` itself does not
    /// compare identities — [`NativeReplay::verify`] does that through the
    /// canonical hash, which covers the playable beatmap hash, the profile,
    /// the generation and the full event log.
    ///
    /// Events the fresh session rejects are skipped (see module docs); the
    /// returned summary then diverges from [`NativeReplay::summary`] and
    /// [`NativeReplay::verify`] returns `false`.
    pub fn playback(&self, playable: PlayableBeatmap, clock: Arc<dyn ClockMap>) -> SessionSummary {
        // Mapped beatmap times of the recorded inputs under this clock.
        let input_times: Vec<i64> = self
            .inputs
            .iter()
            .map(|ev| clock.to_beatmap_ns(ev.timestamp_ns))
            .collect();
        // One nanosecond past the latest auto-miss expiry: advancing to this
        // target judges every circle (hit or auto-miss).
        let map_end = playable
            .circles
            .iter()
            .map(|c| c.time_ns)
            .max()
            .map(|t| t.saturating_add(playable.windows.meh_ns).saturating_add(1));
        // Queue sized to the recording so playback itself can never overflow
        // (documented gap: the live queue capacity is not stored).
        let capacity = self.inputs.len().max(1);
        let mut session = Session::new(playable, clock, self.generation, capacity);

        // 1. Submit every input in recorded order (submission only enqueues;
        //    application happens at each event's own mapped beatmap time).
        for ev in &self.inputs {
            // Rejected events are skipped, never forced; verify() reports the
            // divergence through the canonical hash (module docs).
            let _ = session.submit_input(ev);
        }

        // 2. Apply controls in recorded order at their recorded beatmap times.
        let mut last_control_ns = i64::MIN;
        for &(time_ns, control) in &self.controls {
            session.advance_to(time_ns);
            let _ = session.control(control);
            if time_ns > last_control_ns {
                last_control_ns = time_ns;
            }
        }

        // 3. Final advance: past every input/control time and every auto-miss
        //    expiry, so an honest recording reaches its terminal state.
        let mut target = last_control_ns;
        for &t in &input_times {
            if t > target {
                target = t;
            }
        }
        if let Some(end) = map_end {
            if end > target {
                target = end;
            }
        }
        session.advance_to(target);

        // 4. Fallback for divergent traces that end non-terminal (e.g. while
        //    paused): retire with Quit so a summary always exists. From any
        //    non-terminal state (Ready/Playing/Paused) Quit is accepted and
        //    terminal, so the summary below always exists.
        if session.summary().is_none() {
            let _ = session.control(SessionControl::Quit);
        }
        session
            .summary()
            .expect("session is terminal after the quit fallback")
    }

    /// Verifies this recording: re-simulates it via [`NativeReplay::playback`]
    /// and compares the recomputed canonical hash against
    /// [`NativeReplay::expected_canonical_hash`].
    ///
    /// Returns `true` only when playback reproduces the recorded canonical
    /// hash exactly. The canonical hash covers the playable beatmap hash,
    /// the judgement profile, the generation, every canonical event in order
    /// and all summary fields, so any tampering with the input/control trace
    /// (or playback against a different beatmap, profile or clock map)
    /// makes verification fail. Verification never forces judgement results:
    /// it re-runs the same submission path as live play (gameplay-engine.md
    /// §8.2/§8.4).
    pub fn verify(&self, playable: PlayableBeatmap, clock: Arc<dyn ClockMap>) -> bool {
        self.playback(playable, clock).canonical_hash == self.expected_canonical_hash
    }
}
