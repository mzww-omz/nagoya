//! # nagoya-client-audio
//!
//! Clock correlation and bounded hitsound scheduling for the nagoya!
//! client.
//!
//! Evidence and design contract: `docs/research/client/audio-timing.md`
//! §2–§5 and `docs/research/client/gameplay-engine.md` §3, §7.
//!
//! Rules implemented here:
//!
//! - **Piecewise correlation, never smoothed.** A new
//!   [`CorrelationSegment`] MUST be started after a seek, pause, rate
//!   change, device change, or detected discontinuity; the mapping never
//!   smooths across segment boundaries and the **latest** segment answers
//!   every query ([PROPOSED] gameplay-engine.md §3.2 rule 3).
//! - **Integer arithmetic only.** Segment math reuses
//!   `nagoya_client_platform::LinearClockMap`, which computes with i128
//!   intermediates and the platform `round_ratio_half_away` helper, so
//!   results are bit-identical on every host and no float enters any
//!   compared or hashed state (gameplay-engine.md §3.1, §8.2).
//! - **Offset sign convention.** A positive Nagoya offset is *subtracted*
//!   from the mapped beatmap time, shifting judgement earlier
//!   ([PROPOSED] audio-timing.md §3, gameplay-engine.md §3.2 rule 4).
//! - **Bounded, deterministic scheduling.** [`SampleFrameScheduler`]
//!   orders due commands by `(due_sample_frame, event_id)`, never blocks,
//!   records lateness instead of hiding it, bounds the queued command
//!   count (overflow returns the command to the caller — never a silent
//!   drop) and bounds the voice count with a documented deterministic
//!   stealing policy that never changes judgement
//!   ([PROPOSED] gameplay-engine.md §7).
//! - **Generation isolation.** Every command carries a session
//!   `generation`; [`SampleFrameScheduler::stop_generation`] removes all
//!   pending and active commands of one generation so a late sound from a
//!   previous attempt cannot leak into a retry (gameplay-engine.md §7,
//!   §10).
//!
//! ## Milestone gap: no audio device backend
//!
//! **There is no real audio device backend in this milestone.** This
//! crate provides only the deterministic, device-independent core: the
//! monotonic↔beatmap correlation ([`ClockCorrelation`]) and the
//! sample-frame hitsound scheduler ([`SampleFrameScheduler`]). WASAPI /
//! CoreAudio / ALSA / PulseAudio / PipeWire stream opening, hardware
//! audio-clock reading, sample decoding (e.g. Symphonia), mixer voice
//! management, and output-latency measurement are all explicitly **not**
//! implemented yet (audio-timing.md §1, §4, §9;
//! implementation-roadmap.md phase 2+). A future backend will consume
//! the commands returned by [`SampleFrameScheduler::due_up_to`] and feed
//! measured audio-clock readings back into [`ClockCorrelation`] as new
//! segments. Until then, nothing in this crate may be presented as
//! verified audio output behavior — all scheduling semantics here are
//! **[PROPOSED]** nagoya design, not observed reference behavior
//! (gameplay-engine.md §7 notes the pinned lazer reference triggers
//! hitsounds from hit-state updates, not from an independent
//! sample-accurate scheduler).

mod correlation;
pub mod engine;
mod scheduler;
pub mod wav;

pub use correlation::{ClockCorrelation, CorrelationSegment};
pub use engine::{
    playback_request, AudioChannel, AudioClock, AudioEngine, AudioError, AudioMixer,
    MixerTelemetry, PlaybackRequest,
};
pub use scheduler::{HitsoundCommand, SampleFrameScheduler, TriggerKind};
pub use wav::{decode_wav, decode_wav_shared, encode_wav_i16, PcmBuffer, WavError, WavLimits};
