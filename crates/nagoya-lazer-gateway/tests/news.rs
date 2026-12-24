//! Integration tests for the v0.8.0 news endpoints:
//! `GET /api/v2/news` and `GET /api/v2/news/{id}`.
//!
//! Contract evidence (primary): ppy/osu @ `88a1332`
//! `GetNewsRequest`/`GetNewsResponse`/`APINewsPost` and ppy/osu-web @
//! `110e9d0` `NewsController`/`NewsPostTransformer`. Evidence level:
//! integration-tested with a synthetic client over real HTTP; no
//! actual client was used.

use std::sync::Arc;
use std::time::Duration;

use nagoya_core::{
    AccountService, AuthRateLimit, NewNewsPost, NewsService, PresenceService, SessionService,
};
use nagoya_domain::{CredentialKind, Timestamp};
use nagoya_lazer_gateway::{router, LazerGatewayState};
use nagoya_storage::MemoryStorage;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

struct TestServer {
    addr: std::net::SocketAddr,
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
    /// Start with the news service attached and `posts` published by
    /// the first registered user.
    async fn start_with_news(posts: Vec<(&str, &str, i64)>) -> Self {
        let storage = Arc::new(MemoryStorage::new());
        let accounts = Arc::new(AccountService::new(
            storage.clone(),
            AuthRateLimit {
                capacity: 1000,
                refill_per_sec: 100.0,
            },
        ));
        let author = accounts
            .register(
                "announcer",
                "announcer-password",
                CredentialKind::RawPassword,
            )
            .await
            .unwrap();
        let sessions = Arc::new(SessionService::new(
            storage.clone(),
            Duration::from_secs(3600),
        ));
        let presence = Arc::new(PresenceService::new());
        let news = Arc::new(NewsService::new(storage.clone(), storage.clone()));
        for (title, body, published_unix) in posts {
            news.publish(NewNewsPost {
                slug: nagoya_core::slugify(title),
                title: title.to_owned(),
                body: body.to_owned(),
                author_id: author.id,
                published_at: Timestamp::from_unix(published_unix),
            })
            .await
            .unwrap();
        }
        let state = LazerGatewayState::new(accounts, sessions, presence, Duration::from_secs(3600))
            .with_news(news);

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
        Self { addr, shutdown: tx }
    }

    async fn start_without_news() -> Self {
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
        let state = LazerGatewayState::new(accounts, sessions, presence, Duration::from_secs(3600));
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
        Self { addr, shutdown: tx }
    }

    async fn get(&self, path: &str) -> RawResponse {
        request(self.addr, "GET", path).await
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

async fn request(addr: std::net::SocketAddr, method: &str, path: &str) -> RawResponse {
    let mut stream = TcpStream::connect(addr).await.unwrap();
    let req = format!("{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
    stream.write_all(req.as_bytes()).await.unwrap();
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

/// 2026-01-15T12:00:00Z and 2025-06-01T00:00:00Z.
const POST_A_TS: i64 = 1_768_478_400;
const POST_B_TS: i64 = 1_748_736_000;

#[tokio::test]
async fn news_listing_serves_real_posts_with_client_contract_shape() {
    let server = TestServer::start_with_news(vec![
        ("First Post", "hello world body", POST_B_TS),
        ("Second Post", "newer body text", POST_A_TS),
    ])
    .await;

    let response = server.get("/api/v2/news").await;
    assert_eq!(response.status, 200);
    let json = response.json();

    // Newest first.
    let posts = json["news_posts"].as_array().expect("news_posts array");
    assert_eq!(posts.len(), 2);
    assert_eq!(posts[0]["title"].as_str(), Some("Second Post"));
    assert_eq!(posts[1]["title"].as_str(), Some("First Post"));

    // APINewsPost field subset (ppy/osu @ 88a1332).
    let first = &posts[0];
    assert!(first["id"].as_u64().is_some());
    assert_eq!(first["author"].as_str(), Some("announcer"));
    assert_eq!(first["slug"].as_str(), Some("second-post"));
    assert_eq!(first["preview"].as_str(), Some("newer body text"));
    assert!(first["published_at"]
        .as_str()
        .is_some_and(|t| t.ends_with('Z')));
    assert!(first["updated_at"].as_str().is_some());
    // Unset fields are omitted, never fabricated.
    assert!(first.get("edit_url").is_none());
    assert!(first.get("first_image").is_none());

    // Sidebar per GetNewsResponse/APINewsSidebar.
    let sidebar = &json["news_sidebar"];
    assert_eq!(sidebar["current_year"].as_i64(), Some(2026));
    assert_eq!(sidebar["years"].as_array().map(Vec::len), Some(2));
    assert_eq!(
        sidebar["news_posts"].as_array().map(Vec::len),
        Some(1),
        "sidebar lists the current-year posts"
    );

    // Few posts than the limit: no cursor (client hides "show more").
    assert!(json["cursor"].is_null());
    assert_eq!(json["search"]["sort"].as_str(), Some("published_desc"));
}

#[tokio::test]
async fn news_year_filter_and_limit_and_cursor_paginate() {
    let mut posts = Vec::new();
    for i in 0..15 {
        posts.push((
            Box::leak(format!("Post {i}").into_boxed_str()) as &str,
            "body",
            POST_A_TS + i,
        ));
    }
    posts.push(("Old Post", "old body", POST_B_TS));
    let server = TestServer::start_with_news(posts).await;

    // Default limit is 12; 16 posts exist, so a cursor is emitted.
    let page1 = server.get("/api/v2/news").await;
    assert_eq!(page1.status, 200);
    let json1 = page1.json();
    assert_eq!(json1["news_posts"].as_array().map(Vec::len), Some(12));
    let cursor = json1["cursor"].clone();
    assert!(cursor["published_at"].as_i64().is_some());
    assert!(cursor["id"].as_u64().is_some());

    // The cursor honors the next page (Nagoya-defined cursor shape).
    let page2 = server
        .get(&format!(
            "/api/v2/news?cursor[published_at]={}&cursor[id]={}",
            cursor["published_at"].as_i64().unwrap(),
            cursor["id"].as_u64().unwrap()
        ))
        .await;
    let json2 = page2.json();
    assert_eq!(json2["news_posts"].as_array().map(Vec::len), Some(4));
    assert!(json2["cursor"].is_null(), "last page has no cursor");

    // Year filter selects only that year's posts.
    let old = server.get("/api/v2/news?year=2025").await;
    let old_json = old.json();
    let old_posts = old_json["news_posts"].as_array().expect("array");
    assert_eq!(old_posts.len(), 1);
    assert_eq!(old_posts[0]["title"].as_str(), Some("Old Post"));

    // Limit is clamped to the osu-web bounds (1..=21).
    let clamped = server.get("/api/v2/news?limit=999").await;
    assert_eq!(
        clamped.json()["search"]["limit"].as_u64(),
        Some(21),
        "limit clamps to 21"
    );
}

#[tokio::test]
async fn news_post_show_returns_markdown_content() {
    let server =
        TestServer::start_with_news(vec![("Show Me", "full markdown body", POST_A_TS)]).await;
    let listing = server.get("/api/v2/news").await;
    let id = listing.json()["news_posts"][0]["id"].as_u64().unwrap();

    let response = server.get(&format!("/api/v2/news/{id}")).await;
    assert_eq!(response.status, 200);
    let json = response.json();
    assert_eq!(json["title"].as_str(), Some("Show Me"));
    assert_eq!(
        json["content_markdown"].as_str(),
        Some("full markdown body")
    );

    // Unknown IDs are honest 404s.
    let missing = server.get("/api/v2/news/999999").await;
    assert_eq!(missing.status, 404);
}

#[tokio::test]
async fn news_without_service_keeps_the_honest_empty_listing() {
    let server = TestServer::start_without_news().await;
    let response = server.get("/api/v2/news").await;
    assert_eq!(response.status, 200);
    let json = response.json();
    assert_eq!(json["news_posts"].as_array().map(Vec::len), Some(0));
    assert!(json["cursor"].is_null());

    let post = server.get("/api/v2/news/1").await;
    assert_eq!(post.status, 404);
}

#[tokio::test]
async fn duplicate_slugs_are_rejected_by_the_service() {
    let storage = Arc::new(MemoryStorage::new());
    let accounts = AccountService::new(
        storage.clone(),
        AuthRateLimit {
            capacity: 100,
            refill_per_sec: 10.0,
        },
    );
    let author = accounts
        .register(
            "announcer",
            "announcer-password",
            CredentialKind::RawPassword,
        )
        .await
        .unwrap();
    let news = NewsService::new(storage.clone(), storage.clone());
    let new = |slug: &str| NewNewsPost {
        slug: slug.to_owned(),
        title: "Title".to_owned(),
        body: "Body".to_owned(),
        author_id: author.id,
        published_at: Timestamp::now(),
    };
    news.publish(new("same-slug")).await.unwrap();
    let err = news.publish(new("same-slug")).await.unwrap_err();
    assert!(matches!(err, nagoya_core::NewsError::DuplicateSlug));

    // Unknown authors are rejected.
    let stranger = NewNewsPost {
        author_id: nagoya_domain::UserId::new(999).unwrap(),
        ..new("other-slug")
    };
    assert!(matches!(
        news.publish(stranger).await.unwrap_err(),
        nagoya_core::NewsError::UnknownAuthor
    ));
}
