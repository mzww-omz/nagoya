//! Account registration and authentication.

use std::sync::Arc;
use std::time::Duration;

use nagoya_auth::{PasswordHasher, RateLimiter};
use nagoya_domain::{CredentialKind, Timestamp, User, Username, UsernameError};
use thiserror::Error;
use tracing::warn;

use crate::ports::{NewUser, StorageError, UserRepository};

/// Rate-limit configuration for authentication attempts.
#[derive(Debug, Clone, Copy)]
pub struct AuthRateLimit {
    /// Burst capacity per key.
    pub capacity: u32,
    /// Sustained refill rate, attempts per second.
    pub refill_per_sec: f64,
}

impl Default for AuthRateLimit {
    fn default() -> Self {
        Self {
            capacity: 10,
            refill_per_sec: 0.2, // 1 attempt per 5 seconds sustained
        }
    }
}

/// Registration failures.
#[derive(Debug, Error)]
pub enum RegisterError {
    #[error("invalid username: {0}")]
    InvalidUsername(#[from] UsernameError),
    #[error("invalid credential: {0}")]
    InvalidCredential(String),
    #[error("username is already taken")]
    DuplicateUsername,
    #[error("storage failure: {0}")]
    Storage(#[from] StorageError),
    #[error("password hashing failed: {0}")]
    Hashing(String),
}

/// Authentication failures.
///
/// Variants deliberately do not distinguish "unknown user" from "wrong
/// credential" to avoid account enumeration (project requirements §10).
#[derive(Debug, Error)]
pub enum AuthError {
    #[error("too many authentication attempts; retry after {0:?}")]
    RateLimited(Duration),
    #[error("invalid credentials")]
    InvalidCredentials,
    #[error("storage failure: {0}")]
    Storage(#[from] StorageError),
    #[error("credential verification failed: {0}")]
    Verification(String),
}

/// Account service: registration and credential verification.
pub struct AccountService {
    users: Arc<dyn UserRepository>,
    hasher: PasswordHasher,
    limiter: RateLimiter,
    rate_limit: AuthRateLimit,
    /// A valid hash of an unknown credential, used to equalize timing
    /// between "unknown user" and "wrong credential" paths.
    dummy_hash: String,
}

impl AccountService {
    /// Create the service over a user repository.
    pub fn new(users: Arc<dyn UserRepository>, rate_limit: AuthRateLimit) -> Self {
        let hasher = PasswordHasher;
        // Hash a fixed high-entropy string once at startup; the result is a
        // well-formed PHC string that verifications can run against.
        let dummy_hash = hasher
            .hash("nagoya-dummy-credential-for-timing-equalization")
            .unwrap_or_else(|_| "$argon2id$v=19$m=19456,t=2,p=1$AAAAAAAAAAAAAAAAAAAAAA$AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA".to_owned());
        Self {
            users,
            hasher,
            limiter: RateLimiter::new(rate_limit.capacity, rate_limit.refill_per_sec, 65_536),
            rate_limit,
            dummy_hash,
        }
    }

    /// The configured rate limit (exposed for tests and diagnostics).
    pub fn rate_limit(&self) -> AuthRateLimit {
        self.rate_limit
    }

    /// Register a new account.
    ///
    /// The credential string must match the format expected for `kind`
    /// (e.g. 32 lowercase hex chars for [`CredentialKind::StableMd5Hex`]).
    pub async fn register(
        &self,
        username: &str,
        credential: &str,
        kind: CredentialKind,
    ) -> Result<User, RegisterError> {
        let username = Username::new(username)?;
        kind.validate_format(credential)
            .map_err(|e| RegisterError::InvalidCredential(e.to_string()))?;

        let credential_hash = self
            .hasher
            .hash(credential)
            .map_err(|e| RegisterError::Hashing(e.to_string()))?;

        let stored = self
            .users
            .create_user(&NewUser {
                username: username.as_str().to_owned(),
                credential_kind: kind,
                credential_hash,
                created_at: Timestamp::now(),
            })
            .await
            .map_err(|e| match e {
                StorageError::DuplicateUsername => RegisterError::DuplicateUsername,
                other => RegisterError::Storage(other),
            })?;
        Ok(stored.user)
    }

    /// Authenticate a credential pair.
    ///
    /// `client_ip` feeds the rate limiter together with the username so
    /// that both per-account and per-IP pressure are bounded. On success
    /// the limiter state for the pair is reset.
    pub async fn authenticate(
        &self,
        username: &str,
        credential: &str,
        kind: CredentialKind,
        client_ip: &str,
    ) -> Result<User, AuthError> {
        let limit_key = format!("{client_ip}\n{username}");
        let decision = self.limiter.check(&limit_key);
        if !decision.allowed {
            warn!(%client_ip, "authentication rate limited");
            return Err(AuthError::RateLimited(decision.retry_after));
        }

        let result = self.authenticate_inner(username, credential, kind).await;
        if result.is_ok() {
            self.limiter.reset(&limit_key);
        }
        result
    }

    async fn authenticate_inner(
        &self,
        username: &str,
        credential: &str,
        kind: CredentialKind,
    ) -> Result<User, AuthError> {
        let Some(stored) = self.users.find_user_by_name(username).await? else {
            // Burn a verification against a dummy hash so timing does not
            // reveal whether the account exists.
            let _ = self.hasher.verify(credential, &self.dummy_hash);
            return Err(AuthError::InvalidCredentials);
        };

        // Credential semantics are enforced, never silently unified
        // (ADR-0005): a stable-MD5 account cannot be logged into with a raw
        // password and vice versa.
        if stored.user.credential_kind != kind {
            return Err(AuthError::InvalidCredentials);
        }

        let ok = self
            .hasher
            .verify(credential, &stored.credential_hash)
            .map_err(|e| AuthError::Verification(e.to_string()))?;
        if !ok {
            return Err(AuthError::InvalidCredentials);
        }
        Ok(stored.user)
    }

    /// Look up a user by ID (used by gateways for presence reconstruction).
    pub async fn find_user(&self, id: nagoya_domain::UserId) -> Result<Option<User>, AuthError> {
        Ok(self
            .users
            .find_user_by_id(id)
            .await?
            .map(|stored| stored.user))
    }

    /// Look up a user by exact username (case-insensitive; used by
    /// gateways for profile lookups). Restricted accounts are returned
    /// — callers enforce the nonexistent policy.
    pub async fn find_user_by_username(&self, username: &str) -> Result<Option<User>, AuthError> {
        Ok(self
            .users
            .find_user_by_name(username)
            .await?
            .map(|stored| stored.user))
    }

    /// Search users by username substring (v0.5.0, lazer user search).
    ///
    /// The query is bounded: an empty query matches nothing (an
    /// unfiltered listing is not a search). Restricted accounts are
    /// excluded by the adapter (treated as nonexistent).
    pub async fn search_users(
        &self,
        query: &str,
        limit: u32,
        offset: u32,
    ) -> Result<(Vec<User>, u64), AuthError> {
        let query = query.trim();
        if query.is_empty() {
            return Ok((Vec::new(), 0));
        }
        Ok(self.users.search_users(query, limit, offset).await?)
    }

    /// Change a user's password (v0.9.0: safe password change flow).
    ///
    /// Verifies the current credential against the stored hash before
    /// replacing it. The credential kind is preserved (a raw-password
    /// account stays raw-password; a stable-MD5 account cannot change
    /// its password through this flow — stable credentials are
    /// operator-provisioned per ADR-0005).
    ///
    /// Returns [`AuthError::InvalidCredentials`] when the current
    /// password is wrong or the account's credential kind is not
    /// [`CredentialKind::RawPassword`].
    pub async fn change_password(
        &self,
        user_id: nagoya_domain::UserId,
        current_credential: &str,
        new_credential: &str,
    ) -> Result<(), AuthError> {
        let Some(stored) = self.users.find_user_by_id(user_id).await? else {
            return Err(AuthError::InvalidCredentials);
        };
        if stored.user.credential_kind != CredentialKind::RawPassword {
            // Stable-MD5 accounts are operator-provisioned; their
            // credential is the client-side digest, not a user-chosen
            // password (ADR-0005).
            return Err(AuthError::InvalidCredentials);
        }
        let ok = self
            .hasher
            .verify(current_credential, &stored.credential_hash)
            .map_err(|e| AuthError::Verification(e.to_string()))?;
        if !ok {
            return Err(AuthError::InvalidCredentials);
        }
        CredentialKind::RawPassword
            .validate_format(new_credential)
            .map_err(|e| AuthError::Verification(e.to_string()))?;
        let new_hash = self
            .hasher
            .hash(new_credential)
            .map_err(|e| AuthError::Verification(e.to_string()))?;
        let updated = self.users.update_credential(user_id, &new_hash).await?;
        if !updated {
            return Err(AuthError::InvalidCredentials);
        }
        Ok(())
    }

    /// Set a user's country code (v0.9.0: optional user-controlled
    /// ISO 3166-1 alpha-2). `None` clears the country. Country is never
    /// inferred from IP addresses.
    pub async fn set_country(
        &self,
        user_id: nagoya_domain::UserId,
        country: Option<nagoya_domain::CountryCode>,
    ) -> Result<(), AuthError> {
        let updated = self.users.set_country(user_id, country).await?;
        if !updated {
            return Err(AuthError::InvalidCredentials);
        }
        Ok(())
    }
}
