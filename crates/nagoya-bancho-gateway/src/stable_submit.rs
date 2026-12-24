//! osu!stable score submission (`POST /web/osu-submit-modular-selector.php`,
//! v0.4.3).
//!
//! Contract evidence: bancho.py @ `f10c03a3` (`app/api/domains/osu.py`
//! `osuSubmitModularSelector`, `parse_form_data_score_params`,
//! `build_submission_charts`, `build_score_submission_response`;
//! `app/encryption.py` `decrypt_score_aes_data`;
//! `app/services/score_submission.py`; `app/objects/score.py`
//! `Score.from_submission`). Actual-client traffic observed on 2026-12-20
//! (macOS laboratory) confirms the multipart fields, 32-byte IV, key
//! derivation and 18-field colon-delimited score payload.
//!
//! The legacy cipher (Rijndael-256-CBC, PKCS#7; 256-bit blocks) is
//! decrypted only through the isolated provider in
//! `nagoya-legacy-crypto` (ADR-0005). Decrypted fields are treated as
//! untrusted client input: authentication uses the form credential, and
//! every metric goes through the shared `ScoreService` validation and
//! server-side performance calculation.
//!
//! Responses (HTTP 200, plain text):
//! - success: bancho.py-compatible pipe-delimited submission charts;
//! - `error: beatmap` — unknown beatmap MD5;
//! - `error: no` — duplicate submission or failed/rejected play;
//! - empty body — malformed input or authentication failure;
//! - HTTP 503 on provider/storage unavailability (honest transient failure).

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use base64::Engine as _;
use nagoya_beatmaps::BeatmapLookupError;
use nagoya_core::{AuthError, SubmitError};
use nagoya_domain::{
    BeatmapMetadata, ClientKind, CredentialKind, Grade, HitCounts, ModConfiguration,
    RankingPartition, ReplayFormat, Ruleset, Score, Timestamp, User,
};
use nagoya_legacy_crypto::ProviderError;
use nagoya_scoring::ScoreSubmission;
use tracing::{debug, warn};

use crate::handler::{client_ip, BanchoGatewayState};

/// Maximum accepted multipart body for a stable score submission.
const MAX_SUBMISSION_BODY_BYTES: usize = 16 * 1024 * 1024;
/// Maximum number of multipart fields.
const MAX_FORM_FIELDS: usize = 32;
/// Maximum size of a scalar form field.
const MAX_SCALAR_FIELD_BYTES: usize = 4096;
/// Maximum encoded score payload (two Rijndael-256 blocks are 64 bytes;
/// this leaves generous headroom while bounding memory).
const MAX_SCORE_B64_BYTES: usize = 128 * 1024;
/// Maximum client-hash payload.
const MAX_CLIENT_HASH_B64_BYTES: usize = 16 * 1024;
/// Reference minimum replay size (`MIN_REPLAY_SIZE` in bancho.py).
const MIN_REPLAY_BYTES: usize = 24;
/// Maximum replay bytes accepted inside the submission.
const MAX_REPLAY_BYTES: usize = 8 * 1024 * 1024;

fn empty_ok() -> Response {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        String::new(),
    )
        .into_response()
}

fn text_ok(body: String) -> Response {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        body,
    )
        .into_response()
}

fn status(code: StatusCode) -> Response {
    code.into_response()
}

struct FormData {
    fields: HashMap<String, Vec<u8>>,
    score_parts: Vec<Vec<u8>>,
}

async fn parse_multipart(content_type: &str, body: Bytes) -> Result<FormData, ()> {
    let boundary = multer::parse_boundary(content_type).map_err(|_| ())?;
    let stream = futures_util::stream::once(async move { Ok::<Bytes, std::io::Error>(body) });
    let mut multipart = multer::Multipart::new(stream, boundary);
    let mut fields = HashMap::new();
    let mut score_parts = Vec::new();
    let mut field_count = 0usize;
    while let Some(field) = multipart.next_field().await.map_err(|_| ())? {
        field_count += 1;
        if field_count > MAX_FORM_FIELDS {
            return Err(());
        }
        let name = field.name().ok_or(())?.to_owned();
        if name.len() > 64 {
            return Err(());
        }
        let data = field.bytes().await.map_err(|_| ())?.to_vec();
        if name == "score" {
            if score_parts.len() >= 2 || data.len() > MAX_REPLAY_BYTES.max(MAX_SCORE_B64_BYTES) {
                return Err(());
            }
            score_parts.push(data);
        } else if matches!(
            name.as_str(),
            "x" | "ft" | "fs" | "bmk" | "sbk" | "iv" | "c1" | "st" | "pass" | "osuver" | "s" | "i"
        ) {
            if data.len() > MAX_SCALAR_FIELD_BYTES || fields.contains_key(&name) {
                return Err(());
            }
            fields.insert(name, data);
        } else {
            // Unknown bounded fields are tolerated (forward compatibility),
            // but never read.
        }
    }
    Ok(FormData {
        fields,
        score_parts,
    })
}

fn scalar<'a>(form: &'a FormData, name: &str, max_len: usize) -> Result<&'a str, ()> {
    let bytes = form.fields.get(name).ok_or(())?;
    if bytes.len() > max_len {
        return Err(());
    }
    std::str::from_utf8(bytes).map_err(|_| ())
}

fn required_scalar<'a>(form: &'a FormData, name: &str) -> Result<&'a str, ()> {
    scalar(form, name, MAX_SCALAR_FIELD_BYTES)
}

fn is_hex32(value: &str) -> bool {
    value.len() == 32 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

fn parse_bool(value: &str) -> Option<bool> {
    match value {
        "True" | "true" => Some(true),
        "False" | "false" => Some(false),
        _ => None,
    }
}

fn parse_mode(value: &str) -> Option<Ruleset> {
    let raw: u8 = value.parse().ok()?;
    Ruleset::from_stable_mode_byte(raw)
}

fn parse_client_time(value: &str) -> Option<()> {
    // yyMMddHHmmss (12 ASCII digits, valid calendar/time components).
    if value.len() != 12 || !value.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let month: u32 = value[2..4].parse().ok()?;
    let day: u32 = value[4..6].parse().ok()?;
    let hour: u32 = value[6..8].parse().ok()?;
    let minute: u32 = value[8..10].parse().ok()?;
    let second: u32 = value[10..12].parse().ok()?;
    ((1..=12).contains(&month)
        && (1..=31).contains(&day)
        && hour <= 23
        && minute <= 59
        && second <= 60)
        .then_some(())
}

/// Decoded and syntax-checked stable score payload.
pub struct StableScore {
    pub beatmap_md5: String,
    pub username: String,
    pub online_checksum: String,
    pub counts: HitCounts,
    pub total_score: i64,
    pub max_combo: u32,
    pub perfect: bool,
    pub grade: Grade,
    pub mods: u32,
    pub passed: bool,
    pub ruleset: Ruleset,
    pub osu_version: String,
}

/// Parse the colon-delimited decrypted payload (18 fields, mirroring
/// bancho.py `Score.from_submission(data[2:])` after fields 0/1).
pub fn parse_score_payload(payload: &str) -> Result<StableScore, ()> {
    if payload.len() > 4096 {
        return Err(());
    }
    let fields: Vec<&str> = payload.split(':').collect();
    if !(18..=32).contains(&fields.len()) {
        return Err(());
    }
    let beatmap_md5 = fields[0];
    if !is_hex32(beatmap_md5) {
        return Err(());
    }
    let raw_username = fields[1];
    // The stable client appends a supporter space; strip one trailing
    // space like bancho.py, preserving spaces inside the name.
    let username = raw_username.strip_suffix(' ').unwrap_or(raw_username);
    if username.is_empty()
        || username.len() > 32
        || username.chars().any(|c| c.is_control())
        || nagoya_domain::Username::new(username).is_err()
    {
        return Err(());
    }
    let online_checksum = fields[2];
    if !is_hex32(online_checksum) {
        return Err(());
    }
    let parse_count = |s: &str| -> Result<u32, ()> {
        let v: u32 = s.parse().map_err(|_| ())?;
        if v > 100_000_000 {
            return Err(());
        }
        Ok(v)
    };
    let counts = HitCounts {
        n300: parse_count(fields[3])?,
        n100: parse_count(fields[4])?,
        n50: parse_count(fields[5])?,
        n_geki: parse_count(fields[6])?,
        n_katu: parse_count(fields[7])?,
        n_miss: parse_count(fields[8])?,
    };
    let total_score: i64 = fields[9].parse().map_err(|_| ())?;
    if !(0..=2_147_483_647).contains(&total_score) {
        return Err(());
    }
    let max_combo: u32 = fields[10].parse().map_err(|_| ())?;
    if max_combo > 10_000_000 {
        return Err(());
    }
    let perfect = parse_bool(fields[11]).ok_or(())?;
    let grade = Grade::parse_stable(fields[12]).ok_or(())?;
    let mods: u32 = fields[13].parse().map_err(|_| ())?;
    let passed = parse_bool(fields[14]).ok_or(())?;
    let ruleset = parse_mode(fields[15]).ok_or(())?;
    parse_client_time(fields[16]).ok_or(())?;
    // Field 17 is the client version plus trailing spaces encoding
    // client flags (bancho.py `ClientFlags(data[15].count(" ") & ~4)`).
    let osu_version = fields[17].trim_end();
    if osu_version.is_empty()
        || osu_version.len() > 32
        || !osu_version.bytes().all(|b| b.is_ascii_graphic())
    {
        return Err(());
    }
    Ok(StableScore {
        beatmap_md5: beatmap_md5.to_ascii_lowercase(),
        username: username.to_owned(),
        online_checksum: online_checksum.to_ascii_lowercase(),
        counts,
        total_score,
        max_combo,
        perfect,
        grade,
        mods,
        passed,
        ruleset,
        osu_version: osu_version.to_owned(),
    })
}

fn validate_unique_ids(value: &str) -> bool {
    if value.is_empty() || value.len() > 129 {
        return false;
    }
    let mut parts = value.split('|');
    let (Some(a), Some(b), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    !a.is_empty()
        && !b.is_empty()
        && a.len() <= 64
        && b.len() <= 64
        && a.bytes()
            .chain(b.bytes())
            .all(|byte| byte.is_ascii_graphic())
}

fn decode_base64(text: &str, max_decoded: usize) -> Result<Vec<u8>, ()> {
    if text.len() > MAX_SCORE_B64_BYTES {
        return Err(());
    }
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(text.as_bytes())
        .map_err(|_| ())?;
    if decoded.is_empty() || decoded.len() > max_decoded {
        return Err(());
    }
    Ok(decoded)
}

fn provider_failure_response(err: ProviderError) -> Response {
    match err {
        ProviderError::InvalidInputLength
        | ProviderError::TooLarge(_)
        | ProviderError::InvalidRequest
        | ProviderError::DecryptFailed => {
            debug!(%err, "stable submission payload rejected by legacy cipher provider");
            empty_ok()
        }
        ProviderError::Unavailable(_) | ProviderError::Timeout | ProviderError::Internal => {
            warn!(%err, "legacy cipher provider unavailable");
            status(StatusCode::SERVICE_UNAVAILABLE)
        }
    }
}

async fn decrypt_utf8(
    state: &BanchoGatewayState,
    key: &[u8; 32],
    iv: &[u8; 32],
    ciphertext: &[u8],
) -> Result<String, Response> {
    let Some(provider) = state.legacy_crypto.as_ref() else {
        return Err(status(StatusCode::NOT_FOUND));
    };
    let plaintext = provider
        .decrypt_cbc_pkcs7(key, iv, ciphertext)
        .await
        .map_err(provider_failure_response)?;
    String::from_utf8(plaintext).map_err(|_| empty_ok())
}

fn format_date(unix: i64) -> String {
    let days = unix.div_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02}")
}

fn chart_entry(name: &str, before: Option<String>, after: Option<String>) -> String {
    format!(
        "{name}Before:{}|{name}After:{}",
        before.unwrap_or_default(),
        after.unwrap_or_default()
    )
}

fn accuracy_text(score: &Score) -> String {
    format!("{:.2}", score.accuracy_percent)
}

fn pp_text(score: &Score) -> Option<String> {
    score
        .performance
        .as_ref()
        .map(|perf| format!("{:.2}", perf.pp))
}

/// Build a bancho.py-compatible submission charts response from the
/// stored score and the before/after snapshots. Fields Nagoya does not
/// track (per-beatmap play/pass counters, per-mode max combo) are left
/// empty rather than fabricated.
#[allow(clippy::too_many_arguments)]
fn submission_charts(
    metadata: &BeatmapMetadata,
    user: &User,
    score: &Score,
    width_before: Option<(Score, u32)>,
    width_after: Option<(Score, u32)>,
    overall_before: Option<nagoya_domain::PlayerStatistics>,
    overall_after: Option<nagoya_domain::PlayerStatistics>,
    host: &str,
) -> String {
    let approved_date = metadata
        .ranked_date
        .or(metadata.last_updated)
        .map(|ts| format_date(ts.unix()))
        .unwrap_or_default();
    let beatmap_entries = [
        chart_entry(
            "rank",
            width_before.as_ref().map(|(_, rank)| rank.to_string()),
            width_after.as_ref().map(|(_, rank)| rank.to_string()),
        ),
        chart_entry(
            "rankedScore",
            width_before
                .as_ref()
                .map(|(s, _)| s.client_total_score.to_string()),
            width_after
                .as_ref()
                .map(|(s, _)| s.client_total_score.to_string()),
        ),
        chart_entry(
            "totalScore",
            width_before
                .as_ref()
                .map(|(s, _)| s.client_total_score.to_string()),
            width_after
                .as_ref()
                .map(|(s, _)| s.client_total_score.to_string()),
        ),
        chart_entry(
            "maxCombo",
            width_before
                .as_ref()
                .map(|(s, _)| s.client_max_combo.to_string()),
            width_after
                .as_ref()
                .map(|(s, _)| s.client_max_combo.to_string()),
        ),
        chart_entry(
            "accuracy",
            width_before.as_ref().map(|(s, _)| accuracy_text(s)),
            width_after.as_ref().map(|(s, _)| accuracy_text(s)),
        ),
        chart_entry(
            "pp",
            width_before.as_ref().and_then(|(s, _)| pp_text(s)),
            width_after.as_ref().and_then(|(s, _)| pp_text(s)),
        ),
    ]
    .join("|");

    let overall_entries = [
        chart_entry(
            "rank",
            overall_before
                .as_ref()
                .and_then(|s| s.global_rank.map(|r| r.to_string())),
            overall_after
                .as_ref()
                .and_then(|s| s.global_rank.map(|r| r.to_string())),
        ),
        chart_entry(
            "rankedScore",
            overall_before.as_ref().map(|s| s.ranked_score.to_string()),
            overall_after.as_ref().map(|s| s.ranked_score.to_string()),
        ),
        chart_entry(
            "totalScore",
            overall_before.as_ref().map(|s| s.total_score.to_string()),
            overall_after.as_ref().map(|s| s.total_score.to_string()),
        ),
        chart_entry("maxCombo", None, None),
        chart_entry(
            "accuracy",
            overall_before
                .as_ref()
                .map(|s| format!("{:.2}", s.weighted_accuracy)),
            overall_after
                .as_ref()
                .map(|s| format!("{:.2}", s.weighted_accuracy)),
        ),
        chart_entry(
            "pp",
            overall_before
                .as_ref()
                .map(|s| format!("{:.2}", s.weighted_pp)),
            overall_after
                .as_ref()
                .map(|s| format!("{:.2}", s.weighted_pp)),
        ),
    ]
    .join("|");

    [
        format!("beatmapId:{}", metadata.beatmap_id.get()),
        format!("beatmapSetId:{}", metadata.beatmapset_id.get()),
        "beatmapPlaycount:".to_owned(),
        "beatmapPasscount:".to_owned(),
        format!("approvedDate:{approved_date}"),
        "\n".to_owned(),
        "chartId:beatmap".to_owned(),
        format!("chartUrl:https://{host}/b/{}", metadata.beatmapset_id.get()),
        "chartName:Beatmap Ranking".to_owned(),
        beatmap_entries,
        format!("onlineScoreId:{}", score.id.0),
        "\n".to_owned(),
        "chartId:overall".to_owned(),
        format!("chartUrl:https://{host}/u/{}", user.id.get()),
        "chartName:Overall Ranking".to_owned(),
        overall_entries,
        "achievements-new:".to_owned(),
    ]
    .join("|")
}

/// `POST /web/osu-submit-modular-selector.php` — osu!stable score
/// submission (v0.4.3).
pub async fn osu_submit_modular_selector(
    State(state): State<Arc<BanchoGatewayState>>,
    headers: HeaderMap,
    ConnectInfo(connect_info): ConnectInfo<SocketAddr>,
    request: Request,
) -> Response {
    // Without the shared score service and the isolated legacy cipher
    // provider the endpoint stays disabled (honest 404, as in v0.4.2).
    if state.scores.is_none() || state.legacy_crypto.is_none() {
        return status(StatusCode::NOT_FOUND);
    }
    // The reference endpoint declares a `token` header, but the actual
    // Stable client build observed in the macOS laboratory omits it on
    // the submission POST (verified 2026-12-20); authentication is the
    // form credential + online presence. When present it is bounded and
    // syntax-checked but has no auth role in Nagoya.
    if let Some(token_value) = headers.get("token") {
        let valid = token_value
            .to_str()
            .ok()
            .filter(|v| v.len() <= 256 && v.bytes().all(|b| b.is_ascii_graphic()))
            .is_some();
        if !valid {
            return empty_ok();
        }
    }
    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    if !content_type.starts_with("multipart/form-data") {
        return empty_ok();
    }
    let body = match axum::body::to_bytes(request.into_body(), MAX_SUBMISSION_BODY_BYTES).await {
        Ok(bytes) => bytes,
        Err(_) => return status(StatusCode::PAYLOAD_TOO_LARGE),
    };
    let form = match parse_multipart(&content_type, body).await {
        Ok(form) => form,
        Err(()) => return empty_ok(),
    };
    if form.score_parts.len() != 2 {
        return empty_ok();
    }

    // Form fields.
    let (
        Ok(x),
        Ok(ft),
        Ok(fs),
        Ok(bmk),
        Ok(c1),
        Ok(st),
        Ok(pass),
        Ok(osuver),
        Ok(s_field),
        Ok(iv_field),
    ) = (
        required_scalar(&form, "x"),
        required_scalar(&form, "ft"),
        required_scalar(&form, "fs"),
        required_scalar(&form, "bmk"),
        required_scalar(&form, "c1"),
        required_scalar(&form, "st"),
        required_scalar(&form, "pass"),
        required_scalar(&form, "osuver"),
        required_scalar(&form, "s"),
        required_scalar(&form, "iv"),
    )
    else {
        return empty_ok();
    };
    // Validate bounded scalar shapes (unused protocol fields still
    // syntax-checked).
    if !matches!(x, "0" | "1" | "true" | "false" | "True" | "False")
        || !ft.parse::<u64>().map(|v| v <= 604_800_000).unwrap_or(false)
        || !st.parse::<u64>().map(|v| v <= 604_800_000).unwrap_or(false)
        || fs.is_empty()
        || fs.len() > 1024
        || !is_hex32(bmk)
        || !validate_unique_ids(c1)
        || !is_hex32(pass)
        || osuver.len() != 8
        || !osuver.bytes().all(|b| b.is_ascii_digit())
    {
        return empty_ok();
    }
    if let Some(sbk) = form.fields.get("sbk") {
        match std::str::from_utf8(sbk) {
            Ok(text) if text.is_empty() || is_hex32(text) => {}
            _ => return empty_ok(),
        }
    }
    let iv = match decode_base64(iv_field, 32) {
        Ok(iv) if iv.len() == 32 => iv,
        _ => return empty_ok(),
    };
    let iv: [u8; 32] = iv.try_into().expect("checked 32-byte IV");
    let key_string = format!("osu!-scoreburgr---------{osuver}");
    let key: [u8; 32] = match key_string.as_bytes().try_into() {
        Ok(key) => key,
        Err(_) => return empty_ok(),
    };
    let score_ciphertext = match decode_base64(
        match std::str::from_utf8(&form.score_parts[0]) {
            Ok(text) => text,
            Err(_) => return empty_ok(),
        },
        64 * 1024,
    ) {
        Ok(bytes) => bytes,
        Err(()) => return empty_ok(),
    };
    if s_field.len() > MAX_CLIENT_HASH_B64_BYTES {
        return empty_ok();
    }
    let client_hash_ciphertext = match decode_base64(s_field, 16 * 1024) {
        Ok(bytes) => bytes,
        Err(()) => return empty_ok(),
    };

    // Decrypt through the isolated provider (bounded, timed out).
    let score_plaintext = match decrypt_utf8(&state, &key, &iv, &score_ciphertext).await {
        Ok(text) => text,
        Err(response) => return response,
    };
    let client_hash = match decrypt_utf8(&state, &key, &iv, &client_hash_ciphertext).await {
        Ok(text) => text,
        Err(response) => return response,
    };
    if client_hash.is_empty()
        || client_hash.len() > 512
        || !client_hash
            .bytes()
            .all(|b| b.is_ascii_graphic() || b == b' ')
    {
        return empty_ok();
    }
    let parsed = match parse_score_payload(&score_plaintext) {
        Ok(parsed) => parsed,
        Err(()) => return empty_ok(),
    };
    // `bmk` must match the decrypted beatmap checksum.
    if !bmk.eq_ignore_ascii_case(&parsed.beatmap_md5) {
        return empty_ok();
    }
    if parsed.osu_version != osuver {
        return empty_ok();
    }

    // Authenticate the online stable player (username from the decrypted
    // payload, credential digest from the form). Failures answer the
    // reference empty 200 body; rate limiting stays explicit.
    let ip = client_ip(&headers, Some(connect_info), &state.trusted_proxies);
    let user = match state
        .accounts
        .authenticate(&parsed.username, pass, CredentialKind::StableMd5Hex, &ip)
        .await
    {
        Ok(user) => user,
        Err(AuthError::RateLimited(_)) => return status(StatusCode::TOO_MANY_REQUESTS),
        Err(err) => {
            debug!(%err, "stable submission authentication failed");
            return empty_ok();
        }
    };
    if state.presence.get(user.id).is_none() {
        // Web endpoints serve online players only (bancho.py contract).
        return empty_ok();
    }

    // Resolve beatmap identity by client checksum.
    let Some(beatmap_provider) = state.beatmaps.as_ref() else {
        return status(StatusCode::SERVICE_UNAVAILABLE);
    };
    let metadata = match beatmap_provider.beatmap_by_md5(&parsed.beatmap_md5).await {
        Ok(metadata) => metadata,
        Err(BeatmapLookupError::Unknown) => return text_ok("error: beatmap".to_owned()),
        Err(BeatmapLookupError::Unavailable(message)) => {
            warn!(%message, "beatmap provider unavailable");
            return status(StatusCode::SERVICE_UNAVAILABLE);
        }
    };

    let mods = ModConfiguration::Stable {
        legacy_bits: parsed.mods,
    };
    let submission = ScoreSubmission {
        submission_key: parsed.online_checksum.clone(),
        user_id: user.id,
        beatmap_id: metadata.beatmap_id,
        beatmap_md5: parsed.beatmap_md5.clone(),
        ruleset: parsed.ruleset,
        mods: mods.clone(),
        client_kind: ClientKind::Stable {
            version: parsed.osu_version.clone(),
        },
        counts: parsed.counts,
        judgement_stats: None,
        total_score: parsed.total_score,
        max_combo: parsed.max_combo,
        perfect: parsed.perfect,
        passed: parsed.passed,
        grade: parsed.grade,
        client_accuracy: None,
        accuracy_cross_checkable: true,
        submitted_at: Timestamp::now(),
    };

    // Before-snapshots for the response charts (only when the mods imply
    // a supported ranking category; validation still decides acceptance).
    let category = mods
        .ranking_category()
        .filter(|category| category.supports(parsed.ruleset));
    let (pb_before, stats_before) = match (&state.ranking, category) {
        (Some(ranking), Some(category)) => {
            let pb = ranking
                .player_best_with_rank(
                    user.id,
                    metadata.beatmap_id,
                    parsed.ruleset,
                    category,
                    RankingPartition::Stable,
                )
                .await
                .ok()
                .flatten();
            let stats = ranking
                .player_statistics(user.id, parsed.ruleset, category, RankingPartition::Stable)
                .await
                .ok()
                .flatten();
            (pb, stats)
        }
        _ => (None, None),
    };

    let Some(scores) = state.scores.as_ref() else {
        return status(StatusCode::NOT_FOUND);
    };
    let outcome = match scores.submit(user.id, submission).await {
        Ok(outcome) => outcome,
        Err(SubmitError::BeatmapUnknown) => return text_ok("error: beatmap".to_owned()),
        Err(SubmitError::BeatmapUnavailable(message)) => {
            warn!(%message, "beatmap provider unavailable");
            return status(StatusCode::SERVICE_UNAVAILABLE);
        }
        Err(SubmitError::Rejected(reason)) => {
            debug!(%reason, "stable score submission rejected");
            return text_ok("error: no".to_owned());
        }
        Err(SubmitError::Storage(err)) => {
            warn!(%err, "stable score storage failed");
            return status(StatusCode::INTERNAL_SERVER_ERROR);
        }
    };
    if outcome.duplicate {
        return text_ok("error: no".to_owned());
    }
    let score = &outcome.score;
    if !score.passed {
        return text_ok("error: no".to_owned());
    }

    // Replay association (where supported): store the uploaded .osr blob
    // through the shared ReplayService after the score exists.
    let replay_bytes = &form.score_parts[1];
    if replay_bytes.len() >= MIN_REPLAY_BYTES && replay_bytes.len() <= MAX_REPLAY_BYTES {
        if let Some(replays) = &state.replays {
            if let Err(err) = replays
                .attach_replay(score.id, ReplayFormat::StableOsr, replay_bytes)
                .await
            {
                warn!(%err, score_id = score.id.0, "stable replay attach failed");
            }
        }
    }

    let (pb_after, stats_after) = match &state.ranking {
        Some(ranking) => {
            let pb = ranking
                .player_best_with_rank(
                    user.id,
                    metadata.beatmap_id,
                    score.ruleset,
                    score.ranking_category,
                    RankingPartition::Stable,
                )
                .await
                .ok()
                .flatten();
            let stats = ranking
                .player_statistics(
                    user.id,
                    score.ruleset,
                    score.ranking_category,
                    RankingPartition::Stable,
                )
                .await
                .ok()
                .flatten();
            (pb, stats)
        }
        None => (None, None),
    };
    let host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(':').next())
        .filter(|h| !h.is_empty() && h.len() <= 128 && h.bytes().all(|b| b.is_ascii_graphic()))
        .unwrap_or("localhost");
    let charts = submission_charts(
        &metadata,
        &user,
        score,
        pb_before,
        pb_after,
        stats_before,
        stats_after,
        host,
    );
    text_ok(charts)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAYLOAD: &str = "82bed72ab563a0e98c2e4290b77fbbc4:labtester:cccccccccccccccccccccccccccccccc:6:1:0:0:0:1:2440:7:False:C:0:True:0:261220082821:20240101";

    #[test]
    fn parses_the_documented_18_field_payload() {
        let parsed = parse_score_payload(PAYLOAD).expect("valid payload");
        assert_eq!(parsed.beatmap_md5, "82bed72ab563a0e98c2e4290b77fbbc4");
        assert_eq!(parsed.username, "labtester");
        assert_eq!(parsed.online_checksum, "cccccccccccccccccccccccccccccccc");
        assert_eq!(parsed.counts.n300, 6);
        assert_eq!(parsed.counts.n100, 1);
        assert_eq!(parsed.counts.n_miss, 1);
        assert_eq!(parsed.total_score, 2440);
        assert_eq!(parsed.max_combo, 7);
        assert!(!parsed.perfect);
        assert_eq!(parsed.grade, Grade::C);
        assert_eq!(parsed.mods, 0);
        assert!(parsed.passed);
        assert_eq!(parsed.ruleset, Ruleset::Osu);
        assert_eq!(parsed.osu_version, "20240101");
    }

    #[test]
    fn strips_one_trailing_supporter_space_from_username() {
        let payload = PAYLOAD.replace(":labtester:", ":labtester :");
        let parsed = parse_score_payload(&payload).expect("valid payload");
        assert_eq!(parsed.username, "labtester");
        let payload = PAYLOAD.replace(":labtester:", ":labtester  :");
        assert!(parse_score_payload(&payload).is_err());
    }

    #[test]
    fn rejects_malformed_payloads() {
        assert!(parse_score_payload("").is_err());
        assert!(parse_score_payload("too:few:fields").is_err());
        let bad_md5 = PAYLOAD.replacen("82bed72ab563a0e98c2e4290b77fbbc4", "not-a-md5", 1);
        assert!(parse_score_payload(&bad_md5).is_err());
        let huge_score = PAYLOAD.replace(":2440:", ":9999999999:");
        assert!(parse_score_payload(&huge_score).is_err());
        let bad_bool = PAYLOAD.replace(":False:C:", ":Maybe:C:");
        assert!(parse_score_payload(&bad_bool).is_err());
        let bad_mode = PAYLOAD.replace(":True:0:261220", ":True:9:261220");
        assert!(parse_score_payload(&bad_mode).is_err());
        let bad_time = PAYLOAD.replace("261220082821", "261320082821");
        assert!(parse_score_payload(&bad_time).is_err());
    }
}
