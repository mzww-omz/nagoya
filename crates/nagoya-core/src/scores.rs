//! The score submission application service: the complete score
//! lifecycle orchestration shared by both gateways.
//!
//! Data flow (project requirements §8):
//!
//! ```text
//! gateway → ScoreService::submit → beatmap resolution (nagoya-beatmaps)
//!         → domain validation (nagoya-scoring)
//!         → performance calculation (nagoya-performance)
//!         → transactional persistence (ScoreRepository port)
//!         → derived statistics (nagoya-ranking aggregation)
//! ```
//!
//! All scoring and ranking business logic lives in the domain crates;
//! this service only orchestrates and never duplicates it.

use std::sync::Arc;

use nagoya_beatmaps::{BeatmapFileProvider, BeatmapLookupError, BeatmapProvider};
use nagoya_domain::{
    PerformanceAttributes, RankingCategory, RankingPartition, Score, ScoreId, UnrankedReason,
    UserId,
};
use nagoya_performance::{PerformanceCalculator, PerformanceRequest};
use nagoya_ranking::{best_per_beatmap, weighted_accuracy, weighted_pp, GLOBAL_BEST_LIMIT};
use nagoya_scoring::{validate_submission, ScoreRejection, ScoreSubmission};
use thiserror::Error;
use tracing::warn;

use crate::ports::{ScoreRecord, ScoreRepository, StatsUpdate, StorageError};

/// Submission failures.
#[derive(Debug, Error)]
pub enum SubmitError {
    #[error("the beatmap is unknown")]
    BeatmapUnknown,
    #[error("the beatmap provider is unavailable: {0}")]
    BeatmapUnavailable(String),
    #[error("submission rejected: {0}")]
    Rejected(#[from] ScoreRejection),
    #[error("storage failure: {0}")]
    Storage(#[from] StorageError),
}

/// The outcome of a submission.
#[derive(Debug, Clone)]
pub struct SubmitOutcome {
    /// The stored score (the existing score when `duplicate`).
    pub score: Score,
    /// True when this submission key was already recorded; the returned
    /// score is the originally stored one (idempotent replay).
    pub duplicate: bool,
}

/// The score lifecycle service.
pub struct ScoreService {
    scores: Arc<dyn ScoreRepository>,
    beatmaps: Arc<dyn BeatmapProvider>,
    files: Arc<dyn BeatmapFileProvider>,
    calculator: PerformanceCalculator,
}

impl ScoreService {
    /// Create the service over its ports.
    pub fn new(
        scores: Arc<dyn ScoreRepository>,
        beatmaps: Arc<dyn BeatmapProvider>,
        files: Arc<dyn BeatmapFileProvider>,
        calculator: PerformanceCalculator,
    ) -> Self {
        Self {
            scores,
            beatmaps,
            files,
            calculator,
        }
    }

    /// Submit a score through the complete lifecycle.
    ///
    /// Idempotent: replaying a submission key returns the originally
    /// stored score with `duplicate: true` instead of recording twice.
    pub async fn submit(
        &self,
        authenticated_user: UserId,
        submission: ScoreSubmission,
    ) -> Result<SubmitOutcome, SubmitError> {
        // Idempotency pre-check (the unique index is the final guard).
        if let Some(existing) = self
            .scores
            .find_by_submission_key(submission.user_id, &submission.submission_key)
            .await?
        {
            return Ok(SubmitOutcome {
                score: existing,
                duplicate: true,
            });
        }

        // Beatmap identity resolution by file checksum.
        let metadata = match self.beatmaps.beatmap_by_md5(&submission.beatmap_md5).await {
            Ok(metadata) => metadata,
            Err(BeatmapLookupError::Unknown) => return Err(SubmitError::BeatmapUnknown),
            Err(BeatmapLookupError::Unavailable(message)) => {
                return Err(SubmitError::BeatmapUnavailable(message))
            }
        };

        // Domain validation (ownership, identity, mods, statistics,
        // accuracy).
        let validated = validate_submission(&submission, &metadata, authenticated_user)
            .map_err(SubmitError::Rejected)?;

        // Build the domain score from the validated submission.
        let mut score = Score {
            id: ScoreId(0), // assigned by the adapter
            user_id: submission.user_id,
            beatmap_id: submission.beatmap_id,
            ruleset: submission.ruleset,
            mods: submission.mods.clone(),
            ranking_category: validated.ranking_category,
            client_kind: submission.client_kind.clone(),
            submission_key: submission.submission_key.clone(),
            counts: submission.counts,
            judgement_stats: submission.judgement_stats,
            grade: submission.grade,
            passed: submission.passed,
            perfect: submission.perfect,
            client_total_score: submission.total_score,
            client_accuracy: submission.client_accuracy,
            client_max_combo: submission.max_combo,
            accuracy_percent: validated.accuracy_percent,
            accuracy_source: validated.accuracy_source,
            competitive: validated.competitive,
            unranked_reason: validated.unranked_reason,
            performance: None,
            replay: None,
            submitted_at: submission.submitted_at,
        };

        // Performance calculation for competitive Vanilla scores. pp is
        // always server-computed; client-provided pp is never read.
        if score.competitive && score.ranking_category == RankingCategory::Vanilla {
            let calculated = match self.files.file_for(&metadata).await {
                Ok(bytes) => Some(self.calculator.calculate(&PerformanceRequest {
                    beatmap_bytes: &bytes,
                    ruleset: submission.ruleset,
                    mods: &submission.mods,
                    client_kind: &submission.client_kind,
                    counts: submission.counts,
                    max_combo: submission.max_combo,
                    total_score: submission.total_score,
                    accuracy_percent: validated.accuracy_percent,
                })),
                Err(err) => {
                    warn!(%err, "beatmap file unavailable for performance calculation");
                    None
                }
            };
            match calculated {
                Some(Ok(outcome)) => {
                    score.performance = Some(PerformanceAttributes {
                        pp: outcome.pp,
                        algorithm_version: outcome.algorithm_version,
                        inputs_digest: outcome.inputs_digest,
                    });
                }
                Some(Err(err)) => {
                    warn!(%err, "performance calculation failed; recording score as unranked");
                    score.competitive = false;
                    score.unranked_reason = Some(UnrankedReason::PerformanceUnavailable);
                }
                None => {
                    score.competitive = false;
                    score.unranked_reason = Some(UnrankedReason::PerformanceUnavailable);
                }
            }
        }

        // Derived statistics (weighted totals) before the atomic record.
        let stats = self.stats_update(&score).await?;

        // Transactional persistence.
        match self
            .scores
            .record_submission(&ScoreRecord { score, stats })
            .await
        {
            Ok(stored) => Ok(SubmitOutcome {
                score: stored,
                duplicate: false,
            }),
            Err(StorageError::DuplicateSubmission) => {
                // Lost an insert race with an identical submission:
                // return the originally stored score.
                let existing = self
                    .scores
                    .find_by_submission_key(submission.user_id, &submission.submission_key)
                    .await?
                    .ok_or_else(|| {
                        StorageError::Other(
                            "duplicate submission key but no stored score found".to_owned(),
                        )
                    })?;
                Ok(SubmitOutcome {
                    score: existing,
                    duplicate: true,
                })
            }
            Err(err) => Err(SubmitError::Storage(err)),
        }
    }

    /// Look up a stored score by ID (idempotent replay support for
    /// gateways).
    pub async fn find_score(
        &self,
        id: nagoya_domain::ScoreId,
    ) -> Result<Option<Score>, StorageError> {
        self.scores.find_score(id).await
    }

    /// Compute the statistics effects of a score, including recomputed
    /// weighted totals for competitive Vanilla scores.
    async fn stats_update(&self, score: &Score) -> Result<StatsUpdate, StorageError> {
        let partition = RankingPartition::of(&score.client_kind);
        let mut update = StatsUpdate {
            user_id: score.user_id,
            ruleset: score.ruleset,
            category: score.ranking_category,
            partition,
            play_count_delta: 1,
            pass_count_delta: i64::from(score.passed),
            ranked_score_delta: if score.competitive {
                score.client_total_score
            } else {
                0
            },
            total_score_delta: score.client_total_score,
            weighted_pp: None,
            weighted_accuracy: None,
        };
        if score.competitive
            && score.ranking_category == RankingCategory::Vanilla
            && score.performance.is_some()
        {
            // Recompute the player's weighted totals from their best
            // per-beatmap performances plus this score.
            let mut candidates = self
                .scores
                .player_bests(
                    score.user_id,
                    score.ruleset,
                    RankingCategory::Vanilla,
                    partition,
                    GLOBAL_BEST_LIMIT as u32,
                )
                .await?;
            candidates.push(score.clone());
            let bests = best_per_beatmap(candidates, RankingCategory::Vanilla);
            let pps: Vec<f64> = bests
                .iter()
                .filter_map(|s| s.performance.as_ref().map(|p| p.pp))
                .collect();
            let accs: Vec<(f64, f64)> = bests
                .iter()
                .filter_map(|s| s.performance.as_ref().map(|p| (p.pp, s.accuracy_percent)))
                .collect();
            update.weighted_pp = Some(weighted_pp(&pps));
            update.weighted_accuracy = Some(weighted_accuracy(&accs));
        }
        Ok(update)
    }
}
