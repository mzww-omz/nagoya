//! PostgreSQL + filesystem media integration tests (v0.10.0).
//!
//! Exercises migration 0019, the PostgreSQL `MediaRepository` adapter and
//! the `FileMediaBlobStore` (atomic writes, stable numeric paths, cleanup
//! and persistence across reconnects).
//!
//! ```sh
//! NAGOYA_TEST_DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55432/nagoya_test \
//!   cargo test -p nagoya-storage --features postgres --test media_postgres
//! ```

#![cfg(feature = "postgres")]

use std::io::Cursor;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use nagoya_core::{
    AccountService, AuthRateLimit, MediaConfig, MediaRepository, MediaService, NewsRepository,
    NewsService, UserRepository,
};
use nagoya_domain::{CredentialKind, ImageFormat, MediaKind, MediaVariant, Timestamp};
use nagoya_storage::{FileMediaBlobStore, PostgresStorage};

static DB_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn connect() -> Option<(PostgresStorage, String)> {
    let url = std::env::var("NAGOYA_TEST_DATABASE_URL").ok()?;
    let storage = PostgresStorage::connect(&url)
        .await
        .expect("connect + migrate must succeed");
    sqlx::query(
        "TRUNCATE TABLE sessions, users, news_posts, media_assets, beatmapset_covers RESTART IDENTITY CASCADE",
    )
    .execute(storage.pool())
    .await
    .expect("truncate");
    sqlx::query("ALTER SEQUENCE user_id_seq RESTART WITH 3")
        .execute(storage.pool())
        .await
        .expect("restart sequence");
    Some((storage, url))
}

macro_rules! require_db {
    () => {
        match connect().await {
            Some(value) => value,
            None => {
                eprintln!(
                    "skipping: NAGOYA_TEST_DATABASE_URL is not set (see docs/development.md)"
                );
                return;
            }
        }
    };
}

fn temp_media_dir(tag: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let dir = std::env::temp_dir().join(format!(
        "nagoya-media-test-{}-{}-{}",
        std::process::id(),
        tag,
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut image = image::RgbImage::new(width, height);
    for (x, y, pixel) in image.enumerate_pixels_mut() {
        *pixel = image::Rgb([(x % 200) as u8, (y % 180) as u8, 80]);
    }
    let mut out = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(image)
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
    out.into_inner()
}

#[tokio::test]
async fn postgres_media_lifecycle_filesystem_persistence_and_cleanup() {
    let _guard = DB_LOCK.lock().await;
    let (storage, url) = require_db!();
    let storage = Arc::new(storage);
    let accounts = AccountService::new(storage.clone(), AuthRateLimit::default());
    let user = accounts
        .register(
            "pg-media",
            "media-test-password",
            CredentialKind::RawPassword,
        )
        .await
        .unwrap();

    let media_dir = temp_media_dir("lifecycle");
    let blobs = Arc::new(FileMediaBlobStore::open(&media_dir).unwrap());
    let news = Arc::new(NewsService::new(storage.clone(), storage.clone()));
    let config = MediaConfig {
        orphan_grace_secs: 0,
        ..MediaConfig::default()
    };
    let media = Arc::new(MediaService::new(
        storage.clone(),
        storage.clone(),
        storage.clone(),
        blobs,
        config,
    ));

    // --- Avatar: upload -> persisted metadata + filesystem blobs ---
    let avatar = media.set_avatar(user.id, &png(640, 480)).await.unwrap();
    assert_eq!(avatar.kind, MediaKind::Avatar);
    assert_eq!(avatar.format, ImageFormat::Png);
    assert_eq!((avatar.width, avatar.height), (512, 384));
    let asset_dir = media_dir.join(avatar.id.0.to_string());
    assert!(asset_dir.join("original.png").is_file());
    assert!(asset_dir.join("thumb.png").is_file());
    let (_, thumb) = media
        .get_blob(avatar.id, MediaVariant::Thumb)
        .await
        .unwrap()
        .unwrap();
    let decoded = image::load_from_memory(&thumb).unwrap();
    assert_eq!((decoded.width(), decoded.height()), (128, 96));

    // Fresh connection verifies durable persistence.
    let reopened = Arc::new(PostgresStorage::connect(&url).await.unwrap());
    let persisted = reopened.find_media_asset(avatar.id).await.unwrap().unwrap();
    assert_eq!(persisted.sha256, avatar.sha256);
    assert_eq!(
        reopened
            .find_user_by_id(user.id)
            .await
            .unwrap()
            .unwrap()
            .user
            .avatar_media_id,
        Some(avatar.id)
    );
    assert_eq!(reopened.media_reference_count(avatar.id).await.unwrap(), 1);
    assert_eq!(reopened.get_beatmap_cover(9001).await.unwrap(), None);

    // Replace: old asset and its files are removed atomically.
    let replacement = media.set_avatar(user.id, &png(200, 200)).await.unwrap();
    assert_ne!(replacement.id, avatar.id);
    assert!(reopened
        .find_media_asset(avatar.id)
        .await
        .unwrap()
        .is_none());
    assert!(!asset_dir.exists());
    assert!(media_dir
        .join(replacement.id.0.to_string())
        .join("thumb.png")
        .is_file());

    // Profile cover attach/remove.
    let cover = media
        .set_profile_cover(user.id, &png(1200, 800))
        .await
        .unwrap();
    assert_eq!(
        reopened
            .find_user_by_id(user.id)
            .await
            .unwrap()
            .unwrap()
            .user
            .profile_cover_media_id,
        Some(cover.id)
    );
    media.remove_profile_cover(user.id).await.unwrap();
    assert!(reopened.find_media_asset(cover.id).await.unwrap().is_none());
    assert!(!media_dir.join(cover.id.0.to_string()).exists());

    // Remove avatar: reference cleared and files deleted.
    media.remove_avatar(user.id).await.unwrap();
    assert!(reopened
        .find_user_by_id(user.id)
        .await
        .unwrap()
        .unwrap()
        .user
        .avatar_media_id
        .is_none());
    assert!(!media_dir.join(replacement.id.0.to_string()).exists());

    // --- Beatmap cover with replacement across reconnect ---
    let cover_a = media.set_beatmap_cover(9001, &png(400, 400)).await.unwrap();
    assert_eq!(
        reopened.get_beatmap_cover(9001).await.unwrap(),
        Some(cover_a.id)
    );
    let covers = reopened.get_beatmap_covers(&[9001, 9002]).await.unwrap();
    assert_eq!(covers.get(&9001), Some(&cover_a.id));
    let cover_b = media.set_beatmap_cover(9001, &png(520, 520)).await.unwrap();
    assert_ne!(cover_a.id, cover_b.id);
    assert!(reopened
        .find_media_asset(cover_a.id)
        .await
        .unwrap()
        .is_none());
    assert!(!media_dir.join(cover_a.id.0.to_string()).exists());
    media.remove_beatmap_cover(9001).await.unwrap();
    assert!(reopened.get_beatmap_cover(9001).await.unwrap().is_none());
    assert!(reopened
        .find_media_asset(cover_b.id)
        .await
        .unwrap()
        .is_none());

    // --- News draft + artwork lifecycle ---
    let draft = news
        .create_post(
            nagoya_core::NewNewsPost {
                slug: "pg-media-news".to_owned(),
                title: "Media news".to_owned(),
                body: "Draft body".to_owned(),
                author_id: user.id,
                published_at: Timestamp::now(),
            },
            false,
        )
        .await
        .unwrap();
    assert!(!draft.visible);
    let (art, updated) = media
        .set_news_art(Some(user.id), draft.id, &png(900, 600))
        .await
        .unwrap();
    assert_eq!(updated.art_media_id, Some(art.id));
    let stored_draft = reopened.find_news_post(draft.id).await.unwrap().unwrap();
    assert_eq!(stored_draft.art_media_id, Some(art.id));
    news.update_post(
        draft.id,
        nagoya_core::UpdateNewsPost {
            slug: "pg-media-news".to_owned(),
            title: "Published media news".to_owned(),
            body: "Live body".to_owned(),
            visible: true,
        },
        Timestamp::now(),
    )
    .await
    .unwrap();
    assert_eq!(news.list_visible(None, 10, None).await.unwrap().len(), 1);
    media.remove_news_art(draft.id).await.unwrap();
    assert!(reopened.find_media_asset(art.id).await.unwrap().is_none());
    assert!(reopened
        .find_news_post(draft.id)
        .await
        .unwrap()
        .unwrap()
        .art_media_id
        .is_none());

    // --- Orphan cleanup removes only unreferenced, old-enough assets ---
    let orphan = media
        .upload(Some(user.id), MediaKind::BeatmapCover, &png(80, 80))
        .await
        .unwrap();
    let kept = media.set_beatmap_cover(9002, &png(90, 90)).await.unwrap();
    let deleted = media
        .cleanup_orphans(Timestamp::from_unix(Timestamp::now().unix() + 60))
        .await
        .unwrap();
    assert_eq!(deleted, 1);
    assert!(reopened
        .find_media_asset(orphan.id)
        .await
        .unwrap()
        .is_none());
    assert!(!media_dir.join(orphan.id.0.to_string()).exists());
    assert!(reopened.find_media_asset(kept.id).await.unwrap().is_some());

    let _ = std::fs::remove_dir_all(&media_dir);
}
