//! Miscellaneous lazer API endpoints requested by the actual client.
//!
//! Evidence: ppy/osu @ `88a1332` request classes and response models
//! (pinned reference; see `docs/protocol/lazer.md`), observed failing
//! against Nagoya in `docs/verification/actual-client-report.md`.

use std::sync::Arc;

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use nagoya_domain::ClientKind;
use serde::Serialize;
use serde_json::json;

use crate::oauth::LazerGatewayState;

/// `GET /api/v2/seasonal-backgrounds`.
///
/// Contract (ppy/osu @ `88a1332`):
/// - `GetSeasonalBackgroundsRequest.cs`: `Target => "seasonal-backgrounds"`
///   (requested as `{APIUrl}/api/v2/seasonal-backgrounds`, anonymous —
///   the actual client issues it before login).
/// - `APISeasonalBackgrounds.cs`: JSON names `ends_at` (DateTimeOffset)
///   and `backgrounds` (list of `{ "url" }`).
///
/// Nagoya serves no third-party seasonal background content, so the
/// list is empty; `ends_at` is a fixed far-future timestamp (the empty
/// set never expires within any realistic session).
pub async fn seasonal_backgrounds() -> Response {
    #[derive(Serialize)]
    struct SeasonalBackgrounds {
        ends_at: &'static str,
        backgrounds: [(); 0],
    }

    (
        StatusCode::OK,
        axum::Json(SeasonalBackgrounds {
            ends_at: "2099-12-31T23:59:59+00:00",
            backgrounds: [],
        }),
    )
        .into_response()
}

/// `GET /api/v2/notifications` — the notifications bundle.
///
/// Contract (primary evidence):
/// - ppy/osu @ `88a1332` `GetNotificationsRequest` (`Target =>
///   "notifications"`) + `APINotificationsBundle` (`has_more`,
///   `notifications`, `notification_endpoint`).
/// - ppy/osu-web @ `110e9d0` `NotificationsController@index` (JSON
///   request): additionally emits `unread_count` and sets
///   `Cache-Control: no-store`; requires authentication.
/// - Observed 2026-12-19: the actual lazer client issues
///   `GET /api/v2/notifications` repeatedly after login (404 before
///   this endpoint existed; see
///   `docs/verification/actual-client-report.md`).
///
/// The client uses `notification_endpoint` as the URL of its
/// notifications WebSocket (`WebSocketNotificationsClientConnector`),
/// which carries realtime chat events (`chat.start`,
/// `chat.message.new`). Nagoya has no persistent notification store
/// yet, so the list is empty; the endpoint URL is operator-configured
/// ([`LazerGatewayState::notifications_ws_url`]).
pub async fn notifications(
    State(state): State<Arc<LazerGatewayState>>,
    headers: HeaderMap,
) -> Response {
    if let Err(response) = crate::chat::authenticate(&state, &headers).await {
        return response;
    }

    #[derive(Serialize)]
    struct Bundle {
        has_more: bool,
        notifications: [(); 0],
        unread_count: u64,
        #[serde(skip_serializing_if = "Option::is_none")]
        notification_endpoint: Option<String>,
    }

    let mut response = (
        StatusCode::OK,
        axum::Json(Bundle {
            has_more: false,
            notifications: [],
            unread_count: 0,
            notification_endpoint: state.notifications_ws_url.clone(),
        }),
    )
        .into_response();
    // osu-web sets Cache-Control: no-store on this response.
    response.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-store"),
    );
    response
}

/// `POST /api/v2/chat/ack` — the chat/presence heartbeat.
///
/// Contract (ppy/osu @ `88a1332` `ChatAckRequest` + `ChatAckResponse`,
/// driven by `ChannelManager.SendAck` every 60 s while online):
/// marks the user online (osu-web keeps the user visible for 10 minutes
/// after the last ack) and returns any silences since the given IDs.
///
/// Observed 2026-12-19: the actual lazer client issues
/// `POST /api/v2/chat/ack` after login (404 before this endpoint
/// existed). Nagoya presence is session-based (sign-in at token issue,
/// sign-out at session end), so the ack re-affirms the session's
/// presence record — the same shared `PresenceService` the stable
/// gateway consumes. Silences are not implemented; the response is
/// always an empty list (the client defaults to no silences).
/// Parameters (`since`, `history_since`) are accepted and ignored;
/// the client sends them as multipart form fields when present.
pub async fn chat_ack(State(state): State<Arc<LazerGatewayState>>, headers: HeaderMap) -> Response {
    let session = match crate::chat::authenticate(&state, &headers).await {
        Ok(session) => session,
        Err(response) => return response,
    };

    // Re-affirm presence liveness for this session (idempotent: no
    // duplicate join broadcast for an already-online session).
    if let Ok(Some(user)) = state.accounts.find_user(session.user_id).await {
        state.presence.sign_in(
            session.id,
            &user,
            &ClientKind::Lazer {
                version: state.client_version.clone(),
            },
        );
    }

    (StatusCode::OK, axum::Json(json!({ "silences": [] }))).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::to_bytes;

    #[tokio::test]
    async fn seasonal_backgrounds_matches_client_contract() {
        let response = seasonal_backgrounds().await;
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = to_bytes(response.into_body(), 4096).await.expect("body");
        let parsed: serde_json::Value = serde_json::from_slice(&bytes).expect("valid json");
        // ppy/osu APISeasonalBackgrounds JSON names.
        assert!(parsed["ends_at"].is_string());
        assert_eq!(parsed["backgrounds"].as_array().map(Vec::len), Some(0));
        // ends_at must parse as a DateTimeOffset for Newtonsoft.Json.
        let ends_at = parsed["ends_at"].as_str().expect("ends_at string");
        assert!(ends_at.contains('T') && ends_at.contains("+00:00"));
    }
}
