//! First-party web platform endpoints (v0.8.0).
//!
//! These endpoints serve the Nagoya web frontend and operators. Unlike
//! the client-compatibility routes, they are **Nagoya-defined
//! contracts** (osu-web has no equivalent for several of them); they
//! are documented in `docs/protocol/lazer.md` and in the OpenAPI
//! document served at `GET /api/v2/openapi.json`.
//!
//! Conventions for this module (the Phase 2 web API foundation):
//! - Typed JSON request/response models.
//! - Consistent error shape: `{"error": "<message>"}` with an
//!   appropriate 4xx/5xx status.
//! - Bounded inputs and rate limiting on write operations.
//! - No private user data or credentials in any response.

use std::sync::Arc;

use axum::extract::{FromRequest, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use nagoya_core::RegisterError;
use nagoya_domain::CredentialKind;
use serde::Deserialize;
use serde_json::json;

use crate::oauth::LazerGatewayState;

/// `GET /api/v2/status` — public server status (v0.8.0).
///
/// Nagoya-defined contract for the web platform's status page and
/// monitoring: server version, current online player count (shared
/// presence across both gateways), process uptime, storage backend
/// label (when configured) and server time. No authentication required;
/// no private data is exposed.
pub async fn status(State(state): State<Arc<LazerGatewayState>>) -> Response {
    let now = nagoya_domain::Timestamp::now();
    let mut body = json!({
        "version": env!("CARGO_PKG_VERSION"),
        "online_users": state.presence.online_count(),
        "uptime_seconds": state.started_at.elapsed().as_secs(),
        "time": format!("{}Z", crate::me::unix_to_iso(now.unix())),
    });
    if let Some(kind) = &state.storage_kind {
        body["storage"] = json!(kind);
    }
    (StatusCode::OK, axum::Json(body)).into_response()
}

/// Registration request body (`POST /api/v2/users`).
#[derive(Debug, Deserialize)]
pub struct RegisterRequest {
    /// Desired username (validated by the domain: 2–32 chars,
    /// restricted charset).
    username: String,
    /// Raw password. Accounts created here use
    /// [`CredentialKind::RawPassword`] (ADR-0005): they can log in via
    /// the web platform and the lazer OAuth password grant. Stable
    /// client login requires an operator-provisioned stable-MD5
    /// account (`nagoya create-user --kind stable-md5-hex`); credential
    /// kinds are deliberately never unified.
    password: String,
}

/// Minimum password length for self-service registration (v0.8.0
/// policy; operator-provisioned accounts are not restricted by this).
const MIN_PASSWORD_LEN: usize = 8;

/// `POST /api/v2/users` — public account registration (v0.8.0).
///
/// Nagoya-defined contract for the web platform (osu-web registers
/// through its web session flow, not API v2). Responses:
/// - `201` `{"id": …, "username": …}` on success.
/// - `400` malformed JSON body; `422` validation failure;
///   `409` duplicate username; `403` registration disabled;
///   `429` rate limited (per client IP, bounded bucket map).
///
/// The endpoint never reveals credential material and applies the
/// shared account service validation (username charset/length,
/// Argon2id hashing, duplicate detection).
pub async fn register(
    State(state): State<Arc<LazerGatewayState>>,
    request: axum::extract::Request,
) -> Response {
    if !state.registration_enabled {
        return error_response(
            StatusCode::FORBIDDEN,
            "registration is disabled on this server",
        );
    }

    // Rate limit per client IP before any validation or hashing work.
    let client_ip = crate::client_ip(
        request.headers(),
        crate::connect_info_addr(request.extensions()),
        &state.trusted_proxies,
    );
    let decision = state.registration_limiter.check(&client_ip);
    if !decision.allowed {
        return error_response(
            StatusCode::TOO_MANY_REQUESTS,
            "too many registration attempts; retry later",
        );
    }

    let body = match axum::Json::<RegisterRequest>::from_request(request, &state).await {
        Ok(axum::Json(body)) => body,
        Err(_) => {
            return error_response(
                StatusCode::BAD_REQUEST,
                "expected a JSON body with username and password",
            )
        }
    };

    let username = body.username.trim();
    if username.is_empty() {
        return error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "username must not be empty",
        );
    }
    if body.password.chars().count() < MIN_PASSWORD_LEN {
        return error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            &format!("password must be at least {MIN_PASSWORD_LEN} characters"),
        );
    }

    match state
        .accounts
        .register(username, &body.password, CredentialKind::RawPassword)
        .await
    {
        Ok(user) => (
            StatusCode::CREATED,
            axum::Json(json!({
                "id": user.id.get(),
                "username": user.username.as_str(),
            })),
        )
            .into_response(),
        Err(RegisterError::DuplicateUsername) => {
            error_response(StatusCode::CONFLICT, "username is already taken")
        }
        Err(RegisterError::InvalidUsername(err)) => error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            &format!("invalid username: {err}"),
        ),
        Err(RegisterError::InvalidCredential(err)) => error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            &format!("invalid password: {err}"),
        ),
        Err(err) => {
            tracing::warn!(%err, "registration failed");
            error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "registration failed; contact the operator",
            )
        }
    }
}

/// The consistent error shape for this module.
fn error_response(status: StatusCode, message: &str) -> Response {
    (status, axum::Json(json!({ "error": message }))).into_response()
}
