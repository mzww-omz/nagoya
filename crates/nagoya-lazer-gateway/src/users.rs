//! `GET /api/v2/users/lookup/` and `GET /api/v2/users/?ids[]=…` —
//! authenticated user lookup (v0.4.3).
//!
//! Contract evidence: ppy/osu @ `88a1332`
//! `osu.Game/Online/API/Requests/LookupUsersRequest.cs`
//! (`users/lookup/?ids[]=…`) and `GetUsersRequest.cs`;
//! ppy/osu-web @ `110e9d0` `UsersController@index` (`users?ids[]=…`).
//! The actual Lazer dashboard "Currently online" display resolves
//! presence user IDs through this endpoint (`UserLookupCache`).
//!
//! Nagoya returns the honest APIUser subset it can provide; restricted
//! accounts are omitted (privacy), unknown/invalid IDs are skipped, and
//! at most 50 IDs are honored per request (osu-web contract).

use std::sync::Arc;

use axum::extract::{RawQuery, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use nagoya_auth::SessionToken;
use nagoya_domain::UserId;
use serde::Serialize;
use tracing::debug;

use crate::me::unix_to_iso;
use crate::oauth::LazerGatewayState;

/// Maximum IDs honored per lookup request (osu-web contract).
const MAX_LOOKUP_IDS: usize = 50;

#[derive(Debug, Serialize)]
struct LookupUser {
    id: i32,
    username: String,
    join_date: String,
    avatar_url: String,
    is_active: bool,
    is_bot: bool,
    is_online: bool,
    is_supporter: bool,
    support_level: u8,
    pm_friends_only: bool,
    session_verification_method: Option<()>,
    score_processing_notice_url: String,
}

#[derive(Debug, Serialize)]
struct UsersResponse {
    users: Vec<LookupUser>,
}

fn bad_request() -> Response {
    (StatusCode::BAD_REQUEST, "invalid user lookup parameters").into_response()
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
        header::WWW_AUTHENTICATE,
        "Bearer realm=\"nagoya\"".parse().unwrap(),
    );
    response
}

/// Parse repeated `ids[]` query values (also tolerating an
/// unencoded/bracketed-encoded key and a comma-delimited `ids` value).
fn parse_lookup_ids(raw: Option<&str>) -> Result<Vec<i32>, ()> {
    let mut ids = Vec::new();
    for pair in raw.unwrap_or("").split('&') {
        if pair.is_empty() {
            continue;
        }
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        if !matches!(key, "ids[]" | "ids%5B%5D" | "ids") {
            continue;
        }
        for token in value.split(',') {
            if token.is_empty() {
                continue;
            }
            let id: i32 = token.parse().map_err(|_| ())?;
            if id < 1 {
                return Err(());
            }
            if !ids.contains(&id) {
                ids.push(id);
            }
            if ids.len() > MAX_LOOKUP_IDS {
                return Err(());
            }
        }
    }
    Ok(ids)
}

/// `GET /api/v2/users/lookup/?ids[]=…` and
/// `GET /api/v2/users/?ids[]=…`.
pub async fn lookup_users(
    State(state): State<Arc<LazerGatewayState>>,
    headers: HeaderMap,
    RawQuery(raw): RawQuery,
) -> Response {
    let Some(token) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .and_then(SessionToken::parse)
    else {
        return unauthorized();
    };
    match state.sessions.resolve(&token).await {
        Ok(Some(_)) => {}
        Ok(None) => return unauthorized(),
        Err(err) => {
            debug!(%err, "session resolution failed for user lookup");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    }
    let ids = match parse_lookup_ids(raw.as_deref()) {
        Ok(ids) => ids,
        Err(()) => return bad_request(),
    };
    let mut users = Vec::with_capacity(ids.len());
    for raw_id in ids {
        let Some(user_id) = UserId::new(raw_id) else {
            continue;
        };
        let Ok(Some(user)) = state.accounts.find_user(user_id).await else {
            continue;
        };
        if user.restricted {
            continue;
        }
        let is_online = state.presence.get(user.id).is_some();
        let is_supporter = user
            .privileges
            .contains(nagoya_domain::ClientPrivileges::SUPPORTER);
        users.push(LookupUser {
            id: user.id.get(),
            username: user.username.as_str().to_owned(),
            join_date: format!("{}+00:00", unix_to_iso(user.created_at.unix())),
            avatar_url: format!("https://a.ppy.sh/{}", user.id.get()),
            is_active: true,
            is_bot: false,
            is_online,
            is_supporter,
            support_level: if is_supporter { 1 } else { 0 },
            pm_friends_only: false,
            session_verification_method: None,
            score_processing_notice_url: String::new(),
        });
    }
    (StatusCode::OK, axum::Json(UsersResponse { users })).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_ids_parse_repeated_and_bounded() {
        assert_eq!(
            parse_lookup_ids(Some("ids[]=3&ids[]=5&ids%5B%5D=3")),
            Ok(vec![3, 5])
        );
        assert_eq!(parse_lookup_ids(Some("ids=1,2")), Ok(vec![1, 2]));
        assert_eq!(parse_lookup_ids(None), Ok(vec![]));
        assert!(parse_lookup_ids(Some("ids[]=nope")).is_err());
        assert!(parse_lookup_ids(Some("ids[]=0")).is_err());
        assert!(parse_lookup_ids(Some("ids[]=-2")).is_err());
        let too_many = (1..=51)
            .map(|id| format!("ids[]={id}"))
            .collect::<Vec<_>>()
            .join("&");
        assert!(parse_lookup_ids(Some(&too_many)).is_err());
    }
}
