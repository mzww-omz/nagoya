# Audio and timing research

Investigation of timing and audio synchronization for a responsive
rhythm game client: audio clocks, monotonic clocks, frame-independent
timing, latency compensation, audio buffering, synchronization between
rendering/input/audio, high-refresh-rate rendering, frame pacing, and
reproducible measurement methods.

Evidence labels: **[OBSERVED-PUB]** public documentation, **[OBSERVED-REF]**
pinned reference behavior, **[ESTABLISHED]** standard practice,
**[PROPOSED]** original Nagoya design, **[NOT MEASURED]** missing evidence.

---

## 1. Audio clocks vs. monotonic clocks

### The fundamental problem

**[ESTABLISHED]** A computer has (at least) two independent clock
domains:

1. **System monotonic clock** — `QueryPerformanceCounter` (Windows),
   `clock_gettime(CLOCK_MONOTONIC)` (Linux), `mach_absolute_time`
   (macOS). Driven by the CPU's timekeeping hardware. Used for game
   loop timing, input timestamps, and general scheduling.
2. **Audio hardware clock** — driven by the audio device's sample
   clock (typically a crystal oscillator on the sound card or
   motherboard). The audio device consumes samples at its own rate,
   which may differ slightly from the system clock's idea of "one
   second."

These clocks **drift** relative to each other. A typical drift rate is
10–100 parts per million (PPM), meaning up to 100 microseconds of
drift per second. Over a 5-minute song, this accumulates to **3–30 ms**
of drift (`300 s × 10–100 / 1_000_000`), which can exceed tight rhythm
game judgement windows.

### Why the audio clock must be the master during gameplay

**[ESTABLISHED]** In a rhythm game, the player synchronizes their
actions to what they **hear**. The audio hardware clock determines when
sound actually leaves the speakers. Therefore:

- **During gameplay**: the audio clock is the master time source. All
  hit object positions, judgement windows, and song progress are
  derived from the audio playback position.
- **During menus**: the system monotonic clock is sufficient (no
  audio synchronization needed).
- **Input timestamps**: captured in the system monotonic clock domain,
  then **correlated** to the audio clock domain via a continuously
  updated mapping (see section 3).

### Platform audio clock APIs

| Platform | API | Clock source | Timestamp precision |
|---|---|---|---|
| Windows | WASAPI `IAudioClock` | Hardware sample clock | ~100 ns (QPC-based) |
| Windows | WASAPI exclusive mode | Direct hardware | Best available |
| Linux | ALSA `snd_pcm_status_get_tstamp` | Hardware or software | Microseconds |
| Linux | PulseAudio/PipeWire `pa_stream_get_time` | Server-mediated | Microseconds |
| macOS | CoreAudio `AudioDeviceGetCurrentTime` | Hardware sample clock | Nanoseconds (mach ticks) |
| Cross-platform | `cpal` crate | Varies by backend | Varies |

**[OBSERVED]** WASAPI exclusive mode provides the lowest latency and
most accurate timestamps on Windows. CoreAudio provides hardware
timestamps on macOS. ALSA's timestamping API can track long-term drift
between audio and system time (Linux Kernel documentation, "ALSA PCM
Timestamping").

---

## 2. Frame-independent timing

### The problem with frame-based timing

**[ESTABLISHED]** If game logic advances by a fixed amount per rendered
frame (e.g. "add 16.6 ms per frame at 60 FPS"), then:

- At 144 FPS, the game runs 2.4× too fast.
- At 30 FPS, the game runs 0.5× too slow.
- Frame drops cause the game to slow down; frame bursts cause it to
  speed up.

This is unacceptable for a rhythm game where timing precision is
measured in milliseconds.

### The solution: time-delta-based updates

**[ESTABLISHED]** All game state advances based on **measured elapsed
time**, not frame count:

```rust
// WRONG: frame-based
position += 5.0; // pixels per frame — speed depends on FPS

// CORRECT: time-based
position += velocity * delta_time; // pixels per second × seconds
```

For rhythm games specifically:

```rust
// WRONG: advancing song position by frame count
song_position_ms += 16; // assumes 60 FPS

// CORRECT: deriving song position from the audio clock
let song_position_ms = audio_clock.position_ms() - start_offset_ms;
```

### Proposed timing architecture

**[PROPOSED]** Three clock domains, explicitly correlated:

```rust
pub struct TimingSystem {
    /// System monotonic clock — drives the game loop, input
    /// timestamps, and menu animations.
    pub monotonic: Box<dyn MonotonicClock>,

    /// Audio clock — master time source during gameplay.
    /// Only valid when audio is playing.
    pub audio: Option<AudioClock>,

    /// Correlation between monotonic and audio clock domains.
    /// Continuously updated during gameplay.
    pub correlation: ClockCorrelation,
}

pub struct ClockCorrelation {
    /// monotonic_ns = audio_ns * scale + offset
    pub scale: f64,       // ~1.0, adjusted for drift
    pub offset_ns: i64,   // correlation offset
    pub last_updated_ns: u64,
    pub drift_ppm: f64,   // measured drift in parts per million
}

impl ClockCorrelation {
    /// Convert a monotonic timestamp to the audio clock domain.
    pub fn monotonic_to_audio(&self, monotonic_ns: u64) -> u64 {
        ((monotonic_ns as f64 - self.offset_ns as f64) / self.scale) as u64
    }

    /// Update the correlation from a new audio clock reading.
    pub fn update(&mut self, monotonic_ns: u64, audio_ns: u64) {
        // Linear regression over a sliding window of samples
        // to estimate scale (drift) and offset.
    }
}
```

---

## 3. Latency compensation

### Sources of latency

**[ESTABLISHED]** Total system latency in a rhythm game has multiple
components:

```text
Input latency:
  USB polling (1–8 ms) + OS processing (0–5 ms) + game queue (0–1 ms)

Audio output latency:
  Game audio buffer (5–50 ms) + OS audio engine (5–30 ms)
  + hardware/DAC (1–5 ms) + speakers/headphones (0–2 ms)

Visual latency:
  Game render (0–8 ms) + GPU pipeline (0–16 ms) + display scanout
  (0–16 ms) + panel response (1–20 ms)
```

### Fixed offset vs. drift

**[ESTABLISHED]** Two distinct problems require different solutions:

| Problem | Cause | Solution |
|---|---|---|
| **Fixed offset** | Constant delay (audio buffer, display lag) | User-calibrated **offset** setting (global + per-beatmap) |
| **Drift** | Clock rate mismatch (audio vs. system) | Real-time **drift correction** (rate adjustment or resync) |

**[OBSERVED-PUB]** osu! uses a global offset (user-calibrated via a
metronome-like wizard or manual adjustment) plus per-beatmap local
offsets. **[OBSERVED-REF]** The pinned lazer reference uses an 80 ms
interpolation drift-recovery half-life (`FramedBeatmapClock`), marks
catch-up when more than 200 ms behind (`FrameStabilityContainer`), and
conditionally rejects suspicious source jumps over 500 ms.
`MasterGameplayClockContainer.checkPlaybackValidity` separately tests
accumulated discrepancy over 300 ms and invalidates on the seventh
qualifying discrepancy from zero (the post-increment comparison is
`count++ > 5`). These are lazer-reference constants,
not stable measurements. Stable drift/catch-up thresholds are
**[NOT MEASURED]**. Nagoya's 10 ms gentle / 50 ms hard thresholds below
are **[PROPOSED]** targets only.

### Proposed latency compensation model

**[PROPOSED]**

```rust
pub struct LatencyCompensation {
    /// User-calibrated global audio offset (milliseconds).
    /// Positive = audio plays late, judgements shifted earlier.
    pub global_audio_offset_ms: f64,

    /// Per-beatmap local offset (milliseconds), stored in beatmap
    /// metadata or a sidecar file.
    pub local_offset_ms: f64,

    /// Input latency compensation (milliseconds).
    /// Accounts for average input path delay.
    pub input_offset_ms: f64,

    /// Visual latency compensation (milliseconds).
    /// Accounts for display pipeline delay.
    pub visual_offset_ms: f64,

    /// Drift correction configuration.
    pub drift: DriftCorrectionConfig,
}

pub struct DriftCorrectionConfig {
    /// Threshold (ms) above which hard resync is triggered.
    pub hard_resync_threshold_ms: f64,    // default: 50.0
    /// Threshold (ms) above which gentle rate correction begins.
    pub gentle_correction_threshold_ms: f64, // default: 10.0
    /// Maximum rate adjustment (ppm) for gentle correction.
    pub max_rate_adjustment_ppm: f64,     // default: 500.0
    /// How often to check drift (ms).
    pub check_interval_ms: u64,           // default: 100
}
```

**Effective song position calculation:**

```rust
fn effective_song_position_ms(&self, audio_pos_ms: f64) -> f64 {
    audio_pos_ms
        - self.global_audio_offset_ms
        - self.local_offset_ms
        // input_offset and visual_offset are applied at judgement time,
        // not to the song position itself
}
```

**Judgement time calculation:**

```rust
fn judgement_time_ms(&self, input_timestamp_ns: u64) -> f64 {
    // 1. Convert input timestamp to audio clock domain
    let audio_domain_ns = self.correlation.monotonic_to_audio(input_timestamp_ns);
    // 2. Convert to song position
    let song_pos_ms = audio_domain_ns as f64 / 1_000_000.0
        - self.global_audio_offset_ms
        - self.local_offset_ms
        - self.input_offset_ms;
    song_pos_ms
}
```

---

## 4. Audio buffering

### Buffer size trade-offs

**[ESTABLISHED]** Audio buffer size directly trades latency against
stability:

| Buffer size | Latency | Underrun risk | Use case |
|---|---|---|---|
| 64 samples (~1.5 ms) | Ultra-low | Very high | Pro audio, not gaming |
| 256 samples (~5.8 ms) | Very low | High | Competitive gaming (WASAPI exclusive) |
| 512 samples (~11.6 ms) | Low | Moderate | Gaming default |
| 1024 samples (~23 ms) | Moderate | Low | Safe default |
| 2048 samples (~46 ms) | High | Very low | Bluetooth, unstable systems |

At 44,100 Hz: `buffer_ms = samples / 44.1`.

**[OBSERVED]** osu! uses BASS audio library with configurable buffer
length. osu!lazer uses ManagedBass with a "BufferLength" configuration.
The ppy/osu discussion #31484 notes that audio latency remains too high
for real-time gameplay without ASIO-grade APIs on Windows.

### Proposed audio buffer strategy

**[PROPOSED]**

```rust
pub struct AudioBufferConfig {
    /// Requested buffer size in milliseconds.
    pub buffer_ms: f64,          // default: 10.0
    /// Backend: WASAPI exclusive, WASAPI shared, CoreAudio,
    /// ALSA direct, PulseAudio, PipeWire.
    pub backend: AudioBackend,
    /// Number of buffers in the queue.
    pub buffer_count: u32,       // default: 2 (double buffering)
}

pub enum AudioBackend {
    /// Windows: WASAPI exclusive mode — lowest latency.
    WasapiExclusive,
    /// Windows: WASAPI shared mode — more compatible, higher latency.
    WasapiShared,
    /// macOS: CoreAudio (HAL).
    CoreAudio,
    /// Linux: ALSA direct hardware access.
    AlsaDirect,
    /// Linux: PulseAudio / PipeWire.
    PulseAudio,
    /// Fallback: cpal default backend.
    CpalDefault,
}
```

**Adaptive buffer sizing**: start with a conservative buffer (20 ms).
If no underruns occur for 30 seconds, reduce by 2 ms. If an underrun
occurs, increase by 5 ms. This converges on the minimum stable buffer
for the user's system automatically.

**Underrun handling**: an audio underrun (buffer starvation) causes an
audible glitch. The game must:
1. Detect the underrun (via backend callback or position jump).
2. Log it with a timestamp.
3. Increase the buffer size for subsequent plays.
4. Never silently continue — the player should know their audio
   glitched (it affects their score validity).

---

## 5. Synchronization between rendering, input, and audio

### The synchronization triangle

**[ESTABLISHED]** Three subsystems must agree on "what time is it":

```text
         Audio clock (master during gameplay)
              │
              │ correlation (updated every ~100 ms)
              │
         ┌────┴────┐
         │         │
    Monotonic     Monotonic
    clock domain  clock domain
         │         │
    Input      Render
    timestamps  frame times
```

- **Audio → game state**: hit object positions are computed from the
  audio clock position. The render thread reads the current audio
  position and draws hit objects at the corresponding positions.
- **Input → audio domain**: input events are timestamped in the
  monotonic domain, then converted to the audio domain via the
  correlation mapping for judgement.
- **Render → audio**: the render thread samples the audio clock at
  the start of each frame. Hit objects are drawn at positions
  interpolated to the **expected display time** (not the render
  time), compensating for the display pipeline delay.

### Proposed synchronization loop

**[PROPOSED]**

```rust
// Runs on the render thread, once per frame.
fn render_frame(&mut self) {
    // 1. Sample the audio clock NOW.
    let audio_now_ns = self.audio_clock.position_ns();
    let mono_now_ns = self.monotonic.now_ns();

    // 2. Update the clock correlation.
    self.correlation.update(mono_now_ns, audio_now_ns);

    // 3. Predict the audio position at DISPLAY time (not render time).
    //    This compensates for the render + GPU + scanout pipeline.
    let display_delay_ns = self.estimated_display_latency_ns();
    let display_audio_ns = audio_now_ns + display_delay_ns;

    // 4. Compute hit object positions at display time.
    let song_pos_ms = self.audio_to_song_ms(display_audio_ns);
    let hit_objects = self.compute_visible_objects(song_pos_ms);

    // 5. Submit render commands.
    self.renderer.draw(hit_objects);

    // 6. Present. The frame will be displayed ~display_delay_ns from now.
    self.renderer.present();
}
```

**Key insight**: rendering uses **predicted display time**, not current
time. If the display pipeline takes 16 ms from render to photons, the
frame must be rendered as it will look **16 ms in the future**. This is
standard practice in VR and high-end game engines.

---

## 6. High-refresh-rate rendering

### Observed landscape

**[OBSERVED]** High-refresh-rate displays (240–540 Hz) are increasingly
common in competitive gaming. Key findings:

- **VRR (G-Sync/FreeSync)** only works within its active refresh window.
  Exceeding the max refresh rate causes VRR to disengage, falling back
  to legacy V-Sync with 20–40 ms latency spikes (Blur Busters forums,
  DC Prosens latency guide).
- **The 3 FPS rule**: cap FPS 3 below the max refresh rate (e.g. 237
  FPS for 240 Hz, 537 FPS for 540 Hz) to stay within the VRR window.
- **osu!lazer** documentation describes a "Basically Unlimited" frame-rate
  option capped at 1000 Hz. This is a presentation cap, not evidence of a
  fixed 1000 Hz judgement simulation; the pinned reference uses
  `FrameStabilityContainer` and frame-time judgement instead.

### Proposed frame rate strategy

**[PROPOSED]**

```rust
pub enum FrameRateMode {
    /// Cap at display refresh rate (with VRR: cap 3 below max).
    Capped { fps: u32 },
    /// Unlimited — render as fast as possible.
    /// WARNING: disables VRR, may cause latency spikes.
    Unlimited,
    /// Auto: detect VRR range and cap 3 FPS below max.
    AutoVrr,
    /// Custom cap (user-defined).
    Custom { fps: u32 },
}

pub struct FramePacingConfig {
    pub mode: FrameRateMode,
    /// VSync enabled (driver-level recommended over in-game).
    pub vsync: bool,
    /// Estimated display latency for prediction (ms).
    pub display_latency_ms: f64,
}
```

**Recommendations by display type:**

| Display | Recommended mode | FPS cap |
|---|---|---|
| 60 Hz fixed | Capped | 60 |
| 144 Hz fixed | Capped | 144 |
| 240 Hz + G-Sync/FreeSync | AutoVrr | 237 |
| 360 Hz + VRR | AutoVrr | 357 |
| 540 Hz + VRR | AutoVrr | 537 |
| Any + competitive player | Unlimited (with warning) | None |

**Frame time graph**: a real-time overlay showing frame times (min,
max, avg, 1% low) helps players diagnose pacing issues. Toggle with
`F7` (proposed in [ux-principles.md](ux-principles.md)).

---

## 7. Frame pacing

### The problem

**[ESTABLISHED]** Even at a stable average FPS, **inconsistent frame
delivery times** (judder) degrade the experience. A game running at
"144 FPS average" with frame times alternating between 3 ms and 13 ms
feels worse than a locked 120 FPS with consistent 8.3 ms frames.

### Causes of poor frame pacing

- **Variable workload**: frames with many hit objects take longer to
  render.
- **GC pauses**: garbage collection causes periodic spikes (not an
  issue in Rust, but allocation spikes are).
- **OS scheduling**: the OS may preempt the game thread.
- **GPU pipeline stalls**: shader compilation, texture uploads.
- **Present mode mismatch**: using the wrong swapchain present mode.

### Proposed frame pacing strategy

**[PROPOSED]**

1. **Pre-allocate everything**: no heap allocations during gameplay.
   Hit objects, draw commands, and audio buffers are pre-allocated from
   pools.
2. **Consistent workload**: the render thread does the same amount of
   work each frame. Variable-work tasks (texture uploads, audio
   decoding) are moved to worker threads.
3. **Present mode selection**: use `Mailbox` (wgpu) / `DXGI_SWAP_EFFECT_FLIP_DISCARD`
   (Windows) for lowest latency with VRR. Avoid `Fifo` (traditional
   V-Sync) during gameplay.
4. **Frame time monitoring**: continuously record frame times in a
   ring buffer. Display percentiles (50th, 90th, 99th, max) in the
   debug overlay.
5. **Automatic quality adjustment** (optional): if the 99th
   percentile frame time exceeds the frame budget for 60 consecutive
   frames, reduce non-essential visual effects (background dim
   resolution, hit lighting quality) before dropping frames.

---

## 8. Reproducible measurement methods

### 8.1 Audio latency measurement

**[ESTABLISHED]** Round-trip latency (RTL) measurement is the standard
method: play a known signal, capture it, measure the delay.

**Method A: Loopback test (hardware)**:
1. Connect audio output to audio input (physical loopback cable).
2. Play an impulse (short click).
3. Record the input.
4. Measure the time between output and input impulse.
5. Subtract the known input latency.

**[OBSERVED]** Tools: Oblique Audio RTL Utility (macOS/Windows),
Superpowered Latency Test (mobile/web).

**Method B: In-game calibration (software)**:
**[PROPOSED]** The nagoya! calibration wizard (proposed in
[ux-principles.md](ux-principles.md) §10):
1. Display a visual metronome synced to a click track.
2. User taps along with the clicks.
3. Measure the average offset between tap timestamps and click times.
4. Repeat 3 times, take the median.
5. Save as the global audio offset.

This measures the **perceived** latency (audio + visual + human
reaction), which is what actually matters for gameplay.

### 8.2 Input latency measurement

**[PROPOSED]** High-speed camera method:
1. Connect a high-speed camera (240+ FPS) to record both the input
   device (mouse button, key) and the screen.
2. Trigger an input and a visual response simultaneously.
3. Count frames between the physical action and the photon response.
4. Convert frames to milliseconds using the camera's frame rate.

**Software method**:
1. Record source/receipt input timestamps with provenance and the frame in which
   the corresponding visual change is presented.
2. The difference is the input-to-photon latency.
3. Log percentiles over a session.

### 8.3 Frame pacing measurement

**[PROPOSED]** Built-in frame time logger:

```rust
pub struct FrameTimeLogger {
    /// Ring buffer of the last 3600 frame times (1 minute at 60 FPS).
    frame_times: RingBuffer<Duration, 3600>,
}

impl FrameTimeLogger {
    pub fn record(&mut self, frame_time: Duration);
    pub fn percentiles(&self) -> FrameTimePercentiles;
    pub fn export_csv(&self, path: &Path) -> io::Result<()>;
}

pub struct FrameTimePercentiles {
    pub p50: Duration,
    pub p90: Duration,
    pub p99: Duration,
    pub max: Duration,
    pub mean: Duration,
    pub std_dev: Duration,
}
```

Export to CSV for analysis in external tools. The export includes:
timestamp, frame time, audio clock position, input queue depth, and
memory usage — enabling correlation analysis.

### 8.4 Drift measurement

**[PROPOSED]** Long-running drift test:
1. Play a 30-minute audio track (silence or tone).
2. Every 100 ms, record: monotonic clock reading, audio clock reading.
3. After the test, compute the drift rate (PPM) via linear regression.
4. Report: initial offset, drift rate, max drift, drift over time graph.

This test characterizes the user's specific hardware combination
(audio device vs. system clock) and validates the drift correction
algorithm.

### 8.5 End-to-end latency benchmark

**[PROPOSED]** A reproducible benchmark scenario:

```text
Benchmark: input-to-photon latency
├── Equipment: high-speed camera (240 FPS minimum)
├── Setup: mouse connected, game running a metronome beatmap
├── Procedure:
│   1. Camera records mouse button and screen simultaneously
│   2. Automated script triggers 100 mouse clicks at random intervals
│   3. Each click produces a visual flash on screen
│   4. Frame-by-frame analysis measures click-to-flash delay
├── Metrics: min, max, mean, p50, p99 latency in milliseconds
├── Reproducibility: same beatmap, same settings, same hardware
└── Output: CSV + summary report
```

---

## 9. Proposed crate: `nagoya-client-audio`

**[PROPOSED]**

```rust
pub struct AudioEngine {
    backend: Box<dyn AudioBackend>,
    clock: AudioClock,
    correlation: ClockCorrelation,
    buffer_config: AudioBufferConfig,
    compensation: LatencyCompensation,
}

pub trait AudioBackend: Send {
    fn open_stream(&mut self, config: &StreamConfig) -> Result<AudioStream>;
    fn position_ns(&self) -> u64;           // hardware audio clock
    fn buffer_level(&self) -> f32;           // 0.0–1.0
    fn set_rate_adjustment(&mut self, ppm: f64); // for drift correction
}

pub struct AudioClock {
    /// Last known audio position (nanoseconds).
    position_ns: AtomicU64,
    /// Monotonic timestamp when position was last updated.
    updated_at_ns: AtomicU64,
    /// Estimated drift rate (PPM).
    drift_ppm: AtomicI64,
}

impl AudioClock {
    /// Current audio position, extrapolated from last reading.
    pub fn position_ns(&self, monotonic: &dyn MonotonicClock) -> u64 {
        let last_pos = self.position_ns.load(Ordering::Relaxed);
        let last_update = self.updated_at_ns.load(Ordering::Relaxed);
        let elapsed = monotonic.now_ns() - last_update;
        // Extrapolate, applying drift correction.
        last_pos + (elapsed as f64 * (1.0 + self.drift_ppm() as f64 / 1e6)) as u64
    }
}
```

---

## Open research questions

1. **WASAPI exclusive mode availability**: What percentage of users
   can use WASAPI exclusive mode? (It fails when another application
   has the device open.) Should shared mode be the default with
   exclusive as opt-in?
2. **Bluetooth audio**: Should the game refuse to start ranked plays
   when a Bluetooth audio device is detected (latency typically
   100–300 ms)? Or just warn?
3. **Display latency estimation**: Can display latency be automatically
   estimated (via NVIDIA Reflex SDK, AMD Anti-Lag, or manual
   calibration), or must it always be user-configured?
4. **Drift correction audibility**: At what rate adjustment (PPM) does
   pitch-shifting from drift correction become audible? (500 PPM is
   roughly 8.6 cents — likely inaudible; 2000 PPM is ~35 cents —
   noticeable.)
5. **Frame prediction accuracy**: How accurate is the display latency
   prediction across different GPU drivers and display technologies
   (OLED vs. LCD, G-Sync vs. FreeSync)?
