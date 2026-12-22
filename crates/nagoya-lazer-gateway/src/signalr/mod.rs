//! SignalR hub endpoints for the lazer gateway (v0.4.0).
//!
//! Lazer's realtime hubs use the SignalR MessagePack hub protocol over
//! WebSockets (primary evidence: ppy/osu @ `88a1332`
//! `HubClientConnector.cs`; ppy/osu-server-spectator @ `69129dd`
//! `Startup.cs` maps `/spectator`, `/multiplayer`, `/metadata`,
//! `/referee`). This module wires the transport-independent
//! [`nagoya_signalr`] driver into axum:
//!
//! - `POST /signalr/{hub}/negotiate` — connection-token issuance
//!   (authenticated; the token is single-use, hub-scoped and bound to
//!   the authenticated user).
//! - `GET /signalr/{hub}?id=…` — the WebSocket transport (authenticated
//!   by the negotiate token plus the `access_token` query parameter the
//!   .NET client appends for socket transports).
//!
//! Only the **metadata** hub is implemented in v0.4.0 (presence and
//! status contracts, [`metadata`]); the other hub paths answer 404 so
//! clients retry harmlessly instead of speaking to a half-implemented
//! hub. SignalR transport details stay in this gateway module and
//! [`nagoya_signalr`] — the core domain services never see them
//! (ADR-0001).

mod metadata;
mod multiplayer;
/// The typed MessagePack codec for the multiplayer hub contracts
/// (public for golden/round-trip tests).
pub mod multiplayer_codec;
mod osr;
mod spectator;
mod transport;

pub use metadata::{MetadataRegistry, UserStatus};

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use nagoya_auth::SessionToken;
use nagoya_signalr::negotiate::NegotiateStore;
use serde::Deserialize;
use serde_json::json;
use tokio::sync::watch;
use tracing::{debug, warn};

use crate::oauth::LazerGatewayState;

/// The hub paths this gateway serves.
pub const METADATA_HUB_PATH: &str = "/metadata";
/// The spectator hub path (replay upload subset, v0.4.3).
pub const SPECTATOR_HUB_PATH: &str = "/spectator";
/// The multiplayer hub path (realtime room contracts, v0.7.0).
pub const MULTIPLAYER_HUB_PATH: &str = "/multiplayer";

/// Shared SignalR state for the lazer gateway.
pub struct SignalrState {
    /// Connection-token store for the negotiate flow.
    pub negotiate: NegotiateStore,
    /// The metadata hub's cross-connection registry.
    pub metadata: Arc<MetadataRegistry>,
    /// Flipped to `true` when the server begins shutting down; every
    /// live hub connection then delivers its shutdown event and closes.
    pub shutdown: watch::Sender<bool>,
}

impl SignalrState {
    /// Create the SignalR state with a fresh shutdown signal. Clone
    /// [`SignalrState::shutdown`] before moving the state to keep a
    /// handle for flipping it at server shutdown.
    pub fn new(metadata: Arc<MetadataRegistry>) -> Self {
        let (shutdown, _rx) = watch::channel(false);
        Self {
            negotiate: NegotiateStore::default(),
            metadata,
            shutdown,
        }
    }
}

/// Build the SignalR routes. Hubs without an implementation answer
/// 404 (the negotiate store only issues tokens for served hubs). The
/// router inherits the gateway state from the parent router.
pub fn router() -> Router<Arc<LazerGatewayState>> {
    Router::new()
        .route("/signalr/metadata/negotiate", post(negotiate_metadata))
        .route("/signalr/metadata", get(metadata_socket))
        .route("/signalr/spectator/negotiate", post(negotiate_spectator))
        .route("/signalr/spectator", get(spectator_socket))
        .route(
            "/signalr/multiplayer/negotiate",
            post(negotiate_multiplayer),
        )
        .route("/signalr/multiplayer", get(multiplayer_socket))
        // Honest 404s for the unimplemented hubs: the actual client
        // negotiates all of them at startup and retries harmlessly.
        .route(
            "/signalr/{hub}/negotiate",
            post(unimplemented_hub_negotiate),
        )
        .route("/signalr/{hub}", get(unimplemented_hub_socket))
}

#[derive(Debug, Deserialize)]
struct NegotiateQuery {
    #[serde(rename = "negotiateVersion")]
    negotiate_version: Option<i64>,
}

/// Resolve the authenticated session from the `Authorization: Bearer`
/// header or the `access_token` query parameter (the .NET SignalR
/// client appends the token to the query string for socket
/// transports, where headers are not always settable). The full
/// session (id + user + client kind) is retained: the multiplayer hub
/// registers the session with the shared multiplayer router, which is
/// keyed by session id.
async fn authenticate_request(
    state: &LazerGatewayState,
    headers: &HeaderMap,
    access_token: Option<&str>,
) -> Result<nagoya_domain::PlayerSession, Response> {
    let token = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::to_owned)
        .or_else(|| access_token.map(str::to_owned));
    let Some(token) = token.and_then(|t| SessionToken::parse(&t)) else {
        return Err(unauthorized());
    };
    match state.sessions.resolve(&token).await {
        Ok(Some(session)) => Ok(session),
        Ok(None) => Err(unauthorized()),
        Err(err) => {
            debug!(%err, "session resolution failed");
            Err(StatusCode::INTERNAL_SERVER_ERROR.into_response())
        }
    }
}

fn unauthorized() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        Json(json!({ "authentication": "basic" })),
    )
        .into_response()
}

/// `POST /signalr/metadata/negotiate` — issue a connection token.
///
/// Response shape per the ASP.NET Core negotiate contract
/// (negotiateVersion=1 returns `connectionToken`; both id fields are
/// emitted so any client version can proceed).
async fn negotiate_metadata(
    State(state): State<Arc<LazerGatewayState>>,
    Query(query): Query<NegotiateQuery>,
    headers: HeaderMap,
) -> Response {
    let Some(signalr) = state.signalr.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let session = match authenticate_request(&state, &headers, None).await {
        Ok(session) => session,
        Err(response) => return response,
    };
    let user_id = session.user_id;
    let token = signalr
        .negotiate
        .issue(METADATA_HUB_PATH, Some(user_id.get().to_string()));
    let version = query.negotiate_version.unwrap_or(0);
    debug!(%version, user_id = user_id.get(), "signalr negotiate (metadata)");
    (
        StatusCode::OK,
        Json(json!({
            "negotiateVersion": 1,
            "connectionId": token.id,
            "connectionToken": token.id,
            "availableTransports": [
                { "transport": "WebSockets", "transferFormats": ["Text", "Binary"] }
            ],
        })),
    )
        .into_response()
}

#[derive(Debug, Deserialize)]
struct SocketQuery {
    id: Option<String>,
    access_token: Option<String>,
}

/// `GET /signalr/metadata?id=…` — the WebSocket transport.
async fn metadata_socket(
    State(state): State<Arc<LazerGatewayState>>,
    Query(query): Query<SocketQuery>,
    headers: HeaderMap,
    upgrade: axum::extract::ws::WebSocketUpgrade,
) -> Response {
    let Some(signalr) = state.signalr.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(token_id) = query.id else {
        return (StatusCode::BAD_REQUEST, "missing connection id").into_response();
    };
    // The negotiate token is single-use, hub-scoped and bound to the
    // user authenticated at negotiate time.
    let Some(token) = signalr.negotiate.consume(&token_id, METADATA_HUB_PATH) else {
        return (StatusCode::NOT_FOUND, "unknown connection id").into_response();
    };
    let session = match authenticate_request(&state, &headers, query.access_token.as_deref()).await
    {
        Ok(session) => session,
        Err(response) => return response,
    };
    let user_id = session.user_id;
    if token.principal.as_deref() != Some(user_id.get().to_string().as_str()) {
        warn!(
            token_user = ?token.principal,
            socket_user = user_id.get(),
            "signalr socket user does not match the negotiate token"
        );
        return StatusCode::UNAUTHORIZED.into_response();
    }

    let registry = signalr.metadata.clone();
    let shutdown = signalr.shutdown.subscribe();
    upgrade
        .on_upgrade(move |socket| async move {
            let hub = metadata::MetadataHub::new(registry, user_id, state.social.clone());
            let transport = transport::AxumTransport::new(socket);
            if let Err(err) = nagoya_signalr::hub::run_connection(
                transport,
                hub,
                token.id.clone(),
                nagoya_signalr::HubConfig::default(),
                shutdown,
            )
            .await
            {
                debug!(%err, "metadata hub connection ended");
            }
        })
        .into_response()
}

/// `POST /signalr/spectator/negotiate` — issue a connection token for
/// the spectator hub (replay upload subset, v0.4.3).
async fn negotiate_spectator(
    State(state): State<Arc<LazerGatewayState>>,
    Query(query): Query<NegotiateQuery>,
    headers: HeaderMap,
) -> Response {
    let Some(signalr) = state.signalr.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let session = match authenticate_request(&state, &headers, None).await {
        Ok(session) => session,
        Err(response) => return response,
    };
    let user_id = session.user_id;
    let token = signalr
        .negotiate
        .issue(SPECTATOR_HUB_PATH, Some(user_id.get().to_string()));
    let version = query.negotiate_version.unwrap_or(0);
    debug!(%version, user_id = user_id.get(), "signalr negotiate (spectator)");
    (
        StatusCode::OK,
        Json(json!({
            "negotiateVersion": 1,
            "connectionId": token.id,
            "connectionToken": token.id,
            "availableTransports": [
                { "transport": "WebSockets", "transferFormats": ["Text", "Binary"] }
            ],
        })),
    )
        .into_response()
}

/// `GET /signalr/spectator?id=…` — the spectator WebSocket transport
/// (replay upload methods only; live spectating is intentionally out of
/// scope).
async fn spectator_socket(
    State(state): State<Arc<LazerGatewayState>>,
    Query(query): Query<SocketQuery>,
    headers: HeaderMap,
    upgrade: axum::extract::ws::WebSocketUpgrade,
) -> Response {
    let Some(signalr) = state.signalr.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(token_id) = query.id else {
        return (StatusCode::BAD_REQUEST, "missing connection id").into_response();
    };
    let Some(token) = signalr.negotiate.consume(&token_id, SPECTATOR_HUB_PATH) else {
        return (StatusCode::NOT_FOUND, "unknown connection id").into_response();
    };
    let session = match authenticate_request(&state, &headers, query.access_token.as_deref()).await
    {
        Ok(session) => session,
        Err(response) => return response,
    };
    let user_id = session.user_id;
    if token.principal.as_deref() != Some(user_id.get().to_string().as_str()) {
        warn!(
            token_user = ?token.principal,
            socket_user = user_id.get(),
            "signalr socket user does not match the negotiate token"
        );
        return StatusCode::UNAUTHORIZED.into_response();
    }

    let gateway = state.clone();
    let shutdown = signalr.shutdown.subscribe();
    upgrade
        .on_upgrade(move |socket| async move {
            let hub = spectator::SpectatorHub::new(user_id, gateway);
            let transport = transport::AxumTransport::new(socket);
            if let Err(err) = nagoya_signalr::hub::run_connection(
                transport,
                hub,
                token.id.clone(),
                nagoya_signalr::HubConfig::default(),
                shutdown,
            )
            .await
            {
                debug!(%err, "spectator hub connection ended");
            }
        })
        .into_response()
}

/// `POST /signalr/multiplayer/negotiate` — issue a connection token
/// for the multiplayer hub (realtime room contracts, v0.7.0).
async fn negotiate_multiplayer(
    State(state): State<Arc<LazerGatewayState>>,
    Query(query): Query<NegotiateQuery>,
    headers: HeaderMap,
) -> Response {
    let Some(signalr) = state.signalr.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if state.multiplayer.is_none() {
        // Honest 404: the hub requires the shared multiplayer service.
        return StatusCode::NOT_FOUND.into_response();
    }
    let session = match authenticate_request(&state, &headers, None).await {
        Ok(session) => session,
        Err(response) => return response,
    };
    let user_id = session.user_id;
    let token = signalr
        .negotiate
        .issue(MULTIPLAYER_HUB_PATH, Some(user_id.get().to_string()));
    let version = query.negotiate_version.unwrap_or(0);
    debug!(%version, user_id = user_id.get(), "signalr negotiate (multiplayer)");
    (
        StatusCode::OK,
        Json(json!({
            "negotiateVersion": 1,
            "connectionId": token.id,
            "connectionToken": token.id,
            "availableTransports": [
                { "transport": "WebSockets", "transferFormats": ["Text", "Binary"] }
            ],
        })),
    )
        .into_response()
}

/// `GET /signalr/multiplayer?id=…` — the multiplayer WebSocket
/// transport. The hub translates the researched `IMultiplayerServer`
/// contracts onto the shared `MultiplayerService`.
async fn multiplayer_socket(
    State(state): State<Arc<LazerGatewayState>>,
    Query(query): Query<SocketQuery>,
    headers: HeaderMap,
    upgrade: axum::extract::ws::WebSocketUpgrade,
) -> Response {
    let Some(signalr) = state.signalr.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if state.multiplayer.is_none() {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some(token_id) = query.id else {
        return (StatusCode::BAD_REQUEST, "missing connection id").into_response();
    };
    let Some(token) = signalr.negotiate.consume(&token_id, MULTIPLAYER_HUB_PATH) else {
        return (StatusCode::NOT_FOUND, "unknown connection id").into_response();
    };
    let session = match authenticate_request(&state, &headers, query.access_token.as_deref()).await
    {
        Ok(session) => session,
        Err(response) => return response,
    };
    if token.principal.as_deref() != Some(session.user_id.get().to_string().as_str()) {
        warn!(
            token_user = ?token.principal,
            socket_user = session.user_id.get(),
            "signalr socket user does not match the negotiate token"
        );
        return StatusCode::UNAUTHORIZED.into_response();
    }

    let gateway = state.clone();
    let shutdown = signalr.shutdown.subscribe();
    upgrade
        .on_upgrade(move |socket| async move {
            let hub = multiplayer::MultiplayerHub::new(session, gateway);
            let transport = transport::AxumTransport::new(socket);
            if let Err(err) = nagoya_signalr::hub::run_connection(
                transport,
                hub,
                token.id.clone(),
                nagoya_signalr::HubConfig::default(),
                shutdown,
            )
            .await
            {
                debug!(%err, "multiplayer hub connection ended");
            }
        })
        .into_response()
}

async fn unimplemented_hub_negotiate(Path(hub): Path<String>) -> Response {
    debug!(%hub, "negotiate for an unimplemented hub");
    (
        StatusCode::NOT_FOUND,
        Json(json!({ "error": format!("hub '{hub}' is not implemented") })),
    )
        .into_response()
}

async fn unimplemented_hub_socket(Path(hub): Path<String>) -> Response {
    debug!(%hub, "socket for an unimplemented hub");
    (
        StatusCode::NOT_FOUND,
        Json(json!({ "error": format!("hub '{hub}' is not implemented") })),
    )
        .into_response()
}
