//! The replay application service (v0.4.1): transport-independent
//! replay storage, metadata association and retrieval.
//!
//! Gateways (lazer spectator hub, future stable submission path, admin
//! tools) hand replay payloads to this service; it validates bounds,
//! stores the blob atomically through the [`ReplayBlobStore`] port,
//! and only then attaches the metadata to the score record — so
//! `has_replay` is never reported for a payload that was not durably
//! stored. Retrieval re-verifies blob existence and checksum at serve
//! time and re-synchronizes the score record when a blob is found
//! missing or corrupt.
//!
//! Evidence for the official flow (documented in
//! `docs/protocol/score-submission.md`): ppy/osu-server-spectator @
//! `69129dd` `ScoreUploader` writes the replay only after the API score
//! row exists, then marks `has_replay`; ppy/osu-web @ `110e9d0`
//! `ScoresController@download` serves `GET /api/v2/scores/{id}/download`
//! for scores with replays (404 otherwise). The lazer upload transport
//! itself (SignalR `/signalr/spectator` hub methods) is not implemented
//! in v0.4.1 — see the verification report.

use std::sync::Arc;

use nagoya_domain::{ReplayFormat, ReplayReference, ScoreId};
use thiserror::Error;

use crate::ports::{ReplayBlobStore, ScoreRepository, StorageError};

/// Maximum accepted replay payload size (bounded resources). Official
/// replays are far smaller; this bound rejects abusive uploads.
pub const MAX_REPLAY_BYTES: usize = 32 * 1024 * 1024;

/// Replay service failures.
#[derive(Debug, Error)]
pub enum ReplayError {
    #[error("replay payload exceeds the {MAX_REPLAY_BYTES} byte limit")]
    TooLarge,
    #[error("replay payload is empty")]
    Empty,
    #[error("score {0:?} not found")]
    ScoreNotFound(ScoreId),
    #[error("storage failure: {0}")]
    Storage(#[from] StorageError),
}

/// The replay service.
pub struct ReplayService {
    scores: Arc<dyn ScoreRepository>,
    blobs: Arc<dyn ReplayBlobStore>,
}

impl ReplayService {
    /// Create the service over its ports.
    pub fn new(scores: Arc<dyn ScoreRepository>, blobs: Arc<dyn ReplayBlobStore>) -> Self {
        Self { scores, blobs }
    }

    /// Attach a replay payload to a stored score.
    ///
    /// Ordering guarantee: the blob is written atomically and
    /// checksummed FIRST; the score metadata is updated only after the
    /// write succeeded. A failed write leaves the score without replay
    /// metadata (`has_replay` stays false).
    pub async fn attach_replay(
        &self,
        score_id: ScoreId,
        format: ReplayFormat,
        bytes: &[u8],
    ) -> Result<ReplayReference, ReplayError> {
        if bytes.len() > MAX_REPLAY_BYTES {
            return Err(ReplayError::TooLarge);
        }
        if bytes.is_empty() {
            return Err(ReplayError::Empty);
        }
        // The score must exist (ownership association).
        if self.scores.find_score(score_id).await?.is_none() {
            return Err(ReplayError::ScoreNotFound(score_id));
        }
        let stored = self.blobs.put_replay(score_id, format, bytes).await?;
        let reference = ReplayReference {
            score_id,
            format,
            storage_key: stored.storage_key,
            md5: stored.md5,
        };
        if !self.scores.set_score_replay(score_id, &reference).await? {
            // The score vanished between the check and the update;
            // remove the orphaned blob to keep storage clean.
            let _ = self.blobs.delete_replay(&reference.storage_key).await;
            return Err(ReplayError::ScoreNotFound(score_id));
        }
        Ok(reference)
    }

    /// Fetch a score's replay for download.
    ///
    /// Returns `Ok(None)` when the score has no replay. When metadata
    /// exists but the blob is missing or fails its checksum, the score
    /// record is re-synchronized (metadata cleared) and `Ok(None)` is
    /// returned — `has_replay` never stays true for an inaccessible or
    /// corrupt replay.
    pub async fn get_replay(
        &self,
        score_id: ScoreId,
    ) -> Result<Option<(ReplayReference, Vec<u8>)>, ReplayError> {
        let Some(score) = self.scores.find_score(score_id).await? else {
            return Err(ReplayError::ScoreNotFound(score_id));
        };
        let Some(reference) = score.replay else {
            return Ok(None);
        };
        match self
            .blobs
            .get_replay(&reference.storage_key, &reference.md5)
            .await?
        {
            Some(bytes) => Ok(Some((reference, bytes))),
            None => {
                // Missing or corrupt blob: clear the metadata so
                // has_replay stops claiming a replay that cannot be
                // served, and remove any corrupt remnant.
                let _ = self.scores.clear_score_replay(score_id).await;
                let _ = self.blobs.delete_replay(&reference.storage_key).await;
                Ok(None)
            }
        }
    }
}
