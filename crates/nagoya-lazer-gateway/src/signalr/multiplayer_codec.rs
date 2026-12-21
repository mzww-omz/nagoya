//! Typed MessagePack codec for the lazer multiplayer hub contracts.
//!
//! Shapes are derived from the pinned primary references (ppy/osu @
//! `88a1332` `[MessagePackObject]`/`[Key]`/`[Union]` declarations;
//! ppy/osu-server-spectator @ `69129dd` `SignalRUnionWorkaroundResolver`)
//! and documented in `docs/research/multiplayer/lazer/messagepack-schema.md`.
//! The independently generated research fixtures
//! (`docs/research/multiplayer/lazer/fixtures/messagepack_payloads.json`)
//! are adopted as golden tests in `tests/multiplayer_codec.rs`.
//!
//! Encoding rules implemented here:
//! - positional arrays (integer `[Key(n)]` → array index), nil for null;
//! - unions as `[unionKey, payload]`;
//! - enums as their underlying integer;
//! - `TimeSpan` as signed Int64 .NET ticks (100 ns);
//! - `APIMod` as `[acronym, settings]` with settings emitted as an empty
//!   array (the pinned client's formatter writes an array header; see
//!   the research open questions for non-empty settings).
//!
//! The codec is bounded: every decode range-checks integers, bounds
//! container sizes and rejects unknown enum/union values (fail closed).
//! It contains no service or storage logic — pure wire translation.

use nagoya_domain::{
    ModConfiguration, MultiplayerRoom, PlayerSlot, PlaylistItem, RoomKind, RoomSettings,
    Ruleset, SlotState, Team, TeamMode, Timestamp,
};
use nagoya_signalr::Value;

/// .NET ticks per second (a `TimeSpan` tick is 100 ns).
pub const TICKS_PER_SECOND: i64 = 10_000_000;

/// Codec failures (malformed or out-of-contract input; fail closed).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodecError(pub String);

impl std::fmt::Display for CodecError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for CodecError {}

fn err(message: impl Into<String>) -> CodecError {
    CodecError(message.into())
}

fn as_array(value: &Value) -> Result<&[Value], CodecError> {
    value
        .as_array()
        .ok_or_else(|| err("expected a positional array"))
}

fn elem(array: &[Value], index: usize) -> Result<&Value, CodecError> {
    array
        .get(index)
        .ok_or_else(|| err(format!("missing array element {index}")))
}

fn as_i64(value: &Value) -> Result<i64, CodecError> {
    value
        .as_i64()
        .ok_or_else(|| err("expected an integer"))
}

fn as_i64_ranged(value: &Value, min: i64, max: i64, what: &str) -> Result<i64, CodecError> {
    let raw = as_i64(value)?;
    if (min..=max).contains(&raw) {
        Ok(raw)
    } else {
        Err(err(format!("{what} out of range {min}..={max}: {raw}")))
    }
}

fn as_str(value: &Value) -> Result<&str, CodecError> {
    value
        .as_str()
        .ok_or_else(|| err("expected a string"))
}

fn as_bool(value: &Value) -> Result<bool, CodecError> {
    match value {
        Value::Bool(b) => Ok(*b),
        _ => Err(err("expected a boolean")),
    }
}

fn as_bounded_str(value: &Value, max_chars: usize, what: &str) -> Result<String, CodecError> {
    let s = as_str(value)?;
    if s.chars().count() > max_chars {
        return Err(err(format!("{what} exceeds the {max_chars} character limit")));
    }
    Ok(s.to_owned())
}

/// The lazer `MatchType` enum (wire values).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchTypeWire {
    Playlists,
    HeadToHead,
    TeamVersus,
    Matchmaking,
    RankedPlay,
}

impl MatchTypeWire {
    pub fn from_i64(value: i64) -> Result<Self, CodecError> {
        match value {
            0 => Ok(Self::Playlists),
            1 => Ok(Self::HeadToHead),
            2 => Ok(Self::TeamVersus),
            3 => Ok(Self::Matchmaking),
            4 => Ok(Self::RankedPlay),
            other => Err(err(format!("unknown MatchType value {other}"))),
        }
    }

    fn as_i64(self) -> i64 {
        match self {
            Self::Playlists => 0,
            Self::HeadToHead => 1,
            Self::TeamVersus => 2,
            Self::Matchmaking => 3,
            Self::RankedPlay => 4,
        }
    }
}

/// The lazer `QueueMode` enum (wire values).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueModeWire {
    HostOnly,
    AllPlayers,
    AllPlayersRoundRobin,
}

impl QueueModeWire {
    pub fn from_i64(value: i64) -> Result<Self, CodecError> {
        match value {
            0 => Ok(Self::HostOnly),
            1 => Ok(Self::AllPlayers),
            2 => Ok(Self::AllPlayersRoundRobin),
            other => Err(err(format!("unknown QueueMode value {other}"))),
        }
    }

    fn as_i64(self) -> i64 {
        match self {
            Self::HostOnly => 0,
            Self::AllPlayers => 1,
            Self::AllPlayersRoundRobin => 2,
        }
    }
}

impl From<QueueModeWire> for nagoya_domain::QueueMode {
    fn from(wire: QueueModeWire) -> Self {
        match wire {
            QueueModeWire::HostOnly => Self::HostOnly,
            QueueModeWire::AllPlayers => Self::AllPlayers,
            QueueModeWire::AllPlayersRoundRobin => Self::AllPlayersRoundRobin,
        }
    }
}

impl From<nagoya_domain::QueueMode> for QueueModeWire {
    fn from(domain: nagoya_domain::QueueMode) -> Self {
        match domain {
            nagoya_domain::QueueMode::HostOnly => Self::HostOnly,
            nagoya_domain::QueueMode::AllPlayers => Self::AllPlayers,
            nagoya_domain::QueueMode::AllPlayersRoundRobin => Self::AllPlayersRoundRobin,
        }
    }
}

/// The lazer `MultiplayerUserState` enum (wire values).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UserStateWire {
    Idle,
    Ready,
    WaitingForLoad,
    Loaded,
    ReadyForGameplay,
    Playing,
    FinishedPlay,
    Results,
    Spectating,
}

impl UserStateWire {
    pub fn from_i64(value: i64) -> Result<Self, CodecError> {
        match value {
            0 => Ok(Self::Idle),
            1 => Ok(Self::Ready),
            2 => Ok(Self::WaitingForLoad),
            3 => Ok(Self::Loaded),
            4 => Ok(Self::ReadyForGameplay),
            5 => Ok(Self::Playing),
            6 => Ok(Self::FinishedPlay),
            7 => Ok(Self::Results),
            8 => Ok(Self::Spectating),
            other => Err(err(format!("unknown MultiplayerUserState value {other}"))),
        }
    }

    pub fn as_i64(self) -> i64 {
        match self {
            Self::Idle => 0,
            Self::Ready => 1,
            Self::WaitingForLoad => 2,
            Self::Loaded => 3,
            Self::ReadyForGameplay => 4,
            Self::Playing => 5,
            Self::FinishedPlay => 6,
            Self::Results => 7,
            Self::Spectating => 8,
        }
    }
}

/// The lazer `DownloadState` enum (wire values).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadStateWire {
    Unknown,
    NotDownloaded,
    Downloading,
    Importing,
    LocallyAvailable,
}

impl DownloadStateWire {
    pub fn from_i64(value: i64) -> Result<Self, CodecError> {
        match value {
            0 => Ok(Self::Unknown),
            1 => Ok(Self::NotDownloaded),
            2 => Ok(Self::Downloading),
            3 => Ok(Self::Importing),
            4 => Ok(Self::LocallyAvailable),
            other => Err(err(format!("unknown DownloadState value {other}"))),
        }
    }

    fn as_i64(self) -> i64 {
        match self {
            Self::Unknown => 0,
            Self::NotDownloaded => 1,
            Self::Downloading => 2,
            Self::Importing => 3,
            Self::LocallyAvailable => 4,
        }
    }
}

/// A decoded `MultiplayerRoomSettings` (client → server).
#[derive(Debug, Clone, PartialEq)]
pub struct SettingsInput {
    pub name: String,
    pub password: String,
    pub match_type: MatchTypeWire,
    pub queue_mode: QueueModeWire,
    pub auto_start_duration_ticks: i64,
    pub auto_skip: bool,
    pub max_participants: Option<i64>,
}

impl SettingsInput {
    /// Decode a `MultiplayerRoomSettings` positional array.
    pub fn decode(value: &Value) -> Result<Self, CodecError> {
        let array = as_array(value)?;
        if array.len() > 8 {
            return Err(err("settings array has too many elements"));
        }
        let name = as_bounded_str(elem(array, 0)?, 256, "room name")?;
        let password = as_bounded_str(elem(array, 2)?, 256, "room password")?;
        let match_type = MatchTypeWire::from_i64(as_i64(elem(array, 3)?)?)?;
        let queue_mode = QueueModeWire::from_i64(as_i64(elem(array, 4)?)?)?;
        let auto_start_duration_ticks = as_i64_ranged(
            elem(array, 5)?,
            0,
            i64::MAX / 2,
            "auto_start_duration",
        )?;
        let auto_skip = as_bool(elem(array, 6)?)?;
        let max_participants = match elem(array, 7)? {
            Value::Nil => None,
            value => Some(as_i64_ranged(value, 2, 16, "max_participants")?),
        };
        Ok(Self {
            name,
            password,
            match_type,
            queue_mode,
            auto_start_duration_ticks,
            auto_skip,
            max_participants,
        })
    }

    /// Map the decoded settings onto the shared domain settings.
    ///
    /// Documented deviations (v0.7.0): Nagoya rooms always have 16
    /// slots, so `max_participants` is validated (2..=16) but not
    /// applied; matchmaking/ranked-play room types are rejected by the
    /// caller (unsupported); the playlist item id is server-owned and
    /// ignored here.
    pub fn to_domain(&self, base: &RoomSettings) -> Result<RoomSettings, CodecError> {
        let mut settings = base.clone();
        settings.name = self.name.clone();
        settings.password = if self.password.is_empty() {
            None
        } else {
            Some(self.password.clone())
        };
        settings.queue_mode = self.queue_mode.into();
        settings.auto_start_duration_secs =
            (self.auto_start_duration_ticks / TICKS_PER_SECOND).max(0) as u64;
        settings.auto_skip = self.auto_skip;
        match self.match_type {
            MatchTypeWire::Playlists => settings.kind = RoomKind::Playlist,
            MatchTypeWire::HeadToHead => {
                settings.kind = RoomKind::Realtime;
                settings.team_mode = TeamMode::HeadToHead;
            }
            MatchTypeWire::TeamVersus => {
                settings.kind = RoomKind::Realtime;
                settings.team_mode = TeamMode::TeamVsTeam;
            }
            MatchTypeWire::Matchmaking | MatchTypeWire::RankedPlay => {
                return Err(err(format!(
                    "match type {:?} is not supported by this server",
                    self.match_type
                )))
            }
        }
        Ok(settings)
    }
}

/// A decoded `MultiplayerPlaylistItem` (client → server). Server-owned
/// fields (expiry, order, played time, star rating) are ignored.
#[derive(Debug, Clone, PartialEq)]
pub struct PlaylistItemInput {
    pub id: i64,
    pub beatmap_id: i64,
    pub beatmap_checksum: String,
    pub ruleset_id: i64,
    pub required_mods: Vec<String>,
    pub allowed_mods: Vec<String>,
    pub freestyle: bool,
    pub max_attempts: Option<i64>,
}

impl PlaylistItemInput {
    /// Decode a `MultiplayerPlaylistItem` positional array (12 keys).
    pub fn decode(value: &Value) -> Result<Self, CodecError> {
        let array = as_array(value)?;
        if array.len() > 12 {
            return Err(err("playlist item array has too many elements"));
        }
        let id = as_i64(elem(array, 0)?)?;
        let beatmap_id = as_i64_ranged(elem(array, 2)?, 1, i64::MAX, "beatmap_id")?;
        let beatmap_checksum = as_bounded_str(elem(array, 3)?, 64, "beatmap checksum")?;
        let ruleset_id = as_i64_ranged(elem(array, 4)?, 0, 3, "ruleset_id")?;
        let required_mods = decode_mod_acronyms(elem(array, 5)?)?;
        let allowed_mods = decode_mod_acronyms(elem(array, 6)?)?;
        let freestyle = as_bool(elem(array, 11)?)?;
        Ok(Self {
            id,
            beatmap_id,
            beatmap_checksum,
            ruleset_id,
            required_mods,
            allowed_mods,
            freestyle,
            max_attempts: None,
        })
    }

    /// Map onto the shared domain item. The id/owner/order/expiry are
    /// server-assigned by the service; `id` is only used to identify
    /// the item on edits.
    pub fn to_domain(&self, id: u64, owner: nagoya_domain::UserId) -> Result<PlaylistItem, CodecError> {
        let ruleset = Ruleset::from_stable_mode_byte(self.ruleset_id as u8)
            .ok_or_else(|| err(format!("unsupported ruleset_id {}", self.ruleset_id)))?;
        let beatmap_id = nagoya_domain::BeatmapId::new(self.beatmap_id as u64)
            .ok_or_else(|| err("invalid beatmap_id"))?;
        Ok(PlaylistItem {
            id,
            owner_id: owner,
            beatmap_id,
            beatmap_checksum: self.beatmap_checksum.clone(),
            ruleset,
            required_mods: self.required_mods.clone(),
            allowed_mods: self.allowed_mods.clone(),
            freestyle: self.freestyle,
            expired: false,
            playlist_order: 0,
            played_at: None,
            star_rating: 0.0,
            max_attempts: self
                .max_attempts
                .map(|attempts| attempts.max(0) as u32),
        })
    }
}

/// Decode an `[APIMod]` array into normalized acronyms.
///
/// `APIMod.Settings` accepts nil, an empty array or an empty map; any
/// other settings shape is rejected (fail closed — the non-empty
/// upstream pair-sequence layout is an open research question, see
/// `docs/research/multiplayer/lazer/open-questions.md`).
pub fn decode_mod_acronyms(value: &Value) -> Result<Vec<String>, CodecError> {
    let array = as_array(value)?;
    if array.len() > 64 {
        return Err(err("too many mods"));
    }
    let mut acronyms = Vec::with_capacity(array.len());
    for mod_value in array {
        let mod_array = as_array(mod_value)?;
        let acronym = as_bounded_str(elem(mod_array, 0)?, 16, "mod acronym")?;
        if acronym.is_empty() || acronym.chars().any(|c| c.is_control()) {
            return Err(err("invalid mod acronym"));
        }
        match elem(mod_array, 1)? {
            Value::Nil => {}
            Value::Array(items) if items.is_empty() => {}
            Value::Map(entries) if entries.is_empty() => {}
            _ => {
                return Err(err(
                    "non-empty mod settings are not supported by this server",
                ))
            }
        }
        let upper = acronym.to_uppercase();
        if !acronyms.contains(&upper) {
            acronyms.push(upper);
        }
    }
    Ok(acronyms)
}

/// Encode acronyms as an `[APIMod]` array (settings always `[]`).
pub fn encode_mod_acronyms(acronyms: &[String]) -> Value {
    Value::Array(
        acronyms
            .iter()
            .map(|acronym| {
                Value::Array(vec![
                    Value::Str(acronym.clone()),
                    Value::Array(Vec::new()),
                ])
            })
            .collect(),
    )
}

/// A decoded `BeatmapAvailability` (client → server).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AvailabilityInput {
    pub state: DownloadStateWire,
    #[allow(dead_code)]
    pub download_progress: Option<f32>,
}

impl AvailabilityInput {
    pub fn decode(value: &Value) -> Result<Self, CodecError> {
        let array = as_array(value)?;
        let state = DownloadStateWire::from_i64(as_i64(elem(array, 0)?)?)?;
        let download_progress = match elem(array, 1)? {
            Value::Nil => None,
            Value::F32(progress) => Some(*progress),
            Value::F64(progress) => Some(*progress as f32),
            _ => return Err(err("invalid download progress")),
        };
        Ok(Self {
            state,
            download_progress,
        })
    }

    /// Map onto the domain's boolean beatmap availability (lossy
    /// mapping, documented: only `LocallyAvailable` counts as having
    /// the beatmap).
    pub fn has_beatmap(&self) -> bool {
        self.state == DownloadStateWire::LocallyAvailable
    }
}

/// A decoded `MatchUserRequest` union (client → server).
#[derive(Debug, Clone, PartialEq)]
pub enum MatchRequestWire {
    /// Union key 0: `ChangeTeamRequest`.
    ChangeTeam(i64),
    /// Union key 1: `StartMatchCountdownRequest` (duration in ticks).
    StartCountdown(i64),
    /// Union key 2: `StopCountdownRequest`.
    StopCountdown(i64),
    /// Union key 5: `SetLockStateRequest`.
    SetLockState(bool),
    /// Union key 6: `RollRequest`.
    Roll(Option<i64>),
    /// Union key 7: `ChangeSlotRequest`.
    ChangeSlot(i64),
    /// Union keys 3/4 (matchmaking avatar, ranked-play hand replay):
    /// recognized but unsupported by this server.
    Unsupported(&'static str),
}

impl MatchRequestWire {
    /// Decode a `MatchUserRequest` union value `[key, payload]`.
    pub fn decode(value: &Value) -> Result<Self, CodecError> {
        let array = as_array(value)?;
        if array.len() != 2 {
            return Err(err("match request union must have exactly 2 elements"));
        }
        let key = as_i64(elem(array, 0)?)?;
        let payload = as_array(elem(array, 1)?)?;
        match key {
            0 => Ok(Self::ChangeTeam(as_i64_ranged(
                elem(payload, 0)?,
                0,
                1,
                "team_id",
            )?)),
            1 => Ok(Self::StartCountdown(as_i64_ranged(
                elem(payload, 0)?,
                TICKS_PER_SECOND,
                TICKS_PER_SECOND * 3600,
                "countdown duration",
            )?)),
            2 => Ok(Self::StopCountdown(as_i64(elem(payload, 0)?)?)),
            3 => Ok(Self::Unsupported("matchmaking avatar actions")),
            4 => Ok(Self::Unsupported("ranked play hand replays")),
            5 => Ok(Self::SetLockState(as_bool(elem(payload, 0)?)?)),
            6 => {
                let max = match elem(payload, 0)? {
                    Value::Nil => None,
                    value => Some(as_i64_ranged(value, 2, 100, "roll max")?),
                };
                Ok(Self::Roll(max))
            }
            7 => Ok(Self::ChangeSlot(as_i64_ranged(
                elem(payload, 0)?,
                0,
                15,
                "slot_id",
            )?)),
            other => Err(err(format!("unknown MatchUserRequest union key {other}"))),
        }
    }
}

/// A decoded `MultiplayerRoom` creation payload (client → server):
/// settings plus the initial playlist.
#[derive(Debug, Clone, PartialEq)]
pub struct CreateRoomInput {
    pub settings: SettingsInput,
    pub playlist: Vec<PlaylistItemInput>,
}

impl CreateRoomInput {
    /// Decode the `CreateRoom(MultiplayerRoom room)` argument. Only
    /// the settings and playlist are read; users/host/match state are
    /// server-authoritative and ignored.
    pub fn decode(value: &Value) -> Result<Self, CodecError> {
        let array = as_array(value)?;
        if array.len() > 9 {
            return Err(err("room array has too many elements"));
        }
        let settings = SettingsInput::decode(elem(array, 2)?)?;
        let mut playlist = Vec::new();
        if let Ok(items) = as_array(elem(array, 6)?) {
            if items.len() > PlaylistItem::MAX_ITEMS_PER_ROOM {
                return Err(err("too many playlist items"));
            }
            for item in items {
                playlist.push(PlaylistItemInput::decode(item)?);
            }
        }
        Ok(Self { settings, playlist })
    }
}

// --- server → client encoding -------------------------------------------

/// Encode domain mods as wire acronyms. Stable legacy bitmasks are
/// mapped through a table of the common mods; unknown bits are omitted
/// (documented lossy mapping for cross-client rooms).
pub fn mod_acronyms(mods: &ModConfiguration) -> Vec<String> {
    match mods {
        ModConfiguration::Lazer { acronyms } => acronyms.clone(),
        ModConfiguration::Stable { legacy_bits } => {
            const TABLE: &[(u32, &str)] = &[
                (1, "NF"),
                (2, "EZ"),
                (8, "HD"),
                (16, "HR"),
                (64, "DT"),
                (128, "RX"),
                (256, "HT"),
                (512, "NC"),
                (1024, "FL"),
                (2048, "AT"),
                (4096, "CN"),
                (16384, "AP"),
                (32768, "PF"),
            ];
            TABLE
                .iter()
                .filter(|(bit, _)| legacy_bits & bit != 0)
                .map(|(_, acronym)| acronym.to_string())
                .collect()
        }
    }
}

/// Encode `MultiplayerRoomSettings` (8 keys).
pub fn encode_settings(settings: &RoomSettings, current_item_id: Option<u64>) -> Value {
    let match_type = match (settings.kind, settings.team_mode) {
        (RoomKind::Playlist, _) => MatchTypeWire::Playlists,
        (RoomKind::Realtime, TeamMode::HeadToHead) => MatchTypeWire::HeadToHead,
        (RoomKind::Realtime, TeamMode::TeamVsTeam) => MatchTypeWire::TeamVersus,
    };
    Value::Array(vec![
        Value::Str(settings.name.clone()),
        Value::Int(current_item_id.map(|id| id as i64).unwrap_or(0)),
        Value::Str(settings.password.clone().unwrap_or_default()),
        Value::Int(match_type.as_i64()),
        Value::Int(QueueModeWire::from(settings.queue_mode).as_i64()),
        Value::Int((settings.auto_start_duration_secs as i64) * TICKS_PER_SECOND),
        Value::Bool(settings.auto_skip),
        // Nagoya rooms always have 16 slots (documented deviation from
        // the nullable upstream limit).
        Value::Int(16),
    ])
}

/// Map a slot's domain state onto the wire user state, given the room
/// phase (the lazer state machine is phase-dependent).
pub fn wire_user_state(room: &MultiplayerRoom, player: &PlayerSlot) -> UserStateWire {
    use nagoya_domain::{MatchPhase, Readiness};
    match room.phase {
        MatchPhase::Idle => match player.readiness {
            Readiness::Ready => UserStateWire::Ready,
            _ => UserStateWire::Idle,
        },
        MatchPhase::Countdown => UserStateWire::WaitingForLoad,
        MatchPhase::Playing => match player.readiness {
            Readiness::Playing => UserStateWire::Playing,
            Readiness::Finished | Readiness::Failed | Readiness::Skipped => {
                UserStateWire::FinishedPlay
            }
            // NoMap and not-yet-playing slots have no lazer equivalent;
            // Idle is the honest mapping (documented).
            _ => UserStateWire::Idle,
        },
        MatchPhase::Results => UserStateWire::Results,
    }
}

/// Encode `MultiplayerRoomUser` (9 keys). Per-user style
/// (ruleset/beatmap overrides) is not modeled in v0.7.0 and encodes
/// as nil (documented; `ChangeUserStyle` is unsupported).
pub fn encode_user(room: &MultiplayerRoom, player: &PlayerSlot) -> Value {
    let availability = if player.has_beatmap {
        Value::Array(vec![
            Value::Int(DownloadStateWire::LocallyAvailable.as_i64()),
            Value::Nil,
        ])
    } else {
        Value::Array(vec![
            Value::Int(DownloadStateWire::NotDownloaded.as_i64()),
            Value::Nil,
        ])
    };
    let match_state = if room.settings.team_mode == TeamMode::TeamVsTeam {
        let team_id = match player.team {
            Team::Red => 0,
            Team::Blue => 1,
            Team::Neutral => 0,
        };
        Value::Array(vec![
            Value::Int(0),
            Value::Array(vec![Value::Int(team_id)]),
        ])
    } else {
        Value::Nil
    };
    Value::Array(vec![
        Value::Int(i64::from(player.user_id.get())),
        Value::Int(wire_user_state(room, player).as_i64()),
        availability,
        encode_mod_acronyms(&mod_acronyms(&player.mods)),
        match_state,
        Value::Nil,
        Value::Nil,
        Value::Bool(false),
        Value::Int(0),
    ])
}

/// Encode `MultiplayerPlaylistItem` (12 keys).
pub fn encode_playlist_item(item: &PlaylistItem) -> Value {
    Value::Array(vec![
        Value::Int(item.id as i64),
        Value::Int(i64::from(item.owner_id.get())),
        Value::Int(item.beatmap_id.get() as i64),
        Value::Str(item.beatmap_checksum.clone()),
        Value::Int(i64::from(item.ruleset.stable_mode_byte())),
        encode_mod_acronyms(&item.required_mods),
        encode_mod_acronyms(&item.allowed_mods),
        Value::Bool(item.expired),
        Value::Int(i64::from(item.playlist_order)),
        match item.played_at {
            Some(at) => encode_date_time_offset(at),
            None => Value::Nil,
        },
        Value::F64(item.star_rating),
        Value::Bool(item.freestyle),
    ])
}

/// Encode a .NET `DateTimeOffset` as `[timestamp-ext(-1), offsetMinutes]`
/// with a zero offset (Nagoya timestamps are UTC).
pub fn encode_date_time_offset(at: Timestamp) -> Value {
    // MessagePack timestamp extension 96-bit form: 32-bit nanoseconds
    // + 64-bit seconds.
    let seconds = at.unix();
    let mut payload = Vec::with_capacity(12);
    payload.extend_from_slice(&0u32.to_be_bytes());
    payload.extend_from_slice(&seconds.to_be_bytes());
    Value::Array(vec![
        Value::Ext(-1, payload),
        Value::Int(0),
    ])
}

/// Whether the room's slots are locked (derived: no open slot other
/// than the host's own).
pub fn slots_locked(room: &MultiplayerRoom) -> bool {
    let host_slot = room.slot_of(room.host);
    (0..room.slots.len()).all(|index| {
        Some(index as u8) == host_slot || !matches!(room.slots[index], SlotState::Open)
    })
}

/// Encode the `MatchRoomState` union: `StandardMatchRoomState`
/// (key 3, `[nil, locked, slots]`) or `TeamVersusRoomState`
/// (key 0, `[teams, locked, slots]`).
pub fn encode_match_room_state(room: &MultiplayerRoom) -> Value {
    let locked = Value::Bool(slots_locked(room));
    let slots = Value::Array(
        room.slots
            .iter()
            .map(|slot| match slot {
                SlotState::Occupied(player) => Value::Int(i64::from(player.user_id.get())),
                _ => Value::Nil,
            })
            .collect(),
    );
    if room.settings.team_mode == TeamMode::TeamVsTeam {
        let teams = Value::Array(vec![
            Value::Array(vec![Value::Int(0), Value::Str("Team Red".to_owned())]),
            Value::Array(vec![Value::Int(1), Value::Str("Team Blue".to_owned())]),
        ]);
        Value::Array(vec![
            Value::Int(0),
            Value::Array(vec![teams, locked, slots]),
        ])
    } else {
        Value::Array(vec![
            Value::Int(3),
            Value::Array(vec![Value::Nil, locked, slots]),
        ])
    }
}

/// Encode a `MultiplayerCountdown` union value (key 0:
/// `MatchStartCountdown`, `[id, timeRemainingTicks]`).
pub fn encode_countdown(countdown_id: u32, remaining_ticks: i64) -> Value {
    Value::Array(vec![
        Value::Int(0),
        Value::Array(vec![
            Value::Int(i64::from(countdown_id)),
            Value::Int(remaining_ticks.max(0)),
        ]),
    ])
}

/// Encode a `MatchServerEvent` union value.
pub enum MatchEventWire {
    /// Key 0: `CountdownStartedEvent` carrying a countdown union.
    CountdownStarted(Value),
    /// Key 1: `CountdownStoppedEvent`.
    CountdownStopped(i64),
    /// Key 4: `RollEvent`.
    Roll { user_id: i32, max: u32, result: u32 },
}

impl MatchEventWire {
    pub fn encode(&self) -> Value {
        match self {
            Self::CountdownStarted(countdown) => Value::Array(vec![
                Value::Int(0),
                Value::Array(vec![countdown.clone()]),
            ]),
            Self::CountdownStopped(id) => {
                Value::Array(vec![Value::Int(1), Value::Array(vec![Value::Int(*id)])])
            }
            Self::Roll {
                user_id,
                max,
                result,
            } => Value::Array(vec![
                Value::Int(4),
                Value::Array(vec![
                    Value::Int(i64::from(*user_id)),
                    Value::Int(i64::from(*max)),
                    Value::Int(i64::from(*result)),
                ]),
            ]),
        }
    }
}

/// The wire `MultiplayerRoomState` enum values.
pub fn wire_room_state(room: &MultiplayerRoom) -> i64 {
    use nagoya_domain::MatchPhase;
    match room.phase {
        MatchPhase::Idle | MatchPhase::Results => 0, // Open
        MatchPhase::Countdown => 1,                  // WaitingForLoad
        MatchPhase::Playing => 2,                    // Playing
    }
}

/// Encode a full `MultiplayerRoom` snapshot (9 keys) for
/// `CreateRoom`/`JoinRoom` completions.
pub fn encode_room_snapshot(room: &MultiplayerRoom) -> Value {
    let users: Vec<Value> = room
        .players()
        .iter()
        .map(|(_, player)| encode_user(room, player))
        .collect();
    let host = room
        .player(room.host)
        .map(|player| encode_user(room, player))
        .unwrap_or(Value::Nil);
    let playlist: Vec<Value> = room.playlist.iter().map(encode_playlist_item).collect();
    let countdowns = match room.countdown {
        Some(countdown) => {
            let remaining_ticks =
                (countdown.starts_at.unix() - Timestamp::now().unix()).max(0) * TICKS_PER_SECOND;
            vec![encode_countdown(countdown.id, remaining_ticks)]
        }
        None => Vec::new(),
    };
    Value::Array(vec![
        Value::Int(room.id.0 as i64),
        Value::Int(wire_room_state(room)),
        encode_settings(&room.settings, room.current_item_id),
        Value::Array(users),
        host,
        encode_match_room_state(room),
        Value::Array(playlist),
        Value::Array(countdowns),
        Value::Int(0), // ChannelID: room chat is not bridged to a social channel (documented)
    ])
}
