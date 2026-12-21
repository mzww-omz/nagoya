//! Multiplayer room endpoints (v0.6.0): `GET /api/v2/rooms` and
//! `GET /api/v2/rooms/{id}`, backed by the shared
//! `nagoya-multiplayer::MultiplayerService`.
//!
//! Contracts (primary evidence):
//! - ppy/osu-web @ `110e9d0` `routes/web.php`
//!   `Route::apiResource('rooms', 'Multiplayer\\RoomsController', ...)`
//!   and `app/Transformers/Multiplayer/RoomTransformer.php` (field
//!   list), `app/Http/Controllers/Multiplayer/RoomsController.php`
//!   (`index` returns a bare array at the current API version; `show`
//!   returns the room object directly).
//! - ppy/osu @ `88a1332` `osu.Game/Online/Rooms/Room.cs` (the JSON
//!   properties the pinned client deserializes: `id`, `name`,
//!   `description`, `has_password`, `host`, `category`, `duration`,
//!   `starts_at`, `ends_at`, `max_participants`, `participant_count`,
//!   `type`, `queue_mode`, `status`, `channel_id`, `playlist`, ...)
//!   and `GetRoomsRequest`/`GetRoomRequest` (`rooms`, `rooms/{id}`).
//! - osu-web `database/migrations/` multiplayer_rooms enums:
//!   `type` ∈ {playlists, head_to_head, team_versus, matchmaking,
//!   ranked_play}, `category` ∈ {normal, spotlight, ...},
//!   `status` ∈ {idle, playing}, `queue_mode` ∈ {host_only,
//!   all_players, all_players_round_robin}.
//!
//! Documented deviations (ADR-0016, docs/protocol/multiplayer.md):
//! - Nagoya rooms are single-beatmap, host-driven rooms; the lazer
//!   playlist model is not implemented, so `playlist` is an empty
//!   array and playlist-related includes are null.
//! - `type` maps the Nagoya team mode (`head_to_head` / `team_versus`);
//!   `category` is always `normal`; `queue_mode` is always `host_only`;
//!   `status` maps the match phase (`playing` while a play is in
//!   progress, else `idle`).
//! - `channel_id` is null: room chat is room-scoped in the
//!   multiplayer service, not bridged to a social channel yet.
//! - `ends_at`/`duration` are null: Nagoya rooms are open-ended and
//!   closed by cleanup, not by a scheduled end time.
//! - The realtime room state sync (SignalR `/multiplayer` hub,
//!   MessagePack positional serialization per ppy/osu-server-spectator
//!   @ `69129dd`) is NOT implemented; the hub answers an honest 404.
//!   REST discovery/details are the implemented surface.

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::Serialize;

use nagoya_domain::{MatchPhase, RoomId, RoomSnapshot, TeamMode, UserId};
use nagoya_multiplayer::RoomFilter;

use crate::oauth::LazerGatewayState;

/// `GET /api/v2/rooms` — room discovery. The `mode` query parameter
/// (ruleset short name) and `status` (`idle`/`playing`) are honored
/// where they map to Nagoya semantics; unknown values fail closed
/// (empty result) rather than being guessed.
pub async fn list_rooms(
    State(state): State<Arc<LazerGatewayState>>,
    Query(query): Query<std::collections::HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let session = match crate::chat::authenticate(&state, &headers).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let Some(multiplayer) = &state.multiplayer else {
        return StatusCode::NOT_FOUND.into_response();
    };

    let mut filter = RoomFilter {
        ruleset: None,
        query: None,
        limit: 50,
    };
    if let Some(mode) = query.get("mode") {
        filter.ruleset = nagoya_domain::Ruleset::from_lazer_short_name(mode);
        if filter.ruleset.is_none() {
            // Unknown ruleset: fail closed with an empty listing.
            return (StatusCode::OK, axum::Json(Vec::<RoomJson>::new())).into_response();
        }
    }
    // osu-web also filters by `category`; Nagoya rooms are all
    // category `normal`, so only `status` needs post-filtering.
    let status_filter = query.get("status").map(String::as_str);

    let rooms = match multiplayer.list_rooms(session.user_id, &filter).await {
        Ok(rooms) => rooms,
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    let mut json = Vec::with_capacity(rooms.len());
    for room in rooms.iter().filter(|room| match status_filter {
        Some("playing") => room.phase == MatchPhase::Playing,
        Some("idle") => room.phase != MatchPhase::Playing,
        Some(_) => false, // unknown status: fail closed
        None => true,
    }) {
        json.push(room_json(state.as_ref(), room).await);
    }
    (StatusCode::OK, axum::Json(json)).into_response()
}

/// `GET /api/v2/rooms/{id}` — room details. Private rooms are hidden
/// from non-participants by the service (404), matching osu-web's
/// authorization.
pub async fn get_room(
    State(state): State<Arc<LazerGatewayState>>,
    Path(room_id): Path<u64>,
    headers: HeaderMap,
) -> Response {
    let session = match crate::chat::authenticate(&state, &headers).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let Some(multiplayer) = &state.multiplayer else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match multiplayer.get_room(session.user_id, RoomId(room_id)).await {
        Ok(room) => {
            let json = room_json(state.as_ref(), &room).await;
            (StatusCode::OK, axum::Json(json)).into_response()
        }
        Err(nagoya_multiplayer::MultiplayerError::NotFound) => {
            StatusCode::NOT_FOUND.into_response()
        }
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

/// The room JSON shape the pinned lazer client deserializes
/// (ppy/osu @ `88a1332` `osu.Game/Online/Rooms/Room.cs`).
#[derive(Debug, Serialize)]
pub(crate) struct RoomJson {
    id: u64,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    has_password: bool,
    host: HostJson,
    category: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    duration: Option<i64>,
    starts_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    ends_at: Option<String>,
    max_participants: u32,
    participant_count: u32,
    #[serde(rename = "type")]
    kind: &'static str,
    queue_mode: &'static str,
    status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    channel_id: Option<u64>,
    playlist: Vec<()>,
    pinned: bool,
    auto_skip: bool,
}

#[derive(Debug, Serialize)]
pub(crate) struct HostJson {
    id: i32,
    username: String,
}

async fn host_json(state: &LazerGatewayState, user_id: UserId) -> HostJson {
    // Best-effort username resolution: the listing must not fail
    // because a user row is temporarily unavailable.
    let username = state
        .accounts
        .find_user(user_id)
        .await
        .ok()
        .flatten()
        .map(|user| user.username.to_string())
        .unwrap_or_default();
    HostJson {
        id: user_id.get(),
        username,
    }
}

async fn room_json(state: &LazerGatewayState, room: &RoomSnapshot) -> RoomJson {
    RoomJson {
        id: room.id.0,
        name: room.name.clone(),
        description: None,
        has_password: room.is_private,
        host: host_json(state, room.host).await,
        category: "normal",
        duration: None,
        starts_at: format!("{}+00:00", crate::me::unix_to_iso(room.created_at.unix())),
        ends_at: None,
        max_participants: room.max_slots,
        participant_count: room.player_count,
        kind: match room.team_mode {
            TeamMode::HeadToHead => "head_to_head",
            TeamMode::TeamVsTeam => "team_versus",
        },
        queue_mode: "host_only",
        status: if room.phase == MatchPhase::Playing {
            "playing"
        } else {
            "idle"
        },
        channel_id: None,
        playlist: Vec::new(),
        pinned: false,
        auto_skip: false,
    }
}
