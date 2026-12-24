//! Storage port for the social domain (hexagonal architecture,
//! ADR-0003). The trait is declared next to the service that consumes
//! it; adapters (in-memory, PostgreSQL) live in `nagoya-storage`.

use async_trait::async_trait;
use nagoya_core::StorageError;
use nagoya_domain::{ClientPrivileges, Timestamp, UserId};

use crate::types::{
    ChannelId, ChannelKind, ChannelMembership, ChatMessage, MessageId, ModerationAction,
    ModerationActionKind, Report, ReportId, ReportStatus, Silence, SocialChannel,
};

/// The data required to create a channel. The ID is assigned by the
/// adapter.
#[derive(Debug, Clone)]
pub struct NewChannel {
    pub name: String,
    pub topic: String,
    pub kind: ChannelKind,
    pub moderated: bool,
    pub history_enabled: bool,
    pub created_at: Timestamp,
}

/// The data required to persist a message. The ID is assigned by the
/// adapter.
#[derive(Debug, Clone)]
pub struct NewMessage {
    pub channel_id: ChannelId,
    pub sender_id: UserId,
    pub content: String,
    pub is_action: bool,
    pub client_uuid: Option<String>,
    pub sent_at: Timestamp,
}

/// The data required to file a report. The ID is assigned by the adapter.
#[derive(Debug, Clone)]
pub struct NewReport {
    pub reporter_id: UserId,
    pub target_id: UserId,
    pub reason: String,
    pub message_id: Option<crate::types::MessageId>,
    pub created_at: Timestamp,
}

/// The data required to record a moderation action. The ID is assigned
/// by the adapter.
#[derive(Debug, Clone)]
pub struct NewModerationAction {
    pub moderator_id: UserId,
    pub target_id: UserId,
    pub kind: ModerationActionKind,
    pub reason: String,
    pub channel_id: Option<ChannelId>,
    pub created_at: Timestamp,
    pub expires_at: Option<Timestamp>,
}

/// The data required to persist a notification. The ID is assigned by
/// the adapter.
#[derive(Debug, Clone)]
pub struct NewNotification {
    pub user_id: UserId,
    pub name: String,
    pub object_type: Option<String>,
    pub object_id: Option<i64>,
    pub source_user_id: Option<UserId>,
    pub details: String,
    /// Optional caller-supplied idempotency key (v0.7.0). When set,
    /// creation is idempotent per recipient: a retry with the same
    /// key returns the originally stored notification instead of
    /// inserting a duplicate row (adapters enforce the uniqueness;
    /// PostgreSQL uses the partial unique index from migration 0014).
    /// `None` preserves the original behavior: every call inserts a
    /// new row.
    pub idempotency_key: Option<String>,
    pub created_at: Timestamp,
}

/// Persistence port for the social graph, channels, messages, reports
/// and moderation records.
#[async_trait]
pub trait SocialRepository: Send + Sync {
    // --- friends ---

    /// Add a friend relationship. Returns `Ok(false)` when it already
    /// existed (idempotent).
    async fn add_friend(
        &self,
        user_id: UserId,
        friend_id: UserId,
        at: Timestamp,
    ) -> Result<bool, StorageError>;

    /// Remove a friend relationship. Returns `Ok(false)` when it did not
    /// exist.
    async fn remove_friend(&self, user_id: UserId, friend_id: UserId)
        -> Result<bool, StorageError>;

    /// The IDs of users `user_id` has friended.
    async fn list_friends(&self, user_id: UserId) -> Result<Vec<UserId>, StorageError>;

    /// Whether `user_id` has friended `friend_id`.
    async fn is_friend(&self, user_id: UserId, friend_id: UserId) -> Result<bool, StorageError>;

    // --- blocks ---

    /// Add a block. Returns `Ok(false)` when it already existed.
    async fn add_block(
        &self,
        blocker_id: UserId,
        blocked_id: UserId,
        at: Timestamp,
    ) -> Result<bool, StorageError>;

    /// Remove a block. Returns `Ok(false)` when it did not exist.
    async fn remove_block(
        &self,
        blocker_id: UserId,
        blocked_id: UserId,
    ) -> Result<bool, StorageError>;

    /// The IDs of users `blocker_id` has blocked.
    async fn list_blocks(&self, blocker_id: UserId) -> Result<Vec<UserId>, StorageError>;

    /// Whether `blocker_id` has blocked `blocked_id`.
    async fn is_blocked(
        &self,
        blocker_id: UserId,
        blocked_id: UserId,
    ) -> Result<bool, StorageError>;

    // --- mutes ---

    /// Add a mute. Returns `Ok(false)` when it already existed.
    async fn add_mute(
        &self,
        muter_id: UserId,
        muted_id: UserId,
        at: Timestamp,
    ) -> Result<bool, StorageError>;

    /// Remove a mute. Returns `Ok(false)` when it did not exist.
    async fn remove_mute(&self, muter_id: UserId, muted_id: UserId) -> Result<bool, StorageError>;

    /// The IDs of users `muter_id` has muted.
    async fn list_mutes(&self, muter_id: UserId) -> Result<Vec<UserId>, StorageError>;

    /// Whether `muter_id` has muted `muted_id`.
    async fn is_muted(&self, muter_id: UserId, muted_id: UserId) -> Result<bool, StorageError>;

    // --- channels ---

    /// Create a channel, assigning the next channel ID.
    async fn create_channel(&self, new: &NewChannel) -> Result<SocialChannel, StorageError>;

    /// Find a channel by its exact name.
    async fn find_channel_by_name(&self, name: &str)
        -> Result<Option<SocialChannel>, StorageError>;

    /// Find a channel by ID.
    async fn find_channel_by_id(
        &self,
        id: ChannelId,
    ) -> Result<Option<SocialChannel>, StorageError>;

    /// All public channels (lazer channel index).
    async fn list_public_channels(&self) -> Result<Vec<SocialChannel>, StorageError>;

    /// The PM channel between two users, if one exists.
    async fn find_pm_channel(
        &self,
        a: UserId,
        b: UserId,
    ) -> Result<Option<SocialChannel>, StorageError>;

    // --- membership ---

    /// Add a member to a channel. Returns `Ok(false)` when already a
    /// member.
    async fn add_member(
        &self,
        channel_id: ChannelId,
        user_id: UserId,
        at: Timestamp,
    ) -> Result<bool, StorageError>;

    /// Remove a member. Returns `Ok(false)` when not a member.
    async fn remove_member(
        &self,
        channel_id: ChannelId,
        user_id: UserId,
    ) -> Result<bool, StorageError>;

    /// Whether `user_id` is a member of the channel.
    async fn is_member(&self, channel_id: ChannelId, user_id: UserId)
        -> Result<bool, StorageError>;

    /// The membership record, if any.
    async fn find_membership(
        &self,
        channel_id: ChannelId,
        user_id: UserId,
    ) -> Result<Option<ChannelMembership>, StorageError>;

    /// Advance a member's read marker to `message_id` (v0.4.1).
    ///
    /// Monotonic compare-and-set: the stored marker becomes
    /// `max(stored, message_id)` and never moves backwards (osu-web
    /// `UserChannel.markAsRead` uses `GREATEST(COALESCE(last_read_id, 0),
    /// …)`). Returns `Ok(false)` when the user is not a member.
    async fn set_last_read(
        &self,
        channel_id: ChannelId,
        user_id: UserId,
        message_id: MessageId,
    ) -> Result<bool, StorageError>;

    /// The member IDs of a channel.
    async fn list_members(&self, channel_id: ChannelId) -> Result<Vec<UserId>, StorageError>;

    /// The channel IDs `user_id` is a member of.
    async fn list_memberships(&self, user_id: UserId) -> Result<Vec<ChannelId>, StorageError>;

    /// The number of members of a channel.
    async fn member_count(&self, channel_id: ChannelId) -> Result<u64, StorageError>;

    /// Set a member's write permission (moderation).
    async fn set_member_write(
        &self,
        channel_id: ChannelId,
        user_id: UserId,
        can_write: bool,
    ) -> Result<bool, StorageError>;

    // --- messages ---

    /// Persist a message, assigning the next message ID.
    ///
    /// Returns [`StorageError::DuplicateMessage`] when a message with
    /// the same (channel, sender, client_uuid) already exists — the
    /// idempotency guarantee for client-generated UUIDs.
    async fn add_message(&self, new: &NewMessage) -> Result<ChatMessage, StorageError>;

    /// Find a message by its client UUID within a channel.
    async fn find_message_by_uuid(
        &self,
        channel_id: ChannelId,
        sender_id: UserId,
        uuid: &str,
    ) -> Result<Option<ChatMessage>, StorageError>;

    /// Find a message by its global ID (used to resolve the author of a
    /// reported message, osu-web `ReportsController@store` with
    /// `reportable_type=message`).
    async fn find_message_by_id(
        &self,
        id: crate::types::MessageId,
    ) -> Result<Option<ChatMessage>, StorageError>;

    /// Messages of a channel, ordered by ID ascending. `since` excludes
    /// the given ID (messages after it); `until` excludes it (messages
    /// before it). `limit` caps the result count.
    async fn channel_messages(
        &self,
        channel_id: ChannelId,
        limit: u32,
        since: Option<crate::types::MessageId>,
        until: Option<crate::types::MessageId>,
    ) -> Result<Vec<ChatMessage>, StorageError>;

    /// Delete the oldest messages of a channel beyond the newest `keep`.
    /// Returns the number removed (retention enforcement).
    async fn prune_channel_messages(
        &self,
        channel_id: ChannelId,
        keep: u64,
    ) -> Result<u64, StorageError>;

    // --- reports ---

    /// File a report, assigning the next report ID.
    async fn add_report(&self, new: &NewReport) -> Result<Report, StorageError>;

    /// Find a report by ID.
    async fn find_report(&self, id: ReportId) -> Result<Option<Report>, StorageError>;

    /// List reports, optionally filtered by status, newest first,
    /// capped at `limit`.
    async fn list_reports(
        &self,
        status: Option<ReportStatus>,
        limit: u32,
    ) -> Result<Vec<Report>, StorageError>;

    /// Resolve a report. Returns `Ok(false)` when the report does not
    /// exist or was already resolved.
    async fn resolve_report(
        &self,
        id: ReportId,
        status: ReportStatus,
        resolved_by: UserId,
        resolution: &str,
        at: Timestamp,
    ) -> Result<bool, StorageError>;

    // --- moderation ---

    /// Record a moderation action (audit log), assigning the next ID.
    async fn add_moderation_action(
        &self,
        new: &NewModerationAction,
    ) -> Result<ModerationAction, StorageError>;

    /// List moderation actions, optionally filtered by target, newest
    /// first, capped at `limit`.
    async fn list_moderation_actions(
        &self,
        target: Option<UserId>,
        limit: u32,
    ) -> Result<Vec<ModerationAction>, StorageError>;

    /// Set (or replace) a user's silence.
    async fn set_silence(&self, silence: &Silence) -> Result<(), StorageError>;

    /// Clear a user's silence. Returns `Ok(false)` when none existed.
    async fn clear_silence(&self, user_id: UserId) -> Result<bool, StorageError>;

    /// The user's current silence record, if any (may be expired).
    async fn get_silence(&self, user_id: UserId) -> Result<Option<Silence>, StorageError>;

    // --- account flags (moderation) ---

    /// Set a user's restricted flag. Returns `Ok(false)` when the user
    /// does not exist.
    async fn set_user_restricted(
        &self,
        user_id: UserId,
        restricted: bool,
    ) -> Result<bool, StorageError>;

    /// Set a user's client privileges (e.g. grant/revoke moderator).
    /// Returns `Ok(false)` when the user does not exist.
    async fn set_user_privileges(
        &self,
        user_id: UserId,
        privileges: ClientPrivileges,
    ) -> Result<bool, StorageError>;

    /// Revoke all active sessions of a user. Returns the number revoked.
    async fn revoke_user_sessions(&self, user_id: UserId) -> Result<u64, StorageError>;

    // --- notifications (v0.6.0) ---

    /// Persist a notification for a user, assigning the next ID.
    ///
    /// When `new.idempotency_key` is set, creation is idempotent per
    /// recipient: a call with a key that already exists for this user
    /// returns the originally stored notification rather than
    /// duplicating it.
    async fn add_notification(
        &self,
        new: &NewNotification,
    ) -> Result<crate::types::Notification, StorageError>;

    /// A user's notifications, newest first, capped at `limit`. When
    /// `unread_only` is set, only unacknowledged notifications are
    /// returned.
    async fn list_notifications(
        &self,
        user_id: UserId,
        limit: u32,
        unread_only: bool,
    ) -> Result<Vec<crate::types::Notification>, StorageError>;

    /// The number of unacknowledged notifications of a user.
    async fn unread_notification_count(&self, user_id: UserId) -> Result<u64, StorageError>;

    /// Acknowledge the given notifications of a user (idempotent;
    /// notifications of other users are never touched). Returns the
    /// number newly marked read.
    async fn mark_notifications_read(
        &self,
        user_id: UserId,
        ids: &[crate::types::NotificationId],
    ) -> Result<u64, StorageError>;

    /// Acknowledge all of a user's notifications. Returns the number
    /// newly marked read.
    async fn mark_all_notifications_read(&self, user_id: UserId) -> Result<u64, StorageError>;

    /// Delete a user's oldest notifications beyond the newest `keep`.
    /// Returns the number removed (retention enforcement, v0.7.0).
    ///
    /// This is a maintenance port method: no scheduled job wires it up
    /// yet — triggering retention is the composition root's /
    /// operator's responsibility.
    async fn prune_notifications(&self, user_id: UserId, keep: u64) -> Result<u64, StorageError>;
}
