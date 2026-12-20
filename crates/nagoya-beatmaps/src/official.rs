//! Official osu! API v2 provider (feature `official-api`).
//!
//! Primary evidence: ppy/osu-web @ `110e9d0`:
//!
//! - `GET /api/v2/beatmaps/{beatmap}` (`BeatmapsController@show`) and
//!   `GET /api/v2/beatmaps/lookup?checksum={md5}`
//!   (`BeatmapsController@lookup`, routes/web.php:458) return the
//!   `BeatmapTransformer` JSON shape (id, beatmapset_id, checksum,
//!   status, ranked, mode, mode_int, version, difficulty_rating,
//!   last_updated, ranked_date, beatmapset include).
//! - Status strings map to the official ranking codes via
//!   `Beatmapset::STATES` (graveyard=-2 … loved=4), mirrored by
//!   `nagoya_domain::BeatmapStatus`.
//! - OAuth2 client-credentials grant at `POST /oauth/token`
//!   (scope `public`) authenticates the operator's own API client.
//! - Individual .osu file content: `https://old.ppy.sh/osu/{beatmap_id}`
//!   (community-verified via bancho.py `app/objects/beatmap.py:66`);
//!   the base URL is configurable so operators can substitute another
//!   permitted source. Downloaded content is MD5-verified against the
//!   expected checksum before use.
//!
//! Nagoya never redistributes beatmap files or archives; this provider
//! only fetches them for the operator's own server-side use (e.g.
//! performance calculation). Upstream rate limits surface as
//! [`BeatmapLookupError::Unavailable`]; compose
//! [`crate::RateLimitedProvider`] / [`crate::RetryingProvider`]
//! around this provider to smooth them.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use md5::Digest as _;
use nagoya_domain::{BeatmapId, BeatmapMetadata, BeatmapStatus, Ruleset, Timestamp};
use serde::Deserialize;

use crate::provider::{BeatmapFileProvider, BeatmapLookupError, BeatmapProvider};

/// The default official API base URL.
pub const DEFAULT_BASE_URL: &str = "https://osu.ppy.sh";

/// The default base URL for individual .osu file downloads
/// (community-verified via bancho.py).
pub const DEFAULT_FILE_BASE_URL: &str = "https://old.ppy.sh";

/// Serde view of the official `BeatmapTransformer` JSON (subset).
#[derive(Debug, Deserialize)]
struct ApiBeatmap {
    id: u64,
    beatmapset_id: u64,
    checksum: Option<String>,
    status: Option<String>,
    ranked: Option<i32>,
    mode: Option<String>,
    mode_int: Option<i32>,
    version: Option<String>,
    difficulty_rating: Option<f64>,
    /// Difficulty attributes (extended beatmap object); the compact
    /// listing omits them, in which case the osu! defaults apply.
    #[serde(default = "default_five")]
    drain: f32,
    #[serde(default = "default_five")]
    cs: f32,
    #[serde(default = "default_five")]
    accuracy: f32,
    #[serde(default = "default_five")]
    ar: f32,
    /// Display statistics (extended beatmap object); the compact
    /// listing omits them, in which case zero applies.
    #[serde(default)]
    bpm: f64,
    #[serde(default)]
    hit_length: f64,
    #[serde(default)]
    total_length: f64,
    #[serde(default)]
    count_circles: u32,
    #[serde(default)]
    count_sliders: u32,
    #[serde(default)]
    count_spinners: u32,
    last_updated: Option<String>,
    ranked_date: Option<String>,
    beatmapset: Option<ApiBeatmapset>,
}

fn default_five() -> f32 {
    5.0
}

/// Serde view of the embedded beatmapset (subset).
#[derive(Debug, Deserialize)]
struct ApiBeatmapset {
    title: Option<String>,
    artist: Option<String>,
    creator: Option<String>,
}

/// Serde view of the OAuth token response.
#[derive(Debug, Deserialize)]
struct ApiToken {
    access_token: String,
    expires_in: u64,
}

/// Map an official status string to the domain status.
fn status_from_str(s: &str) -> Option<BeatmapStatus> {
    match s {
        "graveyard" => Some(BeatmapStatus::Graveyard),
        "wip" => Some(BeatmapStatus::Wip),
        "pending" => Some(BeatmapStatus::Pending),
        "ranked" => Some(BeatmapStatus::Ranked),
        "approved" => Some(BeatmapStatus::Approved),
        "qualified" => Some(BeatmapStatus::Qualified),
        "loved" => Some(BeatmapStatus::Loved),
        _ => None,
    }
}

/// Parse an ISO-8601/RFC-3339 timestamp as emitted by osu-web
/// `getJsonTime` into domain unix seconds.
fn parse_json_time(s: &str) -> Option<Timestamp> {
    time::OffsetDateTime::parse(s, &time::format_description::well_known::Rfc3339)
        .ok()
        .map(|dt| Timestamp::from_unix(dt.unix_timestamp()))
}

/// Convert the official API JSON into domain metadata.
///
/// Pure and unit-tested offline; returns `Err` when identity-critical
/// fields (checksum, mode, status) are missing or malformed.
fn metadata_from_json(api: ApiBeatmap) -> Result<BeatmapMetadata, String> {
    let md5 = api
        .checksum
        .ok_or_else(|| "upstream response missing checksum".to_owned())?;
    if md5.len() != 32 || !md5.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("upstream checksum malformed: {md5:?}"));
    }
    let status = match (&api.status, api.ranked) {
        (Some(s), _) => {
            status_from_str(s).ok_or_else(|| format!("upstream status unknown: {s:?}"))?
        }
        (None, Some(code)) => BeatmapStatus::from_official_code(code)
            .ok_or_else(|| format!("upstream ranked code unknown: {code}"))?,
        (None, None) => return Err("upstream response missing status".to_owned()),
    };
    let ruleset = match (&api.mode, api.mode_int) {
        (Some(mode), _) => Ruleset::from_lazer_short_name(mode)
            .ok_or_else(|| format!("upstream mode unknown: {mode:?}"))?,
        (None, Some(mode_int)) => u8::try_from(mode_int)
            .ok()
            .and_then(Ruleset::from_stable_mode_byte)
            .ok_or_else(|| format!("upstream mode_int unknown: {mode_int}"))?,
        (None, None) => return Err("upstream response missing mode".to_owned()),
    };
    let set = api.beatmapset.unwrap_or(ApiBeatmapset {
        title: None,
        artist: None,
        creator: None,
    });
    Ok(BeatmapMetadata {
        beatmap_id: BeatmapId::new_trusted(api.id),
        beatmapset_id: nagoya_domain::BeatmapsetId::new_trusted(api.beatmapset_id),
        md5: md5.to_ascii_lowercase(),
        status,
        ruleset,
        mapper: set.creator.unwrap_or_default(),
        title: set.title.unwrap_or_default(),
        artist: set.artist.unwrap_or_default(),
        version: api.version.unwrap_or_default(),
        difficulty_rating: api.difficulty_rating.unwrap_or(0.0),
        hp_drain: api.drain,
        circle_size: api.cs,
        overall_difficulty: api.accuracy,
        approach_rate: api.ar,
        // The official API reports lengths in seconds; the domain
        // stores milliseconds.
        bpm: api.bpm,
        hit_length_ms: (api.hit_length * 1000.0).max(0.0) as u64,
        total_length_ms: (api.total_length * 1000.0).max(0.0) as u64,
        count_circles: api.count_circles,
        count_sliders: api.count_sliders,
        count_spinners: api.count_spinners,
        last_updated: api.last_updated.as_deref().and_then(parse_json_time),
        ranked_date: api.ranked_date.as_deref().and_then(parse_json_time),
    })
}

struct CachedToken {
    access_token: String,
    expires_at: Instant,
}

/// Official osu! API v2 metadata provider.
///
/// Authenticates with the operator's own OAuth client (client
/// credentials grant) and mirrors official beatmap metadata. Nagoya
/// never embeds ppy's client credentials; operators issue their own.
pub struct OfficialApiProvider {
    http: reqwest::Client,
    base_url: String,
    client_id: String,
    client_secret: String,
    token: Mutex<Option<CachedToken>>,
}

impl OfficialApiProvider {
    /// Create a provider against the official API.
    ///
    /// `client_id`/`client_secret` are the operator's own osu! API
    /// OAuth client credentials.
    pub fn new(client_id: String, client_secret: String) -> Self {
        Self::with_base_url(client_id, client_secret, DEFAULT_BASE_URL)
    }

    /// Create a provider against a custom base URL (tests, mirrors).
    pub fn with_base_url(client_id: String, client_secret: String, base_url: &str) -> Self {
        Self {
            http: reqwest::Client::new(),
            base_url: base_url.trim_end_matches('/').to_owned(),
            client_id,
            client_secret,
            token: Mutex::new(None),
        }
    }

    async fn access_token(&self) -> Result<String, BeatmapLookupError> {
        {
            let token = self.token.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(cached) = token.as_ref() {
                if cached.expires_at > Instant::now() {
                    return Ok(cached.access_token.clone());
                }
            }
        }
        let response = self
            .http
            .post(format!("{}/oauth/token", self.base_url))
            .form(&[
                ("client_id", self.client_id.as_str()),
                ("client_secret", self.client_secret.as_str()),
                ("grant_type", "client_credentials"),
                ("scope", "public"),
            ])
            .send()
            .await
            .map_err(|e| BeatmapLookupError::Unavailable(format!("token request failed: {e}")))?;
        if !response.status().is_success() {
            return Err(BeatmapLookupError::Unavailable(format!(
                "token request rejected: HTTP {}",
                response.status()
            )));
        }
        let api_token: ApiToken = response
            .json()
            .await
            .map_err(|e| BeatmapLookupError::Unavailable(format!("token response invalid: {e}")))?;
        // Refresh a minute early to avoid expiry mid-request.
        let ttl = Duration::from_secs(api_token.expires_in.saturating_sub(60).max(30));
        let access_token = api_token.access_token;
        *self.token.lock().unwrap_or_else(|e| e.into_inner()) = Some(CachedToken {
            access_token: access_token.clone(),
            expires_at: Instant::now() + ttl,
        });
        Ok(access_token)
    }

    async fn get_json(&self, url: String) -> Result<serde_json::Value, BeatmapLookupError> {
        let token = self.access_token().await?;
        let response = self
            .http
            .get(url)
            .bearer_auth(token)
            .send()
            .await
            .map_err(|e| BeatmapLookupError::Unavailable(format!("request failed: {e}")))?;
        match response.status().as_u16() {
            200 => response
                .json()
                .await
                .map_err(|e| BeatmapLookupError::Unavailable(format!("response invalid: {e}"))),
            404 => Err(BeatmapLookupError::Unknown),
            429 => Err(BeatmapLookupError::Unavailable(
                "upstream rate limit (HTTP 429)".to_owned(),
            )),
            status => Err(BeatmapLookupError::Unavailable(format!(
                "upstream HTTP {status}"
            ))),
        }
    }

    async fn fetch(&self, url: String) -> Result<BeatmapMetadata, BeatmapLookupError> {
        let value = self.get_json(url).await?;
        let api: ApiBeatmap = serde_json::from_value(value)
            .map_err(|e| BeatmapLookupError::Unavailable(format!("response shape invalid: {e}")))?;
        metadata_from_json(api).map_err(BeatmapLookupError::Unavailable)
    }
}

#[async_trait]
impl BeatmapProvider for OfficialApiProvider {
    async fn beatmap_by_id(&self, id: BeatmapId) -> Result<BeatmapMetadata, BeatmapLookupError> {
        self.fetch(format!("{}/api/v2/beatmaps/{}", self.base_url, id.get()))
            .await
    }

    async fn beatmap_by_md5(&self, md5: &str) -> Result<BeatmapMetadata, BeatmapLookupError> {
        self.fetch(format!(
            "{}/api/v2/beatmaps/lookup?checksum={md5}",
            self.base_url
        ))
        .await
    }
}

/// Official .osu file content provider.
///
/// Fetches individual difficulty files from a configurable base URL
/// (default `https://old.ppy.sh/osu/{id}`, community-verified via
/// bancho.py) and verifies the content MD5 against the expected
/// checksum before returning it. Files are used server-side only and
/// never redistributed.
pub struct OfficialApiFileProvider {
    http: reqwest::Client,
    file_base_url: String,
    /// Maximum accepted file size (bounded workload).
    max_bytes: usize,
}

impl OfficialApiFileProvider {
    /// Create a file provider with the default download base URL and a
    /// 16 MiB size bound.
    pub fn new() -> Self {
        Self::with_base_url(DEFAULT_FILE_BASE_URL)
    }

    /// Create a file provider against a custom base URL; files are
    /// fetched from `{base}/osu/{beatmap_id}`.
    pub fn with_base_url(base_url: &str) -> Self {
        Self {
            http: reqwest::Client::new(),
            file_base_url: base_url.trim_end_matches('/').to_owned(),
            max_bytes: 16 * 1024 * 1024,
        }
    }

    /// Set the maximum accepted file size.
    pub fn with_max_bytes(mut self, max_bytes: usize) -> Self {
        self.max_bytes = max_bytes;
        self
    }
}

impl Default for OfficialApiFileProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl BeatmapFileProvider for OfficialApiFileProvider {
    async fn file_for(&self, beatmap: &BeatmapMetadata) -> Result<Vec<u8>, BeatmapLookupError> {
        let url = format!("{}/osu/{}", self.file_base_url, beatmap.beatmap_id.get());
        let response = self
            .http
            .get(url)
            .send()
            .await
            .map_err(|e| BeatmapLookupError::Unavailable(format!("download failed: {e}")))?;
        match response.status().as_u16() {
            200 => {}
            404 => return Err(BeatmapLookupError::Unknown),
            status => {
                return Err(BeatmapLookupError::Unavailable(format!(
                    "download HTTP {status}"
                )))
            }
        }
        let bytes = response
            .bytes()
            .await
            .map_err(|e| BeatmapLookupError::Unavailable(format!("download failed: {e}")))?;
        if bytes.len() > self.max_bytes {
            return Err(BeatmapLookupError::Unavailable(format!(
                "beatmap file exceeds {} bytes bound",
                self.max_bytes
            )));
        }
        // Integrity: the content must match the expected checksum.
        let digest = md5::Md5::digest(&bytes);
        let actual: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        if actual != beatmap.md5.to_ascii_lowercase() {
            return Err(BeatmapLookupError::Unavailable(format!(
                "beatmap file checksum mismatch: expected {}, got {actual}",
                beatmap.md5
            )));
        }
        Ok(bytes.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_json() -> serde_json::Value {
        serde_json::json!({
            "id": 75,
            "beatmapset_id": 1,
            "checksum": "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
            "status": "ranked",
            "ranked": 1,
            "mode": "osu",
            "mode_int": 0,
            "version": "Extra",
            "difficulty_rating": 5.37,
            "last_updated": "2015-05-18T13:52:06+00:00",
            "ranked_date": "2014-01-01T00:00:00+00:00",
            "beatmapset": {
                "title": "A Title",
                "artist": "An Artist",
                "creator": "Mapper"
            }
        })
    }

    #[test]
    fn maps_official_json_to_domain_metadata() {
        let api: ApiBeatmap = serde_json::from_value(sample_json()).unwrap();
        let metadata = metadata_from_json(api).unwrap();
        assert_eq!(metadata.beatmap_id.get(), 75);
        assert_eq!(metadata.beatmapset_id.get(), 1);
        assert_eq!(metadata.md5, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        assert_eq!(metadata.status, BeatmapStatus::Ranked);
        assert_eq!(metadata.ruleset, Ruleset::Osu);
        assert_eq!(metadata.mapper, "Mapper");
        assert_eq!(metadata.title, "A Title");
        assert_eq!(metadata.artist, "An Artist");
        assert_eq!(metadata.version, "Extra");
        assert!((metadata.difficulty_rating - 5.37).abs() < f64::EPSILON);
        assert_eq!(
            metadata.last_updated,
            Some(Timestamp::from_unix(1_431_957_126))
        );
        assert!(metadata.ranked_date.is_some());
        assert!(metadata.is_ranked_like());
    }

    #[test]
    fn status_strings_cover_all_official_codes() {
        for (name, code) in [
            ("graveyard", -2),
            ("wip", -1),
            ("pending", 0),
            ("ranked", 1),
            ("approved", 2),
            ("qualified", 3),
            ("loved", 4),
        ] {
            let status = status_from_str(name).unwrap();
            assert_eq!(status.official_code(), code);
            assert_eq!(BeatmapStatus::from_official_code(code), Some(status));
        }
        assert_eq!(status_from_str("nominating"), None);
    }

    #[test]
    fn identity_critical_fields_are_required() {
        // Missing checksum.
        let mut value = sample_json();
        value.as_object_mut().unwrap().remove("checksum");
        let api: ApiBeatmap = serde_json::from_value(value).unwrap();
        assert!(metadata_from_json(api).is_err());

        // Malformed checksum.
        let mut value = sample_json();
        value["checksum"] = serde_json::json!("not-md5");
        let api: ApiBeatmap = serde_json::from_value(value).unwrap();
        assert!(metadata_from_json(api).is_err());

        // Unknown status.
        let mut value = sample_json();
        value["status"] = serde_json::json!("nominating");
        let api: ApiBeatmap = serde_json::from_value(value).unwrap();
        assert!(metadata_from_json(api).is_err());

        // Unknown mode.
        let mut value = sample_json();
        value["mode"] = serde_json::json!("stream");
        let api: ApiBeatmap = serde_json::from_value(value).unwrap();
        assert!(metadata_from_json(api).is_err());
    }

    #[test]
    fn falls_back_to_ranked_code_and_mode_int() {
        let mut value = sample_json();
        let object = value.as_object_mut().unwrap();
        object.remove("status");
        object.remove("mode");
        value["ranked"] = serde_json::json!(4);
        value["mode_int"] = serde_json::json!(2);
        let api: ApiBeatmap = serde_json::from_value(value).unwrap();
        let metadata = metadata_from_json(api).unwrap();
        assert_eq!(metadata.status, BeatmapStatus::Loved);
        assert_eq!(metadata.ruleset, Ruleset::Catch);
    }

    #[test]
    fn parses_rfc3339_timestamps() {
        assert_eq!(
            parse_json_time("2015-05-18T13:52:06+00:00"),
            Some(Timestamp::from_unix(1_431_957_126))
        );
        assert_eq!(parse_json_time("not a date"), None);
    }
}
