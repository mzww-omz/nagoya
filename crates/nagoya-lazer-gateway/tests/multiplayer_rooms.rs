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
use nagoya_domain::{CredentialKind, RoomSettings, Timestamp, UserId};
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
        let social = Arc::new(SocialService::new(
            storage.clone(),
            storage.clone(),
            Arc::new(MessageRouter::new()),
            SocialConfig::default(),
        ));
        Self::with_social(storage, social).await
    }

    /// Build a server whose social service runs over the given
    /// repository and user store (used to inject storage failures).
    async fn with_social(storage: Arc<MemoryStorage>, social: Arc<SocialService>) -> Self {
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

    async fn put_json(&self, path: &str, token: &str, body: &str) -> RawResponse {
        let auth = Box::leak(format!("Bearer {token}").into_boxed_str()) as &str;
        request(
            self.addr,
            "PUT",
            path,
            &[("Authorization", auth)],
            body.as_bytes(),
            Some("application/json"),
        )
        .await
    }

    async fn delete(&self, path: &str, token: Option<&str>) -> RawResponse {
        let headers: Vec<(&str, &str)> = match token {
            Some(t) => {
                let auth = Box::leak(format!("Bearer {t}").into_boxed_str()) as &str;
                vec![("Authorization", auth)]
            }
            None => vec![],
        };
        request(self.addr, "DELETE", path, &headers, &[], None).await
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
async fn rooms_are_public_with_optional_viewer() {
    // Researched contract: discovery and details are public
    // (require-scopes:public); the viewer only affects
    // viewer-specific data and private-room visibility.
    let server = TestServer::new().await;
    let response = server.get("/api/v2/rooms", None).await;
    assert_eq!(response.status, 200);
    assert_eq!(response.json().as_array().map(Vec::len), Some(0));
    let response = server.get("/api/v2/rooms/999999", None).await;
    assert_eq!(response.status, 404);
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
    // The default type_group is playlists; this service-created room
    // is realtime, so it is listed under type_group=realtime (the
    // lazer lounge sends category=realtime).
    let response = server
        .get("/api/v2/rooms?type_group=realtime", Some(&alice_token))
        .await;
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

    // The default (playlists) group does not list realtime rooms.
    let response = server.get("/api/v2/rooms", Some(&alice_token)).await;
    assert_eq!(response.json().as_array().map(Vec::len), Some(0));
    // category=realtime selects the realtime group too.
    let response = server
        .get("/api/v2/rooms?category=realtime", Some(&alice_token))
        .await;
    assert_eq!(response.json().as_array().map(Vec::len), Some(1));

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
    let response = server
        .get("/api/v2/rooms?type_group=realtime", Some(&carol_token))
        .await;
    assert_eq!(response.json().as_array().map(Vec::len), Some(0));
    let response = server
        .get(&format!("/api/v2/rooms/{}", room.id.0), Some(&carol_token))
        .await;
    assert_eq!(response.status, 404);

    // Visible to the participant bob, with has_password set.
    let response = server
        .get("/api/v2/rooms?type_group=realtime", Some(&bob_token))
        .await;
    let arr = response.json();
    assert_eq!(arr.as_array().map(Vec::len), Some(1));
    assert_eq!(arr[0]["has_password"].as_bool(), Some(true));
    let response = server
        .get(&format!("/api/v2/rooms/{}", room.id.0), Some(&alice_token))
        .await;
    assert_eq!(response.status, 200);
}

#[tokio::test]
async fn room_filters_honor_status_type_group_and_mode() {
    let server = TestServer::new().await;
    let alice = server.register("alice").await;
    let token = server.login("alice").await;

    // A realtime room and a playlist room.
    server
        .multiplayer
        .create_room(alice, RoomSettings::new("realtime room".to_owned()), t(0))
        .await
        .unwrap();
    let bob = server.register("bob").await;
    let mut playlist_settings = RoomSettings::new("playlist room".to_owned());
    playlist_settings.kind = nagoya_domain::RoomKind::Playlist;
    server
        .multiplayer
        .create_room(bob, playlist_settings, t(0))
        .await
        .unwrap();

    // type_group selects the room kind.
    let response = server
        .get("/api/v2/rooms?type_group=realtime", Some(&token))
        .await;
    let arr = response.json();
    assert_eq!(arr.as_array().map(Vec::len), Some(1));
    assert_eq!(arr[0]["name"].as_str(), Some("realtime room"));
    assert_eq!(arr[0]["type"].as_str(), Some("head_to_head"));
    let response = server
        .get("/api/v2/rooms?type_group=playlists", Some(&token))
        .await;
    let arr = response.json();
    assert_eq!(arr.as_array().map(Vec::len), Some(1));
    assert_eq!(arr[0]["type"].as_str(), Some("playlists"));

    // Unsupported groups answer an honest empty list.
    let response = server
        .get("/api/v2/rooms?type_group=ranked-play", Some(&token))
        .await;
    assert_eq!(response.json().as_array().map(Vec::len), Some(0));

    // status filter: no room is playing, so status=playing is empty
    // and status=idle lists both rooms of the group.
    let response = server
        .get(
            "/api/v2/rooms?type_group=realtime&status=playing",
            Some(&token),
        )
        .await;
    assert_eq!(response.json().as_array().map(Vec::len), Some(0));
    let response = server
        .get(
            "/api/v2/rooms?type_group=realtime&status=idle",
            Some(&token),
        )
        .await;
    assert_eq!(response.json().as_array().map(Vec::len), Some(1));
    // Unknown status values are ignored (researched contract).
    let response = server
        .get(
            "/api/v2/rooms?type_group=realtime&status=bogus",
            Some(&token),
        )
        .await;
    assert_eq!(response.json().as_array().map(Vec::len), Some(1));

    // mode=ended honestly returns an empty list (ephemeral rooms that
    // ended no longer exist); unknown modes fall back to active.
    let response = server
        .get("/api/v2/rooms?type_group=realtime&mode=ended", Some(&token))
        .await;
    assert_eq!(response.json().as_array().map(Vec::len), Some(0));
    let response = server
        .get("/api/v2/rooms?type_group=realtime&mode=bogus", Some(&token))
        .await;
    assert_eq!(response.json().as_array().map(Vec::len), Some(1));

    // mode=owned lists the viewer's own rooms only.
    let response = server
        .get("/api/v2/rooms?type_group=realtime&mode=owned", Some(&token))
        .await;
    let arr = response.json();
    assert_eq!(arr.as_array().map(Vec::len), Some(1));
    assert_eq!(arr[0]["name"].as_str(), Some("realtime room"));
    let bob_token = server.login("bob").await;
    let response = server
        .get(
            "/api/v2/rooms?type_group=realtime&mode=owned",
            Some(&bob_token),
        )
        .await;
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

#[tokio::test]
async fn create_join_part_close_flow() {
    let server = TestServer::new().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let alice_token = server.login("alice").await;
    let bob_token = server.login("bob").await;

    // Create a playlist room with two items (the researched REST
    // creation path).
    let body = r#"{
        "name": "my playlist",
        "type": "playlists",
        "queue_mode": "host_only",
        "max_attempts": 3,
        "playlist": [
            {"beatmap_id": 9001, "ruleset_id": 0, "freestyle": false,
             "required_mods": [{"acronym": "HD"}], "allowed_mods": []},
            {"beatmap_id": 9002, "ruleset_id": 0}
        ]
    }"#;
    let response = server.post_json("/api/v2/rooms", &alice_token, body).await;
    assert_eq!(response.status, 200, "{}", response.body);
    let room = response.json();
    let room_id = room["id"].as_u64().unwrap();
    assert_eq!(room["name"].as_str(), Some("my playlist"));
    assert_eq!(room["type"].as_str(), Some("playlists"));
    assert_eq!(room["queue_mode"].as_str(), Some("host_only"));
    assert_eq!(room["max_attempts"].as_u64(), Some(3));
    assert_eq!(room["participant_count"].as_u64(), Some(1));
    let playlist = room["playlist"].as_array().unwrap();
    assert_eq!(playlist.len(), 2);
    assert_eq!(playlist[0]["beatmap_id"].as_u64(), Some(9001));
    assert_eq!(playlist[0]["required_mods"][0].as_str(), Some("HD"));
    assert_eq!(playlist[1]["beatmap_id"].as_u64(), Some(9002));
    assert_eq!(room["host"]["id"].as_i64(), Some(i64::from(alice.get())));

    // The room is listed in the playlists group.
    let response = server.get("/api/v2/rooms", Some(&alice_token)).await;
    assert_eq!(response.json().as_array().map(Vec::len), Some(1));

    // Bob joins via PUT (self only).
    let response = server
        .put_json(
            &format!("/api/v2/rooms/{room_id}/users/{}", bob.get()),
            &bob_token,
            "",
        )
        .await;
    assert_eq!(response.status, 200, "{}", response.body);
    assert_eq!(response.json()["participant_count"].as_u64(), Some(2));

    // Joining as someone else is forbidden.
    let response = server
        .put_json(
            &format!("/api/v2/rooms/{room_id}/users/{}", alice.get()),
            &bob_token,
            "",
        )
        .await;
    assert_eq!(response.status, 403);

    // Bob parts (204), then the owner closes the room (204).
    let response = server
        .delete(
            &format!("/api/v2/rooms/{room_id}/users/{}", bob.get()),
            Some(&bob_token),
        )
        .await;
    assert_eq!(response.status, 204);
    let response = server
        .delete(&format!("/api/v2/rooms/{room_id}"), Some(&bob_token))
        .await;
    assert_eq!(response.status, 403, "non-owner close is forbidden");
    let response = server
        .delete(&format!("/api/v2/rooms/{room_id}"), Some(&alice_token))
        .await;
    assert_eq!(response.status, 204);
    let response = server
        .get(&format!("/api/v2/rooms/{room_id}"), Some(&alice_token))
        .await;
    assert_eq!(response.status, 404);
}

#[tokio::test]
async fn create_room_validation_errors() {
    let server = TestServer::new().await;
    server.register("alice").await;
    let alice_token = server.login("alice").await;

    // Unauthenticated creation is refused.
    let response = server
        .post_json(
            "/api/v2/rooms",
            "invalid-token",
            r#"{"name":"x","playlist":[{"beatmap_id":1}]}"#,
        )
        .await;
    assert_eq!(response.status, 401);

    // Missing playlist.
    let response = server
        .post_json("/api/v2/rooms", &alice_token, r#"{"name":"x"}"#)
        .await;
    assert_eq!(response.status, 422);
    assert!(response.json()["error"].as_str().is_some());

    // Empty name.
    let response = server
        .post_json(
            "/api/v2/rooms",
            &alice_token,
            r#"{"name":"","playlist":[{"beatmap_id":1}]}"#,
        )
        .await;
    assert_eq!(response.status, 422);

    // Realtime rooms require exactly one playlist item.
    let response = server
        .post_json(
            "/api/v2/rooms",
            &alice_token,
            r#"{"name":"x","type":"head_to_head","playlist":[{"beatmap_id":1},{"beatmap_id":2}]}"#,
        )
        .await;
    assert_eq!(response.status, 422);

    // Unsupported room types are rejected honestly.
    let response = server
        .post_json(
            "/api/v2/rooms",
            &alice_token,
            r#"{"name":"x","type":"matchmaking","playlist":[{"beatmap_id":1}]}"#,
        )
        .await;
    assert_eq!(response.status, 422);

    // Invalid mod acronyms fail closed.
    let response = server
        .post_json(
            "/api/v2/rooms",
            &alice_token,
            r#"{"name":"x","playlist":[{"beatmap_id":1,"required_mods":[{"acronym":""}]}]}"#,
        )
        .await;
    assert_eq!(response.status, 422);
}

#[tokio::test]
async fn realtime_room_close_rejected_and_password_join() {
    let server = TestServer::new().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let alice_token = server.login("alice").await;
    let bob_token = server.login("bob").await;

    // A password-protected realtime room created over REST.
    let body = r#"{
        "name": "private realtime",
        "type": "head_to_head",
        "password": "secret",
        "playlist": [{"beatmap_id": 9001, "ruleset_id": 0}]
    }"#;
    let response = server.post_json("/api/v2/rooms", &alice_token, body).await;
    assert_eq!(response.status, 200, "{}", response.body);
    let room_id = response.json()["id"].as_u64().unwrap();
    assert_eq!(response.json()["has_password"].as_bool(), Some(true));
    assert_eq!(response.json()["type"].as_str(), Some("head_to_head"));

    // Realtime rooms cannot be closed over REST (researched contract).
    let response = server
        .delete(&format!("/api/v2/rooms/{room_id}"), Some(&alice_token))
        .await;
    assert_eq!(response.status, 422);
    assert_eq!(
        response.json()["error"].as_str(),
        Some("Realtime rooms cannot be closed.")
    );

    // Wrong password fails; the correct password joins.
    let response = server
        .put_json(
            &format!("/api/v2/rooms/{room_id}/users/{}?password=wrong", bob.get()),
            &bob_token,
            "",
        )
        .await;
    assert_eq!(response.status, 422);
    let response = server
        .put_json(
            &format!(
                "/api/v2/rooms/{room_id}/users/{}?password=secret",
                bob.get()
            ),
            &bob_token,
            "",
        )
        .await;
    assert_eq!(response.status, 200, "{}", response.body);
    assert_eq!(response.json()["participant_count"].as_u64(), Some(2));

    // The private room is hidden from anonymous discovery/details.
    let response = server.get("/api/v2/rooms?type_group=realtime", None).await;
    assert_eq!(response.json().as_array().map(Vec::len), Some(0));
    let response = server.get(&format!("/api/v2/rooms/{room_id}"), None).await;
    assert_eq!(response.status, 404);
    // ...but visible to the participant.
    let response = server
        .get(&format!("/api/v2/rooms/{room_id}"), Some(&bob_token))
        .await;
    assert_eq!(response.status, 200);

    // Leave alice's room state clean for other tests: alice parts.
    let _ = server
        .delete(
            &format!("/api/v2/rooms/{room_id}/users/{}", alice.get()),
            Some(&alice_token),
        )
        .await;
}

#[tokio::test]
async fn notifications_hidden_from_restricted_users() {
    let server = TestServer::new().await;
    let alice = server.register("alice").await;
    let alice_token = server.login("alice").await;
    server
        .social
        .notify_user(&nagoya_social::NewNotification {
            user_id: alice,
            name: "room_invite".to_owned(),
            object_type: None,
            object_id: None,
            source_user_id: None,
            details: "{}".to_owned(),
            idempotency_key: None,
            created_at: t(0),
        })
        .await
        .unwrap();

    // Restricted users are treated as nonexistent (ADR-0008): the
    // bundle and acknowledgment endpoints answer 404, not data.
    nagoya_social::SocialRepository::set_user_restricted(&*server.storage, alice, true)
        .await
        .unwrap();
    let response = server
        .get("/api/v2/notifications", Some(&alice_token))
        .await;
    assert_eq!(response.status, 404, "{}", response.body);
    let response = server
        .post_json("/api/v2/notifications/mark-read", &alice_token, "")
        .await;
    assert_eq!(response.status, 404, "{}", response.body);
}

#[tokio::test]
async fn mark_read_rejects_malformed_json_without_acknowledging() {
    let server = TestServer::new().await;
    let alice = server.register("alice").await;
    let alice_token = server.login("alice").await;
    server
        .social
        .notify_user(&nagoya_social::NewNotification {
            user_id: alice,
            name: "room_invite".to_owned(),
            object_type: None,
            object_id: None,
            source_user_id: None,
            details: "{}".to_owned(),
            idempotency_key: None,
            created_at: t(0),
        })
        .await
        .unwrap();

    // Malformed bodies are rejected with 400 + an error message; they
    // must never fall back to "acknowledge all" (the v0.6.0 defect
    // marked every notification read on malformed JSON).
    for body in [
        "not json",
        "{\"ids\": [1, 2",
        "{\"ids\": \"abc\"}",
        "[1,2]",
        "{\"ids\": [null]}",
    ] {
        let response = server
            .post_json("/api/v2/notifications/mark-read", &alice_token, body)
            .await;
        assert_eq!(response.status, 400, "body {body:?}: {}", response.body);
        assert!(
            response.json()["error"].is_string(),
            "body {body:?}: {}",
            response.body
        );
    }

    // Nothing was acknowledged by the malformed requests.
    let bundle = server
        .get("/api/v2/notifications", Some(&alice_token))
        .await
        .json();
    assert_eq!(bundle["unread_count"].as_u64(), Some(1));
    assert_eq!(bundle["notifications"][0]["is_read"].as_bool(), Some(false));

    // A well-formed empty body still acknowledges all (contract).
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
async fn notifications_bundle_reports_has_more_honestly() {
    let server = TestServer::new().await;
    let alice = server.register("alice").await;
    let alice_token = server.login("alice").await;

    let notify = |user: UserId, i: i64| {
        let social = server.social.clone();
        async move {
            social
                .notify_user(&nagoya_social::NewNotification {
                    user_id: user,
                    name: format!("n{i}"),
                    object_type: None,
                    object_id: None,
                    source_user_id: None,
                    details: "{}".to_owned(),
                    idempotency_key: None,
                    created_at: t(i),
                })
                .await
                .unwrap();
        }
    };

    // More rows than one bundle page (50): has_more must be true and
    // the page carries the newest 50.
    for i in 0..55 {
        notify(alice, i).await;
    }
    let bundle = server
        .get("/api/v2/notifications", Some(&alice_token))
        .await
        .json();
    assert_eq!(bundle["has_more"].as_bool(), Some(true));
    assert_eq!(bundle["notifications"].as_array().map(Vec::len), Some(50));
    assert_eq!(bundle["unread_count"].as_u64(), Some(55));
    assert_eq!(bundle["notifications"][0]["name"].as_str(), Some("n54"));
    assert_eq!(bundle["notifications"][49]["name"].as_str(), Some("n5"));

    // Exactly one page of rows: no more pages exist.
    let bob = server.register("bob").await;
    let bob_token = server.login("bob").await;
    for i in 0..50 {
        notify(bob, i).await;
    }
    let bundle = server
        .get("/api/v2/notifications", Some(&bob_token))
        .await
        .json();
    assert_eq!(bundle["has_more"].as_bool(), Some(false));
    assert_eq!(bundle["notifications"].as_array().map(Vec::len), Some(50));
}

#[tokio::test]
async fn notifications_bundle_surfaces_storage_failures() {
    let storage = Arc::new(MemoryStorage::new());
    let repo = Arc::new(FailingNotificationReads {
        inner: storage.clone(),
    });
    let social = Arc::new(SocialService::new(
        repo,
        storage.clone(),
        Arc::new(MessageRouter::new()),
        SocialConfig::default(),
    ));
    let server = TestServer::with_social(storage, social).await;
    server.register("alice").await;
    let alice_token = server.login("alice").await;

    // The notification list/count storage calls fail: the bundle must
    // return an honest 500 with an error body, not a fake successful
    // empty list / zero count (the v0.6.0 defect).
    let response = server
        .get("/api/v2/notifications", Some(&alice_token))
        .await;
    assert_eq!(response.status, 500, "{}", response.body);
    assert!(response.json()["error"].is_string());
}

/// A social repository that delegates everything to the in-memory
/// adapter except the notification list/count reads, which fail with
/// an injected storage error — used to verify the gateway surfaces
/// storage failures honestly instead of fake success (same pattern as
/// `FailOnceRepository` in nagoya-storage's multiplayer tests).
struct FailingNotificationReads {
    inner: Arc<MemoryStorage>,
}

#[async_trait::async_trait]
impl nagoya_social::SocialRepository for FailingNotificationReads {
    async fn add_friend(
        &self,
        user_id: UserId,
        friend_id: UserId,
        at: Timestamp,
    ) -> Result<bool, nagoya_core::StorageError> {
        self.inner.add_friend(user_id, friend_id, at).await
    }

    async fn remove_friend(
        &self,
        user_id: UserId,
        friend_id: UserId,
    ) -> Result<bool, nagoya_core::StorageError> {
        self.inner.remove_friend(user_id, friend_id).await
    }

    async fn list_friends(
        &self,
        user_id: UserId,
    ) -> Result<Vec<UserId>, nagoya_core::StorageError> {
        self.inner.list_friends(user_id).await
    }

    async fn is_friend(
        &self,
        user_id: UserId,
        friend_id: UserId,
    ) -> Result<bool, nagoya_core::StorageError> {
        self.inner.is_friend(user_id, friend_id).await
    }

    async fn add_block(
        &self,
        blocker_id: UserId,
        blocked_id: UserId,
        at: Timestamp,
    ) -> Result<bool, nagoya_core::StorageError> {
        self.inner.add_block(blocker_id, blocked_id, at).await
    }

    async fn remove_block(
        &self,
        blocker_id: UserId,
        blocked_id: UserId,
    ) -> Result<bool, nagoya_core::StorageError> {
        self.inner.remove_block(blocker_id, blocked_id).await
    }

    async fn list_blocks(
        &self,
        blocker_id: UserId,
    ) -> Result<Vec<UserId>, nagoya_core::StorageError> {
        self.inner.list_blocks(blocker_id).await
    }

    async fn is_blocked(
        &self,
        blocker_id: UserId,
        blocked_id: UserId,
    ) -> Result<bool, nagoya_core::StorageError> {
        self.inner.is_blocked(blocker_id, blocked_id).await
    }

    async fn add_mute(
        &self,
        muter_id: UserId,
        muted_id: UserId,
        at: Timestamp,
    ) -> Result<bool, nagoya_core::StorageError> {
        self.inner.add_mute(muter_id, muted_id, at).await
    }

    async fn remove_mute(
        &self,
        muter_id: UserId,
        muted_id: UserId,
    ) -> Result<bool, nagoya_core::StorageError> {
        self.inner.remove_mute(muter_id, muted_id).await
    }

    async fn list_mutes(&self, muter_id: UserId) -> Result<Vec<UserId>, nagoya_core::StorageError> {
        self.inner.list_mutes(muter_id).await
    }

    async fn is_muted(
        &self,
        muter_id: UserId,
        muted_id: UserId,
    ) -> Result<bool, nagoya_core::StorageError> {
        self.inner.is_muted(muter_id, muted_id).await
    }

    async fn create_channel(
        &self,
        new: &nagoya_social::NewChannel,
    ) -> Result<nagoya_social::SocialChannel, nagoya_core::StorageError> {
        self.inner.create_channel(new).await
    }

    async fn find_channel_by_name(
        &self,
        name: &str,
    ) -> Result<Option<nagoya_social::SocialChannel>, nagoya_core::StorageError> {
        self.inner.find_channel_by_name(name).await
    }

    async fn find_channel_by_id(
        &self,
        id: nagoya_social::ChannelId,
    ) -> Result<Option<nagoya_social::SocialChannel>, nagoya_core::StorageError> {
        self.inner.find_channel_by_id(id).await
    }

    async fn list_public_channels(
        &self,
    ) -> Result<Vec<nagoya_social::SocialChannel>, nagoya_core::StorageError> {
        self.inner.list_public_channels().await
    }

    async fn find_pm_channel(
        &self,
        a: UserId,
        b: UserId,
    ) -> Result<Option<nagoya_social::SocialChannel>, nagoya_core::StorageError> {
        self.inner.find_pm_channel(a, b).await
    }

    async fn add_member(
        &self,
        channel_id: nagoya_social::ChannelId,
        user_id: UserId,
        at: Timestamp,
    ) -> Result<bool, nagoya_core::StorageError> {
        self.inner.add_member(channel_id, user_id, at).await
    }

    async fn remove_member(
        &self,
        channel_id: nagoya_social::ChannelId,
        user_id: UserId,
    ) -> Result<bool, nagoya_core::StorageError> {
        self.inner.remove_member(channel_id, user_id).await
    }

    async fn is_member(
        &self,
        channel_id: nagoya_social::ChannelId,
        user_id: UserId,
    ) -> Result<bool, nagoya_core::StorageError> {
        self.inner.is_member(channel_id, user_id).await
    }

    async fn find_membership(
        &self,
        channel_id: nagoya_social::ChannelId,
        user_id: UserId,
    ) -> Result<Option<nagoya_social::ChannelMembership>, nagoya_core::StorageError> {
        self.inner.find_membership(channel_id, user_id).await
    }

    async fn set_last_read(
        &self,
        channel_id: nagoya_social::ChannelId,
        user_id: UserId,
        message_id: nagoya_social::MessageId,
    ) -> Result<bool, nagoya_core::StorageError> {
        self.inner
            .set_last_read(channel_id, user_id, message_id)
            .await
    }

    async fn list_members(
        &self,
        channel_id: nagoya_social::ChannelId,
    ) -> Result<Vec<UserId>, nagoya_core::StorageError> {
        self.inner.list_members(channel_id).await
    }

    async fn list_memberships(
        &self,
        user_id: UserId,
    ) -> Result<Vec<nagoya_social::ChannelId>, nagoya_core::StorageError> {
        self.inner.list_memberships(user_id).await
    }

    async fn member_count(
        &self,
        channel_id: nagoya_social::ChannelId,
    ) -> Result<u64, nagoya_core::StorageError> {
        self.inner.member_count(channel_id).await
    }

    async fn set_member_write(
        &self,
        channel_id: nagoya_social::ChannelId,
        user_id: UserId,
        can_write: bool,
    ) -> Result<bool, nagoya_core::StorageError> {
        self.inner
            .set_member_write(channel_id, user_id, can_write)
            .await
    }

    async fn add_message(
        &self,
        new: &nagoya_social::NewMessage,
    ) -> Result<nagoya_social::ChatMessage, nagoya_core::StorageError> {
        self.inner.add_message(new).await
    }

    async fn find_message_by_uuid(
        &self,
        channel_id: nagoya_social::ChannelId,
        sender_id: UserId,
        uuid: &str,
    ) -> Result<Option<nagoya_social::ChatMessage>, nagoya_core::StorageError> {
        self.inner
            .find_message_by_uuid(channel_id, sender_id, uuid)
            .await
    }

    async fn find_message_by_id(
        &self,
        id: nagoya_social::MessageId,
    ) -> Result<Option<nagoya_social::ChatMessage>, nagoya_core::StorageError> {
        self.inner.find_message_by_id(id).await
    }

    async fn channel_messages(
        &self,
        channel_id: nagoya_social::ChannelId,
        limit: u32,
        since: Option<nagoya_social::MessageId>,
        until: Option<nagoya_social::MessageId>,
    ) -> Result<Vec<nagoya_social::ChatMessage>, nagoya_core::StorageError> {
        self.inner
            .channel_messages(channel_id, limit, since, until)
            .await
    }

    async fn prune_channel_messages(
        &self,
        channel_id: nagoya_social::ChannelId,
        keep: u64,
    ) -> Result<u64, nagoya_core::StorageError> {
        self.inner.prune_channel_messages(channel_id, keep).await
    }

    async fn add_report(
        &self,
        new: &nagoya_social::NewReport,
    ) -> Result<nagoya_social::Report, nagoya_core::StorageError> {
        self.inner.add_report(new).await
    }

    async fn find_report(
        &self,
        id: nagoya_social::ReportId,
    ) -> Result<Option<nagoya_social::Report>, nagoya_core::StorageError> {
        self.inner.find_report(id).await
    }

    async fn list_reports(
        &self,
        status: Option<nagoya_social::ReportStatus>,
        limit: u32,
    ) -> Result<Vec<nagoya_social::Report>, nagoya_core::StorageError> {
        self.inner.list_reports(status, limit).await
    }

    async fn resolve_report(
        &self,
        id: nagoya_social::ReportId,
        status: nagoya_social::ReportStatus,
        resolved_by: UserId,
        resolution: &str,
        at: Timestamp,
    ) -> Result<bool, nagoya_core::StorageError> {
        self.inner
            .resolve_report(id, status, resolved_by, resolution, at)
            .await
    }

    async fn add_moderation_action(
        &self,
        new: &nagoya_social::NewModerationAction,
    ) -> Result<nagoya_social::ModerationAction, nagoya_core::StorageError> {
        self.inner.add_moderation_action(new).await
    }

    async fn list_moderation_actions(
        &self,
        target: Option<UserId>,
        limit: u32,
    ) -> Result<Vec<nagoya_social::ModerationAction>, nagoya_core::StorageError> {
        self.inner.list_moderation_actions(target, limit).await
    }

    async fn set_silence(
        &self,
        silence: &nagoya_social::Silence,
    ) -> Result<(), nagoya_core::StorageError> {
        self.inner.set_silence(silence).await
    }

    async fn clear_silence(&self, user_id: UserId) -> Result<bool, nagoya_core::StorageError> {
        self.inner.clear_silence(user_id).await
    }

    async fn get_silence(
        &self,
        user_id: UserId,
    ) -> Result<Option<nagoya_social::Silence>, nagoya_core::StorageError> {
        self.inner.get_silence(user_id).await
    }

    async fn set_user_restricted(
        &self,
        user_id: UserId,
        restricted: bool,
    ) -> Result<bool, nagoya_core::StorageError> {
        self.inner.set_user_restricted(user_id, restricted).await
    }

    async fn set_user_privileges(
        &self,
        user_id: UserId,
        privileges: nagoya_domain::ClientPrivileges,
    ) -> Result<bool, nagoya_core::StorageError> {
        self.inner.set_user_privileges(user_id, privileges).await
    }

    async fn revoke_user_sessions(
        &self,
        user_id: UserId,
    ) -> Result<u64, nagoya_core::StorageError> {
        self.inner.revoke_user_sessions(user_id).await
    }

    async fn add_notification(
        &self,
        new: &nagoya_social::NewNotification,
    ) -> Result<nagoya_social::Notification, nagoya_core::StorageError> {
        self.inner.add_notification(new).await
    }

    async fn list_notifications(
        &self,
        _user_id: UserId,
        _limit: u32,
        _unread_only: bool,
    ) -> Result<Vec<nagoya_social::Notification>, nagoya_core::StorageError> {
        Err(nagoya_core::StorageError::Other(
            "injected notification list failure".to_owned(),
        ))
    }

    async fn unread_notification_count(
        &self,
        _user_id: UserId,
    ) -> Result<u64, nagoya_core::StorageError> {
        Err(nagoya_core::StorageError::Other(
            "injected notification count failure".to_owned(),
        ))
    }

    async fn mark_notifications_read(
        &self,
        user_id: UserId,
        ids: &[nagoya_social::NotificationId],
    ) -> Result<u64, nagoya_core::StorageError> {
        self.inner.mark_notifications_read(user_id, ids).await
    }

    async fn mark_all_notifications_read(
        &self,
        user_id: UserId,
    ) -> Result<u64, nagoya_core::StorageError> {
        self.inner.mark_all_notifications_read(user_id).await
    }

    async fn prune_notifications(
        &self,
        user_id: UserId,
        keep: u64,
    ) -> Result<u64, nagoya_core::StorageError> {
        self.inner.prune_notifications(user_id, keep).await
    }
}

#[tokio::test]
async fn room_details_include_participant_roster_and_match_history_endpoint() {
    let server = TestServer::new().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    server.register("carol").await;
    let alice_token = server.login("alice").await;
    let carol_token = server.login("carol").await;

    let room = server
        .multiplayer
        .create_room(alice, RoomSettings::new("roster room".to_owned()), t(0))
        .await
        .unwrap();
    server
        .multiplayer
        .join_room(bob, room.id, None, t(1))
        .await
        .unwrap();

    // Full room view includes the participant roster (participants and
    // spectators can see who is in a public room).
    let response = server
        .get(&format!("/api/v2/rooms/{}", room.id.0), Some(&alice_token))
        .await;
    assert_eq!(response.status, 200);
    let detail = response.json();
    let participants = detail["participants"]
        .as_array()
        .expect("participants roster");
    assert_eq!(participants.len(), 2);
    let usernames: Vec<&str> = participants
        .iter()
        .filter_map(|p| p["username"].as_str())
        .collect();
    assert!(usernames.contains(&"alice"));
    assert!(usernames.contains(&"bob"));
    for participant in participants {
        assert!(participant["slot"].is_number());
        assert!(participant["readiness"].is_string());
        assert!(participant["team"].is_string());
        assert_eq!(participant["user"]["username"], participant["username"]);
    }
    // Anonymous public view returns the same roster.
    let anonymous = server
        .get(&format!("/api/v2/rooms/{}", room.id.0), None)
        .await;
    assert_eq!(anonymous.status, 200);
    assert_eq!(
        anonymous.json()["participants"].as_array().map(Vec::len),
        Some(2)
    );

    // Durable match history endpoint answers honestly (no fabricated matches).
    let matches = server
        .get(&format!("/api/v2/rooms/{}/matches", room.id.0), None)
        .await;
    assert_eq!(matches.status, 200);
    assert_eq!(matches.json()["matches"].as_array().map(Vec::len), Some(0));
    let with_token = server
        .get(
            &format!("/api/v2/rooms/{}/matches", room.id.0),
            Some(&alice_token),
        )
        .await;
    assert_eq!(with_token.status, 200);

    // Private rooms stay hidden from non-participants for roster/matches.
    let dave = server.register("dave").await;
    let dave_token = server.login("dave").await;
    let mut settings = RoomSettings::new("private roster".to_owned());
    settings.password = Some("pw".to_owned());
    let private = server
        .multiplayer
        .create_room(dave, settings, t(2))
        .await
        .unwrap();
    let response = server
        .get(
            &format!("/api/v2/rooms/{}", private.id.0),
            Some(&carol_token),
        )
        .await;
    assert_eq!(response.status, 404);
    let response = server
        .get(&format!("/api/v2/rooms/{}", private.id.0), None)
        .await;
    assert_eq!(response.status, 404);
    let response = server
        .get(
            &format!("/api/v2/rooms/{}/matches", private.id.0),
            Some(&carol_token),
        )
        .await;
    assert_eq!(response.status, 404);
    let response = server
        .get(
            &format!("/api/v2/rooms/{}/matches", private.id.0),
            Some(&dave_token),
        )
        .await;
    assert_eq!(response.status, 200);
}
