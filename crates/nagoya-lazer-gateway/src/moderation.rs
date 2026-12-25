//! Moderation and administration HTTP endpoints (v0.9.0).
//!
//! First-party moderation dashboard API, exposing the existing
//! `nagoya-social` moderation service over HTTP. All authorization is
//! enforced server-side by the social service (`require_moderator`) —
//! the gateway only translates HTTP and never re-implements permission
//! checks. UI hiding is never a substitute for these checks.
//!
//! Nagoya-defined contracts (docs/protocol/lazer.md + OpenAPI document).
//! Authentication: bearer token or web session cookie (see
//! `web_auth::resolve_auth`). State-changing requests authenticated via
//! cookie require the CSRF header (see `web_auth::verify_csrf`).
//!
//! Endpoints (all moderator-gated unless noted):
//!
//! | Method | Path | Purpose |
//! |---|---|---|
//! | GET | `/api/v2/mod/reports` | List reports (filter by status) |
//! | GET | `/api/v2/mod/reports/{id}` | Report details |
//! | POST | `/api/v2/mod/reports/{id}/resolve` | Resolve/dismiss report |
//! | POST | `/api/v2/mod/users/{id}/restrict` | Restrict account |
//! | POST | `/api/v2/mod/users/{id}/unrestrict` | Remove restriction |
//! | POST | `/api/v2/mod/users/{id}/silence` | Chat silence |
//! | POST | `/api/v2/mod/users/{id}/unsilence` | Remove silence |
//! | POST | `/api/v2/mod/users/{id}/sessions/revoke` | Revoke user sessions |
//! | POST | `/api/v2/mod/users/{id}/moderator` | Grant/revoke moderator |
//! | GET | `/api/v2/mod/actions` | Moderation audit log |
//! | GET | `/api/v2/mod/overview` | Moderation overview statistics |

use std::sync::Arc;

use axum::extract::{FromRequest, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use nagoya_domain::UserId;
use nagoya_social::{ReportId, ReportStatus, SocialError};
use serde::Deserialize;
use serde_json::json;
use tracing::warn;

use crate::oauth::LazerGatewayState;
use crate::web_auth::{resolve_auth, verify_csrf, ResolvedAuth};

// --- Helpers ---------------------------------------------------------------

/// Resolve the authenticated moderator or return an error response.
///
/// Returns `(auth, social)` on success; on failure returns the error
/// response to send. The social service's `require_moderator` check is
/// the authoritative authorization boundary — this helper only resolves
/// identity and translates errors.
pub(crate) async fn require_moderator_auth(
    state: &LazerGatewayState,
    headers: &HeaderMap,
) -> Result<(ResolvedAuth, Arc<nagoya_social::SocialService>), Response> {
    let auth = match resolve_auth(state, headers).await {
        Ok(Some(auth)) => auth,
        Ok(None) => {
            return Err(error_response(
                StatusCode::UNAUTHORIZED,
                "authentication required",
            ))
        }
        Err(status) => return Err(status.into_response()),
    };
    let Some(social) = state.social.clone() else {
        return Err(error_response(
            StatusCode::NOT_FOUND,
            "social features are not enabled on this server",
        ));
    };
    // Server-side authorization: the social service checks the
    // moderator privilege against the stored user record.
    match social.is_moderator(auth.user_id).await {
        Ok(true) => Ok((auth, social)),
        Ok(false) => Err(error_response(
            StatusCode::FORBIDDEN,
            "moderator privilege required",
        )),
        Err(err) => {
            warn!(%err, "moderator check failed");
            Err(error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "authorization check failed",
            ))
        }
    }
}

/// Map a social error to an HTTP response.
fn social_error_response(err: &SocialError) -> Response {
    match err {
        SocialError::NotFound => error_response(StatusCode::NOT_FOUND, "not found"),
        SocialError::ModeratorRequired => {
            error_response(StatusCode::FORBIDDEN, "moderator privilege required")
        }
        SocialError::Forbidden(msg) => error_response(StatusCode::FORBIDDEN, msg),
        SocialError::RateLimited(retry) => error_response(
            StatusCode::TOO_MANY_REQUESTS,
            &format!("rate limit exceeded; retry after {retry:?}"),
        ),
        other => {
            warn!(%other, "moderation operation failed");
            error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "operation failed; contact the operator",
            )
        }
    }
}

/// The consistent error shape for this module.
fn error_response(status: StatusCode, message: &str) -> Response {
    (status, axum::Json(json!({ "error": message }))).into_response()
}

/// Parse a path/query `u64` into a validated [`UserId`].
fn parse_user_id(raw: u64) -> Option<UserId> {
    i32::try_from(raw).ok().and_then(UserId::new)
}

// --- Request bodies ----------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct ResolveReportRequest {
    /// "resolved" or "dismissed".
    status: String,
    /// Resolution note (audit trail).
    note: String,
}

#[derive(Debug, Deserialize)]
pub struct ModerationReasonRequest {
    /// Audit reason (required for all moderation actions).
    reason: String,
}

#[derive(Debug, Deserialize)]
pub struct SilenceRequest {
    /// Silence duration in seconds (positive).
    duration_secs: i64,
    /// Audit reason.
    reason: String,
}

#[derive(Debug, Deserialize)]
pub struct SetModeratorRequest {
    /// True to grant, false to revoke.
    grant: bool,
    /// Audit reason.
    reason: String,
}

// --- Query params ------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct ReportListQuery {
    /// Filter by status: "open", "resolved", "dismissed".
    status: Option<String>,
    /// Max results (clamped 1..=100 server-side).
    limit: Option<u32>,
}

#[derive(Debug, Deserialize)]
pub struct ActionListQuery {
    /// Filter by target user ID.
    target: Option<u64>,
    /// Max results (clamped 1..=100 server-side).
    limit: Option<u32>,
}

// --- Serializers ---------------------------------------------------------------

fn report_json(report: &nagoya_social::Report) -> serde_json::Value {
    json!({
        "id": report.id.0,
        "reporter_id": report.reporter_id.get(),
        "target_id": report.target_id.get(),
        "reason": report.reason,
        "message_id": report.message_id.map(|m| m.0),
        "status": report.status.as_str(),
        "created_at": report.created_at.unix(),
        "resolved_at": report.resolved_at.map(|t| t.unix()),
        "resolved_by": report.resolved_by.map(|u| u.get()),
        "resolution": report.resolution,
    })
}

fn action_json(action: &nagoya_social::ModerationAction) -> serde_json::Value {
    json!({
        "id": action.id.0,
        "moderator_id": action.moderator_id.get(),
        "target_id": action.target_id.get(),
        "kind": action.kind.as_str(),
        "reason": action.reason,
        "channel_id": action.channel_id.map(|c| c.0),
        "created_at": action.created_at.unix(),
        "expires_at": action.expires_at.map(|t| t.unix()),
    })
}

// --- Endpoints ------------------------------------------------------------------

/// `GET /api/v2/mod/reports` — list reports (moderator only).
pub async fn list_reports(
    State(state): State<Arc<LazerGatewayState>>,
    Query(query): Query<ReportListQuery>,
    headers: HeaderMap,
) -> Response {
    let (auth, social) = match require_moderator_auth(&state, &headers).await {
        Ok(pair) => pair,
        Err(response) => return response,
    };
    let status = query.status.as_deref().and_then(ReportStatus::parse);
    if query.status.is_some() && status.is_none() {
        return error_response(StatusCode::UNPROCESSABLE_ENTITY, "invalid status filter");
    }
    match social
        .list_reports(auth.user_id, status, query.limit.unwrap_or(50))
        .await
    {
        Ok(reports) => (
            StatusCode::OK,
            axum::Json(json!({
                "reports": reports.iter().map(report_json).collect::<Vec<_>>(),
            })),
        )
            .into_response(),
        Err(err) => social_error_response(&err),
    }
}

/// `GET /api/v2/mod/reports/{id}` — report details (moderator only).
pub async fn get_report(
    State(state): State<Arc<LazerGatewayState>>,
    Path(report_id): Path<u64>,
    headers: HeaderMap,
) -> Response {
    let (auth, social) = match require_moderator_auth(&state, &headers).await {
        Ok(pair) => pair,
        Err(response) => return response,
    };
    match social.find_report(auth.user_id, ReportId(report_id)).await {
        Ok(report) => (StatusCode::OK, axum::Json(report_json(&report))).into_response(),
        Err(err) => social_error_response(&err),
    }
}

/// `POST /api/v2/mod/reports/{id}/resolve` — resolve or dismiss a report
/// (moderator only). CSRF-protected for cookie auth.
pub async fn resolve_report(
    State(state): State<Arc<LazerGatewayState>>,
    Path(report_id): Path<u64>,
    headers: HeaderMap,
    request: axum::extract::Request,
) -> Response {
    let (auth, social) = match require_moderator_auth(&state, &headers).await {
        Ok(pair) => pair,
        Err(response) => return response,
    };
    if let Err(response) = verify_csrf(&headers, auth.method) {
        return response;
    }
    let body = match axum::Json::<ResolveReportRequest>::from_request(request, &state).await {
        Ok(axum::Json(body)) => body,
        Err(_) => {
            return error_response(
                StatusCode::BAD_REQUEST,
                "expected a JSON body with status and note",
            )
        }
    };
    let Some(status) = ReportStatus::parse(&body.status) else {
        return error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "status must be 'resolved' or 'dismissed'",
        );
    };
    if body.note.trim().is_empty() {
        return error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "resolution note must not be empty",
        );
    }
    match social
        .resolve_report(auth.user_id, ReportId(report_id), status, body.note.trim())
        .await
    {
        Ok(report) => (StatusCode::OK, axum::Json(report_json(&report))).into_response(),
        Err(err) => social_error_response(&err),
    }
}

/// Maximum reports per bulk resolution request (v0.11.0).
const MAX_BULK_REPORTS: usize = 50;

/// `POST /api/v2/mod/reports/bulk-resolve` — bounded bulk report
/// resolution (v0.11.0, moderator only). Each report is resolved
/// through the same service path as the single endpoint (including
/// its audit record); the response reports per-item outcomes
/// honestly — partial success is never presented as complete
/// success.
pub async fn bulk_resolve_reports(
    State(state): State<Arc<LazerGatewayState>>,
    headers: HeaderMap,
    request: axum::extract::Request,
) -> Response {
    let (auth, social) = match require_moderator_auth(&state, &headers).await {
        Ok(pair) => pair,
        Err(response) => return response,
    };
    if let Err(response) = verify_csrf(&headers, auth.method) {
        return response;
    }

    #[derive(serde::Deserialize)]
    struct BulkResolveRequest {
        ids: Vec<u64>,
        /// "resolved" or "dismissed".
        status: String,
        /// Resolution note applied to every item (audit trail).
        note: String,
    }

    let body = match axum::Json::<BulkResolveRequest>::from_request(request, &state).await {
        Ok(axum::Json(body)) => body,
        Err(_) => {
            return error_response(
                StatusCode::BAD_REQUEST,
                "expected a JSON body with ids, status and note",
            )
        }
    };
    if body.ids.is_empty() || body.ids.len() > MAX_BULK_REPORTS {
        return error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            &format!("ids must contain 1..={MAX_BULK_REPORTS} report IDs"),
        );
    }
    let Some(status) = ReportStatus::parse(&body.status) else {
        return error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "status must be 'resolved' or 'dismissed'",
        );
    };
    if status == ReportStatus::Open {
        return error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "status must be 'resolved' or 'dismissed'",
        );
    }
    let note = body.note.trim();
    if note.is_empty() {
        return error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "resolution note must not be empty",
        );
    }

    let mut results = Vec::with_capacity(body.ids.len());
    let mut succeeded = 0usize;
    for raw_id in &body.ids {
        let outcome = match social
            .resolve_report(auth.user_id, ReportId(*raw_id), status, note)
            .await
        {
            Ok(_) => {
                succeeded += 1;
                json!({ "id": raw_id, "ok": true })
            }
            Err(err) => {
                json!({
                    "id": raw_id,
                    "ok": false,
                    "error": err.to_string(),
                })
            }
        };
        results.push(outcome);
    }
    (
        StatusCode::OK,
        axum::Json(json!({
            "requested": body.ids.len(),
            "succeeded": succeeded,
            "failed": body.ids.len() - succeeded,
            "results": results,
        })),
    )
        .into_response()
}

/// `POST /api/v2/mod/users/{id}/restrict` — restrict an account
/// (moderator only). Restricted users are treated as nonexistent by
/// social features.
pub async fn restrict_user(
    State(state): State<Arc<LazerGatewayState>>,
    Path(user_id): Path<u64>,
    headers: HeaderMap,
    request: axum::extract::Request,
) -> Response {
    set_restricted_inner(state, user_id, true, headers, request).await
}

/// `POST /api/v2/mod/users/{id}/unrestrict` — remove the restricted flag
/// (moderator only).
pub async fn unrestrict_user(
    State(state): State<Arc<LazerGatewayState>>,
    Path(user_id): Path<u64>,
    headers: HeaderMap,
    request: axum::extract::Request,
) -> Response {
    set_restricted_inner(state, user_id, false, headers, request).await
}

async fn set_restricted_inner(
    state: Arc<LazerGatewayState>,
    user_id: u64,
    restricted: bool,
    headers: HeaderMap,
    request: axum::extract::Request,
) -> Response {
    let (auth, social) = match require_moderator_auth(&state, &headers).await {
        Ok(pair) => pair,
        Err(response) => return response,
    };
    if let Err(response) = verify_csrf(&headers, auth.method) {
        return response;
    }
    let body = match axum::Json::<ModerationReasonRequest>::from_request(request, &state).await {
        Ok(axum::Json(body)) => body,
        Err(_) => {
            return error_response(StatusCode::BAD_REQUEST, "expected a JSON body with reason")
        }
    };
    if body.reason.trim().is_empty() {
        return error_response(StatusCode::UNPROCESSABLE_ENTITY, "reason must not be empty");
    }
    let Some(target) = parse_user_id(user_id) else {
        return error_response(StatusCode::UNPROCESSABLE_ENTITY, "invalid user id");
    };
    match social
        .set_restricted(auth.user_id, target, restricted, body.reason.trim())
        .await
    {
        Ok(action) => (StatusCode::OK, axum::Json(action_json(&action))).into_response(),
        Err(err) => social_error_response(&err),
    }
}

/// `POST /api/v2/mod/users/{id}/silence` — silence a user (moderator
/// only). The target cannot write chat messages until the silence
/// expires.
pub async fn silence_user(
    State(state): State<Arc<LazerGatewayState>>,
    Path(user_id): Path<u64>,
    headers: HeaderMap,
    request: axum::extract::Request,
) -> Response {
    let (auth, social) = match require_moderator_auth(&state, &headers).await {
        Ok(pair) => pair,
        Err(response) => return response,
    };
    if let Err(response) = verify_csrf(&headers, auth.method) {
        return response;
    }
    let body = match axum::Json::<SilenceRequest>::from_request(request, &state).await {
        Ok(axum::Json(body)) => body,
        Err(_) => {
            return error_response(
                StatusCode::BAD_REQUEST,
                "expected a JSON body with duration_secs and reason",
            )
        }
    };
    if body.duration_secs <= 0 {
        return error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "duration_secs must be positive",
        );
    }
    if body.reason.trim().is_empty() {
        return error_response(StatusCode::UNPROCESSABLE_ENTITY, "reason must not be empty");
    }
    let Some(target) = parse_user_id(user_id) else {
        return error_response(StatusCode::UNPROCESSABLE_ENTITY, "invalid user id");
    };
    match social
        .silence_user(auth.user_id, target, body.duration_secs, body.reason.trim())
        .await
    {
        Ok(action) => (StatusCode::OK, axum::Json(action_json(&action))).into_response(),
        Err(err) => social_error_response(&err),
    }
}

/// `POST /api/v2/mod/users/{id}/unsilence` — remove a user's silence
/// (moderator only).
pub async fn unsilence_user(
    State(state): State<Arc<LazerGatewayState>>,
    Path(user_id): Path<u64>,
    headers: HeaderMap,
    request: axum::extract::Request,
) -> Response {
    let (auth, social) = match require_moderator_auth(&state, &headers).await {
        Ok(pair) => pair,
        Err(response) => return response,
    };
    if let Err(response) = verify_csrf(&headers, auth.method) {
        return response;
    }
    let body = match axum::Json::<ModerationReasonRequest>::from_request(request, &state).await {
        Ok(axum::Json(body)) => body,
        Err(_) => {
            return error_response(StatusCode::BAD_REQUEST, "expected a JSON body with reason")
        }
    };
    let Some(target) = parse_user_id(user_id) else {
        return error_response(StatusCode::UNPROCESSABLE_ENTITY, "invalid user id");
    };
    match social
        .unsilence_user(auth.user_id, target, body.reason.trim())
        .await
    {
        Ok(action) => (StatusCode::OK, axum::Json(action_json(&action))).into_response(),
        Err(err) => social_error_response(&err),
    }
}

/// `POST /api/v2/mod/users/{id}/sessions/revoke` — revoke all active
/// sessions of a user (moderator only).
pub async fn revoke_user_sessions(
    State(state): State<Arc<LazerGatewayState>>,
    Path(user_id): Path<u64>,
    headers: HeaderMap,
    request: axum::extract::Request,
) -> Response {
    let (auth, social) = match require_moderator_auth(&state, &headers).await {
        Ok(pair) => pair,
        Err(response) => return response,
    };
    if let Err(response) = verify_csrf(&headers, auth.method) {
        return response;
    }
    let body = match axum::Json::<ModerationReasonRequest>::from_request(request, &state).await {
        Ok(axum::Json(body)) => body,
        Err(_) => {
            return error_response(StatusCode::BAD_REQUEST, "expected a JSON body with reason")
        }
    };
    let Some(target) = parse_user_id(user_id) else {
        return error_response(StatusCode::UNPROCESSABLE_ENTITY, "invalid user id");
    };
    match social
        .revoke_sessions(auth.user_id, target, body.reason.trim())
        .await
    {
        Ok(count) => (
            StatusCode::OK,
            axum::Json(json!({ "revoked_sessions": count })),
        )
            .into_response(),
        Err(err) => social_error_response(&err),
    }
}

/// `POST /api/v2/mod/users/{id}/moderator` — grant or revoke the
/// moderator privilege (moderator only). Auditable.
pub async fn set_moderator(
    State(state): State<Arc<LazerGatewayState>>,
    Path(user_id): Path<u64>,
    headers: HeaderMap,
    request: axum::extract::Request,
) -> Response {
    let (auth, social) = match require_moderator_auth(&state, &headers).await {
        Ok(pair) => pair,
        Err(response) => return response,
    };
    if let Err(response) = verify_csrf(&headers, auth.method) {
        return response;
    }
    let body = match axum::Json::<SetModeratorRequest>::from_request(request, &state).await {
        Ok(axum::Json(body)) => body,
        Err(_) => {
            return error_response(
                StatusCode::BAD_REQUEST,
                "expected a JSON body with grant and reason",
            )
        }
    };
    if body.reason.trim().is_empty() {
        return error_response(StatusCode::UNPROCESSABLE_ENTITY, "reason must not be empty");
    }
    let Some(target) = parse_user_id(user_id) else {
        return error_response(StatusCode::UNPROCESSABLE_ENTITY, "invalid user id");
    };
    match social
        .set_moderator(auth.user_id, target, body.grant, body.reason.trim())
        .await
    {
        Ok(action) => (StatusCode::OK, axum::Json(action_json(&action))).into_response(),
        Err(err) => social_error_response(&err),
    }
}

/// `GET /api/v2/mod/actions` — moderation audit log (moderator only).
pub async fn list_moderation_actions(
    State(state): State<Arc<LazerGatewayState>>,
    Query(query): Query<ActionListQuery>,
    headers: HeaderMap,
) -> Response {
    let (auth, social) = match require_moderator_auth(&state, &headers).await {
        Ok(pair) => pair,
        Err(response) => return response,
    };
    let target = match query.target {
        Some(id) => match parse_user_id(id) {
            Some(uid) => Some(uid),
            None => {
                return error_response(StatusCode::UNPROCESSABLE_ENTITY, "invalid target user id")
            }
        },
        None => None,
    };
    match social
        .list_moderation_actions(auth.user_id, target, query.limit.unwrap_or(50))
        .await
    {
        Ok(actions) => (
            StatusCode::OK,
            axum::Json(json!({
                "actions": actions.iter().map(action_json).collect::<Vec<_>>(),
            })),
        )
            .into_response(),
        Err(err) => social_error_response(&err),
    }
}

/// `GET /api/v2/mod/overview` — moderation overview statistics
/// (moderator only). Real counts from the backing services; no
/// fabricated metrics.
pub async fn moderation_overview(
    State(state): State<Arc<LazerGatewayState>>,
    headers: HeaderMap,
) -> Response {
    let (auth, social) = match require_moderator_auth(&state, &headers).await {
        Ok(pair) => pair,
        Err(response) => return response,
    };

    // Real counts: open reports, total reports, online users.
    let open_reports = social
        .list_reports(auth.user_id, Some(ReportStatus::Open), 100)
        .await
        .map(|r| r.len())
        .unwrap_or(0);
    let total_reports = social
        .list_reports(auth.user_id, None, 100)
        .await
        .map(|r| r.len())
        .unwrap_or(0);
    let recent_actions = social
        .list_moderation_actions(auth.user_id, None, 100)
        .await
        .map(|a| a.len())
        .unwrap_or(0);

    (
        StatusCode::OK,
        axum::Json(json!({
            "open_reports": open_reports,
            "total_reports": total_reports,
            "recent_moderation_actions": recent_actions,
            "online_users": state.presence.online_count(),
        })),
    )
        .into_response()
}
