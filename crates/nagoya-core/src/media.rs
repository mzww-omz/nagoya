//! Media application service (v0.10.0).
//!
//! The service validates image uploads using decoded image information,
//! normalizes/re-encodes the original (stripping EXIF/GPS and other
//! metadata), generates bounded thumbnails, persists typed metadata and
//! coordinates reference replacement/deletion and orphan cleanup.
//!
//! Blob bytes live behind [`MediaBlobStore`]; metadata and references live
//! behind [`MediaRepository`] + the user/news repositories. Gateways only
//! translate HTTP and enforce their transport-level ownership checks; all
//! validation, limits, lifecycle and cleanup rules live here.

use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::sync::Arc;
use std::time::Duration;

use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageFormat as CodecFormat};
use nagoya_domain::{
    ImageFormat, MediaAsset, MediaId, MediaKind, MediaVariant, NewMediaAsset, Timestamp, UserId,
};
use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::news::NewsPost;
use crate::ports::{MediaBlobStore, MediaRepository, NewsRepository, StorageError, UserRepository};

/// Service configuration (all bounds are enforced before decoding/writing).
#[derive(Debug, Clone)]
pub struct MediaConfig {
    /// Maximum accepted upload/archive bytes.
    pub max_upload_bytes: usize,
    /// Maximum decoded source pixels (decompression-bomb guard; also
    /// passed to the decoder's allocation limits).
    pub max_source_pixels: u64,
    /// Maximum source width/height accepted before resize.
    pub max_source_side: u32,
    /// Orphaned unreferenced assets younger than this are kept (grace period
    /// for in-flight uploads/replacements).
    pub orphan_grace_secs: i64,
    /// Maximum archive entries inspected for cover extraction.
    pub max_archive_entries: usize,
    /// Maximum uncompressed cover bytes extracted from an archive.
    pub max_archive_entry_bytes: usize,
    /// Per-user stored media budget in bytes (v0.11.0). Applies to
    /// assets owned by a user (avatars, profile covers, news artwork
    /// uploaded with an owner); moderator-managed beatmap covers are
    /// governed by the global budget only.
    pub per_user_bytes: u64,
    /// Global media storage budget in bytes (v0.11.0).
    pub global_bytes: u64,
    /// Maximum uploads per user per minute (v0.11.0, token bucket).
    pub uploads_per_minute: u32,
    /// Maximum concurrent image decodes process-wide (v0.11.0);
    /// decoding runs on blocking threads behind this semaphore so
    /// resource-intensive processing never stalls unrelated async
    /// request handling.
    pub max_concurrent_processing: usize,
}

impl Default for MediaConfig {
    fn default() -> Self {
        Self {
            max_upload_bytes: 8 * 1024 * 1024,
            max_source_pixels: 24_000_000,
            max_source_side: 8192,
            orphan_grace_secs: 3600,
            max_archive_entries: 512,
            max_archive_entry_bytes: 8 * 1024 * 1024,
            per_user_bytes: 64 * 1024 * 1024,
            global_bytes: 8 * 1024 * 1024 * 1024,
            uploads_per_minute: 12,
            max_concurrent_processing: 2,
        }
    }
}

/// Media subsystem failures with transport-neutral meanings.
#[derive(Debug, Error)]
pub enum MediaError {
    #[error("media storage is not configured")]
    Unavailable,
    #[error("media asset not found")]
    NotFound,
    #[error("upload is empty")]
    Empty,
    #[error("upload exceeds the {max}-byte limit")]
    TooLarge { max: usize },
    #[error("unsupported image format (allowed: JPEG, PNG, WebP)")]
    UnsupportedFormat,
    #[error("image dimensions exceed the allowed limits")]
    DimensionsTooLarge,
    #[error("invalid or corrupt image")]
    InvalidImage,
    #[error("invalid image archive: {0}")]
    InvalidArchive(String),
    #[error("archive contains no usable cover image")]
    NoCoverInArchive,
    /// Upload rate limit exceeded (v0.11.0).
    #[error("upload rate limit exceeded; retry after {0:?}")]
    RateLimited(std::time::Duration),
    /// Storage quota exceeded (v0.11.0): `used + incoming > limit`.
    #[error("media storage quota exceeded ({used} of {limit} bytes used)")]
    QuotaExceeded { limit: u64, used: u64 },
    #[error("storage failure: {0}")]
    Storage(#[from] StorageError),
}

impl MediaError {
    pub fn http_status(&self) -> u16 {
        match self {
            Self::Unavailable => 503,
            Self::NotFound => 404,
            Self::Empty => 422,
            Self::TooLarge { .. } | Self::DimensionsTooLarge | Self::InvalidImage => 422,
            Self::UnsupportedFormat => 415,
            Self::InvalidArchive(_) | Self::NoCoverInArchive => 422,
            Self::RateLimited(_) => 429,
            Self::QuotaExceeded { .. } => 507,
            Self::Storage(_) => 500,
        }
    }
}

/// Number of stripes for the per-owner upload serialization locks
/// (v0.11.0). Uploads by the same owner serialize on one stripe so
/// quota checks stay correct under concurrent requests; different
/// owners proceed in parallel.
const UPLOAD_LOCK_STRIPES: usize = 64;

/// Simple token bucket for the per-user upload rate limit (v0.11.0).
#[derive(Debug, Clone)]
struct UploadBucket {
    tokens: f64,
    last_refill: std::time::Instant,
}

/// The media application service.
pub struct MediaService {
    repo: Arc<dyn MediaRepository>,
    users: Arc<dyn UserRepository>,
    news: Arc<dyn NewsRepository>,
    blobs: Arc<dyn MediaBlobStore>,
    config: MediaConfig,
    /// Striped per-owner upload locks (v0.11.0). Owner-less uploads
    /// (moderator beatmap artwork) serialize on the last stripe.
    upload_locks: Vec<tokio::sync::Mutex<()>>,
    /// Per-user upload rate buckets (v0.11.0); bounded with eviction.
    rate_buckets: std::sync::Mutex<HashMap<UserId, UploadBucket>>,
    /// Bound on concurrent image decodes (v0.11.0).
    processing: Arc<tokio::sync::Semaphore>,
}

/// Maximum tracked rate-limit buckets before eviction (v0.11.0).
const MAX_RATE_BUCKETS: usize = 4096;

impl MediaService {
    pub fn new(
        repo: Arc<dyn MediaRepository>,
        users: Arc<dyn UserRepository>,
        news: Arc<dyn NewsRepository>,
        blobs: Arc<dyn MediaBlobStore>,
        config: MediaConfig,
    ) -> Self {
        let processing_permits = config.max_concurrent_processing.max(1);
        Self {
            repo,
            users,
            news,
            blobs,
            config,
            upload_locks: (0..=UPLOAD_LOCK_STRIPES)
                .map(|_| tokio::sync::Mutex::new(()))
                .collect(),
            rate_buckets: std::sync::Mutex::new(HashMap::new()),
            processing: Arc::new(tokio::sync::Semaphore::new(processing_permits)),
        }
    }

    pub fn config(&self) -> &MediaConfig {
        &self.config
    }

    /// Validate, normalize and store an uploaded image, returning its typed
    /// metadata. Thumbnail generation happens before any metadata is
    /// committed; failures leave no partial asset behind.
    ///
    /// v0.11.0 abuse prevention: uploads by the same owner serialize on a
    /// striped lock so the quota check-and-commit is atomic per owner;
    /// a per-user token bucket rate-limits upload frequency; per-user
    /// and global storage budgets are checked before committing; image
    /// decoding runs on a blocking thread behind a process-wide
    /// semaphore so heavy processing never stalls unrelated async work.
    pub async fn upload(
        &self,
        owner_id: Option<UserId>,
        kind: MediaKind,
        bytes: &[u8],
    ) -> Result<MediaAsset, MediaError> {
        if bytes.is_empty() {
            return Err(MediaError::Empty);
        }
        if bytes.len() > self.config.max_upload_bytes {
            return Err(MediaError::TooLarge {
                max: self.config.max_upload_bytes,
            });
        }

        // Serialize same-owner uploads so quota accounting stays
        // correct under concurrent requests.
        let stripe = match owner_id {
            Some(id) => (id.get() as usize) % UPLOAD_LOCK_STRIPES,
            None => UPLOAD_LOCK_STRIPES,
        };
        let _guard = self.upload_locks[stripe].lock().await;

        if let Some(owner) = owner_id {
            self.check_upload_rate(owner)?;
        }
        // Fail-fast budget pre-check with the raw upload size (an
        // upper bound of the stored size in practice); the exact
        // post-encode size is re-checked before committing.
        self.check_budgets(owner_id, bytes.len() as u64).await?;

        // Decode on a blocking thread behind the concurrency bound.
        let permit = self
            .processing
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| MediaError::Unavailable)?;
        let config = self.config.clone();
        let input = bytes.to_vec();
        let processed = tokio::task::spawn_blocking(move || process_image(&input, kind, &config))
            .await
            .map_err(|_| MediaError::InvalidImage)??;
        drop(permit);

        // Exact budget check with the stored size, still under the
        // owner lock.
        self.check_budgets(owner_id, processed.original.len() as u64)
            .await?;

        let now = Timestamp::now();
        let new = NewMediaAsset {
            owner_id,
            kind,
            format: processed.format,
            width: processed.width,
            height: processed.height,
            byte_size: processed.original.len() as u64,
            sha256: processed.sha256.clone(),
            created_at: now,
            updated_at: now,
        };
        let asset = self.repo.create_media_asset(&new).await?;
        if let Err(err) = self.store_blobs(&asset, &processed).await {
            let _ = self.blobs.delete_media_blobs(asset.id).await;
            let _ = self.repo.delete_media_asset(asset.id).await;
            return Err(err);
        }
        Ok(asset)
    }

    /// Token-bucket upload rate check for one owner (v0.11.0).
    fn check_upload_rate(&self, owner: UserId) -> Result<(), MediaError> {
        let capacity = f64::from(self.config.uploads_per_minute.max(1));
        let refill_per_sec = capacity / 60.0;
        let mut buckets = self.rate_buckets.lock().unwrap_or_else(|e| e.into_inner());
        if !buckets.contains_key(&owner) && buckets.len() >= MAX_RATE_BUCKETS {
            // Bounded map: evict an arbitrary stale entry rather than
            // growing without limit.
            if let Some(key) = buckets.keys().next().copied() {
                buckets.remove(&key);
            }
        }
        let now = std::time::Instant::now();
        let bucket = buckets.entry(owner).or_insert(UploadBucket {
            tokens: capacity,
            last_refill: now,
        });
        let elapsed = now.duration_since(bucket.last_refill).as_secs_f64();
        bucket.tokens = (bucket.tokens + elapsed * refill_per_sec).min(capacity);
        bucket.last_refill = now;
        if bucket.tokens < 1.0 {
            let wait = Duration::from_secs_f64((1.0 - bucket.tokens) / refill_per_sec);
            return Err(MediaError::RateLimited(wait));
        }
        bucket.tokens -= 1.0;
        Ok(())
    }

    /// Storage budget check (v0.11.0): per-user quota for owned
    /// assets, global budget for everything. `incoming` is the byte
    /// size the new asset would add.
    async fn check_budgets(
        &self,
        owner_id: Option<UserId>,
        incoming: u64,
    ) -> Result<(), MediaError> {
        if let Some(owner) = owner_id {
            let (_, used) = self.repo.user_media_usage(owner).await?;
            if used.saturating_add(incoming) > self.config.per_user_bytes {
                return Err(MediaError::QuotaExceeded {
                    limit: self.config.per_user_bytes,
                    used,
                });
            }
        }
        let (_, used) = self.repo.total_media_usage().await?;
        if used.saturating_add(incoming) > self.config.global_bytes {
            return Err(MediaError::QuotaExceeded {
                limit: self.config.global_bytes,
                used,
            });
        }
        Ok(())
    }

    /// The stored media usage of one user: (asset count, bytes)
    /// (v0.11.0, operator/self visibility).
    pub async fn user_usage(&self, user_id: UserId) -> Result<(u64, u64), MediaError> {
        Ok(self.repo.user_media_usage(user_id).await?)
    }

    /// The global stored media usage: (asset count, bytes) (v0.11.0).
    pub async fn total_usage(&self) -> Result<(u64, u64), MediaError> {
        Ok(self.repo.total_media_usage().await?)
    }

    /// The heaviest media owners: (user id, asset count, bytes),
    /// descending by bytes, capped at `limit` (v0.11.0, moderator
    /// visibility).
    pub async fn top_users(&self, limit: u32) -> Result<Vec<(UserId, u64, u64)>, MediaError> {
        Ok(self.repo.list_media_usage_by_owner(limit.min(100)).await?)
    }

    async fn store_blobs(
        &self,
        asset: &MediaAsset,
        processed: &ProcessedImage,
    ) -> Result<(), MediaError> {
        self.blobs
            .put_media_blob(
                asset.id,
                MediaVariant::Original,
                asset.format,
                &processed.original,
            )
            .await?;
        self.blobs
            .put_media_blob(
                asset.id,
                MediaVariant::Thumb,
                asset.format,
                &processed.thumb,
            )
            .await?;
        Ok(())
    }

    /// Fetch metadata and bytes for a public media variant.
    pub async fn get_blob(
        &self,
        id: MediaId,
        variant: MediaVariant,
    ) -> Result<Option<(MediaAsset, Vec<u8>)>, MediaError> {
        let Some(asset) = self.repo.find_media_asset(id).await? else {
            return Ok(None);
        };
        let blob = self.blobs.get_media_blob(id, variant, asset.format).await?;
        Ok(blob.map(|bytes| (asset, bytes)))
    }

    /// Attach a new avatar to a user, replacing the previous one and
    /// cleaning up the old asset only when no other reference remains.
    pub async fn set_avatar(
        &self,
        user_id: UserId,
        bytes: &[u8],
    ) -> Result<MediaAsset, MediaError> {
        let asset = self.upload(Some(user_id), MediaKind::Avatar, bytes).await?;
        let previous = self
            .users
            .find_user_by_id(user_id)
            .await?
            .map(|stored| stored.user.avatar_media_id)
            .unwrap_or(None);
        if !self.users.set_avatar_media(user_id, Some(asset.id)).await? {
            let _ = self.delete_asset(asset.id).await;
            return Err(MediaError::NotFound);
        }
        if let Some(old) = previous {
            self.delete_if_unreferenced(old).await?;
        }
        Ok(asset)
    }

    /// Remove a user's avatar and clean up the old asset if unreferenced.
    pub async fn remove_avatar(&self, user_id: UserId) -> Result<(), MediaError> {
        let previous = self
            .users
            .find_user_by_id(user_id)
            .await?
            .and_then(|stored| stored.user.avatar_media_id);
        if !self.users.set_avatar_media(user_id, None).await? {
            return Err(MediaError::NotFound);
        }
        if let Some(old) = previous {
            self.delete_if_unreferenced(old).await?;
        }
        Ok(())
    }

    /// Attach a new profile cover to a user.
    pub async fn set_profile_cover(
        &self,
        user_id: UserId,
        bytes: &[u8],
    ) -> Result<MediaAsset, MediaError> {
        let asset = self
            .upload(Some(user_id), MediaKind::ProfileCover, bytes)
            .await?;
        let previous = self
            .users
            .find_user_by_id(user_id)
            .await?
            .and_then(|stored| stored.user.profile_cover_media_id);
        if !self
            .users
            .set_profile_cover_media(user_id, Some(asset.id))
            .await?
        {
            let _ = self.delete_asset(asset.id).await;
            return Err(MediaError::NotFound);
        }
        if let Some(old) = previous {
            self.delete_if_unreferenced(old).await?;
        }
        Ok(asset)
    }

    /// Remove a user's profile cover.
    pub async fn remove_profile_cover(&self, user_id: UserId) -> Result<(), MediaError> {
        let previous = self
            .users
            .find_user_by_id(user_id)
            .await?
            .and_then(|stored| stored.user.profile_cover_media_id);
        if !self.users.set_profile_cover_media(user_id, None).await? {
            return Err(MediaError::NotFound);
        }
        if let Some(old) = previous {
            self.delete_if_unreferenced(old).await?;
        }
        Ok(())
    }

    /// Attach a beatmapset cover (image bytes). Replaces an existing cover
    /// and cleans up the previous asset when unreferenced.
    pub async fn set_beatmap_cover(
        &self,
        beatmapset_id: u64,
        bytes: &[u8],
    ) -> Result<MediaAsset, MediaError> {
        let asset = self.upload(None, MediaKind::BeatmapCover, bytes).await?;
        let previous = self
            .repo
            .set_beatmap_cover(beatmapset_id, asset.id, Timestamp::now())
            .await?;
        if let Some(old) = previous {
            self.delete_if_unreferenced(old).await?;
        }
        Ok(asset)
    }

    /// Attach a beatmapset cover from an uploaded/local archive by bounded
    /// extraction of an authorized image entry.
    pub async fn set_beatmap_cover_from_archive(
        &self,
        beatmapset_id: u64,
        archive_bytes: &[u8],
    ) -> Result<MediaAsset, MediaError> {
        let image_bytes = extract_cover_from_archive(archive_bytes, &self.config)?;
        self.set_beatmap_cover(beatmapset_id, &image_bytes).await
    }

    /// Remove a beatmapset cover reference.
    pub async fn remove_beatmap_cover(&self, beatmapset_id: u64) -> Result<(), MediaError> {
        if let Some(old) = self.repo.remove_beatmap_cover(beatmapset_id).await? {
            self.delete_if_unreferenced(old).await?;
        }
        Ok(())
    }

    /// Attach a new artwork image to a news post (v0.10.0), replacing the
    /// previous artwork and cleaning it up when unreferenced.
    pub async fn set_news_art(
        &self,
        owner_id: Option<UserId>,
        post_id: u64,
        bytes: &[u8],
    ) -> Result<(MediaAsset, NewsPost), MediaError> {
        let asset = self.upload(owner_id, MediaKind::NewsArtwork, bytes).await?;
        let Some(existing) = self.news.find_news_post(post_id).await? else {
            let _ = self.delete_asset(asset.id).await;
            return Err(MediaError::NotFound);
        };
        let previous = existing.art_media_id;
        let mut updated = existing;
        updated.art_media_id = Some(asset.id);
        updated.updated_at = Timestamp::now();
        let saved = match self.news.save_news_post(&updated).await {
            Ok(Some(saved)) => saved,
            Ok(None) => {
                let _ = self.delete_asset(asset.id).await;
                return Err(MediaError::NotFound);
            }
            Err(err) => {
                let _ = self.delete_asset(asset.id).await;
                return Err(MediaError::from(err));
            }
        };
        if let Some(old) = previous {
            self.delete_if_unreferenced(old).await?;
        }
        Ok((asset, saved))
    }

    /// Remove artwork from a news post and clean up the old asset when
    /// unreferenced.
    pub async fn remove_news_art(&self, post_id: u64) -> Result<NewsPost, MediaError> {
        let Some(existing) = self.news.find_news_post(post_id).await? else {
            return Err(MediaError::NotFound);
        };
        let previous = existing.art_media_id;
        let mut updated = existing;
        updated.art_media_id = None;
        updated.updated_at = Timestamp::now();
        let saved = self
            .news
            .save_news_post(&updated)
            .await?
            .ok_or(MediaError::NotFound)?;
        if let Some(old) = previous {
            self.delete_if_unreferenced(old).await?;
        }
        Ok(saved)
    }

    /// Beatmapset cover metadata lookup (public).
    pub async fn beatmap_cover(
        &self,
        beatmapset_id: u64,
    ) -> Result<Option<MediaAsset>, MediaError> {
        let Some(id) = self.repo.get_beatmap_cover(beatmapset_id).await? else {
            return Ok(None);
        };
        Ok(self.repo.find_media_asset(id).await?)
    }

    /// Batch beatmapset cover lookup (search/list rendering).
    pub async fn beatmap_covers(
        &self,
        beatmapset_ids: &[u64],
    ) -> Result<HashMap<u64, MediaAsset>, MediaError> {
        let refs = self.repo.get_beatmap_covers(beatmapset_ids).await?;
        let mut out = HashMap::new();
        for (set_id, media_id) in refs {
            if let Some(asset) = self.repo.find_media_asset(media_id).await? {
                out.insert(set_id, asset);
            }
        }
        Ok(out)
    }

    /// Delete an asset if it has no live references. Returns whether it was
    /// deleted.
    pub async fn delete_if_unreferenced(&self, id: MediaId) -> Result<bool, MediaError> {
        if self.repo.media_reference_count(id).await? > 0 {
            return Ok(false);
        }
        self.delete_asset(id).await
    }

    /// Unconditionally remove blobs + metadata for an asset (internal; only
    /// after reference checks when the asset may be live).
    async fn delete_asset(&self, id: MediaId) -> Result<bool, MediaError> {
        self.blobs.delete_media_blobs(id).await?;
        Ok(self.repo.delete_media_asset(id).await?)
    }

    /// Bounded orphan cleanup: delete unreferenced assets older than the
    /// configured grace period. Safe to run concurrently with uploads.
    pub async fn cleanup_orphans(&self, now: Timestamp) -> Result<u64, MediaError> {
        let cutoff = Timestamp::from_unix(now.unix() - self.config.orphan_grace_secs.max(0));
        let orphans = self.repo.list_unreferenced_media(cutoff, 100).await?;
        let mut deleted = 0;
        for asset in orphans {
            if self.delete_if_unreferenced(asset.id).await? {
                deleted += 1;
            }
        }
        Ok(deleted)
    }
}

struct ProcessedImage {
    format: ImageFormat,
    width: u32,
    height: u32,
    sha256: String,
    original: Vec<u8>,
    thumb: Vec<u8>,
}

fn process_image(
    bytes: &[u8],
    kind: MediaKind,
    config: &MediaConfig,
) -> Result<ProcessedImage, MediaError> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| MediaError::InvalidImage)?;
    let input_format = reader.format().ok_or(MediaError::UnsupportedFormat)?;
    if !matches!(
        input_format,
        CodecFormat::Jpeg | CodecFormat::Png | CodecFormat::WebP
    ) {
        return Err(MediaError::UnsupportedFormat);
    }
    let max_alloc = config.max_source_pixels.saturating_mul(8).max(1024 * 1024);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(config.max_source_side);
    limits.max_image_height = Some(config.max_source_side);
    limits.max_alloc = Some(max_alloc);
    reader.limits(limits);
    let decoded = reader.decode().map_err(|_| MediaError::InvalidImage)?;
    let (src_w, src_h) = (decoded.width(), decoded.height());
    if src_w == 0 || src_h == 0 {
        return Err(MediaError::InvalidImage);
    }
    if u64::from(src_w).saturating_mul(u64::from(src_h)) > config.max_source_pixels {
        return Err(MediaError::DimensionsTooLarge);
    }
    let (max_edge_w, max_edge_h, thumb_edge) = kind.dimensions();
    let output_format = if input_format == CodecFormat::Png || decoded.color().has_alpha() {
        ImageFormat::Png
    } else {
        ImageFormat::Jpeg
    };
    let original_img = fit_within(&decoded, max_edge_w, max_edge_h);
    let thumb_img = fit_edge(&decoded, thumb_edge);
    let original = encode_normalized(&original_img, output_format)?;
    let thumb = encode_normalized(&thumb_img, output_format)?;
    let sha256 = hex::encode(Sha256::digest(&original));
    Ok(ProcessedImage {
        format: output_format,
        width: original_img.width(),
        height: original_img.height(),
        sha256,
        original,
        thumb,
    })
}

fn fit_within(image: &DynamicImage, max_w: u32, max_h: u32) -> DynamicImage {
    let (w, h) = (image.width(), image.height());
    if w <= max_w && h <= max_h {
        return image.clone();
    }
    let scale = (max_w as f64 / w as f64).min(max_h as f64 / h as f64);
    let nw = ((w as f64 * scale).round() as u32).max(1);
    let nh = ((h as f64 * scale).round() as u32).max(1);
    image.resize_exact(nw, nh, image::imageops::FilterType::Lanczos3)
}

fn fit_edge(image: &DynamicImage, edge: u32) -> DynamicImage {
    fit_within(image, edge, edge)
}

fn encode_normalized(image: &DynamicImage, format: ImageFormat) -> Result<Vec<u8>, MediaError> {
    let mut out = Cursor::new(Vec::new());
    match format {
        ImageFormat::Jpeg => {
            let rgb = image.to_rgb8();
            let mut encoder = JpegEncoder::new_with_quality(&mut out, 86);
            encoder
                .encode_image(&rgb)
                .map_err(|_| MediaError::InvalidImage)?;
        }
        ImageFormat::Png => {
            image
                .write_to(&mut out, CodecFormat::Png)
                .map_err(|_| MediaError::InvalidImage)?;
        }
    }
    Ok(out.into_inner())
}

/// Bounded extraction of the first usable cover image from an untrusted
/// `.osz`/zip archive. Archive entries are never written to disk and names
/// containing traversal components are rejected; entry count and
/// uncompressed sizes are strictly bounded.
pub fn extract_cover_from_archive(
    archive_bytes: &[u8],
    config: &MediaConfig,
) -> Result<Vec<u8>, MediaError> {
    if archive_bytes.len() > config.max_upload_bytes {
        return Err(MediaError::TooLarge {
            max: config.max_upload_bytes,
        });
    }
    let mut archive = zip::ZipArchive::new(Cursor::new(archive_bytes))
        .map_err(|_| MediaError::InvalidArchive("not a valid zip archive".to_owned()))?;
    archive
        .validate_header_consistency()
        .map_err(|_| MediaError::InvalidArchive("archive headers are inconsistent".to_owned()))?;
    if archive.len() > config.max_archive_entries {
        return Err(MediaError::InvalidArchive(format!(
            "archive has too many entries (max {})",
            config.max_archive_entries
        )));
    }
    let mut candidates: Vec<(usize, String)> = Vec::new();
    for index in 0..archive.len() {
        let entry = archive
            .by_index(index)
            .map_err(|_| MediaError::InvalidArchive("unreadable archive entry".to_owned()))?;
        if !entry.is_file() {
            continue;
        }
        let name = entry
            .name()
            .map_err(|_| MediaError::InvalidArchive("invalid archive entry name".to_owned()))?
            .into_owned();
        if !safe_archive_entry_name(&name) {
            return Err(MediaError::InvalidArchive(
                "archive entry name is not safe".to_owned(),
            ));
        }
        if is_image_name(&name) {
            candidates.push((index, name));
        }
    }
    if candidates.is_empty() {
        return Err(MediaError::NoCoverInArchive);
    }
    // Prefer conventional cover/background names, otherwise first image.
    candidates.sort_by_key(|(_, name)| {
        let lower = name.to_ascii_lowercase();
        let rank = if lower.contains("cover") || lower.contains("background") {
            0
        } else {
            1
        };
        (rank, lower.clone())
    });
    for (index, _) in candidates {
        let entry = archive
            .by_index(index)
            .map_err(|_| MediaError::InvalidArchive("unreadable archive entry".to_owned()))?;
        let declared = entry.size();
        if declared > config.max_archive_entry_bytes as u64 {
            continue;
        }
        let mut data = Vec::new();
        let mut limited = entry.take(config.max_archive_entry_bytes as u64 + 1);
        limited
            .read_to_end(&mut data)
            .map_err(|_| MediaError::InvalidArchive("entry decompression failed".to_owned()))?;
        if data.len() > config.max_archive_entry_bytes {
            return Err(MediaError::TooLarge {
                max: config.max_archive_entry_bytes,
            });
        }
        if process_image(&data, MediaKind::BeatmapCover, config).is_ok() {
            return Ok(data);
        }
    }
    Err(MediaError::NoCoverInArchive)
}

fn safe_archive_entry_name(name: &str) -> bool {
    if name.is_empty() || name.len() > 512 || name.starts_with('/') || name.contains('\\') {
        return false;
    }
    for part in name.split('/') {
        if part.is_empty() || part == "." || part == ".." {
            return false;
        }
        if part.contains('\0') || part.contains(':') {
            return false;
        }
    }
    true
}

fn is_image_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".jpg")
        || lower.ends_with(".jpeg")
        || lower.ends_with(".png")
        || lower.ends_with(".webp")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn png_bytes(width: u32, height: u32) -> Vec<u8> {
        let mut image = image::RgbImage::new(width, height);
        for (x, y, pixel) in image.enumerate_pixels_mut() {
            *pixel = image::Rgb([(x % 255) as u8, (y % 255) as u8, 128]);
        }
        let mut out = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(image)
            .write_to(&mut out, CodecFormat::Png)
            .unwrap();
        out.into_inner()
    }

    fn jpeg_with_fake_exif(width: u32, height: u32) -> Vec<u8> {
        let mut image = image::RgbImage::new(width, height);
        for pixel in image.pixels_mut() {
            *pixel = image::Rgb([80, 120, 200]);
        }
        let mut plain = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(image)
            .write_to(&mut plain, CodecFormat::Jpeg)
            .unwrap();
        let bytes = plain.into_inner();
        // Insert a fake APP1 "Exif" segment carrying GPS-looking text right
        // after SOI; a re-encoding pipeline must not preserve it.
        let payload = b"Exif\0\0GPSLatitude=51.5074;GPSLongitude=-0.1278";
        let mut out = Vec::with_capacity(bytes.len() + payload.len() + 4);
        out.extend_from_slice(&bytes[..2]);
        out.extend_from_slice(&[0xFF, 0xE1]);
        out.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
        out.extend_from_slice(payload);
        out.extend_from_slice(&bytes[2..]);
        out
    }

    fn zip_with_entries(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for (name, data) in entries {
            writer.start_file(*name, options).unwrap();
            writer.write_all(data).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    #[test]
    fn normalizes_images_resizes_and_strips_metadata() {
        let config = MediaConfig::default();
        let src = jpeg_with_fake_exif(900, 600);
        assert!(src.windows(4).any(|window| window == b"Exif"));
        let processed = process_image(&src, MediaKind::Avatar, &config).unwrap();
        assert_eq!(processed.format, ImageFormat::Jpeg);
        assert_eq!((processed.width, processed.height), (512, 341));
        assert!(!processed
            .original
            .windows(4)
            .any(|window| window == b"Exif"));
        let original = image::load_from_memory(&processed.original).unwrap();
        assert_eq!((original.width(), original.height()), (512, 341));
        let thumb = image::load_from_memory(&processed.thumb).unwrap();
        assert_eq!((thumb.width(), thumb.height()), (128, 85));
        assert_eq!(processed.sha256.len(), 64);
    }

    #[test]
    fn rejects_unsupported_oversized_and_corrupt_images() {
        let mut config = MediaConfig::default();
        // Unsupported format (BMP bytes).
        let bmp = b"BM\x00\x00\x00\x00\x00\x00\x00\x00";
        assert!(matches!(
            process_image(bmp, MediaKind::Avatar, &config),
            Err(MediaError::UnsupportedFormat)
        ));
        assert!(matches!(
            process_image(b"not an image", MediaKind::Avatar, &config),
            Err(MediaError::InvalidImage | MediaError::UnsupportedFormat)
        ));
        // Source pixel limit.
        config.max_source_pixels = 100;
        let png = png_bytes(30, 30);
        assert!(matches!(
            process_image(&png, MediaKind::Avatar, &config),
            Err(MediaError::DimensionsTooLarge)
        ));
        // Source side limit is enforced by the decoder limits as well.
        config.max_source_pixels = 24_000_000;
        config.max_source_side = 20;
        assert!(matches!(
            process_image(&png, MediaKind::Avatar, &config),
            Err(MediaError::InvalidImage)
        ));
    }

    #[test]
    fn archive_extraction_is_bounded_and_rejects_unsafe_entries() {
        let config = MediaConfig::default();
        let png = png_bytes(64, 64);
        let archive =
            zip_with_entries(&[("map/readme.txt", b"hello"), ("map/background.png", &png)]);
        let extracted = extract_cover_from_archive(&archive, &config).unwrap();
        assert_eq!(extracted, png);

        let traversal = zip_with_entries(&[("../cover.png", &png)]);
        assert!(matches!(
            extract_cover_from_archive(&traversal, &config),
            Err(MediaError::InvalidArchive(_))
        ));
        let absolute = zip_with_entries(&[("/cover.png", &png)]);
        assert!(matches!(
            extract_cover_from_archive(&absolute, &config),
            Err(MediaError::InvalidArchive(_))
        ));
        let no_image = zip_with_entries(&[("audio.mp3", b"not an image")]);
        assert!(matches!(
            extract_cover_from_archive(&no_image, &config),
            Err(MediaError::NoCoverInArchive)
        ));
        let mut limited = config.clone();
        limited.max_archive_entries = 1;
        assert!(matches!(
            extract_cover_from_archive(&archive, &limited),
            Err(MediaError::InvalidArchive(_))
        ));
        let mut small = config.clone();
        small.max_archive_entry_bytes = 10;
        assert!(matches!(
            extract_cover_from_archive(&archive, &small),
            Err(MediaError::NoCoverInArchive)
        ));
    }
}
