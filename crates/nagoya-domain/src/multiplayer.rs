//! Multiplayer rooms, slots and match state.
//!
//! The room and match model is transport-independent (ADR-0001): stable
//! and lazer rooms share this domain model while their wire
//! representations stay distinct at the gateways. The authoritative room
//! state is **ephemeral** (held by `nagoya-multiplayer::MultiplayerService`,
//! like presence); durable data (match results, room chat history) is
//! persisted through the `MultiplayerRepository` port.
//!
//! State machines (documented in `docs/protocol/multiplayer.md` and
//! ADR-0016; every transition is an explicit service operation with an
//! injected timestamp — no wall-clock reads inside the model):
//!
//! ```text
//! Room lifecycle:  Open ──delete/cleanup──> Closed
//!
//! Match phase:     Idle ──start_match──> Countdown ──begin_play──> Playing
//!                   │                       │                         │
//!                   │                       └──abort──> Idle          │
//!                   │                                                 │
//!                   └──────────────return_to_lobby──<── Results <─────┘
//!                                                  (all slots terminal)
//!
//! Slot occupancy:  Open ──join──> Occupied ──leave/kick──> Open
//!                  Locked (host toggle, not joinable)
//!
//! Slot readiness:  NotReady ──set_ready──> Ready ──start──> Playing
//!                  │                          │               │
//!                  │                     has_beatmap      Finished/Failed/
//!                  │                     required to       Skipped/NoMap
//!                  └────── beatmap change resets all ──────> (terminal)
//! ```

use crate::ids::{BeatmapId, RoomId, UserId};
use crate::mods::ModConfiguration;
use crate::ruleset::Ruleset;
use crate::time::Timestamp;

/// The number of player slots in a room. Bounded resource consumption;
/// matches the community-verified stable slot count (bancho.py
/// `app/objects/match.py` `Match.slots`, 16 entries).
pub const MAX_SLOTS: usize = 16;

/// A slot index within a room (`0..MAX_SLOTS`).
pub type SlotIndex = u8;

/// The lifecycle state of a multiplayer room.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoomState {
    /// The room is open: players can join (space and password permitting).
    Open,
    /// The room has been closed (deleted by the host/moderator or cleaned
    /// up after being empty past the idle TTL). Closed rooms are removed
    /// from discovery immediately.
    Closed,
}

/// The phase of the match played in a room.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchPhase {
    /// Waiting for players; joining, ready toggles and settings changes
    /// are accepted.
    Idle,
    /// The host started the match; the countdown is running. No join or
    /// settings changes are accepted (late join is rejected).
    Countdown,
    /// A play is in progress; per-slot score updates are accepted.
    Playing,
    /// All occupied slots reached a terminal state; scores are collected
    /// and the result was persisted. The host can return to [`Idle`].
    Results,
}

impl MatchPhase {
    /// Whether the room accepts membership changes in this phase.
    pub fn accepts_membership_changes(self) -> bool {
        matches!(self, Self::Idle | Self::Results)
    }

    /// Whether per-slot score updates are accepted in this phase.
    pub fn accepts_scores(self) -> bool {
        matches!(self, Self::Playing)
    }
}

/// The occupancy state of a slot.
#[derive(Debug, Clone, PartialEq)]
pub enum SlotState {
    /// Free; any eligible user may join into it.
    Open,
    /// Locked by the host; not joinable until unlocked.
    Locked,
    /// Occupied by a player.
    Occupied(PlayerSlot),
}

impl SlotState {
    /// The occupying user, when occupied.
    pub fn user_id(&self) -> Option<UserId> {
        match self {
            Self::Occupied(player) => Some(player.user_id),
            _ => None,
        }
    }

    pub fn is_open(&self) -> bool {
        matches!(self, Self::Open)
    }
}

/// A player occupying a slot.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerSlot {
    pub user_id: UserId,
    /// Ready state and play progress.
    pub readiness: Readiness,
    /// The team assignment (only meaningful when the room uses teams).
    pub team: Team,
    /// The player's own mod selection. When the room is not freemod, the
    /// room's required mods apply instead (enforced by the service).
    pub mods: ModConfiguration,
    /// Whether the player reported having the selected beatmap.
    pub has_beatmap: bool,
    /// Whether the player's client finished loading the beatmap.
    pub loaded: bool,
    /// Whether the player's session is currently connected. Disconnected
    /// players keep their slot for a reconnect grace period.
    pub connected: bool,
    /// When the player disconnected (grace-period bookkeeping; `None`
    /// while connected).
    pub disconnected_at: Option<Timestamp>,
    /// The live score reported during [`MatchPhase::Playing`].
    pub live_score: Option<SlotScore>,
}

impl PlayerSlot {
    /// Create a freshly joined player slot (not ready, no beatmap).
    pub fn new(user_id: UserId) -> Self {
        Self {
            user_id,
            readiness: Readiness::NotReady,
            team: Team::Neutral,
            mods: ModConfiguration::stable_nomod(),
            has_beatmap: false,
            loaded: false,
            connected: true,
            disconnected_at: None,
            live_score: None,
        }
    }

    /// Whether this slot is in a terminal play state (the play is over
    /// for this player).
    pub fn is_terminal(&self) -> bool {
        self.readiness.is_terminal()
    }
}

/// The readiness/progress state of an occupied slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Readiness {
    /// Joined, not ready.
    NotReady,
    /// Ready to play (requires `has_beatmap` at match start).
    Ready,
    /// The match started; the player is playing.
    Playing,
    /// Finished the play normally.
    Finished,
    /// Failed the play (including leaving mid-play).
    Failed,
    /// Skipped the play.
    Skipped,
    /// No beatmap: reported while idle (the slot shows the no-map
    /// status), or did not have the beatmap when the match started.
    NoMap,
}

impl Readiness {
    /// Terminal states: the player's play is over and a score (or
    /// forfeit) can be collected.
    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Finished | Self::Failed | Self::Skipped | Self::NoMap
        )
    }

    /// Stable storage/string form.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotReady => "not-ready",
            Self::Ready => "ready",
            Self::Playing => "playing",
            Self::Finished => "finished",
            Self::Failed => "failed",
            Self::Skipped => "skipped",
            Self::NoMap => "no-map",
        }
    }

    /// Parse the storage/string form.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "not-ready" => Some(Self::NotReady),
            "ready" => Some(Self::Ready),
            "playing" => Some(Self::Playing),
            "finished" => Some(Self::Finished),
            "failed" => Some(Self::Failed),
            "skipped" => Some(Self::Skipped),
            "no-map" => Some(Self::NoMap),
            _ => None,
        }
    }
}

/// A team assignment within a room.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Team {
    Neutral,
    Blue,
    Red,
}

impl Team {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Neutral => "neutral",
            Self::Blue => "blue",
            Self::Red => "red",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "neutral" => Some(Self::Neutral),
            "blue" => Some(Self::Blue),
            "red" => Some(Self::Red),
            _ => None,
        }
    }
}

/// How teams are used in a room.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TeamMode {
    /// Every player for themselves (teams are cosmetic/neutral).
    HeadToHead,
    /// Blue vs red team comparison.
    TeamVsTeam,
}

impl TeamMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::HeadToHead => "head-to-head",
            Self::TeamVsTeam => "team-vs-team",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "head-to-head" => Some(Self::HeadToHead),
            "team-vs-team" => Some(Self::TeamVsTeam),
            _ => None,
        }
    }
}

/// How a match winner is determined.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WinCondition {
    /// Highest total score wins.
    Score,
    /// Highest accuracy wins.
    Accuracy,
    /// Most combo wins.
    Combo,
    /// ScoreV2 ranking wins.
    ScoreV2,
}

impl WinCondition {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Score => "score",
            Self::Accuracy => "accuracy",
            Self::Combo => "combo",
            Self::ScoreV2 => "score-v2",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "score" => Some(Self::Score),
            "accuracy" => Some(Self::Accuracy),
            "combo" => Some(Self::Combo),
            "score-v2" => Some(Self::ScoreV2),
            _ => None,
        }
    }
}

/// A live score reported by a player during a play.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SlotScore {
    /// Total score.
    pub total_score: u64,
    /// Accuracy, 0.0–1.0.
    pub accuracy: f64,
    /// Maximum combo achieved.
    pub max_combo: u32,
    /// Current combo.
    pub combo: u32,
    /// Count of misses (used by several win conditions).
    pub misses: u32,
}

impl SlotScore {
    /// Validate a client-reported score. Bounded and finite (project
    /// requirements: bounded inputs, no NaN poisoning of match state).
    pub fn validate(&self) -> bool {
        self.accuracy.is_finite()
            && (0.0..=1.0).contains(&self.accuracy)
            && self.total_score <= 2_000_000_000_000
            && self.max_combo <= 1_000_000
            && self.combo <= self.max_combo
    }

    /// The comparison key for [`WinCondition`].
    pub fn win_key(&self, condition: WinCondition) -> f64 {
        match condition {
            WinCondition::Score | WinCondition::ScoreV2 => self.total_score as f64,
            WinCondition::Accuracy => self.accuracy,
            WinCondition::Combo => self.max_combo as f64,
        }
    }
}

/// The settings of a room, changeable by the host while idle.
#[derive(Debug, Clone, PartialEq)]
pub struct RoomSettings {
    /// Room name (discovery display).
    pub name: String,
    /// Optional join password. `None` means a public, password-less room.
    pub password: Option<String>,
    /// The ruleset played in this room.
    pub ruleset: Ruleset,
    /// The selected beatmap (difficulty ID), if any.
    pub beatmap_id: Option<BeatmapId>,
    /// Mods required of every player. When `freemod` is set, players
    /// choose their own mods on top of (or instead of) these per the
    /// service policy.
    pub required_mods: ModConfiguration,
    /// Whether players may select their own mods.
    pub freemod: bool,
    /// Team usage.
    pub team_mode: TeamMode,
    /// How the winner is determined.
    pub win_condition: WinCondition,
}

impl RoomSettings {
    /// Maximum room name length in characters.
    pub const MAX_NAME_LEN: usize = 64;
    /// Maximum password length in characters.
    pub const MAX_PASSWORD_LEN: usize = 64;

    /// Default settings for a new room.
    pub fn new(name: String) -> Self {
        Self {
            name,
            password: None,
            ruleset: Ruleset::Osu,
            beatmap_id: None,
            required_mods: ModConfiguration::stable_nomod(),
            freemod: false,
            team_mode: TeamMode::HeadToHead,
            win_condition: WinCondition::Score,
        }
    }

    /// Validate name and password bounds (control characters rejected).
    pub fn validate(&self) -> Result<(), RoomSettingsError> {
        let name_len = self.name.chars().count();
        if name_len == 0 || name_len > Self::MAX_NAME_LEN {
            return Err(RoomSettingsError::BadNameLength {
                max: Self::MAX_NAME_LEN,
                actual: name_len,
            });
        }
        if self.name.chars().any(|c| c.is_control()) {
            return Err(RoomSettingsError::ControlCharacters);
        }
        Self::validate_password(self.password.as_deref())
    }

    /// Validate a room password on its own (length bound and control
    /// character rejection). Used by [`Self::validate`] and by the
    /// service's dedicated password-change operation so both enforce
    /// the same rules.
    pub fn validate_password(password: Option<&str>) -> Result<(), RoomSettingsError> {
        if let Some(password) = password {
            let len = password.chars().count();
            if len > Self::MAX_PASSWORD_LEN {
                return Err(RoomSettingsError::BadPasswordLength {
                    max: Self::MAX_PASSWORD_LEN,
                    actual: len,
                });
            }
            if password.chars().any(|c| c.is_control()) {
                return Err(RoomSettingsError::ControlCharacters);
            }
        }
        Ok(())
    }

    /// Whether the room is private (password-protected). Private rooms
    /// are hidden from public discovery.
    pub fn is_private(&self) -> bool {
        self.password.is_some()
    }
}

/// Room settings validation failures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoomSettingsError {
    BadNameLength { max: usize, actual: usize },
    BadPasswordLength { max: usize, actual: usize },
    ControlCharacters,
}

impl std::fmt::Display for RoomSettingsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadNameLength { max, actual } => {
                write!(
                    f,
                    "room name length {actual} outside allowed range 1..={max}"
                )
            }
            Self::BadPasswordLength { max, actual } => write!(
                f,
                "room password length {actual} exceeds the {max} character limit"
            ),
            Self::ControlCharacters => {
                f.write_str("room name or password contains control characters")
            }
        }
    }
}

impl std::error::Error for RoomSettingsError {}

/// A multiplayer room: the authoritative ephemeral state.
#[derive(Debug, Clone, PartialEq)]
pub struct MultiplayerRoom {
    pub id: RoomId,
    pub host: UserId,
    pub settings: RoomSettings,
    pub state: RoomState,
    pub phase: MatchPhase,
    /// Fixed-size slot array; index is the slot index.
    pub slots: Vec<SlotState>,
    /// When the current countdown started (phase `Countdown`), and when
    /// play begins (`starts_at`).
    pub countdown: Option<MatchCountdown>,
    /// When the current play started (phase `Playing`/`Results`).
    pub started_at: Option<Timestamp>,
    pub created_at: Timestamp,
    /// Last activity (any operation) — used by idle cleanup.
    pub last_activity: Timestamp,
    /// Set when the room became empty (all slots open/locked); the
    /// cleanup task closes the room after the empty TTL.
    pub empty_since: Option<Timestamp>,
    /// Players who left (or were removed) mid-play. Their slot data is
    /// retained so the match result still records their forfeit (as
    /// `Failed` with their last live score) when the match finalizes.
    /// Cleared on abort, return-to-lobby and beatmap changes.
    pub forfeited: Vec<(SlotIndex, PlayerSlot)>,
    /// Whether the loading barrier (`AllPlayersLoaded`) was already
    /// released for the current round. Guards against duplicate
    /// release on repeated load reports; reset when a new round
    /// begins and when the room returns to idle.
    pub loading_released: bool,
}

/// Countdown bookkeeping for a started match.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MatchCountdown {
    /// When the host requested the start.
    pub requested_at: Timestamp,
    /// When play begins (requested_at + configured countdown seconds).
    pub starts_at: Timestamp,
}

impl MultiplayerRoom {
    /// Create a new open room with all slots open and the host in slot 0.
    pub fn new(id: RoomId, host: UserId, settings: RoomSettings, at: Timestamp) -> Self {
        let mut slots = vec![SlotState::Open; MAX_SLOTS];
        slots[0] = SlotState::Occupied(PlayerSlot::new(host));
        Self {
            id,
            host,
            settings,
            state: RoomState::Open,
            phase: MatchPhase::Idle,
            slots,
            countdown: None,
            started_at: None,
            created_at: at,
            last_activity: at,
            empty_since: None,
            forfeited: Vec::new(),
            loading_released: false,
        }
    }

    /// The occupied slots as (index, player) pairs, in slot order.
    pub fn players(&self) -> Vec<(SlotIndex, &PlayerSlot)> {
        self.slots
            .iter()
            .enumerate()
            .filter_map(|(i, s)| match s {
                SlotState::Occupied(p) => Some((i as SlotIndex, p)),
                _ => None,
            })
            .collect()
    }

    /// The user IDs of all occupied slots, in slot order.
    pub fn participant_ids(&self) -> Vec<UserId> {
        self.players().iter().map(|(_, p)| p.user_id).collect()
    }

    /// The slot index occupied by `user_id`, if any.
    pub fn slot_of(&self, user_id: UserId) -> Option<SlotIndex> {
        self.players()
            .iter()
            .find(|(_, p)| p.user_id == user_id)
            .map(|(i, _)| *i)
    }

    /// The player occupying `user_id`'s slot, if any.
    pub fn player(&self, user_id: UserId) -> Option<&PlayerSlot> {
        self.slot_of(user_id)
            .and_then(|i| self.slots[i as usize].user_id().map(|_| i))
            .and_then(|i| match &self.slots[i as usize] {
                SlotState::Occupied(p) => Some(p),
                _ => None,
            })
    }

    /// Mutable variant of [`Self::player`].
    pub fn player_mut(&mut self, user_id: UserId) -> Option<&mut PlayerSlot> {
        let index = self.slot_of(user_id)?;
        match &mut self.slots[index as usize] {
            SlotState::Occupied(p) => Some(p),
            _ => None,
        }
    }

    /// The first open slot index, if any.
    pub fn first_open_slot(&self) -> Option<SlotIndex> {
        self.slots
            .iter()
            .position(|s| s.is_open())
            .map(|i| i as SlotIndex)
    }

    /// The number of occupied slots.
    pub fn player_count(&self) -> usize {
        self.slots
            .iter()
            .filter(|s| matches!(s, SlotState::Occupied(_)))
            .count()
    }

    /// Whether no player occupies any slot.
    pub fn is_empty(&self) -> bool {
        self.player_count() == 0
    }

    /// Whether every occupied slot is ready and has the beatmap (the
    /// match-start requirement).
    pub fn all_ready(&self) -> bool {
        let players = self.players();
        !players.is_empty()
            && players
                .iter()
                .all(|(_, p)| p.readiness == Readiness::Ready && p.has_beatmap)
    }

    /// Whether every occupied slot reached a terminal state (the
    /// results requirement).
    pub fn all_terminal(&self) -> bool {
        let players = self.players();
        !players.is_empty() && players.iter().all(|(_, p)| p.is_terminal())
    }

    /// The deterministic host-migration target: the occupied slot with
    /// the lowest slot index (excluding `exclude`, used when the current
    /// host leaves). Returns `None` when no player remains.
    pub fn next_host(&self, exclude: Option<UserId>) -> Option<UserId> {
        self.players()
            .iter()
            .map(|(_, p)| p.user_id)
            .find(|id| Some(*id) != exclude)
    }

    /// A discovery/details snapshot of this room.
    pub fn snapshot(&self) -> RoomSnapshot {
        RoomSnapshot {
            id: self.id,
            name: self.settings.name.clone(),
            host: self.host,
            ruleset: self.settings.ruleset,
            beatmap_id: self.settings.beatmap_id,
            phase: self.phase,
            state: self.state,
            is_private: self.settings.is_private(),
            player_count: self.player_count() as u32,
            max_slots: MAX_SLOTS as u32,
            team_mode: self.settings.team_mode,
            win_condition: self.settings.win_condition,
            freemod: self.settings.freemod,
            required_mods: self.settings.required_mods.clone(),
            created_at: self.created_at,
        }
    }
}

/// A transport-independent room summary for discovery and details
/// responses. Passwords and slot-level detail are deliberately excluded;
/// gateways render their wire formats from this plus the full room for
/// participants.
#[derive(Debug, Clone, PartialEq)]
pub struct RoomSnapshot {
    pub id: RoomId,
    pub name: String,
    pub host: UserId,
    pub ruleset: Ruleset,
    pub beatmap_id: Option<BeatmapId>,
    pub phase: MatchPhase,
    pub state: RoomState,
    pub is_private: bool,
    pub player_count: u32,
    pub max_slots: u32,
    pub team_mode: TeamMode,
    pub win_condition: WinCondition,
    pub freemod: bool,
    pub required_mods: ModConfiguration,
    pub created_at: Timestamp,
}

/// A persisted room chat message (durable history; live delivery goes
/// through the multiplayer router).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomChatMessage {
    pub id: u64,
    pub room_id: RoomId,
    pub sender_id: UserId,
    pub content: String,
    pub sent_at: Timestamp,
}

/// One player's entry in a persisted match result.
#[derive(Debug, Clone, PartialEq)]
pub struct MatchScoreEntry {
    pub user_id: UserId,
    pub slot: SlotIndex,
    pub team: Team,
    pub mods: ModConfiguration,
    /// Final score, when the player finished (or reported one before
    /// failing/skipping). `None` for NoMap/forfeit without a score.
    pub score: Option<SlotScore>,
    pub readiness: Readiness,
    /// 1-based placement by the room's win condition (deterministic:
    /// ties broken by lower slot index).
    pub placement: u32,
}

/// A persisted match result (durable; written transactionally with its
/// entries when a match reaches [`MatchPhase::Results`]).
#[derive(Debug, Clone, PartialEq)]
pub struct MatchResult {
    pub id: u64,
    pub room_id: RoomId,
    pub room_name: String,
    pub ruleset: Ruleset,
    pub beatmap_id: Option<BeatmapId>,
    pub team_mode: TeamMode,
    pub win_condition: WinCondition,
    pub started_at: Timestamp,
    pub ended_at: Timestamp,
    pub entries: Vec<MatchScoreEntry>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uid(id: i32) -> UserId {
        UserId::new(id).unwrap()
    }

    fn room() -> MultiplayerRoom {
        MultiplayerRoom::new(
            RoomId(1),
            uid(10),
            RoomSettings::new("test".to_owned()),
            Timestamp::from_unix(1000),
        )
    }

    #[test]
    fn new_room_has_host_in_slot_zero_and_open_slots() {
        let room = room();
        assert_eq!(room.host, uid(10));
        assert_eq!(room.phase, MatchPhase::Idle);
        assert_eq!(room.state, RoomState::Open);
        assert_eq!(room.player_count(), 1);
        assert_eq!(room.slot_of(uid(10)), Some(0));
        assert_eq!(room.first_open_slot(), Some(1));
        assert!(!room.is_empty());
    }

    #[test]
    fn host_migration_prefers_lowest_occupied_slot() {
        let mut room = room();
        // Join users 11 and 12 into slots 1 and 2.
        room.slots[1] = SlotState::Occupied(PlayerSlot::new(uid(11)));
        room.slots[2] = SlotState::Occupied(PlayerSlot::new(uid(12)));
        assert_eq!(room.next_host(Some(uid(10))), Some(uid(11)));
        assert_eq!(room.next_host(Some(uid(11))), Some(uid(10)));
        // No players left but the excluded one.
        room.slots[1] = SlotState::Open;
        room.slots[2] = SlotState::Open;
        assert_eq!(room.next_host(Some(uid(10))), None);
    }

    #[test]
    fn all_ready_requires_ready_and_beatmap() {
        let mut room = room();
        assert!(!room.all_ready()); // host not ready
        {
            let host = room.player_mut(uid(10)).unwrap();
            host.readiness = Readiness::Ready;
            host.has_beatmap = false;
        }
        assert!(!room.all_ready()); // no beatmap
        {
            let host = room.player_mut(uid(10)).unwrap();
            host.has_beatmap = true;
        }
        assert!(room.all_ready());
    }

    #[test]
    fn settings_validation_bounds() {
        let mut settings = RoomSettings::new("ok".to_owned());
        assert!(settings.validate().is_ok());
        settings.name = "x".repeat(65);
        assert!(settings.validate().is_err());
        settings.name = "ok".to_owned();
        settings.password = Some("p".repeat(65));
        assert!(settings.validate().is_err());
        settings.password = Some("a\u{0}b".to_owned());
        assert!(settings.validate().is_err());
    }

    #[test]
    fn slot_score_validation_rejects_nan_and_out_of_range() {
        let good = SlotScore {
            total_score: 1_000_000,
            accuracy: 0.98,
            max_combo: 500,
            combo: 500,
            misses: 1,
        };
        assert!(good.validate());
        let nan = SlotScore {
            accuracy: f64::NAN,
            ..good
        };
        assert!(!nan.validate());
        let over = SlotScore {
            accuracy: 1.5,
            ..good
        };
        assert!(!over.validate());
        let bad_combo = SlotScore { combo: 600, ..good };
        assert!(!bad_combo.validate());
    }

    #[test]
    fn win_key_follows_condition() {
        let score = SlotScore {
            total_score: 500_000,
            accuracy: 0.95,
            max_combo: 300,
            combo: 300,
            misses: 0,
        };
        assert_eq!(score.win_key(WinCondition::Score), 500_000.0);
        assert_eq!(score.win_key(WinCondition::Accuracy), 0.95);
        assert_eq!(score.win_key(WinCondition::Combo), 300.0);
    }
}
