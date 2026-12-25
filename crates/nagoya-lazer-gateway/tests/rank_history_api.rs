//! Integration test for `GET /api/v2/users/{user}/rank-history/{mode}`
//! (v0.10.0). Real HTTP over in-memory storage with the shared ranking +
//! rank-history services.

use std::sync::Arc;
use std::time::Duration;

use nagoya_core::{
    AccountService, AuthRateLimit, PresenceService, RankHistoryConfig, RankHistoryService,
    RankingService, ScoreRepository, SessionService,
};
use nagoya_domain::{
    CredentialKind, PlayerStatistics, RankingCategory, RankingPartition, Ruleset, Timestamp, UserId,
};
use nagoya_lazer_gateway::{router, LazerGatewayState};
use nagoya_social::{MessageRouter, SocialConfig, SocialRepository, SocialService};
use nagoya_storage::MemoryStorage;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

struct TestServer {
    addr: std::net::SocketAddr,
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
        let ranking = Arc::new(RankingService::new(storage.clone()));
        let history = Arc::new(RankHistoryService::new(
            ranking.clone(),
            storage.clone(),
            storage.clone(),
            RankHistoryConfig {
                retention_secs: 86_400,
            },
        ));
        let state = LazerGatewayState::new(accounts, sessions, presence, Duration::from_secs(3600))
            .with_social(social)
            .with_ranking(ranking)
            .with_rank_history(history);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        tokio::spawn(async move {
            axum::serve(listener, router(Arc::new(state)))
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

    async fn register(&self, username: &str) -> UserId {
        let accounts = AccountService::new(
            self.storage.clone(),
            AuthRateLimit {
                capacity: 100,
                refill_per_sec: 10.0,
            },
        );
        accounts
            .register(username, "rank-api-password", CredentialKind::RawPassword)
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

async fn get(addr: std::net::SocketAddr, path: &str) -> (u16, serde_json::Value) {
    let mut stream = TcpStream::connect(addr).await.unwrap();
    let req = format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
    stream.write_all(req.as_bytes()).await.unwrap();
    let mut raw = Vec::new();
    let mut buffer = [0u8; 4096];
    loop {
        match stream.read(&mut buffer).await {
            Ok(0) => break,
            Ok(n) => raw.extend_from_slice(&buffer[..n]),
            Err(_) => break,
        }
    }
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .unwrap_or(raw.len());
    let head = String::from_utf8_lossy(&raw[..split]);
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse().ok())
        .unwrap_or(0);
    let body = &raw[(split + 4).min(raw.len())..];
    let json = serde_json::from_slice(body).unwrap_or(serde_json::Value::Null);
    (status, json)
}

fn stats(user_id: UserId, pp: f64, rank: u32) -> PlayerStatistics {
    PlayerStatistics {
        user_id,
        ruleset: Ruleset::Osu,
        category: RankingCategory::Vanilla,
        partition: RankingPartition::Lazer,
        play_count: 3,
        pass_count: 2,
        ranked_score: 1_000_000,
        total_score: 1_100_000,
        weighted_pp: pp,
        weighted_accuracy: 98.0,
        global_rank: Some(rank),
        updated_at: Timestamp::from_unix(1_700_000_000),
    }
}

#[tokio::test]
async fn rank_history_api_returns_collected_snapshots_and_hides_restricted_profiles() {
    let server = TestServer::start().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;

    server
        .storage
        .replace_bucket_statistics(
            Ruleset::Osu,
            RankingCategory::Vanilla,
            RankingPartition::Lazer,
            &[
                stats(alice, 150.0, 1),
                stats(bob, 100.0, 2),
                stats(carol, 250.0, 3),
            ],
        )
        .await
        .unwrap();
    server
        .storage
        .set_user_restricted(carol, true)
        .await
        .unwrap();

    let ranking = Arc::new(RankingService::new(server.storage.clone()));
    let history = RankHistoryService::new(
        ranking,
        server.storage.clone(),
        server.storage.clone(),
        RankHistoryConfig {
            retention_secs: 86_400,
        },
    );
    let t1 = Timestamp::from_unix(1_800_000_000);
    assert_eq!(history.snapshot(t1).await.unwrap(), 2);
    assert_eq!(
        history
            .snapshot(Timestamp::from_unix(1_800_000_100))
            .await
            .unwrap(),
        2
    );

    let (status, body) = get(server.addr, "/api/v2/users/alice/rank-history/osu").await;
    assert_eq!(status, 200);
    assert_eq!(body["user_id"].as_i64(), Some(i64::from(alice.get())));
    assert_eq!(body["ruleset"].as_str(), Some("osu"));
    let points = body["points"].as_array().unwrap();
    assert_eq!(points.len(), 2);
    // Chronological order, oldest first.
    assert_eq!(points[0]["recorded_at"].as_i64(), Some(t1.unix()));
    assert_eq!(points[0]["global_rank"].as_u64(), Some(1));
    assert_eq!(points[1]["recorded_at"].as_i64(), Some(t1.unix() + 100));

    // No snapshots for an unrecorded ruleset -> honest empty list.
    let (status, empty) = get(server.addr, "/api/v2/users/alice/rank-history/taiko").await;
    assert_eq!(status, 200);
    assert_eq!(empty["points"].as_array().unwrap().len(), 0);

    // Restricted profiles answer 404 (treated as nonexistent).
    let (status, _) = get(server.addr, "/api/v2/users/carol/rank-history/osu").await;
    assert_eq!(status, 404);

    // Unknown ruleset is rejected.
    let (status, _) = get(server.addr, "/api/v2/users/alice/rank-history/unknown").await;
    assert_eq!(status, 404);

    // `limit` bounds the newest points while preserving chronological order.
    let (status, limited) = get(server.addr, "/api/v2/users/alice/rank-history/osu?limit=1").await;
    assert_eq!(status, 200);
    let points = limited["points"].as_array().unwrap();
    assert_eq!(points.len(), 1);
    assert_eq!(points[0]["recorded_at"].as_i64(), Some(t1.unix() + 100));
}
