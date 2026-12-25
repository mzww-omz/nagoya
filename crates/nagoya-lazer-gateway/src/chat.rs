//! Lazer social endpoints (v0.3.0): chat channels, messages, updates,
//! friends and blocks.
//!
//! Contract evidence (primary): ppy/osu @ `88a1332` request classes
//! (`ListChannelsRequest`, `GetChannelRequest`, `JoinChannelRequest`,
//! `LeaveChannelRequest`, `GetMessagesRequest`, `PostMessageRequest`,
//! `CreateNewPrivateMessageRequest`, `GetUpdatesRequest`,
//! `GetFriendsRequest`/`AddFriendRequest`/`DeleteFriendRequest`,
//! `GetBlocksRequest`/`BlockUserRequest`/`UnblockUserRequest`) and
//! response models (`Message`, `Channel`, `APIRelation`,
//! `GetUpdatesResponse`, `AddFriendResponse`); ppy/osu-web @ `110e9d0`
//! routes (`routes/web.php` chat/friends/blocks groups) and transformers
//! (`MessageTransformer`, `ChannelTransformer`, `UserRelationTransformer`).
//!
//! Implemented subset and honest deviations (docs/compatibility.md):
//!
//! - Response JSON emits the field subset Nagoya can honor; missing
//!   fields default client-side. `relation_type` is emitted lowercase
//!   ("friend"/"block") matching osu-web; the client's
//!   StringEnumConverter reads case-insensitively.
//! - `GET /api/v2/chat/updates` returns immediately (no long-poll
//!   hold); messages come from persistent history (`since`) merged with
//!   the session's realtime outbox events, deduplicated by message ID.
//! - Parameter reading accepts query string, form body, JSON body and
//!   multipart/form-data (the actual client sends POST parameters as
//!   multipart via osu.Framework `WebRequest.AddParameter`; observed
//!   2026-12-19, fixed in `6003af4`).
//! - Realtime delivery to lazer clients runs over the notifications
//!   WebSocket (`notifications_ws.rs`, v0.3.1, actual-client verified);
//!   this module's REST endpoints are the history/catch-up path. The
//!   v0.3.0 note "chat uses REST polling, not SignalR" was corrected
//!   with actual-client evidence: realtime chat uses the
//!   notifications WebSocket, not SignalR and not pure polling.

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use nagoya_auth::SessionToken;
use nagoya_domain::{PlayerSession, UserId};
use nagoya_social::{ChannelId, ChatMessage, MessageId, SocialError, SocialEvent, SocialService};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tracing::{debug, warn};

use crate::me::unix_to_iso;
use crate::oauth::LazerGatewayState;
use crate::params::merged_params;

/// The social service, or a 404 response when not attached.
macro_rules! social_or_404 {
    ($state:expr) => {
        match &$state.social {
            Some(social) => social,
            None => return StatusCode::NOT_FOUND.into_response(),
        }
    };
}

/// Resolve the bearer token to a session, registering it with the
/// social router so realtime events queue for the next updates poll.
pub(crate) async fn authenticate(
    state: &LazerGatewayState,
    headers: &HeaderMap,
) -> Result<PlayerSession, Response> {
    let Some(header) = headers.get(axum::http::header::AUTHORIZATION) else {
        return Err(unauthorized());
    };
    let Some(raw) = header.to_str().ok().and_then(|h| h.strip_prefix("Bearer ")) else {
        return Err(unauthorized());
    };
    let Some(token) = SessionToken::parse(raw) else {
        return Err(unauthorized());
    };
    match state.sessions.resolve(&token).await {
        Ok(Some(session)) => {
            if let Some(social) = &state.social {
                social
                    .router()
                    .register_session(session.id, session.user_id);
            }
            Ok(session)
        }
        Ok(None) => Err(unauthorized()),
        Err(err) => {
            warn!(%err, "session resolution failed");
            Err(StatusCode::INTERNAL_SERVER_ERROR.into_response())
        }
    }
}

fn unauthorized() -> Response {
    let mut response = (StatusCode::UNAUTHORIZED, "unauthorized").into_response();
    response.headers_mut().insert(
        axum::http::header::WWW_AUTHENTICATE,
        "Bearer realm=\"nagoya\"".parse().unwrap(),
    );
    response
}

/// Map a social error to an HTTP response (osu-web uses 404 for
/// unknown channels, 403 for permission failures, 422 for validation).
fn social_error_response(err: &SocialError) -> Response {
    fn error(status: StatusCode, message: String) -> Response {
        (status, axum::Json(json!({"error": message}))).into_response()
    }
    match err {
        SocialError::NotFound => error(StatusCode::NOT_FOUND, "not found".to_owned()),
        SocialError::ModeratorRequired => {
            error(StatusCode::FORBIDDEN, "moderator required".to_owned())
        }
        SocialError::Forbidden(reason) => error(StatusCode::FORBIDDEN, reason.clone()),
        SocialError::Blocked => error(StatusCode::FORBIDDEN, "message blocked".to_owned()),
        SocialError::TargetSilenced => {
            error(StatusCode::FORBIDDEN, "target is silenced".to_owned())
        }
        SocialError::Silenced(until) => error(
            StatusCode::FORBIDDEN,
            format!("you are silenced until unix time {until}"),
        ),
        SocialError::TooLong { max } => error(
            StatusCode::UNPROCESSABLE_ENTITY,
            format!("message exceeds the {max} character limit"),
        ),
        SocialError::Empty => error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "message must not be empty".to_owned(),
        ),
        SocialError::InvalidNotificationDetails => error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "notification details must be a JSON object".to_owned(),
        ),
        // v0.11.0: internal generation path only; gateways never
        // expose arbitrary notification creation, so this surfaces
        // as a honest 422 if it ever reaches a client boundary.
        SocialError::NotificationDisabled => error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "the recipient disabled this notification category".to_owned(),
        ),
        SocialError::RateLimited(retry) => error(
            StatusCode::TOO_MANY_REQUESTS,
            format!("rate limit exceeded; retry after {retry:?}"),
        ),
        SocialError::Storage(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

/// A chat message JSON shape (ppy/osu `Message` /
/// osu-web `MessageTransformer` field names).
#[derive(Debug, Serialize)]
pub(crate) struct MessageJson {
    pub(crate) message_id: u64,
    pub(crate) channel_id: u64,
    pub(crate) sender_id: i32,
    pub(crate) content: String,
    pub(crate) is_action: bool,
    pub(crate) timestamp: String,
    /// "plain" for normal messages, "action" for /me actions
    /// (osu-web `MessageTransformer`).
    #[serde(rename = "type")]
    pub(crate) kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) uuid: Option<String>,
    pub(crate) sender: SenderJson,
}

#[derive(Debug, Serialize)]
pub(crate) struct SenderJson {
    pub(crate) id: i32,
    pub(crate) username: String,
}

/// A channel JSON shape (ppy/osu `Channel` / osu-web
/// `ChannelTransformer` field names; subset Nagoya honors).
#[derive(Debug, Serialize)]
pub(crate) struct ChannelJson {
    channel_id: u64,
    name: String,
    description: String,
    #[serde(rename = "type")]
    kind: &'static str,
    moderated: bool,
    message_length_limit: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    last_message_id: Option<u64>,
    /// The viewer's persisted read marker (osu-web `ChannelTransformer`
    /// `last_read_id` include; ppy/osu `Channel.LastReadId`). Shared with
    /// the stable gateway's `channel_members.last_read_message_id`.
    #[serde(skip_serializing_if = "Option::is_none")]
    last_read_id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    active_user_count: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    current_user_attributes: Option<Value>,
    /// PM channels only: the other participant's user ID
    /// (ppy/osu @ 88a1332 `Channel.userIds` — "every joined user
    /// except the current logged in user, currently only returned
    /// for PM channels").
    #[serde(skip_serializing_if = "Option::is_none")]
    users: Option<Vec<i32>>,
}

/// An APIRelation JSON shape (ppy/osu `APIRelation` /
/// osu-web `UserRelationTransformer`).
#[derive(Debug, Serialize)]
struct RelationJson {
    target_id: i32,
    relation_type: &'static str,
    mutual: bool,
}

pub(crate) async fn message_json(
    state: &LazerGatewayState,
    message: &ChatMessage,
    moderated_channel: bool,
) -> MessageJson {
    let sender = state
        .accounts
        .find_user(message.sender_id)
        .await
        .ok()
        .flatten();
    MessageJson {
        message_id: message.id.0,
        channel_id: message.channel_id.0,
        sender_id: message.sender_id.get(),
        content: message.content.clone(),
        is_action: message.is_action,
        timestamp: format!("{}Z", unix_to_iso(message.sent_at.unix())),
        kind: if message.is_action {
            "action"
        } else if moderated_channel {
            "markdown"
        } else {
            "plain"
        },
        uuid: message.client_uuid.clone(),
        sender: SenderJson {
            id: message.sender_id.get(),
            username: sender.map(|u| u.username.to_string()).unwrap_or_default(),
        },
    }
}

pub(crate) async fn channel_json(
    state: &LazerGatewayState,
    social: &SocialService,
    channel: &nagoya_social::SocialChannel,
    viewer: UserId,
    include_attributes: bool,
) -> ChannelJson {
    // PM channels display the partner's username (resolved per viewer).
    let name = if channel.kind == nagoya_social::ChannelKind::Pm {
        let partner = channel
            .pm_participants()
            .map(|(a, b)| if a == viewer { b } else { a });
        match partner {
            Some(pid) => state
                .accounts
                .find_user(pid)
                .await
                .ok()
                .flatten()
                .map(|u| u.username.to_string())
                .unwrap_or_else(|| channel.name.clone()),
            None => channel.name.clone(),
        }
    } else {
        channel.name.clone()
    };
    let member_count = social.member_count(channel.id).await.ok();
    let last_read_id = social
        .find_membership(channel.id, viewer)
        .await
        .ok()
        .flatten()
        .and_then(|membership| membership.last_read_message_id)
        .map(|id| id.0);
    let last_message_id = social
        .latest_message_id(channel.id)
        .await
        .ok()
        .flatten()
        .map(|id| id.0);
    let attributes = if include_attributes {
        let can_message = social.check_write(viewer, channel).await.is_ok();
        let can_message_error = social
            .check_write(viewer, channel)
            .await
            .err()
            .map(|e| e.to_string());
        Some(json!({
            "can_message": can_message,
            "can_message_error": can_message_error,
            "can_list_users": true,
            "last_read_id": last_read_id,
        }))
    } else {
        None
    };
    // PM channels carry the other participant's ID in `users`
    // (ppy/osu Channel.userIds); the client uses it for the
    // conversation tab name/icon.
    let users = if channel.kind == nagoya_social::ChannelKind::Pm {
        channel
            .pm_participants()
            .and_then(|(a, b)| {
                if a == viewer {
                    Some(b)
                } else if b == viewer {
                    Some(a)
                } else {
                    None
                }
            })
            .map(|partner| vec![partner.get()])
    } else {
        None
    };
    ChannelJson {
        channel_id: channel.id.0,
        name,
        description: channel.topic.clone(),
        kind: channel.kind.as_str(),
        moderated: channel.moderated,
        message_length_limit: social.config().message_max_len,
        last_message_id,
        last_read_id,
        active_user_count: member_count,
        current_user_attributes: attributes,
        users,
    }
}

fn param_i64(params: &std::collections::HashMap<String, String>, key: &str) -> Option<i64> {
    params.get(key).and_then(|v| v.parse().ok())
}

// --- channels ---

/// `GET /api/v2/chat/channels` — list public channels
/// (`ListChannelsRequest`).
pub async fn list_channels(
    State(state): State<Arc<LazerGatewayState>>,
    headers: HeaderMap,
) -> Response {
    let social = social_or_404!(state);
    let session = match authenticate(&state, &headers).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let channels = match social.list_public_channels().await {
        Ok(c) => c,
        Err(err) => {
            warn!(%err, "channel listing failed");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    let mut out = Vec::with_capacity(channels.len());
    for channel in &channels {
        out.push(channel_json(&state, social, channel, session.user_id, false).await);
    }
    (StatusCode::OK, axum::Json(out)).into_response()
}

/// `GET /api/v2/chat/channels/{id}` — channel details
/// (`GetChannelRequest` → `GetChannelResponse`).
///
/// Response shape per ppy/osu @ `88a1332` `GetChannelResponse`
/// (`{ "channel": …, "users": […] }`) and ppy/osu-web @ `110e9d0`
/// `ChannelsController@show`, which also 404s when the requester is
/// not a member. Observed 2026-12-19: the actual client crashed with
/// a NullReferenceException when this endpoint returned the bare
/// channel object (`response.Channel` was null; see
/// docs/verification/actual-client-report.md).
pub async fn get_channel(
    State(state): State<Arc<LazerGatewayState>>,
    Path(channel_id): Path<u64>,
    headers: HeaderMap,
) -> Response {
    let social = social_or_404!(state);
    let session = match authenticate(&state, &headers).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let channel = match social.find_channel_by_id(ChannelId(channel_id)).await {
        Ok(Some(c)) => c,
        Ok(None) => return StatusCode::NOT_FOUND.into_response(),
        Err(err) => {
            warn!(%err, "channel lookup failed");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    // osu-web ChannelsController@show: 404 unless the requester is a
    // member of the channel.
    let is_member = match social.list_memberships(session.user_id).await {
        Ok(memberships) => memberships.iter().any(|c| c.id == channel.id),
        Err(err) => {
            warn!(%err, "membership listing failed");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    if !is_member {
        return StatusCode::NOT_FOUND.into_response();
    }
    let channel_json = channel_json(&state, social, &channel, session.user_id, true).await;
    // Bounded member list (osu-web sends the channel's visible users;
    // the client only resolves display names from it).
    let users = match social.list_members(session.user_id, channel.id).await {
        Ok(members) => members
            .iter()
            .take(50)
            .map(|m| {
                json!({
                    "id": m.user_id.get(),
                    "username": m.username.to_string(),
                })
            })
            .collect::<Vec<_>>(),
        Err(err) => {
            warn!(%err, "member listing failed");
            Vec::new()
        }
    };
    (
        StatusCode::OK,
        axum::Json(json!({
            "channel": channel_json,
            "users": users,
        })),
    )
        .into_response()
}

/// `PUT /api/v2/chat/channels/{id}/users/{user}` — join
/// (`JoinChannelRequest`; the path user must be the caller, verified
/// against osu-web `ChannelsController@join`).
pub async fn join_channel(
    State(state): State<Arc<LazerGatewayState>>,
    Path((channel_id, user_id)): Path<(u64, i32)>,
    headers: HeaderMap,
) -> Response {
    let social = social_or_404!(state);
    let session = match authenticate(&state, &headers).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    if session.user_id.get() != user_id {
        return StatusCode::FORBIDDEN.into_response();
    }
    match social
        .join_channel(session.user_id, ChannelId(channel_id))
        .await
    {
        Ok(channel) => {
            let json = channel_json(&state, social, &channel, session.user_id, true).await;
            (StatusCode::OK, axum::Json(json)).into_response()
        }
        Err(err) => social_error_response(&err),
    }
}

/// `DELETE /api/v2/chat/channels/{id}/users/{user}` — leave
/// (`LeaveChannelRequest`).
pub async fn leave_channel(
    State(state): State<Arc<LazerGatewayState>>,
    Path((channel_id, user_id)): Path<(u64, i32)>,
    headers: HeaderMap,
) -> Response {
    let social = social_or_404!(state);
    let session = match authenticate(&state, &headers).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    if session.user_id.get() != user_id {
        return StatusCode::FORBIDDEN.into_response();
    }
    match social
        .leave_channel(session.user_id, ChannelId(channel_id))
        .await
    {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(err) => social_error_response(&err),
    }
}

/// `PUT /api/v2/chat/channels/{id}/mark-as-read/{message}` — persist
/// the caller's read marker (v0.4.1; `MarkChannelAsReadRequest`).
///
/// Contract: osu-web `ChannelsController@markAsRead` → 204 No Content;
/// membership required (`UserChannel::firstOrFail` → 404); the marker
/// is monotonic (never moves backwards). The pinned client treats the
/// request as fire-and-forget (ppy/osu @ 88a1332 `ChannelManager.
/// MarkChannelAsRead`).
pub async fn mark_channel_as_read(
    State(state): State<Arc<LazerGatewayState>>,
    Path((channel_id, message_id)): Path<(u64, u64)>,
    headers: HeaderMap,
) -> Response {
    let social = social_or_404!(state);
    let session = match authenticate(&state, &headers).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    match social
        .mark_channel_read(
            session.user_id,
            ChannelId(channel_id),
            nagoya_social::MessageId(message_id),
        )
        .await
    {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(err) => social_error_response(&err),
    }
}

/// Query parameters for message history (`GetMessagesRequest`).
#[derive(Debug, Deserialize)]
pub struct MessagesQuery {
    limit: Option<u32>,
    since: Option<u64>,
    until: Option<u64>,
}

/// `GET /api/v2/chat/channels/{id}/messages` — history
/// (`GetMessagesRequest`; limit clamped to 1..=50 per osu-web).
pub async fn get_messages(
    State(state): State<Arc<LazerGatewayState>>,
    Path(channel_id): Path<u64>,
    Query(query): Query<MessagesQuery>,
    headers: HeaderMap,
) -> Response {
    let social = social_or_404!(state);
    let session = match authenticate(&state, &headers).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let messages = match social
        .history(
            session.user_id,
            ChannelId(channel_id),
            query.limit.unwrap_or(50),
            query.since.map(MessageId),
            query.until.map(MessageId),
        )
        .await
    {
        Ok(m) => m,
        Err(err) => return social_error_response(&err),
    };
    let channel = social
        .find_channel_by_id(ChannelId(channel_id))
        .await
        .ok()
        .flatten();
    let moderated = channel.as_ref().is_some_and(|c| c.moderated);
    let mut out = Vec::with_capacity(messages.len());
    for message in &messages {
        out.push(message_json(&state, message, moderated).await);
    }
    (StatusCode::OK, axum::Json(out)).into_response()
}

/// `POST /api/v2/chat/channels/{id}/messages` — send a channel message
/// (`PostMessageRequest`: parameters `message`, `is_action`, `uuid`).
pub async fn post_message(
    State(state): State<Arc<LazerGatewayState>>,
    Path(channel_id): Path<u64>,
    Query(query): Query<std::collections::HashMap<String, String>>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    let social = social_or_404!(state);
    let session = match authenticate(&state, &headers).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let params = merged_params(&query, &headers, body).await;
    let Some(content) = params.get("message").cloned() else {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            axum::Json(json!({"error": "missing message parameter"})),
        )
            .into_response();
    };
    let is_action = params
        .get("is_action")
        .is_some_and(|v| v == "true" || v == "1");
    let uuid = params.get("uuid").cloned();
    match social
        .send_channel_message(
            session.user_id,
            ChannelId(channel_id),
            &content,
            is_action,
            uuid.as_deref(),
        )
        .await
    {
        Ok(outcome) => {
            let json = message_json(&state, &outcome.message, outcome.channel.moderated).await;
            (StatusCode::OK, axum::Json(json)).into_response()
        }
        Err(err) => social_error_response(&err),
    }
}

/// `POST /api/v2/chat/new` — start a private conversation
/// (`CreateNewPrivateMessageRequest`: `target_id`, `message`,
/// `is_action`, `uuid`; response `CreateNewPrivateMessageResponse`).
pub async fn new_conversation(
    State(state): State<Arc<LazerGatewayState>>,
    Query(query): Query<std::collections::HashMap<String, String>>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    let social = social_or_404!(state);
    let session = match authenticate(&state, &headers).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let params = merged_params(&query, &headers, body).await;
    let Some(target_id) = param_i64(&params, "target_id") else {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            axum::Json(json!({"error": "target user not found"})),
        )
            .into_response();
    };
    let Some(content) = params.get("message").cloned() else {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            axum::Json(json!({"error": "missing message parameter"})),
        )
            .into_response();
    };
    let is_action = params
        .get("is_action")
        .is_some_and(|v| v == "true" || v == "1");
    let uuid = params.get("uuid").cloned();

    // Resolve the target username (the social service addresses PMs by
    // username; the lazer contract uses target_id).
    let target_user_id = i32::try_from(target_id).ok().and_then(UserId::new);
    let target = match target_user_id {
        Some(uid) => match state.accounts.find_user(uid).await {
            Ok(Some(user)) => user,
            _ => {
                return (
                    StatusCode::UNPROCESSABLE_ENTITY,
                    axum::Json(json!({"error": "target user not found"})),
                )
                    .into_response()
            }
        },
        None => {
            return (
                StatusCode::UNPROCESSABLE_ENTITY,
                axum::Json(json!({"error": "target user not found"})),
            )
                .into_response()
        }
    };
    match social
        .send_private_message(
            session.user_id,
            target.username.as_str(),
            &content,
            is_action,
            uuid.as_deref(),
        )
        .await
    {
        Ok(outcome) => {
            let channel =
                channel_json(&state, social, &outcome.channel, session.user_id, false).await;
            let message = message_json(&state, &outcome.message, false).await;
            (
                StatusCode::OK,
                axum::Json(json!({
                    "channel": channel,
                    "message": message,
                    "new_channel_id": outcome.channel.id.0,
                })),
            )
                .into_response()
        }
        Err(err) => social_error_response(&err),
    }
}

/// Query parameters for updates (`GetUpdatesRequest`).
#[derive(Debug, Deserialize)]
pub struct UpdatesQuery {
    since: Option<u64>,
}

/// `GET /api/v2/chat/updates` — new messages and presence
/// (`GetUpdatesRequest`). Nagoya returns immediately (no long-poll
/// hold): messages are persistent history after `since` merged with the
/// session's realtime outbox events (the same `SocialEvent` stream the
/// stable gateway consumes), deduplicated by message ID.
pub async fn get_updates(
    State(state): State<Arc<LazerGatewayState>>,
    Query(query): Query<UpdatesQuery>,
    headers: HeaderMap,
) -> Response {
    let social = social_or_404!(state);
    let session = match authenticate(&state, &headers).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let since = query.since.unwrap_or(0);

    // Realtime outbox events for this session (shared event stream with
    // the stable gateway).
    let (events, dropped) = social.router().drain(session.id);
    if dropped > 0 {
        warn!(%session.user_id, dropped, "social events dropped (bounded queue)");
    }
    let mut outbox_messages: Vec<ChatMessage> = Vec::new();
    for event in events {
        match event {
            SocialEvent::ChannelMessage { message, .. }
            | SocialEvent::PrivateMessage { message, .. } => {
                if message.id.0 > since {
                    outbox_messages.push(message);
                }
            }
            SocialEvent::KickedFromChannel { channel_name, .. } => {
                // Lazers reconcile channel lists from `presence`; the
                // kick itself surfaces as a permission failure on the
                // next request (documented deviation).
                debug!(%channel_name, "kick event drained for lazer session");
            }
            SocialEvent::ChannelInfoUpdated { .. } => {}
            SocialEvent::ChannelJoined { .. } => {
                // The join itself is delivered as a `chat.channel.join`
                // socket event by the notifications WebSocket; presence
                // below is authoritative for REST polling clients.
            }
            SocialEvent::Notification { .. } => {
                // Persistent notifications are fetched from the REST
                // bundle; the WebSocket pushes them as `new` events.
            }
            SocialEvent::FriendAdded { .. }
            | SocialEvent::FriendRemoved { .. }
            | SocialEvent::NotificationsRead { .. } => {
                // v0.11.0 browser-realtime events: the lazer client
                // reconciles friends and notification read state through
                // its REST flow; no updates-entry is synthesized.
            }
        }
    }

    // Persistent history after `since` across the user's channels.
    let memberships = match social.list_memberships(session.user_id).await {
        Ok(m) => m,
        Err(err) => {
            warn!(%err, "membership listing failed");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    let mut by_id: std::collections::BTreeMap<u64, ChatMessage> = std::collections::BTreeMap::new();
    for message in outbox_messages {
        by_id.insert(message.id.0, message);
    }
    for channel in &memberships {
        if let Ok(messages) = social
            .history(
                session.user_id,
                channel.id,
                50,
                Some(MessageId(since)),
                None,
            )
            .await
        {
            for message in messages {
                by_id.insert(message.id.0, message);
            }
        }
    }

    let mut messages_json = Vec::with_capacity(by_id.len());
    for message in by_id.values() {
        let moderated = memberships
            .iter()
            .find(|c| c.id == message.channel_id)
            .is_some_and(|c| c.moderated);
        messages_json.push(message_json(&state, message, moderated).await);
    }

    // Presence: the user's current channels (authoritative; clients
    // reconcile joins/parts/kicks against it).
    let mut presence_json = Vec::with_capacity(memberships.len());
    for channel in &memberships {
        presence_json.push(channel_json(&state, social, channel, session.user_id, false).await);
    }

    (
        StatusCode::OK,
        axum::Json(json!({
            "presence": presence_json,
            "messages": messages_json,
        })),
    )
        .into_response()
}

// --- friends, blocks and mutes (bearer or web cookie auth) ---

async fn relation_auth(
    state: &LazerGatewayState,
    headers: &HeaderMap,
    mutating: bool,
) -> Result<UserId, Response> {
    let auth = match crate::web_auth::resolve_auth(state, headers).await {
        Ok(Some(auth)) => auth,
        Ok(None) => return Err(StatusCode::UNAUTHORIZED.into_response()),
        Err(status) => return Err(status.into_response()),
    };
    if mutating {
        crate::web_auth::verify_csrf(headers, auth.method)?;
    }
    Ok(auth.user_id)
}

fn relation_target(
    query: &std::collections::HashMap<String, String>,
    params: &std::collections::HashMap<String, String>,
) -> Option<UserId> {
    query
        .get("target")
        .or_else(|| params.get("target"))
        .or_else(|| params.get("user_id"))
        .or_else(|| query.get("user_id"))
        .and_then(|v| v.parse::<i32>().ok())
        .and_then(UserId::new)
}

/// `GET /api/v2/friends` — list friend relations (`GetFriendsRequest`
/// → `List<APIRelation>`). Bearer or web session cookie.
pub async fn list_friends(
    State(state): State<Arc<LazerGatewayState>>,
    headers: HeaderMap,
) -> Response {
    let social = social_or_404!(state);
    let user_id = match relation_auth(&state, &headers, false).await {
        Ok(id) => id,
        Err(r) => return r,
    };
    let friends = match social.list_friends(user_id).await {
        Ok(f) => f,
        Err(err) => {
            warn!(%err, "friends listing failed");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    let mut out = Vec::with_capacity(friends.len());
    for friend in friends {
        let mutual = social
            .is_friend(friend.user_id, user_id)
            .await
            .unwrap_or(false);
        out.push(RelationJson {
            target_id: friend.user_id.get(),
            relation_type: "friend",
            mutual,
        });
    }
    (StatusCode::OK, axum::Json(out)).into_response()
}

/// `POST /api/v2/friends?target={id}` — add a friend.
pub async fn add_friend(
    State(state): State<Arc<LazerGatewayState>>,
    Query(query): Query<std::collections::HashMap<String, String>>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    let social = social_or_404!(state);
    let user_id = match relation_auth(&state, &headers, true).await {
        Ok(id) => id,
        Err(r) => return r,
    };
    let params = merged_params(&query, &headers, body).await;
    let Some(target_id) = relation_target(&query, &params) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if target_id == user_id {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            axum::Json(json!({"error": "cannot friend yourself"})),
        )
            .into_response();
    }
    match social.add_friend(user_id, target_id).await {
        Ok(_) => {
            let mutual = social.is_friend(target_id, user_id).await.unwrap_or(false);
            (
                StatusCode::OK,
                axum::Json(json!({
                    "user_relation": RelationJson {
                        target_id: target_id.get(),
                        relation_type: "friend",
                        mutual,
                    }
                })),
            )
                .into_response()
        }
        Err(err) => social_error_response(&err),
    }
}

/// `DELETE /api/v2/friends/{id}` — remove a friend.
pub async fn remove_friend(
    State(state): State<Arc<LazerGatewayState>>,
    Path(target_id): Path<i32>,
    headers: HeaderMap,
) -> Response {
    let social = social_or_404!(state);
    let user_id = match relation_auth(&state, &headers, true).await {
        Ok(id) => id,
        Err(r) => return r,
    };
    let Some(target) = UserId::new(target_id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match social.remove_friend(user_id, target).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => StatusCode::NOT_FOUND.into_response(),
        Err(err) => social_error_response(&err),
    }
}

/// `GET /api/v2/blocks` — list block relations (`GetBlocksRequest`).
pub async fn list_blocks(
    State(state): State<Arc<LazerGatewayState>>,
    headers: HeaderMap,
) -> Response {
    let social = social_or_404!(state);
    let user_id = match relation_auth(&state, &headers, false).await {
        Ok(id) => id,
        Err(r) => return r,
    };
    let blocks = match social.list_blocks(user_id).await {
        Ok(b) => b,
        Err(err) => {
            warn!(%err, "blocks listing failed");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    let out: Vec<RelationJson> = blocks
        .iter()
        .map(|b| RelationJson {
            target_id: b.user_id.get(),
            relation_type: "block",
            mutual: false,
        })
        .collect();
    (StatusCode::OK, axum::Json(out)).into_response()
}

/// `POST /api/v2/blocks?target={id}` — block a user.
pub async fn add_block(
    State(state): State<Arc<LazerGatewayState>>,
    Query(query): Query<std::collections::HashMap<String, String>>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    let social = social_or_404!(state);
    let user_id = match relation_auth(&state, &headers, true).await {
        Ok(id) => id,
        Err(r) => return r,
    };
    let params = merged_params(&query, &headers, body).await;
    let Some(target_id) = relation_target(&query, &params) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match social.block(user_id, target_id).await {
        Ok(_) => (
            StatusCode::OK,
            axum::Json(json!({
                "user_relation": RelationJson {
                    target_id: target_id.get(),
                    relation_type: "block",
                    mutual: false,
                }
            })),
        )
            .into_response(),
        Err(err) => social_error_response(&err),
    }
}

/// `DELETE /api/v2/blocks/{id}` — unblock a user.
pub async fn remove_block(
    State(state): State<Arc<LazerGatewayState>>,
    Path(target_id): Path<i32>,
    headers: HeaderMap,
) -> Response {
    let social = social_or_404!(state);
    let user_id = match relation_auth(&state, &headers, true).await {
        Ok(id) => id,
        Err(r) => return r,
    };
    let Some(target) = UserId::new(target_id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match social.unblock(user_id, target).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => StatusCode::NOT_FOUND.into_response(),
        Err(err) => social_error_response(&err),
    }
}

/// `GET /api/v2/mutes` — list mute relations (v0.10.0 web contract).
pub async fn list_mutes(
    State(state): State<Arc<LazerGatewayState>>,
    headers: HeaderMap,
) -> Response {
    let social = social_or_404!(state);
    let user_id = match relation_auth(&state, &headers, false).await {
        Ok(id) => id,
        Err(r) => return r,
    };
    let mutes = match social.list_mutes(user_id).await {
        Ok(m) => m,
        Err(err) => {
            warn!(%err, "mutes listing failed");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    let out: Vec<serde_json::Value> = mutes
        .iter()
        .map(|m| {
            json!({
                "target_id": m.user_id.get(),
                "relation_type": "mute",
                "mutual": false,
            })
        })
        .collect();
    (StatusCode::OK, axum::Json(out)).into_response()
}

/// `POST /api/v2/mutes?target={id}` — mute a user's channel messages.
pub async fn add_mute(
    State(state): State<Arc<LazerGatewayState>>,
    Query(query): Query<std::collections::HashMap<String, String>>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    let social = social_or_404!(state);
    let user_id = match relation_auth(&state, &headers, true).await {
        Ok(id) => id,
        Err(r) => return r,
    };
    let params = merged_params(&query, &headers, body).await;
    let Some(target_id) = relation_target(&query, &params) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match social.mute(user_id, target_id).await {
        Ok(_) => (
            StatusCode::OK,
            axum::Json(json!({
                "user_relation": {
                    "target_id": target_id.get(),
                    "relation_type": "mute",
                    "mutual": false,
                }
            })),
        )
            .into_response(),
        Err(err) => social_error_response(&err),
    }
}

/// `DELETE /api/v2/mutes/{id}` — unmute a user.
pub async fn remove_mute(
    State(state): State<Arc<LazerGatewayState>>,
    Path(target_id): Path<i32>,
    headers: HeaderMap,
) -> Response {
    let social = social_or_404!(state);
    let user_id = match relation_auth(&state, &headers, true).await {
        Ok(id) => id,
        Err(r) => return r,
    };
    let Some(target) = UserId::new(target_id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match social.unmute(user_id, target).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => StatusCode::NOT_FOUND.into_response(),
        Err(err) => social_error_response(&err),
    }
}

/// `POST /api/v2/reports` — file a report (v0.8.0).
///
/// Contract per ppy/osu-web @ `110e9d0` `ReportsController@store`
/// (route `POST /api/v2/reports` inside the api/v2 group, authentication
/// required, 204 No Content on success, 404 for unknown reportable
/// types) and ppy/osu @ `88a1332` `ChatReportRequest` /
/// `UserReportRequest` (parameters `reportable_type`, `reportable_id`,
/// `reason`, `comments`; sent as POST body parameters via osu.Framework
/// `WebRequest.AddParameter`).
///
/// Supported reportable types: `user` (the report target is the given
/// user ID) and `message` (the target is the message's author and the
/// message ID is recorded on the report). Any other type answers an
/// honest 404, mirroring osu-web's MorphMap rejection.
///
/// Documented deviation: Nagoya's report model stores a single reason
/// text (`migrations/0005_social.sql`), so a non-empty `comments`
/// parameter is appended to the reason separated by a blank line
/// instead of a separate column (osu-web stores both separately).
/// Rate limiting is enforced per reporter by the shared social service.
pub async fn file_report(
    State(state): State<Arc<LazerGatewayState>>,
    Query(query): Query<std::collections::HashMap<String, String>>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    let social = social_or_404!(state);
    let session = match authenticate(&state, &headers).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let params = merged_params(&query, &headers, body).await;

    let missing = |field: &str| {
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            axum::Json(json!({"error": format!("missing {field} parameter")})),
        )
            .into_response()
    };
    let Some(reportable_type) = params.get("reportable_type") else {
        return missing("reportable_type");
    };
    let Some(reportable_id_raw) = params.get("reportable_id") else {
        return missing("reportable_id");
    };
    let Some(reason) = params.get("reason") else {
        return missing("reason");
    };
    let Ok(reportable_id) = reportable_id_raw.parse::<u64>() else {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            axum::Json(json!({"error": "reportable_id must be an integer"})),
        )
            .into_response();
    };

    // Compose the single stored reason text (see the deviation note
    // above); the service validates the combined length.
    let reason_text = match params.get("comments") {
        Some(comments) if !comments.trim().is_empty() => {
            format!("{}\n\n{}", reason.trim(), comments.trim())
        }
        _ => reason.trim().to_owned(),
    };

    let result = match reportable_type.as_str() {
        "user" => {
            let Ok(raw) = i32::try_from(reportable_id) else {
                return StatusCode::NOT_FOUND.into_response();
            };
            let Some(target) = UserId::new(raw) else {
                return StatusCode::NOT_FOUND.into_response();
            };
            social
                .report(session.user_id, target, &reason_text, None)
                .await
        }
        "message" => {
            social
                .report_message(session.user_id, MessageId(reportable_id), &reason_text)
                .await
        }
        // osu-web aborts 404 for reportable types outside its morph map.
        _ => return StatusCode::NOT_FOUND.into_response(),
    };

    match result {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(err) => social_error_response(&err),
    }
}
