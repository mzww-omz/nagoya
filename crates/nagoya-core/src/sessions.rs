//! Session lifecycle: login, resolution, revocation and expiry.

use std::sync::Arc;
use std::time::Duration;

use nagoya_auth::{SessionToken, TokenDigest};
use nagoya_domain::{ClientKind, PlayerSession, SessionId, SessionState, Timestamp, UserId};
use thiserror::Error;
use tracing::warn;

use crate::ports::{NewSession, SessionRepository, StorageError};

/// Session service failures.
#[derive(Debug, Error)]
pub enum SessionError {
    #[error("storage failure: {0}")]
    Storage(#[from] StorageError),
    #[error("concurrent refresh token use detected; session revoked")]
    RefreshTokenReuse,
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
        let (session, token, _) = self.login_inner(user_id, client_kind, ttl, false).await?;
        Ok((session, token))
    }

    /// Log in issuing an OAuth refresh token alongside the access token
    /// (lazer gateway token lifecycle).
    pub async fn login_with_refresh(
        &self,
        user_id: UserId,
        client_kind: ClientKind,
    ) -> Result<(PlayerSession, SessionToken, SessionToken), SessionError> {
        self.login_inner(user_id, client_kind, self.ttl, true)
            .await
            .map(|(s, a, r)| (s, a, r.expect("refresh requested")))
    }

    async fn login_inner(
        &self,
        user_id: UserId,
        client_kind: ClientKind,
        ttl: Duration,
        with_refresh: bool,
    ) -> Result<(PlayerSession, SessionToken, Option<SessionToken>), SessionError> {
        let token = SessionToken::generate();
        let refresh = with_refresh.then(SessionToken::generate);
        let now = Timestamp::now();
        let expires_at = now.add_seconds(ttl.as_secs() as i64);
        let session = self
            .sessions
            .create_session(&NewSession {
                user_id,
                client_kind,
                token_digest: token.digest(),
                refresh_token_digest: refresh.as_ref().map(SessionToken::digest),
                created_at: now,
                expires_at,
            })
            .await?;
        Ok((session, token, refresh))
    }

    /// OAuth refresh flow: exchange a refresh token for a new access
    /// token (and a rotated refresh token). Returns `Ok(None)` when the
    /// refresh token is unknown, revoked or expired.
    ///
    /// Concurrent use of the same refresh token is detected via the
    /// compare-and-swap rotation: the loser of the race gets
    /// [`SessionError::RefreshTokenReuse`] and the session is revoked
    /// (OAuth 2.0 Security BCP refresh-token-reuse response).
    pub async fn refresh(
        &self,
        refresh_token: &SessionToken,
    ) -> Result<Option<(PlayerSession, SessionToken, SessionToken)>, SessionError> {
        let digest = refresh_token.digest();
        let Some(session) = self
            .sessions
            .find_session_by_refresh_digest(&digest)
            .await?
        else {
            return Ok(None);
        };
        let now = Timestamp::now();
        if !session.is_usable_at(now) {
            if session.state == SessionState::Active {
                self.sessions
                    .set_session_state(session.id, SessionState::Expired)
                    .await?;
            }
            return Ok(None);
        }
        let new_access = SessionToken::generate();
        let new_refresh = SessionToken::generate();
        let expires_at = now.add_seconds(self.ttl.as_secs() as i64);
        let rotated = self
            .sessions
            .rotate_session_tokens(
                session.id,
                Some(digest),
                new_access.digest(),
                Some(new_refresh.digest()),
                expires_at,
            )
            .await?;
        if !rotated {
            // Another rotation consumed the presented refresh token first
            // (or the session was revoked meanwhile). Treat the token as
            // compromised and revoke the session.
            warn!(session_id = ?session.id, %session.user_id, "concurrent refresh token use detected; revoking session");
            self.sessions
                .set_session_state(session.id, SessionState::Revoked)
                .await?;
            return Err(SessionError::RefreshTokenReuse);
        }
        let rotated = PlayerSession {
            expires_at,
            last_seen_at: now,
            ..session
        };
        Ok(Some((rotated, new_access, new_refresh)))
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

    /// List all sessions belonging to a user, newest first (v0.9.0: web
    /// session management). Bounded by `limit`.
    pub async fn list_by_user(
        &self,
        user_id: UserId,
        limit: u32,
    ) -> Result<Vec<PlayerSession>, SessionError> {
        Ok(self
            .sessions
            .list_sessions_by_user(user_id, limit.clamp(1, 100))
            .await?)
    }

    /// Revoke all active sessions of a user (v0.9.0: logout-all).
    /// Returns the number of sessions revoked.
    pub async fn revoke_all_for_user(&self, user_id: UserId) -> Result<u64, SessionError> {
        Ok(self.sessions.revoke_all_user_sessions(user_id).await?)
    }

    /// Find a session by ID (v0.9.1: ownership-checked revocation).
    pub async fn find_by_id(&self, id: SessionId) -> Result<Option<PlayerSession>, SessionError> {
        Ok(self.sessions.find_session_by_id(id).await?)
    }

    /// Revoke every active session of a user except `keep` (v0.9.1:
    /// password change invalidates all other sessions, not just the
    /// newest page of the session list). Returns the number revoked.
    pub async fn revoke_all_for_user_except(
        &self,
        user_id: UserId,
        keep: SessionId,
    ) -> Result<u64, SessionError> {
        Ok(self
            .sessions
            .revoke_all_user_sessions_except(user_id, keep)
            .await?)
    }
}
