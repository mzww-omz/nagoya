//! OpenAPI document for the web platform API (v0.8.0).
//!
//! `GET /api/v2/openapi.json` serves an OpenAPI 3.0.3 document
//! describing the API surface the first-party web platform consumes.
//! The document is **curated**: it covers the web-platform endpoints
//! (including the v0.8.0 Nagoya-defined contracts); the full
//! client-compatibility surface (Bancho packets, SignalR hubs, stable
//! web endpoints) is specified in `docs/protocol/` instead.
//!
//! The document is built from typed Rust data at request time, so it
//! cannot drift out of sync with the binary that serves it; the
//! integration test in `tests/web_platform.rs` asserts the served
//! document lists the core web endpoints.

use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::{json, Value};

use crate::oauth::LazerGatewayState;

/// `GET /api/v2/openapi.json` — the curated OpenAPI document.
pub async fn openapi(State(_state): State<Arc<LazerGatewayState>>) -> Response {
    (StatusCode::OK, axum::Json(document())).into_response()
}

/// Build the OpenAPI document.
fn document() -> Value {
    let error_ref = json!({"$ref": "#/components/schemas/Error"});
    let json_content = |schema: Value| json!({"application/json": {"schema": schema}});
    let ok = |description: &str, schema: Value| json!({"200": {"description": description, "content": json_content(schema)}});
    let err_responses = |extra: Value| {
        let mut map = json!({
            "400": {"description": "Malformed request", "content": json_content(error_ref.clone())},
            "401": {"description": "Authentication required", "content": json_content(error_ref.clone())},
            "404": {"description": "Not found", "content": json_content(error_ref.clone())},
            "422": {"description": "Validation failed", "content": json_content(error_ref.clone())},
            "429": {"description": "Rate limited", "content": json_content(error_ref.clone())},
            "500": {"description": "Server error", "content": json_content(error_ref.clone())},
        });
        if let (Some(base), Some(extra)) = (map.as_object_mut(), extra.as_object()) {
            for (k, v) in extra {
                base.insert(k.clone(), v.clone());
            }
        }
        map
    };

    json!({
        "openapi": "3.0.3",
        "info": {
            "title": "Nagoya API",
            "version": env!("CARGO_PKG_VERSION"),
            "description": "Nagoya game server API. This document covers the web platform surface; client-compatibility contracts (Bancho, SignalR, stable web endpoints) are specified in the repository's docs/protocol/ directory. Errors use a consistent {\"error\": \"<message>\"} shape unless a client contract (OAuth2) dictates otherwise.",
            "license": {"name": "AGPL-3.0-only"}
        },
        "servers": [{"url": "/", "description": "This Nagoya server"}],
        "tags": [
            {"name": "status", "description": "Server status and metadata"},
            {"name": "accounts", "description": "Registration and authentication"},
            {"name": "users", "description": "User profiles, scores and search"},
            {"name": "rankings", "description": "Global rankings"},
            {"name": "beatmaps", "description": "Beatmap and beatmapset browsing"},
            {"name": "multiplayer", "description": "Multiplayer room discovery"},
            {"name": "news", "description": "Announcements and news"},
            {"name": "social", "description": "Reports, notifications, friends, blocks and mutes"},
            {"name": "media", "description": "Media uploads, artwork and immutable delivery (v0.10.0)"},
            {"name": "moderation", "description": "Moderator-only news management and artwork tools (v0.10.0)"}
        ],
        "paths": {
            "/api/v2/status": {
                "get": {
                    "tags": ["status"],
                    "summary": "Public server status",
                    "description": "Version, online player count, uptime, server time and storage backend label. No authentication required.",
                    "responses": ok("Server status", json!({"$ref": "#/components/schemas/Status"}))
                }
            },
            "/oauth/token": {
                "post": {
                    "tags": ["accounts"],
                    "summary": "OAuth2 token endpoint",
                    "description": "Password and refresh-token grants (client contract per ppy/osu OAuth.cs). Form-encoded or multipart body. Errors use the OAuth2 {error, message, hint} shape.",
                    "requestBody": {"content": {"application/x-www-form-urlencoded": {"schema": {"$ref": "#/components/schemas/TokenRequest"}}}},
                    "responses": {
                        "200": {"description": "Token pair", "content": json_content(json!({"$ref": "#/components/schemas/TokenResponse"}))},
                        "400": {"description": "Invalid grant or request"},
                        "401": {"description": "Client authentication failed"}
                    }
                }
            },
            "/api/v2/users": {
                "get": {
                    "tags": ["users"],
                    "summary": "Batch user lookup",
                    "description": "Resolve up to 50 user IDs (ids[] query parameter). Bearer authentication required.",
                    "parameters": [{"name": "ids[]", "in": "query", "schema": {"type": "array", "items": {"type": "integer"}}}],
                    "responses": err_responses(ok("Matched users", json!({"type": "array", "items": {"$ref": "#/components/schemas/User"}})))
                },
                "post": {
                    "tags": ["accounts"],
                    "summary": "Self-service registration (Nagoya-defined)",
                    "description": "Create a raw-password account (web + lazer OAuth login; ADR-0005 credential kinds). Rate-limited per client IP; can be disabled by the operator (403).",
                    "requestBody": {"required": true, "content": json_content(json!({"$ref": "#/components/schemas/RegisterRequest"}))},
                    "responses": err_responses(json!({
                        "201": {"description": "Account created", "content": json_content(json!({"$ref": "#/components/schemas/RegisterResponse"}))},
                        "403": {"description": "Registration disabled", "content": json_content(error_ref.clone())},
                        "409": {"description": "Username already taken", "content": json_content(error_ref.clone())}
                    }))
                }
            },
            "/api/v2/users/{user}": {
                "get": {
                    "tags": ["users"],
                    "summary": "User profile",
                    "description": "Public profile by ID or username with stored statistics. Restricted users answer 404.",
                    "parameters": [{"name": "user", "in": "path", "required": true, "schema": {"type": "string"}}],
                    "responses": err_responses(ok("User profile", json!({"$ref": "#/components/schemas/User"})))
                }
            },
            "/api/v2/users/{user}/scores/{type}": {
                "get": {
                    "tags": ["users"],
                    "summary": "Per-user score listings",
                    "description": "best, recent, firsts or pinned scores with offset/limit pagination.",
                    "parameters": [
                        {"name": "user", "in": "path", "required": true, "schema": {"type": "string"}},
                        {"name": "type", "in": "path", "required": true, "schema": {"type": "string", "enum": ["best", "recent", "firsts", "pinned"]}},
                        {"name": "offset", "in": "query", "schema": {"type": "integer", "minimum": 0}},
                        {"name": "limit", "in": "query", "schema": {"type": "integer", "minimum": 1, "maximum": 100}}
                    ],
                    "responses": err_responses(ok("Score listing", json!({"type": "array", "items": {"$ref": "#/components/schemas/Score"}})))
                }
            },
            "/api/v2/users/{user}/rank-history/{mode}": {
                "get": {
                    "tags": ["users"],
                    "summary": "Historical ranking snapshots (v0.10.0)",
                    "description": "Public chronological (oldest first) snapshots collected by the ranking-history background task. Restricted users answer 404; periods before collection began are never fabricated. `since` filters by unix seconds; `limit` defaults to 365 (max 1000).",
                    "parameters": [
                        {"name": "user", "in": "path", "required": true, "schema": {"type": "string"}},
                        {"name": "mode", "in": "path", "required": true, "schema": {"type": "string", "enum": ["osu", "taiko", "fruits", "mania"]}},
                        {"name": "since", "in": "query", "schema": {"type": "integer", "description": "Lower bound (unix seconds)"}},
                        {"name": "limit", "in": "query", "schema": {"type": "integer", "minimum": 1, "maximum": 1000, "default": 365}}
                    ],
                    "responses": err_responses(ok("Rank history", json!({"$ref": "#/components/schemas/RankHistoryResponse"})))
                }
            },
            "/api/v2/search": {
                "get": {
                    "tags": ["users"],
                    "summary": "Search",
                    "description": "mode=user searches users; other modes return honest empty results.",
                    "parameters": [
                        {"name": "mode", "in": "query", "schema": {"type": "string", "default": "user"}},
                        {"name": "query", "in": "query", "schema": {"type": "string"}},
                        {"name": "offset", "in": "query", "schema": {"type": "integer"}},
                        {"name": "limit", "in": "query", "schema": {"type": "integer"}}
                    ],
                    "responses": ok("Search results", json!({"type": "object"}))
                }
            },
            "/api/v2/rankings/{mode}/{type}": {
                "get": {
                    "tags": ["rankings"],
                    "summary": "Global rankings",
                    "description": "performance or score rankings over stored statistics; page/cursor pagination. Unsupported types (including country) answer an honest 404.",
                    "parameters": [
                        {"name": "mode", "in": "path", "required": true, "schema": {"type": "string", "enum": ["osu", "taiko", "fruits", "mania"]}},
                        {"name": "type", "in": "path", "required": true, "schema": {"type": "string", "enum": ["performance", "score"]}},
                        {"name": "page", "in": "query", "schema": {"type": "integer"}}
                    ],
                    "responses": err_responses(ok("Ranking page", json!({"type": "object"})))
                }
            },
            "/api/v2/scores/{id}": {
                "get": {
                    "tags": ["users"],
                    "summary": "Score details",
                    "description": "Bearer authentication required.",
                    "parameters": [{"name": "id", "in": "path", "required": true, "schema": {"type": "integer"}}],
                    "responses": err_responses(ok("Score details", json!({"$ref": "#/components/schemas/Score"})))
                }
            },
            "/api/v2/beatmapsets/search": {
                "get": {
                    "tags": ["beatmaps"],
                    "summary": "Search beatmapsets",
                    "description": "Provider-backed beatmapset search with text/ruleset/status filters, supported sort orders (title, artist, creator, difficulty, ranked, updated) and cursor[offset] pagination; unsupported filters/sorts fail closed with an empty list; 404 when no beatmapset provider is configured.",
                    "parameters": [
                        {"name": "q", "in": "query", "schema": {"type": "string"}},
                        {"name": "m", "in": "query", "description": "Ruleset integer (−1 any, 0 osu, 1 taiko, 2 catch, 3 mania)", "schema": {"type": "integer"}},
                        {"name": "s", "in": "query", "description": "Status category (any, ranked, qualified, loved, pending, wip, graveyard, leaderboard, favourites)", "schema": {"type": "string"}},
                        {"name": "sort", "in": "query", "description": "Honest sort order (relevance, title, artist, creator, difficulty, ranked, updated); other orderings fail closed", "schema": {"type": "string"}},
                        {"name": "cursor[offset]", "in": "query", "schema": {"type": "integer"}}
                    ],
                    "responses": err_responses(ok("Beatmapset search results", json!({"type": "object"})))
                }
            },
            "/api/v2/beatmapsets/{id}": {
                "get": {
                    "tags": ["beatmaps"],
                    "summary": "Beatmapset details",
                    "parameters": [{"name": "id", "in": "path", "required": true, "schema": {"type": "integer"}}],
                    "responses": err_responses(ok("Beatmapset details", json!({"type": "object"})))
                }
            },
            "/api/v2/beatmaps/lookup": {
                "get": {
                    "tags": ["beatmaps"],
                    "summary": "Beatmap lookup",
                    "description": "Resolve one beatmap by online ID (id) or MD5 checksum (checksum).",
                    "parameters": [
                        {"name": "id", "in": "query", "schema": {"type": "integer"}},
                        {"name": "checksum", "in": "query", "schema": {"type": "string"}}
                    ],
                    "responses": err_responses(ok("Beatmap", json!({"type": "object"})))
                }
            },
            "/api/v2/rooms": {
                "get": {
                    "tags": ["multiplayer"],
                    "summary": "Multiplayer room discovery",
                    "description": "Public room listing with mode/status/category/type_group/limit filters; an optional bearer customizes visibility.",
                    "responses": ok("Room listing", json!({"type": "array", "items": {"$ref": "#/components/schemas/Room"}}))
                },
                "post": {
                    "tags": ["multiplayer"],
                    "summary": "Create a room",
                    "description": "Bearer authentication required.",
                    "responses": err_responses(json!({"200": {"description": "Room created"}, "422": {"description": "Validation failed", "content": json_content(error_ref.clone())}}))
                }
            },
            "/api/v2/rooms/{id}": {
                "get": {
                    "tags": ["multiplayer"],
                    "summary": "Room details",
                    "parameters": [{"name": "id", "in": "path", "required": true, "schema": {"type": "integer"}}],
                    "responses": err_responses(ok("Room details", json!({"$ref": "#/components/schemas/Room"})))
                }
            },
            "/api/v2/rooms/{id}/matches": {
                "get": {
                    "tags": ["multiplayer"],
                    "summary": "Room match history (v0.10.0)",
                    "description": "Durable match results for a room (newest first, bounded to 20). Public rooms are visible anonymously; private rooms answer 404 to non-participants and moderators. Returns an honest empty list when no matches were recorded.",
                    "parameters": [{"name": "id", "in": "path", "required": true, "schema": {"type": "integer"}}],
                    "responses": err_responses(ok("Room matches", json!({"type": "object", "properties": {"matches": {"type": "array", "items": {"$ref": "#/components/schemas/RoomMatch"}}}})))
                }
            },
            "/api/v2/friends": {
                "get": {
                    "tags": ["social"],
                    "summary": "List friends (v0.10.0 web session support)",
                    "description": "Bearer token or HttpOnly web session cookie. Own relationships only.",
                    "responses": err_responses(ok("Friend relations", json!({"type": "array", "items": {"$ref": "#/components/schemas/Relation"}})))
                },
                "post": {
                    "tags": ["social"],
                    "summary": "Add a friend",
                    "description": "target query parameter (or body). Cookie-authenticated writes require X-CSRF-Token.",
                    "parameters": [{"name": "target", "in": "query", "schema": {"type": "integer"}}],
                    "responses": err_responses(ok("Friend relation", json!({"type": "object"})))
                }
            },
            "/api/v2/friends/{id}": {
                "delete": {
                    "tags": ["social"],
                    "summary": "Remove a friend",
                    "description": "Cookie-authenticated writes require X-CSRF-Token. 204 on success, 404 when absent.",
                    "parameters": [{"name": "id", "in": "path", "required": true, "schema": {"type": "integer"}}],
                    "responses": err_responses(json!({"204": {"description": "Removed"}}))
                }
            },
            "/api/v2/blocks": {
                "get": {
                    "tags": ["social"],
                    "summary": "List blocked players",
                    "description": "Bearer token or web session cookie.",
                    "responses": err_responses(ok("Block relations", json!({"type": "array", "items": {"$ref": "#/components/schemas/Relation"}})))
                },
                "post": {
                    "tags": ["social"],
                    "summary": "Block a player",
                    "description": "target query/body parameter. Cookie-authenticated writes require X-CSRF-Token.",
                    "parameters": [{"name": "target", "in": "query", "schema": {"type": "integer"}}],
                    "responses": err_responses(ok("Block relation", json!({"type": "object"})))
                }
            },
            "/api/v2/blocks/{id}": {
                "delete": {
                    "tags": ["social"],
                    "summary": "Unblock a player",
                    "parameters": [{"name": "id", "in": "path", "required": true, "schema": {"type": "integer"}}],
                    "responses": err_responses(json!({"204": {"description": "Removed"}}))
                }
            },
            "/api/v2/mutes": {
                "get": {
                    "tags": ["social"],
                    "summary": "List muted players (v0.10.0 Nagoya-defined)",
                    "description": "Bearer token or web session cookie.",
                    "responses": err_responses(ok("Mute relations", json!({"type": "array", "items": {"$ref": "#/components/schemas/Relation"}})))
                },
                "post": {
                    "tags": ["social"],
                    "summary": "Mute a player's channel messages",
                    "description": "target query/body parameter. Cookie-authenticated writes require X-CSRF-Token.",
                    "parameters": [{"name": "target", "in": "query", "schema": {"type": "integer"}}],
                    "responses": err_responses(ok("Mute relation", json!({"type": "object"})))
                }
            },
            "/api/v2/mutes/{id}": {
                "delete": {
                    "tags": ["social"],
                    "summary": "Unmute a player",
                    "parameters": [{"name": "id", "in": "path", "required": true, "schema": {"type": "integer"}}],
                    "responses": err_responses(json!({"204": {"description": "Removed"}}))
                }
            },
            "/api/v2/media/{id}/{variant}": {
                "get": {
                    "tags": ["media"],
                    "summary": "Deliver a public media variant",
                    "description": "Public immutable variant delivery (`original` or `thumb`). Validated and re-encoded images only (JPEG/PNG), served with long-lived Cache-Control, ETag and 304 support, X-Content-Type-Options: nosniff. IDs are server-assigned; client filenames are never paths.",
                    "parameters": [
                        {"name": "id", "in": "path", "required": true, "schema": {"type": "integer", "minimum": 1}},
                        {"name": "variant", "in": "path", "required": true, "schema": {"type": "string", "enum": ["original", "thumb"]}}
                    ],
                    "responses": {
                        "200": {"description": "Image bytes (image/jpeg or image/png)", "headers": {"Cache-Control": {"schema": {"type": "string"}}, "ETag": {"schema": {"type": "string"}}}, "content": {"image/jpeg": {}, "image/png": {}}},
                        "304": {"description": "Not modified (If-None-Match matches)"},
                        "404": {"description": "Unknown media asset/variant or media not configured"}
                    }
                }
            },
            "/api/v2/auth/avatar": {
                "post": {
                    "tags": ["media"],
                    "summary": "Upload or replace own avatar",
                    "description": "Multipart field `file` (JPEG/PNG/WebP; default 8 MiB limit). Decoded-image validation, metadata stripping, EXIF/GPS removal, re-encode to JPEG/PNG, resize to 512×512 max and 128px thumbnail. Bearer or web cookie (cookie writes require X-CSRF-Token). Replaces the previous asset and cleans it up when unreferenced.",
                    "requestBody": {"required": true, "content": {"multipart/form-data": {"schema": {"type": "object", "properties": {"file": {"type": "string", "format": "binary"}}}}}},
                    "responses": err_responses(ok("Avatar updated", json!({"$ref": "#/components/schemas/MediaUploadResult"})))
                },
                "delete": {
                    "tags": ["media"],
                    "summary": "Remove own avatar (restore initials fallback)",
                    "description": "Bearer or web cookie (cookie writes require X-CSRF-Token).",
                    "responses": err_responses(ok("Avatar removed", json!({"type": "object", "properties": {"avatar_url": {"type": "string", "nullable": true}}})))
                }
            },
            "/api/v2/auth/profile-cover": {
                "post": {
                    "tags": ["media"],
                    "summary": "Upload or replace own profile cover",
                    "description": "Multipart field `file` (JPEG/PNG/WebP). Stored at up to 1600×1200 with 640px thumbnail; metadata stripped. Bearer or web cookie (cookie writes require X-CSRF-Token).",
                    "requestBody": {"required": true, "content": {"multipart/form-data": {"schema": {"type": "object", "properties": {"file": {"type": "string", "format": "binary"}}}}}},
                    "responses": err_responses(ok("Profile cover updated", json!({"$ref": "#/components/schemas/MediaUploadResult"})))
                },
                "delete": {
                    "tags": ["media"],
                    "summary": "Remove own profile cover (restore gradient fallback)",
                    "responses": err_responses(ok("Profile cover removed", json!({"type": "object", "properties": {"profile_cover_url": {"type": "string", "nullable": true}}})))
                }
            },
            "/api/v2/mod/beatmapsets/{set_id}/cover": {
                "post": {
                    "tags": ["moderation"],
                    "summary": "Upload/replace beatmapset cover (moderator only)",
                    "description": "Multipart `file` (image) or `archive` (bounded `.osz`/zip: max 512 entries, 8 MiB per file; traversal/absolute names rejected). Validates the beatmapset exists, stores up to 1024×1024 with 256px thumbnail, decorates beatmapset JSON with `covers`. Cookie writes require X-CSRF-Token.",
                    "parameters": [{"name": "set_id", "in": "path", "required": true, "schema": {"type": "integer"}}],
                    "requestBody": {"required": true, "content": {"multipart/form-data": {"schema": {"type": "object", "properties": {"file": {"type": "string", "format": "binary"}, "archive": {"type": "string", "format": "binary"}}}}}},
                    "responses": err_responses(ok("Beatmap cover updated", json!({"$ref": "#/components/schemas/MediaUploadResult"})))
                },
                "delete": {
                    "tags": ["moderation"],
                    "summary": "Remove beatmapset cover (moderator only)",
                    "parameters": [{"name": "set_id", "in": "path", "required": true, "schema": {"type": "integer"}}],
                    "responses": err_responses(ok("Beatmap cover removed", json!({"type": "object"})))
                }
            },
            "/api/v2/mod/news": {
                "get": {
                    "tags": ["moderation"],
                    "summary": "List all news posts including drafts (moderator only)",
                    "parameters": [
                        {"name": "limit", "in": "query", "schema": {"type": "integer"}},
                        {"name": "before_published_at", "in": "query", "schema": {"type": "integer"}},
                        {"name": "before_id", "in": "query", "schema": {"type": "integer"}}
                    ],
                    "responses": err_responses(ok("Admin news listing", json!({"type": "object", "properties": {"posts": {"type": "array", "items": {"$ref": "#/components/schemas/AdminNewsPost"}}}})))
                },
                "post": {
                    "tags": ["moderation"],
                    "summary": "Create a draft or published news post (moderator only)",
                    "description": "JSON body {title, slug?, body (safe Markdown), visible}. Cookie writes require X-CSRF-Token. 409 on duplicate slug.",
                    "responses": err_responses(json!({"201": {"description": "Created", "content": json_content(json!({"$ref": "#/components/schemas/AdminNewsPost"}))}}))
                }
            },
            "/api/v2/mod/news/{id}": {
                "put": {
                    "tags": ["moderation"],
                    "summary": "Edit/publish/unpublish a news post (moderator only)",
                    "parameters": [{"name": "id", "in": "path", "required": true, "schema": {"type": "integer"}}],
                    "responses": err_responses(ok("Updated post", json!({"$ref": "#/components/schemas/AdminNewsPost"})))
                },
                "delete": {
                    "tags": ["moderation"],
                    "summary": "Delete a news post (moderator only)",
                    "description": "Unreferenced artwork is cleaned up. 204 on success.",
                    "parameters": [{"name": "id", "in": "path", "required": true, "schema": {"type": "integer"}}],
                    "responses": err_responses(json!({"204": {"description": "Deleted"}}))
                }
            },
            "/api/v2/mod/news/{id}/artwork": {
                "post": {
                    "tags": ["moderation"],
                    "summary": "Upload/replace news artwork (moderator only)",
                    "description": "Multipart field `file` (JPEG/PNG/WebP). Stored at up to 1600×1200 with 640px thumbnail; metadata stripped.",
                    "parameters": [{"name": "id", "in": "path", "required": true, "schema": {"type": "integer"}}],
                    "responses": err_responses(ok("Artwork updated", json!({"$ref": "#/components/schemas/MediaUploadResult"})))
                },
                "delete": {
                    "tags": ["moderation"],
                    "summary": "Remove news artwork (moderator only)",
                    "parameters": [{"name": "id", "in": "path", "required": true, "schema": {"type": "integer"}}],
                    "responses": err_responses(ok("Artwork removed", json!({"type": "object"})))
                }
            },
            "/api/v2/news": {
                "get": {
                    "tags": ["news"],
                    "summary": "News listing",
                    "description": "Operator-published announcements in the lazer client contract shape (news_posts, news_sidebar, cursor, search). Public.",
                    "parameters": [
                        {"name": "limit", "in": "query", "schema": {"type": "integer", "minimum": 1, "maximum": 21, "default": 12}},
                        {"name": "year", "in": "query", "schema": {"type": "integer"}},
                        {"name": "cursor[published_at]", "in": "query", "schema": {"type": "integer"}},
                        {"name": "cursor[id]", "in": "query", "schema": {"type": "integer"}}
                    ],
                    "responses": ok("News listing", json!({"$ref": "#/components/schemas/NewsListing"}))
                }
            },
            "/api/v2/news/{id}": {
                "get": {
                    "tags": ["news"],
                    "summary": "Single news post",
                    "description": "The post fields plus content_markdown (stored markdown body).",
                    "parameters": [{"name": "id", "in": "path", "required": true, "schema": {"type": "integer"}}],
                    "responses": err_responses(ok("News post", json!({"$ref": "#/components/schemas/NewsPost"})))
                }
            },
            "/api/v2/reports": {
                "post": {
                    "tags": ["social"],
                    "summary": "File a report",
                    "description": "Bearer authentication required. Client contract per osu-web ReportsController@store: reportable_type (user|message), reportable_id, reason, comments. 204 on success; comments are appended to the stored reason text (documented deviation). Rate-limited per reporter.",
                    "requestBody": {"content": {"application/x-www-form-urlencoded": {"schema": {"$ref": "#/components/schemas/ReportRequest"}}}},
                    "responses": err_responses(json!({"204": {"description": "Report filed"}}))
                }
            },
            "/api/v2/me": {
                "get": {
                    "tags": ["accounts"],
                    "summary": "Current identity",
                    "description": "Bearer authentication required.",
                    "responses": err_responses(ok("Current user", json!({"$ref": "#/components/schemas/User"})))
                }
            },
            "/api/v2/notifications": {
                "get": {
                    "tags": ["social"],
                    "summary": "Notification bundle",
                    "description": "Bearer token or HttpOnly web session cookie. Includes has_more, unread_count and the realtime socket URL when configured.",
                    "responses": err_responses(ok("Notification bundle", json!({"type": "object"})))
                }
            },
            "/api/v2/notifications/mark-read": {
                "post": {
                    "tags": ["social"],
                    "summary": "Acknowledge notifications",
                    "description": "Body {ids: [...]} marks those notifications read; an empty body marks all read. Bearer token or web session cookie (cookie writes require X-CSRF-Token). 204 on success.",
                    "responses": err_responses(json!({"204": {"description": "Acknowledged"}}))
                }
            },
            "/api/v2/realtime/ws": {
                "get": {
                    "tags": ["realtime"],
                    "summary": "Browser realtime socket (Nagoya extension)",
                    "description": "v0.11.0 Nagoya extension — no upstream client uses this socket. WebSocket upgrade authenticated by the HttpOnly web session cookie or a bearer token (resolved before the upgrade; credentials never appear in URLs). Strict Origin validation (NAGOYA_WEB_ORIGINS allowlist, default same-host only). JSON text frames {event, data}: snapshot, notification.new, notifications.read, notifications.count, friend.added, friend.removed, presence, room.*. Events are hints; the REST API remains authoritative and clients must reconcile after reconnecting. Heartbeat pings; revoked/expired sessions receive close code 4001, server shutdown 1001.",
                    "responses": err_responses(json!({"101": {"description": "WebSocket upgrade"}}))
                }
            },
            "/api/v2/auth/preferences": {
                "get": {
                    "tags": ["accounts"],
                    "summary": "Get notification & privacy preferences (v0.11.0)",
                    "description": "Nagoya extension. Bearer token or web session cookie. Returns the behavior-preserving defaults when the user has no stored row.",
                    "responses": err_responses(ok("Preferences", json!({"$ref": "#/components/schemas/UserPreferences"})))
                },
                "put": {
                    "tags": ["accounts"],
                    "summary": "Update notification & privacy preferences (v0.11.0)",
                    "description": "Nagoya extension. Partial update: omitted fields keep their values. Enum fields are validated (422 on invalid values or unknown fields). Cookie writes require X-CSRF-Token.",
                    "requestBody": {"content": {"application/json": {"schema": {"$ref": "#/components/schemas/UserPreferences"}}}},
                    "responses": err_responses(ok("Updated preferences", json!({"$ref": "#/components/schemas/UserPreferences"})))
                }
            },
            "/api/v2/auth/media-usage": {
                "get": {
                    "tags": ["media"],
                    "summary": "Own media usage against configured limits (v0.11.0)",
                    "description": "Nagoya extension. Bearer token or web session cookie. Returns the user's stored asset count/bytes and the configured per-user limits.",
                    "responses": err_responses(ok("Media usage", json!({"type": "object"})))
                }
            },
            "/api/v2/mod/media/usage": {
                "get": {
                    "tags": ["moderation"],
                    "summary": "Global media usage and limits (v0.11.0, moderator only)",
                    "description": "Nagoya extension. Global asset count/bytes, configured limits and the heaviest owners. No filesystem paths or operational internals are exposed.",
                    "responses": err_responses(ok("Global media usage", json!({"type": "object"})))
                }
            },
            "/api/v2/mod/media/cleanup": {
                "post": {
                    "tags": ["moderation"],
                    "summary": "Run the bounded orphan sweep (v0.11.0, moderator only)",
                    "description": "Nagoya extension. Deletes only unreferenced assets older than the configured grace period; referenced assets are never deleted. Cookie writes require X-CSRF-Token.",
                    "responses": err_responses(ok("Cleanup result", json!({"type": "object"})))
                }
            },
            "/api/v2/mod/reports/bulk-resolve": {
                "post": {
                    "tags": ["moderation"],
                    "summary": "Bulk report resolution (v0.11.0, moderator only)",
                    "description": "Nagoya extension. Body {ids: [<=50], status: resolved|dismissed, note}. Each item resolves through the single-report path (including its audit record); the response reports per-item outcomes honestly — partial success is never presented as complete success. Cookie writes require X-CSRF-Token.",
                    "requestBody": {"content": {"application/json": {"schema": {"type": "object", "required": ["ids", "status", "note"], "properties": {"ids": {"type": "array", "items": {"type": "integer"}, "maxItems": 50}, "status": {"type": "string", "enum": ["resolved", "dismissed"]}, "note": {"type": "string", "minLength": 1}}}}}},
                    "responses": err_responses(ok("Per-item outcomes", json!({"type": "object"})))
                }
            }
        },
        "components": {
            "schemas": {
                "Error": {
                    "type": "object",
                    "required": ["error"],
                    "properties": {"error": {"type": "string"}}
                },
                "Status": {
                    "type": "object",
                    "properties": {
                        "version": {"type": "string"},
                        "online_users": {"type": "integer", "minimum": 0},
                        "uptime_seconds": {"type": "integer", "minimum": 0},
                        "time": {"type": "string", "format": "date-time"},
                        "storage": {"type": "string", "description": "Storage backend label; omitted when unconfigured"}
                    }
                },
                "RegisterRequest": {
                    "type": "object",
                    "required": ["username", "password"],
                    "properties": {
                        "username": {"type": "string", "minLength": 2, "maxLength": 32},
                        "password": {"type": "string", "minLength": 8, "maxLength": 256}
                    }
                },
                "RegisterResponse": {
                    "type": "object",
                    "properties": {
                        "id": {"type": "integer"},
                        "username": {"type": "string"}
                    }
                },
                "UserPreferences": {
                    "type": "object",
                    "description": "v0.11.0 Nagoya extension. Defaults preserve pre-v0.11.0 behavior.",
                    "properties": {
                        "notify_private_messages": {"type": "boolean", "default": true},
                        "notify_mentions": {"type": "boolean", "default": true},
                        "notify_social": {"type": "boolean", "default": true},
                        "profile_visibility": {"type": "string", "enum": ["public", "friends", "private"], "default": "public"},
                        "presence_visibility": {"type": "string", "enum": ["public", "friends", "hidden"], "default": "public"},
                        "pm_permissions": {"type": "string", "enum": ["everyone", "friends", "none"], "default": "friends"},
                        "invite_permissions": {"type": "string", "enum": ["everyone", "friends", "none"], "default": "everyone"}
                    }
                },
                "TokenRequest": {
                    "type": "object",
                    "properties": {
                        "grant_type": {"type": "string", "enum": ["password", "refresh_token"]},
                        "client_id": {"type": "string"},
                        "client_secret": {"type": "string"},
                        "username": {"type": "string"},
                        "password": {"type": "string"},
                        "refresh_token": {"type": "string"}
                    }
                },
                "TokenResponse": {
                    "type": "object",
                    "properties": {
                        "access_token": {"type": "string"},
                        "token_type": {"type": "string"},
                        "expires_in": {"type": "integer"},
                        "refresh_token": {"type": "string"}
                    }
                },
                "User": {
                    "type": "object",
                    "description": "Field subset Nagoya can honor; unset fields are omitted.",
                    "properties": {
                        "id": {"type": "integer"},
                        "username": {"type": "string"},
                        "is_online": {"type": "boolean"},
                        "avatar_url": {"type": "string", "description": "Same-origin /api/v2/media/{id}/thumb when uploaded, otherwise legacy placeholder"},
                        "cover": {"type": "object", "description": "Profile cover with media URL when uploaded"},
                        "statistics": {"type": "object", "description": "Includes grade_counts (all eligible scores), country_rank and maximum_combo when available"}
                    }
                },
                "Score": {
                    "type": "object",
                    "description": "Field subset Nagoya can honor; unset fields are omitted.",
                    "properties": {
                        "id": {"type": "integer"},
                        "user_id": {"type": "integer"},
                        "accuracy": {"type": "number"},
                        "pp": {"type": "number"},
                        "rank_global": {"type": "integer"}
                    }
                },
                "Room": {
                    "type": "object",
                    "properties": {
                        "id": {"type": "integer"},
                        "name": {"type": "string"},
                        "category": {"type": "string"},
                        "participant_count": {"type": "integer"},
                        "participants": {"type": "array", "items": {"$ref": "#/components/schemas/RoomParticipant"}, "description": "Full roster on room details (v0.10.0)"}
                    }
                },
                "RoomParticipant": {
                    "type": "object",
                    "properties": {
                        "user_id": {"type": "integer"},
                        "username": {"type": "string"},
                        "user": {"$ref": "#/components/schemas/User"},
                        "slot": {"type": "integer"},
                        "readiness": {"type": "string"},
                        "team": {"type": "string"},
                        "mods": {"type": "array", "items": {"type": "string"}},
                        "connected": {"type": "boolean"}
                    }
                },
                "RoomMatch": {
                    "type": "object",
                    "properties": {
                        "id": {"type": "integer"},
                        "room_id": {"type": "integer"},
                        "room_name": {"type": "string"},
                        "ruleset": {"type": "string"},
                        "beatmap_id": {"type": "integer", "nullable": true},
                        "team_mode": {"type": "string"},
                        "win_condition": {"type": "string"},
                        "started_at": {"type": "string", "format": "date-time"},
                        "ended_at": {"type": "string", "format": "date-time"},
                        "entries": {"type": "array", "items": {"type": "object"}}
                    }
                },
                "Relation": {
                    "type": "object",
                    "properties": {
                        "target_id": {"type": "integer"},
                        "relation_type": {"type": "string", "enum": ["friend", "block", "mute"]},
                        "mutual": {"type": "boolean"}
                    }
                },
                "NewsPost": {
                    "type": "object",
                    "properties": {
                        "id": {"type": "integer"},
                        "author": {"type": "string"},
                        "slug": {"type": "string"},
                        "title": {"type": "string"},
                        "preview": {"type": "string"},
                        "published_at": {"type": "string", "format": "date-time"},
                        "updated_at": {"type": "string", "format": "date-time"},
                        "content_markdown": {"type": "string", "description": "Single-post responses only"},
                        "artwork_url": {"type": "string", "description": "Original news artwork media URL when attached (v0.10.0)"},
                        "artwork_thumb_url": {"type": "string", "description": "Thumbnail news artwork media URL when attached (v0.10.0)"}
                    }
                },
                "AdminNewsPost": {
                    "allOf": [
                        {"$ref": "#/components/schemas/NewsPost"},
                        {"type": "object", "properties": {
                            "author_id": {"type": "integer"},
                            "visible": {"type": "boolean"},
                            "status": {"type": "string", "enum": ["draft", "published"]},
                            "body": {"type": "string", "description": "Markdown body for editing"}
                        }}
                    ]
                },
                "RankHistoryPoint": {
                    "type": "object",
                    "properties": {
                        "recorded_at": {"type": "integer", "description": "Unix seconds"},
                        "global_rank": {"type": "integer", "minimum": 1},
                        "pp": {"type": "number"},
                        "ranked_score": {"type": "integer"},
                        "accuracy": {"type": "number"}
                    }
                },
                "RankHistoryResponse": {
                    "type": "object",
                    "properties": {
                        "user_id": {"type": "integer"},
                        "ruleset": {"type": "string", "enum": ["osu", "taiko", "fruits", "mania"]},
                        "category": {"type": "string"},
                        "partition": {"type": "string"},
                        "points": {"type": "array", "items": {"$ref": "#/components/schemas/RankHistoryPoint"}}
                    }
                },
                "MediaAsset": {
                    "type": "object",
                    "properties": {
                        "id": {"type": "integer"},
                        "kind": {"type": "string", "enum": ["avatar", "profile_cover", "beatmap_cover", "news_artwork"]},
                        "format": {"type": "string", "enum": ["jpeg", "png"]},
                        "width": {"type": "integer"},
                        "height": {"type": "integer"},
                        "byte_size": {"type": "integer"},
                        "url": {"type": "string"},
                        "thumb_url": {"type": "string"}
                    }
                },
                "MediaUploadResult": {
                    "type": "object",
                    "properties": {
                        "media": {"$ref": "#/components/schemas/MediaAsset"},
                        "avatar_url": {"type": "string"},
                        "profile_cover_url": {"type": "string"},
                        "artwork_url": {"type": "string"},
                        "artwork_thumb_url": {"type": "string"},
                        "covers": {"type": "object"}
                    }
                },
                "NewsListing": {
                    "type": "object",
                    "properties": {
                        "news_posts": {"type": "array", "items": {"$ref": "#/components/schemas/NewsPost"}},
                        "news_sidebar": {"type": "object"},
                        "cursor": {"type": "object", "nullable": true},
                        "search": {"type": "object"}
                    }
                },
                "ReportRequest": {
                    "type": "object",
                    "required": ["reportable_type", "reportable_id", "reason"],
                    "properties": {
                        "reportable_type": {"type": "string", "enum": ["user", "message"]},
                        "reportable_id": {"type": "integer"},
                        "reason": {"type": "string"},
                        "comments": {"type": "string"}
                    }
                }
            }
        }
    })
}
