//! PostgreSQL implementation of `MediaRepository` (v0.10.0, migration 0019).

use std::collections::HashMap;

use async_trait::async_trait;
use nagoya_core::ports::{MediaRepository, StorageError};
use nagoya_domain::{
    ImageFormat, MediaAsset, MediaId, MediaKind, NewMediaAsset, Timestamp, UserId,
};
use sqlx::Row;

use crate::postgres::PostgresStorage;

fn err(e: impl std::fmt::Display) -> StorageError {
    StorageError::Other(e.to_string())
}

const COLUMNS: &str =
    "id, owner_id, kind, format, width, height, byte_size, sha256, created_at, updated_at";

fn map_row(row: &sqlx::postgres::PgRow) -> Result<MediaAsset, StorageError> {
    let invalid = |msg: &str| StorageError::Other(format!("invalid media row: {msg}"));
    let id: i64 = row.try_get("id").map_err(err)?;
    let owner_id: Option<i32> = row.try_get("owner_id").map_err(err)?;
    let kind: String = row.try_get("kind").map_err(err)?;
    let format: String = row.try_get("format").map_err(err)?;
    let width: i32 = row.try_get("width").map_err(err)?;
    let height: i32 = row.try_get("height").map_err(err)?;
    let byte_size: i64 = row.try_get("byte_size").map_err(err)?;
    let sha256: String = row.try_get("sha256").map_err(err)?;
    let created_at: i64 = row.try_get("created_at").map_err(err)?;
    let updated_at: i64 = row.try_get("updated_at").map_err(err)?;
    if id <= 0 || width <= 0 || height <= 0 || byte_size < 0 {
        return Err(invalid("non-positive value"));
    }
    Ok(MediaAsset {
        id: MediaId(u64::try_from(id).map_err(|_| invalid("id"))?),
        owner_id: owner_id.and_then(nagoya_domain::UserId::new),
        kind: MediaKind::parse(&kind).ok_or_else(|| invalid("kind"))?,
        format: ImageFormat::parse(&format).ok_or_else(|| invalid("format"))?,
        width: width as u32,
        height: height as u32,
        byte_size: byte_size as u64,
        sha256,
        created_at: Timestamp::from_unix(created_at),
        updated_at: Timestamp::from_unix(updated_at),
    })
}

#[async_trait]
impl MediaRepository for PostgresStorage {
    async fn user_media_usage(&self, owner_id: UserId) -> Result<(u64, u64), StorageError> {
        let row = sqlx::query(
            "SELECT COUNT(*) AS count, COALESCE(SUM(byte_size), 0)::bigint AS bytes
             FROM media_assets WHERE owner_id = $1",
        )
        .bind(owner_id.get())
        .fetch_one(self.pool())
        .await
        .map_err(err)?;
        let count: i64 = row.try_get("count").map_err(err)?;
        let bytes: i64 = row.try_get("bytes").map_err(err)?;
        Ok((count.max(0) as u64, bytes.max(0) as u64))
    }

    async fn total_media_usage(&self) -> Result<(u64, u64), StorageError> {
        let row = sqlx::query(
            "SELECT COUNT(*) AS count, COALESCE(SUM(byte_size), 0)::bigint AS bytes FROM media_assets",
        )
        .fetch_one(self.pool())
        .await
        .map_err(err)?;
        let count: i64 = row.try_get("count").map_err(err)?;
        let bytes: i64 = row.try_get("bytes").map_err(err)?;
        Ok((count.max(0) as u64, bytes.max(0) as u64))
    }

    async fn list_media_usage_by_owner(
        &self,
        limit: u32,
    ) -> Result<Vec<(UserId, u64, u64)>, StorageError> {
        let rows = sqlx::query(
            "SELECT owner_id, COUNT(*) AS count, COALESCE(SUM(byte_size), 0)::bigint AS bytes
             FROM media_assets WHERE owner_id IS NOT NULL
             GROUP BY owner_id ORDER BY bytes DESC, owner_id ASC LIMIT $1",
        )
        .bind(i64::from(limit))
        .fetch_all(self.pool())
        .await
        .map_err(err)?;
        let mut out = Vec::with_capacity(rows.len());
        for row in &rows {
            let owner_id: i32 = row.try_get("owner_id").map_err(err)?;
            let count: i64 = row.try_get("count").map_err(err)?;
            let bytes: i64 = row.try_get("bytes").map_err(err)?;
            let Some(owner) = UserId::new(owner_id) else {
                continue;
            };
            out.push((owner, count.max(0) as u64, bytes.max(0) as u64));
        }
        Ok(out)
    }

    async fn create_media_asset(&self, new: &NewMediaAsset) -> Result<MediaAsset, StorageError> {
        let row = sqlx::query(&format!(
            "INSERT INTO media_assets
             (owner_id, kind, format, width, height, byte_size, sha256, created_at, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
             RETURNING {COLUMNS}"
        ))
        .bind(new.owner_id.map(|id| id.get()))
        .bind(new.kind.as_str())
        .bind(new.format.as_str())
        .bind(i64::from(new.width))
        .bind(i64::from(new.height))
        .bind(i64::try_from(new.byte_size).map_err(err)?)
        .bind(&new.sha256)
        .bind(new.created_at.unix())
        .bind(new.updated_at.unix())
        .fetch_one(self.pool())
        .await
        .map_err(err)?;
        map_row(&row)
    }

    async fn find_media_asset(&self, id: MediaId) -> Result<Option<MediaAsset>, StorageError> {
        let row = sqlx::query(&format!("SELECT {COLUMNS} FROM media_assets WHERE id = $1"))
            .bind(i64::try_from(id.0).map_err(err)?)
            .fetch_optional(self.pool())
            .await
            .map_err(err)?;
        row.as_ref().map(map_row).transpose()
    }

    async fn delete_media_asset(&self, id: MediaId) -> Result<bool, StorageError> {
        let result = sqlx::query("DELETE FROM media_assets WHERE id = $1")
            .bind(i64::try_from(id.0).map_err(err)?)
            .execute(self.pool())
            .await
            .map_err(err)?;
        Ok(result.rows_affected() == 1)
    }

    async fn media_reference_count(&self, id: MediaId) -> Result<u64, StorageError> {
        let id = i64::try_from(id.0).map_err(err)?;
        let row = sqlx::query(
            "SELECT
                (SELECT COUNT(*) FROM users WHERE avatar_media_id = $1 OR profile_cover_media_id = $1)
              + (SELECT COUNT(*) FROM beatmapset_covers WHERE media_id = $1)
              + (SELECT COUNT(*) FROM news_posts WHERE art_media_id = $1) AS n",
        )
        .bind(id)
        .fetch_one(self.pool())
        .await
        .map_err(err)?;
        let count: i64 = row.try_get("n").map_err(err)?;
        Ok(u64::try_from(count).unwrap_or(0))
    }

    async fn list_unreferenced_media(
        &self,
        older_than: Timestamp,
        limit: u32,
    ) -> Result<Vec<MediaAsset>, StorageError> {
        let rows = sqlx::query(&format!(
            "SELECT {COLUMNS} FROM media_assets m
             WHERE m.created_at <= $1
               AND NOT EXISTS (SELECT 1 FROM users u WHERE u.avatar_media_id = m.id OR u.profile_cover_media_id = m.id)
               AND NOT EXISTS (SELECT 1 FROM beatmapset_covers c WHERE c.media_id = m.id)
               AND NOT EXISTS (SELECT 1 FROM news_posts n WHERE n.art_media_id = m.id)
             ORDER BY m.created_at ASC, m.id ASC
             LIMIT $2"
        ))
        .bind(older_than.unix())
        .bind(i64::from(limit.min(500)))
        .fetch_all(self.pool())
        .await
        .map_err(err)?;
        rows.iter().map(map_row).collect()
    }

    async fn get_beatmap_cover(&self, beatmapset_id: u64) -> Result<Option<MediaId>, StorageError> {
        let row = sqlx::query("SELECT media_id FROM beatmapset_covers WHERE beatmapset_id = $1")
            .bind(i64::try_from(beatmapset_id).map_err(err)?)
            .fetch_optional(self.pool())
            .await
            .map_err(err)?;
        row.map(|row| {
            row.try_get::<i64, _>("media_id")
                .map(|id| MediaId(id as u64))
                .map_err(err)
        })
        .transpose()
    }

    async fn get_beatmap_covers(
        &self,
        beatmapset_ids: &[u64],
    ) -> Result<HashMap<u64, MediaId>, StorageError> {
        if beatmapset_ids.is_empty() {
            return Ok(HashMap::new());
        }
        let ids: Vec<i64> = beatmapset_ids
            .iter()
            .filter_map(|id| i64::try_from(*id).ok())
            .collect();
        let rows = sqlx::query(
            "SELECT beatmapset_id, media_id FROM beatmapset_covers WHERE beatmapset_id = ANY($1)",
        )
        .bind(&ids)
        .fetch_all(self.pool())
        .await
        .map_err(err)?;
        let mut out = HashMap::new();
        for row in rows {
            let set_id: i64 = row.try_get("beatmapset_id").map_err(err)?;
            let media_id: i64 = row.try_get("media_id").map_err(err)?;
            out.insert(set_id as u64, MediaId(media_id as u64));
        }
        Ok(out)
    }

    async fn set_beatmap_cover(
        &self,
        beatmapset_id: u64,
        media_id: MediaId,
        updated_at: Timestamp,
    ) -> Result<Option<MediaId>, StorageError> {
        let mut tx = self.pool().begin().await.map_err(err)?;
        let set_id = i64::try_from(beatmapset_id).map_err(err)?;
        let previous = sqlx::query_scalar::<_, i64>(
            "SELECT media_id FROM beatmapset_covers WHERE beatmapset_id = $1 FOR UPDATE",
        )
        .bind(set_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(err)?;
        sqlx::query(
            "INSERT INTO beatmapset_covers (beatmapset_id, media_id, updated_at)
             VALUES ($1, $2, $3)
             ON CONFLICT (beatmapset_id) DO UPDATE
             SET media_id = EXCLUDED.media_id, updated_at = EXCLUDED.updated_at",
        )
        .bind(set_id)
        .bind(i64::try_from(media_id.0).map_err(err)?)
        .bind(updated_at.unix())
        .execute(&mut *tx)
        .await
        .map_err(err)?;
        tx.commit().await.map_err(err)?;
        Ok(previous.map(|id| MediaId(id as u64)))
    }

    async fn remove_beatmap_cover(
        &self,
        beatmapset_id: u64,
    ) -> Result<Option<MediaId>, StorageError> {
        let row = sqlx::query(
            "DELETE FROM beatmapset_covers WHERE beatmapset_id = $1 RETURNING media_id",
        )
        .bind(i64::try_from(beatmapset_id).map_err(err)?)
        .fetch_optional(self.pool())
        .await
        .map_err(err)?;
        row.map(|row| {
            row.try_get::<i64, _>("media_id")
                .map(|id| MediaId(id as u64))
                .map_err(err)
        })
        .transpose()
    }
}
