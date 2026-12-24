//! PostgreSQL adapter integration tests for the news port (v0.8.0).
//!
//! Run only when `NAGOYA_TEST_DATABASE_URL` points at a disposable
//! PostgreSQL database (see `docs/development.md`); otherwise they skip
//! with a clear message.
//!
//! ```sh
//! NAGOYA_TEST_DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55432/nagoya_test \
//!   cargo test -p nagoya-storage --features postgres --test news_postgres
//! ```

#![cfg(feature = "postgres")]

use std::sync::Arc;

use nagoya_core::{AccountService, AuthRateLimit, NewNewsPost, NewsRepository, NewsService};
use nagoya_domain::{CredentialKind, Timestamp, UserId};
use nagoya_storage::PostgresStorage;

/// Tests share one database and truncate it, so they must not run
/// concurrently.
static DB_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn storage() -> Option<PostgresStorage> {
    let url = std::env::var("NAGOYA_TEST_DATABASE_URL").ok()?;
    let storage = PostgresStorage::connect(&url)
        .await
        .expect("connect + migrate must succeed");
    sqlx::query("TRUNCATE TABLE sessions, users, news_posts RESTART IDENTITY CASCADE")
        .execute(storage.pool())
        .await
        .expect("truncate");
    sqlx::query("ALTER SEQUENCE user_id_seq RESTART WITH 3")
        .execute(storage.pool())
        .await
        .expect("restart sequence");
    Some(storage)
}

macro_rules! require_db {
    () => {
        match storage().await {
            Some(s) => s,
            None => {
                eprintln!(
                    "skipping: NAGOYA_TEST_DATABASE_URL is not set (see docs/development.md)"
                );
                return;
            }
        }
    };
}

async fn create_user(storage: &PostgresStorage, username: &str) -> UserId {
    let accounts = AccountService::new(Arc::new(storage.clone()), AuthRateLimit::default());
    accounts
        .register(username, "news-test-password", CredentialKind::RawPassword)
        .await
        .unwrap()
        .id
}

#[tokio::test]
async fn postgres_news_round_trip_listing_pagination_and_years() {
    let _guard = DB_LOCK.lock().await;
    let storage = require_db!();
    let author = create_user(&storage, "announcer").await;
    let news = NewsService::new(Arc::new(storage.clone()), Arc::new(storage.clone()));

    // Publish three posts across two years.
    let mut ids = Vec::new();
    for (slug, unix) in [
        ("post-a", 1_768_478_400_i64), // 2026-01-15
        ("post-b", 1_768_478_500),     // 2026-01-15 (later)
        ("post-c", 1_748_736_000),     // 2025-06-01
    ] {
        let post = news
            .publish(NewNewsPost {
                slug: slug.to_owned(),
                title: format!("Title {slug}"),
                body: format!("Body {slug}"),
                author_id: author,
                published_at: Timestamp::from_unix(unix),
            })
            .await
            .unwrap();
        ids.push(post.id);
    }

    // find_news_post round-trip.
    let found = storage.find_news_post(ids[0]).await.unwrap().unwrap();
    assert_eq!(found.slug, "post-a");
    assert_eq!(found.author_id, author);
    assert!(found.visible);

    // Newest-first listing.
    let all = news.list_visible(None, 64, None).await.unwrap();
    assert_eq!(all.len(), 3);
    assert_eq!(all[0].slug, "post-b");
    assert_eq!(all[2].slug, "post-c");

    // Year filter (UTC boundaries computed in the service).
    let y2025 = news.list_visible(Some(2025), 64, None).await.unwrap();
    assert_eq!(y2025.len(), 1);
    assert_eq!(y2025[0].slug, "post-c");

    // Cursor pagination: (published_at, id) exclusive.
    let page1 = news.list_visible(None, 2, None).await.unwrap();
    assert_eq!(page1.len(), 2);
    let last = page1.last().unwrap();
    let page2 = news
        .list_visible(None, 2, Some((last.published_at.unix(), last.id)))
        .await
        .unwrap();
    assert_eq!(page2.len(), 1);
    assert_eq!(page2[0].slug, "post-c");

    // Distinct years, descending.
    assert_eq!(news.years().await.unwrap(), vec![2026, 2025]);

    // Duplicate slug rejected (unique constraint maps to DuplicateSlug).
    let err = news
        .publish(NewNewsPost {
            slug: "post-a".to_owned(),
            title: "Again".to_owned(),
            body: "Again".to_owned(),
            author_id: author,
            published_at: Timestamp::now(),
        })
        .await
        .unwrap_err();
    assert!(matches!(err, nagoya_core::NewsError::DuplicateSlug));

    // Hidden posts are excluded from listings but findable by ID.
    sqlx::query("UPDATE news_posts SET visible = FALSE WHERE id = $1")
        .bind(i64::try_from(ids[0]).unwrap())
        .execute(storage.pool())
        .await
        .unwrap();
    assert_eq!(news.list_visible(None, 64, None).await.unwrap().len(), 2);
    assert!(news.get_visible(ids[0]).await.unwrap().is_none());
    assert!(storage.find_news_post(ids[0]).await.unwrap().is_some());
}
