#![recursion_limit = "512"]

//! # nagoya-lazer-gateway
//!
//! The osu!lazer gateway foundation (milestone 4). Lazer does **not** use
//! the legacy Bancho wire protocol; it uses OAuth2 + REST API v2 + SignalR
//! hubs (primary evidence: ppy/osu @ `88a1332`, ppy/osu-web @ `110e9d0`,
//! ppy/osu-server-spectator @ `69129dd`; see `docs/protocol/lazer.md`).
//!
//! Implemented subset (integration-tested with a synthetic client):
//!
//! - `POST /oauth/token` — OAuth2 password grant and refresh token grant,
//!   form-encoded parameters and JSON responses matching the client
//!   contract in ppy/osu `osu.Game/Online/API/OAuth.cs`.
//! - `GET /api/v2/me/{ruleset?}` — bearer-token authenticated identity
//!   endpoint returning the APIMe field subset Nagoya can honor.
//!
//! Not implemented in v0.1.0 (documented in `docs/compatibility.md`):
//! the remaining API v2 surface, SignalR hubs (`/spectator`,
//! `/multiplayer`, `/metadata`, `/referee`), score submission, and client
//! version checks. Since v0.2.0 the token endpoint validates
//! `client_id`/`client_secret` against an operator-configured client
//! registry ([`clients::ClientRegistry`]); without one it runs in open
//! development mode (see `docs/security.md`).
//!
//! Both gateways share the same core services: accounts, sessions and
//! presence are common infrastructure (project requirements §8, §13).

mod beatmaps;
mod chat;
mod clients;
mod me;
mod media;
mod misc;
mod models;
mod moderation;
mod news_admin;
mod notifications_ws;
mod oauth;
mod openapi;
mod params;
mod rankings;
mod realtime;
mod rooms;
pub mod scores;
pub mod signalr;
mod users;
mod web;
mod web_auth;

pub use clients::{ClientAuthError, ClientConfigError, ClientRegistry, OAuthClient, OAuthGrant};
pub use oauth::LazerGatewayState;
pub use realtime::RealtimeConfig;
pub use scores::ScoreServices;
pub use signalr::SignalrState;

use std::net::SocketAddr;
use std::sync::Arc;

use axum::extract::ConnectInfo;
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::Router;
use tracing::warn;

/// Resolve the client IP for rate-limiting keys (v0.9.0 hardening).
///
/// The direct peer address (installed as a request extension by
/// `into_make_service_with_connect_info`) is authoritative. Forwarding
/// headers (`X-Forwarded-For`) are honored **only** when the peer is a
/// configured trusted proxy ([`nagoya_auth::TrustedProxies`]); otherwise
/// they are ignored so clients cannot spoof their IP to evade rate
/// limits. Returns `"unknown"` when no peer address exists (in-process
/// tests), which still leaves per-username limiting intact.
pub(crate) fn client_ip(
    headers: &HeaderMap,
    connect_info: Option<SocketAddr>,
    trusted: &nagoya_auth::TrustedProxies,
) -> String {
    let Some(addr) = connect_info else {
        return "unknown".to_owned();
    };
    let xff = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok());
    trusted.resolve_client_ip(addr.ip(), xff).to_string()
}

/// Extract the peer address installed by
/// `into_make_service_with_connect_info`, if present.
pub(crate) fn connect_info_addr(extensions: &axum::http::Extensions) -> Option<SocketAddr> {
    extensions
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ConnectInfo(addr)| *addr)
}

/// Build the lazer gateway router.
pub fn router(state: Arc<LazerGatewayState>) -> Router {
    if !state.clients.is_enforcing() {
        warn!(
            "lazer gateway: OAuth client registry not enforced; any \
             client_id/client_secret is accepted (open development mode, \
             not suitable for production)"
        );
    }
    Router::new()
        .route("/oauth/token", post(oauth::token_endpoint))
        .route("/api/v2/me", get(me::me_endpoint))
        // The actual client requests "me/" (trailing slash) when no
        // ruleset is given: ppy/osu @ 88a1332 GetMeRequest
        // `Target => $"me/{Ruleset?.ShortName}"` (observed 2026-12-19:
        // GET /api/v2/me/ -> 404 before this route existed).
        .route("/api/v2/me/", get(me::me_endpoint))
        .route("/api/v2/me/{*ruleset}", get(me::me_endpoint))
        // User lookup for presence-based UI (v0.4.3, actual Lazer
        // dashboard "Currently online"): LookupUsersRequest target
        // `users/lookup/?ids[]=…` and UsersController@index
        // `users?ids[]=…`.
        .route("/api/v2/users/lookup", get(users::lookup_users))
        .route("/api/v2/users/lookup/", get(users::lookup_users))
        // `GET` batch-looks up users by `ids[]`; `POST` is the v0.8.0
        // self-service registration endpoint (Nagoya-defined contract,
        // docs/protocol/lazer.md) — disjoint methods on one path.
        .route(
            "/api/v2/users",
            get(users::lookup_users).post(web::register),
        )
        .route("/api/v2/users/", get(users::lookup_users))
        // User profiles, search and per-user score listings (v0.5.0).
        // Contracts per ppy/osu @ 88a1332 GetUserRequest /
        // SearchUsersRequest / GetUserScoresRequest and ppy/osu-web @
        // 110e9d0 UsersController@show/@scores, HomeController@search.
        // Static segments (lookup) take priority over {user}.
        .route("/api/v2/users/{user}", get(users::get_user))
        // The pinned client omits the ruleset segment as a trailing
        // slash (`users/{id}/?key=id`) when no ruleset is selected
        // (ppy/osu `GetUserRequest.Target`); axum treats that as a
        // distinct path.
        .route("/api/v2/users/{user}/", get(users::get_user))
        .route(
            "/api/v2/users/{user}/{mode}",
            get(users::get_user_with_mode),
        )
        .route(
            "/api/v2/users/{user}/scores/{score_type}",
            get(users::get_user_scores),
        )
        // Ranking history (v0.10.0): persistent periodic snapshots; real
        // values only from when collection started.
        .route(
            "/api/v2/users/{user}/rank-history/{mode}",
            get(users::get_user_rank_history),
        )
        .route("/api/v2/search", get(users::search))
        // Global rankings (v0.5.0): GetRankingsRequest target
        // `rankings/{mode}/{type}`; performance/score honored over real
        // stored statistics, other types answer an honest 404.
        .route(
            "/api/v2/rankings/{mode}/{ranking_type}",
            get(rankings::get_rankings),
        )
        // Score details and score pins (v0.5.0): osu-web
        // ScoresController@show and ScorePinsController@store/destroy.
        .route("/api/v2/scores/{score_id}", get(scores::get_score_endpoint))
        .route(
            "/api/v2/score-pins/{score_id}",
            axum::routing::put(scores::pin_score_endpoint).delete(scores::unpin_score_endpoint),
        )
        // Multiplayer rooms (v0.6.0 discovery/details, v0.7.0 creation and
        // membership), backed by the shared multiplayer service.
        // Contracts per ppy/osu-web @ 110e9d0 RoomsController and
        // ppy/osu @ 88a1332 Room/CreateRoomRequest/JoinRoomRequest
        // (docs/research/multiplayer/lazer/rest-api.md).
        .route(
            "/api/v2/rooms",
            get(rooms::list_rooms).post(rooms::create_room),
        )
        .route(
            "/api/v2/rooms/{room_id}",
            get(rooms::get_room).delete(rooms::close_room),
        )
        .route(
            "/api/v2/rooms/{room_id}/users/{user_id}",
            axum::routing::put(rooms::join_room).delete(rooms::part_room),
        )
        .route(
            "/api/v2/rooms/{room_id}/leaderboard",
            get(rooms::room_leaderboard),
        )
        .route("/api/v2/rooms/{room_id}/events", get(rooms::room_events))
        .route("/api/v2/rooms/{room_id}/matches", get(rooms::room_matches))
        .route(
            "/api/v2/rooms/{room_id}/playlist/{playlist_item_id}/scores",
            get(rooms::playlist_scores).post(rooms::create_playlist_score_token),
        )
        .route(
            "/api/v2/rooms/{room_id}/playlist/{playlist_item_id}/scores/users/{user_id}",
            get(rooms::get_playlist_user_score),
        )
        .route(
            "/api/v2/rooms/{room_id}/playlist/{playlist_item_id}/scores/{score_id}",
            get(rooms::get_playlist_score).put(rooms::submit_playlist_score),
        )
        // Requested by the actual lazer client before login; contract per
        // ppy/osu @ 88a1332 GetSeasonalBackgroundsRequest/APISeasonalBackgrounds.
        .route(
            "/api/v2/seasonal-backgrounds",
            get(misc::seasonal_backgrounds),
        )
        // Requested by the actual lazer client when the News overlay
        // opens (observed 2026-12-20; 404 surfaced as an unobserved
        // error). v0.8.0: real operator-published posts when a news
        // service is attached, honest empty listing otherwise.
        // Contract per ppy/osu @ 88a1332 GetNewsRequest/GetNewsResponse
        // and ppy/osu-web @ 110e9d0 NewsController.
        .route("/api/v2/news", get(misc::news))
        .route("/api/v2/news/{post_id}", get(misc::news_post))
        // Requested by the actual lazer client after login (observed
        // 2026-12-19): the notifications bundle advertising the
        // realtime socket URL, and the chat/presence heartbeat.
        // Contracts per ppy/osu @ 88a1332 GetNotificationsRequest /
        // ChatAckRequest and ppy/osu-web @ 110e9d0
        // NotificationsController.
        .route("/api/v2/notifications", get(misc::notifications))
        .route(
            "/api/v2/notifications/mark-read",
            post(misc::mark_notifications_read),
        )
        .route("/api/v2/chat/ack", post(misc::chat_ack))
        // The realtime socket the actual client connects to the URL
        // advertised as notification_endpoint (observed 2026-12-19).
        // Contract per ppy/osu @ 88a1332
        // WebSocketNotificationsClientConnector/WebSocketChatClient.
        .route(
            "/api/v2/notifications/ws",
            get(notifications_ws::ws_handler),
        )
        // Browser realtime socket (v0.11.0, Nagoya extension — no
        // upstream client uses it). Cookie-session or bearer auth,
        // strict Origin validation, heartbeat, bounded queues and
        // graceful shutdown; reuses the shared social/multiplayer
        // outboxes and the presence broadcast. Wire contract:
        // realtime.rs module docs + docs/protocol/lazer.md.
        .route("/api/v2/realtime/ws", get(realtime::ws_handler))
        // Beatmap discovery + leaderboards (v0.4.0). Contracts per
        // ppy/osu @ 88a1332 request classes and ppy/osu-web @ 110e9d0
        // routes/transformers (docs/protocol/lazer.md).
        .route(
            "/api/v2/beatmapsets/search",
            get(beatmaps::search_beatmapsets),
        )
        .route(
            "/api/v2/beatmapsets/{set_id}",
            get(beatmaps::get_beatmapset),
        )
        .route(
            "/api/v2/beatmapsets/{set_id}/download",
            get(beatmaps::download_beatmapset),
        )
        // Beatmapset favourites (v0.5.0): PostBeatmapFavouriteRequest
        // target `beatmapsets/{id}/favourites` and
        // GetMyFavouriteBeatmapSetsRequest target
        // `me/beatmapset-favourites`.
        .route(
            "/api/v2/beatmapsets/{set_id}/favourites",
            post(beatmaps::post_favourite),
        )
        .route(
            "/api/v2/me/beatmapset-favourites",
            get(beatmaps::get_my_favourites),
        )
        .route(
            "/api/v2/beatmaps/{beatmap_id}/scores",
            get(beatmaps::get_beatmap_scores),
        )
        // Beatmap lookup by online ID / .osu MD5 (v0.4.0). Actual-client
        // evidence 2026-12-19: issued by the pinned client during .osz
        // import (APIBeatmapMetadataSource.TryLookup); without it
        // imported difficulties keep no online ID and no score token is
        // ever requested. Contract per ppy/osu @ 88a1332
        // GetBeatmapRequest/APIBeatmap (docs/protocol/lazer.md).
        .route("/api/v2/beatmaps/lookup", get(beatmaps::lookup_beatmap))
        // Batch beatmap lookup (v0.7.0): ppy/osu @ 88a1332
        // GetBeatmapsRequest targets `beatmaps/?ids[]=…` (up to 50 ids);
        // osu-web BeatmapsController@index returns `{beatmaps: [...]}`
        // with nested beatmapset includes. Observed with the actual
        // client: without it multiplayer rooms render "unknown
        // beatmap" and players stay "no map" (2026-12-21 lab run).
        .route("/api/v2/beatmaps", get(beatmaps::get_beatmaps))
        .route("/api/v2/beatmaps/", get(beatmaps::get_beatmaps))
        .route(
            "/api/v2/beatmaps/{beatmap_id}/solo/scores",
            post(scores::create_token_endpoint),
        )
        .route(
            "/api/v2/beatmaps/{beatmap_id}/solo/scores/{token_id}",
            axum::routing::put(scores::submit_score_endpoint),
        )
        .route(
            "/api/v2/scores/{score_id}/download",
            get(scores::download_replay_endpoint),
        )
        // Social endpoints (v0.3.0): chat channels, messages, updates,
        // friends and blocks. Evidence: ppy/osu @ 88a1332 request
        // classes + ppy/osu-web @ 110e9d0 routes (docs/protocol/lazer.md).
        .route("/api/v2/chat/channels", get(chat::list_channels))
        .route("/api/v2/chat/channels/{channel_id}", get(chat::get_channel))
        .route(
            "/api/v2/chat/channels/{channel_id}/users/{user_id}",
            axum::routing::put(chat::join_channel).delete(chat::leave_channel),
        )
        .route(
            "/api/v2/chat/channels/{channel_id}/messages",
            get(chat::get_messages).post(chat::post_message),
        )
        .route(
            "/api/v2/chat/channels/{channel_id}/mark-as-read/{message_id}",
            axum::routing::put(chat::mark_channel_as_read),
        )
        .route("/api/v2/chat/new", post(chat::new_conversation))
        .route("/api/v2/chat/updates", get(chat::get_updates))
        .route(
            "/api/v2/friends",
            get(chat::list_friends).post(chat::add_friend),
        )
        .route(
            "/api/v2/friends/{user_id}",
            axum::routing::delete(chat::remove_friend),
        )
        .route(
            "/api/v2/blocks",
            get(chat::list_blocks).post(chat::add_block),
        )
        .route(
            "/api/v2/blocks/{user_id}",
            axum::routing::delete(chat::remove_block),
        )
        .route("/api/v2/mutes", get(chat::list_mutes).post(chat::add_mute))
        .route(
            "/api/v2/mutes/{user_id}",
            axum::routing::delete(chat::remove_mute),
        )
        // User and chat-message reports (v0.8.0): osu-web
        // ReportsController@store + ppy/osu ChatReportRequest /
        // UserReportRequest (docs/protocol/lazer.md).
        .route("/api/v2/reports", post(chat::file_report))
        // First-party web platform endpoint (v0.8.0): public server
        // status (Nagoya-defined contract; docs/protocol/lazer.md +
        // /api/v2/openapi.json).
        .route("/api/v2/status", get(web::status))
        // Web session authentication (v0.9.0): HttpOnly cookie sessions
        // with CSRF protection, replacing localStorage bearer tokens.
        // Nagoya-defined contracts (docs/protocol/lazer.md).
        .route("/api/v2/auth/login", post(web_auth::web_login))
        .route("/api/v2/auth/logout", post(web_auth::web_logout))
        .route("/api/v2/auth/logout-all", post(web_auth::web_logout_all))
        .route("/api/v2/auth/sessions", get(web_auth::list_sessions))
        .route(
            "/api/v2/auth/sessions/{session_id}",
            axum::routing::delete(web_auth::revoke_session),
        )
        .route("/api/v2/auth/password", post(web_auth::change_password))
        .route("/api/v2/auth/me", get(web_auth::web_me))
        .route(
            "/api/v2/auth/country",
            axum::routing::put(web_auth::set_country),
        )
        // Notification & privacy preferences (v0.11.0, Nagoya
        // extension): persistent, server-enforced per-user controls.
        .route(
            "/api/v2/auth/preferences",
            get(web_auth::get_preferences).put(web_auth::put_preferences),
        )
        // Media (v0.10.0): public immutable variant delivery + owned
        // avatar/profile-cover upload/removal + moderator artwork tools.
        .route("/api/v2/media/{id}/{variant}", get(media::get_media))
        // Media usage visibility (v0.11.0): own usage against the
        // configured limits; moderator global usage + orphan sweep.
        .route("/api/v2/auth/media-usage", get(media::get_my_media_usage))
        .route("/api/v2/mod/media/usage", get(media::get_mod_media_usage))
        .route("/api/v2/mod/media/cleanup", post(media::run_media_cleanup))
        .route(
            "/api/v2/auth/avatar",
            post(media::upload_avatar)
                .delete(media::delete_avatar)
                .layer(axum::extract::DefaultBodyLimit::max(9 * 1024 * 1024)),
        )
        .route(
            "/api/v2/auth/profile-cover",
            post(media::upload_profile_cover)
                .delete(media::delete_profile_cover)
                .layer(axum::extract::DefaultBodyLimit::max(9 * 1024 * 1024)),
        )
        .route(
            "/api/v2/mod/beatmapsets/{set_id}/cover",
            post(media::upload_beatmap_cover)
                .delete(media::delete_beatmap_cover)
                .layer(axum::extract::DefaultBodyLimit::max(36 * 1024 * 1024)),
        )
        // Moderation & administration API (v0.9.0): first-party
        // moderation dashboard endpoints backed by the shared social
        // service. All authorization enforced server-side
        // (require_moderator). Nagoya-defined contracts.
        .route("/api/v2/mod/reports", get(moderation::list_reports))
        .route(
            "/api/v2/mod/reports/{report_id}",
            get(moderation::get_report),
        )
        .route(
            "/api/v2/mod/reports/{report_id}/resolve",
            post(moderation::resolve_report),
        )
        // Bounded bulk report resolution with per-item outcomes
        // (v0.11.0, moderator only).
        .route(
            "/api/v2/mod/reports/bulk-resolve",
            post(moderation::bulk_resolve_reports),
        )
        .route(
            "/api/v2/mod/users/{user_id}/restrict",
            post(moderation::restrict_user),
        )
        .route(
            "/api/v2/mod/users/{user_id}/unrestrict",
            post(moderation::unrestrict_user),
        )
        .route(
            "/api/v2/mod/users/{user_id}/silence",
            post(moderation::silence_user),
        )
        .route(
            "/api/v2/mod/users/{user_id}/unsilence",
            post(moderation::unsilence_user),
        )
        .route(
            "/api/v2/mod/users/{user_id}/sessions/revoke",
            post(moderation::revoke_user_sessions),
        )
        .route(
            "/api/v2/mod/users/{user_id}/moderator",
            post(moderation::set_moderator),
        )
        .route(
            "/api/v2/mod/actions",
            get(moderation::list_moderation_actions),
        )
        .route("/api/v2/mod/overview", get(moderation::moderation_overview))
        // News management + artwork (v0.10.0, moderator only).
        .route(
            "/api/v2/mod/news",
            get(news_admin::list_news).post(news_admin::create_news),
        )
        .route(
            "/api/v2/mod/news/{id}",
            axum::routing::put(news_admin::update_news).delete(news_admin::delete_news),
        )
        .route(
            "/api/v2/mod/news/{id}/artwork",
            post(news_admin::upload_news_art)
                .delete(news_admin::delete_news_art)
                .layer(axum::extract::DefaultBodyLimit::max(9 * 1024 * 1024)),
        )
        // Curated OpenAPI document for the web platform surface
        // (v0.8.0).
        .route("/api/v2/openapi.json", get(openapi::openapi))
        .merge(signalr::router())
        .with_state(state)
}
