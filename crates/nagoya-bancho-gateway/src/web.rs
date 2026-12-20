//! osu!stable web endpoints (the `osu.localhost` surface used with
//! `-devserver localhost`).
//!
//! Evidence: the actual osu!stable client (build of 2026-12-19, launched
//! under Wine with `-devserver localhost`) requests these endpoints during
//! startup; response shapes are verified against the maintained reference
//! implementation osuTitanic/titanic
//! (`services/deck/internal/routes/menu.go`, `seasonal.go`) and recorded in
//! `docs/verification/actual-client-report.md`.
//!
//! Nagoya serves no third-party banner, seasonal, or beatmap content, so
//! the responses are valid-but-empty. Beatmap downloads (`/d/{id}`) are
//! deliberately not implemented: redistributing beatmap archives without
//! permission is prohibited (see `docs/compatibility.md`).

use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use std::path::{Path, PathBuf};

use crate::handler::BanchoGatewayState;
use std::sync::Arc;

/// Maximum avatar file size served from the configured directory.
pub const MAX_AVATAR_BYTES: u64 = 2 * 1024 * 1024;

/// `GET /menu-content.json` — main menu banner content.
///
/// Reference shape: `{"images":[{"image","url","IsCurrent","begins","expires"}]}`.
/// Nagoya configures no banner images, so the list is empty.
pub async fn menu_content() -> Response {
    json(r#"{"images":[]}"#)
}

/// `GET /web/osu-getseasonal.php` — seasonal background image URLs.
///
/// Reference shape: a JSON array of image URL strings. Nagoya configures
/// no seasonal backgrounds, so the array is empty.
pub async fn seasonal_backgrounds() -> Response {
    json("[]")
}

/// `GET /web/osu-title-image.php` — menu icon image.
///
/// Reference behavior when no icon is configured: `200 OK` with an empty
/// body (the client tolerates this).
pub async fn title_image() -> Response {
    StatusCode::OK.into_response()
}

/// `GET /{id}` on the avatar host (`a.localhost`) — serve an
/// operator-provided avatar file, or an honest 404.
///
/// Contract evidence: bancho.py @ `f10c03a3` `ext/Caddyfile` and
/// `ext/nginx.conf.example` serve `a.<domain>` from `<data>/avatars`
/// with `try_files {path} {path}.png {path}.jpg {path}.gif
/// {path}.jpeg {path}.jfif default.jpg =404`. Nagoya ships no avatar
/// assets and implements no upload surface; operators may place files in
/// `NAGOYA_AVATARS_DIR`. Without a configured directory (or when the
/// requested file is absent) the endpoint answers 404 — it never
/// fabricates an image. Only numeric user IDs (+ optional image
/// extension) and `default.jpg` are accepted (no traversal).
pub async fn avatar(
    axum::extract::State(state): axum::extract::State<Arc<BanchoGatewayState>>,
    axum::extract::Path(avatar_path): axum::extract::Path<String>,
    headers: HeaderMap,
) -> Response {
    let host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let is_avatar_host = host == "a.localhost" || host.starts_with("a.");
    if !is_avatar_host {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some(dir) = state.avatars_dir.as_deref() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(path) = resolve_avatar_path(dir, &avatar_path) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(meta) = std::fs::metadata(&path) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if !meta.is_file() || meta.len() > MAX_AVATAR_BYTES {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Ok(bytes) = std::fs::read(&path) else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            "avatar storage unavailable",
        )
            .into_response();
    };
    let content_type = match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => "image/png",
        "jpg" | "jpeg" | "jfif" => "image/jpeg",
        "gif" => "image/gif",
        _ => "application/octet-stream",
    };
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, content_type)],
        bytes,
    )
        .into_response()
}

/// Resolve an avatar request path inside `dir`, bounded to numeric user
/// IDs with optional image extension, or `default.jpg`.
fn resolve_avatar_path(dir: &Path, request_path: &str) -> Option<PathBuf> {
    if request_path.is_empty() || request_path.len() > 64 {
        return None;
    }
    if request_path.contains('/') || request_path.contains('\\') || request_path.contains("..") {
        return None;
    }
    let some_request_exact = dir.join(request_path);
    if request_path != "default" && some_request_exact.is_file() {
        return Some(some_request_exact);
    }
    let lower = request_path.to_ascii_lowercase();
    if lower == "default.jpg" || lower == "default" {
        return Some(dir.join("default.jpg"));
    }
    let (base, _extension) = match lower.rsplit_once('.') {
        Some((base, ext)) if matches!(ext, "png" | "jpg" | "jpeg" | "gif" | "jfif") => {
            (base, Some(ext))
        }
        _ => (lower.as_str(), None),
    };
    if base.is_empty() || base.len() > 12 || !base.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    for ext in ["png", "jpg", "jpeg", "gif", "jfif"] {
        let candidate = dir.join(format!("{base}.{ext}"));
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    let default = dir.join("default.jpg");
    if default.is_file() {
        Some(default)
    } else {
        None
    }
}

fn json(body: &'static str) -> Response {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/json")],
        body,
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::to_bytes;

    async fn body_of(response: Response) -> (StatusCode, String) {
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 4096).await.expect("body");
        (status, String::from_utf8(bytes.to_vec()).expect("utf-8"))
    }

    #[tokio::test]
    async fn menu_content_is_valid_empty_json() {
        let (status, body) = body_of(menu_content().await).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, r#"{"images":[]}"#);
        let parsed: serde_json::Value = serde_json::from_str(&body).expect("valid json");
        assert_eq!(parsed["images"].as_array().map(Vec::len), Some(0));
    }

    #[tokio::test]
    async fn seasonal_backgrounds_is_valid_empty_json_array() {
        let (status, body) = body_of(seasonal_backgrounds().await).await;
        assert_eq!(status, StatusCode::OK);
        let parsed: serde_json::Value = serde_json::from_str(&body).expect("valid json");
        assert_eq!(parsed.as_array().map(Vec::len), Some(0));
    }

    #[tokio::test]
    async fn title_image_is_empty_ok() {
        let (status, body) = body_of(title_image().await).await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.is_empty());
    }
}
