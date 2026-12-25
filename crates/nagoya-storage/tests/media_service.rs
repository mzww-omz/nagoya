//! Media service lifecycle tests over the in-memory storage + blob
//! adapters (v0.10.0). Real filesystem + PostgreSQL adapters are exercised
//! in `media_postgres.rs`.

use std::io::{Cursor, Write};
use std::sync::Arc;

use nagoya_core::{
    AccountService, AuthRateLimit, MediaConfig, MediaError, MediaRepository, MediaService,
    NewsService, UserRepository,
};
use nagoya_domain::{CredentialKind, ImageFormat, MediaKind, MediaVariant, Timestamp};
use nagoya_storage::{MemoryMediaBlobStore, MemoryStorage};

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut image = image::RgbImage::new(width, height);
    for (x, y, pixel) in image.enumerate_pixels_mut() {
        *pixel = image::Rgb([(x % 200) as u8, (y % 180) as u8, 90]);
    }
    let mut out = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(image)
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
    out.into_inner()
}

fn archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, data) in entries {
        writer.start_file(*name, options).unwrap();
        writer.write_all(data).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

async fn setup() -> (Arc<MemoryStorage>, Arc<MediaService>, nagoya_domain::User) {
    let storage = Arc::new(MemoryStorage::new());
    let accounts = AccountService::new(
        storage.clone(),
        AuthRateLimit {
            capacity: 100,
            refill_per_sec: 10.0,
        },
    );
    let user = accounts
        .register("media-user", "correct-horse-9", CredentialKind::RawPassword)
        .await
        .unwrap();
    let blobs = Arc::new(MemoryMediaBlobStore::new());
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
    (storage, media, user)
}

#[tokio::test]
async fn avatar_upload_replace_and_removal_clean_up_old_assets() {
    let (storage, media, user) = setup().await;
    let first = media.set_avatar(user.id, &png(800, 600)).await.unwrap();
    assert_eq!(first.kind, MediaKind::Avatar);
    assert_eq!(first.format, ImageFormat::Png);
    assert_eq!((first.width, first.height), (512, 384));
    assert_eq!(
        storage
            .find_user_by_id(user.id)
            .await
            .unwrap()
            .unwrap()
            .user
            .avatar_media_id,
        Some(first.id)
    );
    let (_, thumb) = media
        .get_blob(first.id, MediaVariant::Thumb)
        .await
        .unwrap()
        .unwrap();
    let decoded = image::load_from_memory(&thumb).unwrap();
    assert_eq!((decoded.width(), decoded.height()), (128, 96));

    let second = media.set_avatar(user.id, &png(200, 200)).await.unwrap();
    assert_ne!(first.id, second.id);
    assert!(media
        .get_blob(first.id, MediaVariant::Original)
        .await
        .unwrap()
        .is_none());
    assert_eq!(
        storage
            .find_user_by_id(user.id)
            .await
            .unwrap()
            .unwrap()
            .user
            .avatar_media_id,
        Some(second.id)
    );

    media.remove_avatar(user.id).await.unwrap();
    assert!(storage
        .find_user_by_id(user.id)
        .await
        .unwrap()
        .unwrap()
        .user
        .avatar_media_id
        .is_none());
    assert!(media
        .get_blob(second.id, MediaVariant::Thumb)
        .await
        .unwrap()
        .is_none());
}

#[tokio::test]
async fn profile_cover_and_beatmap_cover_lifecycle() {
    let (storage, media, user) = setup().await;
    let cover = media
        .set_profile_cover(user.id, &png(1200, 800))
        .await
        .unwrap();
    assert_eq!((cover.width, cover.height), (1200, 800));
    assert_eq!(
        storage
            .find_user_by_id(user.id)
            .await
            .unwrap()
            .unwrap()
            .user
            .profile_cover_media_id,
        Some(cover.id)
    );
    media.remove_profile_cover(user.id).await.unwrap();
    assert!(media.beatmap_cover(9001).await.unwrap().is_none());

    let first = media.set_beatmap_cover(9001, &png(500, 500)).await.unwrap();
    let covers = media.beatmap_covers(&[9001, 9002]).await.unwrap();
    assert_eq!(covers.get(&9001).map(|a| a.id), Some(first.id));
    assert!(!covers.contains_key(&9002));

    // Archive extraction (bounded) attaches a replacement cover.
    let png = png(300, 300);
    let osz = archive(&[("map/readme.txt", b"x"), ("map/cover.png", &png)]);
    let replacement = media
        .set_beatmap_cover_from_archive(9001, &osz)
        .await
        .unwrap();
    assert_ne!(first.id, replacement.id);
    assert!(media
        .get_blob(first.id, MediaVariant::Original)
        .await
        .unwrap()
        .is_none());
    media.remove_beatmap_cover(9001).await.unwrap();
    assert!(media.beatmap_cover(9001).await.unwrap().is_none());
    assert!(media
        .get_blob(replacement.id, MediaVariant::Thumb)
        .await
        .unwrap()
        .is_none());
}

#[tokio::test]
async fn news_artwork_attaches_and_cleans_up_without_touching_other_references() {
    let (storage, media, user) = setup().await;
    let news = NewsService::new(storage.clone(), storage.clone());
    let post = news
        .publish(nagoya_core::NewNewsPost {
            slug: "media-test".to_owned(),
            title: "Media test".to_owned(),
            body: "Body".to_owned(),
            author_id: user.id,
            published_at: Timestamp::now(),
        })
        .await
        .unwrap();
    let (asset, updated) = media
        .set_news_art(Some(user.id), post.id, &png(640, 360))
        .await
        .unwrap();
    assert_eq!(updated.art_media_id, Some(asset.id));
    assert_eq!(
        storage
            .find_media_asset(asset.id)
            .await
            .unwrap()
            .unwrap()
            .kind,
        MediaKind::NewsArtwork
    );
    let (replacement, updated) = media
        .set_news_art(Some(user.id), post.id, &png(320, 180))
        .await
        .unwrap();
    assert_eq!(updated.art_media_id, Some(replacement.id));
    assert!(storage.find_media_asset(asset.id).await.unwrap().is_none());
    media.remove_news_art(post.id).await.unwrap();
    assert!(storage
        .find_media_asset(replacement.id)
        .await
        .unwrap()
        .is_none());
}

#[tokio::test]
async fn rejects_bad_inputs_and_cleans_up_orphans() {
    let (storage, media, user) = setup().await;
    assert!(matches!(
        media.set_avatar(user.id, b"").await,
        Err(MediaError::Empty)
    ));
    assert!(matches!(
        media.set_avatar(user.id, b"not an image").await,
        Err(MediaError::InvalidImage | MediaError::UnsupportedFormat)
    ));
    assert!(matches!(
        media.set_avatar(user.id, &[0u8; 1024]).await,
        Err(MediaError::InvalidImage | MediaError::UnsupportedFormat)
    ));
    // Unreferenced upload (generic asset) is swept by orphan cleanup.
    let orphan = media
        .upload(Some(user.id), MediaKind::BeatmapCover, &png(64, 64))
        .await
        .unwrap();
    let referenced = media.set_avatar(user.id, &png(64, 64)).await.unwrap();
    let deleted = media
        .cleanup_orphans(Timestamp::from_unix(Timestamp::now().unix() + 10))
        .await
        .unwrap();
    assert_eq!(deleted, 1);
    assert!(storage.find_media_asset(orphan.id).await.unwrap().is_none());
    assert!(storage
        .find_media_asset(referenced.id)
        .await
        .unwrap()
        .is_some());
}

// --- v0.11.0 quota & abuse-prevention tests --------------------------------

async fn setup_with_config(
    config: MediaConfig,
) -> (Arc<MemoryStorage>, Arc<MediaService>, nagoya_domain::User) {
    let storage = Arc::new(MemoryStorage::new());
    let accounts = AccountService::new(
        storage.clone(),
        AuthRateLimit {
            capacity: 100,
            refill_per_sec: 10.0,
        },
    );
    let user = accounts
        .register("media-user", "correct-horse-9", CredentialKind::RawPassword)
        .await
        .unwrap();
    let blobs = Arc::new(MemoryMediaBlobStore::new());
    let media = Arc::new(MediaService::new(
        storage.clone(),
        storage.clone(),
        storage.clone(),
        blobs,
        config,
    ));
    (storage, media, user)
}

#[tokio::test]
async fn per_user_quota_is_enforced() {
    let config = MediaConfig {
        per_user_bytes: 1, // any real image exceeds this
        ..MediaConfig::default()
    };
    let (_storage, media, user) = setup_with_config(config).await;
    let err = media.set_avatar(user.id, &png(64, 64)).await.unwrap_err();
    assert!(matches!(err, MediaError::QuotaExceeded { .. }), "{err:?}");
}

#[tokio::test]
async fn global_budget_is_enforced_for_ownerless_uploads() {
    let config = MediaConfig {
        global_bytes: 1,
        ..MediaConfig::default()
    };
    let (_storage, media, _user) = setup_with_config(config).await;
    // Moderator beatmap artwork (no owner) still respects the global budget.
    let err = media.set_beatmap_cover(1, &png(64, 64)).await.unwrap_err();
    assert!(matches!(err, MediaError::QuotaExceeded { .. }), "{err:?}");
}

#[tokio::test]
async fn upload_rate_limit_kicks_in() {
    let config = MediaConfig {
        uploads_per_minute: 2,
        ..MediaConfig::default()
    };
    let (_storage, media, user) = setup_with_config(config).await;
    media.set_avatar(user.id, &png(32, 32)).await.unwrap();
    media.set_avatar(user.id, &png(32, 32)).await.unwrap();
    let err = media.set_avatar(user.id, &png(32, 32)).await.unwrap_err();
    assert!(matches!(err, MediaError::RateLimited(_)), "{err:?}");
}

#[tokio::test]
async fn concurrent_uploads_never_exceed_the_quota() {
    // A quota that fits exactly one small avatar; eight concurrent
    // uploads must yield exactly one success and seven quota errors —
    // never two successes (check-and-commit is serialized per owner).
    let probe_config = MediaConfig::default();
    let (_s, probe, user) = setup_with_config(probe_config).await;
    let asset = probe.set_avatar(user.id, &png(32, 32)).await.unwrap();
    let one_avatar_bytes = asset.byte_size;

    let config = MediaConfig {
        per_user_bytes: one_avatar_bytes,
        uploads_per_minute: 100,
        ..MediaConfig::default()
    };
    let (storage, media, user) = setup_with_config(config).await;
    let mut handles = Vec::new();
    for _ in 0..8 {
        let media = media.clone();
        let user_id = user.id;
        handles.push(tokio::spawn(async move {
            media.set_avatar(user_id, &png(32, 32)).await
        }));
    }
    let mut successes = 0;
    let mut quota_errors = 0;
    for handle in handles {
        match handle.await.unwrap() {
            Ok(_) => successes += 1,
            Err(MediaError::QuotaExceeded { .. }) => quota_errors += 1,
            Err(other) => panic!("unexpected error: {other:?}"),
        }
    }
    assert_eq!(successes, 1, "exactly one upload fits the quota");
    assert_eq!(quota_errors, 7);
    let (_, used) = media.user_usage(user.id).await.unwrap();
    assert!(used <= one_avatar_bytes, "usage {used} exceeds quota");
    let _ = storage;
}

#[tokio::test]
async fn usage_reporting_reflects_stored_assets() {
    let (_storage, media, user) = setup().await;
    let (count, bytes) = media.user_usage(user.id).await.unwrap();
    assert_eq!((count, bytes), (0, 0));
    let asset = media.set_avatar(user.id, &png(64, 64)).await.unwrap();
    let (count, bytes) = media.user_usage(user.id).await.unwrap();
    assert_eq!(count, 1);
    assert_eq!(bytes, asset.byte_size);
    let (total_count, total_bytes) = media.total_usage().await.unwrap();
    assert_eq!((total_count, total_bytes), (1, asset.byte_size));
    let top = media.top_users(10).await.unwrap();
    assert_eq!(top.len(), 1);
    assert_eq!(top[0].0, user.id);
    assert_eq!(top[0].2, asset.byte_size);
}

#[tokio::test]
async fn orphan_cleanup_never_deletes_referenced_assets() {
    let (storage, media, user) = setup().await;
    // A referenced asset (avatar attached to the user) survives the sweep.
    let asset = media.set_avatar(user.id, &png(64, 64)).await.unwrap();
    let deleted = media.cleanup_orphans(Timestamp::now()).await.unwrap();
    assert_eq!(deleted, 0);
    assert!(storage.find_media_asset(asset.id).await.unwrap().is_some());

    // An unreferenced asset (raw upload, never attached) is swept with
    // a zero grace period.
    let orphan = media
        .upload(Some(user.id), MediaKind::Avatar, &png(64, 64))
        .await
        .unwrap();
    let deleted = media.cleanup_orphans(Timestamp::now()).await.unwrap();
    assert_eq!(deleted, 1);
    assert!(storage.find_media_asset(orphan.id).await.unwrap().is_none());
    // The referenced avatar is still there.
    assert!(storage.find_media_asset(asset.id).await.unwrap().is_some());
}
