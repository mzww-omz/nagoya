//! Lazer beatmap discovery and leaderboard endpoints (v0.4.0).
//!
//! Contracts evidenced against the primary references (ppy/osu @
//! `88a1332` request/response classes; ppy/osu-web @ `110e9d0`
//! routes, controllers and transformers — see
//! `docs/protocol/lazer.md`):
//!
//! - `GET /api/v2/beatmapsets/search` (`SearchBeatmapSetsRequest` →
//!   `BeatmapsetsController@search`): envelope `{beatmapsets, total,
//!   cursor, ...}`. Nagoya honors the text query (`q`), the ruleset
//!   filter (`m`) and cursor pagination (`cursor[offset]`); filter
//!   parameters it cannot honor honestly (genre, language, category,
//!   extra, ranks, played) fail closed with an empty result set rather
//!   than returning content that might violate the filter.
//! - `GET /api/v2/beatmapsets/{id}` (`GetBeatmapSetRequest` →
//!   `BeatmapsetsController@show`): the bare set object with its
//!   `beatmaps` (each carrying the MD5 `checksum` the client verifies
//!   against the downloaded files).
//! - `GET /api/v2/beatmapsets/{id}/download`
//!   (`DownloadBeatmapSetRequest`): the .osz archive assembled from the
//!   provider's own content files. osu-web 302-redirects to a mirror;
//!   serving the bytes directly is equivalent for the client.
//! - `GET /api/v2/beatmaps/{id}/scores` (`GetScoresRequest` →
//!   `BeatmapsController@scores`): the leaderboard envelope
//!   `{scores, score_count, user_score?}` in the **current**
//!   (x-api-version ≥ 20220705) score format — the pinned client always
//!   sends a current version. `user_score` carries the caller's
//!   personal best with its position. Scopes and filters Nagoya cannot
//!   honor (non-global `type`, `mods[]`) are rejected with 400 rather
//!   than answered with unfiltered data.
//!
//! Cover art is not served in v0.4.0: the `covers` object is omitted
//! and the client renders panels without artwork (its
//! `OnlineBeatmapSetCover` null-checks the URLs). Documented gap.

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use nagoya_beatmaps::{BeatmapLookupError, BeatmapSearchQuery, BeatmapSetProvider};
use nagoya_core::RankingService;
use nagoya_domain::{
    BeatmapId, BeatmapSetMetadata, BeatmapStatus, BeatmapsetId, ModConfiguration, RankingCategory,
    RankingPartition, Ruleset, Score,
};
use nagoya_ranking::PageRequest;
use serde::Deserialize;
use serde_json::{json, Value};
use tracing::debug;

use crate::oauth::LazerGatewayState;

/// The minimum `x-api-version` for the current score format
/// (osu-web `ScoreTransformer`: versions ≥ 20220705 use theSoloScore
/// shape the pinned client deserializes).
pub const CURRENT_SCORE_API_VERSION: i64 = 20_220_705;

/// Attach the beatmapset provider and ranking service to the gateway
/// state (done in `nagoya-server` wiring; kept here for the router).
pub fn beatmap_services(
    state: &LazerGatewayState,
) -> Result<(&Arc<dyn BeatmapSetProvider>, &Arc<RankingService>), Response> {
    let sets = state.beatmap_sets.as_ref().ok_or_else(|| {
        error_response(StatusCode::NOT_FOUND, "beatmap discovery is not configured")
    })?;
    let ranking = state
        .ranking
        .as_ref()
        .ok_or_else(|| error_response(StatusCode::NOT_FOUND, "leaderboards are not configured"))?;
    Ok((sets, ranking))
}

fn error_response(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

fn lookup_error(err: BeatmapLookupError) -> Response {
    match err {
        BeatmapLookupError::Unknown => error_response(StatusCode::NOT_FOUND, "beatmap not found"),
        BeatmapLookupError::Unavailable(message) => {
            debug!(%message, "beatmap provider unavailable");
            error_response(
                StatusCode::SERVICE_UNAVAILABLE,
                "beatmap provider unavailable",
            )
        }
    }
}

/// The lazer ruleset short name (`mode` parameter values).
fn ruleset_short_name(ruleset: Ruleset) -> &'static str {
    match ruleset {
        Ruleset::Osu => "osu",
        Ruleset::Taiko => "taiko",
        Ruleset::Catch => "fruits",
        Ruleset::Mania => "mania",
    }
}

fn ruleset_from_short_name(name: &str) -> Option<Ruleset> {
    match name {
        "osu" => Some(Ruleset::Osu),
        "taiko" => Some(Ruleset::Taiko),
        "fruits" | "catch" => Some(Ruleset::Catch),
        "mania" => Some(Ruleset::Mania),
        _ => None,
    }
}

fn status_string(status: BeatmapStatus) -> &'static str {
    match status {
        BeatmapStatus::Graveyard => "graveyard",
        BeatmapStatus::Wip => "wip",
        BeatmapStatus::Pending => "pending",
        BeatmapStatus::Ranked => "ranked",
        BeatmapStatus::Approved => "approved",
        BeatmapStatus::Qualified => "qualified",
        BeatmapStatus::Loved => "loved",
    }
}

/// A difficulty object (`BeatmapTransformer` subset Nagoya honors).
/// `checksum` is the MD5 of the .osu file — the client verifies the
/// downloaded files against it.
fn beatmap_json(beatmap: &nagoya_domain::BeatmapMetadata) -> Value {
    let body = json!({
        "id": beatmap.beatmap_id.get(),
        "beatmapset_id": beatmap.beatmapset_id.get(),
        "mode": ruleset_short_name(beatmap.ruleset),
        "mode_int": beatmap.ruleset.stable_mode_byte(),
        "status": status_string(beatmap.status),
        "ranked": beatmap.status.official_code(),
        "checksum": beatmap.md5,
        "version": beatmap.version,
        "difficulty_rating": beatmap.difficulty_rating,
        // Difficulty attributes (APIBeatmap.DrainRate/CircleSize/
        // OverallDifficulty/ApproachRate are non-nullable floats; the
        // client renders them on set panels — actual-client evidence
        // 2026-12-20 showed 0s before these were emitted).
        "drain": beatmap.hp_drain,
        "cs": beatmap.circle_size,
        "accuracy": beatmap.overall_difficulty,
        "ar": beatmap.approach_rate,
        // Content statistics (APIBeatmap.BPM / HitLength / Length /
        // CircleCount / SliderCount / SpinnerCount are non-nullable;
        // the set page rendered 00:00 / 0 before these were emitted —
        // actual-client evidence 2026-12-20). Lengths are seconds.
        "bpm": beatmap.bpm,
        "hit_length": beatmap.hit_length_ms as f64 / 1000.0,
        "total_length": beatmap.total_length_ms as f64 / 1000.0,
        "count_circles": beatmap.count_circles,
        "count_sliders": beatmap.count_sliders,
        "count_spinners": beatmap.count_spinners,
        "convert": false,
        "is_scoreable": beatmap.status.is_ranked_like(),
        "url": format!("/beatmaps/{}", beatmap.beatmap_id.get()),
    });
    // `user_id` (APIBeatmap.AuthorID, a non-nullable int) is added by
    // the caller when the set declares a creator — explicit null
    // crashes the client's deserializer (actual-client evidence
    // 2026-12-19).
    body
}

/// A beatmapset object (`BeatmapsetTransformer` subset). The search
/// context and the show context emit the same honored subset; fields
/// Nagoya cannot honor (covers, ratings, hype, nominations, …) are
/// omitted and default client-side.
fn beatmap_set_json(set: &BeatmapSetMetadata) -> Value {
    let beatmaps: Vec<Value> = set
        .beatmaps
        .iter()
        .map(|beatmap| {
            let mut body = beatmap_json(beatmap);
            // The difficulty's author is the set creator.
            if let Some(creator) = set.creator_user_id {
                body["user_id"] = json!(creator.get());
            }
            body
        })
        .collect();
    let mut body = json!({
        "id": set.beatmapset_id.get(),
        "title": set.title,
        "title_unicode": set.title,
        "artist": set.artist,
        "artist_unicode": set.artist,
        "creator": set.creator,
        "status": status_string(set.status),
        "ranked": set.status.official_code(),
        "bpm": set.bpm,
        "source": set.source,
        // APIBeatmapSet.Tags is a plain string (osu-web emits the
        // space-joined tag list), not an array — actual-client
        // evidence 2026-12-19.
        "tags": set.tags.join(" "),
        "video": set.has_video,
        "storyboard": set.has_storyboard,
        "nsfw": false,
        "spotlight": false,
        "play_count": 0,
        "favourite_count": 0,
        "is_scoreable": set.is_ranked_like(),
        "beatmaps": beatmaps,
        "converts": [],
        "availability": { "download_disabled": false, "more_information": Value::Null },
        "has_favourited": false,
    });
    // Non-nullable value types on the client (AuthorID int,
    // Submitted DateTimeOffset) must be omitted — not null — when
    // unknown; nullable ones (Ranked, LastUpdated) may be null.
    if let Some(creator) = set.creator_user_id {
        body["user_id"] = json!(creator.get());
    }
    if let Some(submitted) = set.submitted_date {
        body["submitted_date"] = json!(format!(
            "{}+00:00",
            crate::me::unix_to_iso(submitted.unix())
        ));
    }
    body["ranked_date"] = set
        .ranked_date
        .map(|t| json!(format!("{}+00:00", crate::me::unix_to_iso(t.unix()))))
        .unwrap_or(Value::Null);
    body["last_updated"] = set
        .last_updated
        .map(|t| json!(format!("{}+00:00", crate::me::unix_to_iso(t.unix()))))
        .unwrap_or(Value::Null);
    body
}

#[derive(Debug, Deserialize)]
pub struct SearchParams {
    q: Option<String>,
    m: Option<i64>,
    s: Option<String>,
    sort: Option<String>,
    g: Option<String>,
    l: Option<String>,
    c: Option<String>,
    e: Option<String>,
    r: Option<String>,
    played: Option<String>,
    #[allow(dead_code)]
    nsfw: Option<String>,
}

/// Extract the `cursor[offset]` pagination parameter from the raw
/// query string (the client echoes cursor properties back as
/// `cursor[<key>]` pairs; serde_urlencoded cannot bind arbitrary
/// bracketed keys into a struct field).
fn cursor_offset(raw_query: Option<&str>) -> usize {
    let Some(raw) = raw_query else { return 0 };
    for pair in raw.split('&') {
        let Some((key, value)) = pair.split_once('=') else {
            continue;
        };
        if key == "cursor[offset]" || key == "cursor%5Boffset%5D" {
            return value.parse().unwrap_or(0);
        }
    }
    0
}

/// `GET /api/v2/beatmapsets/search`.
pub async fn search_beatmapsets(
    State(state): State<Arc<LazerGatewayState>>,
    axum::extract::RawQuery(raw_query): axum::extract::RawQuery,
) -> Response {
    let params: SearchParams = match raw_query.as_deref() {
        Some(raw) => match serde_urlencoded::from_str(raw) {
            Ok(params) => params,
            Err(_) => SearchParams {
                q: None,
                m: None,
                s: None,
                sort: None,
                g: None,
                l: None,
                c: None,
                e: None,
                r: None,
                played: None,
                nsfw: None,
            },
        },
        None => SearchParams {
            q: None,
            m: None,
            s: None,
            sort: None,
            g: None,
            l: None,
            c: None,
            e: None,
            r: None,
            played: None,
            nsfw: None,
        },
    };
    let (sets, _) = match beatmap_services(&state) {
        Ok(services) => services,
        Err(response) => return response,
    };

    // Map the wire filters to what Nagoya can honor honestly.
    // Anything unevaluatable fails closed: an empty result set never
    // claims content matches a filter that was not applied.
    let mut statuses: Option<Vec<BeatmapStatus>> = None;
    let mut featured_artist: Option<bool> = None;
    let mut unsupported = params.g.is_some()
        || params.l.is_some()
        || params.e.is_some()
        || params.r.is_some()
        || (params
            .played
            .as_deref()
            .map(|p| p != "any")
            .unwrap_or(false));

    match params.s.as_deref() {
        None | Some("any") => {}
        Some("leaderboard") => {
            // "Has Leaderboard": ranked-like sets get leaderboards.
            statuses = Some(vec![
                BeatmapStatus::Ranked,
                BeatmapStatus::Approved,
                BeatmapStatus::Qualified,
                BeatmapStatus::Loved,
            ]);
        }
        Some("ranked") => statuses = Some(vec![BeatmapStatus::Ranked]),
        Some("qualified") => statuses = Some(vec![BeatmapStatus::Qualified]),
        Some("loved") => statuses = Some(vec![BeatmapStatus::Loved]),
        Some("pending") => statuses = Some(vec![BeatmapStatus::Pending, BeatmapStatus::Wip]),
        Some("wip") => statuses = Some(vec![BeatmapStatus::Wip]),
        Some("graveyard") => statuses = Some(vec![BeatmapStatus::Graveyard]),
        // Favourites and other user-specific categories do not exist
        // in Nagoya v0.4.0: no set can match them honestly.
        Some(_) => unsupported = true,
    }

    if let Some(general) = params.c.as_deref() {
        for filter in general.split('.') {
            match filter {
                "" => {}
                // Nagoya serves no converted difficulties, so
                // "include converts" changes nothing — an honest
                // no-op rather than a filter.
                "converts" => {}
                "featured_artists" => featured_artist = Some(true),
                // Recommended difficulty, subscribed mappers and
                // spotlights have no Nagoya metadata to evaluate.
                _ => unsupported = true,
            }
        }
    }

    if unsupported {
        debug!("search with unsupported filters; failing closed with an empty result");
        return (
            StatusCode::OK,
            Json(json!({
                "beatmapsets": [],
                "total": 0,
                "cursor": Value::Null,
                "cursor_string": Value::Null,
                "search": { "sort": params.sort },
                "recommended_difficulty": Value::Null,
                "error": Value::Null,
            })),
        )
            .into_response();
    }

    let ruleset = match params.m {
        None | Some(-1) => None,
        Some(id) => match id {
            0 => Some(Ruleset::Osu),
            1 => Some(Ruleset::Taiko),
            2 => Some(Ruleset::Catch),
            3 => Some(Ruleset::Mania),
            _ => {
                return error_response(StatusCode::UNPROCESSABLE_ENTITY, "unknown ruleset");
            }
        },
    };
    let offset = cursor_offset(raw_query.as_deref());

    let query = BeatmapSearchQuery {
        query: params.q.unwrap_or_default(),
        ruleset,
        statuses,
        featured_artist,
        limit: 50,
        offset,
    };
    let result = match sets.search(&query).await {
        Ok(result) => result,
        Err(err) => return lookup_error(err),
    };

    let body: Vec<Value> = result.sets.iter().map(beatmap_set_json).collect();
    // Cursor pagination: the client echoes cursor properties back as
    // `cursor[<key>]` query parameters (`WebRequestExtensions.AddCursor`).
    let next_offset = offset + body.len();
    let cursor = if next_offset < result.total {
        json!({ "offset": next_offset })
    } else {
        Value::Null
    };

    (
        StatusCode::OK,
        Json(json!({
            "beatmapsets": body,
            "total": result.total,
            "cursor": cursor,
            "cursor_string": Value::Null,
            "search": { "sort": params.sort },
            "recommended_difficulty": Value::Null,
            "error": Value::Null,
        })),
    )
        .into_response()
}

/// `GET /api/v2/beatmapsets/{id}`.
pub async fn get_beatmapset(
    State(state): State<Arc<LazerGatewayState>>,
    Path(set_id): Path<u64>,
) -> Response {
    let (sets, _) = match beatmap_services(&state) {
        Ok(services) => services,
        Err(response) => return response,
    };
    let Some(set_id) = BeatmapsetId::new(set_id) else {
        return error_response(StatusCode::NOT_FOUND, "beatmapset not found");
    };
    match sets.set_by_id(set_id).await {
        Ok(set) => (StatusCode::OK, Json(beatmap_set_json(&set))).into_response(),
        Err(err) => lookup_error(err),
    }
}

/// Query parameters for `GET /api/v2/beatmaps/lookup`
/// (ppy/osu @ `88a1332` `GetBeatmapRequest`: `id`, `checksum`,
/// `filename`). `filename` is accepted for contract compatibility but
/// not honored: the MD5 checksum is the strong identifier (osu-web
/// `BeatmapsController@lookup` prefers it as well).
#[derive(Debug, Deserialize)]
pub struct LookupParams {
    id: Option<u64>,
    checksum: Option<String>,
    #[allow(dead_code)]
    filename: Option<String>,
}

/// The nested `beatmapset` object of the lookup response: the fields
/// `APIBeatmapMetadataSource.TryLookup` reads (`status`, `ranked_date`,
/// `submitted_date`, `online_offset`) plus identity. Non-nullable
/// client fields (`submitted_date`, `online_offset`) are omitted or
/// zero — never null.
fn lookup_set_json(set: &BeatmapSetMetadata) -> Value {
    let mut body = json!({
        "id": set.beatmapset_id.get(),
        "status": status_string(set.status),
        "online_offset": 0,
    });
    if let Some(submitted) = set.submitted_date {
        body["submitted_date"] = json!(format!(
            "{}+00:00",
            crate::me::unix_to_iso(submitted.unix())
        ));
    }
    body["ranked_date"] = set
        .ranked_date
        .map(|t| json!(format!("{}+00:00", crate::me::unix_to_iso(t.unix()))))
        .unwrap_or(Value::Null);
    body
}

/// `GET /api/v2/beatmaps/lookup` — resolve one beatmap by online ID or
/// the MD5 checksum of its .osu file.
///
/// Actual-client evidence 2026-12-19: during .osz import the pinned
/// client issues `GET /api/v2/beatmaps/lookup?checksum=<md5>&filename=...`
/// (`APIBeatmapMetadataSource.TryLookup` → `GetBeatmapRequest`) and maps
/// the response onto the imported difficulty (online ID, set ID, author,
/// status, checksum, timestamps). Without a successful lookup the
/// imported beatmap keeps no online ID, `SoloPlayer.CreateTokenRequest`
/// returns null (`OnlineID <= 0`), and no score token is ever requested
/// — observed live: "No token, skipping score submission".
///
/// Response: the `APIBeatmap` subset Nagoya can honor, plus the nested
/// `beatmapset` object when the set provider knows the set (the client
/// null-conditionals it, so it may be omitted). Non-nullable client
/// fields are omitted — never null — when unknown.
pub async fn lookup_beatmap(
    State(state): State<Arc<LazerGatewayState>>,
    Query(params): Query<LookupParams>,
) -> Response {
    let Some(provider) = state.beatmaps.as_ref() else {
        return error_response(StatusCode::NOT_FOUND, "beatmap lookup is not configured");
    };

    let metadata = if let Some(id) = params.id {
        let Some(beatmap_id) = BeatmapId::new(id) else {
            return error_response(StatusCode::NOT_FOUND, "beatmap not found");
        };
        match provider.beatmap_by_id(beatmap_id).await {
            Ok(metadata) => metadata,
            Err(err) => return lookup_error(err),
        }
    } else if let Some(checksum) = params.checksum.as_deref() {
        // Bounded parse: an MD5 is exactly 32 hex chars. Anything else
        // cannot name a beatmap; answer not-found like osu-web.
        if checksum.len() != 32 || !checksum.bytes().all(|b| b.is_ascii_hexdigit()) {
            return error_response(StatusCode::NOT_FOUND, "beatmap not found");
        }
        match provider
            .beatmap_by_md5(&checksum.to_ascii_lowercase())
            .await
        {
            Ok(metadata) => metadata,
            Err(err) => return lookup_error(err),
        }
    } else {
        return error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "id or checksum is required",
        );
    };

    let mut body = beatmap_json(&metadata);
    // `last_updated` is a non-nullable DateTimeOffset on the client
    // (APIBeatmap.LastUpdated): omit when unknown, never emit null.
    if let Some(updated) = metadata.last_updated {
        body["last_updated"] = json!(format!("{}+00:00", crate::me::unix_to_iso(updated.unix())));
    }

    // Nested set object and difficulty author, when the set provider
    // knows the set.
    if let Some(sets) = state.beatmap_sets.as_ref() {
        if let Ok(set) = sets.set_by_id(metadata.beatmapset_id).await {
            if let Some(creator) = set.creator_user_id {
                body["user_id"] = json!(creator.get());
            }
            body["beatmapset"] = lookup_set_json(&set);
        }
    }

    (StatusCode::OK, Json(body)).into_response()
}

/// `GET /api/v2/beatmapsets/{id}/download` — the .osz archive.
pub async fn download_beatmapset(
    State(state): State<Arc<LazerGatewayState>>,
    Path(set_id): Path<u64>,
) -> Response {
    let (sets, _) = match beatmap_services(&state) {
        Ok(services) => services,
        Err(response) => return response,
    };
    let Some(set_id) = BeatmapsetId::new(set_id) else {
        return error_response(StatusCode::NOT_FOUND, "beatmapset not found");
    };
    match sets.download(set_id).await {
        Ok(bytes) => {
            let mut response = (StatusCode::OK, bytes).into_response();
            response.headers_mut().insert(
                axum::http::header::CONTENT_TYPE,
                axum::http::HeaderValue::from_static("application/octet-stream"),
            );
            response.headers_mut().insert(
                axum::http::header::CONTENT_DISPOSITION,
                axum::http::HeaderValue::from_str(&format!(
                    "attachment; filename=\"{set_id}.osz\""
                ))
                .unwrap_or_else(|_| axum::http::HeaderValue::from_static("attachment")),
            );
            response
        }
        Err(err) => lookup_error(err),
    }
}

#[derive(Debug, Deserialize)]
pub struct ScoresParams {
    #[serde(rename = "type")]
    scope: Option<String>,
    mode: Option<String>,
    #[serde(rename = "mods[]", default)]
    mods: Vec<String>,
    limit: Option<u32>,
    #[allow(dead_code)]
    legacy_only: Option<String>,
}

/// `GET /api/v2/beatmaps/{id}/scores` — the beatmap leaderboard with
/// the caller's personal best (`user_score`).
pub async fn get_beatmap_scores(
    State(state): State<Arc<LazerGatewayState>>,
    Path(beatmap_id): Path<u64>,
    Query(params): Query<ScoresParams>,
    headers: HeaderMap,
) -> Response {
    let user_id = match crate::scores::authenticate(&state, &headers).await {
        Ok(user_id) => user_id,
        Err(response) => return response,
    };
    let (sets, ranking) = match beatmap_services(&state) {
        Ok(services) => services,
        Err(response) => return response,
    };
    let _ = sets;

    // The pinned client always sends a current x-api-version; older or
    // absent versions would need the legacy score shape, which Nagoya
    // does not emit — fail honestly instead of sending a shape the
    // client cannot read.
    let api_version = headers
        .get("x-api-version")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<i64>().ok());
    if api_version
        .map(|v| v < CURRENT_SCORE_API_VERSION)
        .unwrap_or(true)
    {
        return error_response(
            StatusCode::BAD_REQUEST,
            "legacy score format (x-api-version < 20220705) is not supported",
        );
    }

    // Scopes and filters Nagoya cannot honor honestly are rejected
    // rather than answered with unfiltered data.
    if params
        .scope
        .as_deref()
        .map(|s| s != "global")
        .unwrap_or(false)
    {
        return error_response(
            StatusCode::BAD_REQUEST,
            "only the global leaderboard scope is supported",
        );
    }
    if !params.mods.is_empty() {
        return error_response(
            StatusCode::BAD_REQUEST,
            "mod-filtered leaderboards are not supported",
        );
    }

    let Some(beatmap_id) = BeatmapId::new(beatmap_id) else {
        return error_response(StatusCode::NOT_FOUND, "beatmap not found");
    };
    let score_services = match state.score_services.as_ref() {
        Some(services) => services,
        None => return error_response(StatusCode::NOT_FOUND, "score submission is not configured"),
    };
    let metadata = match score_services.beatmaps.beatmap_by_id(beatmap_id).await {
        Ok(metadata) => metadata,
        Err(err) => return lookup_error(err),
    };

    // Convert leaderboards are not supported (exact-ruleset policy,
    // documented): a mismatched mode has no scores.
    if let Some(mode) = params.mode.as_deref() {
        match ruleset_from_short_name(mode) {
            Some(ruleset) if ruleset == metadata.ruleset => {}
            Some(_) => {
                return (
                    StatusCode::OK,
                    Json(json!({ "scores": [], "score_count": 0 })),
                )
                    .into_response()
            }
            None => return error_response(StatusCode::UNPROCESSABLE_ENTITY, "unknown mode"),
        }
    }

    // Unranked beatmaps have no leaderboard (osu-web early response).
    if !metadata.status.is_ranked_like() {
        return (StatusCode::OK, Json(json!({ "scores": [] }))).into_response();
    }

    let limit = params.limit.unwrap_or(50).clamp(1, 100);
    let page = match ranking
        .leaderboard(
            beatmap_id,
            metadata.ruleset,
            RankingCategory::Vanilla,
            RankingPartition::Lazer,
            PageRequest { offset: 0, limit },
        )
        .await
    {
        Ok(page) => page,
        Err(err) => {
            debug!(%err, "leaderboard query failed");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };

    let mut scores_json = Vec::with_capacity(page.items.len());
    for entry in &page.items {
        scores_json.push(score_json(&state, &entry.score, Some(entry.position)).await);
    }

    // The caller's personal best with its position (`user_score`).
    let user_score = match ranking
        .player_best(
            user_id,
            beatmap_id,
            metadata.ruleset,
            RankingCategory::Vanilla,
            RankingPartition::Lazer,
        )
        .await
    {
        Ok(Some(best)) => {
            let position = page
                .items
                .iter()
                .find(|entry| entry.score.id == best.id)
                .map(|entry| entry.position);
            Some(json!({
                "position": position,
                "score": score_json(&state, &best, position).await,
            }))
        }
        Ok(None) => None,
        Err(err) => {
            debug!(%err, "player best query failed");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };

    let mut body = json!({
        "scores": scores_json,
        "score_count": page.total,
    });
    if let Some(user_score) = user_score {
        body["user_score"] = user_score;
    }
    (StatusCode::OK, Json(body)).into_response()
}

/// A score object in the **current** (x-api-version ≥ 20220705)
/// format — the shape the pinned client deserializes
/// (`SoloScoreInfo`/`MultiplayerScore`).
async fn score_json(state: &LazerGatewayState, score: &Score, position: Option<u32>) -> Value {
    let mods: Vec<Value> = match &score.mods {
        ModConfiguration::Lazer { acronyms } => {
            acronyms.iter().map(|a| json!({ "acronym": a })).collect()
        }
        ModConfiguration::Stable { legacy_bits } => {
            vec![json!({ "acronym": format!("legacy:{legacy_bits:#x}") })]
        }
    };
    let mut body = json!({
        "id": score.id.0,
        "user_id": score.user_id.get(),
        "beatmap_id": score.beatmap_id.get(),
        "ruleset_id": score.ruleset.stable_mode_byte(),
        "accuracy": score.accuracy_percent / 100.0,
        "max_combo": score.client_max_combo,
        "total_score": score.client_total_score,
        "mods": mods,
        "statistics": crate::scores::statistics_response(score),
        "passed": score.passed,
        "rank": score.grade.as_lazer_str(),
        "ranked": score.competitive,
        "preserve": false,
        "processed": true,
        "type": "solo",
        "has_replay": score.replay.is_some(),
        "replay": score.replay.is_some(),
        "is_perfect_combo": score.perfect,
        "legacy_perfect": score.perfect,
        "started_at": format!("{}+00:00", crate::me::unix_to_iso(score.submitted_at.unix())),
        "ended_at": format!("{}+00:00", crate::me::unix_to_iso(score.submitted_at.unix())),
        "current_user_attributes": { "pin": Value::Null },
        "position": position,
    });
    if let Some(perf) = &score.performance {
        body["pp"] = json!(perf.pp);
    }
    // The `user` include the leaderboard requests
    // (`BeatmapsController@scores` includes user, user.country,
    // user.cover, user.team). Nagoya honors the compact subset;
    // country/team/cover are omitted (no geolocation or team data).
    if let Ok(Some(user)) = state.accounts.find_user(score.user_id).await {
        body["user"] = json!({
            "id": user.id.get(),
            "username": user.username.as_str(),
            "avatar_url": format!("https://a.ppy.sh/{}", user.id.get()),
            "is_active": true,
            "is_bot": false,
            "is_deleted": false,
            "is_online": state.presence.get(user.id).is_some(),
            "is_supporter": user
                .privileges
                .contains(nagoya_domain::ClientPrivileges::SUPPORTER),
            "pm_friends_only": false,
            "profile_colour": Value::Null,
            "last_visit": Value::Null,
            "country": Value::Null,
            "cover": { "custom_url": Value::Null, "url": Value::Null, "id": Value::Null },
            "team": Value::Null,
        });
    }
    body
}
