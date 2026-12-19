//! Shared request-parameter parsing for the lazer gateway.
//!
//! The pinned osu!lazer client sends POST parameters in three different
//! shapes depending on the request class: query string, JSON body, and
//! `multipart/form-data` (osu.Framework `WebRequest.AddParameter`
//! behaviour — observed 2026-12-19 on `/oauth/token`,
//! `POST /api/v2/chat/channels/{id}/messages` and
//! `POST /api/v2/beatmaps/{id}/solo/scores`, which 415'd before the
//! multipart branch existed; see
//! `docs/verification/actual-client-report.md`). osu-web's `get_params`
//! reads query and body parameters interchangeably, so the gateway
//! merges them the same way.
//!
//! Parsing is bounded: at most [`MAX_FIELDS`] fields and
//! [`MAX_FIELD_BYTES`] bytes per field value are accepted from a
//! multipart body; the request body itself is bounded by axum's
//! `DefaultBodyLimit`.

use std::collections::HashMap;

use axum::body::Bytes;
use axum::http::{header, HeaderMap};
use serde_json::Value;

/// Maximum number of fields accepted from one multipart body.
pub(crate) const MAX_FIELDS: usize = 64;
/// Maximum size of a single multipart field value.
pub(crate) const MAX_FIELD_BYTES: usize = 8192;

/// Merge query-string and body parameters (query first; body entries
/// never override query entries — osu-web `get_params` precedence).
pub(crate) async fn merged_params(
    query: &HashMap<String, String>,
    headers: &HeaderMap,
    body: Bytes,
) -> HashMap<String, String> {
    let mut params = query.clone();
    for (k, v) in body_params(headers, body).await {
        params.entry(k).or_insert(v);
    }
    params
}

/// Parse body parameters in any honored content type: JSON object,
/// `multipart/form-data`, or `application/x-www-form-urlencoded`.
/// Unknown content types yield no parameters (callers validate the
/// fields they require and fail closed).
pub(crate) async fn body_params(headers: &HeaderMap, body: Bytes) -> HashMap<String, String> {
    let mut params = HashMap::new();
    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    if content_type.contains("json") {
        if let Ok(Value::Object(map)) = serde_json::from_slice::<Value>(&body) {
            for (k, v) in map {
                let s = match v {
                    Value::String(s) => s,
                    Value::Bool(b) => b.to_string(),
                    Value::Number(n) => n.to_string(),
                    _ => continue,
                };
                params.entry(k).or_insert(s);
            }
        }
    } else if content_type.contains("multipart/form-data") {
        for (k, v) in parse_multipart_params(&content_type, body).await {
            params.entry(k).or_insert(v);
        }
    } else if !body.is_empty() {
        if let Ok(form) = serde_urlencoded::from_bytes::<Vec<(String, String)>>(&body) {
            for (k, v) in form {
                params.entry(k).or_insert(v);
            }
        }
    }
    params
}

/// Parse multipart/form-data fields from a raw request body, bounded
/// by [`MAX_FIELDS`] fields and [`MAX_FIELD_BYTES`] per value.
/// Malformed input yields the fields parsed so far (callers validate
/// required fields and fail closed).
async fn parse_multipart_params(content_type: &str, body: Bytes) -> Vec<(String, String)> {
    let Some(boundary) = content_type
        .split("boundary=")
        .nth(1)
        .map(|b| b.trim().trim_matches('"').to_owned())
    else {
        return Vec::new();
    };
    let stream =
        futures_util::stream::once(async move { Ok::<Bytes, std::convert::Infallible>(body) });
    let mut multipart = multer::Multipart::new(stream, boundary);
    let mut out = Vec::new();
    while out.len() < MAX_FIELDS {
        let field = match multipart.next_field().await {
            Ok(Some(field)) => field,
            _ => break,
        };
        let name = field.name().unwrap_or_default().to_owned();
        let text = match field.text().await {
            Ok(text) => text,
            Err(_) => break,
        };
        if text.len() > MAX_FIELD_BYTES {
            break;
        }
        out.push((name, text));
    }
    out
}
