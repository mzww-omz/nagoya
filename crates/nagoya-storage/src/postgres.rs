//! PostgreSQL storage adapter (SQLx, runtime-checked queries).
//!
//! The adapter runs the workspace `migrations/` directory on connect.
//! Queries are runtime-checked (no compile-time `DATABASE_URL` needed), so
//! the workspace builds anywhere; integration tests run against a real
//! PostgreSQL when `NAGOYA_TEST_DATABASE_URL` is set.

use async_trait::async_trait;
use nagoya_auth::TokenDigest;
use nagoya_core::ports::{
    NewSession, NewUser, SessionRepository, StorageError, StoredUser, UserRepository,
};
use nagoya_domain::{
    ClientKind, ClientPrivileges, CredentialKind, PlayerSession, SessionId, SessionState,
    Timestamp, User, UserId, Username,
};
use sqlx::postgres::PgPoolOptions;
use sqlx::{PgPool, Row};
use thiserror::Error;
use tracing::info;

/// Errors specific to the PostgreSQL adapter.
#[derive(Debug, Error)]
pub enum PostgresStorageError {
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
    #[error("migration failed: {0}")]
    Migrate(#[from] sqlx::migrate::MigrateError),
    #[error("stored row is invalid: {0}")]
    InvalidRow(String),
}

impl From<PostgresStorageError> for StorageError {
    fn from(e: PostgresStorageError) -> Self {
        StorageError::Other(e.to_string())
    }
}

/// A PostgreSQL-backed adapter implementing both core ports.
#[derive(Debug, Clone)]
pub struct PostgresStorage {
    pool: PgPool,
}

impl PostgresStorage {
    /// Connect to PostgreSQL and run pending migrations.
    pub async fn connect(database_url: &str) -> Result<Self, PostgresStorageError> {
        let pool = PgPoolOptions::new()
            .max_connections(8)
            .connect(database_url)
            .await?;
        sqlx::migrate!("../../migrations").run(&pool).await?;
        info!("postgres storage ready (migrations applied)");
        Ok(Self { pool })
    }

    /// Create an adapter over an existing pool, running migrations.
    pub async fn from_pool(pool: PgPool) -> Result<Self, PostgresStorageError> {
        sqlx::migrate!("../../migrations").run(&pool).await?;
        Ok(Self { pool })
    }

    /// Access the underlying pool (health checks, admin tooling).
    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// Check database connectivity.
    pub async fn ping(&self) -> Result<(), PostgresStorageError> {
        sqlx::query("SELECT 1").execute(&self.pool).await?;
        Ok(())
    }
}

fn map_user_row(row: &sqlx::postgres::PgRow) -> Result<StoredUser, PostgresStorageError> {
    let id: i32 = row.try_get("id")?;
    let username: String = row.try_get("username")?;
    let credential_kind: String = row.try_get("credential_kind")?;
    let privileges: i32 = row.try_get("privileges")?;
    let restricted: bool = row.try_get("restricted")?;
    let country_code: Option<String> = row.try_get("country_code")?;
    let avatar_media_id: Option<i64> = row.try_get("avatar_media_id")?;
    let profile_cover_media_id: Option<i64> = row.try_get("profile_cover_media_id")?;
    let media_id = |value: Option<i64>,
                    column: &str|
     -> Result<Option<nagoya_domain::MediaId>, PostgresStorageError> {
        match value {
            Some(id) if id > 0 => Ok(Some(nagoya_domain::MediaId(id as u64))),
            Some(_) => Err(PostgresStorageError::InvalidRow(format!(
                "invalid {column}"
            ))),
            None => Ok(None),
        }
    };
    let created_at: i64 = row.try_get("created_at")?;
    let credential_hash: String = row.try_get("credential_hash")?;

    let kind = CredentialKind::parse(&credential_kind).ok_or_else(|| {
        PostgresStorageError::InvalidRow(format!("unknown credential_kind {credential_kind}"))
    })?;
    let country = match country_code {
        Some(code) => Some(nagoya_domain::CountryCode::parse(&code).ok_or_else(|| {
            PostgresStorageError::InvalidRow(format!("invalid country_code {code}"))
        })?),
        None => None,
    };
    let user = User {
        id: UserId::new_trusted(id),
        username: Username::new_trusted(username),
        credential_kind: kind,
        privileges: ClientPrivileges(privileges as u8),
        restricted,
        country_code: country,
        avatar_media_id: media_id(avatar_media_id, "avatar_media_id")?,
        profile_cover_media_id: media_id(profile_cover_media_id, "profile_cover_media_id")?,
        created_at: Timestamp::from_unix(created_at),
    };
    Ok(StoredUser {
        user,
        credential_hash,
    })
}

fn map_session_row(row: &sqlx::postgres::PgRow) -> Result<PlayerSession, PostgresStorageError> {
    let id: i64 = row.try_get("id")?;
    let user_id: i32 = row.try_get("user_id")?;
    let client_kind: String = row.try_get("client_kind")?;
    let client_version: String = row.try_get("client_version")?;
    let state: String = row.try_get("state")?;
    let created_at: i64 = row.try_get("created_at")?;
    let last_seen_at: i64 = row.try_get("last_seen_at")?;
    let expires_at: i64 = row.try_get("expires_at")?;

    let client_kind = match client_kind.as_str() {
        "stable" => ClientKind::Stable {
            version: client_version,
        },
        "lazer" => ClientKind::Lazer {
            version: client_version,
        },
        other => {
            return Err(PostgresStorageError::InvalidRow(format!(
                "unknown client_kind {other}"
            )))
        }
    };
    let state = match state.as_str() {
        "active" => SessionState::Active,
        "revoked" => SessionState::Revoked,
        "expired" => SessionState::Expired,
        other => {
            return Err(PostgresStorageError::InvalidRow(format!(
                "unknown session state {other}"
            )))
        }
    };
    Ok(PlayerSession {
        id: SessionId(id as u64),
        user_id: UserId::new_trusted(user_id),
        client_kind,
        state,
        created_at: Timestamp::from_unix(created_at),
        last_seen_at: Timestamp::from_unix(last_seen_at),
        expires_at: Timestamp::from_unix(expires_at),
    })
}

fn client_kind_columns(kind: &ClientKind) -> (&'static str, &str) {
    match kind {
        ClientKind::Stable { version } => ("stable", version.as_str()),
        ClientKind::Lazer { version } => ("lazer", version.as_str()),
    }
}

fn session_state_str(state: SessionState) -> &'static str {
    match state {
        SessionState::Active => "active",
        SessionState::Revoked => "revoked",
        SessionState::Expired => "expired",
    }
}

#[async_trait]
impl UserRepository for PostgresStorage {
    async fn create_user(&self, new: &NewUser) -> Result<StoredUser, StorageError> {
        let row = sqlx::query(
            "INSERT INTO users (username, username_lower, credential_kind, credential_hash, created_at)
             VALUES ($1, $2, $3, $4, $5)
             RETURNING id, username, credential_kind, credential_hash, privileges, restricted, country_code, avatar_media_id, profile_cover_media_id, created_at",
        )
        .bind(&new.username)
        .bind(new.username.to_lowercase())
        .bind(new.credential_kind.as_str())
        .bind(&new.credential_hash)
        .bind(new.created_at.unix())
        .fetch_one(&self.pool)
        .await;
        match row {
            Ok(row) => Ok(map_user_row(&row).map_err(StorageError::from)?),
            Err(sqlx::Error::Database(db)) if db.is_unique_violation() => {
                Err(StorageError::DuplicateUsername)
            }
            Err(e) => Err(StorageError::Other(e.to_string())),
        }
    }

    async fn find_user_by_name(&self, username: &str) -> Result<Option<StoredUser>, StorageError> {
        let row = sqlx::query(
            "SELECT id, username, credential_kind, credential_hash, privileges, restricted, country_code, avatar_media_id, profile_cover_media_id, created_at
             FROM users WHERE username_lower = $1",
        )
        .bind(username.to_lowercase())
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| StorageError::Other(e.to_string()))?;
        row.as_ref()
            .map(map_user_row)
            .transpose()
            .map_err(StorageError::from)
    }

    async fn find_user_by_id(&self, id: UserId) -> Result<Option<StoredUser>, StorageError> {
        let row = sqlx::query(
            "SELECT id, username, credential_kind, credential_hash, privileges, restricted, country_code, avatar_media_id, profile_cover_media_id, created_at
             FROM users WHERE id = $1",
        )
        .bind(id.get())
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| StorageError::Other(e.to_string()))?;
        row.as_ref()
            .map(map_user_row)
            .transpose()
            .map_err(StorageError::from)
    }

    async fn search_users(
        &self,
        query: &str,
        limit: u32,
        offset: u32,
    ) -> Result<(Vec<nagoya_domain::User>, u64), StorageError> {
        let needle = query.to_lowercase();
        // POSITION/STARTS_WITH avoid LIKE-escaping concerns entirely.
        // Restricted accounts are treated as nonexistent (project policy).
        let rows = sqlx::query(
            "SELECT id, username, credential_kind, credential_hash, privileges, restricted, country_code, avatar_media_id, profile_cover_media_id, created_at
             FROM users
             WHERE restricted = FALSE AND POSITION($1 IN username_lower) > 0
             ORDER BY CASE
                        WHEN username_lower = $1 THEN 0
                        WHEN STARTS_WITH(username_lower, $1) THEN 1
                        ELSE 2
                      END,
                      username_lower ASC, id ASC
             LIMIT $2 OFFSET $3",
        )
        .bind(&needle)
        .bind(i64::from(limit))
        .bind(i64::from(offset))
        .fetch_all(&self.pool)
        .await
        .map_err(|e| StorageError::Other(e.to_string()))?;
        let total: i64 = sqlx::query(
            "SELECT COUNT(*) AS n FROM users
             WHERE restricted = FALSE AND POSITION($1 IN username_lower) > 0",
        )
        .bind(&needle)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| StorageError::Other(e.to_string()))?
        .try_get("n")
        .map_err(|e| StorageError::Other(e.to_string()))?;
        let users = rows
            .iter()
            .map(|row| map_user_row(row).map(|stored| stored.user))
            .collect::<Result<Vec<_>, _>>()
            .map_err(StorageError::from)?;
        Ok((users, total as u64))
    }

    async fn update_credential(
        &self,
        user_id: UserId,
        credential_hash: &str,
    ) -> Result<bool, StorageError> {
        let result = sqlx::query("UPDATE users SET credential_hash = $2 WHERE id = $1")
            .bind(user_id.get())
            .bind(credential_hash)
            .execute(&self.pool)
            .await
            .map_err(|e| StorageError::Other(e.to_string()))?;
        Ok(result.rows_affected() == 1)
    }

    async fn set_country(
        &self,
        user_id: UserId,
        country: Option<nagoya_domain::CountryCode>,
    ) -> Result<bool, StorageError> {
        let result = sqlx::query("UPDATE users SET country_code = $2 WHERE id = $1")
            .bind(user_id.get())
            .bind(country.map(|c| c.as_str().to_owned()))
            .execute(&self.pool)
            .await
            .map_err(|e| StorageError::Other(e.to_string()))?;
        Ok(result.rows_affected() == 1)
    }

    async fn set_avatar_media(
        &self,
        user_id: UserId,
        media_id: Option<nagoya_domain::MediaId>,
    ) -> Result<bool, StorageError> {
        let result = sqlx::query("UPDATE users SET avatar_media_id = $2 WHERE id = $1")
            .bind(user_id.get())
            .bind(media_id.map(|id| id.0 as i64))
            .execute(&self.pool)
            .await
            .map_err(|e| StorageError::Other(e.to_string()))?;
        Ok(result.rows_affected() == 1)
    }

    async fn set_profile_cover_media(
        &self,
        user_id: UserId,
        media_id: Option<nagoya_domain::MediaId>,
    ) -> Result<bool, StorageError> {
        let result = sqlx::query("UPDATE users SET profile_cover_media_id = $2 WHERE id = $1")
            .bind(user_id.get())
            .bind(media_id.map(|id| id.0 as i64))
            .execute(&self.pool)
            .await
            .map_err(|e| StorageError::Other(e.to_string()))?;
        Ok(result.rows_affected() == 1)
    }
}

#[async_trait]
impl SessionRepository for PostgresStorage {
    async fn create_session(&self, new: &NewSession) -> Result<PlayerSession, StorageError> {
        let (kind, version) = client_kind_columns(&new.client_kind);
        let row = sqlx::query(
            "INSERT INTO sessions (user_id, client_kind, client_version, token_digest, refresh_token_digest, state, created_at, last_seen_at, expires_at)
             VALUES ($1, $2, $3, $4, $5, 'active', $6, $6, $7)
             RETURNING id, user_id, client_kind, client_version, state, created_at, last_seen_at, expires_at",
        )
        .bind(new.user_id.get())
        .bind(kind)
        .bind(version)
        .bind(new.token_digest.0.as_slice())
        .bind(new.refresh_token_digest.map(|d| d.0.to_vec()))
        .bind(new.created_at.unix())
        .bind(new.expires_at.unix())
        .fetch_one(&self.pool)
        .await
        .map_err(|e| StorageError::Other(e.to_string()))?;
        map_session_row(&row).map_err(StorageError::from)
    }

    async fn find_session_by_digest(
        &self,
        digest: &TokenDigest,
    ) -> Result<Option<PlayerSession>, StorageError> {
        let row = sqlx::query(
            "SELECT id, user_id, client_kind, client_version, state, created_at, last_seen_at, expires_at
             FROM sessions WHERE token_digest = $1",
        )
        .bind(digest.0.as_slice())
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| StorageError::Other(e.to_string()))?;
        row.as_ref()
            .map(map_session_row)
            .transpose()
            .map_err(StorageError::from)
    }

    async fn find_session_by_refresh_digest(
        &self,
        digest: &TokenDigest,
    ) -> Result<Option<PlayerSession>, StorageError> {
        let row = sqlx::query(
            "SELECT id, user_id, client_kind, client_version, state, created_at, last_seen_at, expires_at
             FROM sessions WHERE refresh_token_digest = $1",
        )
        .bind(digest.0.as_slice())
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| StorageError::Other(e.to_string()))?;
        row.as_ref()
            .map(map_session_row)
            .transpose()
            .map_err(StorageError::from)
    }

    async fn rotate_session_tokens(
        &self,
        id: SessionId,
        expected_refresh_digest: Option<TokenDigest>,
        access_digest: TokenDigest,
        refresh_digest: Option<TokenDigest>,
        expires_at: Timestamp,
    ) -> Result<bool, StorageError> {
        // Compare-and-swap: rotate only while the session is active and
        // the presented refresh digest still matches, so concurrent use
        // of the same refresh token is detected (exactly one rotation
        // wins).
        let result = sqlx::query(
            "UPDATE sessions SET token_digest = $2, refresh_token_digest = $3, expires_at = $4, last_seen_at = $5
             WHERE id = $1 AND state = 'active'
               AND refresh_token_digest IS NOT DISTINCT FROM $6",
        )
        .bind(id.0 as i64)
        .bind(access_digest.0.as_slice())
        .bind(refresh_digest.map(|d| d.0.to_vec()))
        .bind(expires_at.unix())
        .bind(Timestamp::now().unix())
        .bind(expected_refresh_digest.map(|d| d.0.to_vec()))
        .execute(&self.pool)
        .await
        .map_err(|e| StorageError::Other(e.to_string()))?;
        Ok(result.rows_affected() == 1)
    }

    async fn touch_session(&self, id: SessionId, at: Timestamp) -> Result<(), StorageError> {
        sqlx::query("UPDATE sessions SET last_seen_at = $2 WHERE id = $1")
            .bind(id.0 as i64)
            .bind(at.unix())
            .execute(&self.pool)
            .await
            .map_err(|e| StorageError::Other(e.to_string()))?;
        Ok(())
    }

    async fn set_session_state(
        &self,
        id: SessionId,
        state: SessionState,
    ) -> Result<(), StorageError> {
        sqlx::query("UPDATE sessions SET state = $2 WHERE id = $1")
            .bind(id.0 as i64)
            .bind(session_state_str(state))
            .execute(&self.pool)
            .await
            .map_err(|e| StorageError::Other(e.to_string()))?;
        Ok(())
    }

    async fn delete_expired_sessions(&self, now: Timestamp) -> Result<u64, StorageError> {
        let result = sqlx::query("DELETE FROM sessions WHERE expires_at <= $1")
            .bind(now.unix())
            .execute(&self.pool)
            .await
            .map_err(|e| StorageError::Other(e.to_string()))?;
        Ok(result.rows_affected())
    }

    async fn list_sessions_by_user(
        &self,
        user_id: UserId,
        limit: u32,
    ) -> Result<Vec<PlayerSession>, StorageError> {
        let rows = sqlx::query(
            "SELECT id, user_id, client_kind, client_version, state, created_at, last_seen_at, expires_at \
             FROM sessions WHERE user_id = $1 \
             ORDER BY created_at DESC, id DESC LIMIT $2",
        )
        .bind(user_id.get() as i64)
        .bind(limit as i64)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| StorageError::Other(e.to_string()))?;
        rows.iter()
            .map(map_session_row)
            .collect::<Result<Vec<_>, _>>()
            .map_err(StorageError::from)
    }

    async fn revoke_all_user_sessions(&self, user_id: UserId) -> Result<u64, StorageError> {
        let result = sqlx::query(
            "UPDATE sessions SET state = 'revoked' WHERE user_id = $1 AND state = 'active'",
        )
        .bind(user_id.get() as i64)
        .execute(&self.pool)
        .await
        .map_err(|e| StorageError::Other(e.to_string()))?;
        Ok(result.rows_affected())
    }

    async fn find_session_by_id(
        &self,
        id: SessionId,
    ) -> Result<Option<PlayerSession>, StorageError> {
        let row = sqlx::query(
            "SELECT id, user_id, client_kind, client_version, state, created_at, last_seen_at, expires_at \
             FROM sessions WHERE id = $1",
        )
        .bind(id.0 as i64)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| StorageError::Other(e.to_string()))?;
        row.as_ref()
            .map(map_session_row)
            .transpose()
            .map_err(StorageError::from)
    }

    async fn revoke_all_user_sessions_except(
        &self,
        user_id: UserId,
        keep: SessionId,
    ) -> Result<u64, StorageError> {
        let result = sqlx::query(
            "UPDATE sessions SET state = 'revoked' \
             WHERE user_id = $1 AND state = 'active' AND id <> $2",
        )
        .bind(user_id.get() as i64)
        .bind(keep.0 as i64)
        .execute(&self.pool)
        .await
        .map_err(|e| StorageError::Other(e.to_string()))?;
        Ok(result.rows_affected())
    }
}
