//! The Bancho HTTP transport handler (`POST /`).
//!
//! Behavior verified against bancho.py @ `f10c03a3`
//! `app/api/domains/cho.py` (`bancho_handler`, `handle_osu_login_request`)
//! — community-verified evidence; see `docs/protocol/login.md` and
//! `docs/protocol/session.md`. Nagoya additions (rate limiting, strict
//! malformed-input rejection, idle-session pruning) are documented in
//! `docs/compatibility.md`.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::extract::{ConnectInfo, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use nagoya_auth::SessionToken;
use nagoya_bancho_protocol::packets::{
    ChannelInfo as WireChannelInfo, ClientPacket, LoginFailureReason, LoginReply, ServerPacket,
};
use nagoya_bancho_protocol::{decode_frames, DecodeLimits, EncodeLimits};
use nagoya_core::{AccountService, AuthError, PresenceEvent, PresenceService, SessionService};
use nagoya_domain::{Channel, ClientKind, User, UserId};
use tracing::{debug, info, warn};

use crate::login::LoginBody;
use crate::translate::{
    encode_response, presence_packet, stats_packet, status_command_from_change_action,
};

/// Configuration for the Bancho gateway.
#[derive(Debug, Clone)]
pub struct BanchoGatewayConfig {
    /// Bancho protocol version sent in packet 75 (reference sends 19).
    pub protocol_version: i32,
    /// Welcome banner shown at login (packet 24).
    pub welcome_message: String,
    /// Main menu icon URLs (packet 76), joined with '|' on the wire.
    pub menu_icon_url: String,
    pub menu_onclick_url: String,
    /// Channels announced at login; `auto_join` channels are sent as
    /// CHANNEL_AUTO_JOIN-style info (packet 65 per the reference login
    /// sequence).
    pub channels: Vec<Channel>,
    /// Session TTL used at login.
    pub session_ttl: Duration,
    /// Decode limits for request bodies.
    pub decode_limits: DecodeLimits,
    /// Encode limits for response bodies.
    pub encode_limits: EncodeLimits,
    /// Maximum accepted request body size in bytes.
    pub max_body_size: usize,
    /// Minimum accepted client build date (YYYYMMDD). Clients older than
    /// this are rejected with login failure -2 (OLD_CLIENT). `None`
    /// disables the check.
    pub min_client_date: Option<String>,
    /// Idle timeout after which an in-memory presence session is pruned
    /// even without a logout packet.
    pub presence_idle_timeout: Duration,
}

impl Default for BanchoGatewayConfig {
    fn default() -> Self {
        Self {
            protocol_version: 19,
            welcome_message: "Welcome to Nagoya.".to_owned(),
            menu_icon_url: String::new(),
            menu_onclick_url: String::new(),
            channels: vec![
                Channel::new("#osu", "The default channel.", true),
                Channel::new("#lobby", "Multiplayer lobby.", false),
            ]
            .into_iter()
            .collect::<Option<Vec<_>>>()
            .unwrap_or_default(),
            session_ttl: Duration::from_secs(24 * 3600),
            decode_limits: DecodeLimits::default(),
            encode_limits: EncodeLimits::default(),
            max_body_size: 64 * 1024,
            min_client_date: None,
            presence_idle_timeout: Duration::from_secs(120),
        }
    }
}

/// Last-activity tracking for ephemeral presence sessions, so sessions
/// whose clients disappear without a logout packet are pruned.
#[derive(Debug, Default)]
struct ActivityTracker {
    /// session ID -> (user ID, last poll instant)
    last_seen: HashMap<nagoya_domain::SessionId, (UserId, Instant)>,
    last_prune: Option<Instant>,
}

/// Shared state for the Bancho gateway.
pub struct BanchoGatewayState {
    pub accounts: Arc<AccountService>,
    pub sessions: Arc<SessionService>,
    pub presence: Arc<PresenceService>,
    pub config: BanchoGatewayConfig,
    activity: Mutex<ActivityTracker>,
}

impl BanchoGatewayState {
    /// Create the gateway state.
    pub fn new(
        accounts: Arc<AccountService>,
        sessions: Arc<SessionService>,
        presence: Arc<PresenceService>,
        config: BanchoGatewayConfig,
    ) -> Self {
        Self {
            accounts,
            sessions,
            presence,
            config,
            activity: Mutex::new(ActivityTracker::default()),
        }
    }

    fn note_activity(&self, session_id: nagoya_domain::SessionId, user_id: UserId) {
        let mut activity = self.activity.lock().unwrap_or_else(|e| e.into_inner());
        activity
            .last_seen
            .insert(session_id, (user_id, Instant::now()));
    }

    fn forget_activity(&self, session_id: nagoya_domain::SessionId) {
        let mut activity = self.activity.lock().unwrap_or_else(|e| e.into_inner());
        activity.last_seen.remove(&session_id);
    }

    /// Sign out sessions idle longer than `presence_idle_timeout`.
    /// Runs at most once per minute per process.
    fn prune_idle_sessions(&self) {
        let now = Instant::now();
        let mut activity = self.activity.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(last) = activity.last_prune {
            if now.duration_since(last) < Duration::from_secs(60) {
                return;
            }
        }
        activity.last_prune = Some(now);
        let timeout = self.config.presence_idle_timeout;
        let idle: Vec<_> = activity
            .last_seen
            .iter()
            .filter(|(_, (_, seen))| now.duration_since(*seen) > timeout)
            .map(|(sid, (uid, _))| (*sid, *uid))
            .collect();
        for (sid, uid) in idle {
            activity.last_seen.remove(&sid);
            self.presence.sign_out(sid, uid);
            debug!(?sid, %uid, "pruned idle presence session");
        }
    }
}

/// The single Bancho endpoint: login (no `osu-token`) and polling
/// (with `osu-token`).
#[axum::debug_handler]
pub async fn handle_bancho_request(
    State(state): State<Arc<BanchoGatewayState>>,
    request: Request,
) -> Response {
    state.prune_idle_sessions();

    let (parts, body) = request.into_parts();
    let headers = parts.headers;

    // The reference requires the exact "osu!" user agent
    // (`_user_agent: Literal["osu!"]` in bancho.py).
    match headers.get(axum::http::header::USER_AGENT) {
        Some(value) if value.as_bytes() == b"osu!" => {}
        _ => {
            return (StatusCode::BAD_REQUEST, "expected User-Agent: osu!").into_response();
        }
    }

    // ConnectInfo is stored as a request extension when the server is
    // built with `into_make_service_with_connect_info`.
    let connect_info = parts
        .extensions
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ConnectInfo(addr)| *addr);
    let client_ip = client_ip(&headers, connect_info);

    let body = match axum::body::to_bytes(body, state.config.max_body_size).await {
        Ok(body) => body,
        Err(_) => return StatusCode::PAYLOAD_TOO_LARGE.into_response(),
    };

    match headers.get("osu-token") {
        None => handle_login(state, &headers, &body, &client_ip).await,
        Some(token_header) => {
            let token_raw = token_header.to_str().unwrap_or("");
            handle_poll(state, token_raw, &body).await
        }
    }
}

fn client_ip(headers: &HeaderMap, connect_info: Option<SocketAddr>) -> String {
    // Direct peer address is authoritative when available; behind a
    // reverse proxy, operators should terminate TLS there and set
    // X-Forwarded-For (documented in docs/development.md).
    if let Some(addr) = connect_info {
        return addr.ip().to_string();
    }
    if let Some(value) = headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(',').next())
    {
        let trimmed = value.trim();
        if !trimmed.is_empty() {
            return trimmed.to_owned();
        }
    }
    "unknown".to_owned()
}

fn login_failure_response(
    state: &BanchoGatewayState,
    reason: LoginFailureReason,
    notification: Option<String>,
    cho_token: &str,
    status: StatusCode,
) -> Response {
    let mut packets = Vec::new();
    if let Some(text) = notification {
        packets.push(ServerPacket::Notification(text));
    }
    packets.push(ServerPacket::LoginReply(LoginReply::Failure(reason)));
    let body = encode_response(&packets, &state.config).unwrap_or_default();
    let mut response = (status, body).into_response();
    response.headers_mut().insert(
        "cho-token",
        HeaderValue::from_str(cho_token).unwrap_or(HeaderValue::from_static("error")),
    );
    response
}

async fn handle_login(
    state: Arc<BanchoGatewayState>,
    _headers: &HeaderMap,
    body: &[u8],
    client_ip: &str,
) -> Response {
    let login = match LoginBody::parse(body) {
        Ok(login) => login,
        Err(err) => {
            debug!(%err, "malformed login body");
            return login_failure_response(
                &state,
                LoginFailureReason::AuthenticationFailed,
                Some("Please restart your osu! and try again.".to_owned()),
                "invalid-request",
                StatusCode::OK,
            );
        }
    };

    // Optional old-client rejection (login failure -2 + version update),
    // mirroring the reference's DISALLOW_OLD_CLIENTS behavior.
    if let Some(min_date) = &state.config.min_client_date {
        if login.client_version.date < *min_date {
            let packets = vec![
                ServerPacket::VersionUpdate,
                ServerPacket::LoginReply(LoginReply::Failure(LoginFailureReason::OldClient)),
            ];
            let body = encode_response(&packets, &state.config).unwrap_or_default();
            let mut response = (StatusCode::OK, body).into_response();
            response
                .headers_mut()
                .insert("cho-token", HeaderValue::from_static("client-too-old"));
            return response;
        }
    }

    let user = match state
        .accounts
        .authenticate(
            &login.username,
            &login.password_md5,
            nagoya_domain::CredentialKind::StableMd5Hex,
            client_ip,
        )
        .await
    {
        Ok(user) => user,
        Err(AuthError::RateLimited(retry_after)) => {
            warn!(%client_ip, ?retry_after, "bancho login rate limited");
            return login_failure_response(
                &state,
                LoginFailureReason::AuthenticationFailed,
                Some("Too many login attempts. Please wait and try again.".to_owned()),
                "rate-limited",
                StatusCode::TOO_MANY_REQUESTS,
            );
        }
        Err(err) => {
            debug!(%err, %client_ip, "bancho login failed");
            return login_failure_response(
                &state,
                LoginFailureReason::AuthenticationFailed,
                Some("Nagoya: Incorrect credentials".to_owned()),
                "incorrect-credentials",
                StatusCode::OK,
            );
        }
    };

    build_login_response(state, user, &login).await
}

async fn build_login_response(
    state: Arc<BanchoGatewayState>,
    user: User,
    login: &LoginBody,
) -> Response {
    let client_kind = ClientKind::Stable {
        version: login.client_version.raw.clone(),
    };
    let (session, token) = match state.sessions.login(user.id, client_kind.clone()).await {
        Ok(pair) => pair,
        Err(err) => {
            warn!(%err, "session creation failed");
            return login_failure_response(
                &state,
                LoginFailureReason::ErrorOccurred,
                Some("Nagoya: Login failed. Please contact an admin.".to_owned()),
                "login-failed",
                StatusCode::INTERNAL_SERVER_ERROR,
            );
        }
    };

    let presence = state.presence.sign_in(session.id, &user, &client_kind);
    state.note_activity(session.id, user.id);
    info!(%user.id, username = %user.username, client = %client_kind, "bancho login");

    // Response sequence per docs/protocol/login.md §3 (community-verified
    // against the reference implementation).
    let mut packets = vec![
        ServerPacket::ProtocolVersion(state.config.protocol_version),
        ServerPacket::LoginReply(LoginReply::Success(user.id.get())),
        // Nagoya sends the account's actual privileges; the reference
        // additionally ORs a SUPPORTER bit (documented difference,
        // docs/compatibility.md).
        ServerPacket::Privileges(i32::from(user.privileges.wire_byte())),
        ServerPacket::Notification(state.config.welcome_message.clone()),
    ];

    let online_count = state.presence.online_count();
    for channel in &state.config.channels {
        if !channel.auto_join {
            continue;
        }
        packets.push(ServerPacket::ChannelInfo(WireChannelInfo {
            name: channel.name.clone(),
            topic: channel.topic.clone(),
            // Approximation until channel membership tracking lands:
            // the count of online users (documented, docs/compatibility.md).
            player_count: online_count.min(u16::MAX as usize) as u16,
        }));
    }
    packets.push(ServerPacket::ChannelInfoEnd);
    packets.push(ServerPacket::MainMenuIcon {
        icon_url: state.config.menu_icon_url.clone(),
        onclick_url: state.config.menu_onclick_url.clone(),
    });
    // Friend storage is not implemented in v0.1.0 (docs/compatibility.md).
    packets.push(ServerPacket::FriendsList(Vec::new()));
    packets.push(ServerPacket::SilenceEnd(0));

    // Own presence + stats, then every other online user's (the reference
    // exchanges presence both ways at login).
    packets.push(presence_packet(&presence));
    packets.push(stats_packet(&presence));
    for other in state.presence.online_users() {
        if other.user_id == user.id {
            continue;
        }
        packets.push(presence_packet(&other));
        packets.push(stats_packet(&other));
    }

    match encode_response(&packets, &state.config) {
        Ok(body) => {
            let mut response = (StatusCode::OK, body).into_response();
            response.headers_mut().insert(
                "cho-token",
                HeaderValue::from_str(token.reveal()).unwrap_or(HeaderValue::from_static("error")),
            );
            response
        }
        Err(err) => {
            warn!(%err, "encoding login response failed");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

async fn handle_poll(state: Arc<BanchoGatewayState>, token_raw: &str, body: &[u8]) -> Response {
    let restart_response = |state: &BanchoGatewayState| {
        // Reference behavior for unknown tokens (e.g. after a restart):
        // notification + immediate restart packet.
        let packets = vec![
            ServerPacket::Notification("Server has restarted.".to_owned()),
            ServerPacket::Restart {
                ms_until_reconnect: 0,
            },
        ];
        let body = encode_response(&packets, &state.config).unwrap_or_default();
        (StatusCode::OK, body).into_response()
    };

    let Some(token) = SessionToken::parse(token_raw) else {
        return restart_response(&state);
    };
    let session = match state.sessions.resolve(&token).await {
        Ok(Some(session)) => session,
        Ok(None) => return restart_response(&state),
        Err(err) => {
            warn!(%err, "session resolution failed");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    state.note_activity(session.id, session.user_id);

    // Decode the request body as a sequence of framed packets.
    let frames = match decode_frames(body, &state.config.decode_limits) {
        Ok(frames) => frames,
        Err(err) => {
            debug!(%err, "malformed packet sequence");
            return (StatusCode::BAD_REQUEST, "malformed packet sequence").into_response();
        }
    };

    let mut responses: Vec<ServerPacket> = Vec::new();
    let mut logged_out = false;

    for frame in &frames {
        let packet = match ClientPacket::decode(frame, &state.config.decode_limits) {
            Ok(packet) => packet,
            Err(err) => {
                // Never partially apply a malformed packet (ADR-0002).
                debug!(%err, packet_id = frame.id, "malformed client packet");
                return (StatusCode::BAD_REQUEST, "malformed packet").into_response();
            }
        };

        match packet {
            ClientPacket::Ping => responses.push(ServerPacket::Pong),
            ClientPacket::ChangeAction(change) => {
                let command = status_command_from_change_action(
                    change.action,
                    change.info_text,
                    change.map_md5,
                    change.mods,
                    change.mode,
                    change.map_id,
                );
                if let Some(updated) = state.presence.update_status(session.user_id, &command) {
                    // The reference broadcasts the updated stats to all
                    // players including the actor.
                    responses.push(stats_packet(&updated));
                }
            }
            ClientPacket::RequestStatusUpdate => {
                if let Some(presence) = state.presence.get(session.user_id) {
                    responses.push(stats_packet(&presence));
                }
            }
            ClientPacket::Logout { .. } => {
                logged_out = true;
            }
            ClientPacket::UserStatsRequest(ids) => {
                for id in ids {
                    // Reference: only online, unrestricted, not-self targets.
                    if id == session.user_id.get() {
                        continue;
                    }
                    if let Some(target) = UserId::new(id).and_then(|uid| state.presence.get(uid)) {
                        responses.push(stats_packet(&target));
                    }
                }
            }
            ClientPacket::UserPresenceRequest(ids) => {
                for id in ids {
                    if let Some(target) = UserId::new(id).and_then(|uid| state.presence.get(uid)) {
                        responses.push(presence_packet(&target));
                    }
                }
            }
            ClientPacket::UserPresenceRequestAll { .. } => {
                for other in state.presence.online_users() {
                    responses.push(presence_packet(&other));
                }
            }
            ClientPacket::ChannelJoin(name) => {
                // Partial implementation: known configured channels confirm
                // the join; membership tracking lands with the chat
                // milestone (docs/compatibility.md).
                if state.config.channels.iter().any(|c| c.name == name) {
                    responses.push(ServerPacket::ChannelJoinSuccess(name));
                }
            }
            // Explicitly not implemented in v0.1.0 (docs/compatibility.md):
            // chat delivery, friend persistence, channel part, and all
            // multiplayer/spectator packets.
            ClientPacket::ChannelPart(_)
            | ClientPacket::SendPublicMessage(_)
            | ClientPacket::SendPrivateMessage(_)
            | ClientPacket::FriendAdd(_)
            | ClientPacket::FriendRemove(_)
            | ClientPacket::Unsupported(_, _)
            | ClientPacket::Unknown(_, _) => {}
        }
    }

    if logged_out {
        let _ = state.sessions.revoke_token(&token).await;
        state.presence.sign_out(session.id, session.user_id);
        state.forget_activity(session.id);
        info!(%session.user_id, "bancho logout");
        return StatusCode::OK.into_response();
    }

    // Translate queued domain events for this session into packets.
    let (events, dropped) = state.presence.drain_events(session.id);
    if dropped > 0 {
        warn!(%session.user_id, dropped, "presence events dropped (bounded queue)");
    }
    for event in events {
        match event {
            PresenceEvent::UserJoined(id) => {
                if let Some(presence) = state.presence.get(id) {
                    responses.push(presence_packet(&presence));
                    responses.push(stats_packet(&presence));
                }
            }
            PresenceEvent::UserLeft(id) => {
                responses.push(ServerPacket::UserLogout {
                    user_id: id.get(),
                    state: 0,
                });
            }
            PresenceEvent::PresenceUpdated(id) | PresenceEvent::StatsUpdated(id) => {
                if let Some(presence) = state.presence.get(id) {
                    responses.push(stats_packet(&presence));
                }
            }
        }
    }

    match encode_response(&responses, &state.config) {
        Ok(body) => (StatusCode::OK, body).into_response(),
        Err(err) => {
            warn!(%err, "encoding poll response failed");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}
