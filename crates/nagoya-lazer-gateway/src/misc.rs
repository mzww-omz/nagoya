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

/// Map a social service error to an honest HTTP response for the
/// notification endpoints: unknown users — including restricted ones,
/// which ADR-0008 treats as nonexistent — are 404; storage and other
/// internal failures are 500 with an error body. Storage failures must
/// never surface as a successful empty result (fake success).
fn notification_error_response(err: &nagoya_social::SocialError) -> Response {
    let (status, message) = match err {
        nagoya_social::SocialError::NotFound => (StatusCode::NOT_FOUND, "not found"),
        _ => (
            StatusCode::INTERNAL_SERVER_ERROR,
            "notification storage failed",
        ),
    };
    (status, axum::Json(json!({ "error": message }))).into_response()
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
/// `chat.message.new`). Since v0.6.0 the bundle carries the user's
/// persistent notifications from the shared social service (unread
/// count included); the endpoint URL is operator-configured
/// ([`LazerGatewayState::notifications_ws_url`]).
///
/// Notification JSON contract: ppy/osu @ `88a1332` `APINotification`
/// (`id`, `name`, `created_at`, `object_type`, `object_id` — a
/// **string** in the client model, `source_user_id`, `is_read`,
/// `details` — a JSON object) and `APINotificationsBundle`
/// (`has_more`, `notifications`, `notification_endpoint`).
///
/// The bundle page is 50 notifications; one extra row is requested so
/// `has_more` reflects whether older notifications exist. Storage
/// failures return an honest error response, never an empty success.
pub async fn notifications(
    State(state): State<Arc<LazerGatewayState>>,
    headers: HeaderMap,
) -> Response {
    let session = match crate::chat::authenticate(&state, &headers).await {
        Ok(s) => s,
        Err(r) => return r,
    };

    #[derive(Serialize)]
    struct NotificationJson {
        id: u64,
        name: String,
        created_at: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        object_type: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        object_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        source_user_id: Option<i32>,
        is_read: bool,
        details: serde_json::Value,
    }

    #[derive(Serialize)]
    struct Bundle {
        has_more: bool,
        notifications: Vec<NotificationJson>,
        unread_count: u64,
        #[serde(skip_serializing_if = "Option::is_none")]
        notification_endpoint: Option<String>,
    }

    // The bundle page size; one extra row is fetched to compute
    // `has_more` honestly (the service caps lists at 100, so the
    // extra row always fits within the cap).
    const PAGE_SIZE: u32 = 50;

    let (list, unread_count, has_more) = match &state.social {
        Some(social) => {
            let list = match social
                .list_notifications(session.user_id, PAGE_SIZE + 1, false)
                .await
            {
                Ok(list) => list,
                Err(err) => return notification_error_response(&err),
            };
            let unread = match social.unread_notification_count(session.user_id).await {
                Ok(count) => count,
                Err(err) => return notification_error_response(&err),
            };
            let has_more = list.len() > PAGE_SIZE as usize;
            (list, unread, has_more)
        }
        None => (Vec::new(), 0, false),
    };

    let notifications = list
        .into_iter()
        .take(PAGE_SIZE as usize)
        .map(|n| NotificationJson {
            id: n.id.0,
            name: n.name,
            created_at: format!("{}+00:00", crate::me::unix_to_iso(n.created_at.unix())),
            object_type: n.object_type,
            // The client model types object_id as string.
            object_id: n.object_id.map(|id| id.to_string()),
            source_user_id: n.source_user_id.map(|u| u.get()),
            is_read: n.is_read,
            // details is a JSON object in the client model. Creation
            // validates the stored text is a JSON object; the fallback
            // only covers rows written before that validation existed.
            details: serde_json::from_str(&n.details).unwrap_or_else(|_| serde_json::json!({})),
        })
        .collect();

    let mut response = (
        StatusCode::OK,
        axum::Json(Bundle {
            has_more,
            notifications,
            unread_count,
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

/// `POST /api/v2/notifications/mark-read` — notification
/// acknowledgment (v0.6.0).
///
/// Contract: ppy/osu-web @ `110e9d0`
/// `NotificationsController@markRead` (`Route::post('notifications/mark-read')`),
/// which accepts notification IDs (or identity fields) and returns
/// 204. Nagoya accepts a JSON body `{"ids": [...]}`; an absent or
/// empty `ids` list acknowledges all of the user's notifications.
/// A malformed JSON body is rejected with 400 and an `{"error": ...}`
/// body — it must never fall back to "acknowledge all", which would
/// mark every notification read on a client bug or truncated request.
/// Only the authenticated user's own notifications are affected.
pub async fn mark_notifications_read(
    State(state): State<Arc<LazerGatewayState>>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    let session = match crate::chat::authenticate(&state, &headers).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    let Some(social) = &state.social else {
        return StatusCode::NOT_FOUND.into_response();
    };

    #[derive(serde::Deserialize, Default)]
    struct MarkRead {
        #[serde(default)]
        ids: Vec<u64>,
    }

    let parsed: MarkRead = if body.is_empty() {
        MarkRead::default()
    } else {
        match serde_json::from_slice(&body) {
            Ok(parsed) => parsed,
            Err(_) => {
                return (
                    StatusCode::BAD_REQUEST,
                    axum::Json(json!({ "error": "malformed mark-read request body" })),
                )
                    .into_response();
            }
        }
    };

    let result = if parsed.ids.is_empty() {
        social.mark_all_notifications_read(session.user_id).await
    } else {
        let ids: Vec<nagoya_social::NotificationId> = parsed
            .ids
            .into_iter()
            .map(nagoya_social::NotificationId)
            .collect();
        social.mark_notifications_read(session.user_id, &ids).await
    };
    match result {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(err) => notification_error_response(&err),
    }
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

/// `GET /api/v2/news` — the news listing.
///
/// Contract (ppy/osu @ `88a1332`):
/// - `GetNewsRequest.cs`: `Target => "news"`, optional `year` query
///   parameter and cursor pagination (`cursor[...]` pairs).
/// - `GetNewsResponse.cs`: `news_posts` (list of `APINewsPost`),
///   `news_sidebar` (`APINewsSidebar`: `current_year`, `news_posts`,
///   `years`) and an optional `cursor`.
///
/// Observed 2026-12-20: opening the News overlay issued this request
/// and the 404 surfaced in the client as "An unobserved error has
/// occurred" (docs/verification/actual-client-report.md). Nagoya has
/// no news publishing system, so the honest response is an empty
/// listing — no posts, no years, no cursor. The pinned client renders
/// that without error (NewsSidebar returns early on empty post lists,
/// ArticleListing hides "show more" when the cursor is null).
/// Like osu-web, the endpoint is public (no authentication required);
/// the `year` parameter is accepted and ignored (there are no posts
/// in any year).
pub async fn news() -> Response {
    #[derive(Serialize)]
    struct Sidebar {
        current_year: i64,
        news_posts: [(); 0],
        years: [i64; 0],
    }

    #[derive(Serialize)]
    struct NewsResponse {
        news_posts: [(); 0],
        news_sidebar: Sidebar,
        cursor: Option<serde_json::Value>,
    }

    (
        StatusCode::OK,
        axum::Json(NewsResponse {
            news_posts: [],
            news_sidebar: Sidebar {
                current_year: nagoya_domain::Timestamp::now().year(),
                news_posts: [],
                years: [],
            },
            cursor: None,
        }),
    )
        .into_response()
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

    #[tokio::test]
    async fn news_matches_client_contract() {
        let response = news().await;
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = to_bytes(response.into_body(), 4096).await.expect("body");
        let parsed: serde_json::Value = serde_json::from_slice(&bytes).expect("valid json");
        // ppy/osu GetNewsResponse JSON names.
        assert_eq!(parsed["news_posts"].as_array().map(Vec::len), Some(0));
        let sidebar = &parsed["news_sidebar"];
        assert!(sidebar["current_year"].as_i64().unwrap() >= 2026);
        assert_eq!(sidebar["news_posts"].as_array().map(Vec::len), Some(0));
        assert_eq!(sidebar["years"].as_array().map(Vec::len), Some(0));
        // A null cursor tells the client no more pages exist.
        assert!(parsed["cursor"].is_null());
    }
}
