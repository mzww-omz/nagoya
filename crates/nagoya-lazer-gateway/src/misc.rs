//! Miscellaneous lazer API endpoints requested by the actual client.
//!
//! Evidence: ppy/osu @ `88a1332` request classes and response models
//! (pinned reference; see `docs/protocol/lazer.md`), observed failing
//! against Nagoya in `docs/verification/actual-client-report.md`.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Serialize;

/// `GET /api/v2/seasonal-backgrounds`.
///
/// Contract (ppy/osu @ `88a1332`):
/// - `GetSeasonalBackgroundsRequest.cs`: `Target => "seasonal-backgrounds"`
///   (requested as `{APIUrl}/api/v2/seasonal-backgrounds`, anonymous —
///   the actual client issues it before login).
/// - `APISeasonalBackgrounds.cs`: JSON names `ends_at` (DateTimeOffset)
///   and `backgrounds` (list of `{ "url" }`).
///
/// Nagoya serves no third-party seasonal background content, so the
/// list is empty; `ends_at` is a fixed far-future timestamp (the empty
/// set never expires within any realistic session).
pub async fn seasonal_backgrounds() -> Response {
    #[derive(Serialize)]
    struct SeasonalBackgrounds {
        ends_at: &'static str,
        backgrounds: [(); 0],
    }

    (
        StatusCode::OK,
        axum::Json(SeasonalBackgrounds {
            ends_at: "2099-12-31T23:59:59+00:00",
            backgrounds: [],
        }),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::to_bytes;

    #[tokio::test]
    async fn seasonal_backgrounds_matches_client_contract() {
        let response = seasonal_backgrounds().await;
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = to_bytes(response.into_body(), 4096).await.expect("body");
        let parsed: serde_json::Value = serde_json::from_slice(&bytes).expect("valid json");
        // ppy/osu APISeasonalBackgrounds JSON names.
        assert!(parsed["ends_at"].is_string());
        assert_eq!(parsed["backgrounds"].as_array().map(Vec::len), Some(0));
        // ends_at must parse as a DateTimeOffset for Newtonsoft.Json.
        let ends_at = parsed["ends_at"].as_str().expect("ends_at string");
        assert!(ends_at.contains('T') && ends_at.contains("+00:00"));
    }
}
