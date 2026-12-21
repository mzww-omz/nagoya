//! `GET /api/v2/rankings/{mode}/{type}` — the global player rankings
//! (v0.5.0).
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
//! bucket the leaderboards use). `country` rankings are **not
//! supported**: Nagoya stores no country data, so the type answers an
//! honest 404 rather than a fabricated or misleading empty ranking.
//! The `country` filter parameter and `filter=friends` likewise fail
//! closed with 400 — Nagoya cannot evaluate them honestly.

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
/// honestly (`country`, `filter=friends`, `variant`).
fn unsupported_filter(raw_query: Option<&str>) -> bool {
    let Some(raw) = raw_query else { return false };
    raw.split('&').any(|pair| {
        let key = pair.split_once('=').map(|(k, _)| k).unwrap_or(pair);
        matches!(key, "country" | "filter" | "variant")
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
        // representation: no country, spotlight, kudosu or team data
        // is stored. 404, never a fabricated ranking.
        other => {
            debug!(%other, "unsupported rankings type");
            return error_response(StatusCode::NOT_FOUND, "invalid type specified");
        }
    };
    if unsupported_filter(raw_query.as_deref()) {
        return error_response(
            StatusCode::BAD_REQUEST,
            "country, friend and variant ranking filters are not supported",
        );
    }
    let Some(ranking) = state.ranking.as_ref() else {
        return error_response(StatusCode::NOT_FOUND, "rankings are not configured");
    };

    let page = page_param(raw_query.as_deref());
    let offset = page.saturating_sub(1).saturating_mul(PAGE_SIZE);
    let page_request = match PageRequest::new(offset, PAGE_SIZE) {
        Ok(request) => request,
        Err(_) => return error_response(StatusCode::BAD_REQUEST, "invalid page"),
    };
    let result = match ranking
        .global_ranking_sorted(
            ruleset,
            RankingCategory::Vanilla,
            RankingPartition::Lazer,
            sort,
            page_request,
        )
        .await
    {
        Ok(result) => result,
        Err(err) => {
            debug!(%err, "global ranking query failed");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };

    let mut entries = Vec::with_capacity(result.items.len());
    for stats in &result.items {
        let mut entry = crate::models::statistics_json(stats);
        if let Ok(Some(user)) = state.accounts.find_user(stats.user_id).await {
            if !user.restricted {
                entry["user"] = crate::models::user_compact_json(&state, &user);
            }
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
