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
use nagoya_beatmaps::{
    BeatmapLookupError, BeatmapSearchQuery, BeatmapSearchSort, BeatmapSetProvider,
};
use nagoya_core::RankingService;
use nagoya_domain::{
    BeatmapId, BeatmapSetMetadata, BeatmapStatus, BeatmapsetId, RankingCategory, RankingPartition,
    Ruleset,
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
pub(crate) fn beatmap_json(beatmap: &nagoya_domain::BeatmapMetadata) -> Value {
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
///
/// `has_favourited`/`favourite_count` reflect the authenticated
/// viewer's real favourite state when the favourites service is
/// attached (v0.5.0); without a viewer they are honest defaults
/// (false/0 — an anonymous caller has no favourites).
pub(crate) fn beatmap_set_json(set: &BeatmapSetMetadata) -> Value {
    beatmap_set_json_with_favourite(set, false, 0)
}

/// [`beatmap_set_json`] with explicit favourite state (v0.5.0).
pub(crate) fn beatmap_set_json_with_favourite(
    set: &BeatmapSetMetadata,
    has_favourited: bool,
    favourite_count: u64,
) -> Value {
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
        "favourite_count": favourite_count,
        "is_scoreable": set.is_ranked_like(),
        "beatmaps": beatmaps,
        "converts": [],
        "availability": { "download_disabled": false, "more_information": Value::Null },
        "has_favourited": has_favourited,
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
    headers: HeaderMap,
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
    let mut favourites_filter = false;
    let sort = match params.sort.as_deref() {
        None | Some("") | Some("relevance") => None,
        Some("title") => Some(BeatmapSearchSort::Title),
        Some("artist") => Some(BeatmapSearchSort::Artist),
        Some("creator") => Some(BeatmapSearchSort::Creator),
        Some("difficulty") => Some(BeatmapSearchSort::Difficulty),
        Some("ranked") => Some(BeatmapSearchSort::Ranked),
        Some("updated") => Some(BeatmapSearchSort::Updated),
        // rating/plays/favourites/nominations have no honest stored
        // ordering here: fail closed rather than silently ignoring sort.
        Some(_) => {
            debug!("search with unsupported sort; failing closed with an empty result");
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
    };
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
        // Favourites are honored from the caller's real favourite marks
        // (v0.5.0); without an authenticated viewer the filter cannot
        // be evaluated and fails closed (empty result).
        Some("favourites") => {
            favourites_filter = true;
        }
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

    // The optional viewer (search is public): favourite state is
    // honored when a valid bearer token is present, without requiring
    // authentication.
    let viewer = crate::users::optional_viewer(&state, &headers).await;
    // Resolve the favourites filter to explicit set IDs (v0.5.0).
    // Without an authenticated viewer or favourites service the
    // filter cannot be evaluated: fail closed with an empty result.
    let mut set_ids: Option<Vec<BeatmapsetId>> = None;
    let mut viewer_favourites: Option<Vec<BeatmapsetId>> = None;
    if let (Some(viewer), Some(favourites)) = (viewer, state.favourites.as_ref()) {
        match favourites.favourite_set_ids(viewer).await {
            Ok(ids) => {
                if favourites_filter {
                    set_ids = Some(ids.clone());
                }
                viewer_favourites = Some(ids);
            }
            Err(err) => {
                debug!(%err, "favourite lookup failed");
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
        }
    } else if favourites_filter {
        debug!("favourites search filter without an authenticated viewer; failing closed");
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

    let query = BeatmapSearchQuery {
        query: params.q.unwrap_or_default(),
        ruleset,
        statuses,
        featured_artist,
        set_ids,
        sort,
        limit: 50,
        offset,
    };
    let result = match sets.search(&query).await {
        Ok(result) => result,
        Err(err) => return lookup_error(err),
    };

    let mut body = Vec::with_capacity(result.sets.len());
    for set in &result.sets {
        body.push(set_json_for_viewer(&state, set, viewer_favourites.as_deref()).await);
    }
    crate::media::decorate_beatmapsets_covers(&state, &mut body).await;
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
    headers: HeaderMap,
) -> Response {
    let (sets, _) = match beatmap_services(&state) {
        Ok(services) => services,
        Err(response) => return response,
    };
    let Some(set_id) = BeatmapsetId::new(set_id) else {
        return error_response(StatusCode::NOT_FOUND, "beatmapset not found");
    };
    let viewer = crate::users::optional_viewer(&state, &headers).await;
    let viewer_favourites = match (viewer, state.favourites.as_ref()) {
        (Some(viewer), Some(favourites)) => favourites.favourite_set_ids(viewer).await.ok(),
        _ => None,
    };
    match sets.set_by_id(set_id).await {
        Ok(set) => {
            let mut body = set_json_for_viewer(&state, &set, viewer_favourites.as_deref()).await;
            crate::media::decorate_beatmapset_cover(&state, set.beatmapset_id.get(), &mut body)
                .await;
            (StatusCode::OK, Json(body)).into_response()
        }
        Err(err) => lookup_error(err),
    }
}

/// Render a beatmapset with the viewer's real favourite state
/// (v0.5.0): `has_favourited` from the viewer's favourite marks and
/// `favourite_count` from stored favourite rows. Without favourite
/// marks the honest defaults apply (false / 0 — no favourite data
/// exists for the caller).
async fn set_json_for_viewer(
    state: &LazerGatewayState,
    set: &BeatmapSetMetadata,
    viewer_favourites: Option<&[BeatmapsetId]>,
) -> Value {
    let has_favourited = viewer_favourites
        .map(|ids| ids.contains(&set.beatmapset_id))
        .unwrap_or(false);
    let favourite_count = match state.favourites.as_ref() {
        Some(favourites) => favourites
            .favourite_count(set.beatmapset_id)
            .await
            .unwrap_or(0),
        None => 0,
    };
    beatmap_set_json_with_favourite(set, has_favourited, favourite_count)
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

/// Maximum number of IDs honored by the batch endpoint (osu-web
/// `BeatmapsController@index` slices to 50; the client enforces the
/// same bound in `GetBeatmapsRequest`).
const MAX_BATCH_BEATMAP_IDS: usize = 50;

/// Parse `ids[]` values from a raw query string, both raw and
/// percent-encoded bracket keys. `form_urlencoded` would collapse
/// repeated keys, so the pairs are scanned directly; values are
/// integer IDs and malformed entries are ignored (matching osu-web's
/// `get_arr(..., 'get_int')`). The list is bounded to 50 entries.
fn parse_batch_ids(raw_query: Option<&str>) -> Vec<u64> {
    let Some(raw) = raw_query else {
        return Vec::new();
    };
    let mut ids = Vec::new();
    for pair in raw.split('&') {
        let Some((key, value)) = pair.split_once('=') else {
            continue;
        };
        let is_ids_key = key == "ids[]" || key == "ids%5B%5D" || key == "ids%5b%5d" || key == "ids";
        if !is_ids_key {
            continue;
        }
        if let Ok(id) = value.parse::<u64>() {
            if BeatmapId::new(id).is_some() && !ids.contains(&id) {
                ids.push(id);
                if ids.len() >= MAX_BATCH_BEATMAP_IDS {
                    break;
                }
            }
        }
    }
    ids
}

/// `GET /api/v2/beatmaps?ids[]=…` — batch beatmap lookup.
///
/// Contract (ppy/osu @ `88a1332` `GetBeatmapsRequest`/
/// `GetBeatmapsResponse`; ppy/osu-web @ `110e9d0`
/// `BeatmapsController@index`): up to 50 IDs, response
/// `{"beatmaps": [APIBeatmap…]}` ordered by beatmap ID, each carrying
/// the nested `beatmapset` include the client uses to render room and
/// playlist metadata. Unknown IDs are omitted; provider outages fail
/// honestly with 503.
pub async fn get_beatmaps(
    State(state): State<Arc<LazerGatewayState>>,
    axum::extract::RawQuery(raw_query): axum::extract::RawQuery,
) -> Response {
    let Some(provider) = state.beatmaps.as_ref() else {
        return error_response(StatusCode::NOT_FOUND, "beatmap lookup is not configured");
    };
    let mut ids = parse_batch_ids(raw_query.as_deref());
    ids.sort_unstable();

    let mut beatmaps = Vec::with_capacity(ids.len());
    for id in ids {
        let Some(beatmap_id) = BeatmapId::new(id) else {
            continue;
        };
        match provider.beatmap_by_id(beatmap_id).await {
            Ok(metadata) => beatmaps.push(metadata),
            Err(BeatmapLookupError::Unknown) => {}
            Err(err) => return lookup_error(err),
        }
    }
    beatmaps.sort_by_key(|metadata| metadata.beatmap_id.get());

    let mut body = Vec::with_capacity(beatmaps.len());
    for metadata in &beatmaps {
        let mut item = beatmap_json(metadata);
        if let Some(updated) = metadata.last_updated {
            item["last_updated"] =
                json!(format!("{}+00:00", crate::me::unix_to_iso(updated.unix())));
        }
        // The batch response includes the full beatmapset so rooms and
        // playlists can render title/artist/creator metadata.
        if let Some(sets) = state.beatmap_sets.as_ref() {
            if let Ok(set) = sets.set_by_id(metadata.beatmapset_id).await {
                if let Some(creator) = set.creator_user_id {
                    item["user_id"] = json!(creator.get());
                }
                let mut set_json = beatmap_set_json(&set);
                crate::media::decorate_beatmapset_cover(
                    &state,
                    set.beatmapset_id.get(),
                    &mut set_json,
                )
                .await;
                item["beatmapset"] = set_json;
            }
        }
        body.push(item);
    }
    (StatusCode::OK, Json(json!({ "beatmaps": body }))).into_response()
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
    let user_id = match crate::scores::authenticate_read(&state, &headers).await {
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
        scores_json.push(
            crate::models::score_json(
                &state,
                &entry.score,
                &crate::models::ScoreJsonOptions {
                    position: Some(entry.position),
                    viewer: Some(user_id),
                    include_beatmap: false,
                    include_beatmapset: false,
                },
            )
            .await,
        );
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
                "score": crate::models::score_json(
                    &state,
                    &best,
                    &crate::models::ScoreJsonOptions {
                        position,
                        viewer: Some(user_id),
                        include_beatmap: false,
                        include_beatmapset: false,
                    },
                )
                .await,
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

/// `POST /api/v2/beatmapsets/{id}/favourites` — favourite or
/// unfavourite a beatmapset (v0.5.0).
///
/// Contract: ppy/osu @ `88a1332` `PostBeatmapFavouriteRequest`
/// (`Target => $"beatmapsets/{id}/favourites"`, POST parameter
/// `action=favourite|unfavourite`); ppy/osu-web @ `110e9d0`
/// `Beatmapsets\FavouritesController@store` (auth required; unknown
/// set → 404 via `Beatmapset::findOrFail`; response
/// `{favourite_count}`). The action parameter arrives in any honored
/// content type (the pinned client sends multipart/form-data).
pub async fn post_favourite(
    State(state): State<Arc<LazerGatewayState>>,
    Path(set_id): Path<u64>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    let user_id = match crate::scores::authenticate(&state, &headers).await {
        Ok(user_id) => user_id,
        Err(response) => return response,
    };
    let Some(favourites) = state.favourites.as_ref() else {
        return error_response(StatusCode::NOT_FOUND, "favourites are not configured");
    };
    let params = crate::params::body_params(&headers, body).await;
    let favourite = match params.get("action").map(String::as_str) {
        Some("favourite") => true,
        Some("unfavourite") => false,
        _ => {
            return error_response(StatusCode::BAD_REQUEST, "invalid action");
        }
    };
    let Some(set_id) = BeatmapsetId::new(set_id) else {
        return error_response(StatusCode::NOT_FOUND, "beatmapset not found");
    };
    match favourites.set_favourite(user_id, set_id, favourite).await {
        Ok(count) => (StatusCode::OK, Json(json!({ "favourite_count": count }))).into_response(),
        Err(nagoya_core::FavouriteError::UnknownUser) => {
            error_response(StatusCode::NOT_FOUND, "user not found")
        }
        Err(nagoya_core::FavouriteError::UnknownBeatmapset) => {
            error_response(StatusCode::NOT_FOUND, "beatmapset not found")
        }
        Err(nagoya_core::FavouriteError::ProviderUnavailable(message)) => {
            debug!(%message, "beatmapset provider unavailable for favourite");
            error_response(
                StatusCode::SERVICE_UNAVAILABLE,
                "beatmap provider unavailable",
            )
        }
        Err(err) => {
            debug!(%err, "favourite update failed");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

/// `GET /api/v2/me/beatmapset-favourites` — the caller's favourite
/// beatmapset IDs (v0.5.0).
///
/// Contract: ppy/osu @ `88a1332` `GetMyFavouriteBeatmapSetsRequest`
/// (`Target => "me/beatmapset-favourites"`); ppy/osu-web @ `110e9d0`
/// `Account\BeatmapsetFavouritesController@index` (auth required;
/// response `{beatmapset_ids: [...]}`). The list reflects the caller's
/// real stored favourite marks.
pub async fn get_my_favourites(
    State(state): State<Arc<LazerGatewayState>>,
    headers: HeaderMap,
) -> Response {
    let user_id = match crate::scores::authenticate(&state, &headers).await {
        Ok(user_id) => user_id,
        Err(response) => return response,
    };
    let Some(favourites) = state.favourites.as_ref() else {
        return error_response(StatusCode::NOT_FOUND, "favourites are not configured");
    };
    match favourites.favourite_set_ids(user_id).await {
        Ok(ids) => {
            let ids: Vec<u64> = ids.iter().map(|id| id.get()).collect();
            (StatusCode::OK, Json(json!({ "beatmapset_ids": ids }))).into_response()
        }
        Err(err) => {
            debug!(%err, "favourite listing failed");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}
