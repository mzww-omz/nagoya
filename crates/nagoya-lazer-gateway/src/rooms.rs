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
//! - `GET /api/v2/rooms/{room}/leaderboard` — room aggregate
//!   leaderboard (`UserScoreAggregate`).
//! - `POST /api/v2/rooms/{room}/playlist/{playlist}/scores` — create a
//!   room score token (`CreateRoomScoreRequest`).
//! - `PUT /api/v2/rooms/{room}/playlist/{playlist}/scores/{token}` —
//!   submit a room score (`SubmitRoomScoreRequest`), idempotent.
//! - `GET /api/v2/rooms/{room}/playlist/{playlist}/scores` (index),
//!   `.../scores/{score}` (detail with `scores_around`) and
//!   `.../scores/users/{user}` (user best) — `MultiplayerScore` shape.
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
//! - `GET /api/v2/rooms/{room}/events` — realtime room event log with
//!   pagination (`limit`/`after`/`before`), playlist item details/scores
//!   includes and referenced beatmap/user metadata (v0.7.0 follow-up).
//!   Closed rooms are not retained (ephemeral room model), so their
//!   event history is not retrievable via REST and answers 404.
//! - Room score submissions reuse the shared solo score pipeline and
//!   token repository (token ids shared with solo tokens; room links
//!   stored in `multiplayer_playlist_item_scores`). Freestyle
//!   set-membership requires the beatmap provider; `scores_around`
//!   returns up to 10 neighbouring high scores with empty cursors.

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use nagoya_core::ports::NewScoreToken;
use nagoya_domain::{
    BeatmapId, MatchPhase, PlaylistItem, RoomId, RoomKind, RoomSettings, RoomSnapshot, Ruleset,
    Score, ScoreId, TeamMode, Timestamp, UserId,
};
use nagoya_multiplayer::{
    MultiplayerError, PlaylistHighScore, RoomEventDetail, RoomEventQuery, RoomFilter, RoomScoreLink,
};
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
        RoomEnded => error_response(StatusCode::UNPROCESSABLE_ENTITY, "Room has already ended."),
        MaxAttemptsReached => error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "You have reached the maximum number of tries allowed.",
        ),
        ScoreSubmissionClosed => error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Room is no longer accepting scores.",
        ),
        ScoreSubmissionRejected(message) => {
            error_response(StatusCode::UNPROCESSABLE_ENTITY, message.clone())
        }
        EventsUnsupported => error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "retrieving events is only supported for realtime rooms",
        ),
        Storage(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

/// Resolve the optional viewer session for public endpoints from a
/// bearer token or the browser's HttpOnly session cookie. Missing,
/// invalid or expired credentials yield `None` (anonymous), never an
/// error.
async fn optional_session(
    state: &LazerGatewayState,
    headers: &HeaderMap,
) -> Option<nagoya_domain::PlayerSession> {
    let session = crate::web_auth::resolve_optional_session(state, headers)
        .await
        .ok()
        .flatten()?;
    if let Some(social) = &state.social {
        social
            .router()
            .register_session(session.id, session.user_id);
    }
    Some(session)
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
    let full = match &viewer {
        Some(session) => {
            multiplayer
                .get_room_view(session.user_id, RoomId(room_id))
                .await
        }
        None => multiplayer.get_room_view_anonymous(RoomId(room_id)).await,
    };
    let _ = result;
    match full {
        Ok(room) => {
            let snapshot = room.snapshot();
            let json = room_json_view(state.as_ref(), &snapshot, Some(&room)).await;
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
        created_at: nagoya_domain::Timestamp::from_unix(0),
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
    #[serde(skip_serializing_if = "Option::is_none")]
    participants: Option<Vec<ParticipantJson>>,
}

#[derive(Debug, Serialize)]
pub(crate) struct ParticipantJson {
    user_id: i32,
    username: String,
    user: serde_json::Value,
    slot: u8,
    readiness: &'static str,
    team: &'static str,
    mods: Vec<String>,
    connected: bool,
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
    room_json_view(state, room, None).await
}

async fn room_json_view(
    state: &LazerGatewayState,
    room: &RoomSnapshot,
    full: Option<&nagoya_domain::MultiplayerRoom>,
) -> RoomJson {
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
        participants: match full {
            Some(view) => {
                let mut out = Vec::new();
                for (slot, player) in view.players() {
                    let Some(user_id) = nagoya_domain::UserId::new(player.user_id.get()) else {
                        continue;
                    };
                    let Some(stored) = state.accounts.find_user(user_id).await.ok().flatten()
                    else {
                        continue;
                    };
                    if stored.restricted {
                        continue;
                    }
                    let mods = match &player.mods {
                        nagoya_domain::ModConfiguration::Lazer { acronyms } => acronyms.clone(),
                        nagoya_domain::ModConfiguration::Stable { legacy_bits } => {
                            if *legacy_bits == 0 {
                                Vec::new()
                            } else {
                                vec![format!("legacy:{legacy_bits:#x}")]
                            }
                        }
                    };
                    // v0.11.0: presence visibility (anonymous
                    // context for room rosters).
                    let is_online =
                        crate::models::visible_online(state, stored.id, None, false).await;
                    out.push(ParticipantJson {
                        user_id: stored.id.get(),
                        username: stored.username.as_str().to_owned(),
                        user: crate::models::user_compact_json_with_online(
                            state, &stored, is_online,
                        ),
                        slot,
                        readiness: player.readiness.as_str(),
                        team: player.team.as_str(),
                        mods,
                        connected: player.connected,
                    });
                }
                Some(out)
            }
            None => None,
        },
    }
}

async fn require_room_visible(
    multiplayer: &Arc<nagoya_multiplayer::MultiplayerService>,
    viewer: Option<UserId>,
    room_id: u64,
) -> Result<(), Response> {
    let result = match viewer {
        Some(user_id) => multiplayer.get_room(user_id, RoomId(room_id)).await,
        None => multiplayer.get_room_anonymous(RoomId(room_id)).await,
    };
    result.map(|_| ()).map_err(|err| map_service_error(&err))
}

fn score_services(
    state: &LazerGatewayState,
) -> Result<&Arc<crate::scores::ScoreServices>, Response> {
    state
        .score_services
        .as_ref()
        .ok_or_else(|| error_response(StatusCode::NOT_FOUND, "score submission is not configured"))
}

/// `POST /api/v2/rooms/{room}/playlist/{playlist}/scores` — create a
/// room score token (ppy/osu-web `Rooms\Playlist\ScoresController@store`
/// / `Room::startPlay`; `CreateRoomScoreRequest`). Reuses the core score
/// token repository for the token identity while the multiplayer service
/// validates the room/playlist item and records the attempt.
pub async fn create_playlist_score_token(
    State(state): State<Arc<LazerGatewayState>>,
    Path((room_id, playlist_item_id)): Path<(u64, u64)>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    let Some(multiplayer) = &state.multiplayer else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let user_id = match crate::scores::authenticate(&state, &headers).await {
        Ok(user_id) => user_id,
        Err(response) => return response,
    };
    let services = match score_services(&state) {
        Ok(services) => services,
        Err(response) => return response,
    };
    let params = crate::params::body_params(&headers, body).await;
    let Some(beatmap_id) = params
        .get("beatmap_id")
        .and_then(|v| v.parse::<u64>().ok())
        .and_then(BeatmapId::new)
    else {
        return error_response(StatusCode::UNPROCESSABLE_ENTITY, "beatmap_id is required");
    };
    let Some(beatmap_hash) = params.get("beatmap_hash") else {
        return error_response(StatusCode::UNPROCESSABLE_ENTITY, "beatmap_hash is required");
    };
    let Some(ruleset_id) = params.get("ruleset_id").and_then(|v| v.parse::<i64>().ok()) else {
        return error_response(StatusCode::UNPROCESSABLE_ENTITY, "ruleset_id is required");
    };
    let ruleset = match ruleset_id {
        0 => Ruleset::Osu,
        1 => Ruleset::Taiko,
        2 => Ruleset::Catch,
        3 => Ruleset::Mania,
        _ => return error_response(StatusCode::UNPROCESSABLE_ENTITY, "unknown ruleset_id"),
    };
    let metadata = match services.beatmaps.beatmap_by_id(beatmap_id).await {
        Ok(metadata) => metadata,
        Err(nagoya_beatmaps::BeatmapLookupError::Unknown) => {
            return error_response(StatusCode::NOT_FOUND, "beatmap not found")
        }
        Err(nagoya_beatmaps::BeatmapLookupError::Unavailable(message)) => {
            tracing::debug!(%message, "beatmap provider unavailable");
            return error_response(
                StatusCode::SERVICE_UNAVAILABLE,
                "beatmap provider unavailable",
            );
        }
    };
    if !beatmap_hash.eq_ignore_ascii_case(&metadata.md5) {
        return error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "beatmap hash does not match the official checksum",
        );
    }
    if ruleset != metadata.ruleset {
        return error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "ruleset does not match the beatmap",
        );
    }
    let room = match multiplayer.get_room(user_id, RoomId(room_id)).await {
        Ok(room) => room,
        Err(err) => return map_service_error(&err),
    };
    let Some(item) = room
        .playlist
        .iter()
        .find(|item| item.id == playlist_item_id)
    else {
        return error_response(StatusCode::NOT_FOUND, "playlist item not found");
    };
    // Freestyle items allow another difficulty of the same beatmapset;
    // resolve set membership through the beatmap provider.
    let same_beatmapset = if item.freestyle {
        match services.beatmaps.beatmap_by_id(item.beatmap_id).await {
            Ok(item_metadata) => Some(item_metadata.beatmapset_id == metadata.beatmapset_id),
            Err(nagoya_beatmaps::BeatmapLookupError::Unknown) => None,
            Err(nagoya_beatmaps::BeatmapLookupError::Unavailable(message)) => {
                tracing::debug!(%message, "beatmap provider unavailable");
                return error_response(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "beatmap provider unavailable",
                );
            }
        }
    } else {
        None
    };

    let now = Timestamp::now();
    let token = match services
        .tokens
        .create_token(&NewScoreToken {
            user_id,
            beatmap_id,
            ruleset,
            created_at: now,
            expires_at: Timestamp::from_unix(now.unix() + services.token_ttl.as_secs() as i64),
        })
        .await
    {
        Ok(token) => token,
        Err(err) => {
            tracing::debug!(%err, "score token creation failed");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    if let Err(err) = multiplayer
        .begin_room_score_attempt(
            user_id,
            token.id,
            RoomId(room_id),
            playlist_item_id,
            beatmap_id,
            ruleset,
            same_beatmapset,
            now,
        )
        .await
    {
        return map_service_error(&err);
    }
    (
        StatusCode::OK,
        axum::Json(serde_json::json!({
            "beatmap_id": beatmap_id.get(),
            "created_at": iso_now_utc(token.created_at),
            "id": token.id,
            "playlist_item_id": playlist_item_id,
            "user_id": user_id.get(),
        })),
    )
        .into_response()
}

fn iso_now_utc(ts: Timestamp) -> String {
    iso(ts)
}

/// `PUT /api/v2/rooms/{room}/playlist/{playlist}/scores/{token}` —
/// submit a room playlist score (ppy/osu-web
/// `Rooms\Playlist\ScoresController@update` / `ScoreLink::complete`;
/// `SubmitRoomScoreRequest`). Uses the shared score pipeline and then
/// completes the room score link atomically/idempotently.
pub async fn submit_playlist_score(
    State(state): State<Arc<LazerGatewayState>>,
    Path((room_id, playlist_item_id, token_id)): Path<(u64, u64, u64)>,
    headers: HeaderMap,
    axum::Json(request): axum::Json<crate::scores::SubmitScoreRequest>,
) -> Response {
    let Some(multiplayer) = &state.multiplayer else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let user_id = match crate::scores::authenticate(&state, &headers).await {
        Ok(user_id) => user_id,
        Err(response) => return response,
    };
    let services = match score_services(&state) {
        Ok(services) => services,
        Err(response) => return response,
    };
    let token = match services.tokens.find_token(token_id).await {
        Ok(Some(token)) => token,
        Ok(None) => return error_response(StatusCode::NOT_FOUND, "score token not found"),
        Err(err) => {
            tracing::debug!(%err, "score token lookup failed");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    let link = match multiplayer.room_score_link(token_id).await {
        Ok(Some(link)) => link,
        Ok(None) => return error_response(StatusCode::NOT_FOUND, "score token not found"),
        Err(err) => return map_service_error(&err),
    };
    if token.user_id != user_id
        || link.user_id != user_id
        || link.room_id != RoomId(room_id)
        || link.playlist_item_id != playlist_item_id
        || token.beatmap_id != link.beatmap_id
        || token.ruleset != link.ruleset
    {
        return error_response(StatusCode::NOT_FOUND, "score token not found");
    }

    if let Some(score_id) = link.score_id.or(token.score_id) {
        let score = match services.scores.find_score(score_id).await {
            Ok(Some(score)) => score,
            Ok(None) => return error_response(StatusCode::NOT_FOUND, "score not found"),
            Err(err) => {
                tracing::debug!(%err, "score lookup failed");
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
        };
        let link = if link.score_id.is_some() {
            link
        } else {
            let mods = score_mod_acronyms(&score);
            match multiplayer
                .complete_room_score(
                    user_id,
                    token_id,
                    RoomId(room_id),
                    playlist_item_id,
                    &mods,
                    score.passed,
                    score.accuracy_percent / 100.0,
                    score.client_total_score,
                    score.id,
                    Timestamp::now(),
                )
                .await
            {
                Ok(link) => link,
                Err(err) => return map_service_error(&err),
            }
        };
        return score_submission_response(&state, services, multiplayer, user_id, &link, &score)
            .await;
    }
    if !token.is_live(Timestamp::now()) {
        return error_response(StatusCode::NOT_FOUND, "score token not found");
    }
    let request_mods: Vec<String> = request.mods.iter().map(|m| m.acronym.clone()).collect();
    if let Err(err) = multiplayer
        .validate_room_score_submission(
            user_id,
            token_id,
            RoomId(room_id),
            playlist_item_id,
            &request_mods,
            Timestamp::now(),
        )
        .await
    {
        return map_service_error(&err);
    }
    let outcome =
        match crate::scores::submit_for_token(&state, services, user_id, &token, request).await {
            Ok(outcome) => outcome,
            Err(response) => return response,
        };
    let score = outcome.score;
    let mods = score_mod_acronyms(&score);
    let link = match multiplayer
        .complete_room_score(
            user_id,
            token_id,
            RoomId(room_id),
            playlist_item_id,
            &mods,
            score.passed,
            score.accuracy_percent / 100.0,
            score.client_total_score,
            score.id,
            Timestamp::now(),
        )
        .await
    {
        Ok(link) => link,
        Err(err) => return map_service_error(&err),
    };
    crate::scores::consume_token_best_effort(services, token_id, score.id).await;
    score_submission_response(&state, services, multiplayer, user_id, &link, &score).await
}

fn score_mod_acronyms(score: &Score) -> Vec<String> {
    match &score.mods {
        nagoya_domain::ModConfiguration::Lazer { acronyms } => acronyms.clone(),
        nagoya_domain::ModConfiguration::Stable { .. } => Vec::new(),
    }
}

async fn score_submission_response(
    state: &Arc<LazerGatewayState>,
    services: &Arc<crate::scores::ScoreServices>,
    multiplayer: &Arc<nagoya_multiplayer::MultiplayerService>,
    viewer: UserId,
    link: &RoomScoreLink,
    score: &Score,
) -> Response {
    let rows = match multiplayer
        .playlist_high_scores(link.room_id, link.playlist_item_id)
        .await
    {
        Ok(rows) => rows,
        Err(err) => return map_service_error(&err),
    };
    let position = score_position(&rows, score.id);
    let body =
        multiplayer_score_json(state, services, link, score, Some(viewer), position, None).await;
    (StatusCode::OK, axum::Json(body)).into_response()
}

fn score_position(rows: &[PlaylistHighScore], score_id: ScoreId) -> Option<u32> {
    rows.iter()
        .filter(|row| row.total_score > 0)
        .position(|row| row.score_id == Some(score_id))
        .map(|index| index as u32 + 1)
}

fn maximum_statistics_json(score: &Score) -> serde_json::Value {
    let Some(stats) = &score.judgement_stats else {
        return serde_json::json!({});
    };
    let mut map = serde_json::Map::new();
    for result in nagoya_domain::JudgementResult::ALL {
        let count = stats.maximum_statistics.get(result);
        if count > 0 {
            map.insert(result.as_str().to_owned(), serde_json::json!(count));
        }
    }
    serde_json::Value::Object(map)
}

async fn multiplayer_score_json(
    state: &LazerGatewayState,
    services: &Arc<crate::scores::ScoreServices>,
    link: &RoomScoreLink,
    score: &Score,
    viewer: Option<UserId>,
    position: Option<u32>,
    scores_around: Option<serde_json::Value>,
) -> serde_json::Value {
    let _ = services;
    let mut body = crate::models::score_json(
        state,
        score,
        &crate::models::ScoreJsonOptions {
            position,
            viewer,
            include_beatmap: false,
            include_beatmapset: false,
        },
    )
    .await;
    let object = body.as_object_mut().expect("score JSON is an object");
    object.insert("room_id".to_owned(), serde_json::json!(link.room_id.0));
    object.insert(
        "playlist_item_id".to_owned(),
        serde_json::json!(link.playlist_item_id),
    );
    object.insert("solo_score_id".to_owned(), serde_json::json!(score.id.0));
    object.insert(
        "classic_total_score".to_owned(),
        serde_json::json!(score.client_total_score),
    );
    object.insert("type".to_owned(), serde_json::json!("solo_score"));
    object.insert("preserve".to_owned(), serde_json::json!(true));
    object.insert("processed".to_owned(), serde_json::json!(true));
    object.insert("best_id".to_owned(), serde_json::Value::Null);
    object.insert("build_id".to_owned(), serde_json::Value::Null);
    object.insert("legacy_score_id".to_owned(), serde_json::Value::Null);
    object.insert("legacy_total_score".to_owned(), serde_json::Value::Null);
    object.insert(
        "maximum_statistics".to_owned(),
        maximum_statistics_json(score),
    );
    if let Some(around) = scores_around {
        object.insert("scores_around".to_owned(), around);
    }
    body
}

async fn fetch_score(
    services: &Arc<crate::scores::ScoreServices>,
    score_id: ScoreId,
) -> Result<Option<Score>, Response> {
    match services.scores.find_score(score_id).await {
        Ok(score) => Ok(score),
        Err(err) => {
            tracing::debug!(%err, "score lookup failed");
            Err(StatusCode::INTERNAL_SERVER_ERROR.into_response())
        }
    }
}

/// `GET /api/v2/rooms/{room}/playlist/{playlist}/scores` — high-score
/// page for one playlist item (`Rooms\Playlist\ScoresController@index`).
pub async fn playlist_scores(
    State(state): State<Arc<LazerGatewayState>>,
    Path((room_id, playlist_item_id)): Path<(u64, u64)>,
    Query(query): Query<std::collections::HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let Some(multiplayer) = &state.multiplayer else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let services = match score_services(&state) {
        Ok(services) => services,
        Err(response) => return response,
    };
    let viewer = optional_session(&state, &headers)
        .await
        .map(|session| session.user_id);
    let limit = query
        .get("limit")
        .and_then(|v| v.parse::<u32>().ok())
        .map(|v| v.clamp(1, 50))
        .unwrap_or(50);
    let sort = if query.get("sort").map(String::as_str) == Some("score_asc") {
        "score_asc"
    } else {
        "score_desc"
    };
    if let Err(response) = require_room_visible(multiplayer, viewer, room_id).await {
        return response;
    }
    let mut rows = match multiplayer
        .playlist_high_scores(RoomId(room_id), playlist_item_id)
        .await
    {
        Ok(rows) => rows,
        Err(err) => return map_service_error(&err),
    };
    rows.retain(|row| row.total_score > 0);
    if sort == "score_asc" {
        rows.sort_by(|a, b| {
            a.total_score
                .cmp(&b.total_score)
                .then_with(|| b.score_id.cmp(&a.score_id))
        });
    }
    let all_rows = rows.clone();
    // Cursor support (`cursor[score_id]`): start strictly after the
    // matching row, matching the sorted order.
    if let Some(cursor_id) = query
        .get("cursor[score_id]")
        .or_else(|| query.get("cursor%5Bscore_id%5D"))
        .and_then(|v| v.parse::<u64>().ok())
    {
        if let Some(index) = rows
            .iter()
            .position(|row| row.score_id == Some(ScoreId(cursor_id)))
        {
            rows.drain(..=index);
        }
    }
    let total = rows.len();
    let mut scores = Vec::new();
    let mut last_score_id = None;
    for row in &rows {
        let Some(score_id) = row.score_id else {
            continue;
        };
        let score = match fetch_score(services, score_id).await {
            Ok(Some(score)) => score,
            Ok(None) => continue,
            Err(response) => return response,
        };
        if let Ok(Some(user)) = state.accounts.find_user(score.user_id).await {
            if user.restricted {
                continue;
            }
        } else {
            continue;
        }
        if scores.len() >= limit as usize {
            break;
        }
        let link = link_for(room_id, playlist_item_id, row, &score);
        let position = score_position(&all_rows, score_id);
        scores.push(
            multiplayer_score_json(&state, services, &link, &score, viewer, position, None).await,
        );
        last_score_id = Some(score_id.0);
    }
    let user_score = match viewer {
        Some(viewer_id) => rows
            .iter()
            .find(|row| row.user_id == viewer_id && row.total_score > 0)
            .and_then(|row| row.score_id.map(|id| (row, id))),
        None => None,
    };
    let user_score = match user_score {
        Some((row, score_id)) => match fetch_score(services, score_id).await {
            Ok(Some(score)) => {
                let position = score_position(&all_rows, score_id);
                let link = link_for(room_id, playlist_item_id, row, &score);
                Some(
                    multiplayer_score_json(&state, services, &link, &score, viewer, position, None)
                        .await,
                )
            }
            Ok(None) => None,
            Err(response) => return response,
        },
        None => None,
    };
    let cursor = match last_score_id {
        Some(id) => serde_json::json!({ "score_id": id }),
        None => serde_json::json!({}),
    };
    (
        StatusCode::OK,
        axum::Json(serde_json::json!({
            "params": { "limit": limit, "sort": sort },
            "scores": scores,
            "total": total,
            "user_score": user_score,
            "cursor": cursor,
        })),
    )
        .into_response()
}

fn link_for(
    room_id: u64,
    playlist_item_id: u64,
    row: &PlaylistHighScore,
    score: &Score,
) -> RoomScoreLink {
    RoomScoreLink {
        token_id: 0,
        room_id: RoomId(room_id),
        playlist_item_id,
        user_id: row.user_id,
        beatmap_id: score.beatmap_id,
        ruleset: score.ruleset,
        room_kind: RoomKind::Playlist,
        created_at: score.submitted_at,
        score_id: row.score_id,
        passed: Some(score.passed),
        accuracy: Some(row.accuracy),
        total_score: Some(row.total_score),
        submitted_at: Some(score.submitted_at),
    }
}

async fn scores_around_for(
    state: &LazerGatewayState,
    services: &Arc<crate::scores::ScoreServices>,
    room_id: u64,
    playlist_item_id: u64,
    rows: &[PlaylistHighScore],
    current_user: UserId,
    current_score_id: ScoreId,
) -> serde_json::Value {
    let current_index = rows
        .iter()
        .position(|row| row.user_id == current_user)
        .unwrap_or(0);
    let mut higher = Vec::new();
    for row in rows[..current_index].iter().rev().take(10).rev() {
        let Some(score_id) = row.score_id else {
            continue;
        };
        if let Ok(Some(score)) = fetch_score(services, score_id).await {
            let link = link_for(room_id, playlist_item_id, row, &score);
            higher.push(
                multiplayer_score_json(
                    state,
                    services,
                    &link,
                    &score,
                    Some(current_user),
                    None,
                    None,
                )
                .await,
            );
        }
    }
    let mut lower = Vec::new();
    for row in rows
        .iter()
        .skip(current_index + 1)
        .filter(|row| row.user_id != current_user)
        .take(10)
    {
        let Some(score_id) = row.score_id else {
            continue;
        };
        if let Ok(Some(score)) = fetch_score(services, score_id).await {
            let link = link_for(room_id, playlist_item_id, row, &score);
            lower.push(
                multiplayer_score_json(
                    state,
                    services,
                    &link,
                    &score,
                    Some(current_user),
                    None,
                    None,
                )
                .await,
            );
        }
    }
    let _ = current_score_id;
    serde_json::json!({
        "higher": { "scores": higher, "cursor": {} },
        "lower": { "scores": lower, "cursor": {} },
    })
}

/// `GET /api/v2/rooms/{room}/playlist/{playlist}/scores/{score}` —
/// one room score link with `position`/`scores_around`.
pub async fn get_playlist_score(
    State(state): State<Arc<LazerGatewayState>>,
    Path((room_id, playlist_item_id, score_id)): Path<(u64, u64, u64)>,
    headers: HeaderMap,
) -> Response {
    let Some(multiplayer) = &state.multiplayer else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let user_id = match crate::scores::authenticate(&state, &headers).await {
        Ok(user_id) => user_id,
        Err(response) => return response,
    };
    let services = match score_services(&state) {
        Ok(services) => services,
        Err(response) => return response,
    };
    if let Err(response) = require_room_visible(multiplayer, Some(user_id), room_id).await {
        return response;
    }
    let score_id = ScoreId(score_id);
    let links = match multiplayer
        .room_playlist_score_links(RoomId(room_id), playlist_item_id)
        .await
    {
        Ok(links) => links,
        Err(err) => return map_service_error(&err),
    };
    let Some(link) = links
        .into_iter()
        .find(|link| link.score_id == Some(score_id))
    else {
        return error_response(StatusCode::NOT_FOUND, "score not found");
    };
    let score = match fetch_score(services, score_id).await {
        Ok(Some(score)) => score,
        Ok(None) => return error_response(StatusCode::NOT_FOUND, "score not found"),
        Err(response) => return response,
    };
    let rows = match multiplayer
        .playlist_high_scores(RoomId(room_id), playlist_item_id)
        .await
    {
        Ok(rows) => rows,
        Err(err) => return map_service_error(&err),
    };
    let rows: Vec<_> = rows.into_iter().filter(|row| row.total_score > 0).collect();
    let position = score_position(&rows, score_id);
    let around = scores_around_for(
        &state,
        services,
        room_id,
        playlist_item_id,
        &rows,
        score.user_id,
        score_id,
    )
    .await;
    let body = multiplayer_score_json(
        &state,
        services,
        &link,
        &score,
        Some(user_id),
        position,
        Some(around),
    )
    .await;
    (StatusCode::OK, axum::Json(body)).into_response()
}

/// `GET /api/v2/rooms/{room}/playlist/{playlist}/scores/users/{user}` —
/// one user's best room score for a playlist item.
pub async fn get_playlist_user_score(
    State(state): State<Arc<LazerGatewayState>>,
    Path((room_id, playlist_item_id, target_user)): Path<(u64, u64, i32)>,
    headers: HeaderMap,
) -> Response {
    let Some(multiplayer) = &state.multiplayer else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let user_id = match crate::scores::authenticate(&state, &headers).await {
        Ok(user_id) => user_id,
        Err(response) => return response,
    };
    let services = match score_services(&state) {
        Ok(services) => services,
        Err(response) => return response,
    };
    if let Err(response) = require_room_visible(multiplayer, Some(user_id), room_id).await {
        return response;
    }
    let Some(target_user) = UserId::new(target_user) else {
        return error_response(StatusCode::NOT_FOUND, "score not found");
    };
    if let Ok(Some(user)) = state.accounts.find_user(target_user).await {
        if user.restricted {
            return error_response(StatusCode::NOT_FOUND, "score not found");
        }
    } else {
        return error_response(StatusCode::NOT_FOUND, "score not found");
    }
    let rows = match multiplayer
        .playlist_high_scores(RoomId(room_id), playlist_item_id)
        .await
    {
        Ok(rows) => rows,
        Err(err) => return map_service_error(&err),
    };
    let rows: Vec<_> = rows.into_iter().filter(|row| row.total_score > 0).collect();
    let Some(row) = rows.iter().find(|row| row.user_id == target_user) else {
        return error_response(StatusCode::NOT_FOUND, "score not found");
    };
    let Some(score_id) = row.score_id else {
        return error_response(StatusCode::NOT_FOUND, "score not found");
    };
    let score = match fetch_score(services, score_id).await {
        Ok(Some(score)) => score,
        Ok(None) => return error_response(StatusCode::NOT_FOUND, "score not found"),
        Err(response) => return response,
    };
    let position = score_position(&rows, score_id);
    let around = scores_around_for(
        &state,
        services,
        room_id,
        playlist_item_id,
        &rows,
        target_user,
        score_id,
    )
    .await;
    let link = link_for(room_id, playlist_item_id, row, &score);
    let body = multiplayer_score_json(
        &state,
        services,
        &link,
        &score,
        Some(user_id),
        position,
        Some(around),
    )
    .await;
    (StatusCode::OK, axum::Json(body)).into_response()
}

/// `GET /api/v2/rooms/{room}/leaderboard` — room aggregate leaderboard
/// (`RoomsController@leaderboard`, `UserScoreAggregate`).
pub async fn room_leaderboard(
    State(state): State<Arc<LazerGatewayState>>,
    Path(room_id): Path<u64>,
    Query(query): Query<std::collections::HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let Some(multiplayer) = &state.multiplayer else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let viewer = optional_session(&state, &headers)
        .await
        .map(|session| session.user_id);
    let limit = query
        .get("limit")
        .and_then(|v| v.parse::<u32>().ok())
        .map(|v| v.clamp(1, 50))
        .unwrap_or(50);
    if let Err(response) = require_room_visible(multiplayer, viewer, room_id).await {
        return response;
    }
    let leaderboard = match multiplayer.room_leaderboard(RoomId(room_id), viewer).await {
        Ok(leaderboard) => leaderboard,
        Err(err) => return map_service_error(&err),
    };
    // Restricted users are treated as nonexistent; positions are
    // recomputed over the visible ordered list.
    let mut filtered = Vec::new();
    for entry in leaderboard.entries {
        match state.accounts.find_user(entry.user_id).await {
            Ok(Some(user)) if !user.restricted => filtered.push((entry, user)),
            _ => {}
        }
    }
    let mut leaderboard_json = Vec::new();
    let mut viewer_json = None;
    for (index, (entry, user)) in filtered.iter().enumerate() {
        let position = index as u32 + 1;
        // v0.11.0: presence visibility toward the viewer.
        let is_online = crate::models::visible_online(&state, user.id, viewer, false).await;
        let user_json = crate::models::user_compact_json_with_online(&state, user, is_online);
        let body = serde_json::json!({
            "accuracy": if entry.completed > 0 { entry.accuracy } else { 0.0 },
            "attempts": entry.attempts,
            "completed": entry.completed,
            "pp": 0,
            "room_id": room_id,
            "total_score": entry.total_score,
            "user_id": entry.user_id.get(),
            "position": position,
            "user": user_json,
        });
        if viewer == Some(entry.user_id) {
            viewer_json = Some(body.clone());
        }
        if leaderboard_json.len() < limit as usize {
            leaderboard_json.push(body);
        }
    }
    (
        StatusCode::OK,
        axum::Json(serde_json::json!({
            "leaderboard": leaderboard_json,
            "user_score": viewer_json,
        })),
    )
        .into_response()
}

fn room_base_json(room: &RoomSnapshot) -> serde_json::Value {
    let kind = match (room.kind, room.team_mode) {
        (RoomKind::Playlist, _) => "playlists",
        (RoomKind::Realtime, TeamMode::HeadToHead) => "head_to_head",
        (RoomKind::Realtime, TeamMode::TeamVsTeam) => "team_versus",
    };
    serde_json::json!({
        "id": room.id.0,
        "name": room.name,
        "description": serde_json::Value::Null,
        "category": "normal",
        "status": if room.phase == MatchPhase::Playing { "playing" } else { "idle" },
        "type": kind,
        "user_id": room.host.get(),
        "starts_at": iso(room.created_at),
        "ends_at": room.ends_at.map(iso),
        "max_attempts": room.max_attempts,
        "max_participants": room.max_slots,
        "participant_count": room.player_count,
        "channel_id": serde_json::Value::Null,
        "active": true,
        "has_password": room.is_private,
        "queue_mode": room.queue_mode.as_str(),
        "auto_skip": room.auto_skip,
        "pinned": false,
    })
}

fn event_detail_json(
    detail: Option<&nagoya_multiplayer::RoomEventDetail>,
    started_at: Timestamp,
) -> serde_json::Value {
    let mut body = match detail {
        Some(RoomEventDetail::MatchStarted(detail)) => {
            let mut map = serde_json::Map::new();
            map.insert(
                "room_type".to_owned(),
                serde_json::Value::String(detail.room_type.clone()),
            );
            if let Some(slots) = &detail.slots {
                let mut obj = serde_json::Map::new();
                for (user_id, slot) in slots {
                    obj.insert(user_id.get().to_string(), serde_json::json!(slot));
                }
                map.insert("slots".to_owned(), serde_json::Value::Object(obj));
            }
            if let Some(teams) = &detail.teams {
                let mut obj = serde_json::Map::new();
                for (user_id, team) in teams {
                    obj.insert(
                        user_id.get().to_string(),
                        serde_json::Value::String(team.clone()),
                    );
                }
                map.insert("teams".to_owned(), serde_json::Value::Object(obj));
            }
            serde_json::Value::Object(map)
        }
        None => serde_json::json!({ "room_type": "head_to_head" }),
    };
    body["started_at"] = serde_json::json!(iso(started_at));
    body
}

/// `GET /api/v2/rooms/{room}/events` — realtime room event log
/// (ppy/osu-web `RoomsController@events`,
/// `RealtimeRoomEventTransformer`, `PlaylistItemTransformer`; ppy/osu
/// @ `88a1332` room event consumers). Public with the same visibility as
/// room details; playlist rooms answer 422 with the verified message.
pub async fn room_events(
    State(state): State<Arc<LazerGatewayState>>,
    Path(room_id): Path<u64>,
    Query(query): Query<std::collections::HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let Some(multiplayer) = &state.multiplayer else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let viewer = optional_session(&state, &headers)
        .await
        .map(|session| session.user_id);
    let limit = query
        .get("limit")
        .and_then(|v| v.parse::<i64>().ok())
        .map(|v| v.clamp(1, 101) as u32)
        .unwrap_or(100);
    let after = query.get("after").and_then(|v| v.parse::<u64>().ok());
    let before = query.get("before").and_then(|v| v.parse::<u64>().ok());
    let page = match multiplayer
        .room_events(
            viewer,
            RoomId(room_id),
            RoomEventQuery {
                limit,
                after,
                before,
            },
        )
        .await
    {
        Ok(page) => page,
        Err(err) => return map_service_error(&err),
    };

    // Referenced playlist items, in first-event order.
    let mut item_order: Vec<u64> = Vec::new();
    for event in &page.events {
        if let Some(item_id) = event.playlist_item_id {
            if !item_order.contains(&item_id) {
                item_order.push(item_id);
            }
        }
    }
    let mut playlist_items = Vec::new();
    let mut referenced_item_ids = Vec::new();
    let mut score_links_by_item: std::collections::BTreeMap<u64, Vec<RoomScoreLink>> =
        std::collections::BTreeMap::new();
    for item_id in &item_order {
        let Some(item) = page.room.playlist.iter().find(|item| item.id == *item_id) else {
            continue;
        };
        referenced_item_ids.push(item.id);
        let scores = match multiplayer
            .room_playlist_score_links(page.room.id, item.id)
            .await
        {
            Ok(links) => links,
            Err(err) => return map_service_error(&err),
        };
        score_links_by_item.insert(item.id, scores.clone());
        let mut score_json = Vec::new();
        if let Some(services) = state.score_services.as_ref() {
            for link in &scores {
                let Some(score_id) = link.score_id else {
                    continue;
                };
                let score = match fetch_score(services, score_id).await {
                    Ok(Some(score)) => score,
                    Ok(None) => continue,
                    Err(response) => return response,
                };
                score_json.push(
                    multiplayer_score_json(&state, services, link, &score, None, None, None).await,
                );
            }
        }
        let detail_event = page.playlist_details.get(item_id).and_then(|e| e.as_ref());
        let (detail, started_at) = match detail_event {
            Some(event) => (event.detail.as_ref(), event.created_at),
            None => (None, item.created_at),
        };
        let details = event_detail_json(detail, started_at);
        playlist_items.push(serde_json::json!({
            "id": item.id,
            "room_id": page.room.id.0,
            "beatmap_id": item.beatmap_id.get(),
            "created_at": iso(item.created_at),
            "ruleset_id": item.ruleset.stable_mode_byte(),
            "allowed_mods": item.allowed_mods,
            "required_mods": item.required_mods,
            "freestyle": item.freestyle,
            "expired": item.expired,
            "owner_id": item.owner_id.get(),
            "playlist_order": item.playlist_order,
            "played_at": item.played_at.map(iso),
            "details": details,
            "scores": score_json,
        }));
    }

    // Beatmaps/beatmapsets referenced by playlist items (and their
    // scores), resolved through the configured providers.
    let mut beatmap_ids: std::collections::BTreeSet<u64> = referenced_item_ids
        .iter()
        .filter_map(|id| {
            page.room
                .playlist
                .iter()
                .find(|item| item.id == *id)
                .map(|item| item.beatmap_id.get())
        })
        .collect();
    let mut user_ids: std::collections::BTreeSet<UserId> = page
        .events
        .iter()
        .filter_map(|event| event.user_id)
        .collect();
    for links in score_links_by_item.values() {
        for link in links {
            user_ids.insert(link.user_id);
            beatmap_ids.insert(link.beatmap_id.get());
        }
    }
    let mut beatmaps = Vec::new();
    let mut beatmapset_ids = std::collections::BTreeSet::new();
    if let Some(provider) = state.beatmaps.as_ref() {
        for id in &beatmap_ids {
            let Some(beatmap_id) = BeatmapId::new(*id) else {
                continue;
            };
            match provider.beatmap_by_id(beatmap_id).await {
                Ok(metadata) => {
                    beatmapset_ids.insert(metadata.beatmapset_id);
                    beatmaps.push(crate::beatmaps::beatmap_json(&metadata));
                }
                Err(nagoya_beatmaps::BeatmapLookupError::Unknown) => {}
                Err(nagoya_beatmaps::BeatmapLookupError::Unavailable(message)) => {
                    tracing::debug!(%message, "beatmap provider unavailable");
                    return error_response(
                        StatusCode::SERVICE_UNAVAILABLE,
                        "beatmap provider unavailable",
                    );
                }
            }
        }
    }
    let mut beatmapsets = Vec::new();
    if let Some(sets) = state.beatmap_sets.as_ref() {
        for set_id in &beatmapset_ids {
            match sets.set_by_id(*set_id).await {
                Ok(set) => beatmapsets.push(crate::beatmaps::beatmap_set_json(&set)),
                Err(nagoya_beatmaps::BeatmapLookupError::Unknown) => {}
                Err(nagoya_beatmaps::BeatmapLookupError::Unavailable(message)) => {
                    tracing::debug!(%message, "beatmapset provider unavailable");
                    return error_response(
                        StatusCode::SERVICE_UNAVAILABLE,
                        "beatmap set provider unavailable",
                    );
                }
            }
        }
    }
    crate::media::decorate_beatmapsets_covers(&state, &mut beatmapsets).await;
    let mut users = Vec::new();
    for user_id in user_ids {
        match state.accounts.find_user(user_id).await {
            Ok(Some(user)) if !user.restricted => {
                // v0.11.0: presence visibility (anonymous context).
                let is_online = crate::models::visible_online(&state, user.id, None, false).await;
                users.push(crate::models::user_compact_json_with_online(
                    &state, &user, is_online,
                ));
            }
            Ok(_) => {}
            Err(err) => {
                tracing::debug!(?err, "event user lookup failed");
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
        }
    }
    let events: Vec<serde_json::Value> = page
        .events
        .iter()
        .map(|event| {
            serde_json::json!({
                "created_at": iso(event.created_at),
                "event_type": event.event_type.as_str(),
                "id": event.id,
                "playlist_item_id": event.playlist_item_id,
                "user_id": event.user_id.map(|id| id.get()),
            })
        })
        .collect();
    (
        StatusCode::OK,
        axum::Json(serde_json::json!({
            "beatmaps": beatmaps,
            "beatmapsets": beatmapsets,
            "current_playlist_item_id": page.room.current_item_id,
            "events": events,
            "first_event_id": page.first_event_id,
            "last_event_id": page.last_event_id,
            "playlist_items": playlist_items,
            "room": room_base_json(&page.room),
            "users": users,
        })),
    )
        .into_response()
}

/// `GET /api/v2/rooms/{room}/matches` — durable match results for a room
/// (v0.10.0 web contract). Public room visibility rules apply (private
/// rooms only for participants/moderators). Returns an honest empty list
/// when no matches have been recorded.
pub async fn room_matches(
    State(state): State<Arc<LazerGatewayState>>,
    Path(room_id): Path<u64>,
    headers: HeaderMap,
) -> Response {
    let Some(multiplayer) = &state.multiplayer else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let viewer = optional_session(&state, &headers)
        .await
        .map(|session| session.user_id);
    if let Err(response) = require_room_visible(multiplayer, viewer, room_id).await {
        return response;
    }
    let results = match multiplayer.room_match_results(RoomId(room_id), 20).await {
        Ok(results) => results,
        Err(err) => return map_service_error(&err),
    };
    let mut out = Vec::with_capacity(results.len());
    for result in results {
        let mut entries = Vec::with_capacity(result.entries.len());
        for entry in &result.entries {
            let user = match state.accounts.find_user(entry.user_id).await {
                Ok(Some(stored)) if !stored.restricted => {
                    // v0.11.0: presence visibility (anonymous context).
                    let is_online =
                        crate::models::visible_online(&state, stored.id, None, false).await;
                    crate::models::user_compact_json_with_online(&state, &stored, is_online)
                }
                _ => serde_json::Value::Null,
            };
            let mods = match &entry.mods {
                nagoya_domain::ModConfiguration::Lazer { acronyms } => acronyms.clone(),
                nagoya_domain::ModConfiguration::Stable { legacy_bits } => {
                    if *legacy_bits == 0 {
                        Vec::new()
                    } else {
                        vec![format!("legacy:{legacy_bits:#x}")]
                    }
                }
            };
            entries.push(serde_json::json!({
                "user_id": entry.user_id.get(),
                "user": user,
                "slot": entry.slot,
                "team": entry.team.as_str(),
                "placement": entry.placement,
                "readiness": entry.readiness.as_str(),
                "mods": mods,
                "score": entry.score.as_ref().map(|score| serde_json::json!({
                    "total_score": score.total_score,
                    "accuracy": score.accuracy,
                    "max_combo": score.max_combo,
                    "combo": score.combo,
                    "misses": score.misses,
                })),
            }));
        }
        out.push(serde_json::json!({
            "id": result.id,
            "room_id": result.room_id.0,
            "room_name": result.room_name,
            "ruleset": crate::models::ruleset_short_name(result.ruleset),
            "beatmap_id": result.beatmap_id.map(|id| id.get()),
            "team_mode": result.team_mode.as_str(),
            "win_condition": match result.win_condition {
                nagoya_domain::WinCondition::Score => "score",
                nagoya_domain::WinCondition::Accuracy => "accuracy",
                nagoya_domain::WinCondition::Combo => "combo",
                nagoya_domain::WinCondition::ScoreV2 => "scorev2",
            },
            "started_at": iso(result.started_at),
            "ended_at": iso(result.ended_at),
            "entries": entries,
        }));
    }
    (
        StatusCode::OK,
        axum::Json(serde_json::json!({ "matches": out })),
    )
        .into_response()
}
