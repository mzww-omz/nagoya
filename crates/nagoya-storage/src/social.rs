//! In-memory adapter for the social port (v0.3.0).
//!
//! Deterministic and dependency-free, mirroring the account/score
//! in-memory adapter: used by unit/integration tests and local
//! development without a database.

use async_trait::async_trait;
use nagoya_core::StorageError;
use nagoya_domain::{ClientPrivileges, SessionState, Timestamp, UserId};
use nagoya_social::{
    ChannelId, ChannelKind, ChannelMembership, ChatMessage, MessageId, ModerationAction,
    ModerationActionId, NewChannel, NewMessage, NewModerationAction, NewReport, Report, ReportId,
    ReportStatus, Silence, SocialChannel, SocialRepository,
};

use crate::memory::MemoryStorage;

fn lock(storage: &MemoryStorage) -> std::sync::MutexGuard<'_, crate::memory::Inner> {
    storage.inner.lock().unwrap_or_else(|e| e.into_inner())
}

#[async_trait]
impl SocialRepository for MemoryStorage {
    async fn add_friend(
        &self,
        user_id: UserId,
        friend_id: UserId,
        _at: Timestamp,
    ) -> Result<bool, StorageError> {
        let mut inner = lock(self);
        Ok(inner
            .social
            .friendships
            .insert((user_id.get(), friend_id.get())))
    }

    async fn remove_friend(
        &self,
        user_id: UserId,
        friend_id: UserId,
    ) -> Result<bool, StorageError> {
        let mut inner = lock(self);
        Ok(inner
            .social
            .friendships
            .remove(&(user_id.get(), friend_id.get())))
    }

    async fn list_friends(&self, user_id: UserId) -> Result<Vec<UserId>, StorageError> {
        let inner = lock(self);
        let mut ids: Vec<i32> = inner
            .social
            .friendships
            .iter()
            .filter(|(u, _)| *u == user_id.get())
            .map(|(_, f)| *f)
            .collect();
        ids.sort_unstable();
        Ok(ids.into_iter().map(UserId::new_trusted).collect())
    }

    async fn is_friend(&self, user_id: UserId, friend_id: UserId) -> Result<bool, StorageError> {
        let inner = lock(self);
        Ok(inner
            .social
            .friendships
            .contains(&(user_id.get(), friend_id.get())))
    }

    async fn add_block(
        &self,
        blocker_id: UserId,
        blocked_id: UserId,
        _at: Timestamp,
    ) -> Result<bool, StorageError> {
        let mut inner = lock(self);
        Ok(inner
            .social
            .blocks
            .insert((blocker_id.get(), blocked_id.get())))
    }

    async fn remove_block(
        &self,
        blocker_id: UserId,
        blocked_id: UserId,
    ) -> Result<bool, StorageError> {
        let mut inner = lock(self);
        Ok(inner
            .social
            .blocks
            .remove(&(blocker_id.get(), blocked_id.get())))
    }

    async fn list_blocks(&self, blocker_id: UserId) -> Result<Vec<UserId>, StorageError> {
        let inner = lock(self);
        let mut ids: Vec<i32> = inner
            .social
            .blocks
            .iter()
            .filter(|(b, _)| *b == blocker_id.get())
            .map(|(_, blocked)| *blocked)
            .collect();
        ids.sort_unstable();
        Ok(ids.into_iter().map(UserId::new_trusted).collect())
    }

    async fn is_blocked(
        &self,
        blocker_id: UserId,
        blocked_id: UserId,
    ) -> Result<bool, StorageError> {
        let inner = lock(self);
        Ok(inner
            .social
            .blocks
            .contains(&(blocker_id.get(), blocked_id.get())))
    }

    async fn add_mute(
        &self,
        muter_id: UserId,
        muted_id: UserId,
        _at: Timestamp,
    ) -> Result<bool, StorageError> {
        let mut inner = lock(self);
        Ok(inner.social.mutes.insert((muter_id.get(), muted_id.get())))
    }

    async fn remove_mute(&self, muter_id: UserId, muted_id: UserId) -> Result<bool, StorageError> {
        let mut inner = lock(self);
        Ok(inner.social.mutes.remove(&(muter_id.get(), muted_id.get())))
    }

    async fn list_mutes(&self, muter_id: UserId) -> Result<Vec<UserId>, StorageError> {
        let inner = lock(self);
        let mut ids: Vec<i32> = inner
            .social
            .mutes
            .iter()
            .filter(|(m, _)| *m == muter_id.get())
            .map(|(_, muted)| *muted)
            .collect();
        ids.sort_unstable();
        Ok(ids.into_iter().map(UserId::new_trusted).collect())
    }

    async fn is_muted(&self, muter_id: UserId, muted_id: UserId) -> Result<bool, StorageError> {
        let inner = lock(self);
        Ok(inner
            .social
            .mutes
            .contains(&(muter_id.get(), muted_id.get())))
    }

    async fn create_channel(&self, new: &NewChannel) -> Result<SocialChannel, StorageError> {
        let mut inner = lock(self);
        if inner.social.channel_id_by_name.contains_key(&new.name) {
            return Err(StorageError::Other(format!(
                "a channel named '{}' already exists",
                new.name
            )));
        }
        let id = inner.social.next_channel_id;
        inner.social.next_channel_id = inner
            .social
            .next_channel_id
            .checked_add(1)
            .ok_or_else(|| StorageError::Other("channel ID space exhausted".to_owned()))?;
        let channel = SocialChannel {
            id: ChannelId(id),
            name: new.name.clone(),
            topic: new.topic.clone(),
            kind: new.kind,
            moderated: new.moderated,
            history_enabled: new.history_enabled,
            created_at: new.created_at,
        };
        inner.social.channels_by_id.insert(id, channel.clone());
        inner.social.channel_id_by_name.insert(new.name.clone(), id);
        Ok(channel)
    }

    async fn find_channel_by_name(
        &self,
        name: &str,
    ) -> Result<Option<SocialChannel>, StorageError> {
        let inner = lock(self);
        Ok(inner
            .social
            .channel_id_by_name
            .get(name)
            .and_then(|id| inner.social.channels_by_id.get(id))
            .cloned())
    }

    async fn find_channel_by_id(
        &self,
        id: ChannelId,
    ) -> Result<Option<SocialChannel>, StorageError> {
        let inner = lock(self);
        Ok(inner.social.channels_by_id.get(&id.0).cloned())
    }

    async fn list_public_channels(&self) -> Result<Vec<SocialChannel>, StorageError> {
        let inner = lock(self);
        let mut channels: Vec<SocialChannel> = inner
            .social
            .channels_by_id
            .values()
            .filter(|c| c.kind == ChannelKind::Public)
            .cloned()
            .collect();
        channels.sort_by_key(|c| c.id);
        Ok(channels)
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
        let mut inner = lock(self);
        let key = (channel_id.0, user_id.get());
        if inner.social.members.contains_key(&key) {
            return Ok(false);
        }
        inner.social.members.insert(
            key,
            ChannelMembership {
                channel_id,
                user_id,
                joined_at: at,
                can_write: true,
                last_read_message_id: None,
            },
        );
        Ok(true)
    }

    async fn remove_member(
        &self,
        channel_id: ChannelId,
        user_id: UserId,
    ) -> Result<bool, StorageError> {
        let mut inner = lock(self);
        Ok(inner
            .social
            .members
            .remove(&(channel_id.0, user_id.get()))
            .is_some())
    }

    async fn is_member(
        &self,
        channel_id: ChannelId,
        user_id: UserId,
    ) -> Result<bool, StorageError> {
        let inner = lock(self);
        Ok(inner
            .social
            .members
            .contains_key(&(channel_id.0, user_id.get())))
    }

    async fn find_membership(
        &self,
        channel_id: ChannelId,
        user_id: UserId,
    ) -> Result<Option<ChannelMembership>, StorageError> {
        let inner = lock(self);
        Ok(inner
            .social
            .members
            .get(&(channel_id.0, user_id.get()))
            .cloned())
    }

    async fn set_last_read(
        &self,
        channel_id: ChannelId,
        user_id: UserId,
        message_id: nagoya_social::MessageId,
    ) -> Result<bool, StorageError> {
        let mut inner = lock(self);
        let Some(member) = inner.social.members.get_mut(&(channel_id.0, user_id.get())) else {
            return Ok(false);
        };
        // Monotonic: the marker never moves backwards (osu-web
        // UserChannel.markAsRead GREATEST semantics).
        let current = member.last_read_message_id.map(|id| id.0).unwrap_or(0);
        if message_id.0 > current {
            member.last_read_message_id = Some(message_id);
        }
        Ok(true)
    }

    async fn list_members(&self, channel_id: ChannelId) -> Result<Vec<UserId>, StorageError> {
        let inner = lock(self);
        let mut ids: Vec<i32> = inner
            .social
            .members
            .keys()
            .filter(|(c, _)| *c == channel_id.0)
            .map(|(_, u)| *u)
            .collect();
        ids.sort_unstable();
        Ok(ids.into_iter().map(UserId::new_trusted).collect())
    }

    async fn list_memberships(&self, user_id: UserId) -> Result<Vec<ChannelId>, StorageError> {
        let inner = lock(self);
        let mut ids: Vec<u64> = inner
            .social
            .members
            .keys()
            .filter(|(_, u)| *u == user_id.get())
            .map(|(c, _)| *c)
            .collect();
        ids.sort_unstable();
        Ok(ids.into_iter().map(ChannelId).collect())
    }

    async fn member_count(&self, channel_id: ChannelId) -> Result<u64, StorageError> {
        let inner = lock(self);
        Ok(inner
            .social
            .members
            .keys()
            .filter(|(c, _)| *c == channel_id.0)
            .count() as u64)
    }

    async fn set_member_write(
        &self,
        channel_id: ChannelId,
        user_id: UserId,
        can_write: bool,
    ) -> Result<bool, StorageError> {
        let mut inner = lock(self);
        match inner.social.members.get_mut(&(channel_id.0, user_id.get())) {
            Some(membership) => {
                membership.can_write = can_write;
                Ok(true)
            }
            None => Ok(false),
        }
    }

    async fn add_message(&self, new: &NewMessage) -> Result<ChatMessage, StorageError> {
        let mut inner = lock(self);
        if let Some(uuid) = &new.client_uuid {
            let key = (new.channel_id.0, new.sender_id.get(), uuid.clone());
            if inner.social.message_id_by_uuid.contains_key(&key) {
                return Err(StorageError::DuplicateMessage);
            }
        }
        let id = inner.social.next_message_id;
        inner.social.next_message_id = inner
            .social
            .next_message_id
            .checked_add(1)
            .ok_or_else(|| StorageError::Other("message ID space exhausted".to_owned()))?;
        let message = ChatMessage {
            id: MessageId(id),
            channel_id: new.channel_id,
            sender_id: new.sender_id,
            content: new.content.clone(),
            is_action: new.is_action,
            client_uuid: new.client_uuid.clone(),
            sent_at: new.sent_at,
        };
        inner.social.messages_by_id.insert(id, message.clone());
        inner
            .social
            .message_ids_by_channel
            .entry(new.channel_id.0)
            .or_default()
            .push(id);
        if let Some(uuid) = &new.client_uuid {
            inner
                .social
                .message_id_by_uuid
                .insert((new.channel_id.0, new.sender_id.get(), uuid.clone()), id);
        }
        Ok(message)
    }

    async fn find_message_by_uuid(
        &self,
        channel_id: ChannelId,
        sender_id: UserId,
        uuid: &str,
    ) -> Result<Option<ChatMessage>, StorageError> {
        let inner = lock(self);
        Ok(inner
            .social
            .message_id_by_uuid
            .get(&(channel_id.0, sender_id.get(), uuid.to_owned()))
            .and_then(|id| inner.social.messages_by_id.get(id))
            .cloned())
    }

    async fn find_message_by_id(&self, id: MessageId) -> Result<Option<ChatMessage>, StorageError> {
        let inner = lock(self);
        Ok(inner.social.messages_by_id.get(&id.0).cloned())
    }

    async fn channel_messages(
        &self,
        channel_id: ChannelId,
        limit: u32,
        since: Option<MessageId>,
        until: Option<MessageId>,
    ) -> Result<Vec<ChatMessage>, StorageError> {
        let inner = lock(self);
        let ids = inner
            .social
            .message_ids_by_channel
            .get(&channel_id.0)
            .cloned()
            .unwrap_or_default();
        let mut out = Vec::new();
        // Newest-first collection, then reversed, matching the osu-web
        // history semantics (limit applies to the newest messages).
        for id in ids.iter().rev() {
            if let Some(since) = since {
                if *id <= since.0 {
                    continue;
                }
            }
            if let Some(until) = until {
                if *id >= until.0 {
                    continue;
                }
            }
            if let Some(message) = inner.social.messages_by_id.get(id) {
                out.push(message.clone());
            }
            if out.len() >= limit as usize {
                break;
            }
        }
        out.reverse();
        Ok(out)
    }

    async fn prune_channel_messages(
        &self,
        channel_id: ChannelId,
        keep: u64,
    ) -> Result<u64, StorageError> {
        let mut inner = lock(self);
        let ids = inner
            .social
            .message_ids_by_channel
            .get(&channel_id.0)
            .cloned()
            .unwrap_or_default();
        if ids.len() as u64 <= keep {
            return Ok(0);
        }
        let remove_count = ids.len() - keep as usize;
        let removed: Vec<u64> = ids.iter().take(remove_count).copied().collect();
        for id in &removed {
            if let Some(message) = inner.social.messages_by_id.remove(id) {
                if let Some(uuid) = &message.client_uuid {
                    inner.social.message_id_by_uuid.remove(&(
                        message.channel_id.0,
                        message.sender_id.get(),
                        uuid.clone(),
                    ));
                }
            }
        }
        if let Some(channel_ids) = inner.social.message_ids_by_channel.get_mut(&channel_id.0) {
            channel_ids.drain(..remove_count);
        }
        Ok(removed.len() as u64)
    }

    async fn add_report(&self, new: &NewReport) -> Result<Report, StorageError> {
        let mut inner = lock(self);
        let id = inner.social.next_report_id;
        inner.social.next_report_id = inner
            .social
            .next_report_id
            .checked_add(1)
            .ok_or_else(|| StorageError::Other("report ID space exhausted".to_owned()))?;
        let report = Report {
            id: ReportId(id),
            reporter_id: new.reporter_id,
            target_id: new.target_id,
            reason: new.reason.clone(),
            message_id: new.message_id,
            status: ReportStatus::Open,
            created_at: new.created_at,
            resolved_at: None,
            resolved_by: None,
            resolution: None,
        };
        inner.social.reports_by_id.insert(id, report.clone());
        Ok(report)
    }

    async fn find_report(&self, id: ReportId) -> Result<Option<Report>, StorageError> {
        let inner = lock(self);
        Ok(inner.social.reports_by_id.get(&id.0).cloned())
    }

    async fn list_reports(
        &self,
        status: Option<ReportStatus>,
        limit: u32,
    ) -> Result<Vec<Report>, StorageError> {
        let inner = lock(self);
        let mut reports: Vec<Report> = inner
            .social
            .reports_by_id
            .values()
            .filter(|r| status.is_none_or(|s| r.status == s))
            .cloned()
            .collect();
        reports.sort_by_key(|r| std::cmp::Reverse(r.id));
        reports.truncate(limit as usize);
        Ok(reports)
    }

    async fn resolve_report(
        &self,
        id: ReportId,
        status: ReportStatus,
        resolved_by: UserId,
        resolution: &str,
        at: Timestamp,
    ) -> Result<bool, StorageError> {
        let mut inner = lock(self);
        let Some(report) = inner.social.reports_by_id.get_mut(&id.0) else {
            return Ok(false);
        };
        if report.status != ReportStatus::Open {
            return Ok(false);
        }
        report.status = status;
        report.resolved_at = Some(at);
        report.resolved_by = Some(resolved_by);
        report.resolution = Some(resolution.to_owned());
        Ok(true)
    }

    async fn add_moderation_action(
        &self,
        new: &NewModerationAction,
    ) -> Result<ModerationAction, StorageError> {
        let mut inner = lock(self);
        let id = inner.social.next_action_id;
        inner.social.next_action_id =
            inner.social.next_action_id.checked_add(1).ok_or_else(|| {
                StorageError::Other("moderation action ID space exhausted".to_owned())
            })?;
        let action = ModerationAction {
            id: ModerationActionId(id),
            moderator_id: new.moderator_id,
            target_id: new.target_id,
            kind: new.kind,
            reason: new.reason.clone(),
            channel_id: new.channel_id,
            created_at: new.created_at,
            expires_at: new.expires_at,
        };
        inner.social.actions_by_id.insert(id, action.clone());
        Ok(action)
    }

    async fn list_moderation_actions(
        &self,
        target: Option<UserId>,
        limit: u32,
    ) -> Result<Vec<ModerationAction>, StorageError> {
        let inner = lock(self);
        let mut actions: Vec<ModerationAction> = inner
            .social
            .actions_by_id
            .values()
            .filter(|a| target.is_none_or(|t| a.target_id == t))
            .cloned()
            .collect();
        actions.sort_by_key(|a| std::cmp::Reverse(a.id));
        actions.truncate(limit as usize);
        Ok(actions)
    }

    async fn set_silence(&self, silence: &Silence) -> Result<(), StorageError> {
        let mut inner = lock(self);
        inner
            .social
            .silences
            .insert(silence.user_id.get(), silence.clone());
        Ok(())
    }

    async fn clear_silence(&self, user_id: UserId) -> Result<bool, StorageError> {
        let mut inner = lock(self);
        Ok(inner.social.silences.remove(&user_id.get()).is_some())
    }

    async fn get_silence(&self, user_id: UserId) -> Result<Option<Silence>, StorageError> {
        let inner = lock(self);
        Ok(inner.social.silences.get(&user_id.get()).cloned())
    }

    async fn set_user_restricted(
        &self,
        user_id: UserId,
        restricted: bool,
    ) -> Result<bool, StorageError> {
        let mut inner = lock(self);
        match inner.users_by_id.get_mut(&user_id.get()) {
            Some(row) => {
                row.user.restricted = restricted;
                Ok(true)
            }
            None => Ok(false),
        }
    }

    async fn set_user_privileges(
        &self,
        user_id: UserId,
        privileges: ClientPrivileges,
    ) -> Result<bool, StorageError> {
        let mut inner = lock(self);
        match inner.users_by_id.get_mut(&user_id.get()) {
            Some(row) => {
                row.user.privileges = privileges;
                Ok(true)
            }
            None => Ok(false),
        }
    }

    async fn revoke_user_sessions(&self, user_id: UserId) -> Result<u64, StorageError> {
        let mut inner = lock(self);
        let mut count = 0;
        for row in inner.sessions_by_id.values_mut() {
            if row.session.user_id == user_id && row.session.state == SessionState::Active {
                row.session.state = SessionState::Revoked;
                count += 1;
            }
        }
        Ok(count)
    }

    // --- notifications (v0.6.0) ---

    async fn add_notification(
        &self,
        new: &nagoya_social::NewNotification,
    ) -> Result<nagoya_social::Notification, StorageError> {
        let mut inner = lock(self);
        // Idempotent creation: a retry with the same (recipient, key)
        // returns the originally stored notification.
        if let Some(key) = &new.idempotency_key {
            if let Some(existing) = inner
                .social
                .notification_id_by_idempotency_key
                .get(&(new.user_id.get(), key.clone()))
                .and_then(|id| inner.social.notifications_by_id.get(id))
            {
                return Ok(existing.clone());
            }
        }
        let id = inner.social.next_notification_id;
        inner.social.next_notification_id = inner
            .social
            .next_notification_id
            .checked_add(1)
            .ok_or_else(|| StorageError::Other("notification ID space exhausted".to_owned()))?;
        let notification = nagoya_social::Notification {
            id: nagoya_social::NotificationId(id),
            user_id: new.user_id,
            name: new.name.clone(),
            object_type: new.object_type.clone(),
            object_id: new.object_id,
            source_user_id: new.source_user_id,
            details: new.details.clone(),
            is_read: false,
            created_at: new.created_at,
        };
        inner
            .social
            .notifications_by_id
            .insert(id, notification.clone());
        inner
            .social
            .notification_ids_by_user
            .entry(new.user_id.get())
            .or_default()
            .push(id);
        if let Some(key) = &new.idempotency_key {
            inner
                .social
                .notification_id_by_idempotency_key
                .insert((new.user_id.get(), key.clone()), id);
        }
        Ok(notification)
    }

    async fn list_notifications(
        &self,
        user_id: UserId,
        limit: u32,
        unread_only: bool,
    ) -> Result<Vec<nagoya_social::Notification>, StorageError> {
        let inner = lock(self);
        let Some(ids) = inner.social.notification_ids_by_user.get(&user_id.get()) else {
            return Ok(Vec::new());
        };
        let mut notifications: Vec<nagoya_social::Notification> = ids
            .iter()
            .rev()
            .filter_map(|id| inner.social.notifications_by_id.get(id))
            .filter(|n| !unread_only || !n.is_read)
            .take(limit as usize)
            .cloned()
            .collect();
        notifications.shrink_to_fit();
        Ok(notifications)
    }

    async fn unread_notification_count(&self, user_id: UserId) -> Result<u64, StorageError> {
        let inner = lock(self);
        Ok(inner
            .social
            .notification_ids_by_user
            .get(&user_id.get())
            .map(|ids| {
                ids.iter()
                    .filter(|id| {
                        inner
                            .social
                            .notifications_by_id
                            .get(id)
                            .is_some_and(|n| !n.is_read)
                    })
                    .count() as u64
            })
            .unwrap_or(0))
    }

    async fn mark_notifications_read(
        &self,
        user_id: UserId,
        ids: &[nagoya_social::NotificationId],
    ) -> Result<u64, StorageError> {
        let mut inner = lock(self);
        let mut count = 0;
        for id in ids {
            if let Some(notification) = inner.social.notifications_by_id.get_mut(&id.0) {
                if notification.user_id == user_id && !notification.is_read {
                    notification.is_read = true;
                    count += 1;
                }
            }
        }
        Ok(count)
    }

    async fn mark_all_notifications_read(&self, user_id: UserId) -> Result<u64, StorageError> {
        let mut inner = lock(self);
        let mut count = 0;
        let ids: Vec<u64> = inner
            .social
            .notification_ids_by_user
            .get(&user_id.get())
            .cloned()
            .unwrap_or_default();
        for id in ids {
            if let Some(notification) = inner.social.notifications_by_id.get_mut(&id) {
                if !notification.is_read {
                    notification.is_read = true;
                    count += 1;
                }
            }
        }
        Ok(count)
    }

    async fn prune_notifications(&self, user_id: UserId, keep: u64) -> Result<u64, StorageError> {
        let mut inner = lock(self);
        let ids = inner
            .social
            .notification_ids_by_user
            .get(&user_id.get())
            .cloned()
            .unwrap_or_default();
        if ids.len() as u64 <= keep {
            return Ok(0);
        }
        let remove_count = ids.len() - keep as usize;
        let removed: Vec<u64> = ids.iter().take(remove_count).copied().collect();
        for id in &removed {
            inner.social.notifications_by_id.remove(id);
        }
        // Drop idempotency index entries pointing at removed rows so a
        // later retry with the same key can create a fresh notification.
        inner
            .social
            .notification_id_by_idempotency_key
            .retain(|_, id| !removed.contains(id));
        if let Some(user_ids) = inner
            .social
            .notification_ids_by_user
            .get_mut(&user_id.get())
        {
            user_ids.drain(..remove_count);
        }
        Ok(removed.len() as u64)
    }
}
