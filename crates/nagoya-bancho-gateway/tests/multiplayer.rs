//! End-to-end integration tests for stable Bancho multiplayer (v0.6.0).
//!
//! A deterministic Rust test client speaks the **actual HTTP transport**
//! against a real server: login, lobby join, match creation, joining,
//! ready states, match start, live score updates, completion, match
//! chat, host migration and disposal are verified over the wire.
//!
//! Layouts and semantics are community-verified against bancho.py @
//! `f10c03a3` (see `docs/protocol/multiplayer.md`).
//!
//! Evidence level: integration-tested with synthetic clients; no real
//! osu!stable client was executed in this environment
//! (docs/manual-verification.md).

use std::sync::Arc;
use std::time::Duration;

use nagoya_bancho_protocol::packets::{
    decode_packets, slot_status, ClientPacket, LoginReply, Message as WireMessage, ScoreFrame,
    ServerPacket, WireMatch, WireSlot, MATCH_SLOTS,
};
use nagoya_bancho_protocol::{DecodeLimits, EncodeLimits};
use nagoya_core::{AccountService, AuthRateLimit, PresenceService, SessionService};
use nagoya_domain::{CredentialKind, RoomSettings, UserId};
use nagoya_multiplayer::{MultiplayerConfig, MultiplayerRouter, MultiplayerService};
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

/// A running gateway with the shared multiplayer service attached.
struct TestServer {
    addr: std::net::SocketAddr,
    state: Arc<BanchoGatewayState>,
    multiplayer: Arc<MultiplayerService>,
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
        let multiplayer = Arc::new(MultiplayerService::new(
            storage.clone(),
            storage.clone(),
            Arc::new(MultiplayerRouter::new()),
            MultiplayerConfig::default(),
        ));
        let config = BanchoGatewayConfig {
            welcome_message: "Welcome to Nagoya test.".to_owned(),
            menu_icon_url: "https://example.invalid/icon.png".to_owned(),
            menu_onclick_url: "https://example.invalid/".to_owned(),
            ..BanchoGatewayConfig::default()
        };
        let state = Arc::new(
            BanchoGatewayState::new(accounts, sessions, presence, config)
                .with_multiplayer(multiplayer.clone()),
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
            multiplayer,
            shutdown: shutdown_tx,
        }
    }

    async fn register(&self, username: &str) -> UserId {
        self.state
            .accounts
            .register(username, MD5_OF_PASSWORD, CredentialKind::StableMd5Hex)
            .await
            .unwrap()
            .id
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
        decode_packets(&self.body, &DECODE).expect("decodable response")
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
    let status: u16 = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let headers = head
        .lines()
        .skip(1)
        .filter_map(|line| {
            line.split_once(':')
                .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
        })
        .collect();
    let body_start = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|p| p + 4)
        .unwrap_or(raw.len());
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

    async fn poll(&self, packets: &[ClientPacket]) -> Vec<ServerPacket> {
        let limits = EncodeLimits::default();
        let mut body = Vec::new();
        for packet in packets {
            body.extend_from_slice(&packet.encode(&limits).unwrap());
        }
        let token = self.token.clone().unwrap_or_default();
        let response = request(
            self.addr,
            "POST",
            "/",
            &[("User-Agent", "osu!"), ("osu-token", &token)],
            &body,
        )
        .await;
        assert_eq!(response.status, 200, "poll failed");
        response.packets()
    }
}

/// A wire match for CREATE_MATCH: named room, beatmap 75 selected.
fn create_match_payload(name: &str) -> WireMatch {
    let mut slots = [WireSlot::EMPTY; MATCH_SLOTS];
    slots[0] = WireSlot {
        status: slot_status::NOT_READY,
        team: 0,
        player_id: 0,
        mods: 0,
    };
    WireMatch {
        match_id: 0,
        in_progress: false,
        mods: 0,
        name: name.to_owned(),
        password: None,
        hide_password: false,
        map_name: String::new(),
        map_id: 75,
        map_md5: String::new(),
        slots,
        host_user_id: 0,
        mode: 0,
        win_condition: 0,
        team_type: 0,
        freemods: false,
        seed: 0,
    }
}

fn score_frame(total_score: i32, combo: u16) -> ScoreFrame {
    ScoreFrame {
        time: 1000,
        slot_id: 0,
        num300: 100,
        num100: 0,
        num50: 0,
        num_geki: 0,
        num_katu: 0,
        num_miss: 0,
        total_score,
        max_combo: combo,
        current_combo: combo,
        perfect: false,
        current_hp: 100,
        tag_byte: 0,
        score_v2: false,
        combo_portion: None,
        bonus_portion: None,
    }
}

#[tokio::test]
async fn full_match_flow_over_the_wire() {
    let server = TestServer::start().await;
    let alice_id = server.register("alice").await;
    let bob_id = server.register("bob").await;

    let mut alice = StableClient::new(server.addr);
    let mut bob = StableClient::new(server.addr);
    let login = alice.login("alice").await;
    assert!(login.packets().iter().any(
        |p| matches!(p, ServerPacket::LoginReply(LoginReply::Success(id)) if *id == alice_id.get())
    ));
    bob.login("bob").await;

    // Alice joins the lobby: no rooms yet, so no NEW_MATCH.
    let packets = alice.poll(&[ClientPacket::JoinLobby]).await;
    assert!(!packets
        .iter()
        .any(|p| matches!(p, ServerPacket::NewMatch(_))));

    // Alice creates a match.
    let packets = alice
        .poll(&[ClientPacket::CreateMatch(create_match_payload("wire room"))])
        .await;
    let join_success = packets
        .iter()
        .find_map(|p| match p {
            ServerPacket::MatchJoinSuccess(m) => Some(m),
            _ => None,
        })
        .expect("match join success");
    assert_eq!(join_success.name, "wire room");
    assert_eq!(join_success.map_id, 75);
    assert_eq!(join_success.host_user_id, alice_id.get());
    let room_id = nagoya_domain::RoomId(u64::from(join_success.match_id));

    // Bob (still in the lobby) sees the new room via NEW_MATCH on his
    // next poll (RoomCreated event delivered to lobby watchers)... he
    // never joined the lobby, so instead verify discovery via a fresh
    // lobby join.
    let packets = bob.poll(&[ClientPacket::JoinLobby]).await;
    let new_match = packets
        .iter()
        .find_map(|p| match p {
            ServerPacket::NewMatch(m) => Some(m),
            _ => None,
        })
        .expect("lobby listing contains the new room");
    assert_eq!(new_match.name, "wire room");
    // Lobby listings hide the password marker form; no password here.

    // Bob joins the match.
    let packets = bob
        .poll(&[ClientPacket::JoinMatch {
            match_id: i32::from(join_success.match_id),
            password: String::new(),
        }])
        .await;
    let joined = packets
        .iter()
        .find_map(|p| match p {
            ServerPacket::MatchJoinSuccess(m) => Some(m),
            _ => None,
        })
        .expect("bob join success");
    assert_eq!(joined.host_user_id, alice_id.get());
    // Both players visible in the slot array.
    let player_ids: Vec<i32> = joined
        .slots
        .iter()
        .filter(|s| s.has_player())
        .map(|s| s.player_id)
        .collect();
    assert_eq!(player_ids, vec![alice_id.get(), bob_id.get()]);

    // Alice receives the PlayerJoined state update on her next poll.
    let packets = alice.poll(&[]).await;
    assert!(packets
        .iter()
        .any(|p| matches!(p, ServerPacket::UpdateMatch(_))));

    // Both mark beatmap availability and ready.
    alice
        .poll(&[ClientPacket::MatchHasBeatmap, ClientPacket::MatchReady])
        .await;
    bob.poll(&[ClientPacket::MatchHasBeatmap, ClientPacket::MatchReady])
        .await;

    // Alice starts the match: MATCH_START broadcast to both.
    let packets = alice.poll(&[ClientPacket::MatchStart]).await;
    assert!(packets
        .iter()
        .any(|p| matches!(p, ServerPacket::MatchStart(_))));
    let packets = bob.poll(&[]).await;
    assert!(
        packets
            .iter()
            .any(|p| matches!(p, ServerPacket::MatchStart(_))),
        "bob must receive MATCH_START, got {packets:?}"
    );

    // Live score updates are raw-forwarded to the other player.
    alice
        .poll(&[ClientPacket::MatchScoreUpdate(score_frame(500_000, 100))])
        .await;
    let packets = bob.poll(&[]).await;
    let update = packets
        .iter()
        .find_map(|p| match p {
            ServerPacket::MatchScoreUpdate(f) => Some(f),
            _ => None,
        })
        .expect("bob receives the score update");
    assert_eq!(update.total_score, 500_000);
    assert_eq!(update.slot_id, 0, "slot byte set server-side");

    // Match chat over #multiplayer reaches the other player.
    alice
        .poll(&[ClientPacket::SendPublicMessage(WireMessage {
            sender: String::new(),
            text: "gl hf".to_owned(),
            recipient: "#multiplayer".to_owned(),
            sender_id: 0,
        })])
        .await;
    let packets = bob.poll(&[]).await;
    let chat = packets
        .iter()
        .find_map(|p| match p {
            ServerPacket::SendMessage(m) if m.recipient == "#multiplayer" => Some(m),
            _ => None,
        })
        .expect("bob receives the match chat message");
    assert_eq!(chat.text, "gl hf");
    assert_eq!(chat.sender, "alice");

    // Both complete: MATCH_COMPLETE broadcast when all are terminal.
    alice.poll(&[ClientPacket::MatchComplete]).await;
    bob.poll(&[ClientPacket::MatchComplete]).await;
    let packets = alice.poll(&[]).await;
    assert!(
        packets
            .iter()
            .any(|p| matches!(p, ServerPacket::MatchComplete)),
        "alice receives MATCH_COMPLETE, got {packets:?}"
    );

    // The result was persisted through the shared service.
    let results = server
        .multiplayer
        .room_match_results(room_id, 10)
        .await
        .unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].entries.len(), 2);
    assert_eq!(results[0].entries[0].user_id, alice_id);
    assert_eq!(results[0].entries[0].placement, 1);

    // Bob leaves; the room stays open with alice as host.
    bob.poll(&[ClientPacket::PartMatch]).await;
    let packets = alice.poll(&[]).await;
    assert!(packets
        .iter()
        .any(|p| matches!(p, ServerPacket::UpdateMatch(_))));

    // Alice leaves: the empty room is disposed and lobby watchers are
    // notified.
    alice.poll(&[ClientPacket::PartMatch]).await;
    assert_eq!(server.multiplayer.room_count(), 0);
}

#[tokio::test]
async fn score_frame_burst_relays_each_frame_distinctly() {
    let server = TestServer::start().await;
    server.register("alice").await;
    server.register("bob").await;

    let mut alice = StableClient::new(server.addr);
    let mut bob = StableClient::new(server.addr);
    alice.login("alice").await;
    bob.login("bob").await;

    let packets = alice
        .poll(&[ClientPacket::CreateMatch(create_match_payload(
            "burst room",
        ))])
        .await;
    let m = packets
        .iter()
        .find_map(|p| match p {
            ServerPacket::MatchJoinSuccess(m) => Some(m),
            _ => None,
        })
        .unwrap();
    let match_id = i32::from(m.match_id);
    bob.poll(&[ClientPacket::JoinMatch {
        match_id,
        password: String::new(),
    }])
    .await;

    alice
        .poll(&[ClientPacket::MatchHasBeatmap, ClientPacket::MatchReady])
        .await;
    bob.poll(&[ClientPacket::MatchHasBeatmap, ClientPacket::MatchReady])
        .await;
    alice.poll(&[ClientPacket::MatchStart]).await;
    bob.poll(&[]).await;

    // Two DIFFERENT score frames in ONE poll: each must be relayed
    // distinctly (previously the relay looked up the latest cached
    // frame, so both events forwarded duplicates of the last frame).
    alice
        .poll(&[
            ClientPacket::MatchScoreUpdate(score_frame(500_000, 100)),
            ClientPacket::MatchScoreUpdate(score_frame(900_000, 200)),
        ])
        .await;
    let packets = bob.poll(&[]).await;
    let frames: Vec<&ScoreFrame> = packets
        .iter()
        .filter_map(|p| match p {
            ServerPacket::MatchScoreUpdate(f) => Some(f),
            _ => None,
        })
        .collect();
    assert_eq!(frames.len(), 2, "both frames relayed, got {packets:?}");
    assert_eq!(frames[0].total_score, 500_000);
    assert_eq!(frames[0].max_combo, 100);
    assert_eq!(frames[1].total_score, 900_000);
    assert_eq!(frames[1].max_combo, 200);
    assert!(
        frames.iter().all(|f| f.slot_id == 0),
        "slot byte set server-side"
    );
}

#[tokio::test]
async fn host_migration_and_dispose_over_the_wire() {
    let server = TestServer::start().await;
    let alice_id = server.register("alice").await;
    let bob_id = server.register("bob").await;

    let mut alice = StableClient::new(server.addr);
    let mut bob = StableClient::new(server.addr);
    alice.login("alice").await;
    bob.login("bob").await;

    let packets = alice
        .poll(&[ClientPacket::CreateMatch(create_match_payload("mig room"))])
        .await;
    let m = packets
        .iter()
        .find_map(|p| match p {
            ServerPacket::MatchJoinSuccess(m) => Some(m),
            _ => None,
        })
        .unwrap();
    let match_id = i32::from(m.match_id);

    bob.poll(&[ClientPacket::JoinMatch {
        match_id,
        password: String::new(),
    }])
    .await;

    // Alice (host) leaves: host migrates to bob, who receives
    // MATCH_TRANSFER_HOST.
    alice.poll(&[ClientPacket::PartMatch]).await;
    let packets = bob.poll(&[]).await;
    assert!(
        packets
            .iter()
            .any(|p| matches!(p, ServerPacket::MatchTransferHost)),
        "bob receives MATCH_TRANSFER_HOST, got {packets:?}"
    );
    // Ordering contract (docs/research/multiplayer/stable/host-migration.md):
    // the new host receives the transfer packet (S50) BEFORE the next
    // updated match snapshot (S26).
    let transfer_pos = packets
        .iter()
        .position(|p| matches!(p, ServerPacket::MatchTransferHost))
        .expect("transfer packet present");
    let first_update_pos = packets
        .iter()
        .position(|p| matches!(p, ServerPacket::UpdateMatch(_)))
        .expect("state update present");
    assert!(
        transfer_pos < first_update_pos,
        "MATCH_TRANSFER_HOST (S50) must precede the next UPDATE_MATCH (S26), got {packets:?}"
    );
    let room_id = nagoya_domain::RoomId(match_id as u64);
    let room = server
        .multiplayer
        .get_full_room(bob_id, room_id)
        .await
        .unwrap();
    assert_eq!(room.host, bob_id);
    let _ = alice_id;

    // Bob (now host) leaves: the empty room is disposed.
    bob.poll(&[ClientPacket::PartMatch]).await;
    assert_eq!(server.multiplayer.room_count(), 0);
}

#[tokio::test]
async fn no_map_status_byte_over_the_wire() {
    let server = TestServer::start().await;
    server.register("alice").await;
    let bob_id = server.register("bob").await;

    let mut alice = StableClient::new(server.addr);
    let mut bob = StableClient::new(server.addr);
    alice.login("alice").await;
    bob.login("bob").await;

    let packets = alice
        .poll(&[ClientPacket::CreateMatch(create_match_payload(
            "nomap room",
        ))])
        .await;
    let m = packets
        .iter()
        .find_map(|p| match p {
            ServerPacket::MatchJoinSuccess(m) => Some(m),
            _ => None,
        })
        .unwrap();
    let match_id = i32::from(m.match_id);
    bob.poll(&[ClientPacket::JoinMatch {
        match_id,
        password: String::new(),
    }])
    .await;

    // Bob reports having no beatmap (C54) while idle: research
    // (docs/research/multiplayer/stable/player-slots.md) expects the
    // no-map status byte 16, not not-ready 4.
    bob.poll(&[ClientPacket::MatchNoBeatmap]).await;
    let packets = alice.poll(&[]).await;
    let update = packets
        .iter()
        .find_map(|p| match p {
            ServerPacket::UpdateMatch(m) => Some(m),
            _ => None,
        })
        .expect("alice receives the state update");
    assert_eq!(
        update.slots[1].status,
        slot_status::NO_MAP,
        "C54 while idle must serialize the no-map status byte 16"
    );
    assert_eq!(update.slots[1].player_id, bob_id.get());

    // Bob reports having the beatmap (C59): back to not-ready 4.
    bob.poll(&[ClientPacket::MatchHasBeatmap]).await;
    let packets = alice.poll(&[]).await;
    let update = packets
        .iter()
        .find_map(|p| match p {
            ServerPacket::UpdateMatch(m) => Some(m),
            _ => None,
        })
        .expect("alice receives the state update");
    assert_eq!(update.slots[1].status, slot_status::NOT_READY);
}

#[tokio::test]
async fn wrong_password_and_join_fail_over_the_wire() {
    let server = TestServer::start().await;
    server.register("alice").await;
    server.register("bob").await;

    let mut alice = StableClient::new(server.addr);
    let mut bob = StableClient::new(server.addr);
    alice.login("alice").await;
    bob.login("bob").await;

    // Create a password-protected room directly through the service.
    let mut settings = RoomSettings::new("private wire".to_owned());
    settings.password = Some("secret".to_owned());
    let room = server
        .multiplayer
        .create_room(
            UserId::new(3).unwrap(),
            settings,
            nagoya_domain::Timestamp::now(),
        )
        .await
        .unwrap();

    // Wrong password: MATCH_JOIN_FAIL.
    let packets = bob
        .poll(&[ClientPacket::JoinMatch {
            match_id: room.id.0 as i32,
            password: "wrong".to_owned(),
        }])
        .await;
    assert!(packets
        .iter()
        .any(|p| matches!(p, ServerPacket::MatchJoinFail)));

    // Correct password: join success.
    let packets = bob
        .poll(&[ClientPacket::JoinMatch {
            match_id: room.id.0 as i32,
            password: "secret".to_owned(),
        }])
        .await;
    assert!(packets
        .iter()
        .any(|p| matches!(p, ServerPacket::MatchJoinSuccess(_))));
}

#[tokio::test]
async fn private_room_invite_carries_the_password_over_the_wire() {
    let server = TestServer::start().await;
    let alice_id = server.register("alice").await;
    let bob_id = server.register("bob").await;

    let mut alice = StableClient::new(server.addr);
    let mut bob = StableClient::new(server.addr);
    alice.login("alice").await;
    bob.login("bob").await;

    // Alice creates a password-protected room through the service.
    let mut settings = RoomSettings::new("private invite".to_owned());
    settings.password = Some("secret".to_owned());
    let room = server
        .multiplayer
        .create_room(alice_id, settings, nagoya_domain::Timestamp::now())
        .await
        .unwrap();

    // Alice invites bob (online): the invite link must carry the
    // password so bob can join directly (previously it was built from
    // the invitee's view, which is rejected for private rooms, and
    // the password was dropped).
    server
        .multiplayer
        .invite_player(alice_id, room.id, bob_id, nagoya_domain::Timestamp::now())
        .await
        .unwrap();
    let packets = bob.poll(&[]).await;
    let invite = packets
        .iter()
        .find_map(|p| match p {
            ServerPacket::MatchInvite(m) => Some(m),
            _ => None,
        })
        .expect("bob receives the invite");
    assert!(
        invite
            .text
            .contains(&format!("osump://{}/secret", room.id.0)),
        "invite link carries the password, got {:?}",
        invite.text
    );
}

#[tokio::test]
async fn unauthorized_host_operations_are_rejected_over_the_wire() {
    let server = TestServer::start().await;
    server.register("alice").await;
    server.register("bob").await;

    let mut alice = StableClient::new(server.addr);
    let mut bob = StableClient::new(server.addr);
    alice.login("alice").await;
    bob.login("bob").await;

    let packets = alice
        .poll(&[ClientPacket::CreateMatch(create_match_payload("auth room"))])
        .await;
    let m = packets
        .iter()
        .find_map(|p| match p {
            ServerPacket::MatchJoinSuccess(m) => Some(m),
            _ => None,
        })
        .unwrap();
    bob.poll(&[ClientPacket::JoinMatch {
        match_id: i32::from(m.match_id),
        password: String::new(),
    }])
    .await;

    // Bob (not host) tries to start the match: rejected with a
    // notification, and no MATCH_START is broadcast.
    let packets = bob.poll(&[ClientPacket::MatchStart]).await;
    assert!(
        packets
            .iter()
            .any(|p| matches!(p, ServerPacket::Notification(_))),
        "non-host start produces a notification, got {packets:?}"
    );
    assert!(!packets
        .iter()
        .any(|p| matches!(p, ServerPacket::MatchStart(_))));
    let packets = alice.poll(&[]).await;
    assert!(!packets
        .iter()
        .any(|p| matches!(p, ServerPacket::MatchStart(_))));
}
