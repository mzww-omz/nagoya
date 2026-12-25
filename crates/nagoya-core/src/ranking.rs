//! The ranking application service: leaderboards, personal bests,
//! player statistics and global rankings over the score repository.
//!
//! Thin orchestration over the `ScoreRepository` port; all ordering,
//! pagination and aggregation policy lives in `nagoya-ranking` and the
//! domain crates.

use std::sync::Arc;

use nagoya_domain::{
    BeatmapId, PlayerStatistics, RankingCategory, RankingPartition, Ruleset, Score, Timestamp,
    UserId,
};
use nagoya_ranking::{
    best_per_beatmap, weighted_accuracy, weighted_pp, LeaderboardQuery, Page, PageError,
    PageRequest, GLOBAL_BEST_LIMIT,
};
use thiserror::Error;

use crate::ports::{GlobalRankingSort, ScoreRepository, StorageError, UserScoresQuery};

/// Ranking query failures.
#[derive(Debug, Error)]
pub enum RankingError {
    #[error("storage failure: {0}")]
    Storage(#[from] StorageError),
    #[error("ranking category {category:?} is not enabled for ruleset {ruleset:?}")]
    UnsupportedCategory {
        category: RankingCategory,
        ruleset: Ruleset,
    },
    #[error("invalid page request: {0}")]
    InvalidPage(#[from] PageError),
}

/// A leaderboard entry with its position.
#[derive(Debug, Clone)]
pub struct LeaderboardEntry {
    /// 1-based position within the leaderboard.
    pub position: u32,
    pub score: Score,
}

/// The ranking service.
pub struct RankingService {
    scores: Arc<dyn ScoreRepository>,
}

impl RankingService {
    /// Create the service over the score repository.
    pub fn new(scores: Arc<dyn ScoreRepository>) -> Self {
        Self { scores }
    }

    /// The beatmap leaderboard for a bucket, with 1-based positions.
    pub async fn leaderboard(
        &self,
        beatmap_id: BeatmapId,
        ruleset: Ruleset,
        category: RankingCategory,
        partition: RankingPartition,
        page: PageRequest,
    ) -> Result<Page<LeaderboardEntry>, RankingError> {
        if !category.supports(ruleset) {
            return Err(RankingError::UnsupportedCategory { category, ruleset });
        }
        let query = LeaderboardQuery {
            beatmap_id,
            ruleset,
            category,
            partition,
            page,
        };
        let result = self.scores.leaderboard(&query).await?;
        let offset = result.offset;
        let items = result
            .items
            .into_iter()
            .enumerate()
            .map(|(i, score)| LeaderboardEntry {
                position: offset + i as u32 + 1,
                score,
            })
            .collect();
        Ok(Page::of(items, result.total, page))
    }

    /// The player's best competitive score on a beatmap in a bucket.
    pub async fn player_best(
        &self,
        user_id: UserId,
        beatmap_id: BeatmapId,
        ruleset: Ruleset,
        category: RankingCategory,
        partition: RankingPartition,
    ) -> Result<Option<Score>, RankingError> {
        if !category.supports(ruleset) {
            return Err(RankingError::UnsupportedCategory { category, ruleset });
        }
        Ok(self
            .scores
            .player_best(user_id, beatmap_id, ruleset, category, partition)
            .await?)
    }

    /// The player's best competitive score on a beatmap together with
    /// its 1-based position in the full leaderboard ordering.
    pub async fn player_best_with_rank(
        &self,
        user_id: UserId,
        beatmap_id: BeatmapId,
        ruleset: Ruleset,
        category: RankingCategory,
        partition: RankingPartition,
    ) -> Result<Option<(Score, u32)>, RankingError> {
        if !category.supports(ruleset) {
            return Err(RankingError::UnsupportedCategory { category, ruleset });
        }
        Ok(self
            .scores
            .player_best_with_rank(user_id, beatmap_id, ruleset, category, partition)
            .await?)
    }

    /// The player's statistics in a bucket.
    pub async fn player_statistics(
        &self,
        user_id: UserId,
        ruleset: Ruleset,
        category: RankingCategory,
        partition: RankingPartition,
    ) -> Result<Option<PlayerStatistics>, RankingError> {
        if !category.supports(ruleset) {
            return Err(RankingError::UnsupportedCategory { category, ruleset });
        }
        Ok(self
            .scores
            .player_statistics(user_id, ruleset, category, partition)
            .await?)
    }

    /// The global ranking within a bucket (players with a weighted pp
    /// total), paginated.
    pub async fn global_ranking(
        &self,
        ruleset: Ruleset,
        category: RankingCategory,
        partition: RankingPartition,
        page: PageRequest,
    ) -> Result<Page<PlayerStatistics>, RankingError> {
        if !category.supports(ruleset) {
            return Err(RankingError::UnsupportedCategory { category, ruleset });
        }
        Ok(self
            .scores
            .global_ranking(ruleset, category, partition, page)
            .await?)
    }

    /// The global ranking within a bucket with an explicit sort column
    /// (v0.5.0, lazer rankings endpoint).
    pub async fn global_ranking_sorted(
        &self,
        ruleset: Ruleset,
        category: RankingCategory,
        partition: RankingPartition,
        sort: GlobalRankingSort,
        page: PageRequest,
    ) -> Result<Page<PlayerStatistics>, RankingError> {
        if !category.supports(ruleset) {
            return Err(RankingError::UnsupportedCategory { category, ruleset });
        }
        Ok(self
            .scores
            .global_ranking_sorted(ruleset, category, partition, sort, page)
            .await?)
    }

    /// The global ranking within a bucket filtered to users who selected
    /// the given country (v0.9.1: storage-level pushdown; pagination and
    /// totals are computed within the filtered set). Entries keep their
    /// stored `global_rank`; the country-specific position is the
    /// 1-based index in the filtered ordering.
    pub async fn global_ranking_sorted_in_country(
        &self,
        ruleset: Ruleset,
        category: RankingCategory,
        partition: RankingPartition,
        sort: GlobalRankingSort,
        country: nagoya_domain::CountryCode,
        page: PageRequest,
    ) -> Result<Page<PlayerStatistics>, RankingError> {
        if !category.supports(ruleset) {
            return Err(RankingError::UnsupportedCategory { category, ruleset });
        }
        Ok(self
            .scores
            .global_ranking_sorted_in_country(ruleset, category, partition, sort, country, page)
            .await?)
    }

    /// All-scores grade counts + maximum combo for one player bucket
    /// (v0.10.0). Computed by storage from every eligible score; never a
    /// best/latest sample.
    pub async fn player_extra_statistics(
        &self,
        user_id: UserId,
        ruleset: Ruleset,
        category: RankingCategory,
        partition: RankingPartition,
    ) -> Result<crate::ports::PlayerExtraStatistics, RankingError> {
        if !category.supports(ruleset) {
            return Err(RankingError::UnsupportedCategory { category, ruleset });
        }
        Ok(self
            .scores
            .player_extra_statistics(user_id, ruleset, category, partition)
            .await?)
    }

    /// Country-filtered performance rank for a user (v0.10.0).
    pub async fn country_rank(
        &self,
        user_id: UserId,
        ruleset: Ruleset,
        category: RankingCategory,
        partition: RankingPartition,
    ) -> Result<Option<u32>, RankingError> {
        if !category.supports(ruleset) {
            return Err(RankingError::UnsupportedCategory { category, ruleset });
        }
        Ok(self
            .scores
            .country_rank(user_id, ruleset, category, partition)
            .await?)
    }

    /// All player statistics rows for a bucket (rank-history snapshots,
    /// v0.10.0), ordered by performance rank.
    pub async fn all_player_statistics(
        &self,
        ruleset: Ruleset,
        category: RankingCategory,
        partition: RankingPartition,
    ) -> Result<Vec<PlayerStatistics>, RankingError> {
        if !category.supports(ruleset) {
            return Err(RankingError::UnsupportedCategory { category, ruleset });
        }
        Ok(self
            .scores
            .all_player_statistics(ruleset, category, partition)
            .await?)
    }

    /// A per-user score listing (v0.5.0): best / recent / firsts /
    /// pinned over the score repository.
    pub async fn user_scores(&self, query: &UserScoresQuery) -> Result<Page<Score>, RankingError> {
        if !query.category.supports(query.ruleset) {
            return Err(RankingError::UnsupportedCategory {
                category: query.category,
                ruleset: query.ruleset,
            });
        }
        Ok(self.scores.user_scores(query).await?)
    }

    /// Pin or unpin a score for its owner (v0.5.0). Returns `Ok(false)`
    /// when the score does not exist or belongs to another user — the
    /// repository enforces the ownership check.
    pub async fn set_score_pinned(
        &self,
        user_id: UserId,
        score_id: nagoya_domain::ScoreId,
        pinned: bool,
    ) -> Result<bool, RankingError> {
        Ok(self
            .scores
            .set_score_pinned(user_id, score_id, pinned)
            .await?)
    }

    /// Whether the user has pinned the score (v0.5.0).
    pub async fn score_pinned(
        &self,
        user_id: UserId,
        score_id: nagoya_domain::ScoreId,
    ) -> Result<bool, RankingError> {
        Ok(self.scores.score_pinned(user_id, score_id).await?)
    }

    /// The 1-based leaderboard position of a competitive score
    /// (v0.5.0, score details `rank_global`); `Ok(None)` when the
    /// score is unknown or not competitive.
    pub async fn score_position(
        &self,
        score_id: nagoya_domain::ScoreId,
    ) -> Result<Option<u32>, RankingError> {
        Ok(self.scores.score_position(score_id).await?)
    }

    /// Look up a stored score by ID (v0.5.0, score details and pin
    /// endpoints).
    pub async fn find_score(
        &self,
        score_id: nagoya_domain::ScoreId,
    ) -> Result<Option<Score>, RankingError> {
        Ok(self.scores.find_score(score_id).await?)
    }

    /// Rebuild every statistics row of a bucket from the stored scores
    /// (v0.4.1, administrative recalculation).
    ///
    /// Reproducible: the result is a pure function of the stored scores
    /// and the pinned aggregation policy (`nagoya_ranking`), so running
    /// it repeatedly converges to the same state and repairs any drift
    /// caused by interrupted updates. The replacement is transactional
    /// at the adapter (`replace_bucket_statistics`).
    ///
    /// The recomputation mirrors the incremental path in
    /// `ScoreService::stats_update` exactly: counters aggregate over all
    /// accepted scores; weighted totals use the player's best score per
    /// beatmap (at most [`GLOBAL_BEST_LIMIT`] considered) with the
    /// pinned 0.95ⁱ weighting — computed for Vanilla only, since Relax
    /// and Autopilot have no performance model (their weighted totals
    /// stay zero, as in the incremental path).
    ///
    /// Global ranks follow the incremental semantics: 1 + the number of
    /// other players in the bucket with a strictly higher weighted pp.
    pub async fn recalculate_bucket(
        &self,
        ruleset: Ruleset,
        category: RankingCategory,
        partition: RankingPartition,
    ) -> Result<RecalculateReport, RankingError> {
        if !category.supports(ruleset) {
            return Err(RankingError::UnsupportedCategory { category, ruleset });
        }
        let users = self
            .scores
            .users_with_scores(ruleset, category, partition)
            .await?;
        let now = Timestamp::now();
        let mut rows: Vec<PlayerStatistics> = Vec::with_capacity(users.len());
        for user_id in &users {
            let totals = self
                .scores
                .user_score_totals(*user_id, ruleset, category, partition)
                .await?;
            let (weighted_pp_value, weighted_accuracy_value) =
                if category == RankingCategory::Vanilla {
                    let bests = self
                        .scores
                        .player_bests(
                            *user_id,
                            ruleset,
                            category,
                            partition,
                            GLOBAL_BEST_LIMIT as u32,
                        )
                        .await?;
                    let bests = best_per_beatmap(bests, category);
                    let pps: Vec<f64> = bests
                        .iter()
                        .filter_map(|s| s.performance.as_ref().map(|p| p.pp))
                        .collect();
                    let accs: Vec<(f64, f64)> = bests
                        .iter()
                        .filter_map(|s| s.performance.as_ref().map(|p| (p.pp, s.accuracy_percent)))
                        .collect();
                    (weighted_pp(&pps), weighted_accuracy(&accs))
                } else {
                    (0.0, 0.0)
                };
            rows.push(PlayerStatistics {
                user_id: *user_id,
                ruleset,
                category,
                partition,
                play_count: totals.play_count,
                pass_count: totals.pass_count,
                ranked_score: totals.ranked_score,
                total_score: totals.total_score,
                weighted_pp: weighted_pp_value,
                weighted_accuracy: weighted_accuracy_value,
                global_rank: None, // assigned below
                updated_at: now,
            });
        }
        // Global ranks: 1 + players with a strictly higher weighted pp
        // (the incremental update's semantics; deterministic).
        let pps: Vec<f64> = rows.iter().map(|r| r.weighted_pp).collect();
        for (row, pp) in rows.iter_mut().zip(pps.iter()) {
            let higher = pps.iter().filter(|other| *other > pp).count();
            row.global_rank = Some(higher as u32 + 1);
        }
        self.scores
            .replace_bucket_statistics(ruleset, category, partition, &rows)
            .await?;
        Ok(RecalculateReport {
            ruleset,
            category,
            partition,
            users: rows.len() as u64,
        })
    }
}

/// The outcome of a bucket recalculation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecalculateReport {
    pub ruleset: Ruleset,
    pub category: RankingCategory,
    pub partition: RankingPartition,
    /// The number of player rows rebuilt.
    pub users: u64,
}
