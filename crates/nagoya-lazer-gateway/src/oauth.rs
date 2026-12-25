//! OAuth2 token endpoint (`POST /oauth/token`).
//!
//! Client contract verified against ppy/osu @ `88a1332`
//! `osu.Game/Online/API/OAuth.cs` (primary evidence, MIT):
//!
//! - Request: form parameters `grant_type` ("password" | "refresh_token"),
//!   `client_id`, `client_secret`, `scope` ("*"), plus `username` +
//!   `password` (password grant) or `refresh_token` (refresh grant).
//!   The actual client (verified 2026-12-19, see
//!   `docs/verification/actual-client-report.md`) sends these parameters
//!   as **multipart/form-data** (osu.Framework `WebRequest.AddParameter`
//!   behaviour); `application/x-www-form-urlencoded` is also accepted.
//! - Response: JSON `access_token`, `expires_in`, `refresh_token`
//!   (`osu.Game/Online/API/OAuthToken.cs`).
//! - Error: JSON `error`, `message`, `hint` (`OAuthError` in OAuth.cs).
//!
//! Nagoya issues its own opaque tokens backed by the shared session
//! service; only SHA-256 digests are persisted (ADR-0005). `client_id` /
//! `client_secret` are validated against the operator-configured
//! [`ClientRegistry`] when one is configured (v0.2.0 hardening); without a
//! registry the gateway runs in open development mode and logs a warning.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{FromRequest, Multipart, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Form;
use nagoya_auth::SessionToken;
use nagoya_core::{AccountService, AuthError, PresenceService, SessionService};
use nagoya_domain::{ClientKind, CredentialKind};
use nagoya_social::SocialService;
use serde::{Deserialize, Serialize};
use tracing::{debug, info, warn};

use crate::clients::{ClientAuthError, ClientRegistry, OAuthGrant};

/// Registration rate limit (v0.8.0): burst capacity per client IP,
/// sustained refill rate, and a bounded key map (one bucket per IP).
const REGISTRATION_LIMIT_CAPACITY: u32 = 5;
const REGISTRATION_LIMIT_REFILL_PER_SEC: f64 = 0.05; // 1 per 20 s sustained
const REGISTRATION_LIMIT_MAX_KEYS: usize = 4096;

/// Shared state for the lazer gateway.
pub struct LazerGatewayState {
    pub accounts: Arc<AccountService>,
    pub sessions: Arc<SessionService>,
    pub presence: Arc<PresenceService>,
    /// Access token TTL (also the session TTL used at login).
    pub access_token_ttl: Duration,
    /// Lazily reported client version for sessions created through this
    /// gateway (lazer does not send a version at token time).
    pub client_version: String,
    /// OAuth2 client registry. [`ClientRegistry::OpenDevelopment`] accepts
    /// any client identity (v0.1.0 behavior, development only).
    pub clients: ClientRegistry,
    /// Score submission services; `None` disables the solo score
    /// endpoints (they respond 404).
    pub score_services: Option<Arc<crate::scores::ScoreServices>>,
    /// The shared social service (v0.3.0); `None` disables the social
    /// endpoints (they respond 404). All social rules live in
    /// `nagoya-social` — this gateway only translates HTTP.
    pub social: Option<Arc<SocialService>>,
    /// Public WebSocket URL advertised as `notification_endpoint` in
    /// `GET /api/v2/notifications` (the actual lazer client connects its
    /// notifications/chat socket here; ppy/osu @ `88a1332`
    /// `WebSocketNotificationsClientConnector`). `None` omits the field.
    pub notifications_ws_url: Option<String>,
    /// SignalR hub state (v0.4.0); `None` disables the `/signalr/*`
    /// endpoints (they respond 404).
    pub signalr: Option<Arc<crate::signalr::SignalrState>>,
    /// Beatmapset provider for the discovery endpoints (v0.4.0);
    /// `None` disables search/show/download (they respond 404).
    pub beatmap_sets: Option<Arc<dyn nagoya_beatmaps::BeatmapSetProvider>>,
    /// Ranking service for the leaderboard endpoint (v0.4.0); `None`
    /// disables `GET /api/v2/beatmaps/{id}/scores` (404).
    pub ranking: Option<Arc<nagoya_core::RankingService>>,
    /// Beatmap metadata provider for the lookup endpoint (v0.4.0);
    /// `None` disables `GET /api/v2/beatmaps/lookup` (404).
    pub beatmaps: Option<Arc<dyn nagoya_beatmaps::BeatmapProvider>>,
    /// Replay service (v0.4.1); `None` disables replay download
    /// (`GET /api/v2/scores/{id}/download` responds 404).
    pub replays: Option<Arc<nagoya_core::ReplayService>>,
    /// Favourites service (v0.5.0); `None` disables the favourite
    /// endpoints and the `s=favourites` search filter (404 / fail
    /// closed).
    pub favourites: Option<Arc<nagoya_core::FavouriteService>>,
    /// Multiplayer service (v0.6.0); `None` disables the room
    /// endpoints (they respond 404). All room rules live in
    /// `nagoya-multiplayer` — this gateway only translates HTTP.
    pub multiplayer: Option<Arc<nagoya_multiplayer::MultiplayerService>>,
    /// Server start instant for the status endpoint's uptime (v0.8.0).
    pub started_at: std::time::Instant,
    /// Storage backend label reported by the status endpoint (v0.8.0);
    /// `None` omits the field.
    pub storage_kind: Option<String>,
    /// Registration rate limiter for `POST /api/v2/users` (v0.8.0),
    /// keyed by client IP.
    pub registration_limiter: nagoya_auth::RateLimiter,
    /// Whether public self-service registration is enabled (v0.8.0);
    /// operators can disable it with `NAGOYA_REGISTRATION_ENABLED=false`.
    pub registration_enabled: bool,
    /// News service (v0.8.0); `None` keeps `GET /api/v2/news` answering
    /// the honest empty listing.
    pub news: Option<Arc<nagoya_core::NewsService>>,
    /// Media service (v0.10.0); `None` disables media upload/retrieval.
    pub media: Option<Arc<nagoya_core::MediaService>>,
    /// Ranking history service (v0.10.0); `None` disables the history API.
    pub rank_history: Option<Arc<nagoya_core::RankHistoryService>>,
    /// Trusted reverse-proxy ranges for client IP extraction (v0.9.0).
    /// When the direct peer is a trusted proxy, `X-Forwarded-For` is
    /// honored; otherwise forwarding headers are ignored (anti-spoofing).
    pub trusted_proxies: nagoya_auth::TrustedProxies,
    /// Whether the `Secure` attribute is set on web session cookies
    /// (v0.9.0). Enabled in production (TLS termination required);
    /// disable for local HTTP development (`NAGOYA_COOKIE_SECURE=false`).
    pub cookie_secure: bool,
    /// Allowed `Origin` values for the browser realtime socket
    /// (v0.11.0, `NAGOYA_WEB_ORIGINS`). `None` = same-host origins
    /// only (the default).
    pub realtime_origins: Option<Vec<String>>,
    /// Graceful-shutdown signal for browser realtime connections
    /// (v0.11.0). When the watched value becomes `true`, live sockets
    /// receive a close frame before the process exits.
    pub realtime_shutdown: Option<tokio::sync::watch::Receiver<bool>>,
    /// Timing configuration for the browser realtime socket (v0.11.0).
    pub realtime_config: crate::realtime::RealtimeConfig,
    /// Per-user notification/privacy preferences (v0.11.0); `None`
    /// disables preference enforcement (behavior-preserving defaults
    /// apply everywhere).
    pub preferences: Option<Arc<nagoya_core::PreferenceService>>,
}

impl LazerGatewayState {
    /// Create the gateway state.
    ///
    /// Defaults to [`ClientRegistry::OpenDevelopment`]; use
    /// [`LazerGatewayState::with_client_registry`] to enforce registered
    /// clients.
    pub fn new(
        accounts: Arc<AccountService>,
        sessions: Arc<SessionService>,
        presence: Arc<PresenceService>,
        access_token_ttl: Duration,
    ) -> Self {
        Self {
            accounts,
            sessions,
            presence,
            access_token_ttl,
            client_version: "unknown".to_owned(),
            clients: ClientRegistry::OpenDevelopment,
            score_services: None,
            social: None,
            notifications_ws_url: None,
            signalr: None,
            beatmap_sets: None,
            ranking: None,
            beatmaps: None,
            replays: None,
            favourites: None,
            multiplayer: None,
            started_at: std::time::Instant::now(),
            storage_kind: None,
            registration_limiter: nagoya_auth::RateLimiter::new(
                REGISTRATION_LIMIT_CAPACITY,
                REGISTRATION_LIMIT_REFILL_PER_SEC,
                REGISTRATION_LIMIT_MAX_KEYS,
            ),
            registration_enabled: true,
            news: None,
            media: None,
            rank_history: None,
            trusted_proxies: nagoya_auth::TrustedProxies::default(),
            cookie_secure: true,
            realtime_origins: None,
            realtime_shutdown: None,
            realtime_config: crate::realtime::RealtimeConfig::default(),
            preferences: None,
        }
    }

    /// Set the trusted reverse-proxy ranges for client IP extraction
    /// (v0.9.0). See [`nagoya_auth::TrustedProxies`].
    pub fn with_trusted_proxies(mut self, proxies: nagoya_auth::TrustedProxies) -> Self {
        self.trusted_proxies = proxies;
        self
    }

    /// Set whether web session cookies carry the `Secure` attribute
    /// (v0.9.0). Defaults to `true` (production); disable for local
    /// HTTP development.
    pub fn with_cookie_secure(mut self, secure: bool) -> Self {
        self.cookie_secure = secure;
        self
    }

    /// Set the allowed `Origin` values for the browser realtime
    /// socket (v0.11.0). When unset, only same-host origins are
    /// accepted.
    pub fn with_realtime_origins(mut self, origins: Vec<String>) -> Self {
        self.realtime_origins = Some(origins);
        self
    }

    /// Attach the graceful-shutdown signal for browser realtime
    /// connections (v0.11.0).
    pub fn with_realtime_shutdown(mut self, shutdown: tokio::sync::watch::Receiver<bool>) -> Self {
        self.realtime_shutdown = Some(shutdown);
        self
    }

    /// Override the browser realtime socket timing configuration
    /// (v0.11.0); used by tests.
    pub fn with_realtime_config(mut self, config: crate::realtime::RealtimeConfig) -> Self {
        self.realtime_config = config;
        self
    }

    /// Attach the preferences service (v0.11.0); enables the
    /// preferences endpoints and privacy enforcement.
    pub fn with_preferences(mut self, preferences: Arc<nagoya_core::PreferenceService>) -> Self {
        self.preferences = Some(preferences);
        self
    }

    /// Attach the SignalR hub state (enables the `/signalr/*`
    /// negotiate and WebSocket endpoints, v0.4.0).
    pub fn with_signalr(mut self, signalr: Arc<crate::signalr::SignalrState>) -> Self {
        self.signalr = Some(signalr);
        self
    }

    /// Attach the beatmapset provider (enables the discovery
    /// endpoints, v0.4.0).
    pub fn with_beatmap_sets(mut self, sets: Arc<dyn nagoya_beatmaps::BeatmapSetProvider>) -> Self {
        self.beatmap_sets = Some(sets);
        self
    }

    /// Attach the ranking service (enables the leaderboard endpoint,
    /// v0.4.0).
    /// Attach the replay service (v0.4.1).
    pub fn with_replays(mut self, replays: Arc<nagoya_core::ReplayService>) -> Self {
        self.replays = Some(replays);
        self
    }

    /// Attach the favourites service (v0.5.0; enables the favourite
    /// endpoints and the `s=favourites` search filter).
    pub fn with_favourites(mut self, favourites: Arc<nagoya_core::FavouriteService>) -> Self {
        self.favourites = Some(favourites);
        self
    }

    pub fn with_ranking(mut self, ranking: Arc<nagoya_core::RankingService>) -> Self {
        self.ranking = Some(ranking);
        self
    }

    /// Attach the beatmap metadata provider (enables
    /// `GET /api/v2/beatmaps/lookup`, v0.4.0).
    pub fn with_beatmaps(mut self, beatmaps: Arc<dyn nagoya_beatmaps::BeatmapProvider>) -> Self {
        self.beatmaps = Some(beatmaps);
        self
    }

    /// Attach the shared social service (enables the chat, friends and
    /// blocks endpoints).
    pub fn with_social(mut self, social: Arc<SocialService>) -> Self {
        self.social = Some(social);
        self
    }

    /// Attach the multiplayer service (enables the room endpoints,
    /// v0.6.0).
    pub fn with_multiplayer(
        mut self,
        multiplayer: Arc<nagoya_multiplayer::MultiplayerService>,
    ) -> Self {
        self.multiplayer = Some(multiplayer);
        self
    }

    /// Set the public WebSocket URL advertised as `notification_endpoint`
    /// (enables the notifications/chat socket contract).
    pub fn with_notifications_ws_url(mut self, url: String) -> Self {
        self.notifications_ws_url = Some(url);
        self
    }

    /// Label the storage backend reported by `GET /api/v2/status`
    /// (v0.8.0), e.g. `"postgresql"` or `"memory"`.
    pub fn with_storage_kind(mut self, kind: &str) -> Self {
        self.storage_kind = Some(kind.to_owned());
        self
    }

    /// Enable or disable public self-service registration
    /// (`POST /api/v2/users`, v0.8.0). Enabled by default.
    pub fn with_registration_enabled(mut self, enabled: bool) -> Self {
        self.registration_enabled = enabled;
        self
    }

    /// Attach the news service (enables real `GET /api/v2/news`
    /// listings, v0.8.0).
    pub fn with_news(mut self, news: Arc<nagoya_core::NewsService>) -> Self {
        self.news = Some(news);
        self
    }

    /// Attach the media service (enables media uploads, retrieval and
    /// artwork attachments, v0.10.0).
    pub fn with_media(mut self, media: Arc<nagoya_core::MediaService>) -> Self {
        self.media = Some(media);
        self
    }

    /// Attach the ranking history service (v0.10.0).
    pub fn with_rank_history(mut self, rank_history: Arc<nagoya_core::RankHistoryService>) -> Self {
        self.rank_history = Some(rank_history);
        self
    }

    /// Set the OAuth2 client registry (enforcing mode).
    pub fn with_client_registry(mut self, registry: ClientRegistry) -> Self {
        self.clients = registry;
        self
    }

    /// Attach the score submission services (enables the solo score
    /// endpoints).
    pub fn with_score_services(mut self, services: crate::scores::ScoreServices) -> Self {
        self.score_services = Some(Arc::new(services));
        self
    }
}

/// Form-encoded token request (pp y/osu `AccessTokenRequest.PrePerform`).
#[derive(Debug, Deserialize)]
pub struct TokenRequest {
    grant_type: String,
    client_id: Option<String>,
    client_secret: Option<String>,
    #[allow(dead_code)]
    scope: Option<String>,
    username: Option<String>,
    password: Option<String>,
    refresh_token: Option<String>,
}

impl TokenRequest {
    /// Build from raw parameter pairs (multipart/form-data fields sent by
    /// the actual client; parameter names per ppy/osu `OAuth.cs`).
    fn from_fields(fields: &HashMap<String, String>) -> Self {
        let get = |name: &str| fields.get(name).cloned();
        Self {
            grant_type: get("grant_type").unwrap_or_default(),
            client_id: get("client_id"),
            client_secret: get("client_secret"),
            scope: get("scope"),
            username: get("username"),
            password: get("password"),
            refresh_token: get("refresh_token"),
        }
    }
}

/// Token success response (ppy/osu `OAuthToken` JSON shape).
#[derive(Debug, Serialize)]
struct TokenResponse {
    access_token: String,
    token_type: &'static str,
    expires_in: u64,
    refresh_token: String,
}

/// Token error response (ppy/osu `OAuthError` JSON shape).
#[derive(Debug, Serialize)]
struct OAuthErrorBody {
    error: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hint: Option<String>,
}

fn oauth_error(status: StatusCode, error: &str, message: &str, hint: Option<&str>) -> Response {
    (
        status,
        axum::Json(OAuthErrorBody {
            error: error.to_owned(),
            message: Some(message.to_owned()),
            hint: hint.map(str::to_owned),
        }),
    )
        .into_response()
}

/// `POST /oauth/token`.
///
/// Accepts both `application/x-www-form-urlencoded` and
/// `multipart/form-data` bodies: the actual osu!lazer client sends the
/// token request as multipart/form-data (observed 2026-12-19; axum's
/// `Form` extractor alone rejected it with 415 Unsupported Media Type,
/// breaking real-client login). Any other content type is rejected.
pub async fn token_endpoint(
    State(state): State<Arc<LazerGatewayState>>,
    request: axum::extract::Request,
) -> Response {
    // Resolve the client IP before the body is consumed: the account
    // service rate-limits authentication attempts per (IP, username)
    // pair, so the password grant must pass the real peer address
    // instead of a constant (v0.8.0 fix; previously every lazer login
    // shared the single "lazer" bucket).
    let client_ip = crate::client_ip(
        request.headers(),
        crate::connect_info_addr(request.extensions()),
        &state.trusted_proxies,
    );
    let content_type = request
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();

    let request: TokenRequest = if content_type.starts_with("multipart/form-data") {
        let mut multipart = match Multipart::from_request(request, &state).await {
            Ok(m) => m,
            Err(_) => {
                return oauth_error(
                    StatusCode::BAD_REQUEST,
                    "invalid_request",
                    "Malformed multipart body.",
                    None,
                )
            }
        };
        let mut fields = HashMap::new();
        loop {
            match multipart.next_field().await {
                Ok(Some(field)) => {
                    let name = field.name().unwrap_or("").to_owned();
                    match field.text().await {
                        Ok(text) => {
                            fields.insert(name, text);
                        }
                        Err(_) => {
                            return oauth_error(
                                StatusCode::BAD_REQUEST,
                                "invalid_request",
                                "Malformed multipart field.",
                                None,
                            )
                        }
                    }
                }
                Ok(None) => break,
                Err(_) => {
                    return oauth_error(
                        StatusCode::BAD_REQUEST,
                        "invalid_request",
                        "Malformed multipart body.",
                        None,
                    )
                }
            }
        }
        TokenRequest::from_fields(&fields)
    } else {
        match Form::<TokenRequest>::from_request(request, &state).await {
            Ok(Form(parsed)) => parsed,
            Err(rejection) => return rejection.into_response(),
        }
    };

    let grant = match OAuthGrant::parse(&request.grant_type) {
        Some(grant) => grant,
        None => {
            debug!(grant_type = %request.grant_type, "unsupported grant type");
            return oauth_error(
                StatusCode::BAD_REQUEST,
                "unsupported_grant_type",
                "Supported grant types: password, refresh_token.",
                None,
            );
        }
    };

    // Client authentication and grant authorization (v0.2.0 hardening).
    // In open development mode this is a no-op.
    if let Err(err) = state.clients.verify(
        request.client_id.as_deref(),
        request.client_secret.as_deref(),
        grant,
    ) {
        debug!(%err, grant = grant.as_str(), "OAuth client validation failed");
        return match err {
            ClientAuthError::UnknownClient | ClientAuthError::InvalidSecret => oauth_error(
                StatusCode::UNAUTHORIZED,
                "invalid_client",
                "Client authentication failed.",
                None,
            ),
            ClientAuthError::UnauthorizedGrant => oauth_error(
                StatusCode::BAD_REQUEST,
                "unauthorized_client",
                "The client is not authorized to use this grant type.",
                None,
            ),
        };
    }

    match grant {
        OAuthGrant::Password => password_grant(state, request, &client_ip).await,
        OAuthGrant::RefreshToken => refresh_grant(state, request).await,
    }
}

async fn password_grant(
    state: Arc<LazerGatewayState>,
    request: TokenRequest,
    client_ip: &str,
) -> Response {
    let (Some(username), Some(password)) = (request.username, request.password) else {
        return oauth_error(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "username and password are required for the password grant.",
            None,
        );
    };

    // Rate-limit key: the real client IP (v0.8.0) together with the
    // username, so both per-account and per-IP pressure are bounded.
    let user = match state
        .accounts
        .authenticate(&username, &password, CredentialKind::RawPassword, client_ip)
        .await
    {
        Ok(user) => user,
        Err(AuthError::RateLimited(_)) => {
            return oauth_error(
                StatusCode::TOO_MANY_REQUESTS,
                "invalid_client",
                "Too many authentication attempts. Please wait and try again.",
                None,
            );
        }
        Err(err) => {
            debug!(%err, "lazer password grant failed");
            return oauth_error(
                StatusCode::BAD_REQUEST,
                "invalid_grant",
                "Authentication failed.",
                Some("Check your username and password."),
            );
        }
    };

    issue_tokens(state, user.id, &user.username).await
}

async fn refresh_grant(state: Arc<LazerGatewayState>, request: TokenRequest) -> Response {
    let Some(refresh_raw) = request.refresh_token else {
        return oauth_error(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "refresh_token is required for the refresh_token grant.",
            None,
        );
    };
    let Some(refresh_token) = SessionToken::parse(&refresh_raw) else {
        return oauth_error(
            StatusCode::BAD_REQUEST,
            "invalid_grant",
            "The refresh token is invalid.",
            None,
        );
    };

    match state.sessions.refresh(&refresh_token).await {
        Ok(Some((session, access, refresh))) => {
            let user = match state.accounts.find_user(session.user_id).await {
                Ok(Some(user)) => user,
                _ => {
                    return oauth_error(
                        StatusCode::BAD_REQUEST,
                        "invalid_grant",
                        "The refresh token is invalid.",
                        None,
                    );
                }
            };
            info!(%session.user_id, username = %user.username, "lazer token refreshed");
            token_response(&state, access, refresh)
        }
        Ok(None) => oauth_error(
            StatusCode::BAD_REQUEST,
            "invalid_grant",
            "The refresh token is invalid or expired.",
            None,
        ),
        Err(nagoya_core::SessionError::RefreshTokenReuse) => {
            // Concurrent use of the same refresh token: the session was
            // revoked by the core service (OAuth 2.0 Security BCP).
            warn!("refresh token reuse detected; session revoked");
            oauth_error(
                StatusCode::BAD_REQUEST,
                "invalid_grant",
                "The refresh token is invalid or expired.",
                None,
            )
        }
        Err(err) => {
            warn!(%err, "refresh flow failed");
            oauth_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "server_error",
                "The authorization server encountered an error.",
                None,
            )
        }
    }
}

async fn issue_tokens(
    state: Arc<LazerGatewayState>,
    user_id: nagoya_domain::UserId,
    username: &nagoya_domain::Username,
) -> Response {
    let client_kind = ClientKind::Lazer {
        version: state.client_version.clone(),
    };
    match state
        .sessions
        .login_with_refresh(user_id, client_kind)
        .await
    {
        Ok((session, access, refresh)) => {
            // Presence is shared with the stable gateway (crossplay
            // foundation, project requirements §13).
            if let Ok(Some(user)) = state.accounts.find_user(user_id).await {
                state.presence.sign_in(
                    session.id,
                    &user,
                    &ClientKind::Lazer {
                        version: state.client_version.clone(),
                    },
                );
            }
            info!(%user_id, %username, "lazer login (password grant)");
            token_response(&state, access, refresh)
        }
        Err(err) => {
            warn!(%err, "lazer session creation failed");
            oauth_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "server_error",
                "The authorization server encountered an error.",
                None,
            )
        }
    }
}

fn token_response(
    state: &LazerGatewayState,
    access: SessionToken,
    refresh: SessionToken,
) -> Response {
    (
        StatusCode::OK,
        axum::Json(TokenResponse {
            access_token: access.reveal().to_owned(),
            token_type: "Bearer",
            expires_in: state.access_token_ttl.as_secs(),
            refresh_token: refresh.reveal().to_owned(),
        }),
    )
        .into_response()
}
