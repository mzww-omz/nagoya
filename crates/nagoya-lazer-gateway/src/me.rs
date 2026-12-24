//! `GET /api/v2/me/{ruleset?}` — the authenticated identity endpoint.
//!
//! Contract verified against:
//! - ppy/osu @ `88a1332` `osu.Game/Online/API/Requests/GetMeRequest.cs`
//!   (`Target => "me/{Ruleset?.ShortName}"`) and `APIRequest.cs`
//!   (`Uri => "{APIUrl}/api/v2/{Target}"`)
//! - ppy/osu-web @ `110e9d0` `routes/web.php` (`Route::get('me/{mode?}',
//!   'UsersController@me')`)
//! - Response shape: ppy/osu `Responses/APIMe.cs` / `APIUser.cs`
//!   (JSON property names).
//!
//! Nagoya returns the field subset it can honor honestly; unset fields
//! are omitted and default client-side. Authentication is a bearer access
//! token issued by `/oauth/token`.

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use nagoya_auth::SessionToken;
use nagoya_domain::Ruleset;
use serde::Serialize;
use tracing::debug;

use crate::oauth::LazerGatewayState;

/// The APIMe field subset Nagoya v0.1.0 can honor (ppy/osu `APIMe` /
/// `APIUser` JSON names). Missing fields default client-side.
#[derive(Debug, Serialize)]
struct MeResponse {
    id: i32,
    username: String,
    join_date: String,
    /// Omitted in v0.1.0: geolocation is not implemented (no geoip
    /// database); see docs/compatibility.md.
    #[serde(skip_serializing_if = "Option::is_none")]
    country_code: Option<String>,
    avatar_url: String,
    is_active: bool,
    is_bot: bool,
    is_online: bool,
    is_supporter: bool,
    support_level: u8,
    pm_friends_only: bool,
    session_verification_method: Option<()>,
    score_processing_notice_url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    default_group: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    statistics: Option<MeStatistics>,
}

/// Minimal statistics block; ruleset-keyed like osu-web's
/// `statistics_rulesets` is intentionally NOT emitted in v0.1.0 (no
/// ranking data yet) — documented in docs/compatibility.md.
#[derive(Debug, Serialize)]
struct MeStatistics {
    pp: f64,
    global_rank: Option<i32>,
    ranked_score: i64,
    accuracy: f32,
    play_count: i32,
    total_score: i64,
}

/// `GET /api/v2/me` and `GET /api/v2/me/{ruleset}`.
pub async fn me_endpoint(
    State(state): State<Arc<LazerGatewayState>>,
    headers: HeaderMap,
    path: Option<Path<String>>,
) -> Response {
    // Optional ruleset path segment ("me/osu", "me/fruits", ...).
    if let Some(Path(seg)) = path {
        let seg = seg.trim_end_matches('/');
        if !seg.is_empty() && Ruleset::from_lazer_short_name(seg).is_none() {
            return (StatusCode::NOT_FOUND, "unknown ruleset").into_response();
        }
    }

    let Some(token) = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .and_then(SessionToken::parse)
    else {
        return unauthorized();
    };

    let session = match state.sessions.resolve(&token).await {
        Ok(Some(session)) => session,
        Ok(None) => return unauthorized(),
        Err(err) => {
            debug!(%err, "session resolution failed");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };

    let user = match state.accounts.find_user(session.user_id).await {
        Ok(Some(user)) => user,
        _ => return unauthorized(),
    };

    let presence = state.presence.get(user.id);
    let stats = presence.as_ref().map(|p| p.stats);

    let body = MeResponse {
        id: user.id.get(),
        username: user.username.as_str().to_owned(),
        join_date: format!("{}+00:00", unix_to_iso(user.created_at.unix())),
        country_code: user.country_code.map(|c| c.as_str().to_owned()),
        avatar_url: format!("https://a.ppy.sh/{}", user.id.get()),
        is_active: true,
        is_bot: false,
        is_online: presence.is_some(),
        is_supporter: user
            .privileges
            .contains(nagoya_domain::ClientPrivileges::SUPPORTER),
        support_level: if user
            .privileges
            .contains(nagoya_domain::ClientPrivileges::SUPPORTER)
        {
            1
        } else {
            0
        },
        pm_friends_only: false,
        session_verification_method: None,
        score_processing_notice_url: String::new(),
        default_group: None,
        statistics: stats.map(|s| MeStatistics {
            pp: f64::from(s.pp),
            global_rank: (s.global_rank > 0).then_some(s.global_rank),
            ranked_score: s.ranked_score,
            accuracy: s.accuracy,
            play_count: s.play_count,
            total_score: s.total_score,
        }),
    };

    (StatusCode::OK, axum::Json(body)).into_response()
}

fn unauthorized() -> Response {
    let mut response = (
        StatusCode::UNAUTHORIZED,
        axum::Json(serde_json::json!({
            "error": "unauthenticated",
            "message": "Authentication required."
        })),
    )
        .into_response();
    response.headers_mut().insert(
        axum::http::header::WWW_AUTHENTICATE,
        "Bearer realm=\"nagoya\"".parse().unwrap(),
    );
    response
}

/// Format unix seconds as an ISO-8601 date (UTC), without external deps.
pub(crate) fn unix_to_iso(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let secs_of_day = secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = secs_of_day / 3600;
    let minute = (secs_of_day % 3600) / 60;
    let second = secs_of_day % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}")
}

/// Days since epoch -> (year, month, day), Howard Hinnant's civil algorithm.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unix_epoch_formats_correctly() {
        assert_eq!(unix_to_iso(0), "1970-01-01T00:00:00");
        assert_eq!(unix_to_iso(1_704_067_200), "2024-01-01T00:00:00");
        assert_eq!(unix_to_iso(1_704_067_200 + 3661), "2024-01-01T01:01:01");
    }
}
