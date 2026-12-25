//! Integration tests for the v0.11.0 notification & privacy
//! preferences (Nagoya extension): the REST endpoints, persistence,
//! and enforcement in notification generation, profile/presence
//! visibility and PM permissions.

use std::sync::Arc;
use std::time::Duration;

use nagoya_core::{
    AccountService, AuthRateLimit, PreferenceService, PresenceService, SessionService,
};
use nagoya_domain::{CredentialKind, User};
use nagoya_lazer_gateway::{router, LazerGatewayState};
use nagoya_social::{MessageRouter, SocialConfig, SocialService};
use nagoya_storage::MemoryStorage;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

struct TestServer {
    addr: std::net::SocketAddr,
    state: Arc<LazerGatewayState>,
    social: Arc<SocialService>,
    preferences: Arc<PreferenceService>,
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
        let preferences = Arc::new(PreferenceService::new(storage.clone()));
        let social = Arc::new(
            SocialService::new(
                storage.clone(),
                storage.clone(),
                Arc::new(MessageRouter::new()),
                SocialConfig::default(),
            )
            .with_preferences(preferences.clone()),
        );
        let state = Arc::new(
            LazerGatewayState::new(accounts, sessions, presence, Duration::from_secs(3600))
                .with_social(social.clone())
                .with_preferences(preferences.clone()),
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
            preferences,
            shutdown: tx,
        }
    }

    async fn register(&self, username: &str, password: &str) -> User {
        self.state
            .accounts
            .register(username, password, CredentialKind::RawPassword)
            .await
            .unwrap()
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

    async fn login(&self, username: &str, password: &str) -> String {
        let body = format!(
            "grant_type=password&client_id=5&client_secret=nagoya&scope=*&username={username}&password={password}"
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
async fn preferences_default_and_roundtrip() {
    let server = TestServer::start().await;
    let _user = server.register("alice", "password123").await;
    let token = server.login("alice", "password123").await;

    // Defaults preserve pre-v0.11.0 behavior.
    let (status, body) = server
        .http("GET", "/api/v2/auth/preferences", Some(&token), "")
        .await;
    assert_eq!(status, 200);
    let json: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(json["notify_private_messages"].as_bool(), Some(true));
    assert_eq!(json["notify_mentions"].as_bool(), Some(true));
    assert_eq!(json["notify_social"].as_bool(), Some(true));
    assert_eq!(json["profile_visibility"].as_str(), Some("public"));
    assert_eq!(json["presence_visibility"].as_str(), Some("public"));
    assert_eq!(json["pm_permissions"].as_str(), Some("friends"));
    assert_eq!(json["invite_permissions"].as_str(), Some("everyone"));

    // Partial update: omitted fields keep their values.
    let (status, body) = server
        .http(
            "PUT",
            "/api/v2/auth/preferences",
            Some(&token),
            "{\"notify_mentions\":false,\"presence_visibility\":\"hidden\"}",
        )
        .await;
    assert_eq!(status, 200, "{body}");
    let json: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(json["notify_mentions"].as_bool(), Some(false));
    assert_eq!(json["notify_private_messages"].as_bool(), Some(true));
    assert_eq!(json["presence_visibility"].as_str(), Some("hidden"));

    // Persisted: a fresh GET reflects the update.
    let (status, body) = server
        .http("GET", "/api/v2/auth/preferences", Some(&token), "")
        .await;
    assert_eq!(status, 200);
    let json: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(json["notify_mentions"].as_bool(), Some(false));
    assert_eq!(json["presence_visibility"].as_str(), Some("hidden"));
}

#[tokio::test]
async fn preferences_reject_invalid_values() {
    let server = TestServer::start().await;
    let _user = server.register("alice", "password123").await;
    let token = server.login("alice", "password123").await;

    let (status, _) = server
        .http(
            "PUT",
            "/api/v2/auth/preferences",
            Some(&token),
            "{\"profile_visibility\":\"everyone\"}",
        )
        .await;
    assert_eq!(status, 422);

    let (status, _) = server
        .http(
            "PUT",
            "/api/v2/auth/preferences",
            Some(&token),
            "{\"notify_mentions\":\"yes\"}",
        )
        .await;
    assert_eq!(status, 422);

    let (status, _) = server
        .http(
            "PUT",
            "/api/v2/auth/preferences",
            Some(&token),
            "{\"unknown_field\":true}",
        )
        .await;
    assert_eq!(status, 422);

    // Unauthenticated requests are rejected.
    let (status, _) = server
        .http("GET", "/api/v2/auth/preferences", None, "")
        .await;
    assert_eq!(status, 401);
}

#[tokio::test]
async fn notification_preferences_gate_generation() {
    let server = TestServer::start().await;
    let user = server.register("alice", "password123").await;

    // Disable the mention category.
    server
        .preferences
        .set(
            user.id,
            &nagoya_domain::UserPreferences {
                notify_mentions: false,
                ..nagoya_domain::UserPreferences::default()
            },
        )
        .await
        .unwrap();

    let mention = server
        .social
        .notify_user(&nagoya_social::NewNotification {
            user_id: user.id,
            name: "channel_mention".to_owned(),
            object_type: None,
            object_id: None,
            source_user_id: None,
            details: "{}".to_owned(),
            idempotency_key: None,
            created_at: nagoya_domain::Timestamp::now(),
        })
        .await;
    assert!(matches!(
        mention,
        Err(nagoya_social::SocialError::NotificationDisabled)
    ));

    // Other categories still generate.
    let pm = server
        .social
        .notify_user(&nagoya_social::NewNotification {
            user_id: user.id,
            name: "channel_message".to_owned(),
            object_type: None,
            object_id: None,
            source_user_id: None,
            details: "{}".to_owned(),
            idempotency_key: None,
            created_at: nagoya_domain::Timestamp::now(),
        })
        .await;
    assert!(pm.is_ok());
}

#[tokio::test]
async fn private_profile_answers_404_for_strangers() {
    let server = TestServer::start().await;
    let alice = server.register("alice", "password123").await;
    let _bob = server.register("bob", "password123").await;
    let bob_token = server.login("bob", "password123").await;
    let alice_token = server.login("alice", "password123").await;

    // Public by default: bob can view alice.
    let (status, _) = server
        .http(
            "GET",
            &format!("/api/v2/users/{}", alice.id.get()),
            Some(&bob_token),
            "",
        )
        .await;
    assert_eq!(status, 200);

    // Alice makes her profile private.
    server
        .preferences
        .set(
            alice.id,
            &nagoya_domain::UserPreferences {
                profile_visibility: nagoya_domain::Visibility::Private,
                ..nagoya_domain::UserPreferences::default()
            },
        )
        .await
        .unwrap();

    // Bob is treated as nonexistent (404, like restricted users).
    let (status, _) = server
        .http(
            "GET",
            &format!("/api/v2/users/{}", alice.id.get()),
            Some(&bob_token),
            "",
        )
        .await;
    assert_eq!(status, 404);

    // Anonymous viewers too.
    let (status, _) = server
        .http(
            "GET",
            &format!("/api/v2/users/{}", alice.id.get()),
            None,
            "",
        )
        .await;
    assert_eq!(status, 404);

    // Alice still sees her own profile.
    let (status, _) = server
        .http(
            "GET",
            &format!("/api/v2/users/{}", alice.id.get()),
            Some(&alice_token),
            "",
        )
        .await;
    assert_eq!(status, 200);

    // Search excludes the private profile for bob.
    let (status, body) = server
        .http(
            "GET",
            "/api/v2/search?mode=user&query=alice",
            Some(&bob_token),
            "",
        )
        .await;
    assert_eq!(status, 200);
    let json: serde_json::Value = serde_json::from_str(&body).unwrap();
    let data = json["user"]["data"].as_array().unwrap();
    assert!(
        data.iter()
            .all(|entry| entry["id"].as_i64() != Some(alice.id.get() as i64)),
        "private profile leaked into search results"
    );
}

#[tokio::test]
async fn hidden_presence_shows_offline_to_others() {
    let server = TestServer::start().await;
    let alice = server.register("alice", "password123").await;
    let _bob = server.register("bob", "password123").await;
    let bob_token = server.login("bob", "password123").await;
    let alice_token = server.login("alice", "password123").await;

    // Alice comes online (presence sign-in through the service).
    server.state.presence.sign_in(
        nagoya_domain::SessionId(42),
        &alice,
        &nagoya_domain::ClientKind::Lazer {
            version: "test".to_owned(),
        },
    );

    // Bob sees her online by default.
    let (status, body) = server
        .http(
            "GET",
            &format!("/api/v2/users/lookup/?ids[]={}", alice.id.get()),
            Some(&bob_token),
            "",
        )
        .await;
    assert_eq!(status, 200, "{body}");
    let json: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(json["users"][0]["is_online"].as_bool(), Some(true));

    // Alice hides her presence.
    server
        .preferences
        .set(
            alice.id,
            &nagoya_domain::UserPreferences {
                presence_visibility: nagoya_domain::PresenceVisibility::Hidden,
                ..nagoya_domain::UserPreferences::default()
            },
        )
        .await
        .unwrap();

    // Bob now sees her offline...
    let (status, body) = server
        .http(
            "GET",
            &format!("/api/v2/users/lookup/?ids[]={}", alice.id.get()),
            Some(&bob_token),
            "",
        )
        .await;
    assert_eq!(status, 200);
    let json: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(json["users"][0]["is_online"].as_bool(), Some(false));

    // ...but Alice still sees herself online.
    let (status, body) = server
        .http(
            "GET",
            &format!("/api/v2/users/lookup/?ids[]={}", alice.id.get()),
            Some(&alice_token),
            "",
        )
        .await;
    assert_eq!(status, 200);
    let json: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(json["users"][0]["is_online"].as_bool(), Some(true));
}

#[tokio::test]
async fn pm_permissions_none_blocks_direct_messages() {
    let server = TestServer::start().await;
    let alice = server.register("alice", "password123").await;
    let bob = server.register("bob", "password123").await;

    // Friends by default can message each other (both directions
    // friended so the default friends-only policy passes).
    server.social.add_friend(alice.id, bob.id).await.unwrap();
    server.social.add_friend(bob.id, alice.id).await.unwrap();

    let outcome = server
        .social
        .send_private_message(bob.id, "alice", "hello", false, None)
        .await;
    assert!(outcome.is_ok(), "default policy allows friend PMs");

    // Alice sets pm_permissions=none.
    server
        .preferences
        .set(
            alice.id,
            &nagoya_domain::UserPreferences {
                pm_permissions: nagoya_domain::PmPermission::None,
                ..nagoya_domain::UserPreferences::default()
            },
        )
        .await
        .unwrap();

    let outcome = server
        .social
        .send_private_message(bob.id, "alice", "hello again", false, None)
        .await;
    assert!(matches!(outcome, Err(nagoya_social::SocialError::Blocked)));
}
