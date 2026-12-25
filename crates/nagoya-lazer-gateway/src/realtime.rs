//! Browser realtime endpoint (v0.11.0) — `GET /api/v2/realtime/ws`.
//!
//! **Nagoya extension.** No upstream client (osu!stable / osu!lazer)
//! uses this socket; it serves the first-party web frontend. The
//! existing lazer notifications socket (`/api/v2/notifications/ws`,
//! ppy/osu `WebSocketNotificationsClientConnector` contract) is
//! unchanged.
//!
//! The endpoint deliberately **reuses the existing event
//! infrastructure** instead of introducing a parallel event system:
//!
//! - Authentication reuses the web session architecture
//!   (`crate::web_auth::resolve_auth`): the HttpOnly `nagoya_session`
//!   cookie or an `Authorization: Bearer` token, resolved **before**
//!   the upgrade so unauthenticated clients receive a plain 401.
//!   Credentials never appear in URL query parameters.
//! - Events come from the shared `nagoya-social` per-session outbox
//!   (the same queue the stable gateway, the lazer notifications
//!   socket and the REST updates endpoint consume), the
//!   `nagoya-multiplayer` per-session outbox, and the
//!   `PresenceService` broadcast channel. Authorization (blocking,
//!   privacy, restricted users, private-room membership) is enforced
//!   by those services at delivery time; this module only translates
//!   domain events into browser JSON.
//! - Strict Origin validation: with `NAGOYA_WEB_ORIGINS` set, only
//!   the listed origins are accepted; otherwise only same-host
//!   origins (scheme://host matching the `Host` header) pass.
//!   Requests without an `Origin` header (non-browser clients) are
//!   governed by authentication alone.
//! - Bounded resources: the source outboxes are bounded
//!   (drop-oldest), sends carry a timeout so a slow consumer is
//!   disconnected instead of growing memory, and a heartbeat closes
//!   stale connections.
//! - Session expiration/revocation is re-checked periodically; a
//!   revoked or expired session receives a close frame (code 4001)
//!   and the connection ends. Graceful shutdown sends a close frame
//!   (code 1001) when the server shutters down.
//!
//! Wire contract (all frames are JSON text messages
//! `{"event": string, "data": object}`):
//!
//! | event | data | meaning |
//! |---|---|---|
//! | `snapshot` | `{unread_count, server_time}` | sent once on connect; authoritative starting state |
//! | `notification.new` | notification fields | a persistent notification was created |
//! | `notifications.read` | `{ids, unread_count}` | notifications were marked read (empty `ids` = all) |
//! | `friend.added` | `{user_id, username}` | the user added a friend |
//! | `friend.removed` | `{user_id}` | the user removed a friend |
//! | `presence` | `{user_id, online}` | a friend came online / went offline |
//! | `room.*` | `{room_id, ...}` | multiplayer room participant/lifecycle hints; the client re-fetches the room over REST |
//!
//! Clients must treat every event as a hint and reconcile through
//! the REST API after reconnecting (the REST bundle is authoritative).

use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use nagoya_domain::{PlayerSession, Timestamp, UserId};
use nagoya_social::SocialEvent;
use serde_json::json;
use tracing::{debug, warn};

use crate::oauth::LazerGatewayState;
use crate::web_auth::resolve_auth;

/// How often the socket task drains the session's social and
/// multiplayer outboxes. Bounded polling of in-memory queues; no
/// locks are held across network or database operations.
const DRAIN_INTERVAL: Duration = Duration::from_millis(100);

/// Heartbeat ping interval.
const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(30);

/// A connection with no inbound frame within this window is stale
/// and is closed (dead peer detection beyond TCP keepalive).
const STALE_TIMEOUT: Duration = Duration::from_secs(75);

/// How often the session is revalidated against the session service
/// (revocation/expiration handling) and the friend list refreshed.
const REVALIDATE_INTERVAL: Duration = Duration::from_secs(60);

/// Maximum time a single socket send may take before the consumer is
/// judged too slow and the connection is closed.
const SEND_TIMEOUT: Duration = Duration::from_secs(10);

/// Close code used when the session was revoked or expired.
const CLOSE_SESSION_ENDED: u16 = 4001;

/// Realtime socket timing configuration (v0.11.0). Production
/// defaults favor battery- and bandwidth-friendly intervals; tests
/// override them with [`LazerGatewayState::with_realtime_config`].
#[derive(Debug, Clone)]
pub struct RealtimeConfig {
    /// Outbox drain cadence.
    pub drain_interval: Duration,
    /// Heartbeat ping cadence.
    pub heartbeat_interval: Duration,
    /// Stale-peer timeout (no inbound frame within this window).
    pub stale_timeout: Duration,
    /// Session revalidation + friend refresh cadence.
    pub revalidate_interval: Duration,
    /// Per-send timeout (slow-consumer protection).
    pub send_timeout: Duration,
}

impl Default for RealtimeConfig {
    fn default() -> Self {
        Self {
            drain_interval: DRAIN_INTERVAL,
            heartbeat_interval: HEARTBEAT_INTERVAL,
            stale_timeout: STALE_TIMEOUT,
            revalidate_interval: REVALIDATE_INTERVAL,
            send_timeout: SEND_TIMEOUT,
        }
    }
}

fn error_response(status: StatusCode, message: &str) -> Response {
    (status, axum::Json(json!({ "error": message }))).into_response()
}

/// Strict Origin validation for the browser socket (v0.11.0).
///
/// With an explicit allowlist (`NAGOYA_WEB_ORIGINS`), only listed
/// origins pass. Otherwise only same-host origins pass (the origin's
/// scheme://host must equal the `Host` header), which is the correct
/// default for same-origin deployments and reverse-proxied setups.
/// Requests without an `Origin` header are not browser-initiated and
/// are governed by authentication alone.
fn origin_allowed(state: &LazerGatewayState, headers: &HeaderMap) -> bool {
    let Some(origin) = headers
        .get(header::ORIGIN)
        .and_then(|value| value.to_str().ok())
    else {
        return true;
    };
    if let Some(allowed) = &state.realtime_origins {
        return allowed.iter().any(|entry| entry == origin);
    }
    let Some(host) = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
    else {
        return false;
    };
    let origin_host = origin
        .strip_prefix("https://")
        .or_else(|| origin.strip_prefix("http://"));
    matches!(origin_host, Some(candidate) if candidate == host)
}

/// `GET /api/v2/realtime/ws` — upgrade to the browser realtime
/// socket. Authentication and Origin validation happen **before**
/// the upgrade so rejected clients receive a plain HTTP error.
pub async fn ws_handler(
    State(state): State<Arc<LazerGatewayState>>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    if state.social.is_none() {
        return StatusCode::NOT_FOUND.into_response();
    }
    if !origin_allowed(&state, &headers) {
        return error_response(StatusCode::FORBIDDEN, "origin not allowed");
    }
    let auth = match resolve_auth(&state, &headers).await {
        Ok(Some(auth)) => auth,
        Ok(None) => {
            return error_response(StatusCode::UNAUTHORIZED, "authentication required");
        }
        Err(status) => return status.into_response(),
    };
    let session = match state.sessions.find_by_id(auth.session_id).await {
        Ok(Some(session)) if session.is_usable_at(Timestamp::now()) => session,
        Ok(_) => {
            return error_response(StatusCode::UNAUTHORIZED, "authentication required");
        }
        Err(err) => {
            warn!(%err, "session lookup failed");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    upgrade.on_upgrade(move |socket| handle_socket(state, session, socket))
}

/// Send one JSON text frame within `timeout`; a slow consumer
/// fails the send and the connection is closed by the caller.
async fn send_json(
    socket: &mut WebSocket,
    payload: serde_json::Value,
    timeout: Duration,
) -> Result<(), ()> {
    let frame = Message::Text(payload.to_string().into());
    match tokio::time::timeout(timeout, socket.send(frame)).await {
        Ok(Ok(())) => Ok(()),
        Ok(Err(err)) => {
            debug!(%err, "realtime socket send failed");
            Err(())
        }
        Err(_) => {
            debug!("realtime socket send timed out (slow consumer)");
            Err(())
        }
    }
}

async fn close_socket(socket: &mut WebSocket, code: u16, reason: &'static str, timeout: Duration) {
    let frame = CloseFrame {
        code,
        reason: reason.into(),
    };
    let _ = tokio::time::timeout(timeout, socket.send(Message::Close(Some(frame)))).await;
}

/// Translate one social outbox event into browser frames. Returns
/// the frames to send; events without a browser contract (chat
/// messages — the web frontend has no chat surface in v0.11.0)
/// produce none.
fn social_event_frames(event: &SocialEvent) -> Vec<serde_json::Value> {
    match event {
        SocialEvent::Notification { notification } => vec![json!({
            "event": "notification.new",
            "data": crate::notifications_ws::notification_event_json(notification),
        })],
        SocialEvent::FriendAdded {
            friend_id,
            friend_name,
        } => vec![json!({
            "event": "friend.added",
            "data": { "user_id": friend_id.get(), "username": friend_name },
        })],
        SocialEvent::FriendRemoved { friend_id } => vec![json!({
            "event": "friend.removed",
            "data": { "user_id": friend_id.get() },
        })],
        SocialEvent::NotificationsRead { ids, unread_count } => vec![json!({
            "event": "notifications.read",
            "data": { "ids": ids, "unread_count": unread_count },
        })],
        SocialEvent::ChannelMessage { .. }
        | SocialEvent::PrivateMessage { .. }
        | SocialEvent::KickedFromChannel { .. }
        | SocialEvent::ChannelInfoUpdated { .. }
        | SocialEvent::ChannelJoined { .. } => Vec::new(),
    }
}

/// Translate one multiplayer outbox event into a browser frame.
/// High-frequency game-domain events (scores, countdowns, slot
/// updates) are omitted; the browser room surface re-fetches room
/// state over REST when it receives a hint.
fn multiplayer_event_frame(event: &nagoya_multiplayer::MultiplayerEvent) -> Option<serde_json::Value> {
    use nagoya_multiplayer::MultiplayerEvent as E;
    let (name, data) = match event {
        E::PlayerJoined {
            room_id,
            user_id,
            username,
            ..
        } => (
            "room.player_joined",
            json!({ "room_id": room_id.0, "user_id": user_id.get(), "username": username }),
        ),
        E::PlayerLeft {
            room_id, user_id, ..
        } => (
            "room.player_left",
            json!({ "room_id": room_id.0, "user_id": user_id.get() }),
        ),
        E::HostChanged {
            room_id, new_host, ..
        } => (
            "room.host_changed",
            json!({ "room_id": room_id.0, "new_host": new_host.get() }),
        ),
        E::RoomUpdated { room } => (
            "room.updated",
            json!({ "room_id": room.id.0, "name": room.name }),
        ),
        E::RoomClosed { room_id, name } => (
            "room.closed",
            json!({ "room_id": room_id.0, "name": name }),
        ),
        E::MatchStarted { room_id, .. } => {
            ("room.match_started", json!({ "room_id": room_id.0 }))
        }
        E::MatchCompleted { room_id, .. } => {
            ("room.match_completed", json!({ "room_id": room_id.0 }))
        }
        E::MatchAborted { room_id } => {
            ("room.match_aborted", json!({ "room_id": room_id.0 }))
        }
        E::ReturnedToLobby { room_id } => {
            ("room.returned_to_lobby", json!({ "room_id": room_id.0 }))
        }
        E::Invited {
            room_id,
            name,
            from,
            from_name,
        } => (
            "room.invited",
            json!({
                "room_id": room_id.0,
                "name": name,
                "from": from.get(),
                "from_name": from_name,
            }),
        ),
        E::Kicked { room_id, name } => (
            "room.kicked",
            json!({ "room_id": room_id.0, "name": name }),
        ),
        E::RoomCreated { .. }
        | E::SlotUpdated { .. }
        | E::MatchCountdownStarted { .. }
        | E::MatchCountdownStopped { .. }
        | E::AllPlayersLoaded { .. }
        | E::ScoreUpdated { .. }
        | E::PlayerFinished { .. }
        | E::ChatMessage { .. }
        | E::PlaylistItemAdded { .. }
        | E::PlaylistItemChanged { .. }
        | E::PlaylistItemRemoved { .. }
        | E::Rolled { .. } => return None,
    };
    Some(json!({ "event": name, "data": data }))
}

/// v0.11.0: whether `viewer` may see `target`'s presence transitions
/// (the target's presence visibility preference; friends context).
/// Without a preferences service the pre-v0.11.0 behavior applies.
async fn presence_visible_to(
    state: &LazerGatewayState,
    viewer: UserId,
    target: UserId,
) -> bool {
    let Some(preferences) = &state.preferences else {
        return true;
    };
    match preferences.get(target).await {
        Ok(prefs) => prefs.presence_visible_to(Some(viewer), target, true),
        Err(_) => true,
    }
}

async fn handle_socket(
    state: Arc<LazerGatewayState>,
    session: PlayerSession,
    mut socket: WebSocket,
) {
    let social = match &state.social {
        Some(social) => social.clone(),
        None => return,
    };
    let user_id = session.user_id;
    let session_id = session.id;
    let config = state.realtime_config.clone();
    debug!(%user_id, "browser realtime socket connected");

    // Register the session on the shared outboxes so domain events
    // queue for this connection (same pattern as the other gateways).
    social.router().register_session(session_id, user_id);
    if let Some(multiplayer) = &state.multiplayer {
        multiplayer
            .router()
            .register_session(session_id, user_id);
    }

    // Friend set for presence filtering (refreshed on the
    // revalidation tick and after friend events).
    let mut friends: HashSet<UserId> = match social.list_friends(user_id).await {
        Ok(entries) => entries.iter().map(|entry| entry.user_id).collect(),
        Err(err) => {
            warn!(%user_id, ?err, "friend list load failed");
            HashSet::new()
        }
    };

    // Authoritative starting state (REST remains the reconciliation
    // source after reconnects).
    let unread_count = social
        .unread_notification_count(user_id)
        .await
        .unwrap_or(0);
    if send_json(
        &mut socket,
        json!({
            "event": "snapshot",
            "data": {
                "unread_count": unread_count,
                "server_time": Timestamp::now().unix(),
            },
        }),
        config.send_timeout,
    )
    .await
    .is_err()
    {
        social.router().unregister_session(session_id);
        if let Some(multiplayer) = &state.multiplayer {
            multiplayer.router().unregister_session(session_id);
        }
        return;
    }

    let mut presence_events = state.presence.subscribe();
    let mut shutdown = state.realtime_shutdown.clone();
    let mut drain_interval = tokio::time::interval(config.drain_interval);
    drain_interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut heartbeat = tokio::time::interval(config.heartbeat_interval);
    heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut revalidate = tokio::time::interval(config.revalidate_interval);
    revalidate.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut last_activity = Instant::now();

    'connection: loop {
        tokio::select! {
            _ = drain_interval.tick() => {
                // Social outbox: notifications, friend changes, read state.
                let (events, dropped) = social.router().drain(session_id);
                if dropped > 0 {
                    warn!(%user_id, dropped, "social events dropped (bounded queue)");
                }
                let mut saw_notification = false;
                let mut friend_set_dirty = false;
                for event in &events {
                    saw_notification |= matches!(event, SocialEvent::Notification { .. });
                    friend_set_dirty |= matches!(event, SocialEvent::FriendAdded { .. } | SocialEvent::FriendRemoved { .. });
                    for frame in social_event_frames(event) {
                        if send_json(&mut socket, frame, config.send_timeout).await.is_err() {
                            break 'connection;
                        }
                    }
                }
                if friend_set_dirty {
                    if let Ok(entries) = social.list_friends(user_id).await {
                        friends = entries.iter().map(|entry| entry.user_id).collect();
                    }
                }
                if saw_notification {
                    // Authoritative unread count after the batch.
                    let unread = social.unread_notification_count(user_id).await.unwrap_or(0);
                    if send_json(&mut socket, json!({
                        "event": "notifications.count",
                        "data": { "unread_count": unread },
                    }), config.send_timeout).await.is_err() {
                        break 'connection;
                    }
                }

                // Multiplayer outbox: room participant/lifecycle hints.
                if let Some(multiplayer) = &state.multiplayer {
                    let (events, dropped) = multiplayer.router().drain(session_id);
                    if dropped > 0 {
                        warn!(%user_id, dropped, "multiplayer events dropped (bounded queue)");
                    }
                    for event in &events {
                        if let Some(frame) = multiplayer_event_frame(event) {
                            if send_json(&mut socket, frame, config.send_timeout).await.is_err() {
                                break 'connection;
                            }
                        }
                    }
                }
            }
            presence = presence_events.recv() => {
                match presence {
                    Ok(nagoya_core::PresenceEvent::UserJoined(id)) if friends.contains(&id) => {
                        // v0.11.0: the friend's presence visibility
                        // toward this viewer gates the event.
                        if !presence_visible_to(&state, user_id, id).await {
                            continue;
                        }
                        if send_json(&mut socket, json!({
                            "event": "presence",
                            "data": { "user_id": id.get(), "online": true },
                        }), config.send_timeout).await.is_err() {
                            break 'connection;
                        }
                    }
                    Ok(nagoya_core::PresenceEvent::UserLeft(id)) if friends.contains(&id) => {
                        if !presence_visible_to(&state, user_id, id).await {
                            continue;
                        }
                        if send_json(&mut socket, json!({
                            "event": "presence",
                            "data": { "user_id": id.get(), "online": false },
                        }), config.send_timeout).await.is_err() {
                            break 'connection;
                        }
                    }
                    Ok(_) => {}
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                        // Slow observer: resynchronize the friend set;
                        // the client reconciles presence over REST.
                        debug!(%user_id, skipped, "presence observer lagged; resynchronizing");
                        if let Ok(entries) = social.list_friends(user_id).await {
                            friends = entries.iter().map(|entry| entry.user_id).collect();
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break 'connection,
                }
            }
            _ = heartbeat.tick() => {
                if last_activity.elapsed() > config.stale_timeout {
                    debug!(%user_id, "realtime socket stale; closing");
                    break 'connection;
                }
                if tokio::time::timeout(config.send_timeout, socket.send(Message::Ping(Vec::new().into())))
                    .await
                    .is_err()
                {
                    break 'connection;
                }
            }
            _ = revalidate.tick() => {
                // Session revocation/expiration handling: a revoked or
                // expired session ends the connection with a distinct
                // close code so the client stops reconnecting.
                match state.sessions.find_by_id(session_id).await {
                    Ok(Some(current)) if current.is_usable_at(Timestamp::now()) => {}
                    Ok(_) => {
                        debug!(%user_id, "session revoked or expired; closing realtime socket");
                        close_socket(&mut socket, CLOSE_SESSION_ENDED, "session ended", config.send_timeout).await;
                        break 'connection;
                    }
                    Err(err) => {
                        warn!(%user_id, %err, "session revalidation failed");
                        break 'connection;
                    }
                }
                if let Ok(entries) = social.list_friends(user_id).await {
                    friends = entries.iter().map(|entry| entry.user_id).collect();
                }
            }
            changed = async {
                match &mut shutdown {
                    Some(rx) => rx.changed().await.is_ok(),
                    None => std::future::pending::<bool>().await,
                }
            } => {
                if changed {
                    if let Some(rx) = &shutdown {
                        if *rx.borrow() {
                            debug!(%user_id, "server shutdown; closing realtime socket");
                            close_socket(&mut socket, 1001, "server shutdown", config.send_timeout).await;
                            break 'connection;
                        }
                    }
                }
            }
            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(Message::Close(_))) | None => break 'connection,
                    Some(Ok(_)) => {
                        // Any inbound frame (pong, ping, text) proves
                        // the peer is alive.
                        last_activity = Instant::now();
                    }
                    Some(Err(err)) => {
                        debug!(%user_id, %err, "realtime socket receive error");
                        break 'connection;
                    }
                }
            }
        }
    }

    // Disconnect cleanup: stop queueing events for this session.
    social.router().unregister_session(session_id);
    if let Some(multiplayer) = &state.multiplayer {
        multiplayer.router().unregister_session(session_id);
    }
    debug!(%user_id, "browser realtime socket disconnected");
}
