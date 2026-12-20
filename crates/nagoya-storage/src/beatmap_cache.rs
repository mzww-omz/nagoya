//! PostgreSQL implementation of the beatmap metadata cache port
//! (`nagoya-beatmaps::BeatmapCache`), feature `postgres`.

use async_trait::async_trait;
use nagoya_beatmaps::{BeatmapCache, BeatmapCacheError, CachedBeatmap};
use nagoya_domain::{BeatmapId, BeatmapMetadata, BeatmapStatus, BeatmapsetId, Ruleset, Timestamp};
use sqlx::Row;

use crate::postgres::{PostgresStorage, PostgresStorageError};

fn map_cache_row(row: &sqlx::postgres::PgRow) -> Result<CachedBeatmap, PostgresStorageError> {
    let beatmap_id: i64 = row.try_get("beatmap_id")?;
    let beatmapset_id: i64 = row.try_get("beatmapset_id")?;
    let md5: String = row.try_get("md5")?;
    let status_code: i32 = row.try_get("status")?;
    let ruleset_str: String = row.try_get("ruleset")?;
    let mapper: String = row.try_get("mapper")?;
    let title: String = row.try_get("title")?;
    let artist: String = row.try_get("artist")?;
    let version: String = row.try_get("version")?;
    let difficulty_rating: f64 = row.try_get("difficulty_rating")?;
    let hp_drain: f32 = row.try_get("hp_drain")?;
    let circle_size: f32 = row.try_get("circle_size")?;
    let overall_difficulty: f32 = row.try_get("overall_difficulty")?;
    let approach_rate: f32 = row.try_get("approach_rate")?;
    let last_updated: Option<i64> = row.try_get("last_updated")?;
    let ranked_date: Option<i64> = row.try_get("ranked_date")?;
    let cached_at: i64 = row.try_get("cached_at")?;

    let status = BeatmapStatus::from_official_code(status_code).ok_or_else(|| {
        PostgresStorageError::InvalidRow(format!("unknown beatmap status code {status_code}"))
    })?;
    let ruleset = Ruleset::from_lazer_short_name(&ruleset_str).ok_or_else(|| {
        PostgresStorageError::InvalidRow(format!("unknown ruleset {ruleset_str}"))
    })?;
    let beatmap_id = u64::try_from(beatmap_id).map_err(|_| {
        PostgresStorageError::InvalidRow(format!("negative beatmap_id {beatmap_id}"))
    })?;
    let beatmapset_id = u64::try_from(beatmapset_id).map_err(|_| {
        PostgresStorageError::InvalidRow(format!("negative beatmapset_id {beatmapset_id}"))
    })?;

    Ok(CachedBeatmap {
        metadata: BeatmapMetadata {
            beatmap_id: BeatmapId::new_trusted(beatmap_id),
            beatmapset_id: BeatmapsetId::new_trusted(beatmapset_id),
            md5,
            status,
            ruleset,
            mapper,
            title,
            artist,
            version,
            difficulty_rating,
            hp_drain,
            circle_size,
            overall_difficulty,
            approach_rate,
            last_updated: last_updated.map(Timestamp::from_unix),
            ranked_date: ranked_date.map(Timestamp::from_unix),
        },
        cached_at: Timestamp::from_unix(cached_at),
    })
}

impl From<PostgresStorageError> for BeatmapCacheError {
    fn from(e: PostgresStorageError) -> Self {
        BeatmapCacheError::Other(e.to_string())
    }
}

#[async_trait]
impl BeatmapCache for PostgresStorage {
    async fn get_by_id(&self, id: BeatmapId) -> Result<Option<CachedBeatmap>, BeatmapCacheError> {
        let row = sqlx::query("SELECT * FROM beatmap_cache WHERE beatmap_id = $1")
            .bind(id.get() as i64)
            .fetch_optional(self.pool())
            .await
            .map_err(PostgresStorageError::Database)?;
        row.as_ref()
            .map(map_cache_row)
            .transpose()
            .map_err(Into::into)
    }

    async fn get_by_md5(&self, md5: &str) -> Result<Option<CachedBeatmap>, BeatmapCacheError> {
        let row = sqlx::query("SELECT * FROM beatmap_cache WHERE md5 = $1")
            .bind(md5)
            .fetch_optional(self.pool())
            .await
            .map_err(PostgresStorageError::Database)?;
        row.as_ref()
            .map(map_cache_row)
            .transpose()
            .map_err(Into::into)
    }

    async fn put(&self, entry: &CachedBeatmap) -> Result<(), BeatmapCacheError> {
        let m = &entry.metadata;
        sqlx::query(
            "INSERT INTO beatmap_cache
                 (beatmap_id, beatmapset_id, md5, status, ruleset, mapper, title, artist,
                  version, difficulty_rating, hp_drain, circle_size, overall_difficulty,
                  approach_rate, last_updated, ranked_date, cached_at)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17)
             ON CONFLICT (beatmap_id) DO UPDATE SET
                  beatmapset_id = EXCLUDED.beatmapset_id,
                  md5 = EXCLUDED.md5,
                  status = EXCLUDED.status,
                  ruleset = EXCLUDED.ruleset,
                  mapper = EXCLUDED.mapper,
                  title = EXCLUDED.title,
                  artist = EXCLUDED.artist,
                  version = EXCLUDED.version,
                  difficulty_rating = EXCLUDED.difficulty_rating,
                  hp_drain = EXCLUDED.hp_drain,
                  circle_size = EXCLUDED.circle_size,
                  overall_difficulty = EXCLUDED.overall_difficulty,
                  approach_rate = EXCLUDED.approach_rate,
                  last_updated = EXCLUDED.last_updated,
                  ranked_date = EXCLUDED.ranked_date,
                  cached_at = EXCLUDED.cached_at",
        )
        .bind(m.beatmap_id.get() as i64)
        .bind(m.beatmapset_id.get() as i64)
        .bind(&m.md5)
        .bind(m.status.official_code())
        .bind(m.ruleset.lazer_short_name())
        .bind(&m.mapper)
        .bind(&m.title)
        .bind(&m.artist)
        .bind(&m.version)
        .bind(m.difficulty_rating)
        .bind(m.hp_drain)
        .bind(m.circle_size)
        .bind(m.overall_difficulty)
        .bind(m.approach_rate)
        .bind(m.last_updated.map(|t| t.unix()))
        .bind(m.ranked_date.map(|t| t.unix()))
        .bind(entry.cached_at.unix())
        .execute(self.pool())
        .await
        .map_err(PostgresStorageError::Database)?;
        Ok(())
    }

    async fn all(&self) -> Result<Vec<CachedBeatmap>, BeatmapCacheError> {
        let rows = sqlx::query("SELECT * FROM beatmap_cache")
            .fetch_all(self.pool())
            .await
            .map_err(PostgresStorageError::Database)?;
        rows.iter()
            .map(map_cache_row)
            .collect::<Result<Vec<_>, _>>()
            .map_err(Into::into)
    }
}
