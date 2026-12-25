//! Ranking history service (v0.10.0).
//!
//! Collects periodic, persistent snapshots of ranked players from the
//! existing `RankingService` / score repository. Only currently ranked
//! (weighted pp > 0), non-restricted players are recorded. Snapshots are
//! never backfilled or fabricated; history starts when collection starts.

use std::sync::Arc;

use nagoya_domain::{
    RankHistoryPoint, RankingCategory, RankingPartition, Ruleset, Timestamp, UserId,
};
use thiserror::Error;

use crate::ports::{RankHistoryRepository, StorageError, UserRepository};
use crate::ranking::RankingService;

#[derive(Debug, Error)]
pub enum RankHistoryError {
    #[error("storage failure: {0}")]
    Storage(#[from] StorageError),
    #[error("ranking failure: {0}")]
    Ranking(#[from] crate::RankingError),
}

/// Ranking history configuration.
#[derive(Debug, Clone, Copy)]
pub struct RankHistoryConfig {
    /// Retain snapshots for this many seconds (bounded storage growth).
    pub retention_secs: i64,
}

impl Default for RankHistoryConfig {
    fn default() -> Self {
        Self {
            retention_secs: 365 * 86_400,
        }
    }
}

pub struct RankHistoryService {
    ranking: Arc<RankingService>,
    history: Arc<dyn RankHistoryRepository>,
    users: Arc<dyn UserRepository>,
    config: RankHistoryConfig,
}

impl RankHistoryService {
    pub fn new(
        ranking: Arc<RankingService>,
        history: Arc<dyn RankHistoryRepository>,
        users: Arc<dyn UserRepository>,
        config: RankHistoryConfig,
    ) -> Self {
        Self {
            ranking,
            history,
            users,
            config,
        }
    }

    /// Record a snapshot for every ruleset (Vanilla / Lazer partition) at
    /// `now`, then prune points older than the retention window. Returns
    /// the number of newly inserted points.
    pub async fn snapshot(&self, now: Timestamp) -> Result<u64, RankHistoryError> {
        let mut points = Vec::new();
        for ruleset in Ruleset::ALL {
            let rows = self
                .ranking
                .all_player_statistics(ruleset, RankingCategory::Vanilla, RankingPartition::Lazer)
                .await?;
            // Restricted accounts are treated as nonexistent (ADR-0008):
            // filter them before assigning rank positions so snapshots
            // match the visible ordering (no gaps for restricted players).
            let mut visible = Vec::with_capacity(rows.len());
            for stats in rows {
                if stats.weighted_pp <= 0.0 {
                    continue;
                }
                match self.users.find_user_by_id(stats.user_id).await {
                    Ok(Some(stored)) if !stored.user.restricted => visible.push(stats),
                    _ => {}
                }
            }
            for (index, stats) in visible.iter().enumerate() {
                points.push(RankHistoryPoint {
                    user_id: stats.user_id,
                    ruleset,
                    category: RankingCategory::Vanilla,
                    partition: RankingPartition::Lazer,
                    recorded_at: now,
                    global_rank: index as u32 + 1,
                    pp: stats.weighted_pp,
                    ranked_score: stats.ranked_score,
                    accuracy: stats.weighted_accuracy,
                });
            }
        }
        let inserted = if points.is_empty() {
            0
        } else {
            self.history.record_rank_history(&points).await?
        };
        let cutoff = Timestamp::from_unix(now.unix() - self.config.retention_secs.max(0));
        self.history.prune_rank_history(cutoff).await?;
        Ok(inserted)
    }

    /// Chronological (oldest → newest) history points for one user.
    pub async fn history(
        &self,
        user_id: UserId,
        ruleset: Ruleset,
        since: Option<i64>,
        limit: u32,
    ) -> Result<Vec<RankHistoryPoint>, RankHistoryError> {
        let mut rows = self
            .history
            .list_rank_history(
                user_id,
                ruleset,
                RankingCategory::Vanilla,
                RankingPartition::Lazer,
                since,
                limit.clamp(1, 1000),
            )
            .await?;
        rows.reverse();
        Ok(rows)
    }
}
