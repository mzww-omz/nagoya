//! Regression test: persisted sessions recover presence/chat delivery
//! after a gateway restart (in-memory presence/router are process-local;
//! sessions persist in storage). Actual-client evidence: macOS Stable
//! server-restart recovery (v0.4.2).

use std::sync::Arc;
use std::time::Duration;

use nagoya_bancho_gateway::{router, BanchoGatewayConfig, BanchoGatewayState};
use nagoya_bancho_protocol::packets::{decode_packets, ClientPacket, ServerPacket};
use nagoya_bancho_protocol::{DecodeLimits, EncodeLimits};
use nagoya_core::{AccountService, AuthRateLimit, PresenceService, SessionService};
use nagoya_domain::CredentialKind;
use nagoya_social::{ChannelKind, MessageRouter, SocialConfig, SocialService};
use nagoya_storage::MemoryStorage;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const MD5_OF_PASSWORD: &str = "5f4dcc3b5aa765d61d8327deb882cf99";
const DECODE: DecodeLimits = DecodeLimits {
    max_packet_size: 64 * 1024,
    max_string_size: 4 * 1024,
    max_list_len: 4 * 1024,
    max_packets_per_buffer: 4 * 1024,
};

struct Gateway {
    addr: std::net::SocketAddr,
    state: Arc<BanchoGatewayState>,
    shutdown: Option<tokio::sync::oneshot::Sender<()>>,
}

impl Gateway {
    async fn start(storage: Arc<MemoryStorage>, social: Arc<SocialService>) -> Self {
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
        let state = Arc::new(
            BanchoGatewayState::new(
                accounts,
                sessions,
                presence,
                BanchoGatewayConfig {
                    channels: vec![nagoya_domain::Channel::new(
                        "#osu",
                        "The default channel.",
                        true,
                    )
                    .expect("valid channel")],
                    ..BanchoGatewayConfig::default()
                },
            )
            .with_social(social),
        );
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
            shutdown: Some(shutdown_tx),
        }
    }

    fn stop(&mut self) {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(());
        }
    }

    async fn login(&self, username: &str) -> String {
        let body = format!(
            "{username}\n{MD5_OF_PASSWORD}\nb20261118.1|0|0|aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa:bb:cccccccccccccccccccccccccccccccc:dddddddddddddddddddddddddddddddd:eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee:|0\n"
        );
        let raw = post(self.addr, &[("User-Agent", "osu!")], body.as_bytes()).await;
        let text = String::from_utf8_lossy(&raw);
        let head = text.split("\r\n\r\n").next().unwrap_or("");
        assert!(head.starts_with("HTTP/1.1 200"), "login status: {head}");
        head.lines()
            .find_map(|l| l.strip_prefix("cho-token: "))
            .expect("cho-token")
            .trim()
            .to_owned()
    }

    async fn poll(&self, token: &str, packets: &[ClientPacket]) -> Vec<ServerPacket> {
        let limits = EncodeLimits::default();
        let mut body = Vec::new();
        for packet in packets {
            body.extend_from_slice(&packet.encode(&limits).unwrap());
        }
        let raw = post(
            self.addr,
            &[("User-Agent", "osu!"), ("osu-token", token)],
            &body,
        )
        .await;
        let split = raw
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .expect("response header terminator");
        let head = String::from_utf8_lossy(&raw[..split]);
        assert!(head.starts_with("HTTP/1.1 200"), "poll failed: {head}");
        decode_packets(&raw[split + 4..], &DECODE).unwrap_or_default()
    }
}

async fn post(addr: std::net::SocketAddr, headers: &[(&str, &str)], body: &[u8]) -> Vec<u8> {
    let mut stream = TcpStream::connect(addr).await.unwrap();
    let mut request = format!(
        "POST / HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nContent-Length: {}\r\n",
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
    raw
}

#[tokio::test]
async fn persisted_session_recovers_presence_status_and_chat_after_restart() {
    let storage = Arc::new(MemoryStorage::new());
    let social_a = Arc::new(SocialService::new(
        storage.clone(),
        storage.clone(),
        Arc::new(MessageRouter::new()),
        SocialConfig::default(),
    ));
    // Provision accounts and a persistent public channel.
    let accounts = AccountService::new(storage.clone(), AuthRateLimit::default());
    let alice = accounts
        .register("alice", MD5_OF_PASSWORD, CredentialKind::StableMd5Hex)
        .await
        .unwrap();
    accounts
        .register("bob", MD5_OF_PASSWORD, CredentialKind::StableMd5Hex)
        .await
        .unwrap();
    social_a
        .create_channel(
            "#osu",
            "The default channel.",
            ChannelKind::Public,
            false,
            true,
        )
        .await
        .unwrap();

    let mut first = Gateway::start(storage.clone(), social_a).await;
    let alice_token = first.login("alice").await;
    let bob_token = first.login("bob").await;
    // Login auto-joins both clients to #osu.
    first.poll(&alice_token, &[]).await;
    first.poll(&bob_token, &[]).await;
    assert!(first.state.presence.get(alice.id).is_some());
    first.stop();
    tokio::time::sleep(Duration::from_millis(100)).await;

    // Restart: new process-local presence/router/social instances over the
    // same persisted storage and session tokens.
    let social_b = Arc::new(SocialService::new(
        storage.clone(),
        storage.clone(),
        Arc::new(MessageRouter::new()),
        SocialConfig::default(),
    ));
    let second = Gateway::start(storage, social_b).await;
    assert!(second.state.presence.get(alice.id).is_none());

    // The persisted token still resolves; polling restores presence.
    let pongs = second.poll(&alice_token, &[ClientPacket::Ping]).await;
    assert!(pongs.contains(&ServerPacket::Pong));
    let restored = second
        .state
        .presence
        .get(alice.id)
        .expect("alice presence restored after restart");
    assert_eq!(restored.username.as_str(), "alice");
    second.poll(&bob_token, &[ClientPacket::Ping]).await;

    // Status updates now broadcast again.
    let change = ClientPacket::ChangeAction(nagoya_bancho_protocol::packets::ChangeAction {
        action: 2,
        info_text: "restored play".to_owned(),
        map_md5: "deadbeef".to_owned(),
        mods: 0,
        mode: 0,
        map_id: 91011,
    });
    let own = second.poll(&alice_token, &[change]).await;
    assert!(
        own.iter().any(|p| matches!(
            p,
            ServerPacket::UserStats(s) if s.user_id == alice.id.get() && s.action == 2
        )),
        "own response: {own:?}"
    );
    let observed = second.poll(&bob_token, &[]).await;
    assert!(observed.iter().any(|p| matches!(
        p,
        ServerPacket::UserStats(s) if s.user_id == alice.id.get() && s.info_text == "restored play"
    )));

    // Chat delivery through the restored social router registration works.
    let message = ClientPacket::SendPublicMessage(nagoya_bancho_protocol::packets::Message {
        sender: String::new(),
        text: "after restart hello".to_owned(),
        recipient: "#osu".to_owned(),
        sender_id: 0,
    });
    second.poll(&bob_token, &[message]).await;
    let received = second.poll(&alice_token, &[]).await;
    assert!(
        received.iter().any(|p| matches!(
            p,
            ServerPacket::SendMessage(m)
                if m.recipient == "#osu" && m.text == "after restart hello"
        )),
        "alice should receive chat after restart: {received:?}"
    );
}
