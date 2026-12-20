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
//! Pending score tokens live in a bounded in-memory store
//! ([`ScoreTokenStore`]) — a documented single-instance limitation;
//! replay upload (SignalR `/spectator`) is not implemented in v0.2.0.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use nagoya_auth::SessionToken;
use nagoya_core::{ScoreService, SubmitError};
use nagoya_domain::{
    BeatmapId, Grade, HitCounts, JudgementStatistics, LazerJudgementStats, ModConfiguration,
    Ruleset, Score, ScoreId, Timestamp, UserId,
};
use nagoya_scoring::ScoreSubmission;
use rand::Rng;
use serde::Deserialize;
use serde_json::{json, Value};
use tracing::debug;

use crate::oauth::LazerGatewayState;

/// The score-submission services attached to the gateway state.
pub struct ScoreServices {
    pub scores: Arc<ScoreService>,
    pub beatmaps: Arc<dyn nagoya_beatmaps::BeatmapProvider>,
    pub tokens: ScoreTokenStore,
}

/// A pending solo score token (the idempotency key for submission).
#[derive(Debug, Clone)]
pub struct PendingToken {
    /// The user the token was issued to.
    pub user_id: UserId,
    /// The beatmap the token was issued for.
    pub beatmap_id: BeatmapId,
    /// The ruleset of the play.
    pub ruleset: Ruleset,
    /// When the token was created.
    pub created_at: Timestamp,
    /// Set once the score was submitted; repeated PUTs return the
    /// originally stored score.
    pub score_id: Option<ScoreId>,
}

#[derive(Debug)]
struct TokenInner {
    tokens: HashMap<u64, PendingToken>,
    order: std::collections::VecDeque<u64>,
}

/// A bounded, expiring in-memory store of pending score tokens.
///
/// Single-instance limitation (documented): tokens do not survive a
/// restart and are not shared between instances.
#[derive(Debug)]
pub struct ScoreTokenStore {
    inner: Mutex<TokenInner>,
    ttl: Duration,
    capacity: usize,
}

impl Default for ScoreTokenStore {
    fn default() -> Self {
        Self::new(Duration::from_secs(3600), 4096)
    }
}

impl ScoreTokenStore {
    /// Create a store with the given token TTL and capacity bound.
    pub fn new(ttl: Duration, capacity: usize) -> Self {
        Self {
            inner: Mutex::new(TokenInner {
                tokens: HashMap::new(),
                order: std::collections::VecDeque::new(),
            }),
            ttl,
            capacity: capacity.max(1),
        }
    }

    fn prune_expired(inner: &mut TokenInner, ttl: Duration) {
        let now = Timestamp::now();
        let expiry = ttl.as_secs() as i64;
        inner
            .tokens
            .retain(|_, token| now.unix() - token.created_at.unix() < expiry);
        inner.order.retain(|id| inner.tokens.contains_key(id));
    }

    /// Create a token for a user/beatmap/ruleset; evicts the oldest
    /// entry when at capacity.
    pub fn create(&self, user_id: UserId, beatmap_id: BeatmapId, ruleset: Ruleset) -> u64 {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        Self::prune_expired(&mut inner, self.ttl);
        while inner.tokens.len() >= self.capacity {
            if let Some(oldest) = inner.order.pop_front() {
                inner.tokens.remove(&oldest);
            } else {
                break;
            }
        }
        // The client deserializes the token id into a signed 64-bit
        // long (ppy/osu @ 88a1332 APIScoreToken.ID); a random u64 above
        // Int64::MAX overflows its Newtonsoft reader (actual-client
        // evidence 2026-12-20: "Can not convert from BigInteger to
        // System.Int64" — the token request returned 200 but the client
        // discarded the response and skipped submission). osu-web issues
        // ids within the signed range; do the same.
        let id: u64 = rand::thread_rng().gen_range(1..=i64::MAX as u64);
        inner.tokens.insert(
            id,
            PendingToken {
                user_id,
                beatmap_id,
                ruleset,
                created_at: Timestamp::now(),
                score_id: None,
            },
        );
        inner.order.push_back(id);
        id
    }

    /// Look up a live token.
    pub fn get(&self, id: u64) -> Option<PendingToken> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        Self::prune_expired(&mut inner, self.ttl);
        inner.tokens.get(&id).cloned()
    }

    /// Mark a token as consumed by a stored score (idempotency).
    pub fn mark_submitted(&self, id: u64, score_id: ScoreId) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(token) = inner.tokens.get_mut(&id) {
            token.score_id = Some(score_id);
        }
    }

    /// Number of live tokens (diagnostics/tests).
    pub fn len(&self) -> usize {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        Self::prune_expired(&mut inner, self.ttl);
        inner.tokens.len()
    }

    /// True when no tokens are stored.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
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
    ruleset_id: Option<i64>,
    passed: Option<bool>,
    total_score: Option<i64>,
    #[allow(dead_code)]
    total_score_without_mods: Option<i64>,
    accuracy: Option<f64>,
    max_combo: Option<u32>,
    rank: Option<String>,
    #[serde(default)]
    mods: Vec<ApiMod>,
    #[serde(default)]
    statistics: HashMap<String, u64>,
    #[serde(default)]
    maximum_statistics: HashMap<String, u64>,
}

/// A mod entry (`APIMod`: acronym plus optional settings).
#[derive(Debug, Deserialize)]
pub struct ApiMod {
    acronym: String,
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

    let token_id = services.tokens.create(user_id, beatmap_id, ruleset);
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

    // Token validation: exists, belongs to this user and beatmap
    // (osu-web locks the token row constrained by beatmap + user).
    let Some(token) = services.tokens.get(token_id) else {
        return error_response(StatusCode::NOT_FOUND, "score token not found");
    };
    if token.user_id != user_id || token.beatmap_id != beatmap_id {
        return error_response(StatusCode::NOT_FOUND, "score token not found");
    }

    // Idempotent replay: return the originally stored score.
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

    // Field validation (osu-web `Score::assertCompleted` subset).
    let Some(passed) = request.passed else {
        return error_response(StatusCode::UNPROCESSABLE_ENTITY, "passed is required");
    };
    let Some(total_score) = request.total_score else {
        return error_response(StatusCode::UNPROCESSABLE_ENTITY, "total_score is required");
    };
    if passed && !(1..=2_147_483_647).contains(&total_score) {
        return error_response(StatusCode::UNPROCESSABLE_ENTITY, "total_score out of range");
    }
    let Some(accuracy) = request.accuracy else {
        return error_response(StatusCode::UNPROCESSABLE_ENTITY, "accuracy is required");
    };
    if !(0.0..=1.0).contains(&accuracy) {
        return error_response(StatusCode::UNPROCESSABLE_ENTITY, "accuracy out of range");
    }
    let Some(max_combo) = request.max_combo else {
        return error_response(StatusCode::UNPROCESSABLE_ENTITY, "max_combo is required");
    };
    let Some(rank) = request.rank else {
        return error_response(StatusCode::UNPROCESSABLE_ENTITY, "rank is required");
    };
    let Some(grade) = Grade::parse_lazer(&rank) else {
        return error_response(StatusCode::UNPROCESSABLE_ENTITY, "unknown rank");
    };
    if request.statistics.is_empty() {
        return error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "statistics must not be empty",
        );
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
        submission_key: token_id.to_string(),
        user_id,
        beatmap_id,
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
    let metadata = match services.beatmaps.beatmap_by_id(beatmap_id).await {
        Ok(metadata) => metadata,
        Err(_) => return error_response(StatusCode::NOT_FOUND, "beatmap not found"),
    };
    let submission = ScoreSubmission {
        beatmap_md5: metadata.md5.clone(),
        ..submission
    };

    match services.scores.submit(user_id, submission).await {
        Ok(outcome) => {
            services.tokens.mark_submitted(token_id, outcome.score.id);
            (StatusCode::OK, Json(score_response(&outcome.score))).into_response()
        }
        Err(SubmitError::Rejected(err)) => {
            error_response(StatusCode::UNPROCESSABLE_ENTITY, &err.to_string())
        }
        Err(SubmitError::BeatmapUnknown) => {
            error_response(StatusCode::NOT_FOUND, "beatmap not found")
        }
        Err(SubmitError::BeatmapUnavailable(message)) => {
            debug!(%message, "beatmap provider unavailable");
            error_response(
                StatusCode::SERVICE_UNAVAILABLE,
                "beatmap provider unavailable",
            )
        }
        Err(SubmitError::Storage(err)) => {
            debug!(%err, "score storage failed");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_store_is_bounded_and_expiring() {
        let store = ScoreTokenStore::new(Duration::from_secs(3600), 2);
        let user = UserId::new_trusted(3);
        let beatmap = BeatmapId::new_trusted(75);
        let a = store.create(user, beatmap, Ruleset::Osu);
        let b = store.create(user, beatmap, Ruleset::Osu);
        let c = store.create(user, beatmap, Ruleset::Osu);
        assert_eq!(store.len(), 2, "capacity bound evicts the oldest");
        assert!(store.get(a).is_none());
        assert!(store.get(b).is_some());
        assert!(store.get(c).is_some());

        // Idempotency marker.
        store.mark_submitted(b, ScoreId(42));
        assert_eq!(store.get(b).unwrap().score_id, Some(ScoreId(42)));

        // Expiry.
        let expiring = ScoreTokenStore::new(Duration::ZERO, 10);
        let id = expiring.create(user, beatmap, Ruleset::Osu);
        assert!(expiring.get(id).is_none(), "zero TTL expires immediately");
    }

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
