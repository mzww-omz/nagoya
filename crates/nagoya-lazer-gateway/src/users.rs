//! `GET /api/v2/users/lookup/` and `GET /api/v2/users/?ids[]=…` —
//! authenticated user lookup (v0.4.3), plus the v0.5.0 in-app
//! experience endpoints:
//!
//! - `GET /api/v2/users/{user}/{mode?}` — the user profile
//!   (`GetUserRequest`: id or `@username`/`key=username` lookup,
//!   optional ruleset; response carries `statistics` and
//!   `statistics_rulesets` from real stored data).
//! - `GET /api/v2/search?mode=user&query=…` — user search
//!   (`SearchUsersRequest`).
//! - `GET /api/v2/users/{user}/scores/{type}` — best / recent /
//!   firsts / pinned score listings (`GetUserScoresRequest`,
//!   offset+limit pagination, `include_fails`).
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

use axum::extract::{Path, RawQuery, State};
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
    let viewer = match state.sessions.resolve(&token).await {
        Ok(Some(session)) => session.user_id,
        Ok(None) => return unauthorized(),
        Err(err) => {
            debug!(%err, "session resolution failed for user lookup");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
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
        // v0.11.0: presence visibility toward the authenticated viewer.
        let viewer_is_friend = match &state.social {
            Some(social) => {
                social.is_friend(user.id, viewer).await.unwrap_or(false)
                    || social.is_friend(viewer, user.id).await.unwrap_or(false)
            }
            None => false,
        };
        let is_online =
            crate::models::visible_online(&state, user.id, Some(viewer), viewer_is_friend).await;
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

/// Resolve the profile lookup segment: a numeric id, an
/// `@`-prefixed username, or a plain username when `key=username`
/// (ppy/osu `GetUserRequest` `LookupType`; osu-web
/// `FindForProfilePage::find`).
fn resolve_lookup(segment: &str, key: Option<&str>) -> Result<LookupKey, Response> {
    if let Some(name) = segment.strip_prefix('@') {
        return Ok(LookupKey::Username(name.to_owned()));
    }
    if key == Some("username") {
        return Ok(LookupKey::Username(segment.to_owned()));
    }
    if key == Some("id") {
        return segment
            .parse::<i32>()
            .ok()
            .and_then(UserId::new)
            .map(LookupKey::Id)
            .ok_or_else(|| error_response(StatusCode::NOT_FOUND, "user not found"));
    }
    // No key: id lookup first, then username (osu-web behavior).
    if let Ok(id) = segment.parse::<i32>() {
        if let Some(user_id) = UserId::new(id) {
            return Ok(LookupKey::Id(user_id));
        }
    }
    Ok(LookupKey::Username(segment.to_owned()))
}

enum LookupKey {
    Id(UserId),
    Username(String),
}

fn error_response(status: StatusCode, message: &str) -> Response {
    (status, axum::Json(serde_json::json!({ "error": message }))).into_response()
}

/// Find the profile user, enforcing the restricted policy (restricted
/// accounts are treated as nonexistent — 404, never 403).
async fn find_profile_user(
    state: &LazerGatewayState,
    key: &LookupKey,
) -> Result<nagoya_domain::User, Response> {
    let stored = match key {
        LookupKey::Id(id) => state.accounts.find_user(*id).await.ok().flatten(),
        LookupKey::Username(name) => state
            .accounts
            .find_user_by_username(name)
            .await
            .ok()
            .flatten(),
    };
    match stored {
        Some(user) if !user.restricted => Ok(user),
        _ => Err(error_response(StatusCode::NOT_FOUND, "user not found")),
    }
}

/// `GET /api/v2/users/{user}` — the user profile (v0.5.0).
pub async fn get_user(
    State(state): State<Arc<LazerGatewayState>>,
    Path(lookup): Path<String>,
    RawQuery(raw): RawQuery,
    headers: HeaderMap,
) -> Response {
    profile_response(state, &lookup, None, raw.as_deref(), &headers).await
}

/// `GET /api/v2/users/{user}/{mode}` — the user profile for a ruleset.
pub async fn get_user_with_mode(
    State(state): State<Arc<LazerGatewayState>>,
    Path((lookup, mode)): Path<(String, String)>,
    RawQuery(raw): RawQuery,
    headers: HeaderMap,
) -> Response {
    profile_response(state, &lookup, Some(&mode), raw.as_deref(), &headers).await
}

/// The shared profile implementation (v0.5.0).
///
/// Contract: ppy/osu @ `88a1332` `GetUserRequest`
/// (`users/{Lookup}/{Ruleset?.ShortName}?key=…`) and `APIUser`;
/// ppy/osu-web @ `110e9d0` `UsersController@show` (UserExtended with
/// `statistics` + `statistics_rulesets` includes). Nagoya honors the
/// field subset backed by real stored data; unset fields are omitted.
/// Public endpoint (osu-web profiles are public); restricted accounts
/// answer 404.
async fn profile_response(
    state: Arc<LazerGatewayState>,
    lookup: &str,
    mode: Option<&str>,
    raw_query: Option<&str>,
    headers: &HeaderMap,
) -> Response {
    let ruleset = match mode {
        None => None,
        Some(mode) => match crate::models::ruleset_from_short_name(mode) {
            Some(ruleset) => Some(ruleset),
            None => return error_response(StatusCode::NOT_FOUND, "unknown ruleset"),
        },
    };
    let key_param = raw_query.and_then(|raw| {
        raw.split('&').find_map(|pair| {
            let (k, v) = pair.split_once('=')?;
            (k == "key").then(|| v.to_owned())
        })
    });
    let key = match resolve_lookup(lookup, key_param.as_deref()) {
        Ok(key) => key,
        Err(response) => return response,
    };
    let user = match find_profile_user(&state, &key).await {
        Ok(user) => user,
        Err(response) => return response,
    };

    // v0.11.0 privacy enforcement: profile visibility (hidden
    // profiles answer 404 like restricted accounts — treated as
    // nonexistent) and presence visibility on `is_online`.
    let (viewer, viewer_is_friend, viewer_is_moderator) =
        crate::models::viewer_privacy_context(&state, headers, user.id).await;
    if let Some(preferences) = &state.preferences {
        match preferences.get(user.id).await {
            Ok(prefs) => {
                if !prefs.profile_visible_to(viewer, user.id, viewer_is_friend, viewer_is_moderator)
                {
                    return error_response(StatusCode::NOT_FOUND, "user not found");
                }
            }
            Err(err) => {
                debug!(%err, "profile preference lookup failed; serving public default");
            }
        }
    }
    let is_online = crate::models::visible_online(&state, user.id, viewer, viewer_is_friend).await;
    let mut body = crate::models::user_compact_json_with_online(&state, &user, is_online);
    // osu-web `UserTransformer` emits the ordered profile sections and
    // the client only renders sections listed here. Nagoya lists only
    // the sections it can back with real data: `top_ranks` (pinned /
    // best / firsts score listings) and `historical` (recent plays,
    // implemented by the score listing endpoint). Sections requiring
    // unimplemented endpoints/fields (`me`, `recent_activity`,
    // `medals`, `beatmaps`, `kudosu`) are omitted rather than emitting
    // broken or fabricated panels.
    body["profile_order"] = serde_json::json!(["top_ranks", "historical"]);
    // Statistics for the requested ruleset (default osu) and the
    // ruleset-keyed map — both from real stored PlayerStatistics.
    let default_ruleset = ruleset.unwrap_or(nagoya_domain::Ruleset::Osu);
    if let Some(ranking) = state.ranking.as_ref() {
        let category = nagoya_domain::RankingCategory::Vanilla;
        let partition = nagoya_domain::RankingPartition::Lazer;
        if let Ok(Some(stats)) = ranking
            .player_statistics(user.id, default_ruleset, category, partition)
            .await
        {
            let mut stats_json = crate::models::statistics_json(&stats);
            if let Ok(extra) = ranking
                .player_extra_statistics(user.id, default_ruleset, category, partition)
                .await
            {
                stats_json["grade_counts"] = serde_json::json!({
                    "ss": extra.grade_counts.ss,
                    "s": extra.grade_counts.s,
                    "a": extra.grade_counts.a,
                    "b": extra.grade_counts.b,
                    "c": extra.grade_counts.c,
                    "d": extra.grade_counts.d,
                    "f": extra.grade_counts.f,
                });
                if let Some(combo) = extra.maximum_combo {
                    stats_json["maximum_combo"] = serde_json::json!(combo);
                }
            }
            if let Ok(Some(country_rank)) = ranking
                .country_rank(user.id, default_ruleset, category, partition)
                .await
            {
                stats_json["country_rank"] = serde_json::json!(country_rank);
            }
            body["statistics"] = stats_json;
        }
    }
    body["statistics_rulesets"] = crate::models::statistics_rulesets_json(&state, user.id).await;
    // Score counts the profile page reads (`UserCombinedCounts` /
    // `UserCompactTransformer` includes): real totals from the same
    // listing queries the tabs load, scoped to the requested ruleset
    // (osu-web `profileCount()->get(..., $this->mode)`).
    for (field, kind) in [
        ("scores_best_count", nagoya_core::UserScoreKind::Best),
        ("scores_first_count", nagoya_core::UserScoreKind::Firsts),
        ("scores_recent_count", nagoya_core::UserScoreKind::Recent),
        ("scores_pinned_count", nagoya_core::UserScoreKind::Pinned),
    ] {
        body[field] =
            serde_json::json!(count_user_scores(&state, user.id, default_ruleset, kind).await);
    }
    (StatusCode::OK, axum::Json(body)).into_response()
}

/// Number of entries in one of a user's score listings for a ruleset
/// (Vanilla/Lazer bucket, the same queries `get_user_scores` serves).
async fn count_user_scores(
    state: &LazerGatewayState,
    user_id: UserId,
    ruleset: nagoya_domain::Ruleset,
    kind: nagoya_core::UserScoreKind,
) -> u64 {
    let Some(ranking) = state.ranking.as_ref() else {
        return 0;
    };
    let query = nagoya_core::UserScoresQuery {
        user_id,
        ruleset,
        category: nagoya_domain::RankingCategory::Vanilla,
        partition: nagoya_domain::RankingPartition::Lazer,
        kind,
        include_fails: false,
        page: nagoya_ranking::PageRequest {
            offset: 0,
            limit: 1,
        },
    };
    ranking
        .user_scores(&query)
        .await
        .map(|page| page.total)
        .unwrap_or(0)
}

/// `GET /api/v2/search?mode=user&query=…` — user search (v0.5.0).
///
/// Contract: ppy/osu @ `88a1332` `SearchUsersRequest` (`Target =>
/// "search"`, parameters `mode=user`, `query`) and
/// `SearchUsersResponse` (`total` + `user.data`); ppy/osu-web @
/// `110e9d0` `HomeController@search` → `AllSearch::toJson`
/// (`{user: {data, total}}`). Both shapes are emitted. Other search
/// modes (beatmapset, artist_track, …) are not honored — they answer
/// an honest empty result for the requested mode rather than data
/// that was not searched.
pub async fn search(
    State(state): State<Arc<LazerGatewayState>>,
    RawQuery(raw): RawQuery,
    headers: HeaderMap,
) -> Response {
    let mut mode = String::new();
    let mut query = String::new();
    let mut page: u32 = 1;
    // Decode percent-encoded/query-form values (usernames may contain
    // characters encoded by the web client).
    let pairs: Vec<(String, String)> =
        serde_urlencoded::from_str(raw.as_deref().unwrap_or("")).unwrap_or_default();
    for (key, value) in pairs {
        match key.as_str() {
            "mode" => mode = value,
            "query" => query = value,
            "page" => page = value.parse().unwrap_or(1),
            _ => {}
        }
    }
    if mode != "user" {
        // Only the user mode is honored; anything else gets an honest
        // empty result set for that mode.
        let mut body = serde_json::Map::new();
        body.insert("total".to_owned(), serde_json::json!(0));
        body.insert(mode, serde_json::json!({ "data": [], "total": 0 }));
        return (StatusCode::OK, axum::Json(body)).into_response();
    }
    let limit = 50u32;
    let offset = page.saturating_sub(1).saturating_mul(limit);
    let (users, total) = match state.accounts.search_users(&query, limit, offset).await {
        Ok(result) => result,
        Err(err) => {
            debug!(%err, "user search failed");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    // v0.11.0 privacy enforcement: private/friends-only profiles are
    // excluded for viewers without access; presence visibility is
    // applied per result.
    let mut data = Vec::with_capacity(users.len());
    for user in &users {
        let (viewer, viewer_is_friend, viewer_is_moderator) =
            crate::models::viewer_privacy_context(&state, &headers, user.id).await;
        if let Some(preferences) = &state.preferences {
            if let Ok(prefs) = preferences.get(user.id).await {
                if !prefs.profile_visible_to(viewer, user.id, viewer_is_friend, viewer_is_moderator)
                {
                    continue;
                }
            }
        }
        let is_online =
            crate::models::visible_online(&state, user.id, viewer, viewer_is_friend).await;
        data.push(crate::models::user_compact_json_with_online(
            &state, user, is_online,
        ));
    }
    (
        StatusCode::OK,
        axum::Json(serde_json::json!({
            "total": total,
            "user": { "data": data, "total": total },
        })),
    )
        .into_response()
}

/// Query parameters of `GET /api/v2/users/{user}/scores/{type}`
/// (ppy/osu `GetUserScoresRequest` + `PaginatedAPIRequest`:
/// `mode`, `offset`, `limit`; osu-web `include_fails`).
#[derive(Debug, serde::Deserialize)]
pub struct UserScoresParams {
    mode: Option<String>,
    offset: Option<u32>,
    limit: Option<u32>,
    include_fails: Option<String>,
}

/// `GET /api/v2/users/{user}/scores/{type}` — the per-user score
/// listings (v0.5.0): `best`, `recent`, `firsts`, `pinned`.
///
/// Contract: ppy/osu @ `88a1332` `GetUserScoresRequest`
/// (`users/{userId}/scores/{type}`, `ScoreType` enum) returning a bare
/// JSON array of `SoloScoreInfo`; ppy/osu-web @ `110e9d0`
/// `UsersController@scores` (`json_collection` of `ScoreTransformer`
/// with `beatmap`, `beatmapset`, `user` includes). Listings are
/// computed from real stored scores in the (ruleset, Vanilla, Lazer)
/// bucket — the same bucket the leaderboards use; empty lists are
/// returned only when the user truthfully has no matching scores.
/// Public endpoint (profiles are public); restricted users answer 404.
pub async fn get_user_scores(
    State(state): State<Arc<LazerGatewayState>>,
    Path((lookup, kind)): Path<(String, String)>,
    axum::extract::Query(params): axum::extract::Query<UserScoresParams>,
    RawQuery(raw): RawQuery,
    headers: HeaderMap,
) -> Response {
    let key_param = raw.as_deref().and_then(|raw| {
        raw.split('&').find_map(|pair| {
            let (k, v) = pair.split_once('=')?;
            (k == "key").then(|| v.to_owned())
        })
    });
    let key = match resolve_lookup(&lookup, key_param.as_deref()) {
        Ok(key) => key,
        Err(response) => return response,
    };
    let user = match find_profile_user(&state, &key).await {
        Ok(user) => user,
        Err(response) => return response,
    };
    let Some(kind) = nagoya_core::UserScoreKind::parse(&kind) else {
        return error_response(StatusCode::NOT_FOUND, "unknown score type");
    };
    let ruleset = match params.mode.as_deref() {
        None => nagoya_domain::Ruleset::Osu,
        Some(mode) => match crate::models::ruleset_from_short_name(mode) {
            Some(ruleset) => ruleset,
            None => return error_response(StatusCode::NOT_FOUND, "unknown ruleset"),
        },
    };
    let Some(ranking) = state.ranking.as_ref() else {
        return error_response(StatusCode::NOT_FOUND, "rankings are not configured");
    };
    let limit = params.limit.unwrap_or(50).clamp(1, 100);
    let page_request = match nagoya_ranking::PageRequest::new(params.offset.unwrap_or(0), limit) {
        Ok(page) => page,
        Err(_) => return error_response(StatusCode::BAD_REQUEST, "invalid pagination"),
    };
    let include_fails = params.include_fails.as_deref() == Some("1")
        || params.include_fails.as_deref() == Some("true");
    let query = nagoya_core::UserScoresQuery {
        user_id: user.id,
        ruleset,
        category: nagoya_domain::RankingCategory::Vanilla,
        partition: nagoya_domain::RankingPartition::Lazer,
        kind,
        include_fails,
        page: page_request,
    };
    let page = match ranking.user_scores(&query).await {
        Ok(page) => page,
        Err(err) => {
            debug!(%err, "user scores query failed");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    // The viewer's pin state is honored when the caller looks at their
    // own listing; the endpoint is public, so resolve the optional
    // bearer token without requiring it.
    let viewer = optional_viewer(&state, &headers).await;
    let mut items = Vec::with_capacity(page.items.len());
    for score in &page.items {
        items.push(
            crate::models::score_json(
                &state,
                score,
                &crate::models::ScoreJsonOptions {
                    position: None,
                    viewer,
                    include_beatmap: true,
                    include_beatmapset: true,
                },
            )
            .await,
        );
    }
    (StatusCode::OK, axum::Json(items)).into_response()
}

/// Resolve the optional bearer token of a public endpoint to its
/// user id (no authentication required; invalid tokens are treated as
/// anonymous rather than rejected).
pub(crate) async fn optional_viewer(
    state: &LazerGatewayState,
    headers: &HeaderMap,
) -> Option<UserId> {
    let token = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .and_then(SessionToken::parse)?;
    match state.sessions.resolve(&token).await {
        Ok(Some(session)) => Some(session.user_id),
        _ => None,
    }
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

/// Query parameters of `GET /api/v2/users/{user}/rank-history/{mode}`.
#[derive(Debug, serde::Deserialize)]
pub struct RankHistoryParams {
    /// Optional lower bound (unix seconds); default returns the latest
    /// points within the service limit.
    since: Option<i64>,
    /// Maximum points returned (1..=1000, default 365).
    limit: Option<u32>,
}

/// `GET /api/v2/users/{user}/rank-history/{mode}` — persistent historical
/// ranking snapshots for one player/ruleset (v0.10.0). Public; restricted
/// accounts answer 404. Returns only points actually collected — periods
/// before collection began are never fabricated.
pub async fn get_user_rank_history(
    State(state): State<Arc<LazerGatewayState>>,
    Path((lookup, mode)): Path<(String, String)>,
    axum::extract::Query(params): axum::extract::Query<RankHistoryParams>,
    RawQuery(raw): RawQuery,
) -> Response {
    let key_param = raw.as_deref().and_then(|raw| {
        raw.split('&').find_map(|pair| {
            let (k, v) = pair.split_once('=')?;
            (k == "key").then(|| v.to_owned())
        })
    });
    let key = match resolve_lookup(&lookup, key_param.as_deref()) {
        Ok(key) => key,
        Err(response) => return response,
    };
    let user = match find_profile_user(&state, &key).await {
        Ok(user) => user,
        Err(response) => return response,
    };
    let Some(ruleset) = crate::models::ruleset_from_short_name(&mode) else {
        return error_response(StatusCode::NOT_FOUND, "unknown ruleset");
    };
    let Some(history) = state.rank_history.as_ref() else {
        return error_response(StatusCode::NOT_FOUND, "rank history is not configured");
    };
    let limit = params.limit.unwrap_or(365).clamp(1, 1000);
    let points = match history.history(user.id, ruleset, params.since, limit).await {
        Ok(points) => points,
        Err(err) => {
            debug!(%err, "rank history query failed");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    let points_json: Vec<serde_json::Value> = points
        .iter()
        .map(|point| {
            serde_json::json!({
                "recorded_at": point.recorded_at.unix(),
                "global_rank": point.global_rank,
                "pp": point.pp,
                "ranked_score": point.ranked_score,
                "accuracy": point.accuracy,
            })
        })
        .collect();
    (
        StatusCode::OK,
        axum::Json(serde_json::json!({
            "user_id": user.id.get(),
            "ruleset": mode,
            "category": "vanilla",
            "partition": "lazer",
            "points": points_json,
        })),
    )
        .into_response()
}
