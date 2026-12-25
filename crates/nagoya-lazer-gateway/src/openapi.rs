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
            {"name": "social", "description": "Reports and notifications"}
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
                    "description": "Bearer authentication required. Includes unread_count and the realtime socket URL when configured.",
                    "responses": err_responses(ok("Notification bundle", json!({"type": "object"})))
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
                        "statistics": {"type": "object"}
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
                        "participant_count": {"type": "integer"}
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
                        "content_markdown": {"type": "string", "description": "Single-post responses only"}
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
