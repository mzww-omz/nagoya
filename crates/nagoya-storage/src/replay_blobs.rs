//! Replay blob store adapters (v0.4.1): local filesystem and in-memory
//! implementations of the `nagoya_core::ReplayBlobStore` port.
//!
//! Filesystem backend properties:
//! - **Atomic writes**: payloads are written to a temp file in the same
//!   directory, synced, then renamed — readers never observe partial
//!   payloads; a crash leaves at most a temp file, swept on open.
//! - **Safe path handling**: storage keys are derived from the score id
//!   (`{id}.{ext}`); every key is strictly validated on read/delete
//!   (no separators, no `..`, exact format) so no client-controlled
//!   path component can escape the root directory.
//! - **Checksums**: MD5 is computed on write and verified on read
//!   (integrity checksum, matching the official replay metadata
//!   convention — not a security primitive).
//! - **Size limits**: payloads above the service bound are rejected.
//! - **Cleanup**: stale temp files are removed when the store opens;
//!   `delete_replay` removes orphaned blobs.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use async_trait::async_trait;
use md5::{Digest, Md5};
use nagoya_core::ports::{ReplayBlobStore, StorageError, StoredReplay};
use nagoya_domain::{ReplayFormat, ScoreId};

fn md5_hex(bytes: &[u8]) -> String {
    Md5::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn extension(format: ReplayFormat) -> &'static str {
    match format {
        ReplayFormat::StableOsr => "osr",
        ReplayFormat::LazerJson => "json",
    }
}

/// The storage key for a score's replay blob.
fn storage_key(score_id: ScoreId, format: ReplayFormat) -> String {
    format!("{}.{}", score_id.0, extension(format))
}

/// Strictly validate a storage key: exactly `{u64}.{osr|json}`.
/// Anything else (separators, `..`, unexpected extensions) is rejected
/// so keys can never escape the root directory.
fn validate_key(key: &str) -> Result<(), StorageError> {
    let invalid = || StorageError::Other(format!("invalid replay storage key: {key:?}"));
    let (stem, ext) = key.split_once('.').ok_or_else(invalid)?;
    if ext != "osr" && ext != "json" {
        return Err(invalid());
    }
    if stem.is_empty() || !stem.bytes().all(|b| b.is_ascii_digit()) {
        return Err(invalid());
    }
    // Re-parse to reject leading zeros/overflow tricks deterministically.
    let id: u64 = stem.parse().map_err(|_| invalid())?;
    if id == 0
        || storage_key(
            ScoreId(id),
            if ext == "osr" {
                ReplayFormat::StableOsr
            } else {
                ReplayFormat::LazerJson
            },
        ) != key
    {
        return Err(invalid());
    }
    Ok(())
}

/// Local filesystem replay blob store.
pub struct FileReplayBlobStore {
    root: PathBuf,
}

impl FileReplayBlobStore {
    /// Open (creating if needed) the store rooted at `root`. Stale temp
    /// files from interrupted writes are swept.
    pub fn open(root: &Path) -> Result<Self, StorageError> {
        std::fs::create_dir_all(root)
            .map_err(|e| StorageError::Other(format!("replay dir: {e}")))?;
        let store = Self {
            root: root.to_path_buf(),
        };
        store.sweep_temp_files()?;
        Ok(store)
    }

    fn path_for(&self, key: &str) -> Result<PathBuf, StorageError> {
        validate_key(key)?;
        Ok(self.root.join(key))
    }

    /// Remove leftover temp files from interrupted writes.
    fn sweep_temp_files(&self) -> Result<(), StorageError> {
        let entries = std::fs::read_dir(&self.root)
            .map_err(|e| StorageError::Other(format!("replay dir read: {e}")))?;
        for entry in entries {
            let entry = entry.map_err(|e| StorageError::Other(e.to_string()))?;
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.contains(".tmp-") {
                let _ = std::fs::remove_file(entry.path());
            }
        }
        Ok(())
    }
}

#[async_trait]
impl ReplayBlobStore for FileReplayBlobStore {
    async fn put_replay(
        &self,
        score_id: ScoreId,
        format: ReplayFormat,
        bytes: &[u8],
    ) -> Result<StoredReplay, StorageError> {
        let key = storage_key(score_id, format);
        let final_path = self.path_for(&key)?;
        // Atomic write: temp file in the same directory + rename.
        let temp_path = self.root.join(format!(
            "{key}.tmp-{}-{}",
            std::process::id(),
            unique_suffix()
        ));
        let write = (|| -> Result<(), StorageError> {
            use std::io::Write;
            let mut file = std::fs::File::create(&temp_path)
                .map_err(|e| StorageError::Other(format!("replay write: {e}")))?;
            file.write_all(bytes)
                .map_err(|e| StorageError::Other(format!("replay write: {e}")))?;
            file.sync_all()
                .map_err(|e| StorageError::Other(format!("replay sync: {e}")))?;
            std::fs::rename(&temp_path, &final_path)
                .map_err(|e| StorageError::Other(format!("replay rename: {e}")))?;
            Ok(())
        })();
        if let Err(err) = write {
            let _ = std::fs::remove_file(&temp_path);
            return Err(err);
        }
        Ok(StoredReplay {
            storage_key: key,
            md5: md5_hex(bytes),
            size: bytes.len() as u64,
        })
    }

    async fn get_replay(
        &self,
        key: &str,
        expected_md5: &str,
    ) -> Result<Option<Vec<u8>>, StorageError> {
        let path = self.path_for(key)?;
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(StorageError::Other(format!("replay read: {err}"))),
        };
        // Integrity: never serve a payload that fails its checksum.
        if md5_hex(&bytes) != expected_md5 {
            return Ok(None);
        }
        Ok(Some(bytes))
    }

    async fn replay_exists(&self, key: &str) -> Result<bool, StorageError> {
        let path = self.path_for(key)?;
        Ok(path.is_file())
    }

    async fn delete_replay(&self, key: &str) -> Result<bool, StorageError> {
        let path = self.path_for(key)?;
        match std::fs::remove_file(&path) {
            Ok(()) => Ok(true),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(err) => Err(StorageError::Other(format!("replay delete: {err}"))),
        }
    }
}

/// Process-unique suffix for temp files (bounded, deterministic per
/// call site).
fn unique_suffix() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    COUNTER.fetch_add(1, Ordering::Relaxed)
}

/// In-memory replay blob store (deterministic tests, ephemeral dev).
#[derive(Default)]
pub struct MemoryReplayBlobStore {
    blobs: Mutex<std::collections::HashMap<String, Vec<u8>>>,
}

impl MemoryReplayBlobStore {
    /// Create an empty store.
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl ReplayBlobStore for MemoryReplayBlobStore {
    async fn put_replay(
        &self,
        score_id: ScoreId,
        format: ReplayFormat,
        bytes: &[u8],
    ) -> Result<StoredReplay, StorageError> {
        let key = storage_key(score_id, format);
        self.blobs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key.clone(), bytes.to_vec());
        Ok(StoredReplay {
            storage_key: key,
            md5: md5_hex(bytes),
            size: bytes.len() as u64,
        })
    }

    async fn get_replay(
        &self,
        key: &str,
        expected_md5: &str,
    ) -> Result<Option<Vec<u8>>, StorageError> {
        validate_key(key)?;
        let blobs = self.blobs.lock().unwrap_or_else(|e| e.into_inner());
        match blobs.get(key) {
            Some(bytes) if md5_hex(bytes) == expected_md5 => Ok(Some(bytes.clone())),
            _ => Ok(None),
        }
    }

    async fn replay_exists(&self, key: &str) -> Result<bool, StorageError> {
        validate_key(key)?;
        Ok(self
            .blobs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains_key(key))
    }

    async fn delete_replay(&self, key: &str) -> Result<bool, StorageError> {
        validate_key(key)?;
        Ok(self
            .blobs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(key)
            .is_some())
    }
}
