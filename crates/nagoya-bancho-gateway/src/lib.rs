//! # nagoya-bancho-gateway
//!
//! The osu!stable gateway: implements the verified Bancho **HTTP
//! transport** (ADR-0004) and translates packet traffic into `nagoya-core`
//! operations. All business logic lives in the core; this crate only
//! translates between the Bancho wire format and domain commands/events.
//!
//! Verified behavior (community-verified evidence, bancho.py @ `f10c03a3`,
//! see `docs/protocol/login.md` and `docs/protocol/session.md`):
//!
//! - `POST /` without an `osu-token` header performs a login; the response
//!   carries a `cho-token` header with the session token.
//! - `POST /` with `osu-token` processes a body of concatenated framed
//!   packets and responds with the packets queued for the session.
//! - Unknown/expired tokens receive a notification + restart packet pair.
//!
//! Not implemented in v0.1.0 (tracked in `docs/compatibility.md`): chat
//! message delivery, friend list persistence, multiplayer, spectator, and
//! the raw TCP transport.

mod handler;
mod login;
mod translate;
mod web;

pub use handler::{BanchoGatewayConfig, BanchoGatewayState};
pub use login::{LoginBody, LoginBodyError, OsuClientVersion, OsuStream};

use std::sync::Arc;

use axum::routing::{get, post};
use axum::Router;

/// Build the gateway router (`POST /` plus the osu!stable web endpoints
/// the actual client requests on startup; see `web` module docs).
pub fn router(state: Arc<BanchoGatewayState>) -> Router {
    Router::new()
        .route("/", post(handler::handle_bancho_request))
        .route("/menu-content.json", get(web::menu_content))
        .route("/web/osu-getseasonal.php", get(web::seasonal_backgrounds))
        .route("/web/osu-title-image.php", get(web::title_image))
        .with_state(state)
}
