//! osu!stable web endpoints (`osu.localhost/web/*`) observed missing in
//! the macOS actual-client laboratory (v0.4.2).
//!
//! Contracts are evidenced against the pinned community reference
//! bancho.py @ `f10c03a3969c1b48a0cf9a423384653633c52fba`:
//!
//! - `GET /web/bancho_connect.php` — `app/api/domains/osu.py`
//!   `banchoConnect`: unauthenticated connectivity probe (called before a
//!   session may exist), requires `v`, answers `200` with an empty body.
//! - `GET /web/osu-getfriends.php` — `osuGetFriends`: authenticates the
//!   online stable player (`u` username, `h` password MD5) and returns
//!   the player's friend user IDs joined by `\n`; 401 on auth failure.
//! - `POST /web/osu-getbeatmapinfo.php` — `osuGetBeatmapInfo`: JSON body
//!   `{"Filenames": [...], "Ids": [...]}`; returns one line per resolved
//!   local filename: `{index}|{beatmap_id}|{set_id}|{md5}|{status}|{grades}`
//!   where `status` is the official API status code (0 pending, 1 ranked,
//!   2 approved, 3 qualified, 4 loved) and `grades` are four per-ruleset
//!   grades (`osu`, `taiko`, `fruits`, `mania`; `N` when absent).
//! - `GET /web/osu-osz2-getscores.php` — `getScores`: authenticates the
//!   online stable player (`us`/`ha`) and returns the legacy beatmap
//!   leaderboard for the requested md5/mode/mods, using the shared
//!   `nagoya_core::RankingService` (Stable partition, category-separated;
//!   ADR-0007), plus the player's personal best with rank.
//!
//! All responses are honest: unknown maps get the reference
//! `-1|false` / `1|false` markers, unranked maps `0|false`, scores that
//! cannot be honored (mods/friends/country scopes without shared
//! filtering) get an empty leaderboard, and no fabricated data is
//! emitted. Request parameters and bodies are bounded.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{ConnectInfo, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use nagoya_beatmaps::BeatmapLookupError;
use nagoya_core::AuthError;
use nagoya_domain::{
    BeatmapId, BeatmapMetadata, BeatmapStatus, ClientPrivileges, CredentialKind, GameMode,
    ModConfiguration, RankingCategory, RankingPartition, Ruleset, ScoreId, User, UserId,
};
use serde::Deserialize;
use tracing::{debug, warn};

/// One legacy leaderboard row: score, username, 1-based global rank.
type LegacyLeaderboardRow = (nagoya_domain::Score, String, u32);
/// Rows plus the caller's ranked personal best, or an HTTP error response.
type LegacyLeaderboardResult =
    Result<(Vec<LegacyLeaderboardRow>, Option<LegacyLeaderboardRow>), Response>;

use crate::handler::{client_ip, BanchoGatewayState};

/// Maximum query parameter length accepted by the stable web handlers.
const MAX_QUERY_VALUE_LEN: usize = 512;
/// Maximum filenames/ids accepted in one beatmap-info request.
const MAX_BEATMAP_INFO_ITEMS: usize = 1024;
/// Legacy leaderboard row limit (bancho.py default `limit=50`).
const LEGACY_LEADERBOARD_LIMIT: u32 = 50;

fn bad_request(message: &'static str) -> Response {
    (StatusCode::BAD_REQUEST, message).into_response()
}

fn unauthorized() -> Response {
    StatusCode::UNAUTHORIZED.into_response()
}

fn service_unavailable(message: &'static str) -> Response {
    (StatusCode::SERVICE_UNAVAILABLE, message).into_response()
}

fn text_response(status: StatusCode, body: String) -> Response {
    (
        status,
        [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        body,
    )
        .into_response()
}

/// Authenticate an online stable account for the credential-bearing web
/// endpoints.
///
/// Mirrors bancho.py `BanchoAuthenticationService.authenticate_online_player`:
/// the username + password MD5 must verify against a `StableMd5Hex`
/// account AND the account must currently be online. Verification uses
/// the shared `AccountService` (Argon2id + bounded rate limiter; a
/// successful verification resets its key so normal client traffic is
/// never throttled). The password digest is never logged.
async fn authenticate_online_stable(
    state: &BanchoGatewayState,
    headers: &HeaderMap,
    connect_info: Option<ConnectInfo<SocketAddr>>,
    username: &str,
    password_md5: &str,
) -> Result<User, Response> {
    if username.is_empty()
        || username.len() > 128
        || password_md5.is_empty()
        || password_md5.len() > 128
    {
        return Err(unauthorized());
    }
    let ip = client_ip(
        headers,
        connect_info.map(|ConnectInfo(addr)| addr),
        &state.trusted_proxies,
    );
    let user = match state
        .accounts
        .authenticate(username, password_md5, CredentialKind::StableMd5Hex, &ip)
        .await
    {
        Ok(user) => user,
        Err(AuthError::RateLimited(_)) => return Err(StatusCode::TOO_MANY_REQUESTS.into_response()),
        Err(err) => {
            debug!(%err, "stable web authentication failed");
            return Err(unauthorized());
        }
    };
    // Reference contract: web endpoints only serve an online player.
    if state.presence.get(user.id).is_none() {
        return Err(unauthorized());
    }
    Ok(user)
}

// ---------------------------------------------------------------------------
// /web/bancho_connect.php

#[derive(Debug, Deserialize)]
pub struct BanchoConnectQuery {
    v: String,
    #[allow(dead_code)]
    fail: Option<String>,
    #[allow(dead_code)]
    fx: Option<String>,
    #[allow(dead_code)]
    ch: Option<String>,
    #[allow(dead_code)]
    retry: Option<String>,
}

fn query_values_bounded<'a>(values: impl IntoIterator<Item = &'a String>) -> bool {
    values
        .into_iter()
        .all(|value| value.len() <= MAX_QUERY_VALUE_LEN)
}

/// `GET /web/bancho_connect.php` — connectivity probe called before a
/// session may exist; the reference answers an empty 200 body.
pub async fn bancho_connect(Query(params): Query<BanchoConnectQuery>) -> Response {
    let all = [
        Some(&params.v),
        params.fail.as_ref(),
        params.fx.as_ref(),
        params.ch.as_ref(),
        params.retry.as_ref(),
    ];
    if !query_values_bounded(all.into_iter().flatten()) || params.v.is_empty() {
        return bad_request("invalid bancho_connect parameters");
    }
    StatusCode::OK.into_response()
}

// ---------------------------------------------------------------------------
// /web/osu-getfriends.php

#[derive(Debug, Deserialize)]
pub struct CredentialQuery {
    u: String,
    h: String,
}

/// `GET /web/osu-getfriends.php` — newline-separated friend user IDs.
pub async fn osu_getfriends(
    State(state): State<Arc<BanchoGatewayState>>,
    headers: HeaderMap,
    connect_info: ConnectInfo<SocketAddr>,
    Query(params): Query<CredentialQuery>,
) -> Response {
    let user = match authenticate_online_stable(
        &state,
        &headers,
        Some(connect_info),
        &params.u,
        &params.h,
    )
    .await
    {
        Ok(user) => user,
        Err(response) => return response,
    };
    let Some(social) = &state.social else {
        return text_response(StatusCode::OK, String::new());
    };
    match social.list_friends(user.id).await {
        Ok(friends) => {
            let body = friends
                .iter()
                .map(|entry| entry.user_id.get().to_string())
                .collect::<Vec<_>>()
                .join("\n");
            text_response(StatusCode::OK, body)
        }
        Err(err) => {
            warn!(%err, "osu-getfriends failed");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

// ---------------------------------------------------------------------------
// /web/osu-getbeatmapinfo.php

#[derive(Debug, Deserialize)]
struct BeatmapInfoRequest {
    #[serde(rename = "Filenames")]
    filenames: Vec<String>,
    #[serde(rename = "Ids")]
    ids: Vec<i64>,
}

/// Map a Nagoya beatmap status onto the official osu! API v1 status code
/// used by `osu-getbeatmapinfo.php` (bancho.py
/// `bancho_to_osuapi_status`: Pending 0, Ranked 1, Approved 2,
/// Qualified 3, Loved 4).
fn osuapi_status_code(status: BeatmapStatus) -> u8 {
    match status {
        BeatmapStatus::Graveyard | BeatmapStatus::Wip | BeatmapStatus::Pending => 0,
        BeatmapStatus::Ranked => 1,
        BeatmapStatus::Approved => 2,
        BeatmapStatus::Qualified => 3,
        BeatmapStatus::Loved => 4,
    }
}

/// Map a Nagoya beatmap status onto the stable `RankedStatus` numeric
/// used by `osu-osz2-getscores.php` (bancho.py
/// `RankedStatus`: Pending 0, Ranked 2, Approved 3, Qualified 4, Loved 5).
fn stable_ranked_status_code(status: BeatmapStatus) -> u8 {
    match status {
        BeatmapStatus::Graveyard | BeatmapStatus::Wip | BeatmapStatus::Pending => 0,
        BeatmapStatus::Ranked => 2,
        BeatmapStatus::Approved => 3,
        BeatmapStatus::Qualified => 4,
        BeatmapStatus::Loved => 5,
    }
}

/// The player's best grade per vanilla ruleset on a beatmap (four
/// entries in `Ruleset::ALL` order), via the shared ranking service.
async fn grades_for(
    state: &BanchoGatewayState,
    user_id: UserId,
    beatmap_id: BeatmapId,
) -> [String; 4] {
    let mut grades = [
        "N".to_owned(),
        "N".to_owned(),
        "N".to_owned(),
        "N".to_owned(),
    ];
    let Some(ranking) = &state.ranking else {
        return grades;
    };
    for ruleset in Ruleset::ALL {
        match ranking
            .player_best(
                user_id,
                beatmap_id,
                ruleset,
                RankingCategory::Vanilla,
                RankingPartition::Stable,
            )
            .await
        {
            Ok(Some(score)) => {
                grades[ruleset.stable_mode_byte() as usize] =
                    score.grade.as_stable_str().to_ascii_uppercase();
            }
            Ok(None) => {}
            Err(err) => debug!(%err, ?ruleset, "beatmap info grade lookup failed"),
        }
    }
    grades
}

/// `POST /web/osu-getbeatmapinfo.php` — resolve client-local filenames
/// to online beatmap identity/status/grades.
pub async fn osu_getbeatmapinfo(
    State(state): State<Arc<BanchoGatewayState>>,
    headers: HeaderMap,
    connect_info: ConnectInfo<SocketAddr>,
    Query(params): Query<CredentialQuery>,
    body: Bytes,
) -> Response {
    let user = match authenticate_online_stable(
        &state,
        &headers,
        Some(connect_info),
        &params.u,
        &params.h,
    )
    .await
    {
        Ok(user) => user,
        Err(response) => return response,
    };
    let request: BeatmapInfoRequest = match serde_json::from_slice(&body) {
        Ok(request) => request,
        Err(_) => return bad_request("malformed beatmap info request"),
    };
    if request.filenames.len() > MAX_BEATMAP_INFO_ITEMS
        || request.ids.len() > MAX_BEATMAP_INFO_ITEMS
    {
        return bad_request("too many beatmap info items");
    }
    if request
        .filenames
        .iter()
        .any(|name| name.len() > MAX_QUERY_VALUE_LEN)
    {
        return bad_request("beatmap filename too long");
    }

    let Some(sets) = &state.beatmap_sets else {
        return text_response(StatusCode::OK, String::new());
    };

    let mut lines: Vec<String> = Vec::new();
    for (index, filename) in request.filenames.iter().enumerate() {
        match sets.beatmap_by_filename(filename).await {
            Ok(Some(metadata)) => {
                let grades = grades_for(&state, user.id, metadata.beatmap_id).await;
                lines.push(format!(
                    "{index}|{}|{}|{}|{}|{}",
                    metadata.beatmap_id.get(),
                    metadata.beatmapset_id.get(),
                    metadata.md5,
                    osuapi_status_code(metadata.status),
                    grades.join("|"),
                ));
            }
            Ok(None) => {}
            Err(BeatmapLookupError::Unknown) => {}
            Err(BeatmapLookupError::Unavailable(message)) => {
                warn!(%message, "beatmap info provider unavailable");
                return service_unavailable("beatmap provider unavailable");
            }
        }
    }
    text_response(StatusCode::OK, lines.join("\n"))
}

// ---------------------------------------------------------------------------
// /web/osu-osz2-getscores.php

#[derive(Debug, Deserialize)]
pub struct GetScoresQuery {
    us: String,
    ha: String,
    s: String,
    vv: String,
    v: String,
    c: String,
    f: String,
    m: String,
    i: String,
    mods: String,
    h: String,
    a: String,
}

fn parse_bool_flag(raw: &str) -> Option<bool> {
    match raw.to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Some(true),
        "0" | "false" | "no" | "off" => Some(false),
        _ => None,
    }
}

fn parse_bounded_i64(raw: &str, min: i64, max: i64) -> Option<i64> {
    if raw.is_empty() || raw.len() > 20 {
        return None;
    }
    let value = raw.parse::<i64>().ok()?;
    (min..=max).contains(&value).then_some(value)
}

fn is_md5_hex(raw: &str) -> bool {
    raw.len() == 32 && raw.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Translate the legacy stable leaderboard `m`/`mods` query pair into
/// the Nagoya domain `(ruleset, category)` via the shared wire semantics
/// (`nagoya_domain::GameMode`/`ModConfiguration`). Unsupported
/// combinations (rx!mania, ap!taiko/catch/mania) fall back to Vanilla,
/// matching the reference's mod-bit normalization.
fn resolve_mode_and_category(mode_arg: i64, mods_arg: i64) -> Option<(Ruleset, RankingCategory)> {
    let mode_byte = u8::try_from(mode_arg).ok()?;
    let ruleset = Ruleset::from_stable_mode_byte(mode_byte)?;
    let mods_bits = u32::try_from(mods_arg).ok()?;
    let mod_config = ModConfiguration::Stable {
        legacy_bits: mods_bits,
    };
    let category = match mod_config.ranking_category() {
        Some(category) if GameMode::compose(ruleset, category).is_some() => category,
        _ => RankingCategory::Vanilla,
    };
    Some((ruleset, category))
}

fn legacy_score_row(score: &nagoya_domain::Score, username: &str, rank: u32) -> String {
    format!(
        "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
        score.id.0,
        username,
        score.client_total_score,
        score.client_max_combo,
        score.counts.n50,
        score.counts.n100,
        score.counts.n300,
        score.counts.n_miss,
        score.counts.n_katu,
        score.counts.n_geki,
        u8::from(score.perfect),
        score.mods.stable_bits().unwrap_or(0),
        score.user_id.get(),
        rank,
        score.submitted_at.unix(),
        u8::from(score.replay.is_some()),
    )
}

fn beatmap_full_name(metadata: &BeatmapMetadata) -> String {
    format!(
        "{} - {} [{}]",
        metadata.artist, metadata.title, metadata.version
    )
}

/// Format the legacy leaderboard payload exactly like bancho.py
/// `format_scores_response` @ `f10c03a3`.
fn format_legacy_leaderboard(
    status: BeatmapStatus,
    metadata: &BeatmapMetadata,
    rows: &[(nagoya_domain::Score, String, u32)],
    personal_best: Option<(&nagoya_domain::Score, &str, u32)>,
) -> String {
    let mut lines: Vec<String> = vec![
        format!(
            "{}|false|{}|{}|{}|0|",
            stable_ranked_status_code(status),
            metadata.beatmap_id.get(),
            metadata.beatmapset_id.get(),
            rows.len(),
        ),
        format!(
            "0\n{}\n{}",
            beatmap_full_name(metadata),
            metadata.difficulty_rating
        ),
    ];
    if rows.is_empty() {
        lines.extend([String::new(), String::new()]);
        return lines.join("\n");
    }
    match personal_best {
        Some((score, username, rank)) => {
            lines.push(legacy_score_row(score, username, rank));
        }
        None => lines.push(String::new()),
    }
    for (score, username, rank) in rows {
        lines.push(legacy_score_row(score, username, *rank));
    }
    lines.join("\n")
}

/// `GET /web/osu-osz2-getscores.php` — legacy stable beatmap
/// leaderboard, connected to the shared score/ranking services.
pub async fn osu_osz2_getscores(
    State(state): State<Arc<BanchoGatewayState>>,
    headers: HeaderMap,
    connect_info: ConnectInfo<SocketAddr>,
    Query(params): Query<GetScoresQuery>,
) -> Response {
    let user = match authenticate_online_stable(
        &state,
        &headers,
        Some(connect_info),
        &params.us,
        &params.ha,
    )
    .await
    {
        Ok(user) => user,
        Err(response) => return response,
    };

    let all_values = [
        &params.us,
        &params.ha,
        &params.s,
        &params.vv,
        &params.v,
        &params.c,
        &params.f,
        &params.m,
        &params.i,
        &params.mods,
        &params.h,
        &params.a,
    ];
    if !query_values_bounded(all_values) {
        return bad_request("query parameter too long");
    }
    let Some(requesting_from_editor) = parse_bool_flag(&params.s) else {
        return bad_request("invalid s parameter");
    };
    let Some(items_found) = parse_bool_flag(&params.a) else {
        return bad_request("invalid a parameter");
    };
    let _ = items_found;
    if parse_bounded_i64(&params.vv, 0, i32::MAX as i64).is_none() {
        return bad_request("invalid vv parameter");
    }
    let Some(leaderboard_type) = parse_bounded_i64(&params.v, 0, 4) else {
        return bad_request("invalid v parameter");
    };
    if !is_md5_hex(&params.c) {
        return bad_request("invalid map md5");
    }
    let map_md5 = params.c.to_ascii_lowercase();
    let Some(mode_arg) = parse_bounded_i64(&params.m, 0, 3) else {
        return bad_request("invalid m parameter");
    };
    let Some(map_set_id) = parse_bounded_i64(&params.i, -1, i32::MAX as i64) else {
        return bad_request("invalid i parameter");
    };
    let Some(mods_arg) = parse_bounded_i64(&params.mods, 0, i32::MAX as i64) else {
        return bad_request("invalid mods parameter");
    };
    let Some((ruleset, category)) = resolve_mode_and_category(mode_arg, mods_arg) else {
        return bad_request("unsupported mode");
    };
    let _ = map_set_id;

    let Some(provider) = &state.beatmaps else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let metadata = match provider.beatmap_by_md5(&map_md5).await {
        Ok(metadata) => metadata,
        Err(BeatmapLookupError::Unknown) => {
            // Distinguish "known filename with a changed file" (update
            // available: `1|false`) from an unsubmitted map (`-1|false`)
            // like the reference's unsubmitted/needs-update caches.
            if let Some(sets) = &state.beatmap_sets {
                match sets.beatmap_by_filename(&params.f).await {
                    Ok(Some(_)) => return text_response(StatusCode::OK, "1|false".to_owned()),
                    Ok(None) | Err(BeatmapLookupError::Unknown) => {}
                    Err(BeatmapLookupError::Unavailable(message)) => {
                        warn!(%message, "beatmap filename provider unavailable");
                        return service_unavailable("beatmap provider unavailable");
                    }
                }
            }
            return text_response(StatusCode::OK, "-1|false".to_owned());
        }
        Err(BeatmapLookupError::Unavailable(message)) => {
            warn!(%message, "beatmap provider unavailable");
            return service_unavailable("beatmap provider unavailable");
        }
    };

    if !metadata.status.is_ranked_like() {
        return text_response(
            StatusCode::OK,
            format!("{}|false", stable_ranked_status_code(metadata.status)),
        );
    }

    let Some(ranking) = &state.ranking else {
        return StatusCode::NOT_FOUND.into_response();
    };

    // Leaderboard scopes are bounded to the global/local types the
    // shared ranking query can honor honestly. Mods/friends/country
    // filters are not part of the RankingService port; answer an honest
    // empty leaderboard instead of unfiltered rows.
    let scope_supported = matches!(leaderboard_type, 0 | 1);
    let rows_and_pb: LegacyLeaderboardResult = async {
        if requesting_from_editor || !scope_supported || metadata.ruleset != ruleset {
            return Ok((Vec::new(), None));
        }
        let page = match ranking
            .leaderboard(
                metadata.beatmap_id,
                ruleset,
                category,
                RankingPartition::Stable,
                nagoya_ranking::PageRequest::new(0, LEGACY_LEADERBOARD_LIMIT)
                    .expect("bounded legacy leaderboard page"),
            )
            .await
        {
            Ok(page) => page,
            Err(err) => {
                warn!(%err, "stable leaderboard query failed");
                return Err(StatusCode::INTERNAL_SERVER_ERROR.into_response());
            }
        };
        let mut rows = Vec::with_capacity(page.items.len());
        for entry in &page.items {
            let username = match state.accounts.find_user(entry.score.user_id).await {
                Ok(Some(found)) => found.username.as_str().to_owned(),
                Ok(None) => return Err(StatusCode::INTERNAL_SERVER_ERROR.into_response()),
                Err(err) => {
                    warn!(%err, "leaderboard username lookup failed");
                    return Err(StatusCode::INTERNAL_SERVER_ERROR.into_response());
                }
            };
            rows.push((entry.score.clone(), username, entry.position));
        }
        let personal_best = match ranking
            .player_best_with_rank(
                user.id,
                metadata.beatmap_id,
                ruleset,
                category,
                RankingPartition::Stable,
            )
            .await
        {
            Ok(Some((score, rank))) => match state.accounts.find_user(user.id).await {
                Ok(Some(found)) => Some((score, found.username.as_str().to_owned(), rank)),
                _ => None,
            },
            Ok(None) => None,
            Err(err) => {
                warn!(%err, "stable personal best query failed");
                return Err(StatusCode::INTERNAL_SERVER_ERROR.into_response());
            }
        };
        Ok((rows, personal_best))
    }
    .await;

    let (rows, personal_best) = match rows_and_pb {
        Ok(result) => result,
        Err(response) => return response,
    };
    let personal_best_ref = personal_best
        .as_ref()
        .map(|(score, name, rank)| (score, name.as_str(), *rank));
    let body = format_legacy_leaderboard(metadata.status, &metadata, &rows, personal_best_ref);
    text_response(StatusCode::OK, body)
}

// ---------------------------------------------------------------------------
// /web/osu-getreplay.php

#[derive(Debug, Deserialize)]
pub struct GetReplayQuery {
    u: String,
    h: String,
    m: String,
    c: String,
}

/// `GET /web/osu-getreplay.php` — stable replay download.
///
/// Reference: bancho.py @ `f10c03a3` `osuGetReplay`
/// (`app/api/domains/osu.py`) and `ReplayService.fetch_replay_file`
/// (`app/services/replays.py`): authenticate the online stable player,
/// validate `m` (0..=3) and `c` (score id), hide replays of restricted
/// players from other non-staff viewers, and serve the stored `.osr`
/// bytes; 404 when the score/replay does not exist (or is hidden), 401
/// on authentication failure.
pub async fn osu_getreplay(
    State(state): State<Arc<BanchoGatewayState>>,
    headers: HeaderMap,
    connect_info: ConnectInfo<SocketAddr>,
    Query(params): Query<GetReplayQuery>,
) -> Response {
    let user = match authenticate_online_stable(
        &state,
        &headers,
        Some(connect_info),
        &params.u,
        &params.h,
    )
    .await
    {
        Ok(user) => user,
        Err(response) => return response,
    };
    if !query_values_bounded([&params.u, &params.h, &params.m, &params.c]) {
        return bad_request("query parameter too long");
    }
    if parse_bounded_i64(&params.m, 0, 3).is_none() {
        return bad_request("invalid m parameter");
    }
    let Some(raw_id) = parse_bounded_i64(&params.c, 0, i64::MAX) else {
        return bad_request("invalid c parameter");
    };
    let score_id = ScoreId(raw_id as u64);
    let Some(replays) = &state.replays else {
        return StatusCode::NOT_FOUND.into_response();
    };
    // Visibility: bancho.py `can_view_player` hides replays of
    // restricted (hidden) players from everyone but the owner and staff.
    if let Some(scores) = &state.scores {
        match scores.find_score(score_id).await {
            Ok(Some(score)) => {
                if let Ok(Some(owner)) = state.accounts.find_user(score.user_id).await {
                    if owner.restricted
                        && owner.id != user.id
                        && !user.privileges.contains(ClientPrivileges::MODERATOR)
                    {
                        return StatusCode::NOT_FOUND.into_response();
                    }
                }
            }
            Ok(None) => return StatusCode::NOT_FOUND.into_response(),
            Err(err) => {
                warn!(%err, "stable replay score lookup failed");
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
        }
    }
    match replays.get_replay(score_id).await {
        Ok(Some((_reference, bytes))) => {
            let mut response = Response::new(axum::body::Body::from(bytes));
            *response.status_mut() = StatusCode::OK;
            let response_headers = response.headers_mut();
            response_headers.insert(
                header::CONTENT_TYPE,
                "application/octet-stream".parse().unwrap(),
            );
            response_headers.insert(
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{}.osr\"", score_id.0)
                    .parse()
                    .unwrap(),
            );
            response
        }
        Ok(None) | Err(nagoya_core::ReplayError::ScoreNotFound(_)) => {
            StatusCode::NOT_FOUND.into_response()
        }
        Err(err) => {
            warn!(%err, "stable replay download failed");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

// ---------------------------------------------------------------------------
// /web/osu-markasread.php

#[derive(Debug, Deserialize)]
pub struct MarkAsReadQuery {
    u: String,
    h: String,
    channel: String,
}

/// `GET /web/osu-markasread.php` — stable read-state acknowledgement.
///
/// Reference: bancho.py @ `f10c03a3` `osuMarkAsRead` and
/// `MailReadService.mark_channel_as_read` (`app/services/mail.py`): the
/// `channel` parameter names the private-conversation partner; unknown
/// names and public channel names are silent no-ops, and the response is
/// an empty HTTP 200 after authentication. Read state is persisted in
/// the shared `channel_members.last_read_message_id`, so Lazer sessions
/// see the same marker.
pub async fn osu_markasread(
    State(state): State<Arc<BanchoGatewayState>>,
    headers: HeaderMap,
    connect_info: ConnectInfo<SocketAddr>,
    Query(params): Query<MarkAsReadQuery>,
) -> Response {
    let user = match authenticate_online_stable(
        &state,
        &headers,
        Some(connect_info),
        &params.u,
        &params.h,
    )
    .await
    {
        Ok(user) => user,
        Err(response) => return response,
    };
    if !query_values_bounded([&params.u, &params.h, &params.channel]) {
        return bad_request("query parameter too long");
    }
    if params.channel.len() > 32 {
        return bad_request("channel name too long");
    }
    let Some(social) = &state.social else {
        return StatusCode::OK.into_response();
    };
    match social
        .mark_conversation_read(user.id, params.channel.as_str())
        .await
    {
        Ok(()) => StatusCode::OK.into_response(),
        Err(err) => {
            warn!(%err, "stable mark-as-read failed");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nagoya_domain::{
        AccuracySource, BeatmapId, BeatmapsetId, ClientKind, Grade, HitCounts, Score, ScoreId,
        Timestamp,
    };

    fn metadata(status: BeatmapStatus) -> BeatmapMetadata {
        BeatmapMetadata {
            beatmap_id: BeatmapId::new_trusted(90011),
            beatmapset_id: BeatmapsetId::new_trusted(9001),
            md5: "a".repeat(32),
            status,
            ruleset: Ruleset::Osu,
            mapper: "nagoya-lab".to_owned(),
            title: "Nagoya Lab Synthetic".to_owned(),
            artist: "Nagoya Lab".to_owned(),
            version: "Circuits".to_owned(),
            difficulty_rating: 1.5,
            hp_drain: 6.0,
            circle_size: 4.0,
            overall_difficulty: 6.0,
            approach_rate: 6.0,
            bpm: 120.0,
            hit_length_ms: 60000,
            total_length_ms: 63000,
            count_circles: 40,
            count_sliders: 0,
            count_spinners: 0,
            last_updated: None,
            ranked_date: None,
        }
    }

    fn score(id: u64, user: i32, total: i64) -> Score {
        Score {
            id: ScoreId(id),
            user_id: UserId::new(user).unwrap(),
            beatmap_id: BeatmapId::new_trusted(90011),
            ruleset: Ruleset::Osu,
            mods: ModConfiguration::stable_nomod(),
            ranking_category: RankingCategory::Vanilla,
            client_kind: ClientKind::Stable {
                version: "b20261118.1".to_owned(),
            },
            submission_key: format!("key-{id}"),
            counts: HitCounts {
                n300: 40,
                ..HitCounts::default()
            },
            judgement_stats: None,
            grade: Grade::X,
            passed: true,
            perfect: false,
            client_total_score: total,
            client_accuracy: Some(100.0),
            client_max_combo: 40,
            accuracy_percent: 100.0,
            accuracy_source: AccuracySource::ServerComputed,
            competitive: true,
            unranked_reason: None,
            performance: Some(nagoya_domain::PerformanceAttributes {
                pp: 10.0,
                algorithm_version: "rosu-pp/4.0.1".to_owned(),
                inputs_digest: "digest".to_owned(),
            }),
            replay: None,
            submitted_at: Timestamp::from_unix(1_700_000_000),
        }
    }

    #[test]
    fn status_codes_match_reference_mappings() {
        assert_eq!(osuapi_status_code(BeatmapStatus::Pending), 0);
        assert_eq!(osuapi_status_code(BeatmapStatus::Ranked), 1);
        assert_eq!(osuapi_status_code(BeatmapStatus::Approved), 2);
        assert_eq!(osuapi_status_code(BeatmapStatus::Qualified), 3);
        assert_eq!(osuapi_status_code(BeatmapStatus::Loved), 4);
        assert_eq!(stable_ranked_status_code(BeatmapStatus::Pending), 0);
        assert_eq!(stable_ranked_status_code(BeatmapStatus::Ranked), 2);
        assert_eq!(stable_ranked_status_code(BeatmapStatus::Approved), 3);
        assert_eq!(stable_ranked_status_code(BeatmapStatus::Qualified), 4);
        assert_eq!(stable_ranked_status_code(BeatmapStatus::Loved), 5);
    }

    #[test]
    fn mode_and_mods_resolve_categories() {
        assert_eq!(
            resolve_mode_and_category(0, 0),
            Some((Ruleset::Osu, RankingCategory::Vanilla))
        );
        assert_eq!(
            resolve_mode_and_category(0, 1 << 7),
            Some((Ruleset::Osu, RankingCategory::Relax))
        );
        assert_eq!(
            resolve_mode_and_category(0, 1 << 13),
            Some((Ruleset::Osu, RankingCategory::Autopilot))
        );
        // Unsupported combinations fall back to Vanilla like the
        // reference's mod-bit normalization.
        assert_eq!(
            resolve_mode_and_category(3, 1 << 7),
            Some((Ruleset::Mania, RankingCategory::Vanilla))
        );
        assert_eq!(
            resolve_mode_and_category(1, 1 << 13),
            Some((Ruleset::Taiko, RankingCategory::Vanilla))
        );
        assert_eq!(resolve_mode_and_category(4, 0), None);
    }

    #[test]
    fn legacy_response_matches_reference_format() {
        let meta = metadata(BeatmapStatus::Ranked);
        let row = score(10, 7, 987);
        let pb = score(11, 6, 543);
        let body = format_legacy_leaderboard(
            BeatmapStatus::Ranked,
            &meta,
            &[(row, "leaderboard-user".to_owned(), 1)],
            Some((&pb, "[AK] cmyui", 4)),
        );
        assert_eq!(
            body,
            "2|false|90011|9001|1|0|\n\
             0\nNagoya Lab - Nagoya Lab Synthetic [Circuits]\n1.5\n\
             11|[AK] cmyui|543|40|0|0|40|0|0|0|0|0|6|4|1700000000|0\n\
             10|leaderboard-user|987|40|0|0|40|0|0|0|0|0|7|1|1700000000|0"
        );
        let empty = format_legacy_leaderboard(BeatmapStatus::Ranked, &meta, &[], None);
        assert_eq!(
            empty,
            "2|false|90011|9001|0|0|\n\
             0\nNagoya Lab - Nagoya Lab Synthetic [Circuits]\n1.5\n\n"
        );
    }

    #[test]
    fn bool_flags_accept_client_forms() {
        for raw in ["0", "false", "False", "no", "off"] {
            assert_eq!(parse_bool_flag(raw), Some(false));
        }
        for raw in ["1", "true", "True", "yes", "on"] {
            assert_eq!(parse_bool_flag(raw), Some(true));
        }
        assert_eq!(parse_bool_flag("maybe"), None);
    }
}
