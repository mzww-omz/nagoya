//! Integration tests for the v0.11.0 moderation operations:
//! report-resolution audit records and the bounded bulk-resolve
//! endpoint with honest per-item outcomes.

use std::sync::Arc;
use std::time::Duration;

use nagoya_core::{AccountService, AuthRateLimit, PresenceService, SessionService};
use nagoya_domain::{ClientPrivileges, CredentialKind, UserId};
use nagoya_lazer_gateway::{router, LazerGatewayState};
use nagoya_social::{MessageRouter, SocialConfig, SocialService};
use nagoya_storage::MemoryStorage;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

struct TestServer {
    addr: std::net::SocketAddr,
    state: Arc<LazerGatewayState>,
    social: Arc<SocialService>,
    storage: Arc<MemoryStorage>,
    shutdown: tokio::sync::oneshot::Sender<()>,
}

impl TestServer {
    async fn start() -> Self {
        let storage = Arc::new(MemoryStorage::new());
        let accounts = Arc::new(AccountService::new(
            storage.clone(),
            AuthRateLimit {
                capacity: 100,
                refill_per_sec: 10.0,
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
        let state = Arc::new(
            LazerGatewayState::new(accounts, sessions, presence, Duration::from_secs(3600))
                .with_social(social.clone()),
        );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let app = router(state.clone());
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
            state,
            social,
            storage,
            shutdown: tx,
        }
    }

    async fn register(&self, username: &str) -> nagoya_domain::User {
        self.state
            .accounts
            .register(username, "password123", CredentialKind::RawPassword)
            .await
            .unwrap()
    }

    async fn make_moderator(&self, user_id: UserId) {
        use nagoya_core::UserRepository;
        use nagoya_social::SocialRepository;
        let stored = self
            .storage
            .find_user_by_id(user_id)
            .await
            .unwrap()
            .unwrap();
        let privileges = ClientPrivileges(stored.user.privileges.0 | ClientPrivileges::MODERATOR);
        self.storage
            .set_user_privileges(user_id, privileges)
            .await
            .unwrap();
    }

    async fn http(
        &self,
        method: &str,
        path: &str,
        token: Option<&str>,
        body: &str,
    ) -> (u16, String) {
        let mut stream = TcpStream::connect(self.addr).await.unwrap();
        let auth = token
            .map(|t| format!("Authorization: Bearer {t}\r\n"))
            .unwrap_or_default();
        let request = format!(
            "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n{auth}Content-Length: {}\r\nContent-Type: application/json\r\n\r\n{body}",
            body.len(),
            addr = self.addr,
        );
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut raw = Vec::new();
        stream.read_to_end(&mut raw).await.unwrap();
        let text = String::from_utf8_lossy(&raw).into_owned();
        let mut parts = text.splitn(2, "\r\n\r\n");
        let head = parts.next().unwrap_or("");
        let status = head
            .lines()
            .next()
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        (status, parts.next().unwrap_or("").to_owned())
    }

    async fn login(&self, username: &str) -> String {
        let body = format!(
            "grant_type=password&client_id=5&client_secret=nagoya&scope=*&username={username}&password=password123"
        );
        let mut stream = TcpStream::connect(self.addr).await.unwrap();
        let request = format!(
            "POST /oauth/token HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nContent-Length: {}\r\nContent-Type: application/x-www-form-urlencoded\r\n\r\n{body}",
            body.len(),
            addr = self.addr,
        );
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut raw = Vec::new();
        stream.read_to_end(&mut raw).await.unwrap();
        let text = String::from_utf8_lossy(&raw).into_owned();
        let body = text
            .split_once("\r\n\r\n")
            .map(|parts| parts.1)
            .unwrap_or("");
        serde_json::from_str::<serde_json::Value>(body).unwrap()["access_token"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    /// File a user report through the service (the HTTP contract is
    /// covered by tests/reports.rs).
    async fn file_report(&self, reporter: UserId, target: UserId) -> nagoya_social::ReportId {
        let report = self
            .social
            .report(reporter, target, "test report", None)
            .await
            .unwrap();
        report.id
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

#[tokio::test]
async fn report_resolution_records_an_audit_action() {
    let server = TestServer::start().await;
    let reporter = server.register("reporter").await;
    let target = server.register("target").await;
    let moderator = server.register("mod").await;
    server.make_moderator(moderator.id).await;

    let report_id = server.file_report(reporter.id, target.id).await;
    server
        .social
        .resolve_report(
            moderator.id,
            report_id,
            nagoya_social::ReportStatus::Resolved,
            "valid report; warning issued",
        )
        .await
        .unwrap();

    // The audit log records the resolution against the reported user.
    let actions = server
        .social
        .list_moderation_actions(moderator.id, Some(target.id), 100)
        .await
        .unwrap();
    assert!(
        actions.iter().any(|action| action.kind
            == nagoya_social::ModerationActionKind::ReportResolved
            && action.moderator_id == moderator.id
            && action.reason.contains("valid report")),
        "expected a report_resolved audit action, got: {actions:?}"
    );
}

#[tokio::test]
async fn bulk_resolve_reports_per_item_outcomes() {
    let server = TestServer::start().await;
    let reporter = server.register("reporter").await;
    let target = server.register("target").await;
    let moderator = server.register("mod").await;
    server.make_moderator(moderator.id).await;
    let token = server.login("mod").await;

    let first = server.file_report(reporter.id, target.id).await;
    let second = server.file_report(reporter.id, target.id).await;

    // One valid ID, one nonexistent ID: partial success must be
    // reported honestly.
    let (status, body) = server
        .http(
            "POST",
            "/api/v2/mod/reports/bulk-resolve",
            Some(&token),
            &format!(
                "{{\"ids\":[{}, {}, 999999], \"status\":\"resolved\", \"note\":\"bulk cleanup\"}}",
                first.0, second.0
            ),
        )
        .await;
    assert_eq!(status, 200, "{body}");
    let json: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(json["requested"].as_u64(), Some(3));
    assert_eq!(json["succeeded"].as_u64(), Some(2));
    assert_eq!(json["failed"].as_u64(), Some(1));
    let results = json["results"].as_array().unwrap();
    assert_eq!(results.len(), 3);
    assert_eq!(results[2]["ok"].as_bool(), Some(false));

    // Both resolved reports carry audit records.
    let actions = server
        .social
        .list_moderation_actions(moderator.id, Some(target.id), 100)
        .await
        .unwrap();
    let resolutions = actions
        .iter()
        .filter(|action| action.kind == nagoya_social::ModerationActionKind::ReportResolved)
        .count();
    assert_eq!(resolutions, 2, "each resolved report is audited");
}

#[tokio::test]
async fn bulk_resolve_validates_bounds_and_authorization() {
    let server = TestServer::start().await;
    let _reporter = server.register("reporter").await;
    let moderator = server.register("mod").await;
    let plain = server.register("plain").await;
    server.make_moderator(moderator.id).await;
    let mod_token = server.login("mod").await;
    let plain_token = server.login("plain").await;

    // Non-moderators are refused.
    let (status, _) = server
        .http(
            "POST",
            "/api/v2/mod/reports/bulk-resolve",
            Some(&plain_token),
            "{\"ids\":[1], \"status\":\"resolved\", \"note\":\"x\"}",
        )
        .await;
    assert_eq!(status, 403);

    // Empty id list.
    let (status, _) = server
        .http(
            "POST",
            "/api/v2/mod/reports/bulk-resolve",
            Some(&mod_token),
            "{\"ids\":[], \"status\":\"resolved\", \"note\":\"x\"}",
        )
        .await;
    assert_eq!(status, 422);

    // Over the bound (51 ids).
    let ids: Vec<String> = (1..=51).map(|id| id.to_string()).collect();
    let (status, _) = server
        .http(
            "POST",
            "/api/v2/mod/reports/bulk-resolve",
            Some(&mod_token),
            &format!(
                "{{\"ids\":[{}], \"status\":\"resolved\", \"note\":\"x\"}}",
                ids.join(",")
            ),
        )
        .await;
    assert_eq!(status, 422);

    // Empty note.
    let (status, _) = server
        .http(
            "POST",
            "/api/v2/mod/reports/bulk-resolve",
            Some(&mod_token),
            "{\"ids\":[1], \"status\":\"resolved\", \"note\":\"  \"}",
        )
        .await;
    assert_eq!(status, 422);

    // Invalid status.
    let (status, _) = server
        .http(
            "POST",
            "/api/v2/mod/reports/bulk-resolve",
            Some(&mod_token),
            "{\"ids\":[1], \"status\":\"open\", \"note\":\"x\"}",
        )
        .await;
    assert_eq!(status, 422);

    let _ = plain;
}
