//! PostgreSQL implementation of the social repository port
//! (`nagoya_social::SocialRepository`), feature `postgres`.
//!
//! Runtime-checked queries (no compile-time `DATABASE_URL`), matching
//! the workspace convention. Referential integrity and uniqueness are
//! enforced by the migration `0005_social.sql` constraints; duplicate
//! client-UUID inserts map to [`StorageError::DuplicateMessage`].

use async_trait::async_trait;
use nagoya_core::StorageError;
use nagoya_domain::{ClientPrivileges, Timestamp, UserId};
use nagoya_social::{
    ChannelId, ChannelKind, ChannelMembership, ChatMessage, MessageId, ModerationAction,
    ModerationActionId, ModerationActionKind, NewChannel, NewMessage, NewModerationAction,
    NewReport, Report, ReportId, ReportStatus, Silence, SocialChannel, SocialRepository,
};
use sqlx::Row;

use crate::postgres::PostgresStorage;

fn err(e: impl std::fmt::Display) -> StorageError {
    StorageError::Other(e.to_string())
}

fn map_channel_row(row: &sqlx::postgres::PgRow) -> Result<SocialChannel, StorageError> {
    let invalid = |msg: String| StorageError::Other(format!("invalid channel row: {msg}"));
    let id: i64 = row.try_get("id").map_err(err)?;
    let kind_str: String = row.try_get("kind").map_err(err)?;
    let kind =
        ChannelKind::parse(&kind_str).ok_or_else(|| invalid(format!("unknown kind {kind_str}")))?;
    Ok(SocialChannel {
        id: ChannelId(u64::try_from(id).map_err(|_| invalid("negative id".to_owned()))?),
        name: row.try_get("name").map_err(err)?,
        topic: row.try_get("topic").map_err(err)?,
        kind,
        moderated: row.try_get("moderated").map_err(err)?,
        history_enabled: row.try_get("history_enabled").map_err(err)?,
        created_at: Timestamp::from_unix(row.try_get("created_at").map_err(err)?),
    })
}

fn map_message_row(row: &sqlx::postgres::PgRow) -> Result<ChatMessage, StorageError> {
    let invalid = |msg: String| StorageError::Other(format!("invalid message row: {msg}"));
    let id: i64 = row.try_get("id").map_err(err)?;
    let channel_id: i64 = row.try_get("channel_id").map_err(err)?;
    let sender_id: i32 = row.try_get("sender_id").map_err(err)?;
    Ok(ChatMessage {
        id: MessageId(u64::try_from(id).map_err(|_| invalid("negative id".to_owned()))?),
        channel_id: ChannelId(
            u64::try_from(channel_id).map_err(|_| invalid("negative channel_id".to_owned()))?,
        ),
        sender_id: UserId::new(sender_id).ok_or_else(|| invalid("invalid sender_id".to_owned()))?,
        content: row.try_get("content").map_err(err)?,
        is_action: row.try_get("is_action").map_err(err)?,
        client_uuid: row.try_get("client_uuid").map_err(err)?,
        sent_at: Timestamp::from_unix(row.try_get("sent_at").map_err(err)?),
    })
}

fn map_report_row(row: &sqlx::postgres::PgRow) -> Result<Report, StorageError> {
    let invalid = |msg: String| StorageError::Other(format!("invalid report row: {msg}"));
    let id: i64 = row.try_get("id").map_err(err)?;
    let status_str: String = row.try_get("status").map_err(err)?;
    let status = ReportStatus::parse(&status_str)
        .ok_or_else(|| invalid(format!("unknown status {status_str}")))?;
    let message_id: Option<i64> = row.try_get("message_id").map_err(err)?;
    let resolved_at: Option<i64> = row.try_get("resolved_at").map_err(err)?;
    let resolved_by: Option<i32> = row.try_get("resolved_by").map_err(err)?;
    Ok(Report {
        id: ReportId(u64::try_from(id).map_err(|_| invalid("negative id".to_owned()))?),
        reporter_id: UserId::new(row.try_get("reporter_id").map_err(err)?)
            .ok_or_else(|| invalid("invalid reporter_id".to_owned()))?,
        target_id: UserId::new(row.try_get("target_id").map_err(err)?)
            .ok_or_else(|| invalid("invalid target_id".to_owned()))?,
        reason: row.try_get("reason").map_err(err)?,
        message_id: message_id.map(|m| MessageId(u64::try_from(m).unwrap_or(0))),
        status,
        created_at: Timestamp::from_unix(row.try_get("created_at").map_err(err)?),
        resolved_at: resolved_at.map(Timestamp::from_unix),
        resolved_by: resolved_by.and_then(UserId::new),
        resolution: row.try_get("resolution").map_err(err)?,
    })
}

fn map_action_row(row: &sqlx::postgres::PgRow) -> Result<ModerationAction, StorageError> {
    let invalid =
        |msg: String| StorageError::Other(format!("invalid moderation action row: {msg}"));
    let id: i64 = row.try_get("id").map_err(err)?;
    let kind_str: String = row.try_get("kind").map_err(err)?;
    let kind = ModerationActionKind::parse(&kind_str)
        .ok_or_else(|| invalid(format!("unknown kind {kind_str}")))?;
    let channel_id: Option<i64> = row.try_get("channel_id").map_err(err)?;
    let expires_at: Option<i64> = row.try_get("expires_at").map_err(err)?;
    Ok(ModerationAction {
        id: ModerationActionId(u64::try_from(id).map_err(|_| invalid("negative id".to_owned()))?),
        moderator_id: UserId::new(row.try_get("moderator_id").map_err(err)?)
            .ok_or_else(|| invalid("invalid moderator_id".to_owned()))?,
        target_id: UserId::new(row.try_get("target_id").map_err(err)?)
            .ok_or_else(|| invalid("invalid target_id".to_owned()))?,
        kind,
        reason: row.try_get("reason").map_err(err)?,
        channel_id: channel_id.map(|c| ChannelId(u64::try_from(c).unwrap_or(0))),
        created_at: Timestamp::from_unix(row.try_get("created_at").map_err(err)?),
        expires_at: expires_at.map(Timestamp::from_unix),
    })
}

/// Whether a sqlx error is a unique-violation on the message client-UUID
/// index.
fn is_unique_violation(e: &sqlx::Error) -> bool {
    matches!(
        e,
        sqlx::Error::Database(db) if db.code().as_deref() == Some("23505")
    )
}

fn map_notification_row(
    row: &sqlx::postgres::PgRow,
) -> Result<nagoya_social::Notification, StorageError> {
    let invalid = |msg: String| StorageError::Other(format!("invalid notification row: {msg}"));
    let id: i64 = row.try_get("id").map_err(err)?;
    let user_id: i32 = row.try_get("user_id").map_err(err)?;
    let source_user_id: Option<i32> = row.try_get("source_user_id").map_err(err)?;
    Ok(nagoya_social::Notification {
        id: nagoya_social::NotificationId(
            u64::try_from(id).map_err(|_| invalid("negative id".to_owned()))?,
        ),
        user_id: UserId::new(user_id).ok_or_else(|| invalid("invalid user_id".to_owned()))?,
        name: row.try_get("name").map_err(err)?,
        object_type: row.try_get("object_type").map_err(err)?,
        object_id: row.try_get("object_id").map_err(err)?,
        source_user_id: source_user_id.and_then(UserId::new),
        details: row.try_get("details").map_err(err)?,
        is_read: row.try_get("is_read").map_err(err)?,
        created_at: Timestamp::from_unix(row.try_get("created_at").map_err(err)?),
    })
}

#[async_trait]
impl SocialRepository for PostgresStorage {
    async fn add_friend(
        &self,
        user_id: UserId,
        friend_id: UserId,
        at: Timestamp,
    ) -> Result<bool, StorageError> {
        let result = sqlx::query(
            "INSERT INTO friendships (user_id, friend_id, created_at) VALUES ($1, $2, $3) \
             ON CONFLICT (user_id, friend_id) DO NOTHING",
        )
        .bind(user_id.get())
        .bind(friend_id.get())
        .bind(at.unix())
        .execute(self.pool())
        .await
        .map_err(err)?;
        Ok(result.rows_affected() > 0)
    }

    async fn remove_friend(
        &self,
        user_id: UserId,
        friend_id: UserId,
    ) -> Result<bool, StorageError> {
        let result = sqlx::query("DELETE FROM friendships WHERE user_id = $1 AND friend_id = $2")
            .bind(user_id.get())
            .bind(friend_id.get())
            .execute(self.pool())
            .await
            .map_err(err)?;
        Ok(result.rows_affected() > 0)
    }

    async fn list_friends(&self, user_id: UserId) -> Result<Vec<UserId>, StorageError> {
        let rows =
            sqlx::query("SELECT friend_id FROM friendships WHERE user_id = $1 ORDER BY friend_id")
                .bind(user_id.get())
                .fetch_all(self.pool())
                .await
                .map_err(err)?;
        Ok(rows
            .iter()
            .filter_map(|row| row.try_get::<i32, _>("friend_id").ok())
            .filter_map(UserId::new)
            .collect())
    }

    async fn is_friend(&self, user_id: UserId, friend_id: UserId) -> Result<bool, StorageError> {
        let row = sqlx::query(
            "SELECT 1 AS present FROM friendships WHERE user_id = $1 AND friend_id = $2",
        )
        .bind(user_id.get())
        .bind(friend_id.get())
        .fetch_optional(self.pool())
        .await
        .map_err(err)?;
        Ok(row.is_some())
    }

    async fn add_block(
        &self,
        blocker_id: UserId,
        blocked_id: UserId,
        at: Timestamp,
    ) -> Result<bool, StorageError> {
        let result = sqlx::query(
            "INSERT INTO blocks (blocker_id, blocked_id, created_at) VALUES ($1, $2, $3) \
             ON CONFLICT (blocker_id, blocked_id) DO NOTHING",
        )
        .bind(blocker_id.get())
        .bind(blocked_id.get())
        .bind(at.unix())
        .execute(self.pool())
        .await
        .map_err(err)?;
        Ok(result.rows_affected() > 0)
    }

    async fn remove_block(
        &self,
        blocker_id: UserId,
        blocked_id: UserId,
    ) -> Result<bool, StorageError> {
        let result = sqlx::query("DELETE FROM blocks WHERE blocker_id = $1 AND blocked_id = $2")
            .bind(blocker_id.get())
            .bind(blocked_id.get())
            .execute(self.pool())
            .await
            .map_err(err)?;
        Ok(result.rows_affected() > 0)
    }

    async fn list_blocks(&self, blocker_id: UserId) -> Result<Vec<UserId>, StorageError> {
        let rows =
            sqlx::query("SELECT blocked_id FROM blocks WHERE blocker_id = $1 ORDER BY blocked_id")
                .bind(blocker_id.get())
                .fetch_all(self.pool())
                .await
                .map_err(err)?;
        Ok(rows
            .iter()
            .filter_map(|row| row.try_get::<i32, _>("blocked_id").ok())
            .filter_map(UserId::new)
            .collect())
    }

    async fn is_blocked(
        &self,
        blocker_id: UserId,
        blocked_id: UserId,
    ) -> Result<bool, StorageError> {
        let row = sqlx::query(
            "SELECT 1 AS present FROM blocks WHERE blocker_id = $1 AND blocked_id = $2",
        )
        .bind(blocker_id.get())
        .bind(blocked_id.get())
        .fetch_optional(self.pool())
        .await
        .map_err(err)?;
        Ok(row.is_some())
    }

    async fn add_mute(
        &self,
        muter_id: UserId,
        muted_id: UserId,
        at: Timestamp,
    ) -> Result<bool, StorageError> {
        let result = sqlx::query(
            "INSERT INTO mutes (muter_id, muted_id, created_at) VALUES ($1, $2, $3) \
             ON CONFLICT (muter_id, muted_id) DO NOTHING",
        )
        .bind(muter_id.get())
        .bind(muted_id.get())
        .bind(at.unix())
        .execute(self.pool())
        .await
        .map_err(err)?;
        Ok(result.rows_affected() > 0)
    }

    async fn remove_mute(&self, muter_id: UserId, muted_id: UserId) -> Result<bool, StorageError> {
        let result = sqlx::query("DELETE FROM mutes WHERE muter_id = $1 AND muted_id = $2")
            .bind(muter_id.get())
            .bind(muted_id.get())
            .execute(self.pool())
            .await
            .map_err(err)?;
        Ok(result.rows_affected() > 0)
    }

    async fn list_mutes(&self, muter_id: UserId) -> Result<Vec<UserId>, StorageError> {
        let rows = sqlx::query("SELECT muted_id FROM mutes WHERE muter_id = $1 ORDER BY muted_id")
            .bind(muter_id.get())
            .fetch_all(self.pool())
            .await
            .map_err(err)?;
        Ok(rows
            .iter()
            .filter_map(|row| row.try_get::<i32, _>("muted_id").ok())
            .filter_map(UserId::new)
            .collect())
    }

    async fn is_muted(&self, muter_id: UserId, muted_id: UserId) -> Result<bool, StorageError> {
        let row =
            sqlx::query("SELECT 1 AS present FROM mutes WHERE muter_id = $1 AND muted_id = $2")
                .bind(muter_id.get())
                .bind(muted_id.get())
                .fetch_optional(self.pool())
                .await
                .map_err(err)?;
        Ok(row.is_some())
    }

    async fn create_channel(&self, new: &NewChannel) -> Result<SocialChannel, StorageError> {
        let row = sqlx::query(
            "INSERT INTO channels (name, topic, kind, moderated, history_enabled, created_at) \
             VALUES ($1, $2, $3, $4, $5, $6) \
             RETURNING id, name, topic, kind, moderated, history_enabled, created_at",
        )
        .bind(&new.name)
        .bind(&new.topic)
        .bind(new.kind.as_str())
        .bind(new.moderated)
        .bind(new.history_enabled)
        .bind(new.created_at.unix())
        .fetch_one(self.pool())
        .await
        .map_err(|e| {
            if is_unique_violation(&e) {
                StorageError::Other(format!("a channel named '{}' already exists", new.name))
            } else {
                err(e)
            }
        })?;
        map_channel_row(&row)
    }

    async fn find_channel_by_name(
        &self,
        name: &str,
    ) -> Result<Option<SocialChannel>, StorageError> {
        let row = sqlx::query(
            "SELECT id, name, topic, kind, moderated, history_enabled, created_at \
             FROM channels WHERE name = $1",
        )
        .bind(name)
        .fetch_optional(self.pool())
        .await
        .map_err(err)?;
        row.as_ref().map(map_channel_row).transpose()
    }

    async fn find_channel_by_id(
        &self,
        id: ChannelId,
    ) -> Result<Option<SocialChannel>, StorageError> {
        let row = sqlx::query(
            "SELECT id, name, topic, kind, moderated, history_enabled, created_at \
             FROM channels WHERE id = $1",
        )
        .bind(i64::try_from(id.0).map_err(err)?)
        .fetch_optional(self.pool())
        .await
        .map_err(err)?;
        row.as_ref().map(map_channel_row).transpose()
    }

    async fn list_public_channels(&self) -> Result<Vec<SocialChannel>, StorageError> {
        let rows = sqlx::query(
            "SELECT id, name, topic, kind, moderated, history_enabled, created_at \
             FROM channels WHERE kind = 'public' ORDER BY id",
        )
        .fetch_all(self.pool())
        .await
        .map_err(err)?;
        rows.iter().map(map_channel_row).collect()
    }

    async fn find_pm_channel(
        &self,
        a: UserId,
        b: UserId,
    ) -> Result<Option<SocialChannel>, StorageError> {
        let name = SocialChannel::pm_name(a, b);
        self.find_channel_by_name(&name).await
    }

    async fn add_member(
        &self,
        channel_id: ChannelId,
        user_id: UserId,
        at: Timestamp,
    ) -> Result<bool, StorageError> {
        let result = sqlx::query(
            "INSERT INTO channel_members (channel_id, user_id, joined_at) VALUES ($1, $2, $3) \
             ON CONFLICT (channel_id, user_id) DO NOTHING",
        )
        .bind(i64::try_from(channel_id.0).map_err(err)?)
        .bind(user_id.get())
        .bind(at.unix())
        .execute(self.pool())
        .await
        .map_err(err)?;
        Ok(result.rows_affected() > 0)
    }

    async fn remove_member(
        &self,
        channel_id: ChannelId,
        user_id: UserId,
    ) -> Result<bool, StorageError> {
        let result =
            sqlx::query("DELETE FROM channel_members WHERE channel_id = $1 AND user_id = $2")
                .bind(i64::try_from(channel_id.0).map_err(err)?)
                .bind(user_id.get())
                .execute(self.pool())
                .await
                .map_err(err)?;
        Ok(result.rows_affected() > 0)
    }

    async fn is_member(
        &self,
        channel_id: ChannelId,
        user_id: UserId,
    ) -> Result<bool, StorageError> {
        let row = sqlx::query(
            "SELECT 1 AS present FROM channel_members WHERE channel_id = $1 AND user_id = $2",
        )
        .bind(i64::try_from(channel_id.0).map_err(err)?)
        .bind(user_id.get())
        .fetch_optional(self.pool())
        .await
        .map_err(err)?;
        Ok(row.is_some())
    }

    async fn find_membership(
        &self,
        channel_id: ChannelId,
        user_id: UserId,
    ) -> Result<Option<ChannelMembership>, StorageError> {
        let row = sqlx::query(
            "SELECT channel_id, user_id, joined_at, can_write, last_read_message_id \
             FROM channel_members WHERE channel_id = $1 AND user_id = $2",
        )
        .bind(i64::try_from(channel_id.0).map_err(err)?)
        .bind(user_id.get())
        .fetch_optional(self.pool())
        .await
        .map_err(err)?;
        row.as_ref()
            .map(|row| {
                Ok(ChannelMembership {
                    channel_id,
                    user_id,
                    joined_at: Timestamp::from_unix(row.try_get("joined_at").map_err(err)?),
                    can_write: row.try_get("can_write").map_err(err)?,
                    last_read_message_id: row
                        .try_get::<Option<i64>, _>("last_read_message_id")
                        .map_err(err)?
                        .map(|id| nagoya_social::MessageId(id as u64)),
                })
            })
            .transpose()
    }

    async fn set_last_read(
        &self,
        channel_id: ChannelId,
        user_id: UserId,
        message_id: nagoya_social::MessageId,
    ) -> Result<bool, StorageError> {
        // Monotonic compare-and-set in one statement (osu-web
        // UserChannel.markAsRead: GREATEST(COALESCE(last_read_id, 0), …)).
        let result = sqlx::query(
            "UPDATE channel_members
             SET last_read_message_id = GREATEST(COALESCE(last_read_message_id, 0), $3)
             WHERE channel_id = $1 AND user_id = $2",
        )
        .bind(i64::try_from(channel_id.0).map_err(err)?)
        .bind(user_id.get())
        .bind(i64::try_from(message_id.0).map_err(err)?)
        .execute(self.pool())
        .await
        .map_err(err)?;
        Ok(result.rows_affected() > 0)
    }

    async fn list_members(&self, channel_id: ChannelId) -> Result<Vec<UserId>, StorageError> {
        let rows = sqlx::query(
            "SELECT user_id FROM channel_members WHERE channel_id = $1 ORDER BY user_id",
        )
        .bind(i64::try_from(channel_id.0).map_err(err)?)
        .fetch_all(self.pool())
        .await
        .map_err(err)?;
        Ok(rows
            .iter()
            .filter_map(|row| row.try_get::<i32, _>("user_id").ok())
            .filter_map(UserId::new)
            .collect())
    }

    async fn list_memberships(&self, user_id: UserId) -> Result<Vec<ChannelId>, StorageError> {
        let rows = sqlx::query(
            "SELECT channel_id FROM channel_members WHERE user_id = $1 ORDER BY channel_id",
        )
        .bind(user_id.get())
        .fetch_all(self.pool())
        .await
        .map_err(err)?;
        Ok(rows
            .iter()
            .filter_map(|row| row.try_get::<i64, _>("channel_id").ok())
            .filter_map(|id| u64::try_from(id).ok())
            .map(ChannelId)
            .collect())
    }

    async fn member_count(&self, channel_id: ChannelId) -> Result<u64, StorageError> {
        let row =
            sqlx::query("SELECT COUNT(*) AS count FROM channel_members WHERE channel_id = $1")
                .bind(i64::try_from(channel_id.0).map_err(err)?)
                .fetch_one(self.pool())
                .await
                .map_err(err)?;
        let count: i64 = row.try_get("count").map_err(err)?;
        Ok(u64::try_from(count).unwrap_or(0))
    }

    async fn set_member_write(
        &self,
        channel_id: ChannelId,
        user_id: UserId,
        can_write: bool,
    ) -> Result<bool, StorageError> {
        let result = sqlx::query(
            "UPDATE channel_members SET can_write = $3 WHERE channel_id = $1 AND user_id = $2",
        )
        .bind(i64::try_from(channel_id.0).map_err(err)?)
        .bind(user_id.get())
        .bind(can_write)
        .execute(self.pool())
        .await
        .map_err(err)?;
        Ok(result.rows_affected() > 0)
    }

    async fn add_message(&self, new: &NewMessage) -> Result<ChatMessage, StorageError> {
        let row = sqlx::query(
            "INSERT INTO messages (channel_id, sender_id, content, is_action, client_uuid, sent_at) \
             VALUES ($1, $2, $3, $4, $5, $6) \
             RETURNING id, channel_id, sender_id, content, is_action, client_uuid, sent_at",
        )
        .bind(i64::try_from(new.channel_id.0).map_err(err)?)
        .bind(new.sender_id.get())
        .bind(&new.content)
        .bind(new.is_action)
        .bind(new.client_uuid.as_deref())
        .bind(new.sent_at.unix())
        .fetch_one(self.pool())
        .await
        .map_err(|e| {
            if is_unique_violation(&e) {
                StorageError::DuplicateMessage
            } else {
                err(e)
            }
        })?;
        map_message_row(&row)
    }

    async fn find_message_by_uuid(
        &self,
        channel_id: ChannelId,
        sender_id: UserId,
        uuid: &str,
    ) -> Result<Option<ChatMessage>, StorageError> {
        let row = sqlx::query(
            "SELECT id, channel_id, sender_id, content, is_action, client_uuid, sent_at \
             FROM messages WHERE channel_id = $1 AND sender_id = $2 AND client_uuid = $3",
        )
        .bind(i64::try_from(channel_id.0).map_err(err)?)
        .bind(sender_id.get())
        .bind(uuid)
        .fetch_optional(self.pool())
        .await
        .map_err(err)?;
        row.as_ref().map(map_message_row).transpose()
    }

    async fn find_message_by_id(&self, id: MessageId) -> Result<Option<ChatMessage>, StorageError> {
        let row = sqlx::query(
            "SELECT id, channel_id, sender_id, content, is_action, client_uuid, sent_at \
             FROM messages WHERE id = $1",
        )
        .bind(i64::try_from(id.0).map_err(err)?)
        .fetch_optional(self.pool())
        .await
        .map_err(err)?;
        row.as_ref().map(map_message_row).transpose()
    }

    async fn channel_messages(
        &self,
        channel_id: ChannelId,
        limit: u32,
        since: Option<MessageId>,
        until: Option<MessageId>,
    ) -> Result<Vec<ChatMessage>, StorageError> {
        // Newest-first with the limit applied, then reversed to
        // ascending order — matching the osu-web history semantics.
        let rows = sqlx::query(
            "SELECT id, channel_id, sender_id, content, is_action, client_uuid, sent_at \
             FROM messages WHERE channel_id = $1 \
             AND ($2::BIGINT IS NULL OR id > $2) \
             AND ($3::BIGINT IS NULL OR id < $3) \
             ORDER BY id DESC LIMIT $4",
        )
        .bind(i64::try_from(channel_id.0).map_err(err)?)
        .bind(since.map(|m| i64::try_from(m.0).unwrap_or(i64::MAX)))
        .bind(until.map(|m| i64::try_from(m.0).unwrap_or(i64::MAX)))
        .bind(i64::from(limit))
        .fetch_all(self.pool())
        .await
        .map_err(err)?;
        let mut messages: Vec<ChatMessage> =
            rows.iter().map(map_message_row).collect::<Result<_, _>>()?;
        messages.reverse();
        Ok(messages)
    }

    async fn prune_channel_messages(
        &self,
        channel_id: ChannelId,
        keep: u64,
    ) -> Result<u64, StorageError> {
        let result = sqlx::query(
            "DELETE FROM messages WHERE channel_id = $1 AND id NOT IN ( \
               SELECT id FROM messages WHERE channel_id = $1 ORDER BY id DESC LIMIT $2 \
             )",
        )
        .bind(i64::try_from(channel_id.0).map_err(err)?)
        .bind(i64::try_from(keep).map_err(err)?)
        .execute(self.pool())
        .await
        .map_err(err)?;
        Ok(result.rows_affected())
    }

    async fn add_report(&self, new: &NewReport) -> Result<Report, StorageError> {
        let row = sqlx::query(
            "INSERT INTO reports (reporter_id, target_id, reason, message_id, status, created_at) \
             VALUES ($1, $2, $3, $4, 'open', $5) \
             RETURNING id, reporter_id, target_id, reason, message_id, status, created_at, \
                       resolved_at, resolved_by, resolution",
        )
        .bind(new.reporter_id.get())
        .bind(new.target_id.get())
        .bind(&new.reason)
        .bind(new.message_id.map(|m| i64::try_from(m.0).unwrap_or(0)))
        .bind(new.created_at.unix())
        .fetch_one(self.pool())
        .await
        .map_err(err)?;
        map_report_row(&row)
    }

    async fn find_report(&self, id: ReportId) -> Result<Option<Report>, StorageError> {
        let row = sqlx::query(
            "SELECT id, reporter_id, target_id, reason, message_id, status, created_at, \
                    resolved_at, resolved_by, resolution FROM reports WHERE id = $1",
        )
        .bind(i64::try_from(id.0).map_err(err)?)
        .fetch_optional(self.pool())
        .await
        .map_err(err)?;
        row.as_ref().map(map_report_row).transpose()
    }

    async fn list_reports(
        &self,
        status: Option<ReportStatus>,
        limit: u32,
    ) -> Result<Vec<Report>, StorageError> {
        let rows = sqlx::query(
            "SELECT id, reporter_id, target_id, reason, message_id, status, created_at, \
                    resolved_at, resolved_by, resolution FROM reports \
             WHERE ($1::TEXT IS NULL OR status = $1) ORDER BY id DESC LIMIT $2",
        )
        .bind(status.map(|s| s.as_str()))
        .bind(i64::from(limit))
        .fetch_all(self.pool())
        .await
        .map_err(err)?;
        rows.iter().map(map_report_row).collect()
    }

    async fn resolve_report(
        &self,
        id: ReportId,
        status: ReportStatus,
        resolved_by: UserId,
        resolution: &str,
        at: Timestamp,
    ) -> Result<bool, StorageError> {
        let result = sqlx::query(
            "UPDATE reports SET status = $2, resolved_at = $3, resolved_by = $4, resolution = $5 \
             WHERE id = $1 AND status = 'open'",
        )
        .bind(i64::try_from(id.0).map_err(err)?)
        .bind(status.as_str())
        .bind(at.unix())
        .bind(resolved_by.get())
        .bind(resolution)
        .execute(self.pool())
        .await
        .map_err(err)?;
        Ok(result.rows_affected() > 0)
    }

    async fn add_moderation_action(
        &self,
        new: &NewModerationAction,
    ) -> Result<ModerationAction, StorageError> {
        let row = sqlx::query(
            "INSERT INTO moderation_actions \
               (moderator_id, target_id, kind, reason, channel_id, created_at, expires_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7) \
             RETURNING id, moderator_id, target_id, kind, reason, channel_id, created_at, expires_at",
        )
        .bind(new.moderator_id.get())
        .bind(new.target_id.get())
        .bind(new.kind.as_str())
        .bind(&new.reason)
        .bind(new.channel_id.map(|c| i64::try_from(c.0).unwrap_or(0)))
        .bind(new.created_at.unix())
        .bind(new.expires_at.map(|t| t.unix()))
        .fetch_one(self.pool())
        .await
        .map_err(err)?;
        map_action_row(&row)
    }

    async fn list_moderation_actions(
        &self,
        target: Option<UserId>,
        limit: u32,
    ) -> Result<Vec<ModerationAction>, StorageError> {
        let rows = sqlx::query(
            "SELECT id, moderator_id, target_id, kind, reason, channel_id, created_at, expires_at \
             FROM moderation_actions WHERE ($1::INTEGER IS NULL OR target_id = $1) \
             ORDER BY id DESC LIMIT $2",
        )
        .bind(target.map(|t| t.get()))
        .bind(i64::from(limit))
        .fetch_all(self.pool())
        .await
        .map_err(err)?;
        rows.iter().map(map_action_row).collect()
    }

    async fn set_silence(&self, silence: &Silence) -> Result<(), StorageError> {
        sqlx::query(
            "INSERT INTO silences (user_id, expires_at, reason, moderated_by, created_at) \
             VALUES ($1, $2, $3, $4, $5) \
             ON CONFLICT (user_id) DO UPDATE SET expires_at = EXCLUDED.expires_at, \
               reason = EXCLUDED.reason, moderated_by = EXCLUDED.moderated_by, \
               created_at = EXCLUDED.created_at",
        )
        .bind(silence.user_id.get())
        .bind(silence.expires_at.unix())
        .bind(&silence.reason)
        .bind(silence.moderated_by.get())
        .bind(silence.created_at.unix())
        .execute(self.pool())
        .await
        .map_err(err)?;
        Ok(())
    }

    async fn clear_silence(&self, user_id: UserId) -> Result<bool, StorageError> {
        let result = sqlx::query("DELETE FROM silences WHERE user_id = $1")
            .bind(user_id.get())
            .execute(self.pool())
            .await
            .map_err(err)?;
        Ok(result.rows_affected() > 0)
    }

    async fn get_silence(&self, user_id: UserId) -> Result<Option<Silence>, StorageError> {
        let row = sqlx::query(
            "SELECT user_id, expires_at, reason, moderated_by, created_at FROM silences \
             WHERE user_id = $1",
        )
        .bind(user_id.get())
        .fetch_optional(self.pool())
        .await
        .map_err(err)?;
        row.as_ref()
            .map(|row| {
                Ok(Silence {
                    user_id,
                    expires_at: Timestamp::from_unix(row.try_get("expires_at").map_err(err)?),
                    reason: row.try_get("reason").map_err(err)?,
                    moderated_by: UserId::new(row.try_get("moderated_by").map_err(err)?)
                        .ok_or_else(|| StorageError::Other("invalid silence row".to_owned()))?,
                    created_at: Timestamp::from_unix(row.try_get("created_at").map_err(err)?),
                })
            })
            .transpose()
    }

    async fn set_user_restricted(
        &self,
        user_id: UserId,
        restricted: bool,
    ) -> Result<bool, StorageError> {
        let result = sqlx::query("UPDATE users SET restricted = $2 WHERE id = $1")
            .bind(user_id.get())
            .bind(restricted)
            .execute(self.pool())
            .await
            .map_err(err)?;
        Ok(result.rows_affected() > 0)
    }

    async fn set_user_privileges(
        &self,
        user_id: UserId,
        privileges: ClientPrivileges,
    ) -> Result<bool, StorageError> {
        let result = sqlx::query("UPDATE users SET privileges = $2 WHERE id = $1")
            .bind(user_id.get())
            .bind(i32::from(privileges.0))
            .execute(self.pool())
            .await
            .map_err(err)?;
        Ok(result.rows_affected() > 0)
    }

    async fn revoke_user_sessions(&self, user_id: UserId) -> Result<u64, StorageError> {
        let result =
            sqlx::query("UPDATE sessions SET state = $2 WHERE user_id = $1 AND state = $3")
                .bind(user_id.get())
                .bind("revoked")
                .bind("active")
                .execute(self.pool())
                .await
                .map_err(err)?;
        Ok(result.rows_affected())
    }
    // --- notifications (v0.6.0) ---

    async fn add_notification(
        &self,
        new: &nagoya_social::NewNotification,
    ) -> Result<nagoya_social::Notification, StorageError> {
        // ON CONFLICT DO NOTHING + re-select implements idempotent
        // creation on the (user_id, idempotency_key) partial unique
        // index (migration 0014): a retry returns the original row.
        let row = sqlx::query(
            "INSERT INTO notifications
                 (user_id, name, object_type, object_id, source_user_id, details, is_read, created_at, idempotency_key)
             VALUES ($1, $2, $3, $4, $5, $6, FALSE, $7, $8)
             ON CONFLICT DO NOTHING
             RETURNING id, user_id, name, object_type, object_id, source_user_id, details, is_read, created_at",
        )
        .bind(new.user_id.get())
        .bind(&new.name)
        .bind(&new.object_type)
        .bind(new.object_id)
        .bind(new.source_user_id.map(|u| u.get()))
        .bind(&new.details)
        .bind(new.created_at.unix())
        .bind(&new.idempotency_key)
        .fetch_optional(self.pool())
        .await
        .map_err(err)?;
        match row {
            Some(row) => map_notification_row(&row),
            None => {
                // The insert conflicted on the idempotency index;
                // return the originally stored notification.
                let key = new.idempotency_key.as_deref().ok_or_else(|| {
                    StorageError::Other(
                        "notification insert conflicted without an idempotency key".to_owned(),
                    )
                })?;
                let existing = sqlx::query(
                    "SELECT id, user_id, name, object_type, object_id, source_user_id, details, is_read, created_at
                     FROM notifications
                     WHERE user_id = $1 AND idempotency_key = $2",
                )
                .bind(new.user_id.get())
                .bind(key)
                .fetch_one(self.pool())
                .await
                .map_err(err)?;
                map_notification_row(&existing)
            }
        }
    }

    async fn list_notifications(
        &self,
        user_id: UserId,
        limit: u32,
        unread_only: bool,
    ) -> Result<Vec<nagoya_social::Notification>, StorageError> {
        let rows = sqlx::query(
            "SELECT id, user_id, name, object_type, object_id, source_user_id, details, is_read, created_at
             FROM notifications
             WHERE user_id = $1 AND ($2::BOOLEAN = FALSE OR is_read = FALSE)
             ORDER BY id DESC
             LIMIT $3",
        )
        .bind(user_id.get())
        .bind(unread_only)
        .bind(i64::from(limit))
        .fetch_all(self.pool())
        .await
        .map_err(err)?;
        rows.iter().map(map_notification_row).collect()
    }

    async fn unread_notification_count(&self, user_id: UserId) -> Result<u64, StorageError> {
        let row = sqlx::query(
            "SELECT COUNT(*) AS n FROM notifications WHERE user_id = $1 AND is_read = FALSE",
        )
        .bind(user_id.get())
        .fetch_one(self.pool())
        .await
        .map_err(err)?;
        let n: i64 = row.try_get("n").map_err(err)?;
        Ok(n as u64)
    }

    async fn mark_notifications_read(
        &self,
        user_id: UserId,
        ids: &[nagoya_social::NotificationId],
    ) -> Result<u64, StorageError> {
        if ids.is_empty() {
            return Ok(0);
        }
        let id_list: Vec<i64> = ids.iter().map(|id| id.0 as i64).collect();
        let result = sqlx::query(
            "UPDATE notifications SET is_read = TRUE
             WHERE user_id = $1 AND is_read = FALSE AND id = ANY($2)",
        )
        .bind(user_id.get())
        .bind(&id_list)
        .execute(self.pool())
        .await
        .map_err(err)?;
        Ok(result.rows_affected())
    }

    async fn mark_all_notifications_read(&self, user_id: UserId) -> Result<u64, StorageError> {
        let result = sqlx::query(
            "UPDATE notifications SET is_read = TRUE WHERE user_id = $1 AND is_read = FALSE",
        )
        .bind(user_id.get())
        .execute(self.pool())
        .await
        .map_err(err)?;
        Ok(result.rows_affected())
    }

    async fn prune_notifications(&self, user_id: UserId, keep: u64) -> Result<u64, StorageError> {
        let keep = i64::try_from(keep).unwrap_or(i64::MAX);
        let result = sqlx::query(
            "DELETE FROM notifications
             WHERE user_id = $1 AND id NOT IN (
                 SELECT id FROM notifications WHERE user_id = $1 ORDER BY id DESC LIMIT $2
             )",
        )
        .bind(user_id.get())
        .bind(keep)
        .execute(self.pool())
        .await
        .map_err(err)?;
        Ok(result.rows_affected())
    }
}
