//! News posts service (v0.8.0): operator-published announcements.
//!
//! Serves `GET /api/v2/news` (lazer client contract per ppy/osu @
//! `88a1332` `GetNewsRequest`/`GetNewsResponse`/`APINewsPost` and
//! ppy/osu-web @ `110e9d0` `NewsController`/`NewsPostTransformer`) and
//! the first-party web platform. Publishing is an operator action: the
//! server CLI (`nagoya publish-news`) enforces the acting moderator
//! privilege; the service itself validates the post and the author.
//!
//! Honest deviations from osu-web (documented in
//! `docs/protocol/lazer.md`):
//! - Bodies are stored and emitted as markdown; osu-web additionally
//    renders HTML (`content` include), which Nagoya does not produce.
//! - The listing cursor is a Nagoya-defined `(published_at, id)` pair
//!   instead of osu-web's opaque cursor string.
//! - `edit_url`/`first_image` are omitted (no wiki/integration exists);
//!   unset fields are omitted rather than fabricated.

use std::sync::Arc;

use nagoya_domain::{MediaId, Timestamp, UserId};
use thiserror::Error;

use crate::ports::{NewsRepository, StorageError, UserRepository};

/// A published news post.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewsPost {
    pub id: u64,
    pub slug: String,
    pub title: String,
    /// Markdown body.
    pub body: String,
    pub author_id: UserId,
    pub published_at: Timestamp,
    pub updated_at: Timestamp,
    pub visible: bool,
    /// Optional news artwork media asset (v0.10.0).
    pub art_media_id: Option<MediaId>,
}

/// The data required to publish a post. The ID is assigned by the
/// adapter.
#[derive(Debug, Clone)]
pub struct NewNewsPost {
    pub slug: String,
    pub title: String,
    pub body: String,
    pub author_id: UserId,
    pub published_at: Timestamp,
}

/// News failures.
#[derive(Debug, Error)]
pub enum NewsError {
    #[error("storage failure: {0}")]
    Storage(#[from] StorageError),
    #[error("unknown or restricted author")]
    UnknownAuthor,
    #[error("invalid post: {0}")]
    InvalidPost(String),
    #[error("a post with this slug already exists")]
    DuplicateSlug,
    #[error("news post not found")]
    NotFound,
}

/// Editable fields of a news post (v0.10.0 management API).
#[derive(Debug, Clone)]
pub struct UpdateNewsPost {
    pub slug: String,
    pub title: String,
    pub body: String,
    pub visible: bool,
}

/// Maximum title/body/slug lengths (bounded inputs).
pub const MAX_TITLE_LEN: usize = 255;
pub const MAX_BODY_LEN: usize = 64 * 1024;
pub const MAX_SLUG_LEN: usize = 128;

/// The news application service.
pub struct NewsService {
    news: Arc<dyn NewsRepository>,
    users: Arc<dyn UserRepository>,
}

impl NewsService {
    /// Create the service over the news repository and the user
    /// repository (author existence/restricted checks).
    pub fn new(news: Arc<dyn NewsRepository>, users: Arc<dyn UserRepository>) -> Self {
        Self { news, users }
    }

    /// Publish a visible post (existing CLI / v0.8.0 behavior). The caller
    /// is responsible for authorizing the acting moderator; the service
    /// validates the post content and that the author exists and is not
    /// restricted.
    pub async fn publish(&self, new: NewNewsPost) -> Result<NewsPost, NewsError> {
        self.create_post(new, true).await
    }

    /// Create a post as either a draft (`visible = false`) or published
    /// (`visible = true`), v0.10.0 management API.
    pub async fn create_post(
        &self,
        new: NewNewsPost,
        visible: bool,
    ) -> Result<NewsPost, NewsError> {
        let (slug, title, body) = validate_content(&new.slug, &new.title, &new.body)?;
        match self.users.find_user_by_id(new.author_id).await? {
            Some(user) if !user.user.restricted => {}
            _ => return Err(NewsError::UnknownAuthor),
        }
        let post = NewNewsPost {
            slug,
            title,
            body,
            author_id: new.author_id,
            published_at: new.published_at,
        };
        self.news
            .create_news_post_with_visibility(&post, visible)
            .await
            .map_err(map_duplicate)
    }

    /// Edit a post's content and visibility. Publishing a draft sets its
    /// `published_at` to `now`; edits to a published post preserve the
    /// original publish time. Returns the updated post.
    pub async fn update_post(
        &self,
        id: u64,
        update: UpdateNewsPost,
        now: Timestamp,
    ) -> Result<NewsPost, NewsError> {
        let existing = self
            .news
            .find_news_post(id)
            .await?
            .ok_or(NewsError::NotFound)?;
        let (slug, title, body) = validate_content(&update.slug, &update.title, &update.body)?;
        let mut post = existing.clone();
        post.slug = slug;
        post.title = title;
        post.body = body;
        post.visible = update.visible;
        if !existing.visible && update.visible {
            post.published_at = now;
        }
        post.updated_at = now;
        self.news
            .save_news_post(&post)
            .await
            .map_err(map_duplicate)?
            .ok_or(NewsError::NotFound)
    }

    /// Set or clear a post's artwork media reference (v0.10.0). The media
    /// service owns asset deletion; this only persists the reference.
    pub async fn set_artwork(
        &self,
        id: u64,
        art_media_id: Option<MediaId>,
        now: Timestamp,
    ) -> Result<NewsPost, NewsError> {
        let mut post = self
            .news
            .find_news_post(id)
            .await?
            .ok_or(NewsError::NotFound)?;
        post.art_media_id = art_media_id;
        post.updated_at = now;
        self.news
            .save_news_post(&post)
            .await?
            .ok_or(NewsError::NotFound)
    }

    /// Any post by ID (draft or published) for moderator management.
    pub async fn get_any(&self, id: u64) -> Result<Option<NewsPost>, NewsError> {
        Ok(self.news.find_news_post(id).await?)
    }

    /// All posts including drafts (moderator management listing).
    pub async fn list_all(
        &self,
        limit: u32,
        before: Option<(i64, u64)>,
    ) -> Result<Vec<NewsPost>, NewsError> {
        Ok(self.news.list_all_news(limit.clamp(1, 64), before).await?)
    }

    /// Permanently delete a post. Returns whether it existed.
    pub async fn delete_post(&self, id: u64) -> Result<bool, NewsError> {
        Ok(self.news.delete_news_post(id).await?)
    }

    /// Visible posts, newest first. `year` filters by publish year
    /// (UTC); `before` is an exclusive `(published_at, id)` cursor for
    /// pagination; `limit` is clamped to 1..=64.
    pub async fn list_visible(
        &self,
        year: Option<i64>,
        limit: u32,
        before: Option<(i64, u64)>,
    ) -> Result<Vec<NewsPost>, NewsError> {
        let range = year.map(|y| (year_start_unix(y), year_start_unix(y + 1)));
        Ok(self
            .news
            .list_visible_news(range, limit.clamp(1, 64), before)
            .await?)
    }

    /// One visible post by ID (`None` when missing or hidden).
    pub async fn get_visible(&self, id: u64) -> Result<Option<NewsPost>, NewsError> {
        Ok(self
            .news
            .find_news_post(id)
            .await?
            .filter(|post| post.visible))
    }

    /// Distinct publish years of visible posts, descending (sidebar).
    pub async fn years(&self) -> Result<Vec<i64>, NewsError> {
        Ok(self.news.news_years().await?)
    }
}

fn map_duplicate(err: StorageError) -> NewsError {
    match err {
        StorageError::Other(message) if message.contains("news_posts_slug_key") => {
            NewsError::DuplicateSlug
        }
        other => NewsError::Storage(other),
    }
}

fn validate_content(
    slug: &str,
    title: &str,
    body: &str,
) -> Result<(String, String, String), NewsError> {
    validate_slug(slug)?;
    let title = title.trim();
    if title.is_empty() || title.chars().count() > MAX_TITLE_LEN {
        return Err(NewsError::InvalidPost(format!(
            "title must be 1..={MAX_TITLE_LEN} characters"
        )));
    }
    let body = body.trim();
    if body.is_empty() || body.chars().count() > MAX_BODY_LEN {
        return Err(NewsError::InvalidPost(format!(
            "body must be 1..={MAX_BODY_LEN} characters"
        )));
    }
    Ok((slug.to_owned(), title.to_owned(), body.to_owned()))
}

/// Validate a slug: lowercase ASCII alphanumerics and hyphens,
/// 1..=128 chars, not starting or ending with a hyphen.
fn validate_slug(slug: &str) -> Result<(), NewsError> {
    let valid = !slug.is_empty()
        && slug.chars().count() <= MAX_SLUG_LEN
        && slug
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !slug.starts_with('-')
        && !slug.ends_with('-');
    if valid {
        Ok(())
    } else {
        Err(NewsError::InvalidPost(
            "slug must be 1..=128 lowercase alphanumerics and hyphens".to_owned(),
        ))
    }
}

/// Derive a slug from a title (lowercase, non-alphanumerics collapsed
/// to single hyphens, trimmed). Empty result means the title has no
/// usable characters.
pub fn slugify(title: &str) -> String {
    let mut slug = String::with_capacity(title.len());
    let mut last_was_hyphen = true; // trims leading hyphens
    for c in title.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
            last_was_hyphen = false;
        } else if !last_was_hyphen {
            slug.push('-');
            last_was_hyphen = true;
        }
    }
    while slug.ends_with('-') {
        slug.pop();
    }
    slug.chars().take(MAX_SLUG_LEN).collect()
}

/// Unix seconds at 00:00:00 UTC on January 1 of `year` (proleptic
/// Gregorian calendar; days-from-civil algorithm with Euclidean
/// division so pre-1970 years are handled correctly).
pub fn year_start_unix(year: i64) -> i64 {
    days_from_civil(year, 1, 1) * 86_400
}

/// Days since 1970-01-01 for a civil date (Howard Hinnant's
/// days-from-civil algorithm).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400); // [0, 399]
    let mp = (month + 9) % 12; // March-based month [0, 11]
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn year_start_unix_matches_known_epochs() {
        assert_eq!(year_start_unix(1970), 0);
        assert_eq!(year_start_unix(2000), 946_684_800);
        assert_eq!(year_start_unix(2026), 1_767_225_600);
        // Pre-1970 years stay negative and exact.
        assert_eq!(year_start_unix(1969), -31_536_000);
        assert_eq!(year_start_unix(1900), -2_208_988_800);
    }

    #[test]
    fn year_start_agrees_with_timestamp_year() {
        for year in [1970, 1999, 2024, 2026, 2100] {
            let start = year_start_unix(year);
            assert_eq!(Timestamp::from_unix(start).year(), year);
            assert_eq!(Timestamp::from_unix(start - 1).year(), year - 1);
        }
    }

    #[test]
    fn slugify_derives_clean_slugs() {
        assert_eq!(slugify("Hello, World!"), "hello-world");
        assert_eq!(
            slugify("  v0.8.0 — Web Foundation  "),
            "v0-8-0-web-foundation"
        );
        assert_eq!(slugify("---"), "");
        assert_eq!(slugify("Already-Slugged"), "already-slugged");
    }

    #[test]
    fn validate_slug_rejects_bad_shapes() {
        assert!(validate_slug("ok-slug-1").is_ok());
        assert!(validate_slug("").is_err());
        assert!(validate_slug("Upper").is_err());
        assert!(validate_slug("-lead").is_err());
        assert!(validate_slug("trail-").is_err());
        assert!(validate_slug("under_score").is_err());
    }
}
