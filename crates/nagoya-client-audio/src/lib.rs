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
//! ## Output backend status (Phase E)
//!
//! [`engine::AudioEngine`] opens the default cpal output stream and mixes
//! decoded WAV audio through a bounded deterministic [`engine::AudioMixer`]
//! with an explicit sample-frame [`engine::AudioClock`], configurable
//! latency compensation, skin-supplied sample playback, looped voices,
//! channel-group gains and telemetry. Device failure is reported as an
//! explicit [`engine::AudioError`] so gameplay can run in a visibly
//! degraded silent mode.
//!
//! Documented limitations: WAV PCM (8/16/24/32-bit and float32) is decoded;
//! MP3/OGG files are probed by the skin catalog but not decoded in this
//! build; the cpal callback takes a short mutex on mixer state (no decode
//! or I/O in the callback, but not hard real-time lock-free); hardware
//! latency is not measured — [`engine::AudioClock::estimated_buffer_latency_ns`]
//! is derived from callback buffer size only.

mod correlation;
pub mod engine;
mod scheduler;
pub mod wav;

pub use correlation::{ClockCorrelation, CorrelationSegment};
pub use engine::{
    playback_request, playback_request_at, AudioChannel, AudioClock, AudioEngine, AudioError,
    AudioMixer, MixerTelemetry, PlaybackRequest,
};
pub use scheduler::{HitsoundCommand, SampleFrameScheduler, TriggerKind};
pub use wav::{decode_wav, decode_wav_shared, encode_wav_i16, PcmBuffer, WavError, WavLimits};
