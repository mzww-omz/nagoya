//! Player sessions: ephemeral authentication state.

use crate::client::ClientKind;
use crate::ids::{SessionId, UserId};
use crate::time::Timestamp;

/// The lifecycle state of a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionState {
    Active,
    Revoked,
    Expired,
}

/// A player session.
///
/// Sessions are **ephemeral** state (project requirements §9): they are
/// created at login, expire, and can be revoked. Only the SHA-256 digest of
/// the bearer token is persisted — never the token itself (ADR-0005).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerSession {
    pub id: SessionId,
    pub user_id: UserId,
    pub client_kind: ClientKind,
    pub state: SessionState,
    pub created_at: Timestamp,
    pub last_seen_at: Timestamp,
    pub expires_at: Timestamp,
}

impl PlayerSession {
    /// True when the session may authenticate requests at `now`.
    pub fn is_usable_at(&self, now: Timestamp) -> bool {
        self.state == SessionState::Active && now < self.expires_at
    }
}
