//! Typed realtime room events (v0.7.0 follow-up).
//!
//! Contracts: osu-web @ `110e9d0` `RealtimeRoomEvent` event types,
//! `RoomsController@events`, `RealtimeRoomEventTransformer`, and
//! osu-server-spectator @ `69129dd` `MultiplayerEventDispatcher` /
//! `MatchStartedEventDetail`. Only the event types observed upstream are
//! modeled; unknown strings parsed from storage fail closed.

use std::collections::BTreeMap;

use nagoya_domain::{RoomId, Timestamp, UserId};

/// The event types stored in `multiplayer_realtime_room_events`
/// (`RealtimeRoomEvent::EVENT_TYPES`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RoomEventType {
    RoomCreated,
    RoomDisbanded,
    PlayerJoined,
    PlayerLeft,
    PlayerKicked,
    HostChanged,
    GameStarted,
    GameAborted,
    GameCompleted,
}

impl RoomEventType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::RoomCreated => "room_created",
            Self::RoomDisbanded => "room_disbanded",
            Self::PlayerJoined => "player_joined",
            Self::PlayerLeft => "player_left",
            Self::PlayerKicked => "player_kicked",
            Self::HostChanged => "host_changed",
            Self::GameStarted => "game_started",
            Self::GameAborted => "game_aborted",
            Self::GameCompleted => "game_completed",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "room_created" => Some(Self::RoomCreated),
            "room_disbanded" => Some(Self::RoomDisbanded),
            "player_joined" => Some(Self::PlayerJoined),
            "player_left" => Some(Self::PlayerLeft),
            "player_kicked" => Some(Self::PlayerKicked),
            "host_changed" => Some(Self::HostChanged),
            "game_started" => Some(Self::GameStarted),
            "game_aborted" => Some(Self::GameAborted),
            "game_completed" => Some(Self::GameCompleted),
            _ => None,
        }
    }
}

/// `MatchStartedEventDetail` (`room_type`, optional `slots` map
/// user → slot index, optional `teams` map user → `red`/`blue`; the
/// serializer uses the same field names). `started_at` is added by the
/// REST transformer from the event's `created_at` and is not stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchStartedDetail {
    pub room_type: String,
    pub slots: Option<BTreeMap<UserId, u8>>,
    pub teams: Option<BTreeMap<UserId, String>>,
}

/// Typed event detail payload. Only `game_started` carries detail in the
/// researched upstream contract.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoomEventDetail {
    MatchStarted(MatchStartedDetail),
}

/// A durable realtime room event row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomEvent {
    pub id: u64,
    pub room_id: RoomId,
    pub event_type: RoomEventType,
    pub playlist_item_id: Option<u64>,
    pub user_id: Option<UserId>,
    pub detail: Option<RoomEventDetail>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// The data required to record a room event. The adapter assigns `id`
/// and sets `updated_at = created_at`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewRoomEvent {
    pub room_id: RoomId,
    pub event_type: RoomEventType,
    pub playlist_item_id: Option<u64>,
    pub user_id: Option<UserId>,
    pub detail: Option<RoomEventDetail>,
    pub created_at: Timestamp,
}

/// Event log query for `GET /rooms/{id}/events`.
///
/// `after` takes precedence over `before`. With `after`, rows are
/// selected ascending (`id > after`); otherwise rows are selected
/// descending (`id < before` when present) and returned ascending after
/// reversing (osu-web `RoomsController@events`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoomEventQuery {
    pub limit: u32,
    pub after: Option<u64>,
    pub before: Option<u64>,
}

/// A page of events plus the overall room event id bounds
/// (`first_event_id`/`last_event_id`, `0` when no events exist).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomEventPage {
    pub events: Vec<RoomEvent>,
    pub first_event_id: u64,
    pub last_event_id: u64,
}

/// The events endpoint payload built by the service: the live room
/// snapshot, the page of events and overall bounds.
#[derive(Debug, Clone, PartialEq)]
pub struct RoomEvents {
    pub room: nagoya_domain::RoomSnapshot,
    pub events: Vec<RoomEvent>,
    pub first_event_id: u64,
    pub last_event_id: u64,
    /// Latest `game_started` event detail for each playlist item
    /// referenced by the page, for the `details` include.
    pub playlist_details: BTreeMap<u64, Option<RoomEvent>>,
}
