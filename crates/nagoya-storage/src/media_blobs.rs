//! Media blob store adapters (v0.10.0): local filesystem (self-hosting
//! default) and in-memory (tests). Object/S3-compatible storage can
//! implement the same `MediaBlobStore` port without touching the media
//! service or gateways.
//!
//! Filesystem safety:
//! - Storage paths are derived only from the server-assigned numeric
//!   media ID + variant + normalized extension; client filenames are never
//!   used.
//! - Writes use a temp file in the target directory + rename (atomic,
//!   concurrent-safe; readers never see partial blobs).
//! - Deletion confines itself to the numeric asset directory under root.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use async_trait::async_trait;
use nagoya_core::ports::{MediaBlobStore, StorageError};
use nagoya_domain::{ImageFormat, MediaId, MediaVariant};

fn err(message: impl std::fmt::Display) -> StorageError {
    StorageError::Other(message.to_string())
}

fn asset_dir(root: &Path, id: MediaId) -> Result<PathBuf, StorageError> {
    if id.0 == 0 {
        return Err(StorageError::Other("invalid media id 0".to_owned()));
    }
    Ok(root.join(id.0.to_string()))
}

fn blob_path(
    root: &Path,
    id: MediaId,
    variant: MediaVariant,
    format: ImageFormat,
) -> Result<PathBuf, StorageError> {
    Ok(asset_dir(root, id)?.join(format!("{}.{}", variant.as_str(), format.extension())))
}

/// Local filesystem media blob store.
#[derive(Debug)]
pub struct FileMediaBlobStore {
    root: PathBuf,
}

impl FileMediaBlobStore {
    /// Open (creating if needed) the store rooted at `root` and sweep stale
    /// temporary files left by interrupted writes.
    pub fn open(root: &Path) -> Result<Self, StorageError> {
        std::fs::create_dir_all(root)
            .map_err(|e| err(format!("media directory {}: {e}", root.display())))?;
        let store = Self {
            root: root.to_path_buf(),
        };
        store.sweep_temp_files()?;
        Ok(store)
    }

    fn sweep_temp_files(&self) -> Result<(), StorageError> {
        let entries = std::fs::read_dir(&self.root).map_err(|e| err(format!("media dir: {e}")))?;
        for entry in entries.flatten() {
            if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                continue;
            }
            let Ok(dir) = std::fs::read_dir(entry.path()) else {
                continue;
            };
            for file in dir.flatten() {
                if file.file_name().to_string_lossy().contains(".tmp-") {
                    let _ = std::fs::remove_file(file.path());
                }
            }
        }
        Ok(())
    }
}

async fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), StorageError> {
    let parent = path
        .parent()
        .ok_or_else(|| StorageError::Other("invalid media path".to_owned()))?;
    std::fs::create_dir_all(parent).map_err(|e| err(format!("media dir: {e}")))?;
    let temp = parent.join(format!(".tmp-{}-{}", std::process::id(), unique_suffix()));
    let result = (|| -> Result<(), StorageError> {
        let mut file =
            std::fs::File::create(&temp).map_err(|e| err(format!("media write: {e}")))?;
        file.write_all(bytes)
            .map_err(|e| err(format!("media write: {e}")))?;
        file.sync_all()
            .map_err(|e| err(format!("media sync: {e}")))?;
        std::fs::rename(&temp, path).map_err(|e| err(format!("media rename: {e}")))?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

fn unique_suffix() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    COUNTER.fetch_add(1, Ordering::Relaxed)
}

#[async_trait]
impl MediaBlobStore for FileMediaBlobStore {
    async fn put_media_blob(
        &self,
        id: MediaId,
        variant: MediaVariant,
        format: ImageFormat,
        bytes: &[u8],
    ) -> Result<(), StorageError> {
        let path = blob_path(&self.root, id, variant, format)?;
        write_atomic(&path, bytes).await
    }

    async fn get_media_blob(
        &self,
        id: MediaId,
        variant: MediaVariant,
        format: ImageFormat,
    ) -> Result<Option<Vec<u8>>, StorageError> {
        let path = blob_path(&self.root, id, variant, format)?;
        match std::fs::read(&path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(err(format!("media read: {e}"))),
        }
    }

    async fn delete_media_blobs(&self, id: MediaId) -> Result<(), StorageError> {
        let dir = asset_dir(&self.root, id)?;
        match std::fs::remove_dir_all(&dir) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(err(format!("media delete: {e}"))),
        }
    }
}

/// In-memory media blob store for tests and ephemeral development.
#[derive(Default)]
pub struct MemoryMediaBlobStore {
    blobs: Mutex<HashMap<(u64, &'static str), Vec<u8>>>,
}

impl MemoryMediaBlobStore {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl MediaBlobStore for MemoryMediaBlobStore {
    async fn put_media_blob(
        &self,
        id: MediaId,
        variant: MediaVariant,
        _format: ImageFormat,
        bytes: &[u8],
    ) -> Result<(), StorageError> {
        if id.0 == 0 {
            return Err(StorageError::Other("invalid media id 0".to_owned()));
        }
        self.blobs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert((id.0, variant.as_str()), bytes.to_vec());
        Ok(())
    }

    async fn get_media_blob(
        &self,
        id: MediaId,
        variant: MediaVariant,
        _format: ImageFormat,
    ) -> Result<Option<Vec<u8>>, StorageError> {
        Ok(self
            .blobs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&(id.0, variant.as_str()))
            .cloned())
    }

    async fn delete_media_blobs(&self, id: MediaId) -> Result<(), StorageError> {
        let mut blobs = self.blobs.lock().unwrap_or_else(|e| e.into_inner());
        blobs.remove(&(id.0, MediaVariant::Original.as_str()));
        blobs.remove(&(id.0, MediaVariant::Thumb.as_str()));
        Ok(())
    }
}
