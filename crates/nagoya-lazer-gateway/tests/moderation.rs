//! Integration tests for the v0.9.0 moderation & administration HTTP
//! API. Verifies server-side authorization boundaries (moderator
//! privilege required, enforced by the social service), CSRF protection
//! on state-changing cookie-authenticated requests, and the moderation
//! action audit trail. Evidence level: integration-tested with a
//! synthetic client over real HTTP.

use std::sync::Arc;
use std::time::Duration;

use nagoya_core::{AccountService, AuthRateLimit, PresenceService, SessionService, UserRepository};
use nagoya_domain::ClientPrivileges;
use nagoya_lazer_gateway::{router, LazerGatewayState};
use nagoya_social::{MessageRouter, SocialConfig, SocialRepository, SocialService};
use nagoya_storage::MemoryStorage;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

struct TestServer {
    addr: std::net::SocketAddr,
    shutdown: tokio::sync::oneshot::Sender<()>,
    storage: Arc<MemoryStorage>,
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

    fn cookie_value(&self, name: &str) -> Option<String> {
        self.headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case("set-cookie"))
            .find_map(|(_, v)| {
                let pair = v.split(';').next()?;
                let (n, val) = pair.split_once('=')?;
                (n.trim() == name).then(|| val.trim().to_owned())
            })
    }
}

impl TestServer {
    async fn start() -> Self {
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
        let social = Arc::new(SocialService::new(
            storage.clone(),
            storage.clone(),
            Arc::new(MessageRouter::new()),
            SocialConfig::default(),
        ));
        let state = LazerGatewayState::new(accounts, sessions, presence, Duration::from_secs(3600))
            .with_social(social)
            .with_cookie_secure(false);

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
            storage,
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

    /// Register a user, log in via web, and return (session_cookie, csrf_token, user_id).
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
        let session = login
            .cookie_value("nagoya_session")
            .expect("session cookie");
        let csrf = login.json()["csrf_token"].as_str().unwrap().to_owned();
        (session, csrf, user_id)
    }

    /// Grant the moderator privilege directly in storage (test fixture —
    /// the bootstrap path is `nagoya create-user --moderator`).
    async fn make_moderator(&self, user_id: i64) {
        let uid = nagoya_domain::UserId::new(user_id as i32).unwrap();
        let stored = self
            .storage
            .find_user_by_id(uid)
            .await
            .unwrap()
            .expect("user exists");
        let privileges = ClientPrivileges(stored.user.privileges.0 | ClientPrivileges::MODERATOR);
        self.storage
            .set_user_privileges(uid, privileges)
            .await
            .unwrap();
    }

    /// Grant the administrator privilege (OWNER) directly in storage
    /// (test fixture — the bootstrap path is `nagoya create-user --admin`,
    /// v0.9.1).
    async fn make_admin(&self, user_id: i64) {
        let uid = nagoya_domain::UserId::new(user_id as i32).unwrap();
        let stored = self
            .storage
            .find_user_by_id(uid)
            .await
            .unwrap()
            .expect("user exists");
        let privileges = ClientPrivileges(stored.user.privileges.0 | ClientPrivileges::OWNER);
        self.storage
            .set_user_privileges(uid, privileges)
            .await
            .unwrap();
    }

    /// Get a bearer token via OAuth for a user.
    async fn oauth_token(&self, username: &str, password: &str) -> String {
        let response = self
            .request(
                "POST",
                "/oauth/token",
                &[("Content-Type", "application/x-www-form-urlencoded")],
                &format!(
                    "grant_type=password&client_id=5&client_secret=secret&username={username}&password={password}"
                ),
            )
            .await;
        assert_eq!(response.status, 200, "oauth: {:?}", response.json());
        response.json()["access_token"].as_str().unwrap().to_owned()
    }

    /// Build an Authorization header tuple with an owned string.
    fn bearer(token: &str) -> (String, String) {
        ("Authorization".to_owned(), format!("Bearer {token}"))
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

/// Helper: build owned header slice from (String, String) pairs.
fn owned_headers(pairs: &[(String, String)]) -> Vec<(&str, &str)> {
    pairs
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect()
}

// --- Authorization boundary tests ---------------------------------------------

#[tokio::test]
async fn moderation_endpoints_reject_unauthenticated() {
    let server = TestServer::start().await;

    let response = server.request("GET", "/api/v2/mod/reports", &[], "").await;
    assert_eq!(response.status, 401);

    let response = server.request("GET", "/api/v2/mod/overview", &[], "").await;
    assert_eq!(response.status, 401);

    let response = server.request("GET", "/api/v2/mod/actions", &[], "").await;
    assert_eq!(response.status, 401);
}

#[tokio::test]
async fn moderation_endpoints_reject_non_moderators() {
    let server = TestServer::start().await;
    server
        .post_json(
            "/api/v2/users",
            r#"{"username": "plainuser", "password": "correct-horse-9"}"#,
        )
        .await;
    let token = server.oauth_token("plainuser", "correct-horse-9").await;
    let auth = TestServer::bearer(&token);
    let pairs_headers = [auth];
    let headers = owned_headers(&pairs_headers);

    let response = server
        .request("GET", "/api/v2/mod/reports", &headers, "")
        .await;
    assert_eq!(response.status, 403, "body: {:?}", response.json());

    let response = server
        .request("GET", "/api/v2/mod/overview", &headers, "")
        .await;
    assert_eq!(response.status, 403);

    let response = server
        .request("GET", "/api/v2/mod/actions", &headers, "")
        .await;
    assert_eq!(response.status, 403);
}

#[tokio::test]
async fn moderator_can_list_reports_and_overview() {
    let server = TestServer::start().await;
    let (_, _, mod_id) = server
        .register_and_login("moduser", "correct-horse-9")
        .await;
    server.make_moderator(mod_id).await;
    let token = server.oauth_token("moduser", "correct-horse-9").await;
    let auth = TestServer::bearer(&token);
    let pairs_headers = [auth];
    let headers = owned_headers(&pairs_headers);

    // List reports (empty initially).
    let response = server
        .request("GET", "/api/v2/mod/reports", &headers, "")
        .await;
    assert_eq!(response.status, 200, "body: {:?}", response.json());
    assert_eq!(response.json()["reports"].as_array().unwrap().len(), 0);

    // Overview returns real counts.
    let response = server
        .request("GET", "/api/v2/mod/overview", &headers, "")
        .await;
    assert_eq!(response.status, 200);
    let json = response.json();
    assert!(json["open_reports"].as_u64().is_some());
    assert!(json["online_users"].as_u64().is_some());
}

#[tokio::test]
async fn moderator_can_restrict_and_unrestrict_users() {
    let server = TestServer::start().await;
    let (_, _, mod_id) = server
        .register_and_login("moduser", "correct-horse-9")
        .await;
    server.make_moderator(mod_id).await;
    let (_, _, target_id) = server
        .register_and_login("targetuser", "correct-horse-9")
        .await;
    let token = server.oauth_token("moduser", "correct-horse-9").await;
    let auth = TestServer::bearer(&token);
    let ct = ("Content-Type".to_owned(), "application/json".to_owned());
    let pairs_headers = [auth, ct];
    let headers = owned_headers(&pairs_headers);

    // Restrict the target.
    let response = server
        .request(
            "POST",
            &format!("/api/v2/mod/users/{target_id}/restrict"),
            &headers,
            r#"{"reason": "test restriction"}"#,
        )
        .await;
    assert_eq!(response.status, 200, "body: {:?}", response.json());
    assert_eq!(response.json()["kind"].as_str(), Some("restrict"));

    // Unrestrict.
    let response = server
        .request(
            "POST",
            &format!("/api/v2/mod/users/{target_id}/unrestrict"),
            &headers,
            r#"{"reason": "test unrestriction"}"#,
        )
        .await;
    assert_eq!(response.status, 200);
    assert_eq!(response.json()["kind"].as_str(), Some("unrestrict"));
}

#[tokio::test]
async fn moderator_can_silence_and_unsilence_users() {
    let server = TestServer::start().await;
    let (_, _, mod_id) = server
        .register_and_login("moduser", "correct-horse-9")
        .await;
    server.make_moderator(mod_id).await;
    let (_, _, target_id) = server
        .register_and_login("targetuser", "correct-horse-9")
        .await;
    let token = server.oauth_token("moduser", "correct-horse-9").await;
    let auth = TestServer::bearer(&token);
    let ct = ("Content-Type".to_owned(), "application/json".to_owned());
    let pairs_headers = [auth, ct];
    let headers = owned_headers(&pairs_headers);

    // Silence for 3600 seconds.
    let response = server
        .request(
            "POST",
            &format!("/api/v2/mod/users/{target_id}/silence"),
            &headers,
            r#"{"duration_secs": 3600, "reason": "spam"}"#,
        )
        .await;
    assert_eq!(response.status, 200, "body: {:?}", response.json());
    assert_eq!(response.json()["kind"].as_str(), Some("silence"));
    assert!(response.json()["expires_at"].as_i64().is_some());

    // Unsilence.
    let response = server
        .request(
            "POST",
            &format!("/api/v2/mod/users/{target_id}/unsilence"),
            &headers,
            r#"{"reason": "appeal accepted"}"#,
        )
        .await;
    assert_eq!(response.status, 200);
    assert_eq!(response.json()["kind"].as_str(), Some("unsilence"));
}

#[tokio::test]
async fn silence_rejects_non_positive_duration() {
    let server = TestServer::start().await;
    let (_, _, mod_id) = server
        .register_and_login("moduser", "correct-horse-9")
        .await;
    server.make_moderator(mod_id).await;
    let (_, _, target_id) = server
        .register_and_login("targetuser", "correct-horse-9")
        .await;
    let token = server.oauth_token("moduser", "correct-horse-9").await;
    let auth = TestServer::bearer(&token);
    let ct = ("Content-Type".to_owned(), "application/json".to_owned());
    let pairs_headers = [auth, ct];
    let headers = owned_headers(&pairs_headers);

    let response = server
        .request(
            "POST",
            &format!("/api/v2/mod/users/{target_id}/silence"),
            &headers,
            r#"{"duration_secs": 0, "reason": "invalid"}"#,
        )
        .await;
    assert_eq!(response.status, 422);
}

#[tokio::test]
async fn moderator_cannot_grant_or_revoke_moderator() {
    // v0.9.1 regression test: granting/revoking the moderator privilege
    // is an administrator action. A moderator must not be able to
    // escalate privileges by minting new moderators (e.g. an alt
    // account) or revoke other staff.
    let server = TestServer::start().await;
    let (_, _, mod_id) = server
        .register_and_login("moduser", "correct-horse-9")
        .await;
    server.make_moderator(mod_id).await;
    let (_, _, target_id) = server
        .register_and_login("targetuser", "correct-horse-9")
        .await;
    let token = server.oauth_token("moduser", "correct-horse-9").await;
    let auth = TestServer::bearer(&token);
    let ct = ("Content-Type".to_owned(), "application/json".to_owned());
    let pairs_headers = [auth, ct];
    let headers = owned_headers(&pairs_headers);

    let response = server
        .request(
            "POST",
            &format!("/api/v2/mod/users/{target_id}/moderator"),
            &headers,
            r#"{"grant": true, "reason": "escalation attempt"}"#,
        )
        .await;
    assert_eq!(
        response.status,
        403,
        "moderators must not grant moderator: {:?}",
        response.json()
    );

    let response = server
        .request(
            "POST",
            &format!("/api/v2/mod/users/{target_id}/moderator"),
            &headers,
            r#"{"grant": false, "reason": "escalation attempt"}"#,
        )
        .await;
    assert_eq!(
        response.status,
        403,
        "moderators must not revoke moderator: {:?}",
        response.json()
    );
}

#[tokio::test]
async fn admin_can_grant_and_revoke_moderator() {
    let server = TestServer::start().await;
    let (_, _, admin_id) = server
        .register_and_login("adminuser", "correct-horse-9")
        .await;
    server.make_admin(admin_id).await;
    let (_, _, target_id) = server
        .register_and_login("targetuser", "correct-horse-9")
        .await;
    let token = server.oauth_token("adminuser", "correct-horse-9").await;
    let auth = TestServer::bearer(&token);
    let ct = ("Content-Type".to_owned(), "application/json".to_owned());
    let pairs_headers = [auth, ct];
    let headers = owned_headers(&pairs_headers);

    // Grant moderator.
    let response = server
        .request(
            "POST",
            &format!("/api/v2/mod/users/{target_id}/moderator"),
            &headers,
            r#"{"grant": true, "reason": "trusted community member"}"#,
        )
        .await;
    assert_eq!(response.status, 200, "body: {:?}", response.json());
    assert_eq!(response.json()["kind"].as_str(), Some("grant_moderator"));

    // Revoke moderator.
    let response = server
        .request(
            "POST",
            &format!("/api/v2/mod/users/{target_id}/moderator"),
            &headers,
            r#"{"grant": false, "reason": "stepped down"}"#,
        )
        .await;
    assert_eq!(response.status, 200);
    assert_eq!(response.json()["kind"].as_str(), Some("revoke_moderator"));
}

#[tokio::test]
async fn moderator_cannot_moderate_protected_accounts() {
    // v0.9.1 regression test: protected (administrator-tier) accounts
    // cannot be modified by insufficiently privileged actors.
    let server = TestServer::start().await;
    let (_, _, mod_id) = server
        .register_and_login("moduser", "correct-horse-9")
        .await;
    server.make_moderator(mod_id).await;
    let (_, _, admin_id) = server
        .register_and_login("adminuser", "correct-horse-9")
        .await;
    server.make_admin(admin_id).await;
    let token = server.oauth_token("moduser", "correct-horse-9").await;
    let auth = TestServer::bearer(&token);
    let ct = ("Content-Type".to_owned(), "application/json".to_owned());
    let pairs_headers = [auth, ct.clone()];
    let headers = owned_headers(&pairs_headers);

    for (path, body) in [
        ("restrict", r#"{"reason": "attack"}"#),
        ("silence", r#"{"duration_secs": 60, "reason": "attack"}"#),
        ("sessions/revoke", r#"{"reason": "attack"}"#),
    ] {
        let response = server
            .request(
                "POST",
                &format!("/api/v2/mod/users/{admin_id}/{path}"),
                &headers,
                body,
            )
            .await;
        assert_eq!(
            response.status,
            403,
            "moderator must not {path} an administrator: {:?}",
            response.json()
        );
    }

    // The administrator can still moderate a moderator (equal-or-higher
    // rank is sufficient privilege).
    let admin_token = server.oauth_token("adminuser", "correct-horse-9").await;
    let admin_auth = TestServer::bearer(&admin_token);
    let pairs_headers = [admin_auth, ct.clone()];
    let admin_headers = owned_headers(&pairs_headers);
    let response = server
        .request(
            "POST",
            &format!("/api/v2/mod/users/{mod_id}/restrict"),
            &admin_headers,
            r#"{"reason": "admin oversight"}"#,
        )
        .await;
    assert_eq!(
        response.status,
        200,
        "administrator must be able to moderate a moderator: {:?}",
        response.json()
    );
}

#[tokio::test]
async fn moderation_audit_log_records_actions() {
    let server = TestServer::start().await;
    let (_, _, mod_id) = server
        .register_and_login("moduser", "correct-horse-9")
        .await;
    server.make_moderator(mod_id).await;
    let (_, _, target_id) = server
        .register_and_login("targetuser", "correct-horse-9")
        .await;
    let token = server.oauth_token("moduser", "correct-horse-9").await;
    let auth = TestServer::bearer(&token);
    let ct = ("Content-Type".to_owned(), "application/json".to_owned());
    let pairs_headers = [auth.clone(), ct];
    let headers = owned_headers(&pairs_headers);

    // Take a moderation action.
    server
        .request(
            "POST",
            &format!("/api/v2/mod/users/{target_id}/restrict"),
            &headers,
            r#"{"reason": "audit test"}"#,
        )
        .await;

    // The audit log shows the action.
    let pairs_get_headers = [auth];
    let get_headers = owned_headers(&pairs_get_headers);
    let response = server
        .request("GET", "/api/v2/mod/actions", &get_headers, "")
        .await;
    assert_eq!(response.status, 200);
    let actions = response.json()["actions"].as_array().unwrap().clone();
    assert!(!actions.is_empty(), "audit log must record the action");
    assert!(actions
        .iter()
        .any(|a| a["kind"].as_str() == Some("restrict")
            && a["reason"].as_str() == Some("audit test")));
}

#[tokio::test]
async fn moderation_csrf_protection_on_cookie_auth() {
    let server = TestServer::start().await;
    let (mod_session, mod_csrf, mod_id) = server
        .register_and_login("moduser", "correct-horse-9")
        .await;
    server.make_moderator(mod_id).await;
    let (_, _, target_id) = server
        .register_and_login("targetuser", "correct-horse-9")
        .await;

    let cookie = format!("nagoya_session={mod_session}; nagoya_csrf={mod_csrf}");

    // Without CSRF header → 403.
    let no_csrf = server
        .request(
            "POST",
            &format!("/api/v2/mod/users/{target_id}/restrict"),
            &[
                ("Cookie", cookie.as_str()),
                ("Content-Type", "application/json"),
            ],
            r#"{"reason": "csrf test"}"#,
        )
        .await;
    assert_eq!(no_csrf.status, 403, "body: {:?}", no_csrf.json());

    // With matching CSRF header → 200.
    let with_csrf = server
        .request(
            "POST",
            &format!("/api/v2/mod/users/{target_id}/restrict"),
            &[
                ("Cookie", cookie.as_str()),
                ("X-CSRF-Token", mod_csrf.as_str()),
                ("Content-Type", "application/json"),
            ],
            r#"{"reason": "csrf test"}"#,
        )
        .await;
    assert_eq!(with_csrf.status, 200, "body: {:?}", with_csrf.json());
}

#[tokio::test]
async fn non_moderator_cannot_escalate_privileges() {
    let server = TestServer::start().await;
    // Regular user tries to grant themselves moderator.
    let (_, _, user_id) = server
        .register_and_login("eviluser", "correct-horse-9")
        .await;
    let token = server.oauth_token("eviluser", "correct-horse-9").await;
    let auth = TestServer::bearer(&token);
    let ct = ("Content-Type".to_owned(), "application/json".to_owned());
    let pairs_headers = [auth, ct];
    let headers = owned_headers(&pairs_headers);

    let response = server
        .request(
            "POST",
            &format!("/api/v2/mod/users/{user_id}/moderator"),
            &headers,
            r#"{"grant": true, "reason": "self-escalation attempt"}"#,
        )
        .await;
    assert_eq!(
        response.status, 403,
        "privilege escalation must be rejected"
    );
}

#[tokio::test]
async fn moderator_can_revoke_user_sessions() {
    let server = TestServer::start().await;
    let (_, _, mod_id) = server
        .register_and_login("moduser", "correct-horse-9")
        .await;
    server.make_moderator(mod_id).await;
    let (_target_session, _, target_id) = server
        .register_and_login("targetuser", "correct-horse-9")
        .await;
    let token = server.oauth_token("moduser", "correct-horse-9").await;
    let auth = TestServer::bearer(&token);
    let ct = ("Content-Type".to_owned(), "application/json".to_owned());
    let pairs_headers = [auth, ct];
    let headers = owned_headers(&pairs_headers);

    let response = server
        .request(
            "POST",
            &format!("/api/v2/mod/users/{target_id}/sessions/revoke"),
            &headers,
            r#"{"reason": "compromised account"}"#,
        )
        .await;
    assert_eq!(response.status, 200, "body: {:?}", response.json());
    assert!(response.json()["revoked_sessions"].as_u64().unwrap() >= 1);
}
