//! Lazer solo score submission endpoints.
//!
//! Contract verified against primary evidence (ppy/osu @ `88a1332`,
//! ppy/osu-web @ `110e9d0`; see docs/protocol/score-submission.md):
//!
//! - `POST /api/v2/beatmaps/{beatmap}/solo/scores`
//!   (`CreateSoloScoreRequest` → osu-web `ScoreTokensController@store`):
//!   form parameters `version_hash`, `beatmap_hash`, `ruleset_id`;
//!   response `{beatmap_id, created_at, id, playlist_item_id, user_id}`.
//!   Nagoya validates the beatmap checksum exactly
//!   (`ScoreToken::assertValid`) and requires the ruleset to match the
//!   beatmap (stricter than osu-web's convert allowance — documented).
//! - `PUT /api/v2/beatmaps/{beatmap}/solo/scores/{token}`
//!   (`SubmitSoloScoreRequest` → osu-web `Solo\ScoresController@store`):
//!   raw JSON body with the `SoloScoreInfo.ForSubmission()` field
//!   subset (accuracy, max_combo, maximum_statistics, mods, passed,
//!   rank, statistics, total_score, total_score_without_mods). The
//!   server derives user/beatmap/ruleset from the token and session,
//!   exactly like osu-web. Repeated PUTs with the same token return the
//!   originally stored score (osu-web's `scoreToken->score_id`
//!   idempotency).
//!
//! Pending score tokens live behind the `nagoya_core::ScoreTokenRepository`
//! port (v0.4.1): the in-memory adapter for deterministic development and
//! testing, the PostgreSQL adapter for persistent tokens that survive
//! process restarts (a client retry after a restart can still submit).
//! Replay upload (SignalR `/spectator`) is not implemented in v0.4.1.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use nagoya_auth::SessionToken;
use nagoya_core::ports::{NewScoreToken, ScoreToken, ScoreTokenRepository, TokenConsumeResult};
use nagoya_core::{ScoreService, SubmitError, SubmitOutcome};
use nagoya_domain::{
    BeatmapId, Grade, HitCounts, JudgementStatistics, LazerJudgementStats, ModConfiguration,
    Ruleset, Score, ScoreId, Timestamp, UserId,
};
use nagoya_scoring::ScoreSubmission;
use serde::Deserialize;
use serde_json::{json, Value};
use tracing::debug;

use crate::oauth::LazerGatewayState;

/// The score-submission services attached to the gateway state.
pub struct ScoreServices {
    pub scores: Arc<ScoreService>,
    pub beatmaps: Arc<dyn nagoya_beatmaps::BeatmapProvider>,
    /// Pending score token storage (in-memory or PostgreSQL adapter).
    pub tokens: Arc<dyn ScoreTokenRepository>,
    /// Token lifetime; expired tokens answer 404 like unknown ones.
    pub token_ttl: Duration,
}

/// Body of the token creation request (any honored content type;
/// (`CreateSoloScoreRequest` parameters).
#[derive(Debug, Deserialize)]
pub struct CreateTokenRequest {
    #[allow(dead_code)]
    version_hash: Option<String>,
    beatmap_hash: Option<String>,
    ruleset_id: Option<i64>,
}

/// The JSON body of the score submission PUT
/// (`SoloScoreInfo.ForSubmission()` subset; osu-web
/// `Score::extractParams` accepts exactly these fields).
#[derive(Debug, Deserialize)]
pub struct SubmitScoreRequest {
    #[allow(dead_code)]
    pub(crate) ruleset_id: Option<i64>,
    pub(crate) passed: Option<bool>,
    pub(crate) total_score: Option<i64>,
    #[allow(dead_code)]
    pub(crate) total_score_without_mods: Option<i64>,
    pub(crate) accuracy: Option<f64>,
    pub(crate) max_combo: Option<u32>,
    pub(crate) rank: Option<String>,
    #[serde(default)]
    pub(crate) mods: Vec<ApiMod>,
    #[serde(default)]
    pub(crate) statistics: HashMap<String, u64>,
    #[serde(default)]
    pub(crate) maximum_statistics: HashMap<String, u64>,
}

/// A mod entry (`APIMod`: acronym plus optional settings).
#[derive(Debug, Deserialize)]
pub struct ApiMod {
    pub(crate) acronym: String,
}

/// Authenticate the bearer token and return the session user.
pub(crate) async fn authenticate(
    state: &LazerGatewayState,
    headers: &HeaderMap,
) -> Result<UserId, Response> {
    let Some(token) = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .and_then(SessionToken::parse)
    else {
        return Err(unauthorized());
    };
    match state.sessions.resolve(&token).await {
        Ok(Some(session)) => Ok(session.user_id),
        Ok(None) => Err(unauthorized()),
        Err(err) => {
            debug!(%err, "session resolution failed");
            Err(StatusCode::INTERNAL_SERVER_ERROR.into_response())
        }
    }
}

/// Authenticate a read-only API request from either a bearer token
/// (lazer OAuth) or the browser's HttpOnly session cookie. Used by
/// public-with-viewer read endpoints (such as beatmap leaderboards);
/// state-changing endpoints keep requiring `authenticate`.
pub(crate) async fn authenticate_read(
    state: &LazerGatewayState,
    headers: &HeaderMap,
) -> Result<UserId, Response> {
    match crate::web_auth::resolve_auth(state, headers).await {
        Ok(Some(auth)) => Ok(auth.user_id),
        Ok(None) => Err(unauthorized()),
        Err(status) => Err(status.into_response()),
    }
}

fn unauthorized() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        Json(json!({ "authentication": "basic" })),
    )
        .into_response()
}

fn error_response(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

fn score_services(state: &LazerGatewayState) -> Result<&Arc<ScoreServices>, Response> {
    state
        .score_services
        .as_ref()
        .ok_or_else(|| error_response(StatusCode::NOT_FOUND, "score submission is not configured"))
}

/// `POST /api/v2/beatmaps/{beatmap_id}/solo/scores` — create a score
/// token.
///
/// The pinned client sends this request as `multipart/form-data`
/// (osu.Framework `WebRequest.AddParameter`; observed 2026-12-19 — the
/// urlencoded-only extractor answered 415 and the client showed
/// "SCORE WILL NOT BE SUBMITTED: UnsupportedMediaType"), so the body
/// is parsed through the shared parameter helper which honors
/// multipart, urlencoded and JSON bodies.
pub async fn create_token_endpoint(
    State(state): State<Arc<LazerGatewayState>>,
    Path(beatmap_id): Path<u64>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    let user_id = match authenticate(&state, &headers).await {
        Ok(user_id) => user_id,
        Err(response) => return response,
    };
    let services = match score_services(&state) {
        Ok(services) => services,
        Err(response) => return response,
    };
    let Some(beatmap_id) = BeatmapId::new(beatmap_id) else {
        return error_response(StatusCode::NOT_FOUND, "beatmap not found");
    };

    // Parse the three honored fields from whichever body shape the
    // client used (bounded by the shared helper).
    let params = crate::params::body_params(&headers, body).await;
    let request = CreateTokenRequest {
        version_hash: params.get("version_hash").cloned(),
        beatmap_hash: params.get("beatmap_hash").cloned(),
        ruleset_id: params.get("ruleset_id").and_then(|v| v.parse().ok()),
    };

    // Beatmap lookup and checksum validation
    // (osu-web `ScoreToken::assertValid`: exact checksum equality).
    let metadata = match services.beatmaps.beatmap_by_id(beatmap_id).await {
        Ok(metadata) => metadata,
        Err(nagoya_beatmaps::BeatmapLookupError::Unknown) => {
            return error_response(StatusCode::NOT_FOUND, "beatmap not found")
        }
        Err(nagoya_beatmaps::BeatmapLookupError::Unavailable(message)) => {
            debug!(%message, "beatmap provider unavailable");
            return error_response(
                StatusCode::SERVICE_UNAVAILABLE,
                "beatmap provider unavailable",
            );
        }
    };
    let Some(beatmap_hash) = request.beatmap_hash else {
        return error_response(StatusCode::UNPROCESSABLE_ENTITY, "beatmap_hash is required");
    };
    if !beatmap_hash.eq_ignore_ascii_case(&metadata.md5) {
        return error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "beatmap hash does not match the official checksum",
        );
    }
    let Some(ruleset_id) = request.ruleset_id else {
        return error_response(StatusCode::UNPROCESSABLE_ENTITY, "ruleset_id is required");
    };
    let ruleset = match ruleset_id {
        0 => Ruleset::Osu,
        1 => Ruleset::Taiko,
        2 => Ruleset::Catch,
        3 => Ruleset::Mania,
        _ => {
            return error_response(StatusCode::UNPROCESSABLE_ENTITY, "unknown ruleset_id");
        }
    };
    // Nagoya requires an exact ruleset match (osu-web additionally
    // allows converts; documented difference).
    if ruleset != metadata.ruleset {
        return error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "ruleset does not match the beatmap",
        );
    }

    let now = Timestamp::now();
    let token = match services
        .tokens
        .create_token(&NewScoreToken {
            user_id,
            beatmap_id,
            ruleset,
            created_at: now,
            expires_at: Timestamp::from_unix(now.unix() + services.token_ttl.as_secs() as i64),
        })
        .await
    {
        Ok(token) => token,
        Err(err) => {
            debug!(%err, "score token creation failed");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    let token_id = token.id;
    (
        StatusCode::OK,
        Json(json!({
            "beatmap_id": beatmap_id.get(),
            "created_at": format!("{}+00:00", iso_now()),
            "id": token_id,
            "playlist_item_id": Value::Null,
            "user_id": user_id.get(),
        })),
    )
        .into_response()
}

/// `PUT /api/v2/beatmaps/{beatmap_id}/solo/scores/{token}` — submit the
/// score for a token.
pub async fn submit_score_endpoint(
    State(state): State<Arc<LazerGatewayState>>,
    Path((beatmap_id, token_id)): Path<(u64, u64)>,
    headers: HeaderMap,
    Json(request): Json<SubmitScoreRequest>,
) -> Response {
    let user_id = match authenticate(&state, &headers).await {
        Ok(user_id) => user_id,
        Err(response) => return response,
    };
    let services = match score_services(&state) {
        Ok(services) => services,
        Err(response) => return response,
    };
    let Some(beatmap_id) = BeatmapId::new(beatmap_id) else {
        return error_response(StatusCode::NOT_FOUND, "beatmap not found");
    };

    // Token validation: exists and belongs to this user and beatmap
    // (osu-web locks the token row constrained by beatmap + user).
    let token = match services.tokens.find_token(token_id).await {
        Ok(Some(token)) => token,
        Ok(None) => return error_response(StatusCode::NOT_FOUND, "score token not found"),
        Err(err) => {
            debug!(%err, "score token lookup failed");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    if token.user_id != user_id || token.beatmap_id != beatmap_id {
        return error_response(StatusCode::NOT_FOUND, "score token not found");
    }

    // Idempotent replay: a consumed token returns the originally
    // stored score (osu-web's `scoreToken->score_id` idempotency).
    // This stays available after expiry — the score is already
    // recorded; no new submission is possible either way.
    if let Some(score_id) = token.score_id {
        return match services.scores.find_score(score_id).await {
            Ok(Some(score)) => (StatusCode::OK, Json(score_response(&score))).into_response(),
            Ok(None) => error_response(StatusCode::NOT_FOUND, "score not found"),
            Err(err) => {
                debug!(%err, "score lookup failed");
                StatusCode::INTERNAL_SERVER_ERROR.into_response()
            }
        };
    }

    // New submission: the token must be pending and unexpired.
    // Expired tokens answer 404 like unknown ones.
    if !token.is_live(Timestamp::now()) {
        return error_response(StatusCode::NOT_FOUND, "score token not found");
    }

    let outcome = match submit_for_token(&state, services, user_id, &token, request).await {
        Ok(outcome) => outcome,
        Err(response) => return response,
    };
    consume_token_best_effort(services, token_id, outcome.score.id).await;
    (StatusCode::OK, Json(score_response(&outcome.score))).into_response()
}

/// Mark a pending token consumed by the recorded score (best effort;
/// callers still return the recorded score on failure, and a retry
/// remains idempotent through the submission key).
pub(crate) async fn consume_token_best_effort(
    services: &ScoreServices,
    token_id: u64,
    score_id: ScoreId,
) {
    match services.tokens.consume_token(token_id, score_id).await {
        Ok(TokenConsumeResult::Consumed) => {}
        Ok(TokenConsumeResult::AlreadyConsumed { score_id: other }) => {
            if other != score_id {
                debug!(
                    token = token_id,
                    consumed_by = other.0,
                    score = score_id.0,
                    "token consumed by a different score"
                );
            }
        }
        Ok(TokenConsumeResult::NotPending) => {
            debug!(token = token_id, "token not pending after submission");
        }
        Err(err) => {
            debug!(%err, "token consumption failed after submission");
        }
    }
}

/// Validate a score submission body against the token and store the
/// score through the shared score service. Shared by solo and room
/// playlist score submission endpoints.
pub(crate) async fn submit_for_token(
    state: &LazerGatewayState,
    services: &Arc<ScoreServices>,
    user_id: UserId,
    token: &ScoreToken,
    request: SubmitScoreRequest,
) -> Result<SubmitOutcome, Response> {
    // Field validation (osu-web `Score::assertCompleted` subset).
    let Some(passed) = request.passed else {
        return Err(error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "passed is required",
        ));
    };
    let Some(total_score) = request.total_score else {
        return Err(error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "total_score is required",
        ));
    };
    if passed && !(1..=2_147_483_647).contains(&total_score) {
        return Err(error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "total_score out of range",
        ));
    }
    let Some(accuracy) = request.accuracy else {
        return Err(error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "accuracy is required",
        ));
    };
    if !(0.0..=1.0).contains(&accuracy) {
        return Err(error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "accuracy out of range",
        ));
    }
    let Some(max_combo) = request.max_combo else {
        return Err(error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "max_combo is required",
        ));
    };
    let Some(rank) = request.rank else {
        return Err(error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "rank is required",
        ));
    };
    let Some(grade) = Grade::parse_lazer(&rank) else {
        return Err(error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "unknown rank",
        ));
    };
    if request.statistics.is_empty() {
        return Err(error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "statistics must not be empty",
        ));
    }

    // Map the lazer statistics onto domain judgement counts.
    let (counts, cross_checkable) = map_statistics(token.ruleset, &request.statistics);
    // Preserve the full submitted judgement statistics (achieved +
    // maximum results) as the server-side verification evidence
    // (v0.4.1): together with the ruleset judgement weights they
    // determine the accuracy exactly. Unknown result names or
    // overflowing counts mark the evidence incomplete — validation
    // then falls back to the unverified path instead of trusting
    // partial data.
    let (statistics, statistics_complete) = JudgementStatistics::from_wire_map(&request.statistics);
    let (maximum_statistics, maximum_complete) =
        JudgementStatistics::from_wire_map(&request.maximum_statistics);
    let judgement_stats = LazerJudgementStats {
        statistics,
        maximum_statistics,
        complete: statistics_complete && maximum_complete,
    };
    let mods = ModConfiguration::Lazer {
        acronyms: request.mods.iter().map(|m| m.acronym.clone()).collect(),
    };

    let submission = ScoreSubmission {
        submission_key: token.id.to_string(),
        user_id,
        beatmap_id: token.beatmap_id,
        beatmap_md5: String::new(), // resolved below from the token's beatmap
        ruleset: token.ruleset,
        mods,
        client_kind: nagoya_domain::ClientKind::Lazer {
            version: state.client_version.clone(),
        },
        counts,
        judgement_stats: Some(judgement_stats),
        total_score,
        max_combo,
        perfect: false,
        passed,
        grade: if passed { grade } else { Grade::F },
        client_accuracy: Some(accuracy * 100.0),
        accuracy_cross_checkable: cross_checkable,
        submitted_at: Timestamp::now(),
    };

    // The submission's beatmap md5 comes from the official metadata
    // (the token was created against a checksum-verified beatmap).
    let metadata = match services.beatmaps.beatmap_by_id(token.beatmap_id).await {
        Ok(metadata) => metadata,
        Err(_) => return Err(error_response(StatusCode::NOT_FOUND, "beatmap not found")),
    };
    let submission = ScoreSubmission {
        beatmap_md5: metadata.md5.clone(),
        ..submission
    };

    match services.scores.submit(user_id, submission).await {
        Ok(outcome) => Ok(outcome),
        Err(SubmitError::Rejected(err)) => Err(error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            &err.to_string(),
        )),
        Err(SubmitError::BeatmapUnknown) => {
            Err(error_response(StatusCode::NOT_FOUND, "beatmap not found"))
        }
        Err(SubmitError::BeatmapUnavailable(message)) => {
            debug!(%message, "beatmap provider unavailable");
            Err(error_response(
                StatusCode::SERVICE_UNAVAILABLE,
                "beatmap provider unavailable",
            ))
        }
        Err(SubmitError::Storage(err)) => {
            debug!(%err, "score storage failed");
            Err(StatusCode::INTERNAL_SERVER_ERROR.into_response())
        }
    }
}

/// Map lazer statistics (HitResult EnumMember names) onto domain
/// judgement counts.
///
/// Returns the counts and whether the client-reported accuracy is fully
/// determined by them. osu!/taiko scores carrying slider-tick
/// statistics are NOT cross-checkable (lazer accuracy also depends on
/// tick judgements this domain does not model) — such scores are
/// recorded with client-reported accuracy and are not competitive.
pub fn map_statistics(ruleset: Ruleset, stats: &HashMap<String, u64>) -> (HitCounts, bool) {
    let get = |key: &str| stats.get(key).copied().unwrap_or(0);
    let tick_keys = [
        "large_tick_hit",
        "small_tick_hit",
        "slider_end_hit",
        "large_tick_miss",
        "small_tick_miss",
        "slider_end_miss",
    ];
    let has_ticks = tick_keys.iter().any(|k| get(k) > 0);
    match ruleset {
        Ruleset::Osu => (
            HitCounts {
                n300: get("great") as u32,
                n100: get("ok") as u32,
                n50: get("meh") as u32,
                n_geki: 0,
                n_katu: 0,
                n_miss: get("miss") as u32,
            },
            !has_ticks,
        ),
        Ruleset::Taiko => (
            HitCounts {
                n300: get("great") as u32,
                n100: get("ok") as u32,
                n50: 0,
                n_geki: 0,
                n_katu: 0,
                n_miss: get("miss") as u32,
            },
            !has_ticks,
        ),
        Ruleset::Catch => (
            HitCounts {
                n300: get("great") as u32,
                n100: get("large_tick_hit") as u32,
                n50: get("small_tick_hit") as u32,
                n_geki: 0,
                n_katu: get("small_tick_miss") as u32,
                n_miss: (get("miss") + get("large_tick_miss")) as u32,
            },
            true,
        ),
        Ruleset::Mania => (
            HitCounts {
                n300: get("great") as u32,
                n100: get("ok") as u32,
                n50: get("meh") as u32,
                n_geki: get("perfect") as u32,
                n_katu: get("good") as u32,
                n_miss: get("miss") as u32,
            },
            true,
        ),
    }
}

/// The score response JSON (osu-web `ScoreTransformer` subset Nagoya
/// can honor honestly).
fn score_response(score: &Score) -> Value {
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
        "statistics": statistics_response(score),
        "passed": score.passed,
        "rank": score.grade.as_lazer_str(),
        "ranked": score.competitive,
        "processed": true,
        "has_replay": score.replay.is_some(),
        "preserve": false,
        "type": "solo",
    });
    if let Some(perf) = &score.performance {
        body["pp"] = json!(perf.pp);
    }
    body
}

/// Reconstruct the statistics object from domain counts, preferring
/// the persisted full lazer judgement statistics (v0.4.1) when present.
pub(crate) fn statistics_response(score: &Score) -> Value {
    if let Some(stats) = &score.judgement_stats {
        let mut map = serde_json::Map::new();
        for (result, count) in stats.statistics.iter() {
            if count > 0 {
                map.insert(result.as_str().to_owned(), json!(count));
            }
        }
        return Value::Object(map);
    }
    let c = &score.counts;
    match score.ruleset {
        Ruleset::Osu => json!({
            "great": c.n300, "ok": c.n100, "meh": c.n50, "miss": c.n_miss,
        }),
        Ruleset::Taiko => json!({
            "great": c.n300, "ok": c.n100, "miss": c.n_miss,
        }),
        Ruleset::Catch => json!({
            "great": c.n300, "large_tick_hit": c.n100, "small_tick_hit": c.n50,
            "small_tick_miss": c.n_katu, "miss": c.n_miss,
        }),
        Ruleset::Mania => json!({
            "perfect": c.n_geki, "great": c.n300, "good": c.n_katu,
            "ok": c.n100, "meh": c.n50, "miss": c.n_miss,
        }),
    }
}

/// Current time as an ISO-8601 date (UTC), without external deps.
fn iso_now() -> String {
    let secs = Timestamp::now().unix();
    let days = secs.div_euclid(86_400);
    let secs_of_day = secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = secs_of_day / 3600;
    let minute = (secs_of_day % 3600) / 60;
    let second = secs_of_day % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}")
}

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

/// `GET /api/v2/scores/{score_id}/download` — replay download (v0.4.1;
/// `DownloadReplayRequest`, osu-web `ScoresController@download`).
///
/// Authorization: any authenticated user may download a replay that
/// exists (osu-web's API behavior; view-count bookkeeping is not
/// replicated). 404 when the score has no replay or the blob is
/// missing/corrupt — the service re-synchronizes the score record in
/// that case, so `has_replay` never keeps claiming an inaccessible
/// replay. 404 when the replay service is not configured.
pub async fn download_replay_endpoint(
    State(state): State<Arc<LazerGatewayState>>,
    Path(score_id): Path<u64>,
    headers: HeaderMap,
) -> Response {
    if let Err(response) = authenticate(&state, &headers).await {
        return response;
    }
    let Some(replays) = state.replays.as_ref() else {
        return error_response(StatusCode::NOT_FOUND, "replay not found");
    };
    let score_id = ScoreId(score_id);
    match replays.get_replay(score_id).await {
        Ok(Some((reference, bytes))) => {
            let extension = match reference.format {
                nagoya_domain::ReplayFormat::StableOsr => "osr",
                nagoya_domain::ReplayFormat::LazerJson => "json",
            };
            let mut response = Response::new(axum::body::Body::from(bytes));
            *response.status_mut() = StatusCode::OK;
            let headers = response.headers_mut();
            headers.insert(
                axum::http::header::CONTENT_TYPE,
                "application/octet-stream".parse().unwrap(),
            );
            headers.insert(
                axum::http::header::CONTENT_DISPOSITION,
                format!(
                    "attachment; filename=\"{score_id}.{extension}\"",
                    score_id = score_id.0
                )
                .parse()
                .unwrap(),
            );
            response
        }
        Ok(None) => error_response(StatusCode::NOT_FOUND, "replay not found"),
        Err(nagoya_core::ReplayError::ScoreNotFound(_)) => {
            error_response(StatusCode::NOT_FOUND, "score not found")
        }
        Err(err) => {
            debug!(%err, "replay download failed");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

/// `GET /api/v2/scores/{score}` — score details (v0.5.0).
///
/// Contract: ppy/osu-web @ `110e9d0` `ScoresController@show`
/// (`Route::get('{score}', 'ScoresController@show')`) returning the
/// `ScoreTransformer` item with `beatmap`, `beatmapset`, `user` and
/// `rank_global` includes; ppy/osu @ `88a1332` `SoloScoreInfo` shape
/// (the current x-api-version format, shared with the leaderboard).
/// Authentication is required (osu-web scopes the query to visible
/// users); restricted owners' scores answer 404 (treated as
/// nonexistent). `rank_global` is the score's real leaderboard
/// position; replay availability reflects stored replay metadata only.
pub async fn get_score_endpoint(
    State(state): State<Arc<LazerGatewayState>>,
    Path(score_id): Path<u64>,
    headers: HeaderMap,
) -> Response {
    let viewer = match authenticate(&state, &headers).await {
        Ok(user_id) => user_id,
        Err(response) => return response,
    };
    let score_id = ScoreId(score_id);
    let Some(ranking) = state.ranking.as_ref() else {
        return error_response(StatusCode::NOT_FOUND, "rankings are not configured");
    };
    let score = match ranking.find_score(score_id).await {
        Ok(Some(score)) => score,
        Ok(None) => return error_response(StatusCode::NOT_FOUND, "score not found"),
        Err(err) => {
            debug!(%err, "score lookup failed");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    // Visibility: restricted owners are treated as nonexistent.
    match state.accounts.find_user(score.user_id).await {
        Ok(Some(user)) if !user.restricted => {}
        _ => return error_response(StatusCode::NOT_FOUND, "score not found"),
    }

    let position = match ranking.score_position(score_id).await {
        Ok(position) => position,
        Err(err) => {
            debug!(%err, "score position query failed");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    let mut body = crate::models::score_json(
        &state,
        &score,
        &crate::models::ScoreJsonOptions {
            position,
            viewer: Some(viewer),
            include_beatmap: true,
            include_beatmapset: true,
        },
    )
    .await;
    // `rank_global` include (osu-web ScoresController@show).
    body["rank_global"] = json!(position);
    (StatusCode::OK, Json(body)).into_response()
}

/// `PUT /api/v2/score-pins/{score}` — pin a score to the caller's
/// profile (v0.5.0).
///
/// Contract: ppy/osu-web @ `110e9d0` `ScorePinsController@store`
/// (`Route::put('/', 'ScorePinsController@store')` under
/// `score-pins/{score}`): 422 when the score does not exist, 403 when
/// the caller does not own it (`priv_check('ScorePin', ...)`), 204 No
/// Content on success. Pinning is idempotent.
pub async fn pin_score_endpoint(
    State(state): State<Arc<LazerGatewayState>>,
    Path(score_id): Path<u64>,
    headers: HeaderMap,
) -> Response {
    set_pin(state, score_id, &headers, true).await
}

/// `DELETE /api/v2/score-pins/{score}` — unpin a score (v0.5.0).
///
/// Contract: ppy/osu-web @ `110e9d0` `ScorePinsController@destroy`:
/// 204 No Content; the delete is scoped to the caller's own pins, so
/// unpinning a score the caller never pinned is a no-op 204.
pub async fn unpin_score_endpoint(
    State(state): State<Arc<LazerGatewayState>>,
    Path(score_id): Path<u64>,
    headers: HeaderMap,
) -> Response {
    set_pin(state, score_id, &headers, false).await
}

/// The shared pin/unpin implementation.
async fn set_pin(
    state: Arc<LazerGatewayState>,
    score_id: u64,
    headers: &HeaderMap,
    pinned: bool,
) -> Response {
    let user_id = match authenticate(&state, headers).await {
        Ok(user_id) => user_id,
        Err(response) => return response,
    };
    let Some(ranking) = state.ranking.as_ref() else {
        return error_response(StatusCode::NOT_FOUND, "rankings are not configured");
    };
    let score_id = ScoreId(score_id);
    // Distinguish unknown score (422) from foreign score (403), like
    // osu-web's store.
    let owner = match ranking.find_score(score_id).await {
        Ok(Some(score)) => Some(score.user_id),
        Ok(None) => None,
        Err(err) => {
            debug!(%err, "score lookup failed");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    let Some(owner) = owner else {
        return error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "specified score couldn't be found",
        );
    };
    if pinned && owner != user_id {
        return error_response(StatusCode::FORBIDDEN, "cannot pin another user's score");
    }
    match ranking.set_score_pinned(user_id, score_id, pinned).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => error_response(StatusCode::FORBIDDEN, "cannot pin another user's score"),
        Err(err) => {
            debug!(%err, "pin update failed");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statistics_mapping_covers_all_rulesets() {
        let stats: HashMap<String, u64> = [
            ("great", 100u64),
            ("ok", 10),
            ("meh", 5),
            ("miss", 2),
            ("perfect", 3),
            ("good", 4),
            ("large_tick_hit", 7),
            ("small_tick_hit", 8),
            ("small_tick_miss", 1),
            ("large_tick_miss", 2),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect();

        let (counts, cross) = map_statistics(Ruleset::Osu, &stats);
        assert_eq!(counts.n300, 100);
        assert_eq!(counts.n100, 10);
        assert_eq!(counts.n50, 5);
        assert_eq!(counts.n_miss, 2);
        assert!(!cross, "osu! tick statistics are not cross-checkable");

        let (counts, cross) = map_statistics(Ruleset::Mania, &stats);
        assert_eq!(counts.n_geki, 3);
        assert_eq!(counts.n_katu, 4);
        assert!(cross);

        let (counts, cross) = map_statistics(Ruleset::Catch, &stats);
        assert_eq!(counts.n100, 7);
        assert_eq!(counts.n50, 8);
        assert_eq!(counts.n_katu, 1);
        assert_eq!(counts.n_miss, 4); // miss + large_tick_miss
        assert!(cross);

        // No ticks → cross-checkable osu! score.
        let plain: HashMap<String, u64> = [("great", 100u64), ("miss", 1)]
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v))
            .collect();
        let (_, cross) = map_statistics(Ruleset::Osu, &plain);
        assert!(cross);
    }
}
