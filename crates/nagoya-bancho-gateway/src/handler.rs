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
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::extract::{ConnectInfo, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use nagoya_auth::SessionToken;
use nagoya_bancho_protocol::packets::{
    ChannelInfo as WireChannelInfo, ClientPacket, LoginFailureReason, LoginReply, Message,
    ServerPacket,
};
use nagoya_bancho_protocol::{decode_frames, DecodeLimits, EncodeLimits};
use nagoya_beatmaps::{BeatmapProvider, BeatmapSetProvider};
use nagoya_core::{
    AccountService, AuthError, PresenceEvent, PresenceService, RankingService, SessionService,
};
use nagoya_domain::{Channel, ClientKind, User, UserId};
use nagoya_social::{SocialError, SocialEvent, SocialService};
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
    /// The shared social service (v0.3.0). `None` keeps the v0.1/v0.2
    /// behavior: chat, friend and channel-membership packets are
    /// ignored. Gateways never duplicate social business logic — all
    /// rules live in `nagoya-social`.
    pub social: Option<Arc<SocialService>>,
    /// Beatmap metadata provider for the stable web leaderboard endpoint
    /// (`osu-osz2-getscores.php`); `None` makes it answer 404.
    pub beatmaps: Option<Arc<dyn BeatmapProvider>>,
    /// Beatmapset provider for the stable filename/grades contract
    /// (`osu-getbeatmapinfo.php`); `None` returns honest empty info.
    pub beatmap_sets: Option<Arc<dyn BeatmapSetProvider>>,
    /// Ranking service for stable leaderboards; `None` answers 404.
    pub ranking: Option<Arc<RankingService>>,
    /// Optional operator-provided avatar directory served on the avatar
    /// host (`a.localhost/{id}`). `None` answers honest 404.
    pub avatars_dir: Option<PathBuf>,
    /// Shared score lifecycle service (v0.4.3); `None` disables stable
    /// score submission (the endpoint answers 404).
    pub scores: Option<Arc<nagoya_core::ScoreService>>,
    /// Shared replay service (v0.4.3); `None` disables replay
    /// association for stable submissions.
    pub replays: Option<Arc<nagoya_core::ReplayService>>,
    /// Isolated legacy Rijndael-256-CBC provider (v0.4.3, ADR-0005);
    /// `None` keeps stable score submission disabled (honest 404).
    pub legacy_crypto: Option<Arc<nagoya_legacy_crypto::Rijndael256Provider>>,
    /// The shared multiplayer service (v0.6.0). `None` keeps
    /// multiplayer packets ignored. All room rules live in
    /// `nagoya-multiplayer` — this gateway only translates packets.
    pub multiplayer: Option<Arc<nagoya_multiplayer::MultiplayerService>>,
    /// Bounded relay of raw score frames for raw-forwarding live score
    /// updates (v0.6.0, bancho.py behavior).
    pub multiplayer_score_frames: crate::multiplayer::ScoreFrameCache,
    pub config: BanchoGatewayConfig,
    /// Trusted reverse-proxy ranges for client IP extraction (v0.9.0).
    pub trusted_proxies: nagoya_auth::TrustedProxies,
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
            social: None,
            beatmaps: None,
            beatmap_sets: None,
            ranking: None,
            avatars_dir: None,
            scores: None,
            replays: None,
            legacy_crypto: None,
            multiplayer: None,
            multiplayer_score_frames: crate::multiplayer::ScoreFrameCache::new(),
            config,
            trusted_proxies: nagoya_auth::TrustedProxies::default(),
            activity: Mutex::new(ActivityTracker::default()),
        }
    }

    /// Attach the shared social service (enables friends, channels and
    /// chat messaging for stable clients).
    pub fn with_social(mut self, social: Arc<SocialService>) -> Self {
        self.social = Some(social);
        self
    }

    /// Attach the shared multiplayer service (enables multiplayer
    /// packets for stable clients, v0.6.0).
    pub fn with_multiplayer(
        mut self,
        multiplayer: Arc<nagoya_multiplayer::MultiplayerService>,
    ) -> Self {
        self.multiplayer = Some(multiplayer);
        self
    }

    /// Attach the shared beatmap metadata provider (enables the stable
    /// leaderboard endpoint).
    pub fn with_beatmaps(mut self, beatmaps: Arc<dyn BeatmapProvider>) -> Self {
        self.beatmaps = Some(beatmaps);
        self
    }

    /// Attach the beatmapset provider (enables stable filename metadata).
    pub fn with_beatmap_sets(mut self, sets: Arc<dyn BeatmapSetProvider>) -> Self {
        self.beatmap_sets = Some(sets);
        self
    }

    /// Attach the shared ranking service (enables stable leaderboards).
    pub fn with_ranking(mut self, ranking: Arc<RankingService>) -> Self {
        self.ranking = Some(ranking);
        self
    }

    /// Configure the operator-provided read-only avatar directory.
    pub fn with_avatars_dir(mut self, dir: PathBuf) -> Self {
        self.avatars_dir = Some(dir);
        self
    }

    /// Attach the shared score lifecycle service (enables the stable
    /// score submission endpoint when the legacy cipher provider is also
    /// configured).
    pub fn with_scores(mut self, scores: Arc<nagoya_core::ScoreService>) -> Self {
        self.scores = Some(scores);
        self
    }

    /// Attach the shared replay service (enables replay association for
    /// stable score submissions).
    pub fn with_replays(mut self, replays: Arc<nagoya_core::ReplayService>) -> Self {
        self.replays = Some(replays);
        self
    }

    /// Attach the isolated legacy Rijndael-256-CBC provider.
    pub fn with_legacy_crypto(
        mut self,
        provider: Arc<nagoya_legacy_crypto::Rijndael256Provider>,
    ) -> Self {
        self.legacy_crypto = Some(provider);
        self
    }

    /// Set the trusted reverse-proxy ranges for client IP extraction
    /// (v0.9.0). See [`nagoya_auth::TrustedProxies`].
    pub fn with_trusted_proxies(mut self, proxies: nagoya_auth::TrustedProxies) -> Self {
        self.trusted_proxies = proxies;
        self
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
    /// Runs at most once per minute per process. When the pruned
    /// session was the user's last online session, the multiplayer
    /// service is told the player disconnected so the reconnect grace
    /// period starts (previously only the router session was
    /// unregistered and the grace period never began).
    async fn prune_idle_sessions(&self) {
        let idle: Vec<(nagoya_domain::SessionId, UserId)> = {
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
            for (sid, _) in &idle {
                activity.last_seen.remove(sid);
            }
            idle
        };
        // No lock is held across the awaits below.
        for (sid, uid) in idle {
            self.presence.sign_out(sid, uid);
            if let Some(social) = &self.social {
                social.router().unregister_session(sid);
            }
            if let Some(multiplayer) = &self.multiplayer {
                multiplayer.router().unregister_session(sid);
                self.multiplayer_score_frames.remove_session(sid);
                // Mark disconnected only when no session remains
                // online (same rule as explicit logout).
                if self.presence.get(uid).is_none() {
                    let _ = multiplayer
                        .player_disconnected(uid, nagoya_domain::Timestamp::now())
                        .await;
                }
            }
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
    state.prune_idle_sessions().await;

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
    let client_ip = client_ip(&headers, connect_info, &state.trusted_proxies);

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

pub(crate) fn client_ip(
    headers: &HeaderMap,
    connect_info: Option<SocketAddr>,
    trusted: &nagoya_auth::TrustedProxies,
) -> String {
    // Direct peer address is authoritative. Forwarding headers are
    // honored only when the peer is a configured trusted proxy
    // (v0.9.0 anti-spoofing hardening); otherwise they are ignored.
    let Some(addr) = connect_info else {
        return "unknown".to_owned();
    };
    let xff = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok());
    trusted.resolve_client_ip(addr.ip(), xff).to_string()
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
    if let Some(social) = &state.social {
        social.router().register_session(session.id, user.id);
    }
    if let Some(multiplayer) = &state.multiplayer {
        multiplayer.router().register_session(session.id, user.id);
        let _ = multiplayer
            .player_reconnected(user.id, nagoya_domain::Timestamp::now())
            .await;
    }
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
        // With the social service attached, auto-join channels are real
        // persistent channels: membership is recorded and the player
        // count is the true member count. Without it, fall back to the
        // v0.1/v0.2 approximation (online user count).
        let mut info = WireChannelInfo {
            name: channel.name.clone(),
            topic: channel.topic.clone(),
            player_count: online_count.min(u16::MAX as usize) as u16,
        };
        if let Some(social) = &state.social {
            match social.find_channel_by_name(&channel.name).await {
                Ok(Some(social_channel)) => {
                    if let Err(err) = social.join_channel(user.id, social_channel.id).await {
                        debug!(%err, channel = %channel.name, "auto-join failed");
                    }
                    info.topic = social_channel.topic.clone();
                    info.player_count = social
                        .member_count(social_channel.id)
                        .await
                        .unwrap_or(0)
                        .min(u64::from(u16::MAX)) as u16;
                }
                Ok(None) => {
                    debug!(channel = %channel.name, "configured auto-join channel does not exist in the social service");
                }
                Err(err) => {
                    warn!(%err, channel = %channel.name, "channel lookup failed at login");
                }
            }
        }
        packets.push(ServerPacket::ChannelInfo(info));
    }
    packets.push(ServerPacket::ChannelInfoEnd);
    packets.push(ServerPacket::MainMenuIcon {
        icon_url: state.config.menu_icon_url.clone(),
        onclick_url: state.config.menu_onclick_url.clone(),
    });
    // Friends list: persistent relationships from the social service
    // (v0.3.0); empty without it (v0.1/v0.2 behavior).
    let mut friend_ids = Vec::new();
    if let Some(social) = &state.social {
        match social.list_friends(user.id).await {
            Ok(friends) => {
                friend_ids = friends.iter().map(|f| f.user_id.get()).collect();
            }
            Err(err) => {
                warn!(%err, "friends list lookup failed at login");
            }
        }
    }
    packets.push(ServerPacket::FriendsList(friend_ids));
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
    // Persisted sessions survive a Nagoya restart (PostgreSQL sessions
    // table) while presence and the social router are process-local. When
    // an active client polls with its existing token after a restart,
    // restore its ephemeral presence/outbox registration so stats,
    // presence broadcasts and chat delivery continue (v0.4.2 actual-
    // client restart recovery).
    if !state.presence.has_session(session.user_id, session.id) {
        match state.accounts.find_user(session.user_id).await {
            Ok(Some(user)) => {
                state
                    .presence
                    .sign_in(session.id, &user, &session.client_kind);
                if let Some(social) = &state.social {
                    social
                        .router()
                        .register_session(session.id, session.user_id);
                }
                if let Some(multiplayer) = &state.multiplayer {
                    multiplayer
                        .router()
                        .register_session(session.id, session.user_id);
                    let _ = multiplayer
                        .player_reconnected(session.user_id, nagoya_domain::Timestamp::now())
                        .await;
                }
                info!(
                    user_id = %session.user_id,
                    session_id = ?session.id,
                    "restored presence for persisted session"
                );
            }
            Ok(None) => {
                debug!(user_id = %session.user_id, "session user not found");
            }
            Err(err) => {
                warn!(%err, "session user lookup failed during presence restore");
            }
        }
    }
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
                handle_channel_join(&state, session.user_id, &name, &mut responses).await;
            }
            ClientPacket::ChannelPart(name) => {
                handle_channel_part(&state, session.user_id, &name, &mut responses).await;
            }
            ClientPacket::SendPublicMessage(message) => {
                if crate::multiplayer::is_match_chat(message.recipient.trim()) {
                    // Match chat (wire name #multiplayer) routes to the
                    // room-scoped multiplayer chat, not social channels.
                    if let Some(multiplayer) = &state.multiplayer {
                        if let Err(err) = crate::multiplayer::send_match_chat(
                            multiplayer,
                            session.user_id,
                            &message.text,
                        )
                        .await
                        {
                            debug!(%err, "match chat rejected");
                        }
                    }
                } else {
                    handle_public_message(&state, session.user_id, &message, &mut responses).await;
                }
            }
            ClientPacket::SendPrivateMessage(message) => {
                handle_private_message(&state, session.user_id, &message, &mut responses).await;
            }
            ClientPacket::FriendAdd(id) => {
                // No response packet, matching the reference behavior
                // (the client updates its own friend list locally).
                if let Some(social) = &state.social {
                    if let Some(target) = UserId::new(id) {
                        if let Err(err) = social.add_friend(session.user_id, target).await {
                            debug!(%err, target = %id, "friend add rejected");
                        }
                    }
                }
            }
            ClientPacket::FriendRemove(id) => {
                if let Some(social) = &state.social {
                    if let Some(target) = UserId::new(id) {
                        if let Err(err) = social.remove_friend(session.user_id, target).await {
                            debug!(%err, target = %id, "friend remove failed");
                        }
                    }
                }
            }
            // Multiplayer packets (v0.6.0) translate to the shared
            // multiplayer service; spectator and tournament packets
            // remain unsupported (docs/compatibility.md).
            other => {
                if !crate::multiplayer::handle_packet(&state, &session, &other, &mut responses)
                    .await
                {
                    // Unsupported/Unknown and unimplemented packets are
                    // ignored (reference behavior for unknown IDs).
                }
            }
        }
    }

    if logged_out {
        let _ = state.sessions.revoke_token(&token).await;
        state.presence.sign_out(session.id, session.user_id);
        if let Some(social) = &state.social {
            social.router().unregister_session(session.id);
        }
        if let Some(multiplayer) = &state.multiplayer {
            multiplayer.router().unregister_session(session.id);
            state.multiplayer_score_frames.remove_session(session.id);
            // Mark disconnected only when no session remains online.
            if state.presence.get(session.user_id).is_none() {
                let _ = multiplayer
                    .player_disconnected(session.user_id, nagoya_domain::Timestamp::now())
                    .await;
            }
        }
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

    // Translate queued social events for this session into packets.
    if let Some(social) = &state.social {
        let (events, dropped) = social.router().drain(session.id);
        if dropped > 0 {
            warn!(%session.user_id, dropped, "social events dropped (bounded queue)");
        }
        for event in events {
            match event {
                SocialEvent::ChannelMessage {
                    message,
                    channel_name,
                    sender_name,
                } => {
                    responses.push(ServerPacket::SendMessage(Message {
                        sender: sender_name,
                        text: message.content,
                        recipient: channel_name,
                        sender_id: message.sender_id.get(),
                    }));
                }
                SocialEvent::PrivateMessage {
                    message,
                    sender_name,
                    ..
                } => {
                    // Reference behavior (bancho.py `Player.send` with no
                    // channel): the recipient field of a delivered PM is
                    // the recipient's own username.
                    let own_name = state
                        .accounts
                        .find_user(session.user_id)
                        .await
                        .ok()
                        .flatten()
                        .map(|u| u.username.to_string())
                        .unwrap_or_default();
                    responses.push(ServerPacket::SendMessage(Message {
                        sender: sender_name,
                        text: message.content,
                        recipient: own_name,
                        sender_id: message.sender_id.get(),
                    }));
                }
                SocialEvent::KickedFromChannel { channel_name, .. } => {
                    responses.push(ServerPacket::ChannelKick(channel_name));
                }
                SocialEvent::ChannelInfoUpdated {
                    name,
                    topic,
                    member_count,
                    ..
                } => {
                    responses.push(ServerPacket::ChannelInfo(WireChannelInfo {
                        name,
                        topic,
                        player_count: member_count.min(u64::from(u16::MAX)) as u16,
                    }));
                }
                SocialEvent::ChannelJoined { .. } => {
                    // The stable join flow sends its own channel packets
                    // in the join response; no asynchronous packet is
                    // synthesized for this event.
                }
                SocialEvent::Notification { .. } => {
                    // Stable Bancho has no persistent-notification
                    // transport; the event is lazer-specific.
                }
                SocialEvent::FriendAdded { .. }
                | SocialEvent::FriendRemoved { .. }
                | SocialEvent::NotificationsRead { .. } => {
                    // v0.11.0 browser-realtime events: the stable
                    // client refreshes friends/read state through its
                    // own poll flow; no asynchronous packet is
                    // synthesized for these events.
                }
            }
        }
    }

    // Translate queued multiplayer events for this session.
    crate::multiplayer::drain_events(&state, &session, &mut responses).await;

    match encode_response(&responses, &state.config) {
        Ok(body) => (StatusCode::OK, body).into_response(),
        Err(err) => {
            warn!(%err, "encoding poll response failed");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

/// Handle a channel join packet (community-verified response sequence:
/// bancho.py `Player.join_channel` — join success + channel info).
async fn handle_channel_join(
    state: &BanchoGatewayState,
    user_id: UserId,
    name: &str,
    responses: &mut Vec<ServerPacket>,
) {
    let Some(social) = &state.social else {
        // v0.1/v0.2 fallback: configured channels confirm the join.
        if state.config.channels.iter().any(|c| c.name == name) {
            responses.push(ServerPacket::ChannelJoinSuccess(name.to_owned()));
        }
        return;
    };
    match social.find_channel_by_name(name).await {
        Ok(Some(channel)) => match social.join_channel(user_id, channel.id).await {
            Ok(joined) => {
                responses.push(ServerPacket::ChannelJoinSuccess(joined.name.clone()));
                let count = social.member_count(joined.id).await.unwrap_or(0);
                responses.push(ServerPacket::ChannelInfo(WireChannelInfo {
                    name: joined.name.clone(),
                    topic: joined.topic.clone(),
                    player_count: count.min(u64::from(u16::MAX)) as u16,
                }));
            }
            Err(err) => {
                // Reference behavior: failed joins are ignored silently.
                debug!(%err, channel = %name, "channel join rejected");
            }
        },
        Ok(None) => {
            debug!(channel = %name, "join of unknown channel ignored");
        }
        Err(err) => {
            warn!(%err, channel = %name, "channel lookup failed");
        }
    }
}

/// Handle a channel part packet (community-verified response: bancho.py
/// `Player.leave_channel` — channel kick + updated channel info).
async fn handle_channel_part(
    state: &BanchoGatewayState,
    user_id: UserId,
    name: &str,
    responses: &mut Vec<ServerPacket>,
) {
    let Some(social) = &state.social else {
        return;
    };
    match social.find_channel_by_name(name).await {
        Ok(Some(channel)) => match social.leave_channel(user_id, channel.id).await {
            Ok(true) => {
                responses.push(ServerPacket::ChannelKick(channel.name.clone()));
                let count = social.member_count(channel.id).await.unwrap_or(0);
                responses.push(ServerPacket::ChannelInfo(WireChannelInfo {
                    name: channel.name.clone(),
                    topic: channel.topic.clone(),
                    player_count: count.min(u64::from(u16::MAX)) as u16,
                }));
            }
            Ok(false) => {
                debug!(channel = %name, "part of a channel the user is not in ignored");
            }
            Err(err) => {
                debug!(%err, channel = %name, "channel part rejected");
            }
        },
        Ok(None) => {
            debug!(channel = %name, "part of unknown channel ignored");
        }
        Err(err) => {
            warn!(%err, channel = %name, "channel lookup failed");
        }
    }
}

/// Handle a public channel message. Delivery to recipients happens
/// through the shared router outboxes; the sender receives no server
/// copy (the client renders its own message), matching the reference.
async fn handle_public_message(
    state: &BanchoGatewayState,
    user_id: UserId,
    message: &Message,
    responses: &mut Vec<ServerPacket>,
) {
    let Some(social) = &state.social else {
        return;
    };
    let channel_name = message.recipient.trim();
    match social.find_channel_by_name(channel_name).await {
        Ok(Some(channel)) => {
            match social
                .send_channel_message(user_id, channel.id, &message.text, false, None)
                .await
            {
                Ok(_) => {}
                // Reference behavior: silenced senders are dropped
                // silently; empty messages are ignored.
                Err(SocialError::Silenced(_)) | Err(SocialError::Empty) => {}
                Err(SocialError::TooLong { max }) => {
                    responses.push(ServerPacket::Notification(format!(
                        "Your message was not sent (exceeded {max} characters)."
                    )));
                }
                Err(SocialError::RateLimited(_)) => {
                    responses.push(ServerPacket::Notification(
                        "You are sending messages too quickly. Please wait a moment.".to_owned(),
                    ));
                }
                Err(err) => {
                    debug!(%err, channel = %channel_name, "public message rejected");
                }
            }
        }
        Ok(None) => {
            debug!(channel = %channel_name, "message to unknown channel ignored");
        }
        Err(err) => {
            warn!(%err, channel = %channel_name, "channel lookup failed");
        }
    }
}

/// Handle a private message (community-verified error responses:
/// bancho.py `SendPrivateMessage.handle` — DM-blocked, target-silenced,
/// offline notification).
async fn handle_private_message(
    state: &BanchoGatewayState,
    user_id: UserId,
    message: &Message,
    responses: &mut Vec<ServerPacket>,
) {
    let Some(social) = &state.social else {
        return;
    };
    let target_name = message.recipient.trim();
    match social
        .send_private_message(user_id, target_name, &message.text, false, None)
        .await
    {
        Ok(outcome) => {
            if outcome.delivery.offline_users.contains(&outcome.target_id) {
                // Reference behavior: notify the sender that the target
                // is offline; the message waits in persistent history.
                responses.push(ServerPacket::Notification(format!(
                    "{} is currently offline, but will receive your message on their next login.",
                    outcome.target_name
                )));
            }
        }
        Err(SocialError::Blocked) => {
            responses.push(ServerPacket::UserDmBlocked(target_name.to_owned()));
        }
        Err(SocialError::TargetSilenced) => {
            responses.push(ServerPacket::TargetIsSilenced(target_name.to_owned()));
        }
        // Reference behavior: silenced senders and unknown targets are
        // dropped silently.
        Err(SocialError::Silenced(_)) | Err(SocialError::NotFound) | Err(SocialError::Empty) => {}
        Err(SocialError::TooLong { max }) => {
            responses.push(ServerPacket::Notification(format!(
                "Your message was not sent (exceeded {max} characters)."
            )));
        }
        Err(SocialError::RateLimited(_)) => {
            responses.push(ServerPacket::Notification(
                "You are sending messages too quickly. Please wait a moment.".to_owned(),
            ));
        }
        Err(err) => {
            debug!(%err, target = %target_name, "private message rejected");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nagoya_domain::{CredentialKind, RoomSettings, SessionId, Timestamp};
    use nagoya_multiplayer::{MultiplayerConfig, MultiplayerRouter, MultiplayerService};
    use nagoya_storage::MemoryStorage;

    const MD5_OF_PASSWORD: &str = "5f4dcc3b5aa765d61d8327deb882cf99";

    struct Fixture {
        state: Arc<BanchoGatewayState>,
        multiplayer: Arc<MultiplayerService>,
        user: nagoya_domain::User,
        room_id: nagoya_domain::RoomId,
        session_id: SessionId,
    }

    impl Fixture {
        async fn new() -> Self {
            let storage = Arc::new(MemoryStorage::new());
            let accounts = Arc::new(AccountService::new(
                storage.clone(),
                nagoya_core::AuthRateLimit::default(),
            ));
            let user = accounts
                .register("alice", MD5_OF_PASSWORD, CredentialKind::StableMd5Hex)
                .await
                .unwrap();
            let sessions = Arc::new(SessionService::new(
                storage.clone(),
                Duration::from_secs(3600),
            ));
            let presence = Arc::new(PresenceService::new());
            let multiplayer = Arc::new(MultiplayerService::new(
                storage.clone(),
                storage.clone(),
                Arc::new(MultiplayerRouter::new()),
                MultiplayerConfig::default(),
            ));
            let state = Arc::new(
                BanchoGatewayState::new(
                    accounts,
                    sessions,
                    presence,
                    BanchoGatewayConfig::default(),
                )
                .with_multiplayer(multiplayer.clone()),
            );
            let room = multiplayer
                .create_room(
                    user.id,
                    RoomSettings::new("prune".to_owned()),
                    Timestamp::now(),
                )
                .await
                .unwrap();
            let session_id = SessionId(42);
            multiplayer.router().register_session(session_id, user.id);
            Self {
                state,
                multiplayer,
                user,
                room_id: room.id,
                session_id,
            }
        }

        /// The session stops polling: last activity far beyond the
        /// idle timeout.
        fn go_idle(&self) {
            let mut activity = self.state.activity.lock().unwrap();
            activity.last_seen.insert(
                self.session_id,
                (self.user.id, Instant::now() - Duration::from_secs(3600)),
            );
        }
    }

    #[tokio::test]
    async fn pruning_an_idle_session_starts_the_reconnect_grace() {
        let f = Fixture::new().await;
        f.go_idle();

        f.state.prune_idle_sessions().await;

        // The router session is gone and the player is marked
        // disconnected in the room, starting the reconnect grace
        // period (previously the grace period never began).
        assert!(!f.multiplayer.router().is_online(f.user.id));
        let full = f
            .multiplayer
            .get_full_room(f.user.id, f.room_id)
            .await
            .unwrap();
        let player = full.player(f.user.id).unwrap();
        assert!(!player.connected);
        assert!(player.disconnected_at.is_some());
        // The slot is kept for the grace period.
        assert_eq!(full.player_count(), 1);
    }

    #[tokio::test]
    async fn pruning_keeps_the_player_connected_when_another_session_remains() {
        let f = Fixture::new().await;
        // A second session of the same user is still active.
        f.state.presence.sign_in(
            SessionId(43),
            &f.user,
            &nagoya_domain::ClientKind::Stable {
                version: "b20240101.1".to_owned(),
            },
        );
        f.go_idle();

        f.state.prune_idle_sessions().await;

        let full = f
            .multiplayer
            .get_full_room(f.user.id, f.room_id)
            .await
            .unwrap();
        assert!(full.player(f.user.id).unwrap().connected);
    }
}
