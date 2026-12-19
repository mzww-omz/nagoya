//! Session lifecycle: login, resolution, revocation and expiry.

use std::sync::Arc;
use std::time::Duration;

use nagoya_auth::{SessionToken, TokenDigest};
use nagoya_domain::{ClientKind, PlayerSession, SessionId, SessionState, Timestamp, UserId};
use thiserror::Error;

use crate::ports::{NewSession, SessionRepository, StorageError};

/// Session service failures.
#[derive(Debug, Error)]
pub enum SessionError {
    #[error("storage failure: {0}")]
    Storage(#[from] StorageError),
}

/// Manages player sessions over a [`SessionRepository`].
///
/// Only token digests are persisted; bearer tokens are returned exactly
/// once, at login (ADR-0005).
pub struct SessionService {
    sessions: Arc<dyn SessionRepository>,
    /// Default session time-to-live.
    ttl: Duration,
}

impl SessionService {
    /// Create the service with a default session TTL.
    pub fn new(sessions: Arc<dyn SessionRepository>, ttl: Duration) -> Self {
        Self { sessions, ttl }
    }

    /// Log a user in: create a session and return it together with the
    /// bearer token (shown once).
    pub async fn login(
        &self,
        user_id: UserId,
        client_kind: ClientKind,
    ) -> Result<(PlayerSession, SessionToken), SessionError> {
        self.login_with_ttl(user_id, client_kind, self.ttl).await
    }

    /// Log in with an explicit TTL (used by tests and admin tooling).
    pub async fn login_with_ttl(
        &self,
        user_id: UserId,
        client_kind: ClientKind,
        ttl: Duration,
    ) -> Result<(PlayerSession, SessionToken), SessionError> {
        let token = SessionToken::generate();
        let now = Timestamp::now();
        let expires_at = now.add_seconds(ttl.as_secs() as i64);
        let session = self
            .sessions
            .create_session(&NewSession {
                user_id,
                client_kind,
                token_digest: token.digest(),
                created_at: now,
                expires_at,
            })
            .await?;
        Ok((session, token))
    }

    /// Resolve a bearer token to a usable session.
    ///
    /// Returns `Ok(None)` when the token is unknown, revoked or expired
    /// (expired sessions are marked as such). Usable sessions have their
    /// last-seen timestamp updated.
    pub async fn resolve(
        &self,
        token: &SessionToken,
    ) -> Result<Option<PlayerSession>, SessionError> {
        self.resolve_digest(&token.digest()).await
    }

    /// Resolve a token digest directly (used where the raw token is not
    /// retained, e.g. administrative tooling).
    pub async fn resolve_digest(
        &self,
        digest: &TokenDigest,
    ) -> Result<Option<PlayerSession>, SessionError> {
        let Some(session) = self.sessions.find_session_by_digest(digest).await? else {
            return Ok(None);
        };
        let now = Timestamp::now();
        if !session.is_usable_at(now) {
            if session.state == SessionState::Active {
                // Mark expired so subsequent lookups short-circuit.
                self.sessions
                    .set_session_state(session.id, SessionState::Expired)
                    .await?;
            }
            return Ok(None);
        }
        self.sessions.touch_session(session.id, now).await?;
        Ok(Some(session))
    }

    /// Revoke a session by ID (administrative action).
    pub async fn revoke(&self, id: SessionId) -> Result<(), SessionError> {
        self.sessions
            .set_session_state(id, SessionState::Revoked)
            .await?;
        Ok(())
    }

    /// Revoke the session identified by a bearer token (logout).
    pub async fn revoke_token(&self, token: &SessionToken) -> Result<bool, SessionError> {
        let digest = token.digest();
        let Some(session) = self.sessions.find_session_by_digest(&digest).await? else {
            return Ok(false);
        };
        self.revoke(session.id).await?;
        Ok(true)
    }

    /// Delete expired sessions. Returns the number removed.
    pub async fn purge_expired(&self) -> Result<u64, SessionError> {
        Ok(self
            .sessions
            .delete_expired_sessions(Timestamp::now())
            .await?)
    }
}
