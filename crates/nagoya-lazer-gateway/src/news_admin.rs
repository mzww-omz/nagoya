//! Moderator news management endpoints (v0.10.0).
//!
//! Nagoya-defined contracts (docs/protocol/lazer.md + OpenAPI):
//! - `GET /api/v2/mod/news` — list all posts including drafts
//! - `POST /api/v2/mod/news` — create a draft or published post
//! - `PUT /api/v2/mod/news/{id}` — edit content/visibility (publish/unpublish)
//! - `DELETE /api/v2/mod/news/{id}` — delete a post
//! - `POST|DELETE /api/v2/mod/news/{id}/artwork` — attach/remove artwork
//!
//! Authorization is enforced server-side by the shared social service
//! (`moderator` privilege), with CSRF protection for cookie-auth writes.

use std::sync::Arc;

use axum::extract::{Multipart, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use nagoya_core::{NewNewsPost, NewsError, UpdateNewsPost};
use nagoya_domain::Timestamp;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::moderation::require_moderator_auth;
use crate::oauth::LazerGatewayState;
use crate::web_auth::verify_csrf;

fn error_response(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

fn news_error_response(err: NewsError) -> Response {
    match err {
        NewsError::NotFound => error_response(StatusCode::NOT_FOUND, "news post not found"),
        NewsError::DuplicateSlug => {
            error_response(StatusCode::CONFLICT, "news slug already exists")
        }
        NewsError::InvalidPost(message) => {
            error_response(StatusCode::UNPROCESSABLE_ENTITY, &message)
        }
        NewsError::UnknownAuthor => error_response(StatusCode::FORBIDDEN, "author is not eligible"),
        NewsError::Storage(_) => {
            error_response(StatusCode::INTERNAL_SERVER_ERROR, "news storage failed")
        }
    }
}

fn media_error_response(err: nagoya_core::MediaError) -> Response {
    match err {
        nagoya_core::MediaError::Storage(_) => {
            error_response(StatusCode::INTERNAL_SERVER_ERROR, "media storage failed")
        }
        other => {
            let status = StatusCode::from_u16(other.http_status())
                .unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
            error_response(status, &other.to_string())
        }
    }
}

async fn authorize_write(
    state: &LazerGatewayState,
    headers: &HeaderMap,
) -> Result<nagoya_domain::UserId, Response> {
    let (auth, _social) = require_moderator_auth(state, headers).await?;
    verify_csrf(headers, auth.method)?;
    Ok(auth.user_id)
}

async fn authorize_read(state: &LazerGatewayState, headers: &HeaderMap) -> Result<(), Response> {
    require_moderator_auth(state, headers).await.map(|_| ())
}

async fn admin_post_json(state: &LazerGatewayState, post: &nagoya_core::NewsPost) -> Value {
    let author = match state.accounts.find_user(post.author_id).await {
        Ok(Some(user)) => user.username.as_str().to_owned(),
        _ => String::new(),
    };
    let mut body = json!({
        "id": post.id,
        "slug": post.slug,
        "title": post.title,
        "author": author,
        "author_id": post.author_id.get(),
        "published_at": format!("{}Z", crate::me::unix_to_iso(post.published_at.unix())),
        "updated_at": format!("{}Z", crate::me::unix_to_iso(post.updated_at.unix())),
        "visible": post.visible,
        "status": if post.visible { "published" } else { "draft" },
        "body": post.body,
        "preview": post.body.chars().take(255).collect::<String>(),
    });
    if let Some((artwork_url, artwork_thumb_url)) = crate::media::artwork_urls(post.art_media_id) {
        body["artwork_url"] = json!(artwork_url);
        body["artwork_thumb_url"] = json!(artwork_thumb_url);
    }
    body
}

#[derive(Debug, Deserialize)]
pub struct AdminListQuery {
    limit: Option<u32>,
    before_published_at: Option<i64>,
    before_id: Option<u64>,
}

/// `GET /api/v2/mod/news` — all posts including drafts (moderator only).
pub async fn list_news(
    State(state): State<Arc<LazerGatewayState>>,
    Query(query): Query<AdminListQuery>,
    headers: HeaderMap,
) -> Response {
    if let Err(response) = authorize_read(&state, &headers).await {
        return response;
    }
    let Some(news) = state.news.as_ref() else {
        return error_response(StatusCode::NOT_FOUND, "news is not configured");
    };
    let before = match (query.before_published_at, query.before_id) {
        (Some(at), Some(id)) => Some((at, id)),
        _ => None,
    };
    let posts = match news.list_all(query.limit.unwrap_or(50), before).await {
        Ok(posts) => posts,
        Err(err) => return news_error_response(err),
    };
    let mut out = Vec::with_capacity(posts.len());
    for post in &posts {
        out.push(admin_post_json(&state, post).await);
    }
    (StatusCode::OK, Json(json!({ "posts": out }))).into_response()
}

#[derive(Debug, Deserialize)]
pub struct CreateNewsRequest {
    title: String,
    slug: Option<String>,
    body: String,
    #[serde(default)]
    visible: bool,
}

/// `POST /api/v2/mod/news` — create a draft or published post.
pub async fn create_news(
    State(state): State<Arc<LazerGatewayState>>,
    headers: HeaderMap,
    Json(request): Json<CreateNewsRequest>,
) -> Response {
    let author_id = match authorize_write(&state, &headers).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let Some(news) = state.news.as_ref() else {
        return error_response(StatusCode::NOT_FOUND, "news is not configured");
    };
    let slug = request
        .slug
        .unwrap_or_else(|| nagoya_core::slugify(&request.title));
    if slug.is_empty() {
        return error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "title does not produce a usable slug; provide a slug",
        );
    }
    let new = NewNewsPost {
        slug,
        title: request.title,
        body: request.body,
        author_id,
        published_at: Timestamp::now(),
    };
    match news.create_post(new, request.visible).await {
        Ok(post) => {
            let body = admin_post_json(&state, &post).await;
            (StatusCode::CREATED, Json(body)).into_response()
        }
        Err(err) => news_error_response(err),
    }
}

#[derive(Debug, Deserialize)]
pub struct UpdateNewsRequest {
    title: String,
    slug: String,
    body: String,
    visible: bool,
}

/// `PUT /api/v2/mod/news/{id}` — edit content and publish/unpublish.
pub async fn update_news(
    State(state): State<Arc<LazerGatewayState>>,
    Path(post_id): Path<u64>,
    headers: HeaderMap,
    Json(request): Json<UpdateNewsRequest>,
) -> Response {
    if let Err(response) = authorize_write(&state, &headers).await {
        return response;
    }
    let Some(news) = state.news.as_ref() else {
        return error_response(StatusCode::NOT_FOUND, "news is not configured");
    };
    let update = UpdateNewsPost {
        slug: request.slug,
        title: request.title,
        body: request.body,
        visible: request.visible,
    };
    match news.update_post(post_id, update, Timestamp::now()).await {
        Ok(post) => (StatusCode::OK, Json(admin_post_json(&state, &post).await)).into_response(),
        Err(err) => news_error_response(err),
    }
}

/// `DELETE /api/v2/mod/news/{id}` — permanently delete a post.
pub async fn delete_news(
    State(state): State<Arc<LazerGatewayState>>,
    Path(post_id): Path<u64>,
    headers: HeaderMap,
) -> Response {
    if let Err(response) = authorize_write(&state, &headers).await {
        return response;
    }
    let Some(news) = state.news.as_ref() else {
        return error_response(StatusCode::NOT_FOUND, "news is not configured");
    };
    let art = match news.get_any(post_id).await {
        Ok(Some(post)) => post.art_media_id,
        Ok(None) => return error_response(StatusCode::NOT_FOUND, "news post not found"),
        Err(err) => return news_error_response(err),
    };
    match news.delete_post(post_id).await {
        Ok(true) => {
            if let (Some(media), Some(art_id)) = (state.media.as_ref(), art) {
                let _ = media.delete_if_unreferenced(art_id).await;
            }
            StatusCode::NO_CONTENT.into_response()
        }
        Ok(false) => error_response(StatusCode::NOT_FOUND, "news post not found"),
        Err(err) => news_error_response(err),
    }
}

/// `POST /api/v2/mod/news/{id}/artwork` — upload/replace news artwork.
pub async fn upload_news_art(
    State(state): State<Arc<LazerGatewayState>>,
    Path(post_id): Path<u64>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Response {
    let author_id = match authorize_write(&state, &headers).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let Some(media) = state.media.as_ref() else {
        return error_response(StatusCode::SERVICE_UNAVAILABLE, "media is not configured");
    };
    let upload =
        match crate::media::read_upload(&mut multipart, media.config().max_upload_bytes).await {
            Ok(upload) => upload,
            Err(response) => return response,
        };
    match media
        .set_news_art(Some(author_id), post_id, &upload.bytes)
        .await
    {
        Ok((asset, post)) => {
            let artwork_url =
                crate::media::media_url(asset.id, nagoya_domain::MediaVariant::Original);
            let artwork_thumb_url =
                crate::media::media_url(asset.id, nagoya_domain::MediaVariant::Thumb);
            (
                StatusCode::OK,
                Json(json!({
                    "post": admin_post_json(&state, &post).await,
                    "artwork_url": artwork_url,
                    "artwork_thumb_url": artwork_thumb_url,
                    "media": crate::media::asset_json(&asset),
                })),
            )
                .into_response()
        }
        Err(err) => media_error_response(err),
    }
}

/// `DELETE /api/v2/mod/news/{id}/artwork` — remove news artwork.
pub async fn delete_news_art(
    State(state): State<Arc<LazerGatewayState>>,
    Path(post_id): Path<u64>,
    headers: HeaderMap,
) -> Response {
    if let Err(response) = authorize_write(&state, &headers).await {
        return response;
    }
    let Some(media) = state.media.as_ref() else {
        return error_response(StatusCode::SERVICE_UNAVAILABLE, "media is not configured");
    };
    match media.remove_news_art(post_id).await {
        Ok(post) => (
            StatusCode::OK,
            Json(json!({
                "post": admin_post_json(&state, &post).await,
                "artwork_url": Value::Null,
                "artwork_thumb_url": Value::Null,
            })),
        )
            .into_response(),
        Err(err) => media_error_response(err),
    }
}
