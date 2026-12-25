//! Web session authentication (v0.9.0).
//!
//! Cookie-based session architecture for the Nagoya web frontend,
//! replacing the v0.8.0 localStorage bearer-token storage (an XSS-sensitive
//! pattern). The architecture:
//!
//! - **Session cookie** `nagoya_session`: HttpOnly, SameSite=Lax,
//!   `Secure` when `cookie_secure` is enabled (production). The bearer
//!   token never touches JavaScript-readable storage.
//! - **CSRF cookie** `nagoya_csrf`: readable by JavaScript (not HttpOnly),
//!   SameSite=Lax. State-changing requests authenticated via the session
//!   cookie must echo this value in the `X-CSRF-Token` header
//!   (double-submit cookie pattern). Bearer-token authentication is exempt
//!   (it is not ambient authority).
//! - **Session fixation prevention**: a fresh session token is generated
//!   at every login; the previous session is not reused.
//!
//! Endpoints (all Nagoya-defined contracts, documented in
//! `docs/protocol/lazer.md` and the OpenAPI document):
//!
//! | Method | Path | Purpose |
//! |---|---|---|
//! | POST | `/api/v2/auth/login` | Username+password login, sets cookies |
//! | POST | `/api/v2/auth/logout` | Revoke current session, clear cookies |
//! | POST | `/api/v2/auth/logout-all` | Revoke all user sessions |
//! | GET | `/api/v2/auth/sessions` | List current user's sessions |
//! | DELETE | `/api/v2/auth/sessions/{id}` | Revoke a specific session |
//! | POST | `/api/v2/auth/password` | Change password (requires current) |
//! | GET | `/api/v2/auth/me` | Current authenticated user |
//!
//! Web sessions use `ClientKind::Lazer { version: "web" }` and the
//! `RawPassword` credential kind — the same account can hold web, lazer
//! and stable sessions concurrently (crossplay foundation).

use std::sync::Arc;

use axum::extract::{FromRequest, Path, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use nagoya_auth::SessionToken;
use nagoya_domain::{ClientKind, CredentialKind, PlayerSession, SessionId, UserId};
use serde::Deserialize;
use serde_json::json;
use tracing::warn;

use crate::oauth::LazerGatewayState;

/// The session cookie name.
pub const SESSION_COOKIE: &str = "nagoya_session";
/// The CSRF double-submit cookie name (readable by JavaScript).
pub const CSRF_COOKIE: &str = "nagoya_csrf";
/// The CSRF header name expected on state-changing cookie-authenticated
/// requests.
pub const CSRF_HEADER: &str = "x-csrf-token";

// --- Cookie helpers ---------------------------------------------------

/// Build the `Set-Cookie` value for the session cookie.
fn session_cookie(token: &str, max_age_secs: i64, secure: bool) -> String {
    let mut cookie =
        format!("{SESSION_COOKIE}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age_secs}");
    if secure {
        cookie.push_str("; Secure");
    }
    cookie
}

/// Build the `Set-Cookie` value that clears the session cookie.
fn clear_session_cookie(secure: bool) -> String {
    let mut cookie = format!("{SESSION_COOKIE}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0");
    if secure {
        cookie.push_str("; Secure");
    }
    cookie
}

/// Build the `Set-Cookie` value for the CSRF cookie (JS-readable).
fn csrf_cookie(token: &str, max_age_secs: i64, secure: bool) -> String {
    let mut cookie = format!("{CSRF_COOKIE}={token}; Path=/; SameSite=Lax; Max-Age={max_age_secs}");
    if secure {
        cookie.push_str("; Secure");
    }
    cookie
}

/// Build the `Set-Cookie` value that clears the CSRF cookie.
fn clear_csrf_cookie(secure: bool) -> String {
    let mut cookie = format!("{CSRF_COOKIE}=; Path=/; SameSite=Lax; Max-Age=0");
    if secure {
        cookie.push_str("; Secure");
    }
    cookie
}

/// Parse a cookie header into (name, value) pairs.
fn parse_cookies(headers: &HeaderMap) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for value in headers.get_all(header::COOKIE) {
        let Ok(value) = value.to_str() else { continue };
        for pair in value.split(';') {
            let pair = pair.trim();
            if let Some((name, val)) = pair.split_once('=') {
                out.push((name.trim().to_owned(), val.trim().to_owned()));
            }
        }
    }
    out
}

/// Extract a cookie value by name.
fn cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    parse_cookies(headers)
        .into_iter()
        .find(|(n, _)| n == name)
        .map(|(_, v)| v)
}

// --- Authentication extraction -----------------------------------------

/// How a request was authenticated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthMethod {
    /// `Authorization: Bearer <token>` header (lazer OAuth, API clients).
    Bearer,
    /// `nagoya_session` cookie (web frontend).
    Cookie,
}

/// The result of resolving a request's authentication.
pub struct ResolvedAuth {
    /// The authenticated user ID.
    pub user_id: UserId,
    /// The session ID.
    pub session_id: SessionId,
    /// How the request was authenticated.
    pub method: AuthMethod,
}

/// Resolve the authenticated session from either the `Authorization`
/// bearer header or the `nagoya_session` cookie.
///
/// Returns `Ok(None)` when no usable credential is present.
pub async fn resolve_auth(
    state: &LazerGatewayState,
    headers: &HeaderMap,
) -> Result<Option<ResolvedAuth>, StatusCode> {
    // Bearer token takes precedence (explicit credential).
    if let Some(token) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .and_then(SessionToken::parse)
    {
        return match state.sessions.resolve(&token).await {
            Ok(Some(session)) => Ok(Some(ResolvedAuth {
                user_id: session.user_id,
                session_id: session.id,
                method: AuthMethod::Bearer,
            })),
            Ok(None) => Ok(None),
            Err(err) => {
                warn!(%err, "session resolution failed");
                Err(StatusCode::INTERNAL_SERVER_ERROR)
            }
        };
    }
    // Session cookie.
    if let Some(raw) = cookie_value(headers, SESSION_COOKIE) {
        let Some(token) = SessionToken::parse(&raw) else {
            return Ok(None);
        };
        return match state.sessions.resolve(&token).await {
            Ok(Some(session)) => Ok(Some(ResolvedAuth {
                user_id: session.user_id,
                session_id: session.id,
                method: AuthMethod::Cookie,
            })),
            Ok(None) => Ok(None),
            Err(err) => {
                warn!(%err, "session resolution failed");
                Err(StatusCode::INTERNAL_SERVER_ERROR)
            }
        };
    }
    Ok(None)
}

/// Resolve an optional player session from either the `Authorization`
/// bearer header or the `nagoya_session` cookie.
///
/// Read-only client-contract endpoints that are public with optional
/// viewer personalization (beatmap leaderboards, room discovery and
/// room leaderboards) use this helper so the browser's cookie session
/// is honored without changing bearer-token precedence or requiring a
/// token in JavaScript-readable storage. Invalid credentials resolve
/// to `None` (anonymous), never an error response.
pub async fn resolve_optional_session(
    state: &LazerGatewayState,
    headers: &HeaderMap,
) -> Result<Option<PlayerSession>, StatusCode> {
    if let Some(token) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .and_then(SessionToken::parse)
    {
        return match state.sessions.resolve(&token).await {
            Ok(session) => Ok(session),
            Err(err) => {
                warn!(%err, "session resolution failed");
                Err(StatusCode::INTERNAL_SERVER_ERROR)
            }
        };
    }
    if let Some(token) =
        cookie_value(headers, SESSION_COOKIE).and_then(|raw| SessionToken::parse(&raw))
    {
        return match state.sessions.resolve(&token).await {
            Ok(session) => Ok(session),
            Err(err) => {
                warn!(%err, "session resolution failed");
                Err(StatusCode::INTERNAL_SERVER_ERROR)
            }
        };
    }
    Ok(None)
}

/// Verify the CSRF token for a cookie-authenticated state-changing
/// request (double-submit cookie pattern).
///
/// Returns `Ok(())` when the request is bearer-authenticated (exempt) or
/// when the `X-CSRF-Token` header matches the `nagoya_csrf` cookie.
/// Returns `Err(403)` on mismatch — the request is rejected before any
/// state change.
pub fn verify_csrf(headers: &HeaderMap, method: AuthMethod) -> Result<(), Response> {
    if method == AuthMethod::Bearer {
        return Ok(());
    }
    let cookie = cookie_value(headers, CSRF_COOKIE);
    let header = headers
        .get(CSRF_HEADER)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    match (cookie, header) {
        (Some(c), Some(h)) if c == h && !c.is_empty() => Ok(()),
        _ => Err(error_response(
            StatusCode::FORBIDDEN,
            "CSRF token missing or mismatch",
        )),
    }
}

// --- Request bodies ------------------------------------------------------

/// `POST /api/v2/auth/login` request body.
#[derive(Debug, Deserialize)]
pub struct WebLoginRequest {
    username: String,
    password: String,
}

/// `POST /api/v2/auth/password` request body.
#[derive(Debug, Deserialize)]
pub struct PasswordChangeRequest {
    current_password: String,
    new_password: String,
}

/// `PUT /api/v2/auth/country` request body (v0.9.0).
#[derive(Debug, Deserialize)]
pub struct CountryUpdateRequest {
    /// ISO 3166-1 alpha-2 code (e.g. "US"), or null/empty to clear.
    country_code: Option<String>,
}

/// Minimum password length for web password changes (matches
/// registration policy, v0.8.0).
const MIN_PASSWORD_LEN: usize = 8;

// --- Endpoints -----------------------------------------------------------

/// `POST /api/v2/auth/login` — web login issuing an HttpOnly session
/// cookie plus a CSRF double-submit cookie (v0.9.0).
///
/// Responses:
/// - `200` `{"id": …, "username": …, "csrf_token": …}` + `Set-Cookie`×2.
///   The CSRF token is also returned in the body so the SPA can begin
///   making authenticated requests immediately (it is mirrored in the
///   JS-readable cookie for subsequent page loads).
/// - `401` invalid credentials (no user/credential distinction —
///   account-enumeration resistant).
/// - `429` rate limited (per client IP + username, shared limiter).
pub async fn web_login(
    State(state): State<Arc<LazerGatewayState>>,
    request: axum::extract::Request,
) -> Response {
    let client_ip = crate::client_ip(
        request.headers(),
        crate::connect_info_addr(request.extensions()),
        &state.trusted_proxies,
    );

    let body = match axum::Json::<WebLoginRequest>::from_request(request, &state).await {
        Ok(axum::Json(body)) => body,
        Err(_) => {
            return error_response(
                StatusCode::BAD_REQUEST,
                "expected a JSON body with username and password",
            )
        }
    };

    let username = body.username.trim();
    if username.is_empty() || body.password.is_empty() {
        return error_response(StatusCode::UNAUTHORIZED, "invalid credentials");
    }

    // Authenticate with the shared account service (rate-limited per
    // IP+username, timing-equalized, no account enumeration).
    let user = match state
        .accounts
        .authenticate(
            username,
            &body.password,
            CredentialKind::RawPassword,
            &client_ip,
        )
        .await
    {
        Ok(user) => user,
        Err(nagoya_core::AuthError::RateLimited(retry)) => {
            return error_response(
                StatusCode::TOO_MANY_REQUESTS,
                &format!("too many attempts; retry after {retry:?}"),
            )
        }
        Err(_) => return error_response(StatusCode::UNAUTHORIZED, "invalid credentials"),
    };

    // Session fixation prevention: always a fresh token at login.
    let (session, token) = match state
        .sessions
        .login(
            user.id,
            ClientKind::Lazer {
                version: "web".to_owned(),
            },
        )
        .await
    {
        Ok(pair) => pair,
        Err(err) => {
            warn!(%err, "web login session creation failed");
            return error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "login failed; contact the operator",
            );
        }
    };

    // Generate the CSRF double-submit token (independent random value).
    let csrf_token = SessionToken::generate();
    let max_age = state.access_token_ttl.as_secs() as i64;
    let secure = state.cookie_secure;

    let mut response = (
        StatusCode::OK,
        axum::Json(json!({
            "id": user.id.get(),
            "username": user.username.as_str(),
            "csrf_token": csrf_token.reveal(),
            "expires_at": session.expires_at.unix(),
        })),
    )
        .into_response();

    let headers = response.headers_mut();
    headers.append(
        header::SET_COOKIE,
        session_cookie(token.reveal(), max_age, secure)
            .parse()
            .expect("valid cookie header"),
    );
    headers.append(
        header::SET_COOKIE,
        csrf_cookie(csrf_token.reveal(), max_age, secure)
            .parse()
            .expect("valid cookie header"),
    );
    response
}

/// `POST /api/v2/auth/logout` — revoke the current session and clear
/// both cookies (v0.9.0). CSRF-protected when cookie-authenticated.
pub async fn web_logout(
    State(state): State<Arc<LazerGatewayState>>,
    headers: HeaderMap,
) -> Response {
    let auth = match resolve_auth(&state, &headers).await {
        Ok(Some(auth)) => auth,
        Ok(None) => {
            // Not authenticated — still clear cookies (idempotent logout).
            return clear_cookies_response(&state);
        }
        Err(status) => return status.into_response(),
    };

    if let Err(response) = verify_csrf(&headers, auth.method) {
        return response;
    }

    if let Err(err) = state.sessions.revoke(auth.session_id).await {
        warn!(%err, "logout session revocation failed");
    }
    clear_cookies_response(&state)
}

/// `POST /api/v2/auth/logout-all` — revoke all of the current user's
/// sessions and clear cookies (v0.9.0). CSRF-protected.
pub async fn web_logout_all(
    State(state): State<Arc<LazerGatewayState>>,
    headers: HeaderMap,
) -> Response {
    let auth = match resolve_auth(&state, &headers).await {
        Ok(Some(auth)) => auth,
        Ok(None) => return error_response(StatusCode::UNAUTHORIZED, "authentication required"),
        Err(status) => return status.into_response(),
    };

    if let Err(response) = verify_csrf(&headers, auth.method) {
        return response;
    }

    match state.sessions.revoke_all_for_user(auth.user_id).await {
        Ok(count) => {
            let mut response =
                (StatusCode::OK, axum::Json(json!({ "revoked": count }))).into_response();
            append_clear_cookies(response.headers_mut(), state.cookie_secure);
            response
        }
        Err(err) => {
            warn!(%err, "logout-all failed");
            error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "logout failed; contact the operator",
            )
        }
    }
}

/// A session entry in the session-listing response.
#[derive(Debug, serde::Serialize)]
struct SessionEntry {
    id: u64,
    client: String,
    state: String,
    created_at: i64,
    last_seen_at: i64,
    expires_at: i64,
    /// True when this entry is the session authenticating the request.
    current: bool,
}

/// `GET /api/v2/auth/sessions` — list the current user's sessions
/// (v0.9.0). Accepts bearer or cookie authentication (read-only, no
/// CSRF needed).
pub async fn list_sessions(
    State(state): State<Arc<LazerGatewayState>>,
    headers: HeaderMap,
) -> Response {
    let auth = match resolve_auth(&state, &headers).await {
        Ok(Some(auth)) => auth,
        Ok(None) => return error_response(StatusCode::UNAUTHORIZED, "authentication required"),
        Err(status) => return status.into_response(),
    };

    match state.sessions.list_by_user(auth.user_id, 100).await {
        Ok(sessions) => {
            let entries: Vec<SessionEntry> = sessions
                .iter()
                .map(|s| SessionEntry {
                    id: s.id.0,
                    client: s.client_kind.to_string(),
                    state: format!("{:?}", s.state).to_lowercase(),
                    created_at: s.created_at.unix(),
                    last_seen_at: s.last_seen_at.unix(),
                    expires_at: s.expires_at.unix(),
                    current: s.id == auth.session_id,
                })
                .collect();
            (StatusCode::OK, axum::Json(json!({ "sessions": entries }))).into_response()
        }
        Err(err) => {
            warn!(%err, "session listing failed");
            error_response(StatusCode::INTERNAL_SERVER_ERROR, "failed to list sessions")
        }
    }
}

/// `DELETE /api/v2/auth/sessions/{id}` — revoke a specific session of
/// the current user (v0.9.0). Users may only revoke their own sessions.
/// CSRF-protected when cookie-authenticated.
pub async fn revoke_session(
    State(state): State<Arc<LazerGatewayState>>,
    Path(session_id): Path<u64>,
    headers: HeaderMap,
) -> Response {
    let auth = match resolve_auth(&state, &headers).await {
        Ok(Some(auth)) => auth,
        Ok(None) => return error_response(StatusCode::UNAUTHORIZED, "authentication required"),
        Err(status) => return status.into_response(),
    };

    if let Err(response) = verify_csrf(&headers, auth.method) {
        return response;
    }

    let target = SessionId(session_id);

    // Authorization boundary: users may only revoke their own sessions.
    // Verify ownership directly by ID — not via the bounded session
    // list, so sessions beyond the newest page remain revocable
    // (v0.9.1 fix).
    match state.sessions.find_by_id(target).await {
        Ok(Some(session)) if session.user_id == auth.user_id => {}
        Ok(_) => {
            // Don't reveal whether the session exists for another user.
            return error_response(StatusCode::NOT_FOUND, "session not found");
        }
        Err(err) => {
            warn!(%err, "session lookup failed");
            return error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "failed to revoke session",
            );
        }
    }

    match state.sessions.revoke(target).await {
        Ok(()) => (StatusCode::OK, axum::Json(json!({ "revoked": true }))).into_response(),
        Err(err) => {
            warn!(%err, "session revocation failed");
            error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "failed to revoke session",
            )
        }
    }
}

/// `POST /api/v2/auth/password` — change the current user's password
/// (v0.9.0). Requires the current password (safe password change flow);
/// on success all *other* sessions are revoked (the current session is
/// kept). CSRF-protected when cookie-authenticated.
pub async fn change_password(
    State(state): State<Arc<LazerGatewayState>>,
    headers: HeaderMap,
    request: axum::extract::Request,
) -> Response {
    let auth = match resolve_auth(&state, &headers).await {
        Ok(Some(auth)) => auth,
        Ok(None) => return error_response(StatusCode::UNAUTHORIZED, "authentication required"),
        Err(status) => return status.into_response(),
    };

    if let Err(response) = verify_csrf(&headers, auth.method) {
        return response;
    }

    let body = match axum::Json::<PasswordChangeRequest>::from_request(request, &state).await {
        Ok(axum::Json(body)) => body,
        Err(_) => {
            return error_response(
                StatusCode::BAD_REQUEST,
                "expected a JSON body with current_password and new_password",
            )
        }
    };

    if body.new_password.chars().count() < MIN_PASSWORD_LEN {
        return error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            &format!("new password must be at least {MIN_PASSWORD_LEN} characters"),
        );
    }

    match state
        .accounts
        .change_password(auth.user_id, &body.current_password, &body.new_password)
        .await
    {
        Ok(()) => {
            // Revoke all other sessions (keep the current one) — a
            // password change must not leave old sessions valid. Done
            // in one storage operation so every session is invalidated,
            // not only the newest page of the list (v0.9.1 fix).
            match state
                .sessions
                .revoke_all_for_user_except(auth.user_id, auth.session_id)
                .await
            {
                Ok(_) => {}
                Err(err) => {
                    warn!(%err, "post-password-change session revocation failed");
                }
            }
            (StatusCode::OK, axum::Json(json!({ "changed": true }))).into_response()
        }
        Err(nagoya_core::AuthError::InvalidCredentials) => {
            error_response(StatusCode::UNAUTHORIZED, "current password is incorrect")
        }
        Err(nagoya_core::AuthError::RateLimited(retry)) => error_response(
            StatusCode::TOO_MANY_REQUESTS,
            &format!("too many attempts; retry after {retry:?}"),
        ),
        Err(err) => {
            warn!(%err, "password change failed");
            error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "password change failed; contact the operator",
            )
        }
    }
}

/// `GET /api/v2/auth/me` — the current authenticated web user (v0.9.0).
/// Accepts bearer or cookie authentication.
pub async fn web_me(State(state): State<Arc<LazerGatewayState>>, headers: HeaderMap) -> Response {
    let auth = match resolve_auth(&state, &headers).await {
        Ok(Some(auth)) => auth,
        Ok(None) => return error_response(StatusCode::UNAUTHORIZED, "authentication required"),
        Err(status) => return status.into_response(),
    };

    match state.accounts.find_user(auth.user_id).await {
        Ok(Some(user)) => {
            let presence = state.presence.get(user.id);
            (
                StatusCode::OK,
                axum::Json(json!({
                    "id": user.id.get(),
                    "username": user.username.as_str(),
                    "credential_kind": user.credential_kind.as_str(),
                    "restricted": user.restricted,
                    "is_moderator": user.privileges.is_moderator(),
                    "is_admin": user.privileges.is_admin(),
                    "is_online": presence.is_some(),
                    "country_code": user.country_code.map(|c| c.as_str().to_owned()),
                    "avatar_url": user.avatar_media_id.map(|id| format!("/api/v2/media/{}/thumb", id.get())),
                    "profile_cover_url": user.profile_cover_media_id.map(|id| format!("/api/v2/media/{}/original", id.get())),
                    "created_at": user.created_at.unix(),
                })),
            )
                .into_response()
        }
        _ => error_response(StatusCode::UNAUTHORIZED, "authentication required"),
    }
}

/// `PUT /api/v2/auth/country` — set or clear the current user's country
/// code (v0.9.0). Country is optional, user-controlled, and validated
/// against ISO 3166-1 alpha-2. Never inferred from IP. CSRF-protected
/// when cookie-authenticated.
pub async fn set_country(
    State(state): State<Arc<LazerGatewayState>>,
    headers: HeaderMap,
    request: axum::extract::Request,
) -> Response {
    let auth = match resolve_auth(&state, &headers).await {
        Ok(Some(auth)) => auth,
        Ok(None) => return error_response(StatusCode::UNAUTHORIZED, "authentication required"),
        Err(status) => return status.into_response(),
    };

    if let Err(response) = verify_csrf(&headers, auth.method) {
        return response;
    }

    let body = match axum::Json::<CountryUpdateRequest>::from_request(request, &state).await {
        Ok(axum::Json(body)) => body,
        Err(_) => {
            return error_response(
                StatusCode::BAD_REQUEST,
                "expected a JSON body with country_code",
            )
        }
    };

    let country =
        match body.country_code {
            None => None,
            Some(raw) if raw.trim().is_empty() => None,
            Some(raw) => match nagoya_domain::CountryCode::parse(&raw) {
                Some(code) => Some(code),
                None => return error_response(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "invalid country code: expected a valid ISO 3166-1 alpha-2 code (e.g. \"US\")",
                ),
            },
        };

    match state.accounts.set_country(auth.user_id, country).await {
        Ok(()) => (
            StatusCode::OK,
            axum::Json(json!({
                "country_code": country.map(|c| c.as_str().to_owned()),
            })),
        )
            .into_response(),
        Err(err) => {
            warn!(%err, "country update failed");
            error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "failed to update country",
            )
        }
    }
}

// --- Helpers -------------------------------------------------------------

/// Build a response that clears both auth cookies.
fn clear_cookies_response(state: &LazerGatewayState) -> Response {
    let mut response = (StatusCode::OK, axum::Json(json!({ "logged_out": true }))).into_response();
    append_clear_cookies(response.headers_mut(), state.cookie_secure);
    response
}

/// Append `Set-Cookie` headers clearing both auth cookies.
fn append_clear_cookies(headers: &mut HeaderMap, secure: bool) {
    headers.append(
        header::SET_COOKIE,
        clear_session_cookie(secure)
            .parse()
            .expect("valid cookie header"),
    );
    headers.append(
        header::SET_COOKIE,
        clear_csrf_cookie(secure)
            .parse()
            .expect("valid cookie header"),
    );
}

/// The consistent error shape for this module.
fn error_response(status: StatusCode, message: &str) -> Response {
    (status, axum::Json(json!({ "error": message }))).into_response()
}

// --- Preferences (v0.11.0) ------------------------------------------------

/// `GET /api/v2/auth/preferences` — the current user's notification
/// and privacy preferences (v0.11.0, Nagoya extension). Returns the
/// behavior-preserving defaults when the user has no stored row.
/// Accepts bearer or cookie authentication (read-only).
pub async fn get_preferences(
    State(state): State<Arc<LazerGatewayState>>,
    headers: HeaderMap,
) -> Response {
    let auth = match resolve_auth(&state, &headers).await {
        Ok(Some(auth)) => auth,
        Ok(None) => return error_response(StatusCode::UNAUTHORIZED, "authentication required"),
        Err(status) => return status.into_response(),
    };
    let Some(preferences) = &state.preferences else {
        return error_response(StatusCode::NOT_FOUND, "preferences are not configured");
    };
    match preferences.get(auth.user_id).await {
        Ok(prefs) => (StatusCode::OK, axum::Json(preferences_json(&prefs))).into_response(),
        Err(err) => {
            warn!(%err, "preferences load failed");
            error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "failed to load preferences",
            )
        }
    }
}

/// `PUT /api/v2/auth/preferences` — update the current user's
/// preferences (v0.11.0). The body may contain any subset of the
/// preference fields; omitted fields keep their current values.
/// Enum fields are validated; invalid values answer 422. CSRF-
/// protected when cookie-authenticated.
pub async fn put_preferences(
    State(state): State<Arc<LazerGatewayState>>,
    headers: HeaderMap,
    request: axum::extract::Request,
) -> Response {
    let auth = match resolve_auth(&state, &headers).await {
        Ok(Some(auth)) => auth,
        Ok(None) => return error_response(StatusCode::UNAUTHORIZED, "authentication required"),
        Err(status) => return status.into_response(),
    };
    if let Err(response) = verify_csrf(&headers, auth.method) {
        return response;
    }
    let Some(preferences) = &state.preferences else {
        return error_response(StatusCode::NOT_FOUND, "preferences are not configured");
    };

    let body = match axum::Json::<serde_json::Value>::from_request(request, &state).await {
        Ok(axum::Json(body)) => body,
        Err(_) => {
            return error_response(StatusCode::BAD_REQUEST, "expected a JSON object body");
        }
    };
    let Some(object) = body.as_object() else {
        return error_response(StatusCode::BAD_REQUEST, "expected a JSON object body");
    };

    let mut prefs = match preferences.get(auth.user_id).await {
        Ok(prefs) => prefs,
        Err(err) => {
            warn!(%err, "preferences load failed");
            return error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "failed to load preferences",
            );
        }
    };

    for (key, value) in object {
        match key.as_str() {
            "notify_private_messages" => {
                let Some(enabled) = value.as_bool() else {
                    return error_response(
                        StatusCode::UNPROCESSABLE_ENTITY,
                        "notify_private_messages must be a boolean",
                    );
                };
                prefs.notify_private_messages = enabled;
            }
            "notify_mentions" => {
                let Some(enabled) = value.as_bool() else {
                    return error_response(
                        StatusCode::UNPROCESSABLE_ENTITY,
                        "notify_mentions must be a boolean",
                    );
                };
                prefs.notify_mentions = enabled;
            }
            "notify_social" => {
                let Some(enabled) = value.as_bool() else {
                    return error_response(
                        StatusCode::UNPROCESSABLE_ENTITY,
                        "notify_social must be a boolean",
                    );
                };
                prefs.notify_social = enabled;
            }
            "profile_visibility" => {
                let Some(parsed) = value
                    .as_str()
                    .and_then(nagoya_domain::Visibility::parse)
                else {
                    return error_response(
                        StatusCode::UNPROCESSABLE_ENTITY,
                        "profile_visibility must be one of: public, friends, private",
                    );
                };
                prefs.profile_visibility = parsed;
            }
            "presence_visibility" => {
                let Some(parsed) = value
                    .as_str()
                    .and_then(nagoya_domain::PresenceVisibility::parse)
                else {
                    return error_response(
                        StatusCode::UNPROCESSABLE_ENTITY,
                        "presence_visibility must be one of: public, friends, hidden",
                    );
                };
                prefs.presence_visibility = parsed;
            }
            "pm_permissions" => {
                let Some(parsed) = value
                    .as_str()
                    .and_then(nagoya_domain::PmPermission::parse)
                else {
                    return error_response(
                        StatusCode::UNPROCESSABLE_ENTITY,
                        "pm_permissions must be one of: everyone, friends, none",
                    );
                };
                prefs.pm_permissions = parsed;
            }
            "invite_permissions" => {
                let Some(parsed) = value
                    .as_str()
                    .and_then(nagoya_domain::InvitePermission::parse)
                else {
                    return error_response(
                        StatusCode::UNPROCESSABLE_ENTITY,
                        "invite_permissions must be one of: everyone, friends, none",
                    );
                };
                prefs.invite_permissions = parsed;
            }
            other => {
                return error_response(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    &format!("unknown preference field '{other}'"),
                );
            }
        }
    }

    match preferences.set(auth.user_id, &prefs).await {
        Ok(()) => (StatusCode::OK, axum::Json(preferences_json(&prefs))).into_response(),
        Err(err) => {
            warn!(%err, "preferences save failed");
            error_response(StatusCode::INTERNAL_SERVER_ERROR, "failed to save preferences")
        }
    }
}

/// The preferences JSON shape shared by GET and PUT responses.
fn preferences_json(prefs: &nagoya_domain::UserPreferences) -> serde_json::Value {
    json!({
        "notify_private_messages": prefs.notify_private_messages,
        "notify_mentions": prefs.notify_mentions,
        "notify_social": prefs.notify_social,
        "profile_visibility": prefs.profile_visibility.as_str(),
        "presence_visibility": prefs.presence_visibility.as_str(),
        "pm_permissions": prefs.pm_permissions.as_str(),
        "invite_permissions": prefs.invite_permissions.as_str(),
    })
}
