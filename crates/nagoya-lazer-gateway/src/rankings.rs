//! `GET /api/v2/rankings/{mode}/{type}` — the global player rankings
//! (v0.5.0, country filter v0.9.0).
//!
//! Contract evidence:
//! - ppy/osu @ `88a1332` `GetRankingsRequest.cs`
//!   (`Target => $"rankings/{ruleset.ShortName}/{TargetPostfix()}"`,
//!   `page` query parameter) with the `GetUserRankingsRequest`
//!   (`performance`/`score`) and `GetCountryRankingsRequest`
//!   (`country`) subclasses; response `GetTopUsersResponse`
//!   (`ranking` list of `UserStatistics`, cursor).
//! - ppy/osu-web @ `110e9d0` `RankingController@index`: `performance`
//!   and `score` map to the `global` type with the respective sort
//!   column; response `{ranking, total, cursor: {page}}`; page size 50.
//!
//! Nagoya honors `performance` and `score` over real stored
//! `PlayerStatistics` (the Lazer partition, Vanilla category — the same
//! bucket the leaderboards use). Since v0.9.0 the `country` query
//! parameter filters rankings to users who selected that ISO 3166-1
//! alpha-2 country code (user-controlled, optional; never inferred
//! from IP). Since v0.9.1 the filter is pushed into the storage
//! query, so pagination, totals and positions are computed within
//! the filtered set. Semantics (documented in
//! `docs/protocol/lazer.md`): entries keep their stored
//! `global_rank`; when a country filter is active the response also
//! carries `country_rank`, the 1-based position within the
//! country-filtered ordering, and `total` counts only matching
//! users. Restricted users are excluded from country-filtered
//! rankings (ADR-0008). `filter=friends` and `variant` likewise
//! fail closed with 400 — Nagoya cannot evaluate them honestly.

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use nagoya_core::GlobalRankingSort;
use nagoya_domain::{RankingCategory, RankingPartition, Ruleset};
use nagoya_ranking::PageRequest;
use serde_json::{json, Value};
use tracing::debug;

use crate::oauth::LazerGatewayState;

/// The osu-web rankings page size (`RankingController::PAGE_SIZE`).
const PAGE_SIZE: u32 = 50;

fn error_response(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

/// Extract a query parameter value from the raw query string.
fn query_param<'a>(raw_query: Option<&'a str>, name: &str) -> Option<&'a str> {
    let raw = raw_query?;
    for pair in raw.split('&') {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        if key == name {
            return Some(value);
        }
    }
    None
}

/// Extract the page number from the raw query string: the client sends
/// `page` (ppy/osu `GetRankingsRequest`), osu-web also reads
/// `cursor[page]`.
fn page_param(raw_query: Option<&str>) -> u32 {
    let Some(raw) = raw_query else { return 1 };
    for pair in raw.split('&') {
        let Some((key, value)) = pair.split_once('=') else {
            continue;
        };
        if key == "page" || key == "cursor[page]" || key == "cursor%5Bpage%5D" {
            return value.parse().unwrap_or(1).max(1);
        }
    }
    1
}

/// Whether the raw query carries a filter Nagoya cannot evaluate
/// honestly (`filter=friends`, `variant`). The `country` filter IS
/// supported since v0.9.0 (user-selected ISO country codes).
fn unsupported_filter(raw_query: Option<&str>) -> bool {
    let Some(raw) = raw_query else { return false };
    raw.split('&').any(|pair| {
        let key = pair.split_once('=').map(|(k, _)| k).unwrap_or(pair);
        matches!(key, "filter" | "variant")
    })
}

/// `GET /api/v2/rankings/{mode}/{type}`.
pub async fn get_rankings(
    State(state): State<Arc<LazerGatewayState>>,
    Path((mode, ranking_type)): Path<(String, String)>,
    axum::extract::RawQuery(raw_query): axum::extract::RawQuery,
) -> Response {
    let Some(ruleset) = Ruleset::from_lazer_short_name(&mode) else {
        return error_response(StatusCode::NOT_FOUND, "invalid ruleset specified");
    };
    // osu-web maps `performance`/`score` onto the global type with the
    // respective sort; any other type is a 404 ("invalid type").
    let sort = match ranking_type.as_str() {
        "performance" => GlobalRankingSort::Performance,
        "score" => GlobalRankingSort::Score,
        // `country` (and charts/kudosu/team) have no honest Nagoya
        // representation as a ranking *type*: no country-vs-country
        // aggregation, spotlight, kudosu or team data is stored. 404,
        // never a fabricated ranking. (The `country` *filter* on
        // performance/score rankings IS supported since v0.9.0.)
        other => {
            debug!(%other, "unsupported rankings type");
            return error_response(StatusCode::NOT_FOUND, "invalid type specified");
        }
    };
    if unsupported_filter(raw_query.as_deref()) {
        return error_response(
            StatusCode::BAD_REQUEST,
            "friend and variant ranking filters are not supported",
        );
    }
    let Some(ranking) = state.ranking.as_ref() else {
        return error_response(StatusCode::NOT_FOUND, "rankings are not configured");
    };

    // v0.9.0: optional country filter (user-selected ISO 3166-1 alpha-2).
    let country_filter = match query_param(raw_query.as_deref(), "country") {
        Some(raw) => match nagoya_domain::CountryCode::parse(raw) {
            Some(code) => Some(code),
            None => {
                return error_response(
                    StatusCode::BAD_REQUEST,
                    "invalid country filter: expected an ISO 3166-1 alpha-2 code",
                )
            }
        },
        None => None,
    };

    let page = page_param(raw_query.as_deref());
    let offset = page.saturating_sub(1).saturating_mul(PAGE_SIZE);
    let page_request = match PageRequest::new(offset, PAGE_SIZE) {
        Ok(request) => request,
        Err(_) => return error_response(StatusCode::BAD_REQUEST, "invalid page"),
    };
    // v0.9.1: the country filter is pushed into the storage query so
    // pagination, totals and positions are computed within the
    // filtered set (the v0.9.0 gateway-layer post-filter produced
    // incorrect pages and totals).
    let result = match country_filter {
        Some(country) => {
            ranking
                .global_ranking_sorted_in_country(
                    ruleset,
                    RankingCategory::Vanilla,
                    RankingPartition::Lazer,
                    sort,
                    country,
                    page_request,
                )
                .await
        }
        None => {
            ranking
                .global_ranking_sorted(
                    ruleset,
                    RankingCategory::Vanilla,
                    RankingPartition::Lazer,
                    sort,
                    page_request,
                )
                .await
        }
    };
    let result = match result {
        Ok(result) => result,
        Err(err) => {
            debug!(%err, "global ranking query failed");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };

    let mut entries = Vec::with_capacity(result.items.len());
    for (index, stats) in result.items.iter().enumerate() {
        let mut entry = crate::models::statistics_json(stats);
        if let Ok(Some(user)) = state.accounts.find_user(stats.user_id).await {
            if !user.restricted {
                // v0.11.0: presence visibility (anonymous listing
                // context — friends-only/hidden presence shows
                // offline here; viewer-aware surfaces apply the
                // full policy).
                let is_online =
                    crate::models::visible_online(&state, user.id, None, false).await;
                entry["user"] =
                    crate::models::user_compact_json_with_online(&state, &user, is_online);
            }
        }
        // v0.9.1: the 1-based position within the country-filtered
        // ordering (entries keep their stored global_rank).
        if country_filter.is_some() {
            entry["country_rank"] = json!(offset as u64 + index as u64 + 1);
        }
        entries.push(entry);
    }

    // Cursor: the next page while more results exist (osu-web
    // `cursor_for_response(['page' => $page + 1])`).
    let max_pages = result.total.div_ceil(u64::from(PAGE_SIZE)).max(1);
    let cursor: Value = if u64::from(page) < max_pages {
        json!({ "page": page + 1 })
    } else {
        Value::Null
    };

    (
        StatusCode::OK,
        Json(json!({
            "ranking": entries,
            "total": result.total,
            "cursor": cursor,
        })),
    )
        .into_response()
}
