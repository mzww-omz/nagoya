//! cpal output backend, deterministic mixer and audio clock.
//!
//! This module is the real audio device path layered over the existing
//! deterministic [`crate::correlation::ClockCorrelation`] and
//! [`crate::scheduler::SampleFrameScheduler`]. It provides:
//!
//! - a **clock**: `frames_rendered / output_sample_rate` exposed as an
//!   explicit monotonic audio clock (`AudioClock`), separate from visual
//!   presentation time;
//! - a bounded **mixer** (fixed voice and scheduling capacities, linear
//!   resampling, looped voices, per-group volume, deterministic FIFO voice
//!   stealing);
//! - **explicit latency compensation** (`set_latency_compensation_ns`)
//!   applied only when producing compensated gameplay alignment time;
//! - **graceful device failure**: `AudioEngine::start` returns an error
//!   while visual/input gameplay continues (honest degraded state);
//! - **telemetry**: frames rendered, voices started/stolen, scheduled
//!   drops, stream errors, buffer size and sample rate.
//!
//! Hardware output latency is **not measured** here; `estimated_output_latency_ns`
//! is derived from the callback buffer size and must not be presented as a
//! measured hardware latency. RT-safety limitation: the callback takes a
//! short mutex on the mixer state; no decoding or I/O runs in the callback.

use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SizedSample};

use crate::wav::{decode_wav, PcmBuffer, WavError, WavLimits};

/// Logical mix group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AudioChannel {
    /// Music/beatmap track (affected by music volume, stoppable).
    Music,
    /// Sound effects/hitsounds (affected by effects volume).
    Sfx,
}

/// Audio backend errors.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AudioError {
    /// No default output device is available.
    #[error("no audio output device: {0}")]
    NoDevice(String),
    /// The output device configuration is unsupported.
    #[error("unsupported output configuration: {0}")]
    UnsupportedConfig(String),
    /// Stream construction failed.
    #[error("audio stream build failed: {0}")]
    BuildStream(String),
    /// Stream start failed.
    #[error("audio stream start failed: {0}")]
    PlayStream(String),
    /// WAV decode failure.
    #[error(transparent)]
    Wav(#[from] WavError),
}

/// A playback request queued against output sample frames.
#[derive(Debug, Clone)]
pub struct PlaybackRequest {
    /// Immutable decoded PCM buffer.
    pub buffer: Arc<PcmBuffer>,
    /// Linear gain (0.0..=2.0 clamped).
    pub gain: f32,
    /// Loop until stopped.
    pub looped: bool,
    /// Logical channel group.
    pub channel: AudioChannel,
    /// Starting source frame offset (e.g. resume music after pause).
    pub start_frame: u64,
}

#[derive(Debug, Clone)]
struct Voice {
    buffer: Arc<PcmBuffer>,
    position_frames: f64,
    gain: f32,
    looped: bool,
    channel: AudioChannel,
    started_at_frame: u64,
    id: u64,
}

#[derive(Debug, Clone)]
struct Scheduled {
    due_frame: u64,
    request: PlaybackRequest,
}

/// Bounded deterministic mixer core (testable without an audio device).
#[derive(Debug)]
pub struct AudioMixer {
    output_sample_rate: u32,
    output_channels: u16,
    max_voices: usize,
    max_scheduled: usize,
    position_frames: u64,
    voices: Vec<Voice>,
    scheduled: Vec<Scheduled>,
    next_voice_id: u64,
    master_gain: f32,
    music_gain: f32,
    sfx_gain: f32,
    voices_started: u64,
    voices_stolen: u64,
    scheduled_dropped: u64,
    scheduled_late_frames_max: u64,
}

impl AudioMixer {
    /// Creates an empty mixer with bounded capacities.
    pub fn new(
        output_sample_rate: u32,
        output_channels: u16,
        max_voices: usize,
        max_scheduled: usize,
    ) -> Self {
        let max_voices = max_voices.max(1);
        Self {
            output_sample_rate: output_sample_rate.max(1),
            output_channels: output_channels.max(1),
            max_voices,
            max_scheduled: max_scheduled.max(1),
            position_frames: 0,
            voices: Vec::with_capacity(max_voices),
            scheduled: Vec::with_capacity(max_scheduled),
            next_voice_id: 1,
            master_gain: 1.0,
            music_gain: 1.0,
            sfx_gain: 1.0,
            voices_started: 0,
            voices_stolen: 0,
            scheduled_dropped: 0,
            scheduled_late_frames_max: 0,
        }
    }

    /// Current output sample-frame position.
    pub fn position_frames(&self) -> u64 {
        self.position_frames
    }

    /// Output sample rate.
    pub fn output_sample_rate(&self) -> u32 {
        self.output_sample_rate
    }

    /// Sets gain multipliers (clamped 0..=2).
    pub fn set_gains(&mut self, master: f32, music: f32, sfx: f32) {
        self.master_gain = master.clamp(0.0, 2.0);
        self.music_gain = music.clamp(0.0, 2.0);
        self.sfx_gain = sfx.clamp(0.0, 2.0);
    }

    /// Schedules playback at `due_frame` (relative to the mixer's absolute
    /// sample-frame clock). Returns false when the bounded schedule queue is
    /// full (the request is rejected visibly, never silently dropped).
    pub fn schedule_at(&mut self, due_frame: u64, request: PlaybackRequest) -> bool {
        if self.scheduled.len() >= self.max_scheduled {
            self.scheduled_dropped += 1;
            return false;
        }
        self.scheduled.push(Scheduled { due_frame, request });
        true
    }

    /// Plays immediately at the current frame.
    pub fn play_now(&mut self, request: PlaybackRequest) -> bool {
        let frame = self.position_frames;
        self.schedule_at(frame, request)
    }

    /// Stops all voices of one channel group (e.g. pause music).
    pub fn stop_channel(&mut self, channel: AudioChannel) {
        self.voices.retain(|v| v.channel != channel);
        self.scheduled.retain(|s| s.request.channel != channel);
    }

    /// Stops all active and scheduled playback.
    pub fn stop_all(&mut self) {
        self.voices.clear();
        self.scheduled.clear();
    }

    fn start_voice(&mut self, request: PlaybackRequest) {
        if self.voices.len() >= self.max_voices {
            // Deterministic stealing: oldest active voice (FIFO claim order,
            // tie-break by id).
            if let Some((idx, _)) = self
                .voices
                .iter()
                .enumerate()
                .min_by_key(|(_, v)| (v.started_at_frame, v.id))
            {
                self.voices.remove(idx);
                self.voices_stolen += 1;
            }
        }
        let id = self.next_voice_id;
        self.next_voice_id += 1;
        self.voices_started += 1;
        self.voices.push(Voice {
            buffer: request.buffer,
            position_frames: request.start_frame as f64,
            gain: request.gain.clamp(0.0, 2.0),
            looped: request.looped,
            channel: request.channel,
            started_at_frame: self.position_frames,
            id,
        });
    }

    /// Mixes `out` interleaved output frames starting at the current mixer
    /// position and advances the sample-frame clock by `out_frames`.
    pub fn mix_block(&mut self, out: &mut [f32]) {
        let channels = usize::from(self.output_channels);
        let frames = out.len().checked_div(channels).unwrap_or(0);
        out.fill(0.0);
        let mut idx = 0usize;
        // Dispatch due scheduled requests at their exact sample frame; since
        // we iterate frame by frame, scheduling stays deterministic.
        for frame_offset in 0..frames {
            let abs_frame = self.position_frames + frame_offset as u64;
            // Move due items without allocating: scan & swap_remove.
            let mut i = 0;
            while i < self.scheduled.len() {
                if self.scheduled[i].due_frame <= abs_frame {
                    let s = self.scheduled.swap_remove(i);
                    let late = abs_frame.saturating_sub(s.due_frame);
                    self.scheduled_late_frames_max = self.scheduled_late_frames_max.max(late);
                    self.start_voice(s.request);
                } else {
                    i += 1;
                }
            }
            let base = frame_offset * channels;
            let mut voice_idx = 0;
            while voice_idx < self.voices.len() {
                let (sample_l, sample_r, finished) = {
                    let v = &mut self.voices[voice_idx];
                    let src_frames = v.buffer.frames();
                    if src_frames == 0 || v.buffer.sample_rate == 0 {
                        (0.0, 0.0, true)
                    } else {
                        let ratio =
                            f64::from(v.buffer.sample_rate) / f64::from(self.output_sample_rate);
                        let pos = v.position_frames;
                        let mut done = false;
                        let at = if v.looped {
                            pos % src_frames as f64
                        } else if pos >= src_frames as f64 {
                            done = true;
                            0.0
                        } else {
                            pos
                        };
                        let frame_i = at.floor() as usize;
                        let frac = (at - frame_i as f64) as f32;
                        let next_i = if frame_i + 1 < src_frames {
                            frame_i + 1
                        } else if v.looped {
                            0
                        } else {
                            frame_i
                        };
                        let src_ch = usize::from(v.buffer.channels).max(1);
                        let read = |frame: usize, ch: usize| -> f32 {
                            let c = ch.min(src_ch - 1);
                            v.buffer.samples[frame * src_ch + c]
                        };
                        let l0 = read(frame_i, 0);
                        let l1 = read(next_i, 0);
                        let l = l0 + (l1 - l0) * frac;
                        let r = if src_ch > 1 {
                            let r0 = read(frame_i, 1);
                            let r1 = read(next_i, 1);
                            r0 + (r1 - r0) * frac
                        } else {
                            l
                        };
                        v.position_frames += ratio;
                        if !v.looped && v.position_frames >= src_frames as f64 {
                            done = true;
                        }
                        let group = match v.channel {
                            AudioChannel::Music => self.music_gain,
                            AudioChannel::Sfx => self.sfx_gain,
                        };
                        let g = v.gain * group * self.master_gain;
                        (l * g, r * g, done)
                    }
                };
                if channels == 1 {
                    out[base] += 0.5 * (sample_l + sample_r);
                } else {
                    out[base] += sample_l;
                    if channels >= 2 {
                        out[base + 1] += sample_r;
                    } else {
                        out[base] += sample_r;
                    }
                }
                if finished {
                    self.voices.swap_remove(voice_idx);
                } else {
                    voice_idx += 1;
                }
            }
            // Hard clamp to avoid inter-sample clipping distortion.
            for c in 0..channels {
                out[base + c] = out[base + c].clamp(-1.0, 1.0);
            }
            idx = base + channels;
        }
        let _ = idx;
        self.position_frames = self.position_frames.saturating_add(frames as u64);
    }

    /// Mixer telemetry snapshot.
    pub fn telemetry(&self) -> MixerTelemetry {
        MixerTelemetry {
            voices_active: self.voices.len(),
            voices_started: self.voices_started,
            voices_stolen: self.voices_stolen,
            scheduled_pending: self.scheduled.len(),
            scheduled_dropped: self.scheduled_dropped,
            scheduled_late_frames_max: self.scheduled_late_frames_max,
            position_frames: self.position_frames,
            output_sample_rate: self.output_sample_rate,
            output_channels: self.output_channels,
        }
    }
}

/// Mixer counters snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MixerTelemetry {
    /// Active voice count.
    pub voices_active: usize,
    /// Voices started since creation.
    pub voices_started: u64,
    /// Voices stolen due to the voice bound.
    pub voices_stolen: u64,
    /// Pending scheduled requests.
    pub scheduled_pending: usize,
    /// Requests rejected due to bounded schedule capacity.
    pub scheduled_dropped: u64,
    /// Worst lateness observed for a scheduled request in frames.
    pub scheduled_late_frames_max: u64,
    /// Current sample-frame clock position.
    pub position_frames: u64,
    /// Output sample rate.
    pub output_sample_rate: u32,
    /// Output channels.
    pub output_channels: u16,
}

#[derive(Debug)]
struct SharedState {
    mixer: Mutex<AudioMixer>,
    frames_rendered: AtomicU64,
    stream_errors: AtomicU64,
    latency_compensation_ns: AtomicI64,
    sample_rate: u32,
    buffer_frames: u32,
}

/// Explicit audio clock: `frames_rendered / sample_rate`.
#[derive(Debug, Clone)]
pub struct AudioClock {
    shared: Arc<SharedState>,
}

impl AudioClock {
    /// Current raw audio-clock position in nanoseconds since stream start.
    pub fn raw_position_ns(&self) -> i64 {
        let frames = self.shared.frames_rendered.load(Ordering::Relaxed);
        (u128::from(frames) * 1_000_000_000u128 / u128::from(self.shared.sample_rate.max(1)))
            .min(i128::MAX as u128) as i64
    }

    /// Compensated alignment time (`raw_position_ns - latency_compensation_ns`).
    pub fn compensated_position_ns(&self) -> i64 {
        self.raw_position_ns()
            .saturating_sub(self.shared.latency_compensation_ns.load(Ordering::Relaxed))
    }

    /// Sets latency compensation in nanoseconds (positive shifts alignment
    /// earlier, matching the `ClockCorrelation` offset sign convention).
    pub fn set_latency_compensation_ns(&self, compensation_ns: i64) {
        self.shared
            .latency_compensation_ns
            .store(compensation_ns, Ordering::Relaxed);
    }

    /// Current latency compensation.
    pub fn latency_compensation_ns(&self) -> i64 {
        self.shared.latency_compensation_ns.load(Ordering::Relaxed)
    }

    /// Frames rendered counter.
    pub fn frames_rendered(&self) -> u64 {
        self.shared.frames_rendered.load(Ordering::Relaxed)
    }

    /// Estimated output buffer latency from the configured callback buffer
    /// size (NOT a measured hardware latency).
    pub fn estimated_buffer_latency_ns(&self) -> i64 {
        (u128::from(self.shared.buffer_frames) * 1_000_000_000u128
            / u128::from(self.shared.sample_rate.max(1))) as i64
    }

    /// Stream error count observed by the cpal callback.
    pub fn stream_errors(&self) -> u64 {
        self.shared.stream_errors.load(Ordering::Relaxed)
    }

    /// Output sample rate.
    pub fn sample_rate(&self) -> u32 {
        self.shared.sample_rate
    }

    /// Callback buffer frame count estimate.
    pub fn buffer_frames(&self) -> u32 {
        self.shared.buffer_frames
    }
}

/// A running cpal audio engine and its explicit clock.
pub struct AudioEngine {
    shared: Arc<SharedState>,
    _stream: cpal::Stream,
    device_name: String,
    clock: AudioClock,
}

fn build_stream<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    shared: Arc<SharedState>,
) -> Result<cpal::Stream, AudioError>
where
    T: SizedSample + FromSample<f32> + Send + 'static,
{
    let err_shared = Arc::clone(&shared);
    let callback_shared = Arc::clone(&shared);
    let mut scratch: Vec<f32> = Vec::new();
    device
        .build_output_stream(
            *config,
            move |output: &mut [T], _info: &cpal::OutputCallbackInfo| {
                let frames_needed = output.len();
                if scratch.len() != frames_needed {
                    scratch.resize(frames_needed, 0.0);
                }
                {
                    let mut mixer = callback_shared
                        .mixer
                        .lock()
                        .unwrap_or_else(|p| p.into_inner());
                    mixer.mix_block(&mut scratch);
                    let frames = frames_needed / usize::from(mixer.output_channels().max(1));
                    callback_shared
                        .frames_rendered
                        .fetch_add(frames as u64, Ordering::Relaxed);
                }
                for (o, s) in output.iter_mut().zip(scratch.iter()) {
                    *o = T::from_sample(*s);
                }
            },
            move |_err| {
                err_shared.stream_errors.fetch_add(1, Ordering::Relaxed);
            },
            None,
        )
        .map_err(|e| AudioError::BuildStream(e.to_string()))
}

impl AudioMixer {
    /// Output channel count.
    pub fn output_channels(&self) -> u16 {
        self.output_channels
    }
}

impl AudioEngine {
    /// Opens the default output device and starts a low-latency stream.
    /// Returns an explicit error when no device/configuration is available
    /// so the client can show a degraded state without crashing.
    pub fn start() -> Result<Self, AudioError> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| AudioError::NoDevice("default output device unavailable".into()))?;
        let device_name = device
            .description()
            .map(|d| d.name().to_string())
            .unwrap_or_else(|_| "unknown".to_string());
        let supported = device
            .default_output_config()
            .map_err(|e| AudioError::UnsupportedConfig(e.to_string()))?;
        let sample_format = supported.sample_format();
        let mut stream_config: cpal::StreamConfig = supported.config();
        // Prefer a 512-frame buffer for bounded callback latency; fall back
        // to the device default if fixed size is rejected by the backend.
        stream_config.buffer_size = cpal::BufferSize::Fixed(512);
        let sample_rate = stream_config.sample_rate;
        let channels = stream_config.channels;
        let shared = Arc::new(SharedState {
            mixer: Mutex::new(AudioMixer::new(sample_rate, channels, 64, 4096)),
            frames_rendered: AtomicU64::new(0),
            stream_errors: AtomicU64::new(0),
            latency_compensation_ns: AtomicI64::new(0),
            sample_rate,
            buffer_frames: 512,
        });
        let stream = match build_stream::<f32>(&device, &stream_config, Arc::clone(&shared)) {
            Ok(s) => s,
            Err(first_err) => {
                // Fallback to the device's default buffer size.
                stream_config.buffer_size = cpal::BufferSize::Default;
                let built = match sample_format {
                    cpal::SampleFormat::F32 => {
                        build_stream::<f32>(&device, &stream_config, Arc::clone(&shared))
                    }
                    cpal::SampleFormat::I16 => {
                        build_stream::<i16>(&device, &stream_config, Arc::clone(&shared))
                    }
                    cpal::SampleFormat::U16 => {
                        build_stream::<u16>(&device, &stream_config, Arc::clone(&shared))
                    }
                    other => Err(AudioError::UnsupportedConfig(format!(
                        "sample format {other:?} (after {first_err})"
                    ))),
                };
                built?
            }
        };
        stream
            .play()
            .map_err(|e| AudioError::PlayStream(e.to_string()))?;
        let clock = AudioClock {
            shared: Arc::clone(&shared),
        };
        Ok(Self {
            shared,
            _stream: stream,
            device_name,
            clock,
        })
    }

    /// Device name used by this engine.
    pub fn device_name(&self) -> &str {
        &self.device_name
    }

    /// Explicit audio clock handle.
    pub fn clock(&self) -> AudioClock {
        self.clock.clone()
    }

    /// Sets latency compensation in nanoseconds (positive shifts gameplay
    /// alignment earlier).
    pub fn set_latency_compensation_ns(&self, compensation_ns: i64) {
        self.clock.set_latency_compensation_ns(compensation_ns);
    }

    /// Schedules playback at an absolute output sample frame. Returns false
    /// if the bounded schedule queue is full.
    pub fn schedule_at_output_frame(&self, due_frame: u64, request: PlaybackRequest) -> bool {
        self.shared
            .mixer
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .schedule_at(due_frame, request)
    }

    /// Plays immediately at the current audio clock.
    pub fn play_now(&self, request: PlaybackRequest) -> bool {
        self.shared
            .mixer
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .play_now(request)
    }

    /// Stops a channel group.
    pub fn stop_channel(&self, channel: AudioChannel) {
        self.shared
            .mixer
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .stop_channel(channel);
    }

    /// Sets master/music/effects gains.
    pub fn set_gains(&self, master: f32, music: f32, sfx: f32) {
        self.shared
            .mixer
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .set_gains(master, music, sfx);
    }

    /// Current mixer telemetry.
    pub fn telemetry(&self) -> MixerTelemetry {
        self.shared
            .mixer
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .telemetry()
    }

    /// Current sample-frame clock position.
    pub fn current_output_frame(&self) -> u64 {
        self.shared
            .mixer
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .position_frames()
    }

    /// Stream error count.
    pub fn stream_errors(&self) -> u64 {
        self.shared.stream_errors.load(Ordering::Relaxed)
    }
}

/// Decodes a WAV file to a shared [`PcmBuffer`].
pub fn load_wav(bytes: &[u8], limits: &WavLimits) -> Result<Arc<PcmBuffer>, AudioError> {
    Ok(Arc::new(decode_wav(bytes, limits)?))
}

/// Builds a playback request.
pub fn playback_request(
    buffer: Arc<PcmBuffer>,
    gain: f32,
    looped: bool,
    channel: AudioChannel,
) -> PlaybackRequest {
    PlaybackRequest {
        buffer,
        gain,
        looped,
        channel,
        start_frame: 0,
    }
}

/// Builds a playback request starting at `start_frame` in the source buffer.
pub fn playback_request_at(
    buffer: Arc<PcmBuffer>,
    gain: f32,
    looped: bool,
    channel: AudioChannel,
    start_frame: u64,
) -> PlaybackRequest {
    PlaybackRequest {
        buffer,
        gain,
        looped,
        channel,
        start_frame,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(frames: usize, sr: u32) -> Arc<PcmBuffer> {
        let samples: Vec<f32> = (0..frames)
            .map(|i| (i as f32 * 440.0 * std::f32::consts::TAU / sr as f32).sin() * 0.5)
            .collect();
        Arc::new(PcmBuffer {
            sample_rate: sr,
            channels: 1,
            samples,
        })
    }

    #[test]
    fn mixer_schedules_at_exact_sample_frame_and_stops() {
        let mut mixer = AudioMixer::new(1000, 2, 8, 8);
        let buf = tone(10, 1000); // 10 frames, 10ms
        assert!(mixer.schedule_at(
            5,
            playback_request(buf.clone(), 1.0, false, AudioChannel::Sfx)
        ));
        let mut out = vec![0.0f32; 2 * 4]; // frames 0..3 (silence)
        mixer.mix_block(&mut out);
        assert!(out.iter().all(|v| *v == 0.0));
        let mut out = vec![0.0f32; 2 * 11]; // frames 4..14
        mixer.mix_block(&mut out);
        // frame 4 silence; frame 5 starts tone.
        assert_eq!(out[0], 0.0);
        assert_eq!(out[2], 0.0);
        assert!(out[10].abs() > 0.0 || out[12].abs() > 0.0);
        assert_eq!(mixer.position_frames(), 15);
        // Voice played frames 5..14 (10 frames) and is now stopped.
        assert_eq!(mixer.telemetry().voices_active, 0);
        assert_eq!(mixer.telemetry().voices_started, 1);
    }

    #[test]
    fn mixer_loops_and_voice_stealing_and_bounds() {
        let mut mixer = AudioMixer::new(1000, 1, 1, 2);
        let buf = Arc::new(PcmBuffer {
            sample_rate: 1000,
            channels: 1,
            samples: vec![0.25, 0.25],
        });
        assert!(mixer.schedule_at(
            0,
            playback_request(buf.clone(), 1.0, true, AudioChannel::Sfx)
        ));
        let mut out = vec![0.0f32; 8];
        mixer.mix_block(&mut out);
        assert!(out.iter().all(|v| (*v - 0.25).abs() < 1e-6));
        // Loop still active; second voice steals first deterministically.
        let buf2 = Arc::new(PcmBuffer {
            sample_rate: 1000,
            channels: 1,
            samples: vec![0.5, 0.5],
        });
        assert!(mixer.schedule_at(8, playback_request(buf2, 1.0, false, AudioChannel::Sfx)));
        let mut out = vec![0.0f32; 2];
        mixer.mix_block(&mut out);
        assert!((out[0] - 0.5).abs() < 1e-6);
        let t = mixer.telemetry();
        assert_eq!(t.voices_stolen, 1);
        assert_eq!(t.voices_started, 2);
        // Schedule queue bound rejects visibly.
        let mut small = AudioMixer::new(1000, 1, 2, 1);
        let big = tone(4, 1000);
        assert!(small.schedule_at(
            100,
            playback_request(big.clone(), 1.0, false, AudioChannel::Sfx)
        ));
        assert!(!small.schedule_at(101, playback_request(big, 1.0, false, AudioChannel::Sfx)));
        assert_eq!(small.telemetry().scheduled_dropped, 1);
    }

    #[test]
    fn latency_compensation_and_clock_math_are_explicit() {
        let shared = Arc::new(SharedState {
            mixer: Mutex::new(AudioMixer::new(48000, 2, 4, 4)),
            frames_rendered: AtomicU64::new(48000),
            stream_errors: AtomicU64::new(0),
            latency_compensation_ns: AtomicI64::new(0),
            sample_rate: 48000,
            buffer_frames: 512,
        });
        let clock = AudioClock {
            shared: Arc::clone(&shared),
        };
        assert_eq!(clock.raw_position_ns(), 1_000_000_000);
        assert_eq!(clock.compensated_position_ns(), 1_000_000_000);
        clock.set_latency_compensation_ns(20_000_000);
        assert_eq!(clock.raw_position_ns(), 1_000_000_000);
        assert_eq!(clock.compensated_position_ns(), 980_000_000);
        assert_eq!(clock.latency_compensation_ns(), 20_000_000);
        // 512 frames at 48k = 10,666,666 ns estimated (not measured).
        assert_eq!(
            clock.estimated_buffer_latency_ns(),
            512 * 1_000_000_000 / 48000
        );
        assert_eq!(clock.stream_errors(), 0);
    }

    #[test]
    fn channel_groups_volume_and_stop() {
        let mut mixer = AudioMixer::new(1000, 1, 4, 4);
        mixer.set_gains(1.0, 0.5, 0.25);
        let one = Arc::new(PcmBuffer {
            sample_rate: 1000,
            channels: 1,
            samples: vec![1.0; 4],
        });
        mixer.schedule_at(
            0,
            playback_request(one.clone(), 1.0, true, AudioChannel::Music),
        );
        mixer.schedule_at(
            0,
            playback_request(one.clone(), 1.0, true, AudioChannel::Sfx),
        );
        let mut out = vec![0.0f32; 4];
        mixer.mix_block(&mut out);
        assert!((out[0] - 0.75).abs() < 1e-6);
        mixer.stop_channel(AudioChannel::Music);
        let mut out = vec![0.0f32; 4];
        mixer.mix_block(&mut out);
        assert!((out[0] - 0.25).abs() < 1e-6);
        mixer.stop_all();
        let mut out = vec![0.0f32; 4];
        mixer.mix_block(&mut out);
        assert!(out.iter().all(|v| *v == 0.0));
    }
}
