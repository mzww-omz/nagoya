//! Media delivery and management endpoints (v0.10.0).
//!
//! Nagoya-defined web contracts (documented in `docs/protocol/lazer.md` and
//! OpenAPI):
//! - `GET /api/v2/media/{id}/{variant}` — public immutable variant delivery
//!   (`thumb` / `original`) with long-lived caching + ETag/304.
//! - `POST|DELETE /api/v2/auth/avatar` — own avatar upload/removal (cookie
//!   or bearer; CSRF required for cookie auth).
//! - `POST|DELETE /api/v2/auth/profile-cover` — own profile cover.
//! - `POST|DELETE /api/v2/mod/beatmapsets/{set_id}/cover` — moderator cover
//!   management accepting an image (`file`) or bounded `.osz`/zip archive
//!   (`archive`).
//!
//! Image validation, metadata stripping, thumbnail generation, dimensions,
//! ownership of references, replacement/deletion and orphan cleanup live in
//! `nagoya_core::MediaService`; these handlers only translate HTTP.

use std::sync::Arc;

use axum::extract::{Multipart, Path, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use nagoya_core::MediaError;
use nagoya_domain::{MediaAsset, MediaId, MediaVariant};
use serde_json::{json, Value};

use crate::oauth::LazerGatewayState;
use crate::web_auth::{resolve_auth, verify_csrf, AuthMethod};

fn error_response(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

pub(crate) fn media_url(id: MediaId, variant: MediaVariant) -> String {
    format!("/api/v2/media/{}/{}", id.get(), variant.as_str())
}

pub(crate) fn covers_json(asset: &MediaAsset) -> Value {
    let original = media_url(asset.id, MediaVariant::Original);
    let thumb = media_url(asset.id, MediaVariant::Thumb);
    json!({
        "cover": original,
        "cover@2x": original,
        "card": thumb,
        "card@2x": thumb,
        "list": thumb,
        "slimcover": thumb,
        "slimcover@2x": thumb,
    })
}

pub(crate) fn artwork_urls(id: Option<MediaId>) -> Option<(String, String)> {
    id.map(|id| {
        (
            media_url(id, MediaVariant::Original),
            media_url(id, MediaVariant::Thumb),
        )
    })
}

pub(crate) fn asset_json(asset: &MediaAsset) -> Value {
    json!({
        "id": asset.id.get(),
        "kind": asset.kind.as_str(),
        "format": asset.format.as_str(),
        "width": asset.width,
        "height": asset.height,
        "byte_size": asset.byte_size,
        "url": media_url(asset.id, MediaVariant::Original),
        "thumb_url": media_url(asset.id, MediaVariant::Thumb),
    })
}

/// Attach the `covers` object to one beatmapset JSON from media storage.
pub(crate) async fn decorate_beatmapset_cover(
    state: &LazerGatewayState,
    beatmapset_id: u64,
    body: &mut Value,
) {
    let Some(media) = state.media.as_ref() else {
        return;
    };
    if let Ok(Some(asset)) = media.beatmap_cover(beatmapset_id).await {
        body["covers"] = covers_json(&asset);
    }
}

/// Batch decorate beatmapsets keyed by `id` in an array of JSON objects.
pub(crate) async fn decorate_beatmapsets_covers(state: &LazerGatewayState, sets: &mut [Value]) {
    let Some(media) = state.media.as_ref() else {
        return;
    };
    let ids: Vec<u64> = sets
        .iter()
        .filter_map(|set| set.get("id").and_then(Value::as_u64))
        .collect();
    if ids.is_empty() {
        return;
    }
    if let Ok(covers) = media.beatmap_covers(&ids).await {
        for set in sets.iter_mut() {
            if let Some(id) = set.get("id").and_then(Value::as_u64) {
                if let Some(asset) = covers.get(&id) {
                    set["covers"] = covers_json(asset);
                }
            }
        }
    }
}

fn media_error(err: MediaError) -> Response {
    let status =
        StatusCode::from_u16(err.http_status()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    match err {
        MediaError::Storage(_) => {
            error_response(StatusCode::INTERNAL_SERVER_ERROR, "media storage failed")
        }
        other => error_response(status, &other.to_string()),
    }
}

async fn require_user(
    state: &LazerGatewayState,
    headers: &HeaderMap,
) -> Result<(nagoya_domain::UserId, AuthMethod), Response> {
    let auth = match resolve_auth(state, headers).await {
        Ok(Some(auth)) => auth,
        Ok(None) => {
            return Err(error_response(
                StatusCode::UNAUTHORIZED,
                "authentication required",
            ))
        }
        Err(status) => return Err(status.into_response()),
    };
    verify_csrf(headers, auth.method)?;
    Ok((auth.user_id, auth.method))
}

async fn require_moderator(
    state: &LazerGatewayState,
    headers: &HeaderMap,
) -> Result<(nagoya_domain::UserId, AuthMethod), Response> {
    let (auth, _social) = crate::moderation::require_moderator_auth(state, headers).await?;
    verify_csrf(headers, auth.method)?;
    Ok((auth.user_id, auth.method))
}

pub(crate) struct UploadedFile {
    pub(crate) field: String,
    pub(crate) bytes: Vec<u8>,
}

/// Read the first file part from a bounded multipart request. Field names
/// and filenames from the client are never used as paths.
pub(crate) async fn read_upload(
    multipart: &mut Multipart,
    max_bytes: usize,
) -> Result<UploadedFile, Response> {
    loop {
        let field = match multipart.next_field().await {
            Ok(Some(field)) => field,
            Ok(None) => return Err(error_response(StatusCode::BAD_REQUEST, "missing file part")),
            Err(_) => {
                return Err(error_response(
                    StatusCode::BAD_REQUEST,
                    "malformed multipart body",
                ))
            }
        };
        let name = field.name().unwrap_or("").to_owned();
        if name != "file" && name != "archive" {
            continue;
        }
        let bytes = match field.bytes().await {
            Ok(bytes) => bytes,
            Err(_) => {
                return Err(error_response(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "upload exceeds the configured body limit",
                ))
            }
        };
        if bytes.is_empty() {
            return Err(error_response(
                StatusCode::UNPROCESSABLE_ENTITY,
                "upload is empty",
            ));
        }
        if bytes.len() > max_bytes {
            return Err(error_response(
                StatusCode::UNPROCESSABLE_ENTITY,
                &format!("upload exceeds the {max_bytes}-byte limit"),
            ));
        }
        return Ok(UploadedFile {
            field: name,
            bytes: bytes.to_vec(),
        });
    }
}

/// `GET /api/v2/media/{id}/{variant}` — public media variant.
pub async fn get_media(
    State(state): State<Arc<LazerGatewayState>>,
    Path((raw_id, raw_variant)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    let Some(media) = state.media.as_ref() else {
        return error_response(StatusCode::NOT_FOUND, "media is not configured");
    };
    let Ok(id) = raw_id.parse::<u64>() else {
        return error_response(StatusCode::NOT_FOUND, "media not found");
    };
    if id == 0 {
        return error_response(StatusCode::NOT_FOUND, "media not found");
    }
    let Some(variant) = MediaVariant::parse(&raw_variant) else {
        return error_response(StatusCode::NOT_FOUND, "media variant not found");
    };
    let fetched = match media.get_blob(MediaId(id), variant).await {
        Ok(Some(fetched)) => fetched,
        Ok(None) => return error_response(StatusCode::NOT_FOUND, "media not found"),
        Err(err) => return media_error(err),
    };
    let (asset, bytes) = fetched;
    let etag = format!(
        "\"{}-{}-{}\"",
        asset.id.get(),
        variant.as_str(),
        asset.sha256
    );
    if headers
        .get(header::IF_NONE_MATCH)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.split(',').any(|part| part.trim() == etag))
    {
        let mut response = StatusCode::NOT_MODIFIED.into_response();
        response.headers_mut().insert(
            header::ETAG,
            header::HeaderValue::from_str(&etag)
                .unwrap_or_else(|_| header::HeaderValue::from_static("\"media\"")),
        );
        response.headers_mut().insert(
            header::CACHE_CONTROL,
            header::HeaderValue::from_static("public, max-age=31536000, immutable"),
        );
        return response;
    }
    let mut response = (StatusCode::OK, bytes).into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        header::HeaderValue::from_static(asset.format.mime()),
    );
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("public, max-age=31536000, immutable"),
    );
    response.headers_mut().insert(
        header::ETAG,
        header::HeaderValue::from_str(&etag)
            .unwrap_or_else(|_| header::HeaderValue::from_static("\"media\"")),
    );
    response.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        header::HeaderValue::from_static("nosniff"),
    );
    response
}

fn media_service(state: &LazerGatewayState) -> Result<&Arc<nagoya_core::MediaService>, Response> {
    state
        .media
        .as_ref()
        .ok_or_else(|| error_response(StatusCode::SERVICE_UNAVAILABLE, "media is not configured"))
}

/// `POST /api/v2/auth/avatar` — upload/replace own avatar.
pub async fn upload_avatar(
    State(state): State<Arc<LazerGatewayState>>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Response {
    let (user_id, _) = match require_user(&state, &headers).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let media = match media_service(&state) {
        Ok(media) => media,
        Err(response) => return response,
    };
    let upload = match read_upload(&mut multipart, media.config().max_upload_bytes).await {
        Ok(upload) => upload,
        Err(response) => return response,
    };
    match media.set_avatar(user_id, &upload.bytes).await {
        Ok(asset) => (
            StatusCode::OK,
            Json(json!({
                "avatar_url": media_url(asset.id, MediaVariant::Thumb),
                "media": asset_json(&asset),
            })),
        )
            .into_response(),
        Err(err) => media_error(err),
    }
}

/// `DELETE /api/v2/auth/avatar` — remove own avatar (restores default).
pub async fn delete_avatar(
    State(state): State<Arc<LazerGatewayState>>,
    headers: HeaderMap,
) -> Response {
    let (user_id, _) = match require_user(&state, &headers).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let media = match media_service(&state) {
        Ok(media) => media,
        Err(response) => return response,
    };
    match media.remove_avatar(user_id).await {
        Ok(()) => (StatusCode::OK, Json(json!({ "avatar_url": Value::Null }))).into_response(),
        Err(err) => media_error(err),
    }
}

/// `POST /api/v2/auth/profile-cover` — upload/replace own profile cover.
pub async fn upload_profile_cover(
    State(state): State<Arc<LazerGatewayState>>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Response {
    let (user_id, _) = match require_user(&state, &headers).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let media = match media_service(&state) {
        Ok(media) => media,
        Err(response) => return response,
    };
    let upload = match read_upload(&mut multipart, media.config().max_upload_bytes).await {
        Ok(upload) => upload,
        Err(response) => return response,
    };
    match media.set_profile_cover(user_id, &upload.bytes).await {
        Ok(asset) => (
            StatusCode::OK,
            Json(json!({
                "profile_cover_url": media_url(asset.id, MediaVariant::Original),
                "media": asset_json(&asset),
            })),
        )
            .into_response(),
        Err(err) => media_error(err),
    }
}

/// `DELETE /api/v2/auth/profile-cover` — remove own profile cover.
pub async fn delete_profile_cover(
    State(state): State<Arc<LazerGatewayState>>,
    headers: HeaderMap,
) -> Response {
    let (user_id, _) = match require_user(&state, &headers).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let media = match media_service(&state) {
        Ok(media) => media,
        Err(response) => return response,
    };
    match media.remove_profile_cover(user_id).await {
        Ok(()) => (
            StatusCode::OK,
            Json(json!({ "profile_cover_url": Value::Null })),
        )
            .into_response(),
        Err(err) => media_error(err),
    }
}

async fn validate_beatmapset(state: &LazerGatewayState, set_id: u64) -> Result<(), Response> {
    let Some(sets) = state.beatmap_sets.as_ref() else {
        return Err(error_response(
            StatusCode::NOT_FOUND,
            "beatmap discovery is not configured",
        ));
    };
    let Some(set_id) = nagoya_domain::BeatmapsetId::new(set_id) else {
        return Err(error_response(
            StatusCode::NOT_FOUND,
            "beatmapset not found",
        ));
    };
    match sets.set_by_id(set_id).await {
        Ok(_) => Ok(()),
        Err(nagoya_beatmaps::BeatmapLookupError::Unknown) => Err(error_response(
            StatusCode::NOT_FOUND,
            "beatmapset not found",
        )),
        Err(nagoya_beatmaps::BeatmapLookupError::Unavailable(_)) => Err(error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "beatmap provider unavailable",
        )),
    }
}

/// `POST /api/v2/mod/beatmapsets/{set_id}/cover` — moderator cover upload
/// (image `file` or bounded `.osz`/zip `archive`).
pub async fn upload_beatmap_cover(
    State(state): State<Arc<LazerGatewayState>>,
    Path(set_id): Path<u64>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Response {
    if let Err(response) = require_moderator(&state, &headers).await {
        return response;
    }
    if let Err(response) = validate_beatmapset(&state, set_id).await {
        return response;
    }
    let media = match media_service(&state) {
        Ok(media) => media,
        Err(response) => return response,
    };
    let upload = match read_upload(&mut multipart, media.config().max_upload_bytes).await {
        Ok(upload) => upload,
        Err(response) => return response,
    };
    let is_archive = upload.field == "archive"
        || upload.bytes.starts_with(b"PK\x03\x04")
        || upload.bytes.starts_with(b"PK\x05\x06");
    let result = if is_archive {
        media
            .set_beatmap_cover_from_archive(set_id, &upload.bytes)
            .await
    } else {
        media.set_beatmap_cover(set_id, &upload.bytes).await
    };
    match result {
        Ok(asset) => (
            StatusCode::OK,
            Json(json!({
                "beatmapset_id": set_id,
                "covers": covers_json(&asset),
                "media": asset_json(&asset),
            })),
        )
            .into_response(),
        Err(err) => media_error(err),
    }
}

/// `DELETE /api/v2/mod/beatmapsets/{set_id}/cover` — remove a cover.
pub async fn delete_beatmap_cover(
    State(state): State<Arc<LazerGatewayState>>,
    Path(set_id): Path<u64>,
    headers: HeaderMap,
) -> Response {
    if let Err(response) = require_moderator(&state, &headers).await {
        return response;
    }
    if let Err(response) = validate_beatmapset(&state, set_id).await {
        return response;
    }
    let media = match media_service(&state) {
        Ok(media) => media,
        Err(response) => return response,
    };
    match media.remove_beatmap_cover(set_id).await {
        Ok(()) => (
            StatusCode::OK,
            Json(json!({ "beatmapset_id": set_id, "covers": Value::Null })),
        )
            .into_response(),
        Err(err) => media_error(err),
    }
}

/// `GET /api/v2/auth/media-usage` — the current user's stored media
/// usage against the configured limits (v0.11.0). Cookie or bearer
/// auth; read-only.
pub async fn get_my_media_usage(
    State(state): State<Arc<LazerGatewayState>>,
    headers: HeaderMap,
) -> Response {
    let auth = match resolve_auth(&state, &headers).await {
        Ok(Some(auth)) => auth,
        Ok(None) => {
            return error_response(StatusCode::UNAUTHORIZED, "authentication required");
        }
        Err(status) => return status.into_response(),
    };
    let media = match media_service(&state) {
        Ok(media) => media,
        Err(response) => return response,
    };
    match media.user_usage(auth.user_id).await {
        Ok((count, bytes)) => {
            let config = media.config();
            (
                StatusCode::OK,
                Json(json!({
                    "assets": count,
                    "bytes": bytes,
                    "limits": {
                        "per_user_bytes": config.per_user_bytes,
                        "max_upload_bytes": config.max_upload_bytes,
                        "uploads_per_minute": config.uploads_per_minute,
                    },
                })),
            )
                .into_response()
        }
        Err(err) => media_error(err),
    }
}

/// `GET /api/v2/mod/media/usage` — global media usage, configured
/// limits and the heaviest owners (v0.11.0, moderator only). No
/// filesystem paths or other operational internals are exposed.
pub async fn get_mod_media_usage(
    State(state): State<Arc<LazerGatewayState>>,
    headers: HeaderMap,
) -> Response {
    // Read-only: moderator authorization without the CSRF check
    // (which applies to state-changing cookie requests only).
    if let Err(response) = crate::moderation::require_moderator_auth(&state, &headers).await {
        return response;
    }
    let media = match media_service(&state) {
        Ok(media) => media,
        Err(response) => return response,
    };
    let (total_count, total_bytes) = match media.total_usage().await {
        Ok(usage) => usage,
        Err(err) => return media_error(err),
    };
    let top = match media.top_users(20).await {
        Ok(top) => top,
        Err(err) => return media_error(err),
    };
    let config = media.config();
    let owners: Vec<serde_json::Value> = top
        .iter()
        .map(|(user_id, count, bytes)| {
            json!({
                "user_id": user_id.get(),
                "assets": count,
                "bytes": bytes,
            })
        })
        .collect();
    (
        StatusCode::OK,
        Json(json!({
            "assets": total_count,
            "bytes": total_bytes,
            "limits": {
                "per_user_bytes": config.per_user_bytes,
                "global_bytes": config.global_bytes,
                "max_upload_bytes": config.max_upload_bytes,
                "uploads_per_minute": config.uploads_per_minute,
                "max_concurrent_processing": config.max_concurrent_processing,
                "orphan_grace_secs": config.orphan_grace_secs,
            },
            "top_owners": owners,
        })),
    )
        .into_response()
}

/// `POST /api/v2/mod/media/cleanup` — run the bounded orphan sweep
/// (v0.11.0, moderator only). Only unreferenced assets older than
/// the configured grace period are removed; referenced assets are
/// never deleted. CSRF-protected when cookie-authenticated.
pub async fn run_media_cleanup(
    State(state): State<Arc<LazerGatewayState>>,
    headers: HeaderMap,
) -> Response {
    if let Err(response) = require_moderator(&state, &headers).await {
        return response;
    }
    let media = match media_service(&state) {
        Ok(media) => media,
        Err(response) => return response,
    };
    match media.cleanup_orphans(nagoya_domain::Timestamp::now()).await {
        Ok(deleted) => (
            StatusCode::OK,
            Json(json!({
                "deleted": deleted,
                "grace_secs": media.config().orphan_grace_secs,
            })),
        )
            .into_response(),
        Err(err) => media_error(err),
    }
}
