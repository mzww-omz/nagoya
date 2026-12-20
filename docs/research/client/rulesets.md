# Ruleset extension architecture and interoperability

Research into ruleset plugin architecture, beatmap/replay format
support, and integration with Nagoya's existing protocol interfaces.
Covers the design of an extensible ruleset system for the nagoya!
client and the interoperability contracts with the Nagoya server.

Evidence labels: **[OBSERVED-PUB]** public documentation, **[OBSERVED-REF]**
pinned open-source reference behavior, **[ESTABLISHED]** standard practice,
**[PROPOSED]** original Nagoya design.

---

## Part A: Ruleset extension architecture

---

## 1. Observed ruleset architecture (osu!lazer)

**[OBSERVED]** osu!lazer's ruleset system (ppy/osu @ `88a1332`,
`osu.Game/Rulesets/Ruleset.cs`) is the primary reference for extensible
rhythm game architecture:

- **Abstract `Ruleset` base class**: each game mode (osu!, taiko,
  catch, mania) is a separate assembly (`osu.Game.Rulesets.Osu`,
  `osu.Game.Rulesets.Taiko`, etc.) that inherits from `Ruleset`.
- **API versioning**: `RulesetAPIVersionSupported` must match
  `CURRENT_RULESET_API_VERSION` (currently `2026.818.0`). Rulesets are
  recompiled when the API changes.
- **Factory methods**: the `Ruleset` class provides factory methods for
  all ruleset-specific components:
  - `CreateHitObjectParser()` — parses beatmap hit objects.
  - `CreateDifficultyCalculator()` — computes star rating.
  - `CreatePerformanceCalculator()` — computes PP.
  - `CreateScoreProcessor()` — processes judgements and scoring.
  - `CreateHealthProcessor()` — manages the health bar.
  - `CreateInputManager()` — handles ruleset-specific input.
  - `CreateDrawableRuleset()` — creates the gameplay visual component.
  - `CreateMods()` — provides ruleset-specific mods.
  - `CreateHubSpotController()` — multiplayer integration.
- **Component directories**: each ruleset assembly has subdirectories
  for `Objects/` (hit objects), `Mods/`, `Scoring/`, `Difficulty/`,
  `UI/`, `Judgements/`, `Replays/`, `Skinning/`, `Edit/`.
- **Dynamic discovery**: `RulesetStore` scans assemblies and disk files
  for ruleset implementations.

**[OBSERVED]** Community custom rulesets exist (pippidon, rush,
sentakki) demonstrating the extensibility model (ppy/osu DeepWiki,
"Creating Custom Rulesets"; tenzyu/awesome-osu-dev).

### What this means for nagoya!

The lazer model proves that a plugin-based ruleset architecture works
for rhythm games. However, Nagoya should **not** replicate lazer's
specific API — it should design its own Rust-native equivalent informed
by the same principles: clear separation of concerns, factory-based
component creation, and versioned plugin interfaces.

---

## 2. Proposed ruleset architecture for nagoya!

### Design principles

**[PROPOSED]**

1. **Trait-based, not inheritance-based**: Rust traits replace the
   abstract class model. Each ruleset implements a set of traits.
2. **Compile-time plugins**: rulesets are compiled into the client
   binary as separate crates, not loaded as dynamic libraries. This
   preserves Rust's safety guarantees and simplifies distribution.
   (Dynamic loading via `libloading` is a future consideration.)
3. **Shared gameplay infrastructure**: judgement processing, replay
   recording, health calculation, and score submission are shared
   across rulesets. Rulesets customize behavior through configuration
   and specialized components.
4. **Domain model alignment**: the client ruleset system maps to
   `nagoya-domain`'s existing `Ruleset` enum and judgement types.

### Core traits

**[PROPOSED]**

```rust
/// The main ruleset interface. Each game mode implements this.
pub trait Ruleset: Send + Sync + 'static {
    /// Unique short name ("osu", "taiko", "fruits", "mania").
    fn short_name(&self) -> &'static str;
    /// Display name ("osu!", "osu!taiko", "osu!catch", "osu!mania").
    fn display_name(&self) -> &'static str;
    /// Ruleset API version this plugin was built against.
    fn api_version(&self) -> u32 { RULESET_API_VERSION }

    /// Create the hit object parser for this ruleset.
    fn create_hitobject_parser(&self) -> Box<dyn HitObjectParser>;
    /// Create the difficulty calculator.
    fn create_difficulty_calculator(&self) -> Box<dyn DifficultyCalculator>;
    /// Create the performance (PP) calculator.
    fn create_performance_calculator(&self) -> Box<dyn PerformanceCalculator>;
    /// Create the score processor (judgement → score).
    fn create_score_processor(&self) -> Box<dyn ScoreProcessor>;
    /// Create the health processor.
    fn create_health_processor(&self) -> Box<dyn HealthProcessor>;
    /// Create the gameplay renderer.
    fn create_gameplay_renderer(&self) -> Box<dyn GameplayRenderer>;
    /// Create the input handler.
    fn create_input_handler(&self) -> Box<dyn RulesetInputHandler>;
    /// Get available mods for this ruleset.
    fn available_mods(&self) -> Vec<ModDescriptor>;
    /// Get default key bindings.
    fn default_key_bindings(&self) -> Vec<KeyBinding>;
    /// Create the HUD layout.
    fn create_hud(&self) -> Box<dyn HudLayout>;
}

/// Parses hit objects from a beatmap file.
pub trait HitObjectParser: Send {
    fn parse(&self, data: &BeatmapData) -> Result<Vec<Box<dyn HitObject>>, ParseError>;
}

/// A hit object in the playfield.
pub trait HitObject: Send {
    /// Start time in milliseconds from beatmap start.
    fn start_time_ms(&self) -> f64;
    /// End time (for sliders/spinners/hold notes).
    fn end_time_ms(&self) -> f64 { self.start_time_ms() }
    /// Position in beatmap coordinates.
    fn position(&self) -> Vec2;
    /// Update the object's visual state for the current song position.
    fn update(&mut self, song_position_ms: f64);
    /// Check if a judgement should occur at this position/time.
    fn judge(&self, input: &InputEvent, song_position_ms: f64) -> Option<JudgementResult>;
    /// Generate draw commands for rendering.
    fn draw(&self, renderer: &mut dyn GameplayRenderer, song_position_ms: f64);
}

/// Processes judgements into score and accuracy.
pub trait ScoreProcessor: Send {
    fn process_judgement(&mut self, result: JudgementResult, combo: u32);
    fn current_score(&self) -> u64;
    fn current_accuracy(&self) -> f64;
    fn current_combo(&self) -> u32;
    fn max_combo(&self) -> u32;
    fn judgement_counts(&self) -> &HitCounts;
}

/// Manages the health bar.
pub trait HealthProcessor: Send {
    fn process_judgement(&mut self, result: JudgementResult);
    fn current_health(&self) -> f64; // 0.0–1.0
    fn is_failed(&self) -> bool;
}

/// Calculates star rating / difficulty.
pub trait DifficultyCalculator: Send {
    fn calculate(&self, beatmap: &Beatmap, mods: &ModConfiguration) -> DifficultyAttributes;
}

/// Calculates performance points.
pub trait PerformanceCalculator: Send {
    fn calculate(&self, beatmap: &Beatmap, score: &ScoreInfo, mods: &ModConfiguration)
        -> PerformanceAttributes;
}

/// Renders the ruleset's gameplay elements.
pub trait GameplayRenderer: Send {
    fn draw_hit_object(&mut self, obj: &dyn HitObject, song_position_ms: f64);
    fn draw_hit_effect(&mut self, effect: &HitEffect);
    fn playfield_transform(&self) -> &PlayfieldTransform;
}

/// Handles ruleset-specific input.
pub trait RulesetInputHandler: Send {
    fn handle_input(&mut self, event: &InputEvent, game_state: &mut GameState);
    fn required_buttons(&self) -> &[GameButton];
}
```

### Ruleset crate structure

**[PROPOSED]** Each ruleset is a separate crate:

```text
nagoya-ruleset-osu/     — osu!standard (circles, sliders, spinners)
├── src/
│   ├── lib.rs           — OsuRuleset implementation
│   ├── objects/         — Circle, Slider, Spinner, SliderPath
│   ├── scoring/         — OsuScoreProcessor, OsuHealthProcessor
│   ├── difficulty/      — OsuDifficultyCalculator (aim, speed skills)
│   ├── performance/     — OsuPerformanceCalculator
│   ├── mods/            — osu!-specific mod implementations
│   ├── renderer/        — OsuGameplayRenderer
│   └── input/           — OsuInputHandler (mouse + keyboard)
├── Cargo.toml
└── tests/

nagoya-ruleset-taiko/   — osu!taiko (drum notes)
nagoya-ruleset-catch/   — osu!catch (falling fruits)
nagoya-ruleset-mania/   — osu!mania (keyboard columns)
```

### Shared gameplay infrastructure

**[PROPOSED]** The following are **shared** across all rulesets and
live in `nagoya-client-gameplay`:

```rust
/// Shared gameplay state machine.
pub struct GameplaySession {
    /// The beatmap being played.
    pub beatmap: Beatmap,
    /// Active mods.
    pub mods: ModConfiguration,
    /// Current song position (from audio clock).
    pub song_position_ms: f64,
    /// Hit objects sorted by start time.
    pub hit_objects: Vec<Box<dyn HitObject>>,
    /// Current index into hit_objects (objects before this are judged).
    pub current_object_index: usize,
    /// Score processor (ruleset-specific).
    pub score_processor: Box<dyn ScoreProcessor>,
    /// Health processor (ruleset-specific).
    pub health_processor: Box<dyn HealthProcessor>,
    /// Replay recorder.
    pub replay_recorder: ReplayRecorder,
    /// Judgement event queue (for hit effects and sound).
    pub judgement_events: Vec<JudgementEvent>,
}

impl GameplaySession {
    /// Advance through ordered input and object-deadline events to the
    /// given logical song position. Call frequency does not affect results.
    pub fn advance_to(&mut self, song_position: LogicalTime) {
        // 1. Emit due object deadlines in canonical dependency order.
        // 2. Process timestamped input at its exact logical time.
        // 3. Auto-miss objects whose successful windows have expired.
        // 4. Update score and health in canonical judgement order.
        // 5. Record native replay events and emit logical hitsound events.
    }
}
```

---

## 3. Ruleset API versioning

**[PROPOSED]** Following the lazer model but adapted for Rust:

```rust
/// The current ruleset API version. Incremented when trait signatures
/// change in backward-incompatible ways.
pub const RULESET_API_VERSION: u32 = 1;

/// Compile-time check: a ruleset crate must declare compatibility.
#[macro_export]
macro_rules! declare_ruleset {
    ($ruleset:ty) => {
        const _: () = {
            assert!(
                <$ruleset as $crate::Ruleset>::api_version() == $crate::RULESET_API_VERSION,
                "Ruleset API version mismatch"
            );
        };
    };
}
```

Since rulesets are compiled into the binary (not dynamically loaded),
version mismatches are **compile-time errors**, not runtime failures.
This is safer than lazer's runtime API version check.

---

## Part B: Interoperability

---

## 4. Beatmap format support

### Observed formats

**[OBSERVED]** The osu! ecosystem uses these beatmap formats
(osu! wiki, "File formats"):

| Format | Extension | Description | Documentation |
|---|---|---|---|
| osu! file format | `.osu` | Text-based beatmap data (metadata, timing points, hit objects) | [osu! wiki](https://osu.ppy.sh/wiki/en/Client/File_formats/osu_(file_format)) |
| osu! archive | `.osz` | ZIP archive containing `.osu` files, audio, images | Community standard |
| osu! skin | `.osk` | ZIP archive containing skin elements | Community standard |
| osu! replay | `.osr` | Binary container with LZMA-compressed ASCII CSV input frames | [osu! wiki](https://osu.ppy.sh/wiki/en/Client/File_formats/osr_(file_format)) |
| Lazer legacy score | `.osr` | Same legacy container; versions ≥30000001 append LZMA-compressed JSON score metadata, not JSON replay frames | ppy/osu `LegacyScoreEncoder` / `LegacyReplaySoloScoreInfo` |

### .osu file format structure

**[OBSERVED]** The `.osu` format (osu! wiki) has these sections:

```text
osu file format v14

[General]
AudioFilename: audio.mp3
AudioLeadIn: 0
PreviewTime: 12345
Countdown: 1
SampleSet: Soft
StackLeniency: 0.7
Mode: 0
LetterboxInBreaks: 0
WidescreenStoryboard: 1

[Editor]
Bookmarks: 1000,2000,3000
DistanceSpacing: 1
BeatDivisor: 4
GridSize: 4
TimelineZoom: 1

[Metadata]
Title: Song Title
TitleUnicode: Song Title
Artist: Artist Name
ArtistUnicode: Artist Name
Creator: Mapper Name
Version: Insane
Source: Game/Source
Tags: tag1 tag2 tag3
BeatmapID: 12345
BeatmapSetID: 6789

[Difficulty]
HPDrainRate: 5
CircleSize: 4
OverallDifficulty: 8
ApproachRate: 9
SliderMultiplier: 1.4
SliderTickRate: 1

[Events]
// Background and storyboard events
0,0,"background.jpg",0,0

[TimingPoints]
1000,500,4,2,0,50,1,0
2000,500,4,2,0,50,1,0

[HitObjects]
256,192,1000,1,0,0:0:0:0:
256,192,1500,2,0,B|300:200|350:250,1.4
```

### Proposed beatmap parsing

**[PROPOSED]** Crate: `nagoya-client-beatmap`

```rust
pub struct Beatmap {
    /// File format version.
    pub format_version: u32,
    /// General settings.
    pub general: GeneralSection,
    /// Metadata.
    pub metadata: MetadataSection,
    /// Difficulty settings.
    pub difficulty: DifficultySection,
    /// Events (background, breaks, storyboard).
    pub events: EventsSection,
    /// Timing points (BPM, offsets, time signatures).
    pub timing_points: Vec<TimingPoint>,
    /// Raw hit object lines (parsed per-ruleset on demand).
    pub hit_object_lines: Vec<String>,
    /// MD5 checksum of the original file.
    pub md5: String,
}

pub struct TimingPoint {
    /// Time in milliseconds.
    pub time_ms: f64,
    /// Beat length in milliseconds (negative = inherited).
    pub beat_length_ms: f64,
    /// Time signature (numerator).
    pub meter: u32,
    /// Sample set, volume, effects.
    pub sample_set: u32,
    pub custom_samples: u32,
    pub volume: u8,
    pub uninherited: bool,
    pub effects: u8,
}

impl Beatmap {
    /// Parse a .osu file.
    pub fn parse(data: &[u8]) -> Result<Self, BeatmapParseError>;
    /// Parse hit objects using a specific ruleset's parser.
    pub fn parse_hit_objects(&self, ruleset: &dyn Ruleset) -> Result<Vec<Box<dyn HitObject>>, ParseError>;
    /// Apply mods to the beatmap (HR, DT, etc.).
    pub fn apply_mods(&self, mods: &ModConfiguration) -> ModifiedBeatmap;
}
```

**Design decisions:**

- **Two-phase parsing**: the beatmap file is parsed into sections
  first (fast, needed for song select). Hit objects are parsed by the
  ruleset-specific parser only when the beatmap is selected for play.
- **MD5 preservation**: the file's MD5 is computed and stored — this
  is the beatmap identity used by the Nagoya server
  (`nagoya-domain::BeatmapIdentity`).
- **Mod application**: mods like HR (HardRock), DT (DoubleTime), and
  EZ (Easy) transform the beatmap data. The transformed beatmap is
  used for gameplay; the original is preserved for replay
  verification.

---

## 5. Replay format support

### Observed formats

**[OBSERVED-PUB] [OBSERVED-REF]** Stable and lazer use a versioned legacy
`.osr` container; lazer does not have a separate generic JSON replay-frame
file format in the pinned reference. Public format documentation:
ppy/osu-wiki @ `f7a76278011d3de649cf1ccf6b2b0b02a0512669`,
`wiki/Client/File_formats/osr_(file_format)/en.md`. Reference codec:
ppy/osu @ `88a1332373e7a2896d0495dd98c402cdc48ddbe5`,
`osu.Game/Scoring/Legacy/LegacyScoreEncoder.cs` and
`LegacyScoreDecoder.cs`.

**Legacy container (field widths cross-checked against the pinned codec):**

```text
Byte: game mode (0=osu, 1=taiko, 2=catch, 3=mania)
Int32: version (stable YYYYMMDD or lazer >=30000000)
String: beatmap MD5 hash
String: player name
String: replay MD5 hash
UInt16: n300, n100, n50, ngeki, nkatu, nmiss (six separate fields)
Int32: total score
UInt16: max combo
Boolean: perfect/full-combo flag
Int32: legacy mods bitmask
String: HP bar graph
Long: timestamp (Windows ticks in the public format documentation)
Int32: compressed replay payload length
Byte[]: LZMA-compressed replay payload
Long/Int32: online score ID; width depends on version
Int32: compressed solo-score metadata length (version >=30000001 only)
Byte[]: LZMA-compressed JSON solo-score metadata (version >=30000001 only)
```

**Replay payload:** after LZMA decompression, frames are invariant-culture
ASCII CSV records `delta|x|y|buttons,`, not binary float structures. `delta`
is integer milliseconds from the previous frame; `x`/`y` are textual
coordinates; `buttons` is an integer bitfield. The pinned encoder rounds each
absolute frame time to integer ms before calculating deltas, so export is
lossy for sub-ms input. Versions `20130319` and later document a
`-12345|0|0|seed` CSV sentinel; the pinned encoder currently appends
`-12345|0|0|0`, and the pinned decoder's seed use remains a TODO.

`LegacyScoreDecoder.readLegacyReplay` also contains version/edge-case repairs:
historical fractional-delta parsing, early-frame corrections, removal of
specific `(256,-500)` frames, and skipping backwards-moving frames. Its own
comment states that backwards-time handling does not match stable 100%.
These are reference behaviors requiring separate stable comparison.

**Lazer extension:** for version `>=30000001`,
`LegacyReplaySoloScoreInfo` appends compressed JSON containing full
`APIMod[]` (acronym plus non-default snake_case settings), statistics,
maximum statistics, client version, rank, user ID, score without mods, and
pauses. The pinned `LegacyScoreEncoder.LATEST_VERSION` is `30000019`.
A legacy bitmask alone cannot reconstruct custom rate, extra-life, pitch, or
other configured mod settings.

**[OBSERVED-REF]** The in-memory `Replay`/`ReplayFrame` model stores frame
times as `double`; that is not evidence for a JSON file format. Native
Nagoya replay design is specified in `gameplay-engine.md` §8.

### Proposed replay system

**[PROPOSED]** Crate: `nagoya-client-replay`

```rust
/// A replay frame — a single input sample.
#[derive(Debug, Clone)]
pub struct ReplayFrame {
    /// Logical timestamp in integer nanoseconds from replay start.
    pub time_ns: i64,
    /// Mouse position in fixed-point beatmap coordinates.
    pub position: Option<FixedVec2>,
    /// Pressed buttons (bitfield).
    pub buttons: u32,
    /// Per-device ordering for equal timestamps.
    pub source_sequence: u64,
}

/// A complete replay.
pub struct Replay {
    /// Ruleset short name.
    pub ruleset: String,
    /// Client version that created the replay.
    pub version: String,
    /// Beatmap MD5.
    pub beatmap_md5: String,
    /// Mods used.
    pub mods: ModConfiguration,
    /// Judgement/compatibility profile and engine/ruleset versions.
    pub profile: GameplayProfile,
    /// Hash of the fully compiled, modded beatmap.
    pub playable_beatmap_hash: String,
    /// Replay frames.
    pub frames: Vec<ReplayFrame>,
    /// RNG seed (for stable compatibility).
    pub rng_seed: Option<i32>,
}

impl Replay {
    /// Parse a stable/lazer legacy .osr replay file.
    pub fn from_legacy_osr(data: &[u8]) -> Result<Self, ReplayParseError>;
    /// Serialize to the explicitly lossy legacy .osr representation.
    pub fn to_legacy_osr(&self) -> Result<Vec<u8>, ReplayEncodeError>;
    /// Serialize to the versioned nagoya-native event format.
    pub fn to_nagoya_native(&self) -> Vec<u8>;
}
```

**Nagoya-native replay format** (proposed): a versioned, event-based format
designed for deterministic playback. It records integer-ns logical timestamps,
fixed-point positions, full configured mods, judgement profile, offset policy,
engine/ruleset versions, RNG seed, and canonical result hashes. Legacy `.osr`
import/export is an interoperability boundary; integer-ms export must report
when quantization changes playback and must not be labeled verified in that
case. Lazer's appended JSON metadata is parsed as score metadata, not as a
substitute for the CSV input frames.

---

## 6. Nagoya server protocol integration

### Existing server interfaces

**[OBSERVED]** The Nagoya server (v0.4.2) provides these client-facing
interfaces (from `docs/protocol/`):

| Interface | Protocol | Purpose | Doc |
|---|---|---|---|
| Bancho HTTP | POST `/` | Stable protocol: login, session, presence, chat | `docs/protocol/bancho.md` |
| Bancho web | GET/POST `/web/*` | Stable web endpoints (beatmap info, scores) | `docs/protocol/bancho.md` |
| OAuth2 | POST `/oauth/token` | Lazer authentication | `docs/protocol/lazer.md` |
| API v2 | REST `/api/v2/*` | Lazer REST: users, beatmaps, scores, chat | `docs/protocol/lazer.md` |
| SignalR | `/spectator`, `/multiplayer`, `/metadata` | Realtime hubs | `docs/protocol/lazer.md` |
| Score submission | POST/PUT `/api/v2/beatmaps/{id}/solo/scores` | Lazer score submission | `docs/protocol/score-submission.md` |

### Proposed client SDK: `nagoya-client-server`

**[PROPOSED]** The client SDK provides typed access to Nagoya server
interfaces:

```rust
pub struct NagoyaClient {
    /// Server base URL.
    pub server_url: Url,
    /// HTTP client.
    http: reqwest::Client,
    /// Authentication state.
    auth: AuthState,
}

pub enum AuthState {
    Anonymous,
    /// Stable-style: session token from Bancho login.
    StableSession { session_token: String, user_id: UserId },
    /// Lazer-style: OAuth2 access + refresh tokens.
    LazerOAuth { access_token: String, refresh_token: String, expires_at: Timestamp },
}

impl NagoyaClient {
    /// Login via Bancho protocol (stable-compatible).
    pub async fn login_bancho(&mut self, username: &str, password_md5: &str)
        -> Result<LoginResult, LoginError>;

    /// Login via OAuth2 (lazer-compatible).
    pub async fn login_oauth(&mut self, username: &str, password: &str)
        -> Result<LoginResult, LoginError>;

    /// Get the current user's profile.
    pub async fn get_me(&self) -> Result<UserProfile, ApiError>;

    /// Search beatmaps on the server.
    pub async fn search_beatmaps(&self, query: &BeatmapSearchQuery)
        -> Result<Vec<BeatmapMetadata>, ApiError>;

    /// Download a beatmap set.
    pub async fn download_beatmapset(&self, set_id: BeatmapsetId)
        -> Result<Vec<u8>, ApiError>;

    /// Submit a score (lazer solo score flow).
    pub async fn submit_score(&self, submission: &ScoreSubmission)
        -> Result<ScoreResult, SubmissionError>;

    /// Get leaderboard for a beatmap.
    pub async fn get_leaderboard(&self, beatmap_id: BeatmapId, mods: &ModConfiguration)
        -> Result<Vec<ScoreEntry>, ApiError>;

    /// Get a user's best scores.
    pub async fn get_user_best(&self, user_id: UserId, ruleset: Ruleset)
        -> Result<Vec<ScoreEntry>, ApiError>;

    /// Connect to the SignalR metadata hub (presence/status).
    pub async fn connect_metadata_hub(&self) -> Result<MetadataHubConnection, HubError>;

    /// Send a chat message.
    pub async fn send_message(&self, channel: &str, message: &str)
        -> Result<(), ApiError>;
}
```

### Protocol choice: Bancho vs. Lazer API

**[PROPOSED]** The nagoya! client should support **both** protocol
stacks, selectable per server:

| Feature | Bancho (stable) | Lazer API v2 |
|---|---|---|
| Authentication | MD5 password + session token | OAuth2 + Bearer token |
| Beatmap search | Limited (web endpoints) | Full REST API |
| Score submission | BLOCKED (Rijndael-256) | Fully implemented |
| Realtime | Polling (HTTP) | SignalR hubs |
| Chat | Bancho packets | REST + SignalR |
| Presence | Bancho packets | SignalR metadata hub |

**Recommendation**: default to the **Lazer API v2** stack for full
feature support (score submission, realtime). Offer Bancho as a
fallback for servers that only implement the stable protocol. The
client abstracts the difference behind the `NagoyaClient` interface.

**[OBSERVED]** Stable score submission is currently BLOCKED on the
Nagoya server due to the Rijndael-256 cipher requirement (ADR-0005,
documented in `docs/protocol/score-submission.md`). The lazer solo
score submission flow is fully implemented and actual-client verified.

---

## 7. Interoperability constraints and rules

**[ESTABLISHED]** From AGENTS.md and project policy:

1. **Permitted research**: under AGENTS.md section 3, lawful and authorized
   reverse engineering, including ILSpy inspection, behavioral observation,
   technical investigation, and interoperability research, is expressly
   permitted. Record independently phrased observations, measurements,
   provenance, and original design proposals. Proprietary UI implementations,
   game code, and assets must not be extracted for reproduction.
2. **No integrity check bypass**: client integrity checks, anti-cheat
   mechanisms, and server-side validation must not be bypassed.
3. **Independent format support**: use public specifications (such as the
   osu! wiki), permitted observations, and independently derived fixtures
   for `.osu` and `.osr` interoperability. Respect applicable licensing and
   legal constraints; do not copy proprietary implementation material.
4. **Evidence citation**: all protocol behavior must cite
   repo/commit/file/symbol per `docs/references.md`.
5. **Original implementation**: Nagoya code is written independently;
   no reference code is mechanically translated.

---

## Open research questions

1. **Dynamic ruleset loading**: Should rulesets support dynamic
   loading (`.so`/`.dll` plugins) for community-developed game modes,
   or is compile-time linking sufficient? Dynamic loading introduces
   safety and ABI stability challenges in Rust.
2. **Convert system**: How should beatmap converts (e.g. playing an
   osu! beatmap in taiko mode) be handled? Lazer auto-generates
   converts; should nagoya! do the same or require explicit convert
   beatmaps?
3. **Replay determinism**: Can replays be made fully deterministic
   across different hardware/OS combinations? (Floating-point
   differences, audio clock variations, and frame timing all affect
   playback.)
4. **Native replay format**: What should the nagoya-native replay
   format look like? Should it prioritize compactness, human
   readability, or extensibility?
5. **Server SDK sharing**: Should `nagoya-client-server` be designed
   for reuse by other client implementations (e.g. a future mobile
   client, a CLI tool), or optimized specifically for the nagoya!
   desktop client?
