//! PostgreSQL implementation of `RankHistoryRepository` (v0.10.0).

use async_trait::async_trait;
use nagoya_core::ports::{RankHistoryRepository, StorageError};
use nagoya_domain::{
    RankHistoryPoint, RankingCategory, RankingPartition, Ruleset, Timestamp, UserId,
};
use sqlx::Row;

use crate::postgres::PostgresStorage;

fn err(e: impl std::fmt::Display) -> StorageError {
    StorageError::Other(e.to_string())
}

fn map_row(row: &sqlx::postgres::PgRow) -> Result<RankHistoryPoint, StorageError> {
    let user_id: i32 = row.try_get("user_id").map_err(err)?;
    let ruleset: String = row.try_get("ruleset").map_err(err)?;
    let category: String = row.try_get("category").map_err(err)?;
    let partition: String = row.try_get("partition").map_err(err)?;
    Ok(RankHistoryPoint {
        user_id: UserId::new(user_id).ok_or_else(|| err("invalid rank history user_id"))?,
        ruleset: Ruleset::from_lazer_short_name(&ruleset)
            .ok_or_else(|| err("invalid rank history ruleset"))?,
        category: RankingCategory::parse(&category)
            .ok_or_else(|| err("invalid rank history category"))?,
        partition: RankingPartition::parse(&partition)
            .ok_or_else(|| err("invalid rank history partition"))?,
        recorded_at: Timestamp::from_unix(row.try_get("recorded_at").map_err(err)?),
        global_rank: row.try_get::<i32, _>("global_rank").map_err(err)?.max(1) as u32,
        pp: row.try_get("pp").map_err(err)?,
        ranked_score: row.try_get("ranked_score").map_err(err)?,
        accuracy: row.try_get("accuracy").map_err(err)?,
    })
}

#[async_trait]
impl RankHistoryRepository for PostgresStorage {
    async fn record_rank_history(&self, points: &[RankHistoryPoint]) -> Result<u64, StorageError> {
        let mut tx = self.pool().begin().await.map_err(err)?;
        let mut inserted = 0u64;
        for point in points {
            let result = sqlx::query(
                "INSERT INTO rank_history
                 (user_id, ruleset, category, partition, recorded_at, global_rank, pp, ranked_score, accuracy)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
                 ON CONFLICT (user_id, ruleset, category, partition, recorded_at) DO NOTHING",
            )
            .bind(point.user_id.get())
            .bind(point.ruleset.lazer_short_name())
            .bind(point.category.as_str())
            .bind(point.partition.as_str())
            .bind(point.recorded_at.unix())
            .bind(i64::from(point.global_rank))
            .bind(point.pp)
            .bind(point.ranked_score)
            .bind(point.accuracy)
            .execute(&mut *tx)
            .await
            .map_err(err)?;
            inserted += result.rows_affected();
        }
        tx.commit().await.map_err(err)?;
        Ok(inserted)
    }

    async fn list_rank_history(
        &self,
        user_id: UserId,
        ruleset: Ruleset,
        category: RankingCategory,
        partition: RankingPartition,
        since: Option<i64>,
        limit: u32,
    ) -> Result<Vec<RankHistoryPoint>, StorageError> {
        let rows = sqlx::query(
            "SELECT user_id, ruleset, category, partition, recorded_at, global_rank, pp, ranked_score, accuracy
             FROM rank_history
             WHERE user_id = $1 AND ruleset = $2 AND category = $3 AND partition = $4
               AND ($5::BIGINT IS NULL OR recorded_at >= $5)
             ORDER BY recorded_at DESC
             LIMIT $6",
        )
        .bind(user_id.get())
        .bind(ruleset.lazer_short_name())
        .bind(category.as_str())
        .bind(partition.as_str())
        .bind(since)
        .bind(i64::from(limit))
        .fetch_all(self.pool())
        .await
        .map_err(err)?;
        rows.iter().map(map_row).collect()
    }

    async fn prune_rank_history(&self, before: Timestamp) -> Result<u64, StorageError> {
        let result = sqlx::query("DELETE FROM rank_history WHERE recorded_at < $1")
            .bind(before.unix())
            .execute(self.pool())
            .await
            .map_err(err)?;
        Ok(result.rows_affected())
    }
}
