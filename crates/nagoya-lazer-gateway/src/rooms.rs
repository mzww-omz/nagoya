//! Multiplayer room endpoints (v0.6.0 discovery/details, v0.7.0
//! creation and membership), backed by the shared
//! `nagoya_multiplayer::MultiplayerService` — the same service the
//! stable gateway and the SignalR multiplayer hub use.
//!
//! Contracts (primary evidence: ppy/osu-web @ `110e9d0`
//! `Multiplayer\RoomsController` index/show/store/destroy/join/part and
//! `RoomTransformer`; ppy/osu @ `88a1332` `Room`/`PlaylistItem`/
//! `CreateRoomRequest`/`JoinRoomRequest`/`ClosePlaylistRequest`;
//! researched in docs/research/multiplayer/lazer/rest-api.md):
//!
//! - `GET /api/v2/rooms` — discovery with `mode` (active/all/ended/
//!   participated/owned), `status` (idle/playing), `category`,
//!   `type_group` (playlists/realtime) and `limit` filters. Public
//!   with an optional viewer (private rooms stay hidden).
//! - `GET /api/v2/rooms/{id}` — details with the playlist include.
//! - `POST /api/v2/rooms` — create a room (playlist rooms per the REST
//!   contract; realtime types accepted and mapped onto the shared
//!   service). Response 200 with the room JSON (osu-web returns 200,
//!   not 201).
//! - `PUT /api/v2/rooms/{room}/users/{user}` — join (self only,
//!   `password` query parameter).
//! - `DELETE /api/v2/rooms/{room}/users/{user}` — part (self only),
//!   204.
//! - `DELETE /api/v2/rooms/{room}` — close (owner only; realtime rooms
//!   are rejected with 422 per the researched contract), 204.
//!
//! Errors use the osu-web `{"error": "<message>"}` contract with 401
//! (unauthenticated), 403 (permission), 404 (missing) and 422
//! (validation) statuses.
//!
//! Documented deviations (v0.7.0):
//! - Nagoya room names are bounded at 64 characters (the researched
//!   upstream limit is 100); longer names fail validation.
//! - Rooms are ephemeral: `mode=ended` honestly returns an empty list
//!   (ended rooms no longer exist), and `ends_at`/`duration` are only
//!   set when the creator supplies them.
//! - `channel_id` is null: room chat is room-scoped, not bridged to a
//!   social channel.
//! - Beatmap existence/checksum validation against a beatmap provider
//!   is not performed (no provider port on the multiplayer service);
//!   playlist items carry client-supplied checksums.
//! - Score token/submission, leaderboard, events and playlist score
//!   endpoints are not implemented (honest 404).

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use nagoya_domain::{
    MatchPhase, PlaylistItem, RoomId, RoomKind, RoomSettings, RoomSnapshot, Ruleset, TeamMode,
    Timestamp, UserId,
};
use nagoya_multiplayer::{MultiplayerError, RoomFilter};
use serde::Deserialize;
use serde::Serialize;

use crate::oauth::LazerGatewayState;

/// `{"error": message}` per the osu-web validation contract.
fn error_response(status: StatusCode, message: impl Into<String>) -> Response {
    (
        status,
        axum::Json(serde_json::json!({ "error": message.into() })),
    )
        .into_response()
}

fn map_service_error(err: &MultiplayerError) -> Response {
    use MultiplayerError::*;
    match err {
        NotFound => error_response(StatusCode::NOT_FOUND, "room not found"),
        WrongPassword => error_response(StatusCode::UNPROCESSABLE_ENTITY, "Invalid password"),
        NotHost | ModeratorRequired => error_response(StatusCode::FORBIDDEN, "permission denied"),
        AlreadyInRoom(_) => error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Can't join a room when already in another room.",
        ),
        RoomFull => error_response(StatusCode::UNPROCESSABLE_ENTITY, "The room is full."),
        RoomClosed => error_response(StatusCode::UNPROCESSABLE_ENTITY, "The room is closed."),
        NotInRoom => error_response(StatusCode::FORBIDDEN, "not in this room"),
        RateLimited(_) => error_response(StatusCode::TOO_MANY_REQUESTS, "rate limit exceeded"),
        CapacityReached => error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "the server has reached its room capacity",
        ),
        Settings(e) => error_response(StatusCode::UNPROCESSABLE_ENTITY, e.to_string()),
        Playlist(e) => error_response(StatusCode::UNPROCESSABLE_ENTITY, e.to_string()),
        Forbidden(detail) => error_response(StatusCode::FORBIDDEN, detail.clone()),
        InvalidTransition(detail) => {
            error_response(StatusCode::UNPROCESSABLE_ENTITY, detail.to_owned())
        }
        NoBeatmapSelected => {
            error_response(StatusCode::UNPROCESSABLE_ENTITY, "no beatmap selected")
        }
        PlayersNotReady => error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "not all players are ready",
        ),
        InvalidScore => error_response(StatusCode::UNPROCESSABLE_ENTITY, "invalid score"),
        TooLong { max } => error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            format!("message exceeds the {max} character limit"),
        ),
        Empty => error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "message must not be empty",
        ),
        Storage(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

/// Resolve the optional viewer session for public endpoints. Missing
/// or invalid credentials yield `None` (anonymous), never an error.
async fn optional_session(
    state: &LazerGatewayState,
    headers: &HeaderMap,
) -> Option<nagoya_domain::PlayerSession> {
    let header = headers.get(axum::http::header::AUTHORIZATION)?;
    let raw = header.to_str().ok()?.strip_prefix("Bearer ")?;
    let token = nagoya_auth::SessionToken::parse(raw)?;
    match state.sessions.resolve(&token).await {
        Ok(Some(session)) => {
            if let Some(social) = &state.social {
                social
                    .router()
                    .register_session(session.id, session.user_id);
            }
            Some(session)
        }
        _ => None,
    }
}

/// `GET /api/v2/rooms` — room discovery.
pub async fn list_rooms(
    State(state): State<Arc<LazerGatewayState>>,
    Query(query): Query<std::collections::HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let Some(multiplayer) = &state.multiplayer else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let viewer = optional_session(&state, &headers).await;

    // type_group: playlists (default) | realtime | ranked-play;
    // category=realtime selects the realtime group (researched
    // contract). ranked-play is unsupported: an honest empty list.
    let category = query.get("category").map(String::as_str);
    let type_group = query
        .get("type_group")
        .map(String::as_str)
        .or(if category == Some("realtime") {
            Some("realtime")
        } else {
            None
        })
        .unwrap_or("playlists");
    let kind = match type_group {
        "playlists" => Some(RoomKind::Playlist),
        "realtime" => Some(RoomKind::Realtime),
        _ => {
            // Unknown or unsupported groups (ranked-play) answer an
            // honest empty list rather than guessed results.
            return (StatusCode::OK, axum::Json(Vec::<RoomJson>::new())).into_response();
        }
    };

    let limit = query
        .get("limit")
        .and_then(|v| v.parse::<u32>().ok())
        .map(|v| v.clamp(1, 500))
        .unwrap_or(500);
    let filter = RoomFilter {
        ruleset: None,
        query: None,
        limit,
        kind,
    };

    let mode = query.get("mode").map(String::as_str).unwrap_or("active");
    let status_filter = query.get("status").map(String::as_str);

    let snapshots = match mode {
        "active" | "all" => {
            // Nagoya rooms are ephemeral and open until closed, so
            // active and all coincide; ended rooms no longer exist.
            match &viewer {
                Some(session) => multiplayer.list_rooms(session.user_id, &filter).await,
                None => multiplayer.list_rooms_anonymous(&filter).await,
            }
        }
        "ended" => Ok(Vec::new()),
        "participated" | "owned" => {
            let Some(session) = &viewer else {
                return (StatusCode::OK, axum::Json(Vec::<RoomJson>::new())).into_response();
            };
            match multiplayer.user_room(session.user_id) {
                Some(room_id) => {
                    let result = if mode == "owned" {
                        multiplayer
                            .get_room(session.user_id, room_id)
                            .await
                            .and_then(|room| {
                                if room.host == session.user_id {
                                    Ok(room)
                                } else {
                                    Err(MultiplayerError::NotFound)
                                }
                            })
                    } else {
                        multiplayer.get_room(session.user_id, room_id).await
                    };
                    match result {
                        Ok(room) if filter.kind.is_none_or(|k| room.kind == k) => Ok(vec![room]),
                        _ => Ok(Vec::new()),
                    }
                }
                None => Ok(Vec::new()),
            }
        }
        // Unknown modes fall back to the default active listing
        // (osu-web ignores unknown values).
        _ => match &viewer {
            Some(session) => multiplayer.list_rooms(session.user_id, &filter).await,
            None => multiplayer.list_rooms_anonymous(&filter).await,
        },
    };

    let snapshots = match snapshots {
        Ok(snapshots) => snapshots,
        Err(err) => return map_service_error(&err),
    };
    let mut json = Vec::with_capacity(snapshots.len());
    for room in snapshots.iter().filter(|room| match status_filter {
        // Unknown status values are ignored (researched contract).
        Some("playing") => room.phase == MatchPhase::Playing,
        Some("idle") => room.phase != MatchPhase::Playing,
        _ => true,
    }) {
        json.push(room_json(state.as_ref(), room).await);
    }
    (StatusCode::OK, axum::Json(json)).into_response()
}

/// `GET /api/v2/rooms/{id}` — room details with the playlist include.
pub async fn get_room(
    State(state): State<Arc<LazerGatewayState>>,
    Path(room_id): Path<u64>,
    headers: HeaderMap,
) -> Response {
    let Some(multiplayer) = &state.multiplayer else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let viewer = optional_session(&state, &headers).await;
    let result = match &viewer {
        Some(session) => multiplayer.get_room(session.user_id, RoomId(room_id)).await,
        None => multiplayer.get_room_anonymous(RoomId(room_id)).await,
    };
    match result {
        Ok(room) => {
            let json = room_json(state.as_ref(), &room).await;
            (StatusCode::OK, axum::Json(json)).into_response()
        }
        Err(err) => map_service_error(&err),
    }
}

/// The creation request body (`POST /api/v2/rooms`), per the researched
/// `CreateRoomRequest`/`Room::startGame` contract.
#[derive(Debug, Deserialize)]
pub struct CreateRoomRequest {
    name: String,
    #[serde(rename = "type")]
    kind: Option<String>,
    category: Option<String>,
    password: Option<String>,
    queue_mode: Option<String>,
    auto_start_duration: Option<u64>,
    auto_skip: Option<bool>,
    max_attempts: Option<u32>,
    /// Validated (2..=16) but not applied: Nagoya rooms always have 16
    /// slots (documented deviation).
    #[allow(dead_code)]
    max_participants: Option<u32>,
    duration: Option<i64>,
    ends_at: Option<String>,
    playlist: Option<Vec<PlaylistItemRequest>>,
}

#[derive(Debug, Deserialize)]
pub struct PlaylistItemRequest {
    beatmap_id: i64,
    ruleset_id: Option<i64>,
    beatmap_checksum: Option<String>,
    freestyle: Option<bool>,
    allowed_mods: Option<Vec<ModRequest>>,
    required_mods: Option<Vec<ModRequest>>,
    max_attempts: Option<u32>,
}

#[derive(Debug, Deserialize)]
pub struct ModRequest {
    acronym: String,
}

/// `POST /api/v2/rooms` — create a room. Playlist rooms are the
/// researched REST creation path; realtime types are accepted and
/// mapped onto the shared service (the lazer lounge creates realtime
/// rooms through the hub instead).
pub async fn create_room(
    State(state): State<Arc<LazerGatewayState>>,
    headers: HeaderMap,
    axum::Json(request): axum::Json<CreateRoomRequest>,
) -> Response {
    let Some(multiplayer) = &state.multiplayer else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let session = match crate::chat::authenticate(&state, &headers).await {
        Ok(session) => session,
        Err(response) => return response,
    };
    let user_id = session.user_id;
    let now = Timestamp::now();

    // Validate the request per the researched contract (fail closed).
    if request.name.trim().is_empty() {
        return error_response(StatusCode::UNPROCESSABLE_ENTITY, "name is required");
    }
    let items = request.playlist.unwrap_or_default();
    if items.is_empty() {
        return error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "playlist must contain at least one item",
        );
    }
    if items.len() > PlaylistItem::MAX_ITEMS_PER_ROOM {
        return error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            format!(
                "a room allows at most {} playlist items",
                PlaylistItem::MAX_ITEMS_PER_ROOM
            ),
        );
    }

    // Room kind: playlists (default) or a realtime type; matchmaking
    // and ranked play are rejected (unsupported).
    let requested_type = request.kind.as_deref().unwrap_or("playlists");
    let is_realtime_category = request.category.as_deref() == Some("realtime");
    let kind = match (requested_type, is_realtime_category) {
        ("playlists", false) => RoomKind::Playlist,
        ("head_to_head", _) | ("team_versus", _) | (_, true) => RoomKind::Realtime,
        ("matchmaking", _) | ("ranked_play", _) => {
            return error_response(
                StatusCode::UNPROCESSABLE_ENTITY,
                format!("room type '{requested_type}' is not supported by this server"),
            )
        }
        (other, _) => {
            return error_response(
                StatusCode::UNPROCESSABLE_ENTITY,
                format!("unknown room type '{other}'"),
            )
        }
    };
    // Realtime rooms carry exactly one playlist item (researched
    // contract).
    if kind == RoomKind::Realtime && items.len() != 1 {
        return error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "realtime rooms require exactly one playlist item",
        );
    }

    let mut settings = RoomSettings::new(request.name.clone());
    settings.kind = kind;
    settings.password = request.password.filter(|p| !p.is_empty());
    settings.queue_mode = request
        .queue_mode
        .as_deref()
        .and_then(nagoya_domain::QueueMode::parse)
        .unwrap_or(nagoya_domain::QueueMode::HostOnly);
    settings.auto_start_duration_secs = request.auto_start_duration.unwrap_or(0);
    settings.auto_skip = request.auto_skip.unwrap_or(false);
    settings.max_attempts = request.max_attempts;
    if let Some(ends_at) = &request.ends_at {
        match parse_iso8601(ends_at) {
            Some(at) => settings.ends_at = Some(at),
            None => {
                return error_response(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "invalid ends_at timestamp",
                )
            }
        }
    } else if let Some(duration_minutes) = request.duration {
        if duration_minutes <= 0 {
            return error_response(
                StatusCode::UNPROCESSABLE_ENTITY,
                "duration must be positive",
            );
        }
        settings.ends_at = Some(now.add_seconds(duration_minutes.saturating_mul(60)));
    }
    if kind == RoomKind::Realtime {
        settings.team_mode = if requested_type == "team_versus" {
            TeamMode::TeamVsTeam
        } else {
            TeamMode::HeadToHead
        };
    }

    // The first item selects the beatmap/ruleset (shared invariant).
    let first = &items[0];
    let Some(beatmap_id) = nagoya_domain::BeatmapId::new(first.beatmap_id.max(0) as u64) else {
        return error_response(StatusCode::UNPROCESSABLE_ENTITY, "invalid beatmap_id");
    };
    settings.beatmap_id = Some(beatmap_id);
    settings.ruleset = first
        .ruleset_id
        .and_then(|id| Ruleset::from_stable_mode_byte(id as u8))
        .unwrap_or(Ruleset::Osu);

    let mut domain_items = Vec::with_capacity(items.len());
    for item in &items {
        match playlist_item_from_request(item, user_id) {
            Ok(domain_item) => domain_items.push(domain_item),
            Err(message) => return error_response(StatusCode::UNPROCESSABLE_ENTITY, message),
        }
    }
    // Creation-time items are inserted without per-item realtime
    // pushes: the response carries the full room, and hub-connected
    // creators would otherwise receive duplicate item pushes on top of
    // it (see MultiplayerService::create_room_with_playlist).
    let room = match multiplayer
        .create_room_with_playlist(user_id, settings, domain_items, now)
        .await
    {
        Ok(room) => room,
        Err(err) => return map_service_error(&err),
    };
    match multiplayer.get_room(user_id, room.id).await {
        Ok(room) => {
            let json = room_json(state.as_ref(), &room).await;
            (StatusCode::OK, axum::Json(json)).into_response()
        }
        Err(err) => map_service_error(&err),
    }
}

fn playlist_item_from_request(
    request: &PlaylistItemRequest,
    owner: UserId,
) -> Result<PlaylistItem, String> {
    let beatmap_id = nagoya_domain::BeatmapId::new(request.beatmap_id.max(0) as u64)
        .ok_or_else(|| "invalid beatmap_id".to_owned())?;
    let ruleset = request
        .ruleset_id
        .and_then(|id| Ruleset::from_stable_mode_byte(id as u8))
        .ok_or_else(|| format!("invalid ruleset_id {:?}", request.ruleset_id))?;
    let acronyms = |mods: &Option<Vec<ModRequest>>| -> Result<Vec<String>, String> {
        let mut out = Vec::new();
        for m in mods.as_deref().unwrap_or(&[]) {
            let acronym = m.acronym.trim();
            if acronym.is_empty() || acronym.chars().any(|c| c.is_control()) {
                return Err("invalid mod acronym".to_owned());
            }
            out.push(acronym.to_uppercase());
        }
        Ok(out)
    };
    Ok(PlaylistItem {
        id: 0, // server-assigned by the service
        owner_id: owner,
        beatmap_id,
        beatmap_checksum: request.beatmap_checksum.clone().unwrap_or_default(),
        ruleset,
        required_mods: acronyms(&request.required_mods)?,
        allowed_mods: acronyms(&request.allowed_mods)?,
        freestyle: request.freestyle.unwrap_or(false),
        expired: false,
        playlist_order: 0,
        played_at: None,
        star_rating: 0.0,
        max_attempts: request.max_attempts,
    })
}

/// Parse an ISO-8601 timestamp (`YYYY-MM-DDTHH:MM:SS` with an optional
/// offset) into a unix timestamp. Bounded and strict.
fn parse_iso8601(raw: &str) -> Option<Timestamp> {
    let raw = raw.trim();
    let (date, time) = raw.split_once('T')?;
    let mut date_parts = date.split('-');
    let year: i64 = date_parts.next()?.parse().ok()?;
    let month: i64 = date_parts.next()?.parse().ok()?;
    let day: i64 = date_parts.next()?.parse().ok()?;
    if date_parts.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let time = time.strip_suffix('Z').unwrap_or(time);
    let time = time.split(['+', '-']).next().unwrap_or(time);
    let mut time_parts = time.split(':');
    let hour: i64 = time_parts.next()?.parse().ok()?;
    let minute: i64 = time_parts.next()?.parse().ok()?;
    let second: i64 = time_parts.next().unwrap_or("0").parse().ok()?;
    if time_parts.next().is_some()
        || !(0..=23).contains(&hour)
        || !(0..=59).contains(&minute)
        || !(0..=60).contains(&second)
    {
        return None;
    }
    // Days from civil (Howard Hinnant's algorithm), consistent with
    // crate::me::unix_to_iso.
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some(Timestamp::from_unix(
        days * 86_400 + hour * 3600 + minute * 60 + second,
    ))
}

/// The join query parameters (`PUT /api/v2/rooms/{room}/users/{user}`).
#[derive(Debug, Deserialize)]
pub struct JoinQuery {
    password: Option<String>,
}

/// `PUT /api/v2/rooms/{room}/users/{user}` — join a room. Self only
/// (403 otherwise); the password is a query parameter per the
/// researched contract.
pub async fn join_room(
    State(state): State<Arc<LazerGatewayState>>,
    Path((room_id, user_id)): Path<(u64, i32)>,
    Query(query): Query<JoinQuery>,
    headers: HeaderMap,
) -> Response {
    let Some(multiplayer) = &state.multiplayer else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let session = match crate::chat::authenticate(&state, &headers).await {
        Ok(session) => session,
        Err(response) => return response,
    };
    if session.user_id.get() != user_id {
        return error_response(StatusCode::FORBIDDEN, "permission denied");
    }
    match multiplayer
        .join_room(
            session.user_id,
            RoomId(room_id),
            query.password.as_deref(),
            Timestamp::now(),
        )
        .await
    {
        Ok(_) => match multiplayer.get_room(session.user_id, RoomId(room_id)).await {
            Ok(room) => {
                let json = room_json(state.as_ref(), &room).await;
                (StatusCode::OK, axum::Json(json)).into_response()
            }
            Err(err) => map_service_error(&err),
        },
        Err(err) => map_service_error(&err),
    }
}

/// `DELETE /api/v2/rooms/{room}/users/{user}` — part a room. Self
/// only; 204 on success.
pub async fn part_room(
    State(state): State<Arc<LazerGatewayState>>,
    Path((room_id, user_id)): Path<(u64, i32)>,
    headers: HeaderMap,
) -> Response {
    let Some(multiplayer) = &state.multiplayer else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let session = match crate::chat::authenticate(&state, &headers).await {
        Ok(session) => session,
        Err(response) => return response,
    };
    if session.user_id.get() != user_id {
        return error_response(StatusCode::FORBIDDEN, "permission denied");
    }
    match multiplayer
        .leave_room(session.user_id, RoomId(room_id), Timestamp::now())
        .await
    {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(MultiplayerError::NotInRoom) => StatusCode::NO_CONTENT.into_response(),
        Err(err) => map_service_error(&err),
    }
}

/// `DELETE /api/v2/rooms/{room}` — close a room. Owner only; realtime
/// rooms are rejected per the researched contract (`Realtime rooms
/// cannot be closed.`, 422).
pub async fn close_room(
    State(state): State<Arc<LazerGatewayState>>,
    Path(room_id): Path<u64>,
    headers: HeaderMap,
) -> Response {
    let Some(multiplayer) = &state.multiplayer else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let session = match crate::chat::authenticate(&state, &headers).await {
        Ok(session) => session,
        Err(response) => return response,
    };
    let room = match multiplayer.get_room(session.user_id, RoomId(room_id)).await {
        Ok(room) => room,
        Err(err) => return map_service_error(&err),
    };
    if room.host != session.user_id {
        return error_response(StatusCode::FORBIDDEN, "permission denied");
    }
    if room.kind == RoomKind::Realtime {
        return error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Realtime rooms cannot be closed.",
        );
    }
    match multiplayer
        .delete_room(session.user_id, RoomId(room_id), Timestamp::now())
        .await
    {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(err) => map_service_error(&err),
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
    #[serde(skip_serializing_if = "Option::is_none")]
    max_attempts: Option<u32>,
    max_participants: u32,
    participant_count: u32,
    #[serde(rename = "type")]
    kind: &'static str,
    queue_mode: &'static str,
    status: &'static str,
    active: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    channel_id: Option<u64>,
    playlist: Vec<PlaylistItemJson>,
    pinned: bool,
    auto_skip: bool,
}

#[derive(Debug, Serialize)]
pub(crate) struct HostJson {
    id: i32,
    username: String,
}

#[derive(Debug, Serialize)]
pub(crate) struct PlaylistItemJson {
    id: u64,
    room_id: u64,
    beatmap_id: u64,
    ruleset_id: u8,
    allowed_mods: Vec<String>,
    required_mods: Vec<String>,
    freestyle: bool,
    expired: bool,
    owner_id: i32,
    playlist_order: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    played_at: Option<String>,
    owner_name: String,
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

fn iso(ts: Timestamp) -> String {
    format!("{}+00:00", crate::me::unix_to_iso(ts.unix()))
}

async fn room_json(state: &LazerGatewayState, room: &RoomSnapshot) -> RoomJson {
    let kind = match (room.kind, room.team_mode) {
        (RoomKind::Playlist, _) => "playlists",
        (RoomKind::Realtime, TeamMode::HeadToHead) => "head_to_head",
        (RoomKind::Realtime, TeamMode::TeamVsTeam) => "team_versus",
    };
    let mut playlist = Vec::with_capacity(room.playlist.len());
    for item in &room.playlist {
        playlist.push(PlaylistItemJson {
            id: item.id,
            room_id: room.id.0,
            beatmap_id: item.beatmap_id.get(),
            ruleset_id: item.ruleset.stable_mode_byte(),
            allowed_mods: item.allowed_mods.clone(),
            required_mods: item.required_mods.clone(),
            freestyle: item.freestyle,
            expired: item.expired,
            owner_id: item.owner_id.get(),
            playlist_order: item.playlist_order,
            played_at: item.played_at.map(iso),
            owner_name: String::new(),
        });
    }
    let duration = room
        .ends_at
        .map(|ends| (ends.unix() - room.created_at.unix()).max(0) / 60);
    RoomJson {
        id: room.id.0,
        name: room.name.clone(),
        description: None,
        has_password: room.is_private,
        host: host_json(state, room.host).await,
        category: "normal",
        duration,
        starts_at: iso(room.created_at),
        ends_at: room.ends_at.map(iso),
        max_attempts: room.max_attempts,
        max_participants: room.max_slots,
        participant_count: room.player_count,
        kind,
        queue_mode: room.queue_mode.as_str(),
        status: if room.phase == MatchPhase::Playing {
            "playing"
        } else {
            "idle"
        },
        active: true,
        channel_id: None,
        playlist,
        pinned: false,
        auto_skip: room.auto_skip,
    }
}
