//! # nagoya-lazer-gateway
//!
//! The osu!lazer gateway foundation (milestone 4). Lazer does **not** use
//! the legacy Bancho wire protocol; it uses OAuth2 + REST API v2 + SignalR
//! hubs (primary evidence: ppy/osu @ `88a1332`, ppy/osu-web @ `110e9d0`,
//! ppy/osu-server-spectator @ `69129dd`; see `docs/protocol/lazer.md`).
//!
//! Implemented subset (integration-tested with a synthetic client):
//!
//! - `POST /oauth/token` — OAuth2 password grant and refresh token grant,
//!   form-encoded parameters and JSON responses matching the client
//!   contract in ppy/osu `osu.Game/Online/API/OAuth.cs`.
//! - `GET /api/v2/me/{ruleset?}` — bearer-token authenticated identity
//!   endpoint returning the APIMe field subset Nagoya can honor.
//!
//! Not implemented in v0.1.0 (documented in `docs/compatibility.md`):
//! the remaining API v2 surface, SignalR hubs (`/spectator`,
//! `/multiplayer`, `/metadata`, `/referee`), score submission, and client
//! version checks. Nagoya accepts any `client_id`/`client_secret` — it
//! does not validate ppy's official client credentials (see
//! `docs/security.md`).
//!
//! Both gateways share the same core services: accounts, sessions and
//! presence are common infrastructure (project requirements §8, §13).

mod me;
mod oauth;

pub use oauth::LazerGatewayState;

use std::sync::Arc;

use axum::routing::{get, post};
use axum::Router;

/// Build the lazer gateway router.
pub fn router(state: Arc<LazerGatewayState>) -> Router {
    Router::new()
        .route("/oauth/token", post(oauth::token_endpoint))
        .route("/api/v2/me", get(me::me_endpoint))
        .route("/api/v2/me/{*ruleset}", get(me::me_endpoint))
        .with_state(state)
}
