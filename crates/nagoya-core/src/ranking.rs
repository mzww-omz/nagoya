//! The ranking application service: leaderboards, personal bests,
//! player statistics and global rankings over the score repository.
//!
//! Thin orchestration over the `ScoreRepository` port; all ordering,
//! pagination and aggregation policy lives in `nagoya-ranking` and the
//! domain crates.

use std::sync::Arc;

use nagoya_domain::{
    BeatmapId, PlayerStatistics, RankingCategory, RankingPartition, Ruleset, Score, UserId,
};
use nagoya_ranking::{LeaderboardQuery, Page, PageError, PageRequest};
use thiserror::Error;

use crate::ports::{ScoreRepository, StorageError};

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
}
