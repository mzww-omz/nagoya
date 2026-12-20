//! Cross-client social integration tests (v0.3.0 milestone §9).
//!
//! A single server mounts **both** gateways (Bancho HTTP + lazer REST)
//! over one shared `SocialService` — the production wiring — and
//! synthetic clients of each kind exercise the ten required scenarios
//! over real HTTP:
//!
//! 1. Stable user authenticates.
//! 2. Lazer user authenticates.
//! 3. Both users join the same permitted channel.
//! 4. A stable message reaches the lazer user.
//! 5. A lazer message reaches the stable user.
//! 6. Friend relationships persist across reconnects.
//! 7. Blocking prevents prohibited message delivery.
//! 8. Muting affects the appropriate recipient.
//! 9. Unauthorized channel access is rejected.
//! 10. Rate limits and queue boundaries are enforced.
//!
//! Evidence level: integration-tested with **synthetic clients**; no
//! real osu!stable or osu!lazer client was executed in this
//! environment (docs/manual-verification.md). Wire contracts are
//! community-verified (stable, bancho.py @ f10c03a3) and
//! primary-evidence-verified (lazer, ppy/osu @ 88a1332 + osu-web @
//! 110e9d0).

use std::sync::Arc;
use std::time::Duration;

use nagoya_bancho_gateway::{router as bancho_router, BanchoGatewayConfig, BanchoGatewayState};
use nagoya_bancho_protocol::packets::{
    decode_packets, ClientPacket, LoginReply, Message as WireMessage, ServerPacket,
};
use nagoya_bancho_protocol::{DecodeLimits, EncodeLimits};
use nagoya_core::{AccountService, AuthRateLimit, PresenceService, SessionService, UserRepository};
use nagoya_domain::{CredentialKind, User, UserId};
use nagoya_lazer_gateway::{router as lazer_router, LazerGatewayState};
use nagoya_social::{
    ChannelKind, MessageRouter, SocialConfig, SocialRepository, SocialService, MAX_QUEUED_EVENTS,
};
use nagoya_storage::MemoryStorage;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const MD5_OF_PASSWORD: &str = "5f4dcc3b5aa765d61d8327deb882cf99";
const RAW_PASSWORD: &str = "lazer-password";
const DECODE: DecodeLimits = DecodeLimits {
    max_packet_size: 64 * 1024,
    max_string_size: 4 * 1024,
    max_list_len: 4 * 1024,
    max_packets_per_buffer: 4 * 1024,
};

/// A running server with both gateways mounted over one social service.
struct TestServer {
    addr: std::net::SocketAddr,
    social: Arc<SocialService>,
    storage: Arc<MemoryStorage>,
    shutdown: tokio::sync::oneshot::Sender<()>,
}

impl TestServer {
    async fn start(config: SocialConfig) -> Self {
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
            config,
        ));
        // The default public channel (the server provisions this at
        // startup; tests do it explicitly).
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

        let bancho_state = Arc::new(
            BanchoGatewayState::new(
                accounts.clone(),
                sessions.clone(),
                presence.clone(),
                BanchoGatewayConfig::default(),
            )
            .with_social(social.clone()),
        );
        let lazer_state =
            LazerGatewayState::new(accounts, sessions, presence, Duration::from_secs(3600))
                .with_social(social.clone());

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
        let app = axum::Router::new()
            .merge(bancho_router(bancho_state))
            .merge(lazer_router(Arc::new(lazer_state)));
        tokio::spawn(async move {
            axum::serve(
                listener,
                app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
            )
            .with_graceful_shutdown(async move {
                let _ = shutdown_rx.await;
            })
            .await
            .unwrap();
        });
        Self {
            addr,
            social,
            storage,
            shutdown: shutdown_tx,
        }
    }

    async fn register_stable(&self, username: &str) -> User {
        let accounts = AccountService::new(
            self.storage.clone(),
            AuthRateLimit {
                capacity: 1000,
                refill_per_sec: 100.0,
            },
        );
        accounts
            .register(username, MD5_OF_PASSWORD, CredentialKind::StableMd5Hex)
            .await
            .unwrap()
    }

    async fn register_lazer(&self, username: &str) -> User {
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
            .unwrap()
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

/// A raw HTTP/1.1 response.
struct RawResponse {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl RawResponse {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    fn json(&self) -> serde_json::Value {
        serde_json::from_slice(&self.body).expect("response body is JSON")
    }

    fn packets(&self) -> Vec<ServerPacket> {
        decode_packets(&self.body, &DECODE).expect("response body decodes")
    }
}

/// Minimal deterministic HTTP/1.1 client over a raw TCP stream.
async fn request(
    addr: std::net::SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> RawResponse {
    let mut stream = TcpStream::connect(addr).await.unwrap();
    let mut head = format!(
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nContent-Length: {}\r\n",
        body.len()
    );
    for (k, v) in headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes()).await.unwrap();
    stream.write_all(body).await.unwrap();

    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await.unwrap();

    let text = String::from_utf8_lossy(&raw);
    let mut parts = text.splitn(2, "\r\n\r\n");
    let head = parts.next().unwrap_or("");
    let body_start = head.len() + 4;
    let mut lines = head.lines();
    let status: u16 = lines
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let headers: Vec<(String, String)> = lines
        .filter_map(|line| {
            line.split_once(':')
                .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
        })
        .collect();
    RawResponse {
        status,
        headers,
        body: raw[body_start.min(raw.len())..].to_vec(),
    }
}

/// A scripted stable (Bancho HTTP) test client.
struct StableClient {
    addr: std::net::SocketAddr,
    token: Option<String>,
}

impl StableClient {
    fn new(addr: std::net::SocketAddr) -> Self {
        Self { addr, token: None }
    }

    async fn login(&mut self, username: &str) -> RawResponse {
        let body = format!(
            "{username}\n{MD5_OF_PASSWORD}\nb20240101.1|0|0|aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa:bb:cccccccccccccccccccccccccccccccc:dddddddddddddddddddddddddddddddd:eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee:|0\n"
        );
        let response = request(
            self.addr,
            "POST",
            "/",
            &[("User-Agent", "osu!")],
            body.as_bytes(),
        )
        .await;
        if response.status == 200 {
            if let Some(token) = response.header("cho-token") {
                if token.len() == 43 {
                    self.token = Some(token.to_owned());
                }
            }
        }
        response
    }

    async fn poll(&self, packets: &[ClientPacket]) -> RawResponse {
        let limits = EncodeLimits::default();
        let mut body = Vec::new();
        for packet in packets {
            body.extend_from_slice(&packet.encode(&limits).unwrap());
        }
        let token = self.token.clone().unwrap_or_default();
        request(
            self.addr,
            "POST",
            "/",
            &[("User-Agent", "osu!"), ("osu-token", &token)],
            &body,
        )
        .await
    }

    async fn logout(&self) -> RawResponse {
        self.poll(&[ClientPacket::Logout { reserved: 0 }]).await
    }

    fn send_public(&self, channel: &str, text: &str) -> ClientPacket {
        ClientPacket::SendPublicMessage(WireMessage {
            sender: String::new(),
            text: text.to_owned(),
            recipient: channel.to_owned(),
            sender_id: 0,
        })
    }

    fn send_private(&self, target: &str, text: &str) -> ClientPacket {
        ClientPacket::SendPrivateMessage(WireMessage {
            sender: String::new(),
            text: text.to_owned(),
            recipient: target.to_owned(),
            sender_id: 0,
        })
    }
}

/// A scripted lazer (OAuth2 + REST) test client.
struct LazerClient {
    addr: std::net::SocketAddr,
    token: Option<String>,
}

impl LazerClient {
    fn new(addr: std::net::SocketAddr) -> Self {
        Self { addr, token: None }
    }

    async fn login(&mut self, username: &str) -> RawResponse {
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
        if response.status == 200 {
            let json = response.json();
            if let Some(token) = json.get("access_token").and_then(|t| t.as_str()) {
                self.token = Some(token.to_owned());
            }
        }
        response
    }

    async fn api(&self, method: &str, path: &str, body: Option<serde_json::Value>) -> RawResponse {
        let token = self.token.clone().unwrap_or_default();
        let auth = format!("Bearer {token}");
        let (headers, body_bytes) = match body {
            Some(json) => {
                let bytes = serde_json::to_vec(&json).unwrap();
                (
                    vec![
                        ("Authorization", auth.as_str()),
                        ("Content-Type", "application/json"),
                    ],
                    bytes,
                )
            }
            None => (vec![("Authorization", auth.as_str())], Vec::new()),
        };
        let header_refs: Vec<(&str, &str)> = headers.iter().map(|(k, v)| (*k, *v)).collect();
        request(self.addr, method, path, &header_refs, &body_bytes).await
    }
}

/// Extract the text of SendMessage packets from a poll response.
fn sent_messages(response: &RawResponse) -> Vec<(String, String, String)> {
    response
        .packets()
        .iter()
        .filter_map(|p| match p {
            ServerPacket::SendMessage(m) => {
                Some((m.sender.clone(), m.text.clone(), m.recipient.clone()))
            }
            _ => None,
        })
        .collect()
}

// --- scenarios 1 + 2: authentication ---

#[tokio::test]
async fn scenario_1_2_both_clients_authenticate() {
    let server = TestServer::start(SocialConfig::default()).await;
    server.register_stable("stable_alice").await;
    server.register_lazer("lazer_bob").await;

    // 1. Stable user authenticates.
    let mut stable = StableClient::new(server.addr);
    let response = stable.login("stable_alice").await;
    assert_eq!(response.status, 200);
    assert!(response.header("cho-token").is_some());
    assert!(response
        .packets()
        .iter()
        .any(|p| matches!(p, ServerPacket::LoginReply(LoginReply::Success(_)))));

    // 2. Lazer user authenticates.
    let mut lazer = LazerClient::new(server.addr);
    let response = lazer.login("lazer_bob").await;
    assert_eq!(response.status, 200);
    assert!(response.json().get("access_token").is_some());
}

// --- scenario 3: both join the same channel ---

#[tokio::test]
async fn scenario_3_both_clients_join_the_same_channel() {
    let server = TestServer::start(SocialConfig::default()).await;
    server.register_stable("stable_alice").await;
    let bob = server.register_lazer("lazer_bob").await;

    // Stable auto-joins #osu at login (configured auto-join channel
    // backed by the social service).
    let mut stable = StableClient::new(server.addr);
    let response = stable.login("stable_alice").await;
    let packets = response.packets();
    assert!(packets.iter().any(|p| matches!(
        p,
        ServerPacket::ChannelInfo(c) if c.name == "#osu"
    )));

    // Lazer joins #osu explicitly (PUT join, JoinChannelRequest).
    let mut lazer = LazerClient::new(server.addr);
    lazer.login("lazer_bob").await;
    let channels = lazer.api("GET", "/api/v2/chat/channels", None).await;
    assert_eq!(channels.status, 200);
    let channel_id = channels.json()[0]["channel_id"].as_u64().unwrap();
    let join = lazer
        .api(
            "PUT",
            &format!("/api/v2/chat/channels/{channel_id}/users/{}", bob.id.get()),
            None,
        )
        .await;
    assert_eq!(join.status, 200);

    // Both are members: the channel reports at least two members.
    // Response shape per ppy/osu @ 88a1332 GetChannelResponse:
    // { "channel": { ... }, "users": [ ... ] }.
    let channel = lazer
        .api("GET", &format!("/api/v2/chat/channels/{channel_id}"), None)
        .await;
    assert!(
        channel.json()["channel"]["active_user_count"]
            .as_u64()
            .unwrap()
            >= 2
    );
    assert!(channel.json()["users"].is_array());
}

// --- scenario 4: stable message reaches the lazer user ---

#[tokio::test]
async fn scenario_4_stable_message_reaches_lazer_user() {
    let server = TestServer::start(SocialConfig::default()).await;
    server.register_stable("stable_alice").await;
    let bob = server.register_lazer("lazer_bob").await;

    let mut stable = StableClient::new(server.addr);
    stable.login("stable_alice").await;
    let mut lazer = LazerClient::new(server.addr);
    lazer.login("lazer_bob").await;
    let channels = lazer.api("GET", "/api/v2/chat/channels", None).await;
    let channel_id = channels.json()[0]["channel_id"].as_u64().unwrap();
    lazer
        .api(
            "PUT",
            &format!("/api/v2/chat/channels/{channel_id}/users/{}", bob.id.get()),
            None,
        )
        .await;

    // Stable sends a public message.
    let response = stable
        .poll(&[stable.send_public("#osu", "hello from stable")])
        .await;
    assert_eq!(response.status, 200);

    // The lazer user sees it via updates (realtime outbox + history).
    let updates = lazer.api("GET", "/api/v2/chat/updates?since=0", None).await;
    assert_eq!(updates.status, 200);
    let updates_json = updates.json();
    let messages = updates_json["messages"].as_array().unwrap();
    assert!(
        messages
            .iter()
            .any(|m| m["content"].as_str() == Some("hello from stable")
                && m["sender_id"].as_i64() == Some(3)),
        "lazer updates contain the stable message: {messages:?}"
    );
}

// --- scenario 5: lazer message reaches the stable user ---

#[tokio::test]
async fn scenario_5_lazer_message_reaches_stable_user() {
    let server = TestServer::start(SocialConfig::default()).await;
    server.register_stable("stable_alice").await;
    let bob = server.register_lazer("lazer_bob").await;

    let mut stable = StableClient::new(server.addr);
    stable.login("stable_alice").await;
    let mut lazer = LazerClient::new(server.addr);
    lazer.login("lazer_bob").await;
    let channels = lazer.api("GET", "/api/v2/chat/channels", None).await;
    let channel_id = channels.json()[0]["channel_id"].as_u64().unwrap();
    lazer
        .api(
            "PUT",
            &format!("/api/v2/chat/channels/{channel_id}/users/{}", bob.id.get()),
            None,
        )
        .await;

    // Lazer posts a message (PostMessageRequest shape).
    let post = lazer
        .api(
            "POST",
            &format!("/api/v2/chat/channels/{channel_id}/messages"),
            Some(serde_json::json!({
                "message": "hello from lazer",
                "is_action": false,
                "uuid": "test-uuid-1",
            })),
        )
        .await;
    assert_eq!(post.status, 200);
    assert_eq!(post.json()["content"].as_str(), Some("hello from lazer"));

    // The stable user's next poll delivers it as a SendMessage packet
    // with the channel as recipient (bancho.py Channel.send shape).
    let response = stable.poll(&[]).await;
    let messages = sent_messages(&response);
    assert!(
        messages
            .iter()
            .any(|(sender, text, recipient)| sender == "lazer_bob"
                && text == "hello from lazer"
                && recipient == "#osu"),
        "stable poll contains the lazer message: {messages:?}"
    );
}

// --- scenario 6: friendships persist across reconnects ---

#[tokio::test]
async fn scenario_6_friendships_persist_across_reconnects() {
    let server = TestServer::start(SocialConfig::default()).await;
    let alice = server.register_stable("stable_alice").await;
    let bob = server.register_lazer("lazer_bob").await;

    // Stable adds the lazer user as a friend (FriendAdd packet).
    let mut stable = StableClient::new(server.addr);
    stable.login("stable_alice").await;
    let response = stable.poll(&[ClientPacket::FriendAdd(bob.id.get())]).await;
    assert_eq!(response.status, 200);

    // The lazer user sees the relation too (shared social graph).
    let mut lazer = LazerClient::new(server.addr);
    lazer.login("lazer_bob").await;
    let friends = lazer.api("GET", "/api/v2/friends", None).await;
    // bob has not friended alice: the relation list is bob's own.
    assert_eq!(friends.status, 200);

    // Stable logs out and back in: the friendship persists and is
    // sent in the login FriendsList packet.
    stable.logout().await;
    let mut stable2 = StableClient::new(server.addr);
    let response = stable2.login("stable_alice").await;
    let packets = response.packets();
    assert!(
        packets.iter().any(|p| matches!(
            p,
            ServerPacket::FriendsList(ids) if ids.contains(&bob.id.get())
        )),
        "friends list after reconnect contains the lazer user: {packets:?}"
    );
    let _ = alice;
}

// --- scenario 7: blocking prevents prohibited delivery ---

#[tokio::test]
async fn scenario_7_blocking_prevents_message_delivery() {
    let server = TestServer::start(SocialConfig::default()).await;
    let alice = server.register_stable("stable_alice").await;
    let bob = server.register_lazer("lazer_bob").await;
    server.register_lazer("lazer_carol").await;

    let mut stable = StableClient::new(server.addr);
    stable.login("stable_alice").await;
    let mut lazer = LazerClient::new(server.addr);
    lazer.login("lazer_bob").await;
    let mut carol = LazerClient::new(server.addr);
    carol.login("lazer_carol").await;

    // Carol joins #osu (control recipient).
    let channels = carol.api("GET", "/api/v2/chat/channels", None).await;
    let channel_id = channels.json()[0]["channel_id"].as_u64().unwrap();
    let carol_user = server
        .storage
        .find_user_by_name("lazer_carol")
        .await
        .unwrap()
        .unwrap()
        .user;
    carol
        .api(
            "PUT",
            &format!(
                "/api/v2/chat/channels/{channel_id}/users/{}",
                carol_user.id.get()
            ),
            None,
        )
        .await;

    // The lazer user blocks the stable user (BlockUserRequest shape).
    let block = lazer
        .api(
            "POST",
            &format!("/api/v2/blocks?target={}", alice.id.get()),
            None,
        )
        .await;
    assert_eq!(block.status, 200);

    // PM from the stable user to the lazer user is rejected with the
    // verified UserDmBlocked packet (100).
    let response = stable
        .poll(&[stable.send_private("lazer_bob", "you are blocked")])
        .await;
    assert!(
        response.packets().iter().any(|p| matches!(
            p,
            ServerPacket::UserDmBlocked(name) if name == "lazer_bob"
        )),
        "stable poll contains UserDmBlocked: {:?}",
        response.packets()
    );

    // Channel message from the stable user: delivered to carol but not
    // to the lazer user who blocked them (live + history filter).
    stable
        .poll(&[stable.send_public("#osu", "blocked message")])
        .await;
    let bob_updates = lazer.api("GET", "/api/v2/chat/updates?since=0", None).await;
    let bob_json = bob_updates.json();
    let bob_messages = bob_json["messages"].as_array().unwrap();
    assert!(
        !bob_messages
            .iter()
            .any(|m| m["content"].as_str() == Some("blocked message")),
        "blocked user must not see the message: {bob_messages:?}"
    );
    let carol_updates = carol.api("GET", "/api/v2/chat/updates?since=0", None).await;
    let carol_json = carol_updates.json();
    let carol_messages = carol_json["messages"].as_array().unwrap();
    assert!(
        carol_messages
            .iter()
            .any(|m| m["content"].as_str() == Some("blocked message")),
        "unrelated user still receives the message: {carol_messages:?}"
    );
    let _ = bob;
}

// --- scenario 8: muting affects the appropriate recipient ---

#[tokio::test]
async fn scenario_8_muting_affects_the_appropriate_recipient() {
    let server = TestServer::start(SocialConfig::default()).await;
    let alice = server.register_stable("stable_alice").await;
    let bob = server.register_lazer("lazer_bob").await;
    let carol = server.register_lazer("lazer_carol").await;

    let mut stable = StableClient::new(server.addr);
    stable.login("stable_alice").await;
    let mut lazer = LazerClient::new(server.addr);
    lazer.login("lazer_bob").await;
    let mut carol_client = LazerClient::new(server.addr);
    carol_client.login("lazer_carol").await;

    // Mute has no stable/lazer wire operation in v0.3.0 (documented
    // limitation); it is established through the shared service — the
    // same path an operator or future endpoint would use.
    server.social.mute(bob.id, alice.id).await.unwrap();

    // Both lazer users join #osu.
    for (client, user) in [(&lazer, &bob), (&carol_client, &carol)] {
        let channels = client.api("GET", "/api/v2/chat/channels", None).await;
        let channel_id = channels.json()[0]["channel_id"].as_u64().unwrap();
        client
            .api(
                "PUT",
                &format!("/api/v2/chat/channels/{channel_id}/users/{}", user.id.get()),
                None,
            )
            .await;
    }

    // Stable sends a channel message: the muter (bob) does not receive
    // it; carol does.
    stable
        .poll(&[stable.send_public("#osu", "muted message")])
        .await;
    let bob_updates = lazer.api("GET", "/api/v2/chat/updates?since=0", None).await;
    let bob_json = bob_updates.json();
    let bob_messages = bob_json["messages"].as_array().unwrap();
    assert!(
        !bob_messages
            .iter()
            .any(|m| m["content"].as_str() == Some("muted message")),
        "muter must not see muted messages: {bob_messages:?}"
    );
    let carol_updates = carol_client
        .api("GET", "/api/v2/chat/updates?since=0", None)
        .await;
    let carol_json = carol_updates.json();
    let carol_messages = carol_json["messages"].as_array().unwrap();
    assert!(
        carol_messages
            .iter()
            .any(|m| m["content"].as_str() == Some("muted message")),
        "other users still receive the message: {carol_messages:?}"
    );

    // Mute does not block PMs (documented semantics): bob friended
    // alice, so the PM is delivered.
    server.social.add_friend(bob.id, alice.id).await.unwrap();
    let response = stable
        .poll(&[stable.send_private("lazer_bob", "pm despite mute")])
        .await;
    assert_eq!(response.status, 200);
    let bob_updates = lazer.api("GET", "/api/v2/chat/updates?since=0", None).await;
    let bob_json = bob_updates.json();
    let bob_messages = bob_json["messages"].as_array().unwrap();
    assert!(
        bob_messages
            .iter()
            .any(|m| m["content"].as_str() == Some("pm despite mute")),
        "mute must not block PMs: {bob_messages:?}"
    );
}

// --- scenario 9: unauthorized channel access is rejected ---

#[tokio::test]
async fn scenario_9_unauthorized_channel_access_is_rejected() {
    let server = TestServer::start(SocialConfig::default()).await;
    server.register_stable("stable_alice").await;
    let bob = server.register_lazer("lazer_bob").await;

    // A private channel exists (created by an operator).
    let private = server
        .social
        .create_channel("#staff", "staff only", ChannelKind::Private, false, true)
        .await
        .unwrap();

    let mut lazer = LazerClient::new(server.addr);
    lazer.login("lazer_bob").await;

    // Lazer: join, read and write are all rejected.
    let join = lazer
        .api(
            "PUT",
            &format!(
                "/api/v2/chat/channels/{}/users/{}",
                private.id.0,
                bob.id.get()
            ),
            None,
        )
        .await;
    assert_eq!(join.status, 403);
    let read = lazer
        .api(
            "GET",
            &format!("/api/v2/chat/channels/{}/messages", private.id.0),
            None,
        )
        .await;
    assert_eq!(read.status, 403);
    let write = lazer
        .api(
            "POST",
            &format!("/api/v2/chat/channels/{}/messages", private.id.0),
            Some(serde_json::json!({"message": "intrusion"})),
        )
        .await;
    assert_eq!(write.status, 403);

    // Stable: ChannelJoin of the private channel gets no join success.
    let mut stable = StableClient::new(server.addr);
    stable.login("stable_alice").await;
    let response = stable
        .poll(&[ClientPacket::ChannelJoin("#staff".to_owned())])
        .await;
    assert!(
        !response
            .packets()
            .iter()
            .any(|p| matches!(p, ServerPacket::ChannelJoinSuccess(name) if name == "#staff")),
        "private channel join must not succeed: {:?}",
        response.packets()
    );
}

// --- scenario 10: rate limits and queue boundaries ---

#[tokio::test]
async fn scenario_10_rate_limits_are_enforced() {
    let config = SocialConfig {
        rate_capacity: 3,
        rate_refill_per_sec: 0.0,
        ..SocialConfig::default()
    };
    let server = TestServer::start(config).await;
    server.register_stable("stable_alice").await;
    let bob = server.register_lazer("lazer_bob").await;

    let mut stable = StableClient::new(server.addr);
    stable.login("stable_alice").await;
    let mut lazer = LazerClient::new(server.addr);
    lazer.login("lazer_bob").await;
    let channels = lazer.api("GET", "/api/v2/chat/channels", None).await;
    let channel_id = channels.json()[0]["channel_id"].as_u64().unwrap();
    lazer
        .api(
            "PUT",
            &format!("/api/v2/chat/channels/{channel_id}/users/{}", bob.id.get()),
            None,
        )
        .await;

    // Three messages pass, the fourth is rate-limited (429).
    for i in 0..3 {
        let response = lazer
            .api(
                "POST",
                &format!("/api/v2/chat/channels/{channel_id}/messages"),
                Some(serde_json::json!({"message": format!("msg {i}")})),
            )
            .await;
        assert_eq!(response.status, 200, "message {i} should pass");
    }
    let limited = lazer
        .api(
            "POST",
            &format!("/api/v2/chat/channels/{channel_id}/messages"),
            Some(serde_json::json!({"message": "spam"})),
        )
        .await;
    assert_eq!(limited.status, 429);
}

#[tokio::test]
async fn scenario_10_queue_boundaries_are_enforced() {
    let config = SocialConfig {
        rate_capacity: 1000,
        rate_refill_per_sec: 1000.0,
        ..SocialConfig::default()
    };
    let server = TestServer::start(config).await;
    server.register_stable("stable_alice").await;
    let bob = server.register_lazer("lazer_bob").await;

    // The stable user is online (outbox registered at login) but does
    // not poll while the lazer user floods the channel.
    let mut stable = StableClient::new(server.addr);
    stable.login("stable_alice").await;
    let mut lazer = LazerClient::new(server.addr);
    lazer.login("lazer_bob").await;
    let channels = lazer.api("GET", "/api/v2/chat/channels", None).await;
    let channel_id = channels.json()[0]["channel_id"].as_u64().unwrap();
    lazer
        .api(
            "PUT",
            &format!("/api/v2/chat/channels/{channel_id}/users/{}", bob.id.get()),
            None,
        )
        .await;

    let flood = MAX_QUEUED_EVENTS + 50;
    let mut first_id = None;
    for i in 0..flood {
        let response = lazer
            .api(
                "POST",
                &format!("/api/v2/chat/channels/{channel_id}/messages"),
                Some(serde_json::json!({"message": format!("flood {i}")})),
            )
            .await;
        assert_eq!(response.status, 200);
        if i == 0 {
            first_id = response.json()["message_id"].as_u64();
        }
    }

    // The stable user's next poll receives at most the bounded queue;
    // the oldest events were dropped (slow-consumer handling).
    let response = stable.poll(&[]).await;
    let messages = sent_messages(&response);
    assert!(
        messages.len() <= MAX_QUEUED_EVENTS,
        "bounded queue: {} <= {MAX_QUEUED_EVENTS}",
        messages.len()
    );
    assert_eq!(messages.len(), MAX_QUEUED_EVENTS);
    // The first delivered message is not the first sent one: the
    // oldest 50 were dropped.
    let first_delivered = response
        .packets()
        .iter()
        .find_map(|p| match p {
            ServerPacket::SendMessage(m) => m
                .text
                .strip_prefix("flood ")
                .and_then(|n| n.parse::<usize>().ok()),
            _ => None,
        })
        .expect("flood message present");
    assert!(
        first_delivered >= 50,
        "oldest events dropped: first delivered index {first_delivered}"
    );
    let _ = first_id;

    // History still retains the full flood for pull-based clients
    // (retention limit default 1000 > flood size), paged backwards
    // with `until` (the osu-web 50-message page clamp applies).
    let mut total = 0usize;
    let mut until: Option<u64> = None;
    loop {
        let path = match until {
            Some(u) => format!("/api/v2/chat/channels/{channel_id}/messages?limit=50&until={u}"),
            None => format!("/api/v2/chat/channels/{channel_id}/messages?limit=50"),
        };
        let page = lazer.api("GET", &path, None).await;
        assert_eq!(page.status, 200);
        let page_json = page.json();
        let messages = page_json.as_array().unwrap();
        if messages.is_empty() {
            break;
        }
        total += messages.len();
        until = messages[0]["message_id"].as_u64();
        if messages.len() < 50 {
            break;
        }
    }
    assert_eq!(total, flood, "history retains the full flood");
    let _ = UserId::new(1);
}

// --- mark-as-read endpoint (v0.4.1) ---

#[tokio::test]
async fn mark_as_read_endpoint_persists_monotonic_read_state() {
    let server = TestServer::start(SocialConfig::default()).await;
    let bob = server.register_lazer("lazer_bob").await;
    let carol = server.register_lazer("lazer_carol").await;

    let mut lazer = LazerClient::new(server.addr);
    lazer.login("lazer_bob").await;
    let channels = lazer.api("GET", "/api/v2/chat/channels", None).await;
    let channel_id = channels.json()[0]["channel_id"].as_u64().unwrap();
    lazer
        .api(
            "PUT",
            &format!("/api/v2/chat/channels/{channel_id}/users/{}", bob.id.get()),
            None,
        )
        .await;

    // Post a message so there is something to mark read.
    let posted = lazer
        .api(
            "POST",
            &format!("/api/v2/chat/channels/{channel_id}/messages"),
            Some(serde_json::json!({
                "message": "hello",
                "is_action": false,
                "uuid": "mark-read-test-uuid",
            })),
        )
        .await;
    assert_eq!(posted.status, 200, "{:?}", posted.json());
    let message_id = posted.json()["message_id"].as_u64().unwrap();

    // Unauthenticated: 401.
    let anon = LazerClient::new(server.addr);
    let response = anon
        .api(
            "PUT",
            &format!("/api/v2/chat/channels/{channel_id}/mark-as-read/{message_id}"),
            None,
        )
        .await;
    assert_eq!(response.status, 401);

    // Member: 204 No Content (osu-web ChannelsController@markAsRead).
    let response = lazer
        .api(
            "PUT",
            &format!("/api/v2/chat/channels/{channel_id}/mark-as-read/{message_id}"),
            None,
        )
        .await;
    assert_eq!(response.status, 204, "{:?}", response.json());

    // Persisted on the membership, monotonic.
    let membership = server
        .storage
        .find_membership(nagoya_social::ChannelId(channel_id), bob.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        membership.last_read_message_id,
        Some(nagoya_social::MessageId(message_id))
    );
    let older = lazer
        .api(
            "PUT",
            &format!("/api/v2/chat/channels/{channel_id}/mark-as-read/1"),
            None,
        )
        .await;
    assert_eq!(older.status, 204);
    let membership = server
        .storage
        .find_membership(nagoya_social::ChannelId(channel_id), bob.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        membership.last_read_message_id,
        Some(nagoya_social::MessageId(message_id)),
        "the marker never moves backwards"
    );

    // Non-member: 404 (osu-web UserChannel firstOrFail).
    let mut other = LazerClient::new(server.addr);
    other.login("lazer_carol").await;
    let response = other
        .api(
            "PUT",
            &format!("/api/v2/chat/channels/{channel_id}/mark-as-read/{message_id}"),
            None,
        )
        .await;
    assert_eq!(
        response.status,
        404,
        "carol is not a member: {:?}",
        response.json()
    );
    let _ = carol;
}

#[tokio::test]
async fn channel_json_exposes_shared_read_state_and_sending_marks_read() {
    let server = TestServer::start(SocialConfig::default()).await;
    let bob = server.register_lazer("lazer_read_bob").await;

    let mut lazer = LazerClient::new(server.addr);
    lazer.login("lazer_read_bob").await;
    let channels = lazer.api("GET", "/api/v2/chat/channels", None).await;
    let channel_id = channels.json()[0]["channel_id"].as_u64().unwrap();
    lazer
        .api(
            "PUT",
            &format!("/api/v2/chat/channels/{channel_id}/users/{}", bob.id.get()),
            None,
        )
        .await;

    let posted = lazer
        .api(
            "POST",
            &format!("/api/v2/chat/channels/{channel_id}/messages"),
            Some(serde_json::json!({
                "message": "sender read marker",
                "is_action": false,
                "uuid": "read-state-uuid-1",
            })),
        )
        .await;
    assert_eq!(posted.status, 200, "{:?}", posted.json());
    let message_id = posted.json()["message_id"].as_u64().unwrap();

    // osu-web contract: sending a message marks it read for the sender,
    // and channel JSON exposes the shared marker for cross-session sync.
    let detail = lazer
        .api("GET", &format!("/api/v2/chat/channels/{channel_id}"), None)
        .await;
    assert_eq!(detail.status, 200);
    let body = detail.json();
    assert_eq!(
        body["channel"]["last_message_id"].as_u64(),
        Some(message_id)
    );
    assert_eq!(body["channel"]["last_read_id"].as_u64(), Some(message_id));
    assert_eq!(
        body["channel"]["current_user_attributes"]["last_read_id"].as_u64(),
        Some(message_id)
    );

    // A persisted marker written through the shared membership storage
    // (as the stable gateway's mark-as-read endpoint does) is reflected
    // in the Lazer channel response.
    server
        .social
        .mark_channel_read(
            bob.id,
            nagoya_social::ChannelId(channel_id),
            nagoya_social::MessageId(message_id + 1),
        )
        .await
        .unwrap();
    let refreshed = lazer
        .api("GET", &format!("/api/v2/chat/channels/{channel_id}"), None)
        .await;
    assert_eq!(refreshed.status, 200);
    assert_eq!(
        refreshed.json()["channel"]["last_read_id"].as_u64(),
        Some(message_id + 1)
    );
}
