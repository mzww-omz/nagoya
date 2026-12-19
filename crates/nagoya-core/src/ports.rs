//! Storage ports (hexagonal architecture, ADR-0003).
//!
//! Traits are declared here, next to the services that consume them;
//! adapters (in-memory, PostgreSQL) live in `nagoya-storage`.

use async_trait::async_trait;
use nagoya_auth::TokenDigest;
use nagoya_domain::{
    ClientKind, CredentialKind, PlayerSession, SessionId, SessionState, Timestamp, User, UserId,
};
use thiserror::Error;

/// Errors returned by storage adapters.
#[derive(Debug, Error)]
pub enum StorageError {
    #[error("a user with that name already exists")]
    DuplicateUsername,
    #[error("storage operation failed: {0}")]
    Other(String),
}

/// A user record together with its stored credential hash.
#[derive(Debug, Clone)]
pub struct StoredUser {
    pub user: User,
    /// PHC-format Argon2id hash of the credential string.
    pub credential_hash: String,
}

/// The data required to create a user. The ID is assigned by the adapter.
#[derive(Debug, Clone)]
pub struct NewUser {
    pub username: String,
    pub credential_kind: CredentialKind,
    pub credential_hash: String,
    pub created_at: Timestamp,
}

/// The data required to create a session. The ID is assigned by the
/// adapter. Only token digests are stored, never bearer tokens.
#[derive(Debug, Clone)]
pub struct NewSession {
    pub user_id: UserId,
    pub client_kind: ClientKind,
    pub token_digest: TokenDigest,
    /// OAuth refresh token digest (lazer gateway); `None` for stable
    /// Bancho sessions.
    pub refresh_token_digest: Option<TokenDigest>,
    pub created_at: Timestamp,
    pub expires_at: Timestamp,
}

/// Persistence port for user accounts.
#[async_trait]
pub trait UserRepository: Send + Sync {
    /// Create a user, assigning the next user ID.
    ///
    /// Returns [`StorageError::DuplicateUsername`] if the name is taken
    /// (case-insensitive comparison is the adapter's responsibility).
    async fn create_user(&self, new: &NewUser) -> Result<StoredUser, StorageError>;

    /// Find a user by exact username.
    async fn find_user_by_name(&self, username: &str) -> Result<Option<StoredUser>, StorageError>;

    /// Find a user by ID.
    async fn find_user_by_id(&self, id: UserId) -> Result<Option<StoredUser>, StorageError>;
}

/// Persistence port for player sessions.
#[async_trait]
pub trait SessionRepository: Send + Sync {
    /// Create a session, assigning the next session ID.
    async fn create_session(&self, new: &NewSession) -> Result<PlayerSession, StorageError>;

    /// Find a session by its access token digest.
    async fn find_session_by_digest(
        &self,
        digest: &TokenDigest,
    ) -> Result<Option<PlayerSession>, StorageError>;

    /// Find a session by its OAuth refresh token digest (lazer gateway).
    async fn find_session_by_refresh_digest(
        &self,
        digest: &TokenDigest,
    ) -> Result<Option<PlayerSession>, StorageError>;

    /// Rotate a session's token digests (OAuth refresh flow) and extend
    /// its expiry. The session ID and user stay the same.
    ///
    /// Compare-and-swap: the rotation only applies while the session is
    /// active and its current refresh token digest still equals
    /// `expected_refresh_digest` (the digest the client presented).
    /// Returns `Ok(false)` when the session no longer matches — another
    /// rotation won the race (concurrent refresh-token use) or the session
    /// was revoked meanwhile — and the caller must not issue tokens.
    async fn rotate_session_tokens(
        &self,
        id: SessionId,
        expected_refresh_digest: Option<TokenDigest>,
        access_digest: TokenDigest,
        refresh_digest: Option<TokenDigest>,
        expires_at: Timestamp,
    ) -> Result<bool, StorageError>;

    /// Update the last-seen timestamp.
    async fn touch_session(&self, id: SessionId, at: Timestamp) -> Result<(), StorageError>;

    /// Transition a session's state (revocation, expiry).
    async fn set_session_state(
        &self,
        id: SessionId,
        state: SessionState,
    ) -> Result<(), StorageError>;

    /// Delete sessions expired before `now`. Returns the number removed.
    async fn delete_expired_sessions(&self, now: Timestamp) -> Result<u64, StorageError>;
}
