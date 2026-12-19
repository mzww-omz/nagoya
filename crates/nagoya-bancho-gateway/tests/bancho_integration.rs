//! End-to-end integration tests for the Bancho gateway.
//!
//! A deterministic Rust test client speaks the **actual HTTP transport**
//! against a real server bound to an ephemeral localhost port: login,
//! polling, presence broadcast, stats requests and logout are verified
//! over the wire, not through internal function calls.
//!
//! Evidence level: integration-tested with a synthetic client
//! (docs/compatibility.md). No real osu! client was used.

use std::sync::Arc;
use std::time::Duration;

use nagoya_bancho_protocol::packets::{
    decode_packets, ChangeAction, ClientPacket, LoginReply, ServerPacket,
};
use nagoya_bancho_protocol::{DecodeLimits, EncodeLimits};
use nagoya_core::{AccountService, AuthRateLimit, PresenceService, SessionService};
use nagoya_domain::CredentialKind;
use nagoya_storage::MemoryStorage;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use nagoya_bancho_gateway::{router, BanchoGatewayConfig, BanchoGatewayState};

const MD5_OF_PASSWORD: &str = "5f4dcc3b5aa765d61d8327deb882cf99";
const DECODE: DecodeLimits = DecodeLimits {
    max_packet_size: 64 * 1024,
    max_string_size: 4 * 1024,
    max_list_len: 4 * 1024,
    max_packets_per_buffer: 4 * 1024,
};

/// A running gateway on an ephemeral localhost port.
struct TestServer {
    addr: std::net::SocketAddr,
    state: Arc<BanchoGatewayState>,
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
        let config = BanchoGatewayConfig {
            welcome_message: "Welcome to Nagoya test.".to_owned(),
            menu_icon_url: "https://example.invalid/icon.png".to_owned(),
            menu_onclick_url: "https://example.invalid/".to_owned(),
            ..BanchoGatewayConfig::default()
        };
        let state = Arc::new(BanchoGatewayState::new(
            accounts, sessions, presence, config,
        ));

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
        let app = router(state.clone());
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
            state,
            shutdown: shutdown_tx,
        }
    }

    async fn register(&self, username: &str) -> nagoya_domain::User {
        self.state
            .accounts
            .register(username, MD5_OF_PASSWORD, CredentialKind::StableMd5Hex)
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

    fn packets(&self) -> Vec<ServerPacket> {
        decode_packets(&self.body, &DECODE).expect("response body decodes")
    }
}

/// Minimal deterministic HTTP/1.1 client over a raw TCP stream.
async fn post(addr: std::net::SocketAddr, headers: &[(&str, &str)], body: &[u8]) -> RawResponse {
    let mut stream = TcpStream::connect(addr).await.unwrap();
    let mut request = format!(
        "POST / HTTP/1.1\r\nHost: {}\r\nConnection: close\r\nContent-Length: {}\r\n",
        addr,
        body.len()
    );
    for (k, v) in headers {
        request.push_str(&format!("{k}: {v}\r\n"));
    }
    request.push_str("\r\n");
    stream.write_all(request.as_bytes()).await.unwrap();
    stream.write_all(body).await.unwrap();

    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await.unwrap();

    // Parse status line + headers + body (identity encoding; the server
    // always sets Content-Length for our Vec<u8> bodies).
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

/// A scripted Bancho test client.
struct TestClient {
    addr: std::net::SocketAddr,
    token: Option<String>,
}

impl TestClient {
    fn new(addr: std::net::SocketAddr) -> Self {
        Self { addr, token: None }
    }

    fn login_body(username: &str, password_md5: &str) -> Vec<u8> {
        format!(
            "{username}\n{password_md5}\nb20240101.1|0|0|aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa:bb:cccccccccccccccccccccccccccccccc:dddddddddddddddddddddddddddddddd:eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee:|0\n"
        )
        .into_bytes()
    }

    async fn login(&mut self, username: &str, password_md5: &str) -> RawResponse {
        let response = post(
            self.addr,
            &[("User-Agent", "osu!")],
            &Self::login_body(username, password_md5),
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
        let mut headers = vec![("User-Agent", "osu!")];
        let token = self.token.clone().unwrap_or_default();
        headers.push(("osu-token", Box::leak(token.into_boxed_str())));
        post(self.addr, &headers, &body).await
    }
}

#[tokio::test]
async fn login_success_returns_verified_packet_sequence() {
    let server = TestServer::start().await;
    let user = server.register("alice").await;

    let mut client = TestClient::new(server.addr);
    let response = client.login("alice", MD5_OF_PASSWORD).await;

    assert_eq!(response.status, 200);
    let token = response.header("cho-token").expect("cho-token header");
    assert_eq!(token.len(), 43, "session token is 43 base64url chars");

    let packets = response.packets();
    // Verified sequence (docs/protocol/login.md §3).
    assert!(matches!(
        packets.first(),
        Some(ServerPacket::ProtocolVersion(19))
    ));
    assert!(matches!(
        packets.get(1),
        Some(ServerPacket::LoginReply(LoginReply::Success(id))) if *id == user.id.get()
    ));
    assert!(matches!(packets.get(2), Some(ServerPacket::Privileges(_))));
    assert!(matches!(
        packets.get(3),
        Some(ServerPacket::Notification(text)) if text == "Welcome to Nagoya test."
    ));
    // Channel info block followed by ChannelInfoEnd.
    let info_end = packets
        .iter()
        .position(|p| matches!(p, ServerPacket::ChannelInfoEnd))
        .expect("channel info end");
    assert!(info_end >= 5, "at least one channel info precedes the end");
    assert!(packets[..info_end]
        .iter()
        .skip(4)
        .all(|p| matches!(p, ServerPacket::ChannelInfo(_))));
    assert!(packets
        .iter()
        .any(|p| matches!(p, ServerPacket::MainMenuIcon { .. })));
    assert!(packets
        .iter()
        .any(|p| matches!(p, ServerPacket::FriendsList(ids) if ids.is_empty())));
    assert!(packets
        .iter()
        .any(|p| matches!(p, ServerPacket::SilenceEnd(0))));
    // Own presence and stats are included.
    assert!(packets.iter().any(|p| matches!(
        p,
        ServerPacket::UserPresence(p) if p.user_id == user.id.get() && p.username == "alice"
    )));
    assert!(packets.iter().any(|p| matches!(
        p,
        ServerPacket::UserStats(s) if s.user_id == user.id.get()
    )));
}

#[tokio::test]
async fn login_with_wrong_password_fails_with_minus_one() {
    let server = TestServer::start().await;
    server.register("alice").await;

    let mut client = TestClient::new(server.addr);
    let response = client
        .login("alice", "00000000000000000000000000000000")
        .await;
    assert_eq!(response.status, 200);
    assert_eq!(response.header("cho-token"), Some("incorrect-credentials"));
    let packets = response.packets();
    assert!(packets.iter().any(|p| matches!(
        p,
        ServerPacket::LoginReply(LoginReply::Failure(
            nagoya_bancho_protocol::packets::LoginFailureReason::AuthenticationFailed
        ))
    )));
    assert!(packets
        .iter()
        .any(|p| matches!(p, ServerPacket::Notification(_))));
}

#[tokio::test]
async fn login_with_malformed_body_fails() {
    let server = TestServer::start().await;
    let response = post(
        server.addr,
        &[("User-Agent", "osu!")],
        b"garbage body without structure",
    )
    .await;
    assert_eq!(response.status, 200);
    assert_eq!(response.header("cho-token"), Some("invalid-request"));
    assert!(response
        .packets()
        .iter()
        .any(|p| matches!(p, ServerPacket::LoginReply(LoginReply::Failure(_)))));
}

#[tokio::test]
async fn missing_user_agent_is_rejected() {
    let server = TestServer::start().await;
    let response = post(server.addr, &[], b"").await;
    assert_eq!(response.status, 400);
}

#[tokio::test]
async fn ping_is_answered_with_pong() {
    let server = TestServer::start().await;
    server.register("alice").await;
    let mut client = TestClient::new(server.addr);
    client.login("alice", MD5_OF_PASSWORD).await;

    let response = client.poll(&[ClientPacket::Ping]).await;
    assert_eq!(response.status, 200);
    assert_eq!(response.packets(), vec![ServerPacket::Pong]);
}

#[tokio::test]
async fn unknown_token_gets_restart_sequence() {
    let server = TestServer::start().await;
    let client = TestClient {
        addr: server.addr,
        token: Some("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA".to_owned()),
    };
    let response = client.poll(&[ClientPacket::Ping]).await;
    assert_eq!(response.status, 200);
    let packets = response.packets();
    assert!(matches!(
        packets.first(),
        Some(ServerPacket::Notification(text)) if text == "Server has restarted."
    ));
    assert!(matches!(
        packets.get(1),
        Some(ServerPacket::Restart {
            ms_until_reconnect: 0
        })
    ));
}

#[tokio::test]
async fn malformed_packet_body_is_rejected_with_400() {
    let server = TestServer::start().await;
    server.register("alice").await;
    let mut client = TestClient::new(server.addr);
    client.login("alice", MD5_OF_PASSWORD).await;

    // Truncated frame: header announces 4 payload bytes, body has 1.
    let body = [0x04, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0xFF];
    let token = client.token.clone().unwrap();
    let response = post(
        server.addr,
        &[("User-Agent", "osu!"), ("osu-token", &token)],
        &body,
    )
    .await;
    assert_eq!(response.status, 400);
}

#[tokio::test]
async fn status_update_broadcasts_to_other_online_users() {
    let server = TestServer::start().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;

    let mut client_a = TestClient::new(server.addr);
    let mut client_b = TestClient::new(server.addr);
    client_a.login("alice", MD5_OF_PASSWORD).await;
    client_b.login("bob", MD5_OF_PASSWORD).await;

    // Bob's login response already contains Alice's presence (login
    // exchanges presence both ways).
    // Drain anything pending, then Alice changes status.
    client_b.poll(&[]).await;

    let change = ClientPacket::ChangeAction(ChangeAction {
        action: 2, // Playing
        info_text: "playing a map".to_owned(),
        map_md5: "deadbeef".to_owned(),
        mods: 8,
        mode: 0,
        map_id: 75,
    });
    let response_a = client_a.poll(&[change]).await;
    // The actor receives their own updated stats (reference behavior).
    assert!(response_a.packets().iter().any(|p| matches!(
        p,
        ServerPacket::UserStats(s) if s.user_id == alice.id.get() && s.action == 2
    )));

    // Bob's next poll carries the broadcast stats update for Alice.
    let response_b = client_b.poll(&[]).await;
    let packets_b = response_b.packets();
    assert!(
        packets_b.iter().any(|p| matches!(
            p,
            ServerPacket::UserStats(s)
                if s.user_id == alice.id.get()
                    && s.action == 2
                    && s.info_text == "playing a map"
                    && s.map_id == 75
        )),
        "bob received alice's stats update: {packets_b:?}"
    );

    // Bob can also explicitly request Alice's stats.
    let response_b2 = client_b
        .poll(&[ClientPacket::UserStatsRequest(vec![alice.id.get()])])
        .await;
    assert!(response_b2.packets().iter().any(|p| matches!(
        p,
        ServerPacket::UserStats(s) if s.user_id == alice.id.get()
    )));

    // And request presence.
    let response_b3 = client_b
        .poll(&[ClientPacket::UserPresenceRequest(vec![alice.id.get()])])
        .await;
    assert!(response_b3.packets().iter().any(|p| matches!(
        p,
        ServerPacket::UserPresence(pr) if pr.user_id == alice.id.get()
    )));

    // Bob sees Alice's join/leave events: Alice logs out.
    let response_a2 = client_a.poll(&[ClientPacket::Logout { reserved: 0 }]).await;
    assert_eq!(response_a2.status, 200);

    let response_b4 = client_b.poll(&[]).await;
    assert!(response_b4.packets().iter().any(|p| matches!(
        p,
        ServerPacket::UserLogout { user_id, .. } if *user_id == alice.id.get()
    )));

    // Alice's token no longer resolves.
    let response_a3 = client_a.poll(&[ClientPacket::Ping]).await;
    assert!(response_a3
        .packets()
        .iter()
        .any(|p| matches!(p, ServerPacket::Restart { .. })));

    // Bob is still fully functional.
    let response_b5 = client_b.poll(&[ClientPacket::Ping]).await;
    assert_eq!(response_b5.packets(), vec![ServerPacket::Pong]);
    let _ = bob;
}

#[tokio::test]
async fn multiple_packets_in_one_request_are_processed_in_order() {
    let server = TestServer::start().await;
    server.register("alice").await;
    let mut client = TestClient::new(server.addr);
    client.login("alice", MD5_OF_PASSWORD).await;

    let response = client
        .poll(&[
            ClientPacket::Ping,
            ClientPacket::Ping,
            ClientPacket::RequestStatusUpdate,
        ])
        .await;
    let packets = response.packets();
    assert!(matches!(packets.first(), Some(ServerPacket::Pong)));
    assert!(matches!(packets.get(1), Some(ServerPacket::Pong)));
    assert!(packets
        .iter()
        .any(|p| matches!(p, ServerPacket::UserStats(_))));
}

#[tokio::test]
async fn relax_mods_are_reflected_in_stats_mode_byte() {
    let server = TestServer::start().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let mut client_a = TestClient::new(server.addr);
    let mut client_b = TestClient::new(server.addr);
    client_a.login("alice", MD5_OF_PASSWORD).await;
    client_b.login("bob", MD5_OF_PASSWORD).await;
    client_b.poll(&[]).await;

    // Relax mod bit (1 << 7) with vanilla mode 0.
    let change = ClientPacket::ChangeAction(ChangeAction {
        action: 2,
        info_text: String::new(),
        map_md5: String::new(),
        mods: 1 << 7,
        mode: 0,
        map_id: 0,
    });
    client_a.poll(&[change]).await;

    let response_b = client_b.poll(&[]).await;
    // rx!osu encodes as mode byte 4 in stats/presence packets
    // (community convention, docs/protocol/session.md §4).
    assert!(response_b.packets().iter().any(|p| matches!(
        p,
        ServerPacket::UserStats(s) if s.user_id == alice.id.get() && s.mode == 4
    )));
    let _ = bob;
}
