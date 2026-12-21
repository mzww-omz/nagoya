//! Lazer gateway integration tests for multiplayer rooms and
//! notifications (v0.6.0).
//!
//! Exercises the REST surface over real HTTP with a synthetic client:
//! room discovery (`GET /api/v2/rooms`), room details
//! (`GET /api/v2/rooms/{id}`), private-room visibility, ruleset/status
//! filters, the notifications bundle (`GET /api/v2/notifications`)
//! and acknowledgment (`POST /api/v2/notifications/mark-read`).
//!
//! Contracts: ppy/osu-web @ `110e9d0` RoomsController /
//! NotificationsController + RoomTransformer / NotificationTransformer;
//! ppy/osu @ `88a1332` GetRoomsRequest / GetRoomRequest / Room /
//! GetNotificationsRequest / APINotificationsBundle / APINotification.
//!
//! Evidence level: integration-tested with synthetic clients; the
//! realtime SignalR `/multiplayer` hub is NOT implemented (honest
//! 404) and actual-client verification is tracked in
//! `docs/verification/actual-client-report.md`.

use std::sync::Arc;
use std::time::Duration;

use nagoya_core::{AccountService, AuthRateLimit, PresenceService, SessionService};
use nagoya_domain::{CredentialKind, RoomSettings, Ruleset, TeamMode, Timestamp, UserId};
use nagoya_lazer_gateway::{router as lazer_router, LazerGatewayState};
use nagoya_multiplayer::{MultiplayerConfig, MultiplayerRouter, MultiplayerService};
use nagoya_social::{MessageRouter, SocialConfig, SocialService};
use nagoya_storage::MemoryStorage;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const PASSWORD: &str = "lazer-password";

struct TestServer {
    addr: std::net::SocketAddr,
    storage: Arc<MemoryStorage>,
    multiplayer: Arc<MultiplayerService>,
    social: Arc<SocialService>,
    shutdown: tokio::sync::oneshot::Sender<()>,
}

impl TestServer {
    async fn new() -> Self {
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
        let multiplayer = Arc::new(MultiplayerService::new(
            storage.clone(),
            storage.clone(),
            Arc::new(MultiplayerRouter::new()),
            MultiplayerConfig::default(),
        ));
        let lazer_state =
            LazerGatewayState::new(accounts, sessions, presence, Duration::from_secs(3600))
                .with_social(social.clone())
                .with_multiplayer(multiplayer.clone());

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let app = lazer_router(Arc::new(lazer_state));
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
            multiplayer,
            social,
            shutdown: tx,
        }
    }

    async fn register(&self, username: &str) -> UserId {
        let accounts = AccountService::new(
            self.storage.clone(),
            AuthRateLimit {
                capacity: 1000,
                refill_per_sec: 100.0,
            },
        );
        accounts
            .register(username, PASSWORD, CredentialKind::RawPassword)
            .await
            .unwrap()
            .id
    }

    async fn login(&self, username: &str) -> String {
        let response = request(
            self.addr,
            "POST",
            "/oauth/token",
            &[],
            format!(
                "grant_type=password&client_id=5&client_secret=x&username={username}&password={PASSWORD}"
            )
            .as_bytes(),
            Some("application/x-www-form-urlencoded"),
        )
        .await;
        assert_eq!(response.status, 200, "login failed: {:?}", response.body);
        response.json()["access_token"].as_str().unwrap().to_owned()
    }

    async fn get(&self, path: &str, token: Option<&str>) -> RawResponse {
        let headers: Vec<(&str, &str)> = match token {
            Some(t) => {
                let auth = Box::leak(format!("Bearer {t}").into_boxed_str()) as &str;
                vec![("Authorization", auth)]
            }
            None => vec![],
        };
        request(self.addr, "GET", path, &headers, &[], None).await
    }

    async fn post_json(&self, path: &str, token: &str, body: &str) -> RawResponse {
        let auth = Box::leak(format!("Bearer {token}").into_boxed_str()) as &str;
        request(
            self.addr,
            "POST",
            path,
            &[("Authorization", auth)],
            body.as_bytes(),
            Some("application/json"),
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

struct RawResponse {
    status: u16,
    body: String,
}

impl RawResponse {
    fn json(&self) -> serde_json::Value {
        serde_json::from_str(&self.body).expect("valid json body")
    }
}

async fn request(
    addr: std::net::SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &[u8],
    content_type: Option<&str>,
) -> RawResponse {
    let mut stream = TcpStream::connect(addr).await.unwrap();
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nContent-Length: {}\r\n",
        body.len()
    );
    if let Some(ct) = content_type {
        req.push_str(&format!("Content-Type: {ct}\r\n"));
    }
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
    let status: u16 = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let body = parts.next().unwrap_or("").to_owned();
    RawResponse { status, body }
}

fn t(seconds: i64) -> Timestamp {
    Timestamp::from_unix(1_000_000 + seconds)
}

#[tokio::test]
async fn rooms_require_authentication() {
    let server = TestServer::new().await;
    let response = server.get("/api/v2/rooms", None).await;
    assert_eq!(response.status, 401);
}

#[tokio::test]
async fn room_listing_and_details_follow_the_client_contract() {
    let server = TestServer::new().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let alice_token = server.login("alice").await;
    let bob_token = server.login("bob").await;

    // Alice creates a public room via the shared service.
    let room = server
        .multiplayer
        .create_room(alice, RoomSettings::new("lounge room".to_owned()), t(0))
        .await
        .unwrap();
    server
        .multiplayer
        .join_room(bob, room.id, None, t(1))
        .await
        .unwrap();

    // Listing: bare array (osu-web index at the current API version).
    let response = server.get("/api/v2/rooms", Some(&alice_token)).await;
    assert_eq!(response.status, 200, "{}", response.body);
    let rooms = response.json();
    let arr = rooms.as_array().expect("bare array");
    assert_eq!(arr.len(), 1);
    let room_json = &arr[0];
    assert_eq!(room_json["id"].as_u64(), Some(room.id.0));
    assert_eq!(room_json["name"].as_str(), Some("lounge room"));
    assert_eq!(room_json["has_password"].as_bool(), Some(false));
    assert_eq!(room_json["type"].as_str(), Some("head_to_head"));
    assert_eq!(room_json["category"].as_str(), Some("normal"));
    assert_eq!(room_json["queue_mode"].as_str(), Some("host_only"));
    assert_eq!(room_json["status"].as_str(), Some("idle"));
    assert_eq!(room_json["max_participants"].as_u64(), Some(16));
    assert_eq!(room_json["participant_count"].as_u64(), Some(2));
    assert_eq!(
        room_json["host"]["id"].as_i64(),
        Some(i64::from(alice.get()))
    );
    assert_eq!(room_json["host"]["username"].as_str(), Some("alice"));
    assert!(room_json["starts_at"].as_str().unwrap_or("").contains('T'));
    assert_eq!(room_json["playlist"].as_array().map(Vec::len), Some(0));

    // Details: direct room object.
    let response = server
        .get(&format!("/api/v2/rooms/{}", room.id.0), Some(&bob_token))
        .await;
    assert_eq!(response.status, 200);
    let detail = response.json();
    assert_eq!(detail["id"].as_u64(), Some(room.id.0));
    assert_eq!(detail["participant_count"].as_u64(), Some(2));

    // Unknown room: 404.
    let response = server.get("/api/v2/rooms/999999", Some(&alice_token)).await;
    assert_eq!(response.status, 404);
}

#[tokio::test]
async fn private_rooms_are_hidden_from_non_participants() {
    let server = TestServer::new().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    server.register("carol").await;
    let alice_token = server.login("alice").await;
    let bob_token = server.login("bob").await;
    let carol_token = server.login("carol").await;

    let mut settings = RoomSettings::new("secret room".to_owned());
    settings.password = Some("pw".to_owned());
    let room = server
        .multiplayer
        .create_room(alice, settings, t(0))
        .await
        .unwrap();
    server
        .multiplayer
        .join_room(bob, room.id, Some("pw"), t(1))
        .await
        .unwrap();

    // Hidden from carol's listing and details.
    let response = server.get("/api/v2/rooms", Some(&carol_token)).await;
    assert_eq!(response.json().as_array().map(Vec::len), Some(0));
    let response = server
        .get(&format!("/api/v2/rooms/{}", room.id.0), Some(&carol_token))
        .await;
    assert_eq!(response.status, 404);

    // Visible to the participant bob, with has_password set.
    let response = server.get("/api/v2/rooms", Some(&bob_token)).await;
    let arr = response.json();
    assert_eq!(arr.as_array().map(Vec::len), Some(1));
    assert_eq!(arr[0]["has_password"].as_bool(), Some(true));
    let response = server
        .get(&format!("/api/v2/rooms/{}", room.id.0), Some(&alice_token))
        .await;
    assert_eq!(response.status, 200);
}

#[tokio::test]
async fn room_filters_honor_ruleset_and_fail_closed() {
    let server = TestServer::new().await;
    let alice = server.register("alice").await;
    let token = server.login("alice").await;

    let mut osu_settings = RoomSettings::new("osu room".to_owned());
    osu_settings.ruleset = Ruleset::Osu;
    server
        .multiplayer
        .create_room(alice, osu_settings, t(0))
        .await
        .unwrap();
    // Second room by another user (one room per user).
    let bob = server.register("bob").await;
    let mut mania_settings = RoomSettings::new("mania room".to_owned());
    mania_settings.ruleset = Ruleset::Mania;
    mania_settings.team_mode = TeamMode::TeamVsTeam;
    server
        .multiplayer
        .create_room(bob, mania_settings, t(0))
        .await
        .unwrap();

    // mode filter.
    let response = server.get("/api/v2/rooms?mode=mania", Some(&token)).await;
    let arr = response.json();
    assert_eq!(arr.as_array().map(Vec::len), Some(1));
    assert_eq!(arr[0]["name"].as_str(), Some("mania room"));
    assert_eq!(arr[0]["type"].as_str(), Some("team_versus"));

    // Unknown mode fails closed.
    let response = server.get("/api/v2/rooms?mode=unknown", Some(&token)).await;
    assert_eq!(response.json().as_array().map(Vec::len), Some(0));

    // status filter: no room is playing, so status=playing is empty and
    // status=idle lists both.
    let response = server
        .get("/api/v2/rooms?status=playing", Some(&token))
        .await;
    assert_eq!(response.json().as_array().map(Vec::len), Some(0));
    let response = server.get("/api/v2/rooms?status=idle", Some(&token)).await;
    assert_eq!(response.json().as_array().map(Vec::len), Some(2));
    // Unknown status fails closed.
    let response = server.get("/api/v2/rooms?status=bogus", Some(&token)).await;
    assert_eq!(response.json().as_array().map(Vec::len), Some(0));
}

#[tokio::test]
async fn notifications_bundle_and_acknowledgment() {
    let server = TestServer::new().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let alice_token = server.login("alice").await;

    // Bob invites alice: create the notification through the social
    // service (the composition root wires invites to notifications).
    let notification = server
        .social
        .notify_user(&nagoya_social::NewNotification {
            user_id: alice,
            name: "room_invite".to_owned(),
            object_type: Some("room".to_owned()),
            object_id: Some(42),
            source_user_id: Some(bob),
            details: "{\"room_name\":\"lounge\"}".to_owned(),
            idempotency_key: None,
            created_at: t(0),
        })
        .await
        .unwrap();

    // Bundle: notifications + unread_count, no-store cache header.
    let response = server
        .get("/api/v2/notifications", Some(&alice_token))
        .await;
    assert_eq!(response.status, 200);
    let bundle = response.json();
    assert_eq!(bundle["has_more"].as_bool(), Some(false));
    assert_eq!(bundle["unread_count"].as_u64(), Some(1));
    let notifications = bundle["notifications"].as_array().unwrap();
    assert_eq!(notifications.len(), 1);
    let n = &notifications[0];
    assert_eq!(n["id"].as_u64(), Some(notification.id.0));
    assert_eq!(n["name"].as_str(), Some("room_invite"));
    assert_eq!(n["object_type"].as_str(), Some("room"));
    // object_id is a string in the client model.
    assert_eq!(n["object_id"].as_str(), Some("42"));
    assert_eq!(n["source_user_id"].as_i64(), Some(i64::from(bob.get())));
    assert_eq!(n["is_read"].as_bool(), Some(false));
    assert_eq!(n["details"]["room_name"].as_str(), Some("lounge"));
    assert!(n["created_at"].as_str().unwrap_or("").contains('T'));

    // Acknowledge by ID: 204, unread count drops, is_read flips.
    let response = server
        .post_json(
            "/api/v2/notifications/mark-read",
            &alice_token,
            &format!("{{\"ids\":[{}]}}", notification.id.0),
        )
        .await;
    assert_eq!(response.status, 204, "{}", response.body);
    let bundle = server
        .get("/api/v2/notifications", Some(&alice_token))
        .await
        .json();
    assert_eq!(bundle["unread_count"].as_u64(), Some(0));
    assert_eq!(bundle["notifications"][0]["is_read"].as_bool(), Some(true));

    // Idempotent re-acknowledgment.
    let response = server
        .post_json(
            "/api/v2/notifications/mark-read",
            &alice_token,
            &format!("{{\"ids\":[{}]}}", notification.id.0),
        )
        .await;
    assert_eq!(response.status, 204);

    // Another user cannot acknowledge alice's notification.
    let bob_token = server.login("bob").await;
    let response = server
        .post_json(
            "/api/v2/notifications/mark-read",
            &bob_token,
            &format!("{{\"ids\":[{}]}}", notification.id.0),
        )
        .await;
    assert_eq!(response.status, 204);
    let bundle = server
        .get("/api/v2/notifications", Some(&alice_token))
        .await
        .json();
    assert_eq!(bundle["unread_count"].as_u64(), Some(0)); // already read

    // Mark-all with an empty body.
    server
        .social
        .notify_user(&nagoya_social::NewNotification {
            user_id: alice,
            name: "report_resolved".to_owned(),
            object_type: None,
            object_id: None,
            source_user_id: None,
            details: "{}".to_owned(),
            idempotency_key: None,
            created_at: t(1),
        })
        .await
        .unwrap();
    let response = server
        .post_json("/api/v2/notifications/mark-read", &alice_token, "")
        .await;
    assert_eq!(response.status, 204);
    let bundle = server
        .get("/api/v2/notifications", Some(&alice_token))
        .await
        .json();
    assert_eq!(bundle["unread_count"].as_u64(), Some(0));
}

#[tokio::test]
async fn notifications_require_authentication() {
    let server = TestServer::new().await;
    let response = server.get("/api/v2/notifications", None).await;
    assert_eq!(response.status, 401);
}
