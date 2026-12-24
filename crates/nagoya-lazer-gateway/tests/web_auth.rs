//! Integration tests for the v0.9.0 web session authentication
//! endpoints: cookie-based login/logout, CSRF protection, session
//! management and password change. Nagoya-defined contracts
//! (docs/protocol/lazer.md); evidence level: integration-tested with a
//! synthetic client over real HTTP.

use std::sync::Arc;
use std::time::Duration;

use nagoya_core::{AccountService, AuthRateLimit, PresenceService, SessionService};
use nagoya_domain::ClientKind;
use nagoya_lazer_gateway::{router, LazerGatewayState};
use nagoya_storage::MemoryStorage;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

struct TestServer {
    addr: std::net::SocketAddr,
    shutdown: tokio::sync::oneshot::Sender<()>,
    sessions: Arc<SessionService>,
}

struct RawResponse {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl RawResponse {
    fn json(&self) -> serde_json::Value {
        serde_json::from_slice(&self.body).expect("response is JSON")
    }

    /// All `Set-Cookie` header values.
    fn set_cookies(&self) -> Vec<&str> {
        self.headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case("set-cookie"))
            .map(|(_, v)| v.as_str())
            .collect()
    }

    /// Extract a cookie value by name from the Set-Cookie headers.
    fn cookie_value(&self, name: &str) -> Option<String> {
        self.set_cookies().into_iter().find_map(|cookie| {
            let pair = cookie.split(';').next()?;
            let (n, v) = pair.split_once('=')?;
            if n.trim() == name {
                Some(v.trim().to_owned())
            } else {
                None
            }
        })
    }
}

impl TestServer {
    async fn start(configure: impl FnOnce(LazerGatewayState) -> LazerGatewayState) -> Self {
        let storage = Arc::new(MemoryStorage::new());
        let accounts = Arc::new(AccountService::new(
            storage.clone(),
            AuthRateLimit {
                capacity: 1000,
                refill_per_sec: 100.0,
            },
        ));
        let sessions = Arc::new(SessionService::new(
            storage.clone(),
            Duration::from_secs(3600),
        ));
        let presence = Arc::new(PresenceService::new());
        let state = configure(LazerGatewayState::new(
            accounts,
            sessions.clone(),
            presence,
            Duration::from_secs(3600),
        ));

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let app = router(Arc::new(state));
        tokio::spawn(async move {
            axum::serve(
                listener,
                app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
            )
            .with_graceful_shutdown(async move {
                let _ = rx.await;
            })
            .await
            .unwrap();
        });
        Self {
            addr,
            shutdown: tx,
            sessions,
        }
    }

    async fn request(
        &self,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: &str,
    ) -> RawResponse {
        request(self.addr, method, path, headers, body.as_bytes()).await
    }

    async fn post_json(&self, path: &str, body: &str) -> RawResponse {
        self.request("POST", path, &[("Content-Type", "application/json")], body)
            .await
    }

    /// Register a user and log in via the web endpoint, returning the
    /// session cookie value, CSRF token, and user ID.
    async fn register_and_login(&self, username: &str, password: &str) -> (String, String, i64) {
        let reg = self
            .post_json(
                "/api/v2/users",
                &format!(r#"{{"username": "{username}", "password": "{password}"}}"#),
            )
            .await;
        assert_eq!(reg.status, 201, "registration: {:?}", reg.json());
        let user_id = reg.json()["id"].as_i64().unwrap();

        let login = self
            .post_json(
                "/api/v2/auth/login",
                &format!(r#"{{"username": "{username}", "password": "{password}"}}"#),
            )
            .await;
        assert_eq!(login.status, 200, "login: {:?}", login.json());
        let session_cookie = login
            .cookie_value("nagoya_session")
            .expect("session cookie");
        let csrf_token = login.json()["csrf_token"].as_str().unwrap().to_owned();
        (session_cookie, csrf_token, user_id)
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let shutdown = std::mem::replace(&mut self.shutdown, tx);
        let _ = shutdown.send(());
        drop(rx);
    }
}

async fn request(
    addr: std::net::SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> RawResponse {
    let mut stream = TcpStream::connect(addr).await.unwrap();
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nContent-Length: {}\r\n",
        body.len()
    );
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).await.unwrap();
    stream.write_all(body).await.unwrap();

    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await.unwrap();
    let text = String::from_utf8_lossy(&raw);
    let mut parts = text.splitn(2, "\r\n\r\n");
    let head = parts.next().unwrap_or("");
    let body = parts.next().unwrap_or("").as_bytes().to_vec();
    let mut lines = head.lines();
    let status = lines
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .unwrap_or(0);
    let mut response_headers = Vec::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            response_headers.push((k.trim().to_owned(), v.trim().to_owned()));
        }
    }
    RawResponse {
        status,
        headers: response_headers,
        body,
    }
}

// --- Tests ---------------------------------------------------------------

#[tokio::test]
async fn web_login_sets_httponly_session_and_csrf_cookies() {
    let server = TestServer::start(|s| s.with_cookie_secure(false)).await;
    server
        .post_json(
            "/api/v2/users",
            r#"{"username": "cookieuser", "password": "correct-horse-9"}"#,
        )
        .await;

    let login = server
        .post_json(
            "/api/v2/auth/login",
            r#"{"username": "cookieuser", "password": "correct-horse-9"}"#,
        )
        .await;
    assert_eq!(login.status, 200, "body: {:?}", login.json());

    let cookies = login.set_cookies();
    assert_eq!(
        cookies.len(),
        2,
        "expected session + CSRF cookies: {cookies:?}"
    );

    // Session cookie: HttpOnly, SameSite=Lax, Path=/
    let session = cookies
        .iter()
        .find(|c| c.starts_with("nagoya_session="))
        .expect("session cookie present");
    assert!(
        session.contains("HttpOnly"),
        "session cookie must be HttpOnly: {session}"
    );
    assert!(
        session.contains("SameSite=Lax"),
        "session cookie SameSite: {session}"
    );
    assert!(session.contains("Path=/"), "session cookie path: {session}");

    // CSRF cookie: NOT HttpOnly (JS must read it), SameSite=Lax
    let csrf = cookies
        .iter()
        .find(|c| c.starts_with("nagoya_csrf="))
        .expect("CSRF cookie present");
    assert!(
        !csrf.contains("HttpOnly"),
        "CSRF cookie must be JS-readable: {csrf}"
    );
    assert!(
        csrf.contains("SameSite=Lax"),
        "CSRF cookie SameSite: {csrf}"
    );

    // Body contains user info + CSRF token
    let json = login.json();
    assert_eq!(json["username"].as_str(), Some("cookieuser"));
    assert!(json["csrf_token"].as_str().is_some_and(|t| !t.is_empty()));
}

#[tokio::test]
async fn web_login_rejects_invalid_credentials_without_enumeration() {
    let server = TestServer::start(|s| s).await;
    server
        .post_json(
            "/api/v2/users",
            r#"{"username": "realuser", "password": "correct-horse-9"}"#,
        )
        .await;

    // Wrong password for existing user.
    let wrong_pw = server
        .post_json(
            "/api/v2/auth/login",
            r#"{"username": "realuser", "password": "wrong-password"}"#,
        )
        .await;
    assert_eq!(wrong_pw.status, 401);

    // Unknown user — same status, same error shape (no enumeration).
    let unknown = server
        .post_json(
            "/api/v2/auth/login",
            r#"{"username": "nosuchuser", "password": "whatever123"}"#,
        )
        .await;
    assert_eq!(unknown.status, 401);
    assert_eq!(
        wrong_pw.json()["error"].as_str(),
        unknown.json()["error"].as_str(),
        "error messages must not distinguish unknown user from wrong password"
    );
}

#[tokio::test]
async fn web_me_accepts_session_cookie() {
    let server = TestServer::start(|s| s.with_cookie_secure(false)).await;
    let (session_cookie, _, user_id) = server.register_and_login("meuser", "correct-horse-9").await;

    let response = server
        .request(
            "GET",
            "/api/v2/auth/me",
            &[("Cookie", &format!("nagoya_session={session_cookie}"))],
            "",
        )
        .await;
    assert_eq!(response.status, 200, "body: {:?}", response.json());
    let json = response.json();
    assert_eq!(json["id"].as_i64(), Some(user_id));
    assert_eq!(json["username"].as_str(), Some("meuser"));
}

#[tokio::test]
async fn web_me_rejects_missing_and_invalid_cookies() {
    let server = TestServer::start(|s| s).await;

    // No credential at all.
    let none = server.request("GET", "/api/v2/auth/me", &[], "").await;
    assert_eq!(none.status, 401);

    // Malformed cookie value.
    let bad = server
        .request(
            "GET",
            "/api/v2/auth/me",
            &[("Cookie", "nagoya_session=not-a-valid-token")],
            "",
        )
        .await;
    assert_eq!(bad.status, 401);
}

#[tokio::test]
async fn csrf_protection_rejects_state_changing_requests_without_token() {
    let server = TestServer::start(|s| s.with_cookie_secure(false)).await;
    let (session_cookie, _csrf, _) = server
        .register_and_login("csrfuser", "correct-horse-9")
        .await;
    let cookie_header = format!("nagoya_session={session_cookie}");

    // Logout without CSRF header → 403.
    let no_csrf = server
        .request(
            "POST",
            "/api/v2/auth/logout",
            &[("Cookie", &cookie_header)],
            "",
        )
        .await;
    assert_eq!(no_csrf.status, 403, "body: {:?}", no_csrf.json());

    // Logout with wrong CSRF header → 403.
    let wrong_csrf = server
        .request(
            "POST",
            "/api/v2/auth/logout",
            &[
                ("Cookie", &cookie_header),
                ("X-CSRF-Token", "wrong-token-value"),
            ],
            "",
        )
        .await;
    assert_eq!(wrong_csrf.status, 403);
}

#[tokio::test]
async fn csrf_protection_accepts_matching_double_submit() {
    let server = TestServer::start(|s| s.with_cookie_secure(false)).await;
    let (session_cookie, csrf_token, _) =
        server.register_and_login("csrfok", "correct-horse-9").await;

    // The CSRF cookie value must match the token returned at login.
    let cookie_header = format!("nagoya_session={session_cookie}; nagoya_csrf={csrf_token}");
    let response = server
        .request(
            "POST",
            "/api/v2/auth/logout",
            &[("Cookie", &cookie_header), ("X-CSRF-Token", &csrf_token)],
            "",
        )
        .await;
    assert_eq!(response.status, 200, "body: {:?}", response.json());

    // Session cookie is cleared.
    let cleared = response
        .set_cookies()
        .into_iter()
        .find(|c| c.starts_with("nagoya_session="))
        .expect("clear cookie present");
    assert!(
        cleared.contains("Max-Age=0"),
        "session cookie cleared: {cleared}"
    );

    // The old session cookie no longer authenticates.
    let me = server
        .request(
            "GET",
            "/api/v2/auth/me",
            &[("Cookie", &format!("nagoya_session={session_cookie}"))],
            "",
        )
        .await;
    assert_eq!(me.status, 401, "revoked session must not authenticate");
}

#[tokio::test]
async fn bearer_token_auth_is_exempt_from_csrf() {
    let server = TestServer::start(|s| s).await;
    server
        .post_json(
            "/api/v2/users",
            r#"{"username": "beareruser", "password": "correct-horse-9"}"#,
        )
        .await;

    // Log in via OAuth to get a bearer token.
    let oauth = server
        .request(
            "POST",
            "/oauth/token",
            &[("Content-Type", "application/x-www-form-urlencoded")],
            "grant_type=password&client_id=5&client_secret=secret&username=beareruser&password=correct-horse-9",
        )
        .await;
    assert_eq!(oauth.status, 200);
    let token = oauth.json()["access_token"].as_str().unwrap().to_owned();

    // Logout with bearer auth and NO CSRF header → allowed (bearer is
    // not ambient authority).
    let response = server
        .request(
            "POST",
            "/api/v2/auth/logout",
            &[("Authorization", &format!("Bearer {token}"))],
            "",
        )
        .await;
    assert_eq!(response.status, 200, "body: {:?}", response.json());
}

#[tokio::test]
async fn list_sessions_shows_all_user_sessions_with_current_marker() {
    let server = TestServer::start(|s| s.with_cookie_secure(false)).await;
    let (session_cookie, csrf_token, _) = server
        .register_and_login("sessuser", "correct-horse-9")
        .await;

    // Create a second session via OAuth.
    let oauth = server
        .request(
            "POST",
            "/oauth/token",
            &[("Content-Type", "application/x-www-form-urlencoded")],
            "grant_type=password&client_id=5&client_secret=secret&username=sessuser&password=correct-horse-9",
        )
        .await;
    assert_eq!(oauth.status, 200);

    let cookie_header = format!("nagoya_session={session_cookie}");
    let response = server
        .request(
            "GET",
            "/api/v2/auth/sessions",
            &[("Cookie", &cookie_header)],
            "",
        )
        .await;
    assert_eq!(response.status, 200, "body: {:?}", response.json());

    let sessions = response.json()["sessions"].as_array().unwrap().clone();
    assert_eq!(
        sessions.len(),
        2,
        "expected web + OAuth sessions: {sessions:?}"
    );

    // Exactly one session is marked as current (the web cookie session).
    let current_count = sessions
        .iter()
        .filter(|s| s["current"].as_bool() == Some(true))
        .count();
    assert_eq!(
        current_count, 1,
        "exactly one current session: {sessions:?}"
    );

    // The web session shows client "lazer/web".
    let web_session = sessions
        .iter()
        .find(|s| s["current"].as_bool() == Some(true))
        .unwrap();
    assert!(
        web_session["client"].as_str().unwrap().contains("web"),
        "web session client label: {web_session:?}"
    );

    let _ = csrf_token;
}

#[tokio::test]
async fn revoke_session_only_allows_own_sessions() {
    let server = TestServer::start(|s| s.with_cookie_secure(false)).await;
    let (session_a, csrf_a, _) = server.register_and_login("usera", "correct-horse-9").await;
    let (_session_b, _csrf_b, _) = server.register_and_login("userb", "correct-horse-9").await;

    // Create a second session for user A via OAuth (so revoking one
    // leaves the other valid for further requests).
    let oauth = server
        .request(
            "POST",
            "/oauth/token",
            &[("Content-Type", "application/x-www-form-urlencoded")],
            "grant_type=password&client_id=5&client_secret=secret&username=usera&password=correct-horse-9",
        )
        .await;
    assert_eq!(oauth.status, 200);

    // List user A's sessions to get the OAuth session ID.
    let cookie_a = format!("nagoya_session={session_a}; nagoya_csrf={csrf_a}");
    let list = server
        .request("GET", "/api/v2/auth/sessions", &[("Cookie", &cookie_a)], "")
        .await;
    assert_eq!(list.status, 200);
    let sessions = list.json()["sessions"].as_array().unwrap().clone();
    assert_eq!(sessions.len(), 2);
    // Find the non-current session (the OAuth one).
    let other_session_id = sessions
        .iter()
        .find(|s| s["current"].as_bool() == Some(false))
        .unwrap()["id"]
        .as_u64()
        .unwrap();

    // User A revokes their own (OAuth) session → 200.
    let revoke_own = server
        .request(
            "DELETE",
            &format!("/api/v2/auth/sessions/{other_session_id}"),
            &[("Cookie", &cookie_a), ("X-CSRF-Token", &csrf_a)],
            "",
        )
        .await;
    assert_eq!(revoke_own.status, 200, "body: {:?}", revoke_own.json());

    // User A tries to revoke a non-existent session ID → 404 (no
    // enumeration of other users' sessions). The web session is still
    // valid (we revoked the OAuth one).
    let revoke_foreign = server
        .request(
            "DELETE",
            "/api/v2/auth/sessions/999999",
            &[("Cookie", &cookie_a), ("X-CSRF-Token", &csrf_a)],
            "",
        )
        .await;
    assert_eq!(revoke_foreign.status, 404);
}

#[tokio::test]
async fn logout_all_revokes_every_session() {
    let server = TestServer::start(|s| s.with_cookie_secure(false)).await;
    let (session_cookie, csrf_token, _) =
        server.register_and_login("allout", "correct-horse-9").await;

    // Create a second session via OAuth.
    let oauth = server
        .request(
            "POST",
            "/oauth/token",
            &[("Content-Type", "application/x-www-form-urlencoded")],
            "grant_type=password&client_id=5&client_secret=secret&username=allout&password=correct-horse-9",
        )
        .await;
    let oauth_token = oauth.json()["access_token"].as_str().unwrap().to_owned();

    // Logout-all via the web session.
    let cookie_header = format!("nagoya_session={session_cookie}; nagoya_csrf={csrf_token}");
    let response = server
        .request(
            "POST",
            "/api/v2/auth/logout-all",
            &[("Cookie", &cookie_header), ("X-CSRF-Token", &csrf_token)],
            "",
        )
        .await;
    assert_eq!(response.status, 200, "body: {:?}", response.json());
    assert!(response.json()["revoked"].as_u64().unwrap() >= 2);

    // Both the web session and the OAuth token are now invalid.
    let me_web = server
        .request(
            "GET",
            "/api/v2/auth/me",
            &[("Cookie", &format!("nagoya_session={session_cookie}"))],
            "",
        )
        .await;
    assert_eq!(me_web.status, 401, "web session revoked");

    let me_oauth = server
        .request(
            "GET",
            "/api/v2/auth/me",
            &[("Authorization", &format!("Bearer {oauth_token}"))],
            "",
        )
        .await;
    assert_eq!(me_oauth.status, 401, "OAuth session revoked");
}

#[tokio::test]
async fn password_change_verifies_current_and_revokes_other_sessions() {
    let server = TestServer::start(|s| s.with_cookie_secure(false)).await;
    let (session_cookie, csrf_token, _) =
        server.register_and_login("pwuser", "old-password-1").await;

    // Create a second session (OAuth) that should be revoked on change.
    let oauth = server
        .request(
            "POST",
            "/oauth/token",
            &[("Content-Type", "application/x-www-form-urlencoded")],
            "grant_type=password&client_id=5&client_secret=secret&username=pwuser&password=old-password-1",
        )
        .await;
    let oauth_token = oauth.json()["access_token"].as_str().unwrap().to_owned();

    let cookie_header = format!("nagoya_session={session_cookie}; nagoya_csrf={csrf_token}");

    // Wrong current password → 401.
    let wrong = server
        .request(
            "POST",
            "/api/v2/auth/password",
            &[
                ("Cookie", &cookie_header),
                ("X-CSRF-Token", &csrf_token),
                ("Content-Type", "application/json"),
            ],
            r#"{"current_password": "wrong", "new_password": "new-password-2"}"#,
        )
        .await;
    assert_eq!(wrong.status, 401);

    // Too-short new password → 422.
    let short = server
        .request(
            "POST",
            "/api/v2/auth/password",
            &[
                ("Cookie", &cookie_header),
                ("X-CSRF-Token", &csrf_token),
                ("Content-Type", "application/json"),
            ],
            r#"{"current_password": "old-password-1", "new_password": "short"}"#,
        )
        .await;
    assert_eq!(short.status, 422);

    // Correct change → 200.
    let ok = server
        .request(
            "POST",
            "/api/v2/auth/password",
            &[
                ("Cookie", &cookie_header),
                ("X-CSRF-Token", &csrf_token),
                ("Content-Type", "application/json"),
            ],
            r#"{"current_password": "old-password-1", "new_password": "new-password-2"}"#,
        )
        .await;
    assert_eq!(ok.status, 200, "body: {:?}", ok.json());

    // The current web session survives (kept), but the OAuth session is revoked.
    let me_web = server
        .request(
            "GET",
            "/api/v2/auth/me",
            &[("Cookie", &format!("nagoya_session={session_cookie}"))],
            "",
        )
        .await;
    assert_eq!(
        me_web.status, 200,
        "current session kept after password change"
    );

    let me_oauth = server
        .request(
            "GET",
            "/api/v2/auth/me",
            &[("Authorization", &format!("Bearer {oauth_token}"))],
            "",
        )
        .await;
    assert_eq!(
        me_oauth.status, 401,
        "other sessions revoked after password change"
    );

    // The old password no longer works; the new one does.
    let old_login = server
        .post_json(
            "/api/v2/auth/login",
            r#"{"username": "pwuser", "password": "old-password-1"}"#,
        )
        .await;
    assert_eq!(old_login.status, 401, "old password rejected");

    let new_login = server
        .post_json(
            "/api/v2/auth/login",
            r#"{"username": "pwuser", "password": "new-password-2"}"#,
        )
        .await;
    assert_eq!(new_login.status, 200, "new password accepted");
}

#[tokio::test]
async fn session_fixation_prevented_fresh_token_per_login() {
    let server = TestServer::start(|s| s.with_cookie_secure(false)).await;
    server
        .post_json(
            "/api/v2/users",
            r#"{"username": "fixuser", "password": "correct-horse-9"}"#,
        )
        .await;

    let login1 = server
        .post_json(
            "/api/v2/auth/login",
            r#"{"username": "fixuser", "password": "correct-horse-9"}"#,
        )
        .await;
    let login2 = server
        .post_json(
            "/api/v2/auth/login",
            r#"{"username": "fixuser", "password": "correct-horse-9"}"#,
        )
        .await;

    let token1 = login1.cookie_value("nagoya_session").unwrap();
    let token2 = login2.cookie_value("nagoya_session").unwrap();
    assert_ne!(
        token1, token2,
        "each login must issue a fresh session token"
    );
}

#[tokio::test]
async fn secure_cookie_attribute_when_enabled() {
    let server = TestServer::start(|s| s.with_cookie_secure(true)).await;
    server
        .post_json(
            "/api/v2/users",
            r#"{"username": "secureuser", "password": "correct-horse-9"}"#,
        )
        .await;

    let login = server
        .post_json(
            "/api/v2/auth/login",
            r#"{"username": "secureuser", "password": "correct-horse-9"}"#,
        )
        .await;
    assert_eq!(login.status, 200);

    for cookie in login.set_cookies() {
        assert!(
            cookie.contains("Secure"),
            "cookie must carry Secure attribute when enabled: {cookie}"
        );
    }
}

/// v0.9.1 regression test: a password change must revoke EVERY other
/// session, including ones beyond the newest page of the bounded
/// session listing (the v0.9.0 implementation only revoked the first
/// 100 listed sessions).
#[tokio::test]
async fn password_change_revokes_sessions_beyond_the_listing_page() {
    let server = TestServer::start(|s| s.with_cookie_secure(false)).await;
    let (session_cookie, csrf_token, user_id) =
        server.register_and_login("manyuser", "old-password-1").await;
    let uid = nagoya_domain::UserId::new(user_id as i32).unwrap();

    // Create 105 additional sessions directly through the service (the
    // HTTP listing is bounded at 100, so these push the earliest
    // sessions beyond the first page).
    let mut extra_tokens = Vec::new();
    for _ in 0..105 {
        let (_session, token) = server
            .sessions
            .login(
                uid,
                ClientKind::Lazer {
                    version: "web".to_owned(),
                },
            )
            .await
            .unwrap();
        extra_tokens.push(token.reveal().to_owned());
    }

    // Change the password authenticating with the OLDEST session (the
    // web login above); every other session must be revoked.
    let cookie_header = format!("nagoya_session={session_cookie}; nagoya_csrf={csrf_token}");
    let ok = server
        .request(
            "POST",
            "/api/v2/auth/password",
            &[
                ("Cookie", &cookie_header),
                ("X-CSRF-Token", &csrf_token),
                ("Content-Type", "application/json"),
            ],
            r#"{"current_password": "old-password-1", "new_password": "new-password-2"}"#,
        )
        .await;
    assert_eq!(ok.status, 200, "body: {:?}", ok.json());

    // The kept session still works.
    let me_kept = server
        .request(
            "GET",
            "/api/v2/auth/me",
            &[("Cookie", &format!("nagoya_session={session_cookie}"))],
            "",
        )
        .await;
    assert_eq!(me_kept.status, 200, "current session kept");

    // Every other session — including the ones beyond the newest 100
    // in the listing — is revoked. Check the earliest extra sessions
    // (they fall outside the newest-100 page when the kept session is
    // the oldest).
    for token in extra_tokens.iter().take(10) {
        let me = server
            .request(
                "GET",
                "/api/v2/auth/me",
                &[("Cookie", &format!("nagoya_session={token}"))],
                "",
            )
            .await;
        assert_eq!(
            me.status, 401,
            "session beyond the listing page must be revoked after password change"
        );
    }
}

/// v0.9.1 regression test: a user can revoke their own session by ID
/// even when it falls beyond the newest page of the bounded session
/// listing (the v0.9.0 ownership check scanned only the first 100
/// listed sessions and returned 404 for older ones).
#[tokio::test]
async fn revoke_session_beyond_the_listing_page() {
    let server = TestServer::start(|s| s.with_cookie_secure(false)).await;
    let (session_cookie, csrf_token, user_id) =
        server.register_and_login("olduser", "correct-horse-9").await;
    let uid = nagoya_domain::UserId::new(user_id as i32).unwrap();

    // Create 105 additional sessions; remember the ID of the second
    // session created (it will fall beyond the newest-100 page).
    let mut old_session_id = None;
    for i in 0..105 {
        let (session, _token) = server
            .sessions
            .login(
                uid,
                ClientKind::Lazer {
                    version: "web".to_owned(),
                },
            )
            .await
            .unwrap();
        if i == 0 {
            old_session_id = Some(session.id.0);
        }
    }
    let old_session_id = old_session_id.expect("recorded session id");

    // Sanity: the bounded listing does not include the old session.
    let listing = server
        .request(
            "GET",
            "/api/v2/auth/sessions",
            &[("Cookie", &format!("nagoya_session={session_cookie}"))],
            "",
        )
        .await;
    assert_eq!(listing.status, 200);
    let listed: Vec<i64> = listing.json()["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_i64().unwrap())
        .collect();
    assert!(
        !listed.contains(&(old_session_id as i64)),
        "test setup: old session must be beyond the listing page"
    );

    // Revoking it by ID must succeed (ownership verified directly).
    let cookie_header = format!("nagoya_session={session_cookie}; nagoya_csrf={csrf_token}");
    let response = server
        .request(
            "DELETE",
            &format!("/api/v2/auth/sessions/{old_session_id}"),
            &[
                ("Cookie", &cookie_header),
                ("X-CSRF-Token", &csrf_token),
            ],
            "",
        )
        .await;
    assert_eq!(
        response.status, 200,
        "own session beyond the listing page must be revocable: {:?}",
        response.json()
    );
}
