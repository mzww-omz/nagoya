//! User notification and privacy preferences (v0.11.0, Nagoya
//! extension).
//!
//! Thin application service over [`PreferenceRepository`]: gateways
//! and the social/multiplayer services read and write per-user
//! preferences here. All policy decisions are pure functions on
//! [`UserPreferences`] (nagoya-domain); this service only loads and
//! stores them. Defaults preserve pre-v0.11.0 behavior, so users
//! without a stored row keep their existing experience.

use std::sync::Arc;

use nagoya_domain::{Timestamp, UserId, UserPreferences};

use crate::ports::{PreferenceRepository, StorageError};

/// The preferences application service.
pub struct PreferenceService {
    repo: Arc<dyn PreferenceRepository>,
}

impl PreferenceService {
    pub fn new(repo: Arc<dyn PreferenceRepository>) -> Self {
        Self { repo }
    }

    /// The user's preferences (behavior-preserving defaults when no
    /// row exists).
    pub async fn get(&self, user_id: UserId) -> Result<UserPreferences, StorageError> {
        self.repo.get_preferences(user_id).await
    }

    /// Store the user's preferences.
    pub async fn set(
        &self,
        user_id: UserId,
        preferences: &UserPreferences,
    ) -> Result<(), StorageError> {
        self.repo
            .set_preferences(user_id, preferences, Timestamp::now())
            .await
    }
}
