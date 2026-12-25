//! PostgreSQL implementation of the news repository port
//! (`nagoya_core::NewsRepository`), feature `postgres` (v0.8.0).
//!
//! Runtime-checked queries (no compile-time `DATABASE_URL`), matching
//! the workspace convention. The slug uniqueness is enforced by the
//! migration `0017_news.sql` unique constraint; duplicate inserts
//! surface the constraint name so the service can map them to
//! [`nagoya_core::NewsError::DuplicateSlug`].

use async_trait::async_trait;
use nagoya_core::{NewNewsPost, NewsPost, NewsRepository, StorageError};
use nagoya_domain::{MediaId, Timestamp, UserId};
use sqlx::Row;

use crate::postgres::PostgresStorage;

fn err(e: impl std::fmt::Display) -> StorageError {
    StorageError::Other(e.to_string())
}

fn map_news_row(row: &sqlx::postgres::PgRow) -> Result<NewsPost, StorageError> {
    let invalid = |msg: String| StorageError::Other(format!("invalid news post row: {msg}"));
    let id: i64 = row.try_get("id").map_err(err)?;
    let author_id: i32 = row.try_get("author_id").map_err(err)?;
    Ok(NewsPost {
        id: u64::try_from(id).map_err(|_| invalid("negative id".to_owned()))?,
        slug: row.try_get("slug").map_err(err)?,
        title: row.try_get("title").map_err(err)?,
        body: row.try_get("body").map_err(err)?,
        author_id: UserId::new_trusted(author_id),
        published_at: Timestamp::from_unix(row.try_get("published_at").map_err(err)?),
        updated_at: Timestamp::from_unix(row.try_get("updated_at").map_err(err)?),
        visible: row.try_get("visible").map_err(err)?,
        art_media_id: row
            .try_get::<Option<i64>, _>("art_media_id")
            .map_err(err)?
            .filter(|id| *id > 0)
            .map(|id| MediaId(id as u64)),
    })
}

const COLUMNS: &str =
    "id, slug, title, body, author_id, published_at, updated_at, visible, art_media_id";

#[async_trait]
impl NewsRepository for PostgresStorage {
    async fn create_news_post(&self, new: &NewNewsPost) -> Result<NewsPost, StorageError> {
        self.create_news_post_with_visibility(new, true).await
    }

    async fn create_news_post_with_visibility(
        &self,
        new: &NewNewsPost,
        visible: bool,
    ) -> Result<NewsPost, StorageError> {
        let row = sqlx::query(
            "INSERT INTO news_posts (slug, title, body, author_id, published_at, updated_at, visible) \
             VALUES ($1, $2, $3, $4, $5, $5, $6) \
             RETURNING id, slug, title, body, author_id, published_at, updated_at, visible, art_media_id",
        )
        .bind(&new.slug)
        .bind(&new.title)
        .bind(&new.body)
        .bind(new.author_id.get())
        .bind(new.published_at.unix())
        .bind(visible)
        .fetch_one(self.pool())
        .await
        .map_err(err)?;
        map_news_row(&row)
    }

    async fn save_news_post(&self, post: &NewsPost) -> Result<Option<NewsPost>, StorageError> {
        let row = sqlx::query(
            "UPDATE news_posts
             SET slug = $2, title = $3, body = $4, published_at = $5, updated_at = $6,
                 visible = $7, art_media_id = $8
             WHERE id = $1
             RETURNING id, slug, title, body, author_id, published_at, updated_at, visible, art_media_id",
        )
        .bind(i64::try_from(post.id).map_err(err)?)
        .bind(&post.slug)
        .bind(&post.title)
        .bind(&post.body)
        .bind(post.published_at.unix())
        .bind(post.updated_at.unix())
        .bind(post.visible)
        .bind(post.art_media_id.map(|id| id.0 as i64))
        .fetch_optional(self.pool())
        .await
        .map_err(err)?;
        row.as_ref().map(map_news_row).transpose()
    }

    async fn list_all_news(
        &self,
        limit: u32,
        before: Option<(i64, u64)>,
    ) -> Result<Vec<NewsPost>, StorageError> {
        let (before_at, before_id) = before.unzip();
        let rows = sqlx::query(&format!(
            "SELECT {COLUMNS} FROM news_posts
             WHERE ($1::BIGINT IS NULL OR (published_at, id) < ($1, $2))
             ORDER BY published_at DESC, id DESC
             LIMIT $3"
        ))
        .bind(before_at)
        .bind(before_id.map(|id| i64::try_from(id).unwrap_or(i64::MAX)))
        .bind(i64::from(limit))
        .fetch_all(self.pool())
        .await
        .map_err(err)?;
        rows.iter().map(map_news_row).collect()
    }

    async fn delete_news_post(&self, id: u64) -> Result<bool, StorageError> {
        let result = sqlx::query("DELETE FROM news_posts WHERE id = $1")
            .bind(i64::try_from(id).map_err(err)?)
            .execute(self.pool())
            .await
            .map_err(err)?;
        Ok(result.rows_affected() == 1)
    }

    async fn find_news_post(&self, id: u64) -> Result<Option<NewsPost>, StorageError> {
        let row = sqlx::query(&format!("SELECT {COLUMNS} FROM news_posts WHERE id = $1"))
            .bind(i64::try_from(id).map_err(err)?)
            .fetch_optional(self.pool())
            .await
            .map_err(err)?;
        row.as_ref().map(map_news_row).transpose()
    }

    async fn list_visible_news(
        &self,
        published_range: Option<(i64, i64)>,
        limit: u32,
        before: Option<(i64, u64)>,
    ) -> Result<Vec<NewsPost>, StorageError> {
        let (range_start, range_end) = published_range.unzip();
        let (before_at, before_id) = before.unzip();
        let rows = sqlx::query(&format!(
            "SELECT {COLUMNS} FROM news_posts \
             WHERE visible = TRUE \
             AND ($1::BIGINT IS NULL OR published_at >= $1) \
             AND ($2::BIGINT IS NULL OR published_at < $2) \
             AND ($3::BIGINT IS NULL OR (published_at, id) < ($3, $4)) \
             ORDER BY published_at DESC, id DESC \
             LIMIT $5"
        ))
        .bind(range_start)
        .bind(range_end)
        .bind(before_at)
        .bind(before_id.map(|id| i64::try_from(id).unwrap_or(i64::MAX)))
        .bind(i64::from(limit))
        .fetch_all(self.pool())
        .await
        .map_err(err)?;
        rows.iter().map(map_news_row).collect()
    }

    async fn news_years(&self) -> Result<Vec<i64>, StorageError> {
        // Year boundaries are computed in Rust (the service's
        // year_start_unix) rather than in SQL so the timezone semantics
        // stay identical across adapters: distinct (published_at)
        // values are mapped to years here.
        let rows = sqlx::query("SELECT DISTINCT published_at FROM news_posts WHERE visible = TRUE")
            .fetch_all(self.pool())
            .await
            .map_err(err)?;
        let mut years: Vec<i64> = rows
            .iter()
            .map(|row| {
                let at: i64 = row.try_get("published_at").map_err(err)?;
                Ok(Timestamp::from_unix(at).year())
            })
            .collect::<Result<Vec<i64>, StorageError>>()?;
        years.sort_unstable();
        years.dedup();
        years.reverse();
        Ok(years)
    }
}
