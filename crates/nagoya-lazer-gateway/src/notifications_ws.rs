//! The lazer notifications WebSocket (`notification_endpoint`).
//!
//! Contract evidence (primary): ppy/osu @ `88a1332`
//! - `WebSocketNotificationsClientConnector`: fetches
//!   `GET /api/v2/notifications`, then connects a `ClientWebSocket`
//!   to the bundle's `notification_endpoint` with an
//!   `Authorization: Bearer …` header.
//! - `WebSocketNotificationsClient`: text frames carrying
//!   `SocketMessage` JSON (`{ "event": …, "data": … }`).
//! - `WebSocketChatClient`: sends `chat.start` / `chat.end`
//!   (`StartChatRequest`/`EndChatRequest`) and receives
//!   `chat.message.new` (`NewChatMessageData`: `messages` plus a
//!   `users` array the client uses to resolve every message sender —
//!   a missing sender throws client-side), `chat.channel.join` and
//!   `chat.channel.part`.
//!
//! Observed 2026-12-19 against the actual client: after
//! `GET /api/v2/notifications` returned 200, the client immediately
//! attempted the WebSocket upgrade on the advertised URL (see
//! `docs/verification/actual-client-report.md`).
//!
//! Nagoya translates the shared `nagoya-social` event stream (the same
//! outbox the stable gateway and the REST updates endpoint consume)
//! into these socket events. No social rules live here.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use nagoya_domain::PlayerSession;
use nagoya_social::SocialEvent;
use serde::Deserialize;
use serde_json::json;
use tracing::{debug, warn};

use crate::chat::{authenticate, message_json};
use crate::oauth::LazerGatewayState;

/// How often the socket task drains the session's social outbox.
/// Bounded polling of an in-memory queue; no locks are held across
/// network or database operations.
const DRAIN_INTERVAL: Duration = Duration::from_millis(100);

/// An incoming `SocketMessage` (only the event name is consumed).
#[derive(Debug, Deserialize)]
struct IncomingSocketMessage {
    event: String,
}

/// `GET /api/v2/notifications/ws` — upgrade to the notifications
/// socket. Authentication happens **before** the upgrade so an
/// unauthenticated client receives a plain 401.
pub async fn ws_handler(
    State(state): State<Arc<LazerGatewayState>>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    if state.social.is_none() {
        return axum::http::StatusCode::NOT_FOUND.into_response();
    }
    let session = match authenticate(&state, &headers).await {
        Ok(session) => session,
        Err(response) => return response,
    };
    upgrade.on_upgrade(move |socket| handle_socket(state, session, socket))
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
    debug!(%user_id, "lazer notifications socket connected");

    // Set by `chat.start`, cleared by `chat.end` (ppy/osu
    // WebSocketChatClient). Outbox events are only drained while chat
    // is active so early events stay queued for the first drain.
    let chat_active = AtomicBool::new(false);
    let mut interval = tokio::time::interval(DRAIN_INTERVAL);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    loop {
        tokio::select! {
            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(Message::Text(text))) => {
                        match serde_json::from_str::<IncomingSocketMessage>(&text) {
                            Ok(message) => match message.event.as_str() {
                                "chat.start" => {
                                    chat_active.store(true, Ordering::SeqCst);
                                    debug!(%user_id, "lazer chat.start received");
                                }
                                "chat.end" => {
                                    chat_active.store(false, Ordering::SeqCst);
                                }
                                other => {
                                    debug!(%user_id, event = %other, "ignoring unknown socket event");
                                }
                            },
                            Err(_) => {
                                debug!(%user_id, "ignoring unparsable socket frame");
                            }
                        }
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Ok(_)) => {} // ping/pong/binary: nothing to do
                    Some(Err(err)) => {
                        debug!(%user_id, %err, "socket receive error");
                        break;
                    }
                }
            }
            _ = interval.tick() => {
                let chat_active = chat_active.load(Ordering::SeqCst);
                if let Err(err) = flush_outbox(&state, &social, &session, &mut socket, chat_active).await {
                    debug!(%user_id, %err, "socket send failed");
                    break;
                }
            }
        }
    }

    // Session disconnect cleanup: stop queueing realtime events for
    // this session. A subsequent authenticated REST request or socket
    // reconnect registers it again (chat::authenticate).
    social.router().unregister_session(session_id);
    debug!(%user_id, "lazer notifications socket disconnected");
}

/// Drain the session's social outbox and push translated events.
async fn flush_outbox(
    state: &Arc<LazerGatewayState>,
    social: &Arc<nagoya_social::SocialService>,
    session: &PlayerSession,
    socket: &mut WebSocket,
    chat_active: bool,
) -> Result<(), axum::Error> {
    let (events, dropped) = social.router().drain(session.id);
    if dropped > 0 {
        warn!(%session.user_id, dropped, "social events dropped (bounded queue)");
    }
    if events.is_empty() {
        return Ok(());
    }
    let events = if chat_active {
        events
    } else {
        // Chat events wait for `chat.start` (existing actual-client
        // contract), but personal notification events (`new`) are
        // delivered whenever the socket is connected. v0.11.0
        // browser-realtime events (friend/read-state) are dropped
        // here: the lazer client reconciles them through REST and
        // requeueing them would spin the drain loop.
        let mut notifications = Vec::new();
        let mut deferred = Vec::new();
        for event in events {
            match event {
                SocialEvent::Notification { .. } => notifications.push(event),
                SocialEvent::FriendAdded { .. }
                | SocialEvent::FriendRemoved { .. }
                | SocialEvent::NotificationsRead { .. } => {}
                other => deferred.push(other),
            }
        }
        social.router().requeue_front(session.id, deferred);
        if notifications.is_empty() {
            return Ok(());
        }
        notifications
    };

    // Moderated-channel lookup for message kind mapping (one bounded
    // query per batch, mirroring the REST updates endpoint).
    let moderated: BTreeMap<nagoya_social::ChannelId, bool> = social
        .list_memberships(session.user_id)
        .await
        .map(|memberships| {
            memberships
                .iter()
                .map(|channel| (channel.id, channel.moderated))
                .collect()
        })
        .unwrap_or_default();

    let mut messages = Vec::new();
    let mut users: BTreeMap<i32, String> = BTreeMap::new();
    let mut parts = Vec::new();
    let mut joins = Vec::new();
    let mut notifications = Vec::new();
    for event in events {
        match event {
            SocialEvent::ChannelMessage { message, .. }
            | SocialEvent::PrivateMessage { message, .. } => {
                let moderated_channel =
                    moderated.get(&message.channel_id).copied().unwrap_or(false);
                let json = message_json(state, &message, moderated_channel).await;
                users.insert(json.sender.id, json.sender.username.clone());
                messages.push(json);
            }
            SocialEvent::KickedFromChannel {
                channel_id,
                channel_name,
            } => {
                parts.push(json!({
                    "channel_id": channel_id.0,
                    "name": channel_name,
                    "type": "public",
                }));
            }
            SocialEvent::ChannelInfoUpdated { .. } => {
                // Channel info is re-fetched by the client on demand;
                // no socket event is synthesized for it.
            }
            SocialEvent::ChannelJoined { channel } => {
                // `chat.channel.join` populates the client's
                // socket-side channel map (ppy/osu @ 88a1332
                // WebSocketChatClient.onMessageReceived).
                let json =
                    crate::chat::channel_json(state, social, &channel, session.user_id, false)
                        .await;
                joins.push(json);
            }
            SocialEvent::Notification { notification } => {
                notifications.push(notification_event_json(&notification));
            }
            SocialEvent::FriendAdded { .. }
            | SocialEvent::FriendRemoved { .. }
            | SocialEvent::NotificationsRead { .. } => {
                // Dropped above when chat is inactive; when chat is
                // active these v0.11.0 browser-realtime events still
                // have no lazer client wire contract — the client
                // reconciles friends/read state through REST.
            }
        }
    }

    if !messages.is_empty() {
        // NewChatMessageData requires every message sender to appear
        // in `users` (the client resolves senders with
        // `users.Single(u => u.OnlineID == m.SenderId)`).
        let users_json: Vec<serde_json::Value> = users
            .iter()
            .map(|(id, username)| json!({ "id": id, "username": username }))
            .collect();
        let payload = json!({
            "event": "chat.message.new",
            "data": { "messages": messages, "users": users_json },
        });
        socket
            .send(Message::Text(payload.to_string().into()))
            .await?;
    }
    for channel in parts {
        let payload = json!({ "event": "chat.channel.part", "data": channel });
        socket
            .send(Message::Text(payload.to_string().into()))
            .await?;
    }
    for channel in joins {
        let payload = json!({ "event": "chat.channel.join", "data": channel });
        socket
            .send(Message::Text(payload.to_string().into()))
            .await?;
    }
    for data in notifications {
        // ppy/osu @ 88a1332 NewPrivateNotificationEvent /
        // osu-web NewPrivateNotificationEvent::broadcastAs() == "new".
        let payload = json!({ "event": "new", "data": data });
        socket
            .send(Message::Text(payload.to_string().into()))
            .await?;
    }
    Ok(())
}

/// `NewPrivateNotificationEvent` payload (`NotificationTransformer`
/// field names; object_id/source_user_id are numeric in the socket
/// contract, unlike the REST bundle's string object_id).
pub(crate) fn notification_event_json(
    notification: &nagoya_social::Notification,
) -> serde_json::Value {
    json!({
        "id": notification.id.0,
        "name": notification.name,
        "created_at": format!(
            "{}+00:00",
            crate::me::unix_to_iso(notification.created_at.unix())
        ),
        "object_type": notification.object_type,
        "object_id": notification.object_id,
        "source_user_id": notification.source_user_id.map(|id| id.get()),
        "is_read": notification.is_read,
        "details": serde_json::from_str::<serde_json::Value>(&notification.details)
            .unwrap_or_else(|_| json!({})),
    })
}
