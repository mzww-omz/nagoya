//! PostgreSQL implementation of `PreferenceRepository` (v0.11.0,
//! migration 0021). Users without a row are served the
//! behavior-preserving defaults.

use async_trait::async_trait;
use nagoya_core::ports::{PreferenceRepository, StorageError};
use nagoya_domain::{
    InvitePermission, PmPermission, PresenceVisibility, Timestamp, UserId, UserPreferences,
    Visibility,
};
use sqlx::Row;

use crate::postgres::PostgresStorage;

fn err(e: impl std::fmt::Display) -> StorageError {
    StorageError::Other(e.to_string())
}

#[async_trait]
impl PreferenceRepository for PostgresStorage {
    async fn get_preferences(&self, user_id: UserId) -> Result<UserPreferences, StorageError> {
        let row = sqlx::query(
            "SELECT notify_private_messages, notify_mentions, notify_social,
                    profile_visibility, presence_visibility, pm_permissions, invite_permissions
             FROM user_preferences WHERE user_id = $1",
        )
        .bind(user_id.get())
        .fetch_optional(self.pool())
        .await
        .map_err(err)?;

        let Some(row) = row else {
            return Ok(UserPreferences::default());
        };
        let profile_visibility: String = row.try_get("profile_visibility").map_err(err)?;
        let presence_visibility: String = row.try_get("presence_visibility").map_err(err)?;
        let pm_permissions: String = row.try_get("pm_permissions").map_err(err)?;
        let invite_permissions: String = row.try_get("invite_permissions").map_err(err)?;
        Ok(UserPreferences {
            notify_private_messages: row.try_get("notify_private_messages").map_err(err)?,
            notify_mentions: row.try_get("notify_mentions").map_err(err)?,
            notify_social: row.try_get("notify_social").map_err(err)?,
            profile_visibility: Visibility::parse(&profile_visibility)
                .ok_or_else(|| err("invalid profile_visibility"))?,
            presence_visibility: PresenceVisibility::parse(&presence_visibility)
                .ok_or_else(|| err("invalid presence_visibility"))?,
            pm_permissions: PmPermission::parse(&pm_permissions)
                .ok_or_else(|| err("invalid pm_permissions"))?,
            invite_permissions: InvitePermission::parse(&invite_permissions)
                .ok_or_else(|| err("invalid invite_permissions"))?,
        })
    }

    async fn set_preferences(
        &self,
        user_id: UserId,
        preferences: &UserPreferences,
        updated_at: Timestamp,
    ) -> Result<(), StorageError> {
        sqlx::query(
            "INSERT INTO user_preferences
             (user_id, notify_private_messages, notify_mentions, notify_social,
              profile_visibility, presence_visibility, pm_permissions, invite_permissions, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
             ON CONFLICT (user_id) DO UPDATE SET
               notify_private_messages = EXCLUDED.notify_private_messages,
               notify_mentions = EXCLUDED.notify_mentions,
               notify_social = EXCLUDED.notify_social,
               profile_visibility = EXCLUDED.profile_visibility,
               presence_visibility = EXCLUDED.presence_visibility,
               pm_permissions = EXCLUDED.pm_permissions,
               invite_permissions = EXCLUDED.invite_permissions,
               updated_at = EXCLUDED.updated_at",
        )
        .bind(user_id.get())
        .bind(preferences.notify_private_messages)
        .bind(preferences.notify_mentions)
        .bind(preferences.notify_social)
        .bind(preferences.profile_visibility.as_str())
        .bind(preferences.presence_visibility.as_str())
        .bind(preferences.pm_permissions.as_str())
        .bind(preferences.invite_permissions.as_str())
        .bind(updated_at.unix())
        .execute(self.pool())
        .await
        .map_err(err)?;
        Ok(())
    }
}
