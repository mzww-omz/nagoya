//! Integration tests for `POST /api/v2/reports` (v0.8.0).
//!
//! Contract evidence (primary): ppy/osu-web @ `110e9d0`
//! `ReportsController@store` (route `POST /api/v2/reports`, auth
//! required, 204 on success, 404 for unknown reportable types) and
//! ppy/osu @ `88a1332` `ChatReportRequest` / `UserReportRequest`
//! (parameters `reportable_type`, `reportable_id`, `reason`,
//! `comments`). Evidence level: integration-tested with a synthetic
//! client over real HTTP; no actual client was used.

use std::sync::Arc;
use std::time::Duration;

use nagoya_core::{AccountService, AuthRateLimit, PresenceService, SessionService};
use nagoya_domain::CredentialKind;
use nagoya_lazer_gateway::{router, LazerGatewayState};
use nagoya_social::{ChannelKind, MessageRouter, SocialConfig, SocialRepository, SocialService};
use nagoya_storage::MemoryStorage;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const RAW_PASSWORD: &str = "report-test-password";

struct TestServer {
    addr: std::net::SocketAddr,
    storage: Arc<MemoryStorage>,
    shutdown: tokio::sync::oneshot::Sender<()>,
}

struct RawResponse {
    status: u16,
    body: Vec<u8>,
}

impl RawResponse {
    fn json(&self) -> serde_json::Value {
        serde_json::from_slice(&self.body).expect("response is JSON")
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
        social
            .create_channel(
                "#osu",
                "The default channel.",
                ChannelKind::Public,
                false,
                true,
            )
            .await
            .unwrap();
        let state = LazerGatewayState::new(accounts, sessions, presence, Duration::from_secs(3600))
            .with_social(social);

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
            storage,
            shutdown: tx,
        }
    }

    async fn register(&self, username: &str) {
        let accounts = AccountService::new(
            self.storage.clone(),
            AuthRateLimit {
                capacity: 1000,
                refill_per_sec: 100.0,
            },
        );
        accounts
            .register(username, RAW_PASSWORD, CredentialKind::RawPassword)
            .await
            .unwrap();
    }

    /// Log in via the OAuth password grant and return the bearer token.
    async fn login(&self, username: &str) -> String {
        let body = format!(
            "grant_type=password&client_id=5&client_secret=secret&username={username}&password={RAW_PASSWORD}"
        );
        let response = request(
            self.addr,
            "POST",
            "/oauth/token",
            &[("Content-Type", "application/x-www-form-urlencoded")],
            body.as_bytes(),
        )
        .await;
        assert_eq!(response.status, 200, "login failed: {:?}", response.json());
        response.json()["access_token"]
            .as_str()
            .expect("access_token present")
            .to_owned()
    }

    /// Resolve a registered user's ID via storage.
    async fn user_id(&self, username: &str) -> i32 {
        use nagoya_core::UserRepository;
        self.storage
            .find_user_by_name(username)
            .await
            .unwrap()
            .expect("user exists")
            .user
            .id
            .get()
    }

    /// The #osu channel ID via storage.
    async fn osu_channel_id(&self) -> u64 {
        self.storage
            .find_channel_by_name("#osu")
            .await
            .unwrap()
            .expect("channel exists")
            .id
            .0
    }

    async fn post_report(&self, token: Option<&str>, params: &str) -> RawResponse {
        let mut headers: Vec<(&str, &str)> =
            vec![("Content-Type", "application/x-www-form-urlencoded")];
        let auth;
        if let Some(token) = token {
            auth = format!("Bearer {token}");
            headers.push(("Authorization", &auth));
        }
        request(
            self.addr,
            "POST",
            "/api/v2/reports",
            &headers,
            params.as_bytes(),
        )
        .await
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
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .unwrap_or(0);
    RawResponse { status, body }
}

#[tokio::test]
async fn report_user_returns_204_and_persists() {
    let server = TestServer::start().await;
    server.register("reporter").await;
    server.register("target").await;
    let token = server.login("reporter").await;

    let target_id = server.user_id("target").await;
    let reporter_id = server.user_id("reporter").await;
    let response = server
        .post_report(
            Some(&token),
            &format!(
                "reportable_type=user&reportable_id={target_id}&reason=Cheating&comments=aimbot%20in%20ranked"
            ),
        )
        .await;
    assert_eq!(response.status, 204, "body: {:?}", response.json());

    let reports = server.storage.list_reports(None, 50).await.unwrap();
    assert_eq!(reports.len(), 1);
    let report = &reports[0];
    assert_eq!(report.target_id.get(), target_id);
    assert_eq!(report.reporter_id.get(), reporter_id);
    assert_eq!(report.message_id, None);
    // Documented deviation: comments are appended to the single reason
    // text, separated by a blank line.
    assert_eq!(report.reason, "Cheating\n\naimbot in ranked");
}

#[tokio::test]
async fn report_message_targets_the_author_and_records_the_message() {
    let server = TestServer::start().await;
    server.register("author").await;
    server.register("reporter").await;
    let author_token = server.login("author").await;
    let reporter_token = server.login("reporter").await;

    // The author posts a message in #osu; resolve IDs via storage.
    let channel_id = server.osu_channel_id().await;
    let author_id = server.user_id("author").await;

    // Join #osu before posting (channel write requires membership).
    let join = request(
        server.addr,
        "PUT",
        &format!("/api/v2/chat/channels/{channel_id}/users/{author_id}"),
        &[("Authorization", &format!("Bearer {author_token}"))],
        &[],
    )
    .await;
    assert!(
        join.status == 200 || join.status == 204,
        "join: {}",
        join.status
    );

    let message = request(
        server.addr,
        "POST",
        &format!("/api/v2/chat/channels/{channel_id}/messages"),
        &[
            ("Authorization", &format!("Bearer {author_token}")),
            ("Content-Type", "application/x-www-form-urlencoded"),
        ],
        b"message=hello+world&uuid=report-test-1",
    )
    .await;
    assert_eq!(message.status, 200, "body: {:?}", message.json());
    let messages = server
        .storage
        .channel_messages(nagoya_social::ChannelId(channel_id), 50, None, None)
        .await
        .unwrap();
    let message_id = messages.last().expect("message persisted").id.0;

    let response = server
        .post_report(
            Some(&reporter_token),
            &format!("reportable_type=message&reportable_id={message_id}&reason=Spam"),
        )
        .await;
    assert_eq!(response.status, 204, "body: {:?}", response.json());

    let reports = server.storage.list_reports(None, 50).await.unwrap();
    assert_eq!(reports.len(), 1);
    assert_eq!(
        reports[0].target_id.get(),
        author_id,
        "target is the message author"
    );
    assert_eq!(reports[0].message_id.map(|m| m.0), Some(message_id));
    assert_eq!(reports[0].reason, "Spam");
}

#[tokio::test]
async fn unknown_reportable_type_is_honest_404() {
    let server = TestServer::start().await;
    server.register("reporter").await;
    let token = server.login("reporter").await;

    let response = server
        .post_report(
            Some(&token),
            "reportable_type=beatmapset&reportable_id=1&reason=Other",
        )
        .await;
    assert_eq!(response.status, 404);
    assert!(server
        .storage
        .list_reports(None, 50)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn missing_parameters_are_rejected() {
    let server = TestServer::start().await;
    server.register("reporter").await;
    let token = server.login("reporter").await;

    for params in [
        "reportable_id=3&reason=Spam",
        "reportable_type=user&reason=Spam",
        "reportable_type=user&reportable_id=3",
        "reportable_type=user&reportable_id=abc&reason=Spam",
    ] {
        let response = server.post_report(Some(&token), params).await;
        assert_eq!(response.status, 422, "params: {params}");
    }
    assert!(server
        .storage
        .list_reports(None, 50)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn unauthenticated_reports_are_rejected() {
    let server = TestServer::start().await;
    let response = server
        .post_report(None, "reportable_type=user&reportable_id=3&reason=Spam")
        .await;
    assert_eq!(response.status, 401);
    assert!(server
        .storage
        .list_reports(None, 50)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn reporting_yourself_is_forbidden() {
    let server = TestServer::start().await;
    server.register("reporter").await;
    let token = server.login("reporter").await;

    let own_id = server.user_id("reporter").await;
    let response = server
        .post_report(
            Some(&token),
            &format!("reportable_type=user&reportable_id={own_id}&reason=Other"),
        )
        .await;
    assert_eq!(response.status, 403);
    assert!(server
        .storage
        .list_reports(None, 50)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn unknown_message_report_is_404() {
    let server = TestServer::start().await;
    server.register("reporter").await;
    let token = server.login("reporter").await;

    let response = server
        .post_report(
            Some(&token),
            "reportable_type=message&reportable_id=999999&reason=Spam",
        )
        .await;
    assert_eq!(response.status, 404);
    assert!(server
        .storage
        .list_reports(None, 50)
        .await
        .unwrap()
        .is_empty());
}
