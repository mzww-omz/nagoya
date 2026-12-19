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

use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};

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
