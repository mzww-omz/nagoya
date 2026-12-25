//! The social application service: friends, blocks, mutes, channels,
//! membership, messaging, reports and moderation.
//!
//! All business rules are enforced here, once, shared by every gateway
//! (project requirements §8, §11): no gateway duplicates permission
//! logic. The service is transport-independent — it knows nothing about
//! Bancho packets or Lazer JSON.
//!
//! Concurrency rules (§5): repository calls are awaited without holding
//! any lock; the rate limiter and the router hold their mutexes only
//! for short in-memory operations. No global lock is held across a
//! network or database operation.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use nagoya_core::{StorageError, UserRepository};
use nagoya_domain::{ClientPrivileges, Timestamp, User, UserId, Username};

use crate::ports::{
    NewChannel, NewMessage, NewModerationAction, NewNotification, NewReport, SocialRepository,
};
use crate::router::{DeliveryReport, MessageRouter};
use crate::types::{
    ChannelId, ChannelKind, ChannelMembership, ChatMessage, MessageId, ModerationAction,
    ModerationActionKind, Notification, NotificationId, Report, ReportId, ReportStatus, Silence,
    SocialChannel,
};

/// Default maximum message length in characters. The community-verified
/// stable reference truncates at 2000 (bancho.py
/// `SendPrivateMessage.handle`); Nagoya rejects over-long messages
/// instead of truncating (documented difference).
pub const DEFAULT_MESSAGE_MAX_LEN: usize = 2000;

/// Default per-channel message retention (newest messages kept).
pub const DEFAULT_HISTORY_LIMIT: u64 = 1000;

/// Configuration for [`SocialService`]. Defaults are privacy-conscious
/// and suitable for an invite-only community (§6).
#[derive(Debug, Clone)]
pub struct SocialConfig {
    /// Require a friend relationship (target has friended sender) for
    /// direct messages. Default `true` (friend-only DMs by default).
    pub pm_friends_only: bool,
    /// Maximum message length in characters.
    pub message_max_len: usize,
    /// Message rate limit: bucket capacity (messages).
    pub rate_capacity: u32,
    /// Message rate limit: refill rate (messages/second).
    pub rate_refill_per_sec: f64,
    /// Report rate limit: bucket capacity.
    pub report_capacity: u32,
    /// Report rate limit: refill rate (reports/second).
    pub report_refill_per_sec: f64,
    /// Newest messages retained per channel (retention enforcement).
    pub history_limit: u64,
    /// Whether reading a public channel requires membership.
    pub public_read_requires_membership: bool,
    /// Whether writing to a public channel requires membership.
    pub public_write_requires_membership: bool,
    /// Maximum tracked rate-limit buckets across all users; the
    /// least-recently-used bucket is evicted beyond this bound
    /// (bounded resource consumption).
    pub max_rate_limit_buckets: usize,
}

impl Default for SocialConfig {
    fn default() -> Self {
        Self {
            pm_friends_only: true,
            message_max_len: DEFAULT_MESSAGE_MAX_LEN,
            rate_capacity: 10,
            rate_refill_per_sec: 5.0,
            report_capacity: 5,
            report_refill_per_sec: 0.05,
            history_limit: DEFAULT_HISTORY_LIMIT,
            public_read_requires_membership: false,
            public_write_requires_membership: true,
            max_rate_limit_buckets: 4096,
        }
    }
}

/// Service-level social errors. Gateways map these to protocol-specific
/// error responses.
#[derive(Debug, thiserror::Error)]
pub enum SocialError {
    #[error("user, channel, message or report not found")]
    NotFound,
    #[error("operation forbidden: {0}")]
    Forbidden(String),
    #[error("the target has blocked you")]
    Blocked,
    #[error("the target is silenced")]
    TargetSilenced,
    #[error("you are silenced until unix time {0}")]
    Silenced(i64),
    #[error("message exceeds the {max} character limit")]
    TooLong { max: usize },
    #[error("message must not be empty")]
    Empty,
    #[error("notification details must be a JSON object")]
    InvalidNotificationDetails,
    #[error("the recipient disabled this notification category")]
    NotificationDisabled,
    #[error("rate limit exceeded; retry after {0:?}")]
    RateLimited(std::time::Duration),
    #[error("the operation requires a moderator")]
    ModeratorRequired,
    #[error(transparent)]
    Storage(#[from] StorageError),
}

/// The outcome of a private message send.
#[derive(Debug, Clone)]
pub struct PrivateMessageOutcome {
    pub message: ChatMessage,
    /// The PM channel (found or created).
    pub channel: SocialChannel,
    /// The resolved target user.
    pub target_id: UserId,
    pub target_name: Username,
    /// Delivery result for the target's online sessions.
    pub delivery: DeliveryReport,
}

/// The outcome of a channel message send.
#[derive(Debug, Clone)]
pub struct ChannelMessageOutcome {
    pub message: ChatMessage,
    pub channel: SocialChannel,
    pub delivery: DeliveryReport,
}

/// A friend or block list entry with the resolved username.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SocialUserEntry {
    pub user_id: UserId,
    pub username: Username,
}

/// A simple token bucket for rate limiting.
#[derive(Debug, Clone)]
struct TokenBucket {
    tokens: f64,
    last_refill: Instant,
}

impl TokenBucket {
    fn new(capacity: u32) -> Self {
        Self {
            tokens: f64::from(capacity),
            last_refill: Instant::now(),
        }
    }

    /// Consume one token if available; returns the retry-after duration
    /// when empty.
    fn try_consume(
        &mut self,
        capacity: u32,
        refill_per_sec: f64,
    ) -> Result<(), std::time::Duration> {
        let now = Instant::now();
        let elapsed = now.duration_since(self.last_refill).as_secs_f64();
        self.last_refill = now;
        self.tokens = (self.tokens + elapsed * refill_per_sec).min(f64::from(capacity));
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            Ok(())
        } else {
            let missing = 1.0 - self.tokens;
            Err(std::time::Duration::from_secs_f64(
                missing / refill_per_sec.max(f64::EPSILON),
            ))
        }
    }
}

/// Insert-or-get a rate-limit bucket, evicting the least-recently-used
/// entry when the map is at its bound (bounded resource consumption;
/// an evicted user simply starts over with a fresh bucket, which never
/// weakens the limit for tracked users).
fn bucket_for(
    buckets: &mut HashMap<UserId, TokenBucket>,
    user_id: UserId,
    capacity: u32,
    max_entries: usize,
) -> &mut TokenBucket {
    if !buckets.contains_key(&user_id) && buckets.len() >= max_entries {
        if let Some(oldest) = buckets
            .iter()
            .min_by_key(|(_, bucket)| bucket.last_refill)
            .map(|(id, _)| *id)
        {
            buckets.remove(&oldest);
        }
    }
    buckets
        .entry(user_id)
        .or_insert_with(|| TokenBucket::new(capacity))
}

/// The social service. Shared by all gateways.
pub struct SocialService {
    repo: Arc<dyn SocialRepository>,
    users: Arc<dyn UserRepository>,
    router: Arc<MessageRouter>,
    config: SocialConfig,
    /// Per-user message rate buckets (ephemeral; in-memory).
    message_buckets: Mutex<HashMap<UserId, TokenBucket>>,
    /// Per-user report rate buckets.
    report_buckets: Mutex<HashMap<UserId, TokenBucket>>,
    /// Per-user notification/privacy preferences (v0.11.0); `None`
    /// keeps the pre-v0.11.0 behavior (all categories generated,
    /// global PM policy only).
    preferences: Option<Arc<nagoya_core::PreferenceService>>,
}

impl SocialService {
    /// Create the service over a repository, user repository and router.
    pub fn new(
        repo: Arc<dyn SocialRepository>,
        users: Arc<dyn UserRepository>,
        router: Arc<MessageRouter>,
        config: SocialConfig,
    ) -> Self {
        Self {
            repo,
            users,
            router,
            config,
            message_buckets: Mutex::new(HashMap::new()),
            report_buckets: Mutex::new(HashMap::new()),
            preferences: None,
        }
    }

    /// Attach the preferences service (v0.11.0). Enables per-user
    /// notification-category filtering in [`SocialService::notify_user`]
    /// and per-user PM permissions in
    /// [`SocialService::send_private_message`]. Without it, behavior
    /// is unchanged.
    pub fn with_preferences(mut self, preferences: Arc<nagoya_core::PreferenceService>) -> Self {
        self.preferences = Some(preferences);
        self
    }

    /// The router (gateways register/drain sessions on it).
    pub fn router(&self) -> &Arc<MessageRouter> {
        &self.router
    }

    /// The configuration.
    pub fn config(&self) -> &SocialConfig {
        &self.config
    }

    // --- internal helpers ---

    async fn load_user(&self, user_id: UserId) -> Result<nagoya_domain::User, SocialError> {
        self.users
            .find_user_by_id(user_id)
            .await?
            .map(|stored| stored.user)
            .ok_or(SocialError::NotFound)
    }

    /// Load a user for a social feature, enforcing ADR-0008: restricted
    /// users are treated as nonexistent, so they get `NotFound` rather
    /// than access to the feature.
    async fn load_social_user(&self, user_id: UserId) -> Result<nagoya_domain::User, SocialError> {
        let user = self.load_user(user_id).await?;
        if user.restricted {
            return Err(SocialError::NotFound);
        }
        Ok(user)
    }

    async fn load_channel(&self, channel_id: ChannelId) -> Result<SocialChannel, SocialError> {
        self.repo
            .find_channel_by_id(channel_id)
            .await?
            .ok_or(SocialError::NotFound)
    }

    /// The active silence of a user, if any.
    pub async fn active_silence(&self, user_id: UserId) -> Result<Option<Silence>, SocialError> {
        let now = Timestamp::now();
        Ok(self
            .repo
            .get_silence(user_id)
            .await?
            .filter(|s| s.is_active(now)))
    }

    /// Whether the user holds the moderator privilege.
    pub async fn is_moderator(&self, user_id: UserId) -> Result<bool, SocialError> {
        Ok(self.load_user(user_id).await?.privileges.is_moderator())
    }

    fn check_message_rate(&self, user_id: UserId) -> Result<(), SocialError> {
        let mut buckets = self
            .message_buckets
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let bucket = bucket_for(
            &mut buckets,
            user_id,
            self.config.rate_capacity,
            self.config.max_rate_limit_buckets,
        );
        bucket
            .try_consume(self.config.rate_capacity, self.config.rate_refill_per_sec)
            .map_err(SocialError::RateLimited)
    }

    fn check_report_rate(&self, user_id: UserId) -> Result<(), SocialError> {
        let mut buckets = self
            .report_buckets
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let bucket = bucket_for(
            &mut buckets,
            user_id,
            self.config.report_capacity,
            self.config.max_rate_limit_buckets,
        );
        bucket
            .try_consume(
                self.config.report_capacity,
                self.config.report_refill_per_sec,
            )
            .map_err(SocialError::RateLimited)
    }

    fn validate_content(&self, content: &str) -> Result<String, SocialError> {
        let trimmed = content.trim();
        if trimmed.is_empty() {
            return Err(SocialError::Empty);
        }
        let len = trimmed.chars().count();
        if len > self.config.message_max_len {
            return Err(SocialError::TooLong {
                max: self.config.message_max_len,
            });
        }
        Ok(trimmed.to_owned())
    }

    /// The sender-side precondition chain shared by both send paths:
    /// user exists, is not restricted, is not silenced, rate budget.
    async fn check_sender(&self, sender_id: UserId) -> Result<nagoya_domain::User, SocialError> {
        let sender = self.load_user(sender_id).await?;
        if sender.restricted {
            return Err(SocialError::Forbidden(
                "restricted accounts cannot use chat".to_owned(),
            ));
        }
        if let Some(silence) = self.active_silence(sender_id).await? {
            return Err(SocialError::Silenced(silence.expires_at.unix()));
        }
        self.check_message_rate(sender_id)?;
        Ok(sender)
    }

    // --- friends ---

    /// Add a friend. Returns `Ok(false)` when the relationship already
    /// existed. Rejects self-friending, unknown targets and pairs where
    /// either side has blocked the other.
    pub async fn add_friend(
        &self,
        user_id: UserId,
        friend_id: UserId,
    ) -> Result<bool, SocialError> {
        if user_id == friend_id {
            return Err(SocialError::Forbidden("cannot friend yourself".to_owned()));
        }
        let target = self.load_user(friend_id).await?;
        if target.restricted {
            return Err(SocialError::NotFound);
        }
        if self.repo.is_blocked(user_id, friend_id).await?
            || self.repo.is_blocked(friend_id, user_id).await?
        {
            return Err(SocialError::Forbidden(
                "cannot friend a blocked user".to_owned(),
            ));
        }
        let added = self
            .repo
            .add_friend(user_id, friend_id, Timestamp::now())
            .await?;
        if added {
            // v0.11.0: converge every connected client of the acting
            // user on the new friend list without polling.
            self.router
                .deliver_friend_added(user_id, friend_id, target.username.as_str());
        }
        Ok(added)
    }

    /// Remove a friend. Returns `Ok(false)` when the relationship did
    /// not exist.
    pub async fn remove_friend(
        &self,
        user_id: UserId,
        friend_id: UserId,
    ) -> Result<bool, SocialError> {
        let removed = self.repo.remove_friend(user_id, friend_id).await?;
        if removed {
            // v0.11.0: converge every connected client of the acting
            // user on the new friend list without polling.
            self.router.deliver_friend_removed(user_id, friend_id);
        }
        Ok(removed)
    }

    /// The user's friend list with resolved usernames.
    pub async fn list_friends(&self, user_id: UserId) -> Result<Vec<SocialUserEntry>, SocialError> {
        let ids = self.repo.list_friends(user_id).await?;
        self.resolve_users(ids).await
    }

    /// Whether `user_id` has friended `friend_id`.
    pub async fn is_friend(&self, user_id: UserId, friend_id: UserId) -> Result<bool, SocialError> {
        Ok(self.repo.is_friend(user_id, friend_id).await?)
    }

    async fn resolve_users(&self, ids: Vec<UserId>) -> Result<Vec<SocialUserEntry>, SocialError> {
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(stored) = self.users.find_user_by_id(id).await? {
                out.push(SocialUserEntry {
                    user_id: id,
                    username: stored.user.username,
                });
            }
        }
        Ok(out)
    }

    // --- blocks ---

    /// Block a user. Returns `Ok(false)` when the block already existed.
    pub async fn block(&self, user_id: UserId, target_id: UserId) -> Result<bool, SocialError> {
        if user_id == target_id {
            return Err(SocialError::Forbidden("cannot block yourself".to_owned()));
        }
        let target = self.load_user(target_id).await?;
        if target.restricted {
            return Err(SocialError::NotFound);
        }
        Ok(self
            .repo
            .add_block(user_id, target_id, Timestamp::now())
            .await?)
    }

    /// Remove a block. Returns `Ok(false)` when it did not exist.
    pub async fn unblock(&self, user_id: UserId, target_id: UserId) -> Result<bool, SocialError> {
        Ok(self.repo.remove_block(user_id, target_id).await?)
    }

    /// The user's block list with resolved usernames.
    pub async fn list_blocks(&self, user_id: UserId) -> Result<Vec<SocialUserEntry>, SocialError> {
        let ids = self.repo.list_blocks(user_id).await?;
        self.resolve_users(ids).await
    }

    // --- mutes ---

    /// Mute a user (channel-message filter for the muter). Returns
    /// `Ok(false)` when the mute already existed.
    pub async fn mute(&self, user_id: UserId, target_id: UserId) -> Result<bool, SocialError> {
        if user_id == target_id {
            return Err(SocialError::Forbidden("cannot mute yourself".to_owned()));
        }
        self.load_user(target_id).await?;
        Ok(self
            .repo
            .add_mute(user_id, target_id, Timestamp::now())
            .await?)
    }

    /// Remove a mute. Returns `Ok(false)` when it did not exist.
    pub async fn unmute(&self, user_id: UserId, target_id: UserId) -> Result<bool, SocialError> {
        Ok(self.repo.remove_mute(user_id, target_id).await?)
    }

    /// The user's mute list with resolved usernames.
    pub async fn list_mutes(&self, user_id: UserId) -> Result<Vec<SocialUserEntry>, SocialError> {
        let ids = self.repo.list_mutes(user_id).await?;
        self.resolve_users(ids).await
    }

    // --- channels ---

    /// Create a channel (administrative operation; callers authorize).
    pub async fn create_channel(
        &self,
        name: &str,
        topic: &str,
        kind: ChannelKind,
        moderated: bool,
        history_enabled: bool,
    ) -> Result<SocialChannel, SocialError> {
        if SocialChannel::validate_name(name, kind).is_none() {
            return Err(SocialError::Forbidden("invalid channel name".to_owned()));
        }
        if topic.chars().count() > SocialChannel::MAX_TOPIC_LEN {
            return Err(SocialError::Forbidden("topic too long".to_owned()));
        }
        if self.repo.find_channel_by_name(name).await?.is_some() {
            return Err(SocialError::Forbidden(
                "a channel with that name already exists".to_owned(),
            ));
        }
        Ok(self
            .repo
            .create_channel(&NewChannel {
                name: name.to_owned(),
                topic: topic.to_owned(),
                kind,
                moderated,
                history_enabled,
                created_at: Timestamp::now(),
            })
            .await?)
    }

    /// Find a channel by name.
    pub async fn find_channel_by_name(
        &self,
        name: &str,
    ) -> Result<Option<SocialChannel>, SocialError> {
        Ok(self.repo.find_channel_by_name(name).await?)
    }

    /// Find a channel by ID.
    pub async fn find_channel_by_id(
        &self,
        id: ChannelId,
    ) -> Result<Option<SocialChannel>, SocialError> {
        Ok(self.repo.find_channel_by_id(id).await?)
    }

    /// All public channels (lazer channel index).
    pub async fn list_public_channels(&self) -> Result<Vec<SocialChannel>, SocialError> {
        Ok(self.repo.list_public_channels().await?)
    }

    /// The channels a user is a member of.
    pub async fn list_memberships(
        &self,
        user_id: UserId,
    ) -> Result<Vec<SocialChannel>, SocialError> {
        let ids = self.repo.list_memberships(user_id).await?;
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(channel) = self.repo.find_channel_by_id(id).await? {
                out.push(channel);
            }
        }
        Ok(out)
    }

    /// The member IDs of a channel (permission: members may list public
    /// channel members; private/PM member lists require membership).
    pub async fn list_members(
        &self,
        user_id: UserId,
        channel_id: ChannelId,
    ) -> Result<Vec<SocialUserEntry>, SocialError> {
        let channel = self.load_channel(channel_id).await?;
        self.check_read(user_id, &channel).await?;
        let ids = self.repo.list_members(channel_id).await?;
        self.resolve_users(ids).await
    }

    /// The number of members of a channel.
    pub async fn member_count(&self, channel_id: ChannelId) -> Result<u64, SocialError> {
        Ok(self.repo.member_count(channel_id).await?)
    }

    /// Join a channel. Public channels are open to any unrestricted,
    /// unsilenced-not-required user; private channels require an existing
    /// membership grant (moderator invite); PM channels require
    /// participation.
    pub async fn join_channel(
        &self,
        user_id: UserId,
        channel_id: ChannelId,
    ) -> Result<SocialChannel, SocialError> {
        let user = self.load_user(user_id).await?;
        if user.restricted {
            return Err(SocialError::Forbidden(
                "restricted accounts cannot join channels".to_owned(),
            ));
        }
        let channel = self.load_channel(channel_id).await?;
        match channel.kind {
            ChannelKind::Public => {}
            ChannelKind::Private => {
                if !self.repo.is_member(channel_id, user_id).await? {
                    return Err(SocialError::Forbidden(
                        "private channels require a moderator invite".to_owned(),
                    ));
                }
            }
            ChannelKind::Pm => {
                let Some((a, b)) = channel.pm_participants() else {
                    return Err(SocialError::NotFound);
                };
                if a != user_id && b != user_id {
                    return Err(SocialError::Forbidden(
                        "not a participant of this conversation".to_owned(),
                    ));
                }
            }
        }
        self.repo
            .add_member(channel_id, user_id, Timestamp::now())
            .await?;
        self.broadcast_channel_info(&channel, user_id).await?;
        // The joining user's own sessions are notified so gateways can
        // push protocol-specific join events (lazer `chat.channel.join`
        // populates the client's socket-side channel map; observed
        // 2026-12-19: without it the actual client fetches the channel
        // on the first message and crashed on the response shape).
        self.router.deliver_channel_joined(&channel, user_id);
        Ok(channel)
    }

    /// Leave a channel. PM conversations cannot be left (they are
    /// derived from the participant pair); public/private channels can.
    pub async fn leave_channel(
        &self,
        user_id: UserId,
        channel_id: ChannelId,
    ) -> Result<bool, SocialError> {
        let channel = self.load_channel(channel_id).await?;
        if channel.kind == ChannelKind::Pm {
            return Err(SocialError::Forbidden(
                "direct-message conversations cannot be left".to_owned(),
            ));
        }
        let removed = self.repo.remove_member(channel_id, user_id).await?;
        if removed {
            self.broadcast_channel_info(&channel, user_id).await?;
        }
        Ok(removed)
    }

    /// Mark a channel as read up to `message_id` (v0.4.1).
    ///
    /// Contract evidence: ppy/osu-web @ `110e9d0`
    /// `ChannelsController@markAsRead` (PUT
    /// `/api/v2/chat/channels/{channel}/mark-as-read/{message}` → 204;
    /// `UserChannel::firstOrFail` → 404 for non-members) and
    /// `UserChannel.markAsRead` (the marker is monotonic:
    /// `GREATEST(COALESCE(last_read_id, 0), messageId)` — it never moves
    /// backwards). The pinned client (ppy/osu @ `88a1332`
    /// `MarkChannelAsReadRequest`) treats the request as
    /// fire-and-forget.
    ///
    /// Authorization: the caller must be able to read the channel
    /// (restricted accounts and non-members of private channels are
    /// rejected) AND hold membership (osu-web's `firstOrFail`).
    pub async fn mark_channel_read(
        &self,
        user_id: UserId,
        channel_id: ChannelId,
        message_id: MessageId,
    ) -> Result<(), SocialError> {
        let channel = self.load_channel(channel_id).await?;
        self.check_read(user_id, &channel).await?;
        let updated = self
            .repo
            .set_last_read(channel_id, user_id, message_id)
            .await?;
        if !updated {
            // osu-web `firstOrFail` on the membership row.
            return Err(SocialError::NotFound);
        }
        Ok(())
    }

    /// Emit a `ChannelInfoUpdated` event to all members except `actor`
    /// (the actor receives the updated info in their direct response).
    async fn broadcast_channel_info(
        &self,
        channel: &SocialChannel,
        actor: UserId,
    ) -> Result<(), SocialError> {
        if channel.kind == ChannelKind::Pm {
            return Ok(());
        }
        let members = self.repo.list_members(channel.id).await?;
        let count = members.len() as u64;
        let recipients: Vec<UserId> = members.into_iter().filter(|m| *m != actor).collect();
        if !recipients.is_empty() {
            self.router.deliver_channel_info(
                channel.id,
                &channel.name,
                &channel.topic,
                count,
                &recipients,
            );
        }
        Ok(())
    }

    /// Grant a user membership in a private channel (moderator only).
    pub async fn invite_to_channel(
        &self,
        moderator_id: UserId,
        channel_id: ChannelId,
        target_id: UserId,
        reason: &str,
    ) -> Result<(), SocialError> {
        self.require_moderator(moderator_id).await?;
        let channel = self.load_channel(channel_id).await?;
        if channel.kind == ChannelKind::Pm {
            return Err(SocialError::Forbidden(
                "PM membership is derived from participants".to_owned(),
            ));
        }
        self.load_user(target_id).await?;
        self.repo
            .add_member(channel_id, target_id, Timestamp::now())
            .await?;
        self.log_action(
            moderator_id,
            target_id,
            ModerationActionKind::Warning,
            &format!("invited to channel {}: {reason}", channel.name),
            Some(channel_id),
            None,
        )
        .await?;
        Ok(())
    }

    // --- read/write permission checks ---

    /// Whether `user_id` may read the channel.
    pub async fn check_read(
        &self,
        user_id: UserId,
        channel: &SocialChannel,
    ) -> Result<(), SocialError> {
        let user = self.load_user(user_id).await?;
        if user.restricted {
            return Err(SocialError::Forbidden(
                "restricted accounts cannot read chat".to_owned(),
            ));
        }
        match channel.kind {
            ChannelKind::Public => {
                if self.config.public_read_requires_membership
                    && !self.repo.is_member(channel.id, user_id).await?
                {
                    return Err(SocialError::Forbidden(
                        "join the channel to read it".to_owned(),
                    ));
                }
                Ok(())
            }
            ChannelKind::Private => {
                if !self.repo.is_member(channel.id, user_id).await? {
                    return Err(SocialError::Forbidden(
                        "private channel membership required".to_owned(),
                    ));
                }
                Ok(())
            }
            ChannelKind::Pm => {
                let Some((a, b)) = channel.pm_participants() else {
                    return Err(SocialError::NotFound);
                };
                if a != user_id && b != user_id {
                    return Err(SocialError::Forbidden(
                        "not a participant of this conversation".to_owned(),
                    ));
                }
                Ok(())
            }
        }
    }

    /// Whether `user_id` may write to the channel.
    pub async fn check_write(
        &self,
        user_id: UserId,
        channel: &SocialChannel,
    ) -> Result<(), SocialError> {
        self.check_read(user_id, channel).await?;
        if let Some(silence) = self.active_silence(user_id).await? {
            return Err(SocialError::Silenced(silence.expires_at.unix()));
        }
        match channel.kind {
            ChannelKind::Public => {
                if self.config.public_write_requires_membership
                    && !self.repo.is_member(channel.id, user_id).await?
                {
                    return Err(SocialError::Forbidden(
                        "join the channel to write to it".to_owned(),
                    ));
                }
            }
            ChannelKind::Private | ChannelKind::Pm => {
                if !self.repo.is_member(channel.id, user_id).await? {
                    return Err(SocialError::Forbidden(
                        "channel membership required".to_owned(),
                    ));
                }
            }
        }
        if channel.moderated && !self.is_moderator(user_id).await? {
            return Err(SocialError::Forbidden(
                "this channel is moderated".to_owned(),
            ));
        }
        if let Some(membership) = self.repo.find_membership(channel.id, user_id).await? {
            if !membership.can_write {
                return Err(SocialError::Forbidden(
                    "your write access to this channel was revoked".to_owned(),
                ));
            }
        }
        Ok(())
    }

    // --- messaging ---

    /// Send a message to a channel. Enforces the full permission
    /// pipeline (sender state, silence, membership, moderated channels,
    /// length, rate limit, client-UUID dedup), persists the message,
    /// prunes history to the retention limit and fans out to recipient
    /// sessions with block/mute filters applied.
    pub async fn send_channel_message(
        &self,
        sender_id: UserId,
        channel_id: ChannelId,
        content: &str,
        is_action: bool,
        client_uuid: Option<&str>,
    ) -> Result<ChannelMessageOutcome, SocialError> {
        let sender = self.check_sender(sender_id).await?;
        let channel = self.load_channel(channel_id).await?;
        if channel.kind == ChannelKind::Pm {
            return Err(SocialError::Forbidden(
                "use the private message path for PM channels".to_owned(),
            ));
        }
        self.check_write(sender_id, &channel).await?;
        let content = self.validate_content(content)?;

        // Client-UUID idempotency: a retried send returns the original.
        if let Some(uuid) = client_uuid {
            if let Some(existing) = self
                .repo
                .find_message_by_uuid(channel_id, sender_id, uuid)
                .await?
            {
                self.notify_message_events(&sender, &channel, &existing, None)
                    .await;
                return Ok(ChannelMessageOutcome {
                    message: existing,
                    channel,
                    delivery: DeliveryReport::default(),
                });
            }
        }

        let message = self
            .persist_message(&channel, sender_id, &content, is_action, client_uuid)
            .await?;

        // Recipient fanout with block/mute filters: a recipient never
        // receives messages from users they have blocked or muted, and
        // the sender does not receive a server copy (client echo).
        let members = self.repo.list_members(channel_id).await?;
        let mut recipients = Vec::with_capacity(members.len());
        for member in members {
            if member == sender_id {
                continue;
            }
            if self.repo.is_blocked(member, sender_id).await? {
                continue;
            }
            if self.repo.is_muted(member, sender_id).await? {
                continue;
            }
            recipients.push(member);
        }
        let delivery = self.router.deliver_channel_message(
            &message,
            &channel.name,
            sender.username.as_str(),
            &recipients,
        );
        self.notify_message_events(&sender, &channel, &message, None)
            .await;
        Ok(ChannelMessageOutcome {
            message,
            channel,
            delivery,
        })
    }

    /// Send a direct message to a username. Enforces sender state,
    /// target existence (restricted targets are treated as
    /// nonexistent), blocks, the friend-only DM policy, target silence,
    /// length and rate limits; finds or creates the PM channel, persists
    /// the message and delivers it to the target's online sessions.
    pub async fn send_private_message(
        &self,
        sender_id: UserId,
        target_name: &str,
        content: &str,
        is_action: bool,
        client_uuid: Option<&str>,
    ) -> Result<PrivateMessageOutcome, SocialError> {
        let sender = self.check_sender(sender_id).await?;
        let content = self.validate_content(content)?;

        let target = self
            .users
            .find_user_by_name(target_name)
            .await?
            .map(|stored| stored.user)
            .ok_or(SocialError::NotFound)?;
        if target.restricted || target.id == sender_id {
            // Restricted users are treated as nonexistent (privacy);
            // messaging yourself is rejected.
            return Err(SocialError::NotFound);
        }
        if self.repo.is_blocked(target.id, sender_id).await? {
            return Err(SocialError::Blocked);
        }
        let sender_is_friend = self.repo.is_friend(target.id, sender_id).await?;
        if let Some(preferences) = &self.preferences {
            // v0.11.0: per-user PM permissions. The operator's global
            // `pm_friends_only` policy remains a floor (a user can
            // restrict further, never silently override it).
            let prefs = preferences.get(target.id).await?;
            if !prefs.allows_pm_from(sender_is_friend, self.config.pm_friends_only) {
                return Err(SocialError::Blocked);
            }
        } else if self.config.pm_friends_only && !sender_is_friend {
            return Err(SocialError::Blocked);
        }
        if self.active_silence(target.id).await?.is_some() {
            return Err(SocialError::TargetSilenced);
        }

        let channel = self.find_or_create_pm_channel(sender_id, target.id).await?;

        if let Some(uuid) = client_uuid {
            if let Some(existing) = self
                .repo
                .find_message_by_uuid(channel.id, sender_id, uuid)
                .await?
            {
                self.notify_message_events(&sender, &channel, &existing, Some(target.id))
                    .await;
                return Ok(PrivateMessageOutcome {
                    message: existing,
                    channel,
                    target_id: target.id,
                    target_name: target.username,
                    delivery: DeliveryReport::default(),
                });
            }
        }

        let message = self
            .persist_message(&channel, sender_id, &content, is_action, client_uuid)
            .await?;
        let delivery = self.router.deliver_private_message(
            &message,
            sender_id,
            sender.username.as_str(),
            target.id,
        );
        self.notify_message_events(&sender, &channel, &message, Some(target.id))
            .await;
        Ok(PrivateMessageOutcome {
            message,
            channel,
            target_id: target.id,
            target_name: target.username,
            delivery,
        })
    }

    /// Find or create the PM channel between two users, ensuring both
    /// participants are members.
    async fn find_or_create_pm_channel(
        &self,
        a: UserId,
        b: UserId,
    ) -> Result<SocialChannel, SocialError> {
        if let Some(existing) = self.repo.find_pm_channel(a, b).await? {
            return Ok(existing);
        }
        let name = SocialChannel::pm_name(a, b);
        // Lost a creation race: re-read before creating.
        if let Some(existing) = self.repo.find_channel_by_name(&name).await? {
            return Ok(existing);
        }
        let channel = self
            .repo
            .create_channel(&NewChannel {
                name: name.clone(),
                topic: String::new(),
                kind: ChannelKind::Pm,
                moderated: false,
                history_enabled: true,
                created_at: Timestamp::now(),
            })
            .await?;
        let now = Timestamp::now();
        self.repo.add_member(channel.id, a, now).await?;
        self.repo.add_member(channel.id, b, now).await?;
        Ok(channel)
    }

    /// Persist a message and enforce the retention limit.
    async fn persist_message(
        &self,
        channel: &SocialChannel,
        sender_id: UserId,
        content: &str,
        is_action: bool,
        client_uuid: Option<&str>,
    ) -> Result<ChatMessage, SocialError> {
        let message = self
            .repo
            .add_message(&NewMessage {
                channel_id: channel.id,
                sender_id,
                content: content.to_owned(),
                is_action,
                client_uuid: client_uuid.map(str::to_owned),
                sent_at: Timestamp::now(),
            })
            .await?;
        // osu-web contract (MessagesController@store): sending a message
        // marks the sender's channel read up to that message.
        let _ = self
            .repo
            .set_last_read(channel.id, sender_id, message.id)
            .await?;
        if channel.history_enabled {
            self.repo
                .prune_channel_messages(channel.id, self.config.history_limit)
                .await?;
        } else {
            // History disabled: retain only the just-written message so
            // live delivery still has a stable ID; history reads are
            // rejected by `history` below.
            self.repo.prune_channel_messages(channel.id, 1).await?;
        }
        Ok(message)
    }

    /// Message history of a channel (permission-checked). `limit` is
    /// clamped to 1..=50, matching the osu-web contract.
    pub async fn history(
        &self,
        user_id: UserId,
        channel_id: ChannelId,
        limit: u32,
        since: Option<MessageId>,
        until: Option<MessageId>,
    ) -> Result<Vec<ChatMessage>, SocialError> {
        let channel = self.load_channel(channel_id).await?;
        self.check_read(user_id, &channel).await?;
        if !channel.history_enabled {
            return Err(SocialError::Forbidden(
                "history is disabled for this channel".to_owned(),
            ));
        }
        let limit = limit.clamp(1, 50);
        let messages = self
            .repo
            .channel_messages(channel_id, limit, since, until)
            .await?;
        // Privacy filter (osu-web `Message::filter` behavior): a user
        // never sees messages from users they have blocked or muted —
        // in live delivery *and* in history reads, so the pull-based
        // lazer gateway cannot bypass the filters.
        let mut filtered = Vec::with_capacity(messages.len());
        for message in messages {
            if message.sender_id == user_id {
                filtered.push(message);
                continue;
            }
            if self.repo.is_blocked(user_id, message.sender_id).await? {
                continue;
            }
            if self.repo.is_muted(user_id, message.sender_id).await? {
                continue;
            }
            filtered.push(message);
        }
        Ok(filtered)
    }

    // --- reports ---

    /// File a report against a user. Rate-limited per reporter.
    pub async fn report(
        &self,
        reporter_id: UserId,
        target_id: UserId,
        reason: &str,
        message_id: Option<MessageId>,
    ) -> Result<Report, SocialError> {
        if reporter_id == target_id {
            return Err(SocialError::Forbidden("cannot report yourself".to_owned()));
        }
        self.load_user(reporter_id).await?;
        let target = self.load_user(target_id).await?;
        if target.restricted {
            return Err(SocialError::NotFound);
        }
        let reason = reason.trim();
        if reason.is_empty() || reason.chars().count() > 1000 {
            return Err(SocialError::Forbidden(
                "report reason must be 1..=1000 characters".to_owned(),
            ));
        }
        self.check_report_rate(reporter_id)?;
        Ok(self
            .repo
            .add_report(&NewReport {
                reporter_id,
                target_id,
                reason: reason.to_owned(),
                message_id,
                created_at: Timestamp::now(),
            })
            .await?)
    }

    /// File a report against a chat message. The message author becomes
    /// the report target (osu-web `ReportsController@store` with
    /// `reportable_type=message`; ppy/osu `ChatReportRequest`).
    /// Rate-limited per reporter like user reports.
    pub async fn report_message(
        &self,
        reporter_id: UserId,
        message_id: MessageId,
        reason: &str,
    ) -> Result<Report, SocialError> {
        let message = self
            .repo
            .find_message_by_id(message_id)
            .await?
            .ok_or(SocialError::NotFound)?;
        self.report(reporter_id, message.sender_id, reason, Some(message_id))
            .await
    }

    /// List reports (moderator only).
    pub async fn list_reports(
        &self,
        moderator_id: UserId,
        status: Option<ReportStatus>,
        limit: u32,
    ) -> Result<Vec<Report>, SocialError> {
        self.require_moderator(moderator_id).await?;
        Ok(self.repo.list_reports(status, limit.clamp(1, 100)).await?)
    }

    /// Find a single report by ID (moderator only, v0.9.0: moderation
    /// dashboard report detail view).
    pub async fn find_report(
        &self,
        moderator_id: UserId,
        report_id: ReportId,
    ) -> Result<Report, SocialError> {
        self.require_moderator(moderator_id).await?;
        self.repo
            .find_report(report_id)
            .await?
            .ok_or(SocialError::NotFound)
    }

    /// Resolve or dismiss a report (moderator only).
    pub async fn resolve_report(
        &self,
        moderator_id: UserId,
        report_id: ReportId,
        status: ReportStatus,
        resolution: &str,
    ) -> Result<Report, SocialError> {
        self.require_moderator(moderator_id).await?;
        if status == ReportStatus::Open {
            return Err(SocialError::Forbidden(
                "resolution status must be resolved or dismissed".to_owned(),
            ));
        }
        let updated = self
            .repo
            .resolve_report(
                report_id,
                status,
                moderator_id,
                resolution,
                Timestamp::now(),
            )
            .await?;
        if !updated {
            return Err(SocialError::NotFound);
        }
        let report = self
            .repo
            .find_report(report_id)
            .await?
            .ok_or(SocialError::NotFound)?;
        // v0.11.0 audit coverage: report resolution/dismissal is
        // recorded against the reported user with the moderator note
        // as context (never reporter identity beyond the audit
        // audience, which is moderators only).
        let kind = match status {
            ReportStatus::Resolved => ModerationActionKind::ReportResolved,
            ReportStatus::Dismissed => ModerationActionKind::ReportDismissed,
            // Rejected at the top of this function; defensive return
            // rather than a panic in a production path.
            ReportStatus::Open => {
                return Err(SocialError::Forbidden(
                    "resolution status must be resolved or dismissed".to_owned(),
                ))
            }
        };
        // Bounded audit context (the note is operator input).
        let context = format!("report #{}: {}", report_id.0, resolution);
        let context: String = context.chars().take(512).collect();
        self.log_action(moderator_id, report.target_id, kind, &context, None, None)
            .await?;
        Ok(report)
    }

    // --- moderation ---

    async fn require_moderator(&self, user_id: UserId) -> Result<(), SocialError> {
        if self.is_moderator(user_id).await? {
            Ok(())
        } else {
            Err(SocialError::ModeratorRequired)
        }
    }

    /// Administrative actions (granting/revoking the moderator
    /// privilege) require the administrator tier — OWNER or
    /// DEVELOPER — not merely moderator (v0.9.1 hardening: a
    /// moderator must not be able to escalate privileges by minting
    /// new moderators).
    async fn require_admin(&self, user_id: UserId) -> Result<(), SocialError> {
        let user = self.load_user(user_id).await?;
        if user.privileges.is_admin() {
            Ok(())
        } else {
            Err(SocialError::Forbidden(
                "administrator privilege required".to_owned(),
            ))
        }
    }

    /// Target protection for moderation actions (v0.9.1 hardening):
    /// the actor's staff rank must be at least the target's, so
    /// insufficiently privileged actors cannot restrict, silence,
    /// kick, or revoke the sessions of protected (higher-tier)
    /// accounts.
    async fn ensure_can_moderate(
        &self,
        actor_id: UserId,
        target: &nagoya_domain::User,
    ) -> Result<(), SocialError> {
        let actor = self.load_user(actor_id).await?;
        if actor.privileges.staff_rank() < target.privileges.staff_rank() {
            return Err(SocialError::Forbidden(
                "insufficient privilege to moderate this account".to_owned(),
            ));
        }
        Ok(())
    }

    /// Record a moderation action in the audit log.
    pub async fn log_action(
        &self,
        moderator_id: UserId,
        target_id: UserId,
        kind: ModerationActionKind,
        reason: &str,
        channel_id: Option<ChannelId>,
        expires_at: Option<Timestamp>,
    ) -> Result<ModerationAction, SocialError> {
        Ok(self
            .repo
            .add_moderation_action(&NewModerationAction {
                moderator_id,
                target_id,
                kind,
                reason: reason.to_owned(),
                channel_id,
                created_at: Timestamp::now(),
                expires_at,
            })
            .await?)
    }

    /// Silence a user (moderator only): they cannot write chat messages
    /// until the silence expires. Auditable.
    pub async fn silence_user(
        &self,
        moderator_id: UserId,
        target_id: UserId,
        duration_secs: i64,
        reason: &str,
    ) -> Result<ModerationAction, SocialError> {
        self.require_moderator(moderator_id).await?;
        if duration_secs <= 0 {
            return Err(SocialError::Forbidden(
                "silence duration must be positive".to_owned(),
            ));
        }
        let target = self.load_user(target_id).await?;
        self.ensure_can_moderate(moderator_id, &target).await?;
        let now = Timestamp::now();
        let expires_at = now.add_seconds(duration_secs);
        self.repo
            .set_silence(&Silence {
                user_id: target_id,
                expires_at,
                reason: reason.to_owned(),
                moderated_by: moderator_id,
                created_at: now,
            })
            .await?;
        self.log_action(
            moderator_id,
            target_id,
            ModerationActionKind::Silence,
            reason,
            None,
            Some(expires_at),
        )
        .await
    }

    /// Remove a user's silence (moderator only). Auditable.
    pub async fn unsilence_user(
        &self,
        moderator_id: UserId,
        target_id: UserId,
        reason: &str,
    ) -> Result<ModerationAction, SocialError> {
        self.require_moderator(moderator_id).await?;
        let target = self.load_user(target_id).await?;
        self.ensure_can_moderate(moderator_id, &target).await?;
        self.repo.clear_silence(target_id).await?;
        self.log_action(
            moderator_id,
            target_id,
            ModerationActionKind::Unsilence,
            reason,
            None,
            None,
        )
        .await
    }

    /// Kick a user from a channel (moderator only). Auditable; the
    /// target's online sessions are notified.
    pub async fn kick_from_channel(
        &self,
        moderator_id: UserId,
        target_id: UserId,
        channel_id: ChannelId,
        reason: &str,
    ) -> Result<ModerationAction, SocialError> {
        self.require_moderator(moderator_id).await?;
        let channel = self.load_channel(channel_id).await?;
        if channel.kind == ChannelKind::Pm {
            return Err(SocialError::Forbidden(
                "cannot kick from a PM conversation".to_owned(),
            ));
        }
        let target = self.load_user(target_id).await?;
        self.ensure_can_moderate(moderator_id, &target).await?;
        self.repo.remove_member(channel_id, target_id).await?;
        self.router
            .deliver_kick(target_id, channel_id, &channel.name);
        self.broadcast_channel_info(&channel, target_id).await?;
        self.log_action(
            moderator_id,
            target_id,
            ModerationActionKind::Kick,
            reason,
            Some(channel_id),
            None,
        )
        .await
    }

    /// Set a user's restricted flag (moderator only). Auditable.
    /// Restricted users are treated as nonexistent by social features.
    pub async fn set_restricted(
        &self,
        moderator_id: UserId,
        target_id: UserId,
        restricted: bool,
        reason: &str,
    ) -> Result<ModerationAction, SocialError> {
        self.require_moderator(moderator_id).await?;
        let target = self.load_user(target_id).await?;
        self.ensure_can_moderate(moderator_id, &target).await?;
        let updated = self.repo.set_user_restricted(target_id, restricted).await?;
        if !updated {
            return Err(SocialError::NotFound);
        }
        let kind = if restricted {
            ModerationActionKind::Restrict
        } else {
            ModerationActionKind::Unrestrict
        };
        self.log_action(moderator_id, target_id, kind, reason, None, None)
            .await
    }

    /// Grant or revoke the moderator privilege (administrator only:
    /// OWNER or DEVELOPER — v0.9.1 hardening; moderators cannot
    /// escalate privileges by minting new moderators). Auditable.
    pub async fn set_moderator(
        &self,
        moderator_id: UserId,
        target_id: UserId,
        grant: bool,
        reason: &str,
    ) -> Result<ModerationAction, SocialError> {
        self.require_admin(moderator_id).await?;
        let user = self.load_user(target_id).await?;
        self.ensure_can_moderate(moderator_id, &user).await?;
        let mut privileges = user.privileges;
        if grant {
            privileges.0 |= ClientPrivileges::MODERATOR;
        } else {
            privileges.0 &= !ClientPrivileges::MODERATOR;
        }
        let updated = self.repo.set_user_privileges(target_id, privileges).await?;
        if !updated {
            return Err(SocialError::NotFound);
        }
        let kind = if grant {
            ModerationActionKind::GrantModerator
        } else {
            ModerationActionKind::RevokeModerator
        };
        self.log_action(moderator_id, target_id, kind, reason, None, None)
            .await
    }

    /// Revoke all active sessions of a user (moderator only).
    /// Auditable. Returns the number of sessions revoked.
    pub async fn revoke_sessions(
        &self,
        moderator_id: UserId,
        target_id: UserId,
        reason: &str,
    ) -> Result<u64, SocialError> {
        self.require_moderator(moderator_id).await?;
        let target = self.load_user(target_id).await?;
        self.ensure_can_moderate(moderator_id, &target).await?;
        let count = self.repo.revoke_user_sessions(target_id).await?;
        self.log_action(
            moderator_id,
            target_id,
            ModerationActionKind::Warning,
            &format!("revoked {count} sessions: {reason}"),
            None,
            None,
        )
        .await?;
        Ok(count)
    }

    /// List moderation actions (moderator only), optionally filtered by
    /// target.
    pub async fn list_moderation_actions(
        &self,
        moderator_id: UserId,
        target: Option<UserId>,
        limit: u32,
    ) -> Result<Vec<ModerationAction>, SocialError> {
        self.require_moderator(moderator_id).await?;
        Ok(self
            .repo
            .list_moderation_actions(target, limit.clamp(1, 100))
            .await?)
    }

    /// The membership record of a user in a channel, if any.
    pub async fn find_membership(
        &self,
        channel_id: ChannelId,
        user_id: UserId,
    ) -> Result<Option<ChannelMembership>, SocialError> {
        Ok(self.repo.find_membership(channel_id, user_id).await?)
    }

    /// The newest message ID in a channel, if the channel has any
    /// message (used to expose `last_message_id` to API clients).
    pub async fn latest_message_id(
        &self,
        channel_id: ChannelId,
    ) -> Result<Option<MessageId>, SocialError> {
        let messages = self
            .repo
            .channel_messages(channel_id, 1, None, None)
            .await?;
        Ok(messages.last().map(|message| message.id))
    }

    /// Mark a private conversation as read through its newest message.
    ///
    /// Contract evidence: bancho.py @ `f10c03a3`
    /// `MailReadService.mark_channel_as_read` (`app/services/mail.py`)
    /// and `osuMarkAsRead` (`app/api/domains/osu.py`): the stable
    /// `channel` query parameter names the conversation partner; unknown
    /// users, empty names and absent conversations are silent no-ops.
    /// Public channel names such as `#osu` are not player usernames and
    /// therefore no-ops as in the reference.
    pub async fn mark_conversation_read(
        &self,
        user_id: UserId,
        target_name: &str,
    ) -> Result<(), SocialError> {
        if target_name.is_empty() {
            return Ok(());
        }
        let Some(target) = self
            .users
            .find_user_by_name(target_name)
            .await?
            .map(|stored| stored.user)
        else {
            return Ok(());
        };
        if target.id == user_id {
            return Ok(());
        }
        let Some(channel) = self.repo.find_pm_channel(user_id, target.id).await? else {
            return Ok(());
        };
        let Some(latest) = self.latest_message_id(channel.id).await? else {
            return Ok(());
        };
        match self.mark_channel_read(user_id, channel.id, latest).await {
            Ok(()) | Err(SocialError::NotFound) => Ok(()),
            Err(err) => Err(err),
        }
    }

    // --- notification generation (v0.7.0 follow-up) ----------------------

    /// Generate the verified osu-web message notifications:
    ///
    /// - `channel_message` for PM messages (osu-web `ChannelMessage` /
    ///   `Message::dispatchNotification` on `pm` channels; details
    ///   `title` truncated to 36 chars, `type`, `cover_url`, `username`);
    /// - `channel_mention` for public-channel messages containing an
    ///   `@username` mention (osu-web `ChannelMention`; details include
    ///   `message_id` and `name`, title truncated to 200 chars).
    ///
    /// Generation is best-effort (upstream dispatches an asynchronous
    /// job after commit): a notification failure never fails the message
    /// send. The recipient-scoped idempotency key (`chat-message:<id>`)
    /// makes retries duplicate-free, and the persisted row is the
    /// reconnect catch-up source.
    async fn notify_message_events(
        &self,
        sender: &User,
        channel: &SocialChannel,
        message: &ChatMessage,
        pm_target: Option<UserId>,
    ) {
        if is_chat_command(&message.content) {
            return;
        }
        let cover_url = format!("https://a.ppy.sh/{}", sender.id.get());
        match channel.kind {
            ChannelKind::Pm => {
                let target = pm_target.or_else(|| {
                    channel
                        .pm_participants()
                        .map(|(a, b)| if a == sender.id { b } else { a })
                });
                let Some(target) = target else { return };
                if target == sender.id {
                    return;
                }
                let details = serde_json::json!({
                    "title": truncate_chars(&message.content, 36),
                    "type": channel.kind.as_str(),
                    "cover_url": cover_url,
                    "username": sender.username.as_str(),
                })
                .to_string();
                if let Err(err) = self
                    .notify_user(&NewNotification {
                        user_id: target,
                        name: "channel_message".to_owned(),
                        object_type: Some("channel".to_owned()),
                        object_id: Some(channel.id.0 as i64),
                        source_user_id: Some(sender.id),
                        details,
                        idempotency_key: Some(format!("chat-message:{}", message.id.0)),
                        created_at: message.sent_at,
                    })
                    .await
                {
                    tracing::debug!(
                        ?err,
                        channel_id = channel.id.0,
                        "channel_message notification skipped"
                    );
                }
            }
            ChannelKind::Public => {
                let Some(mentioned) = parse_channel_mention(&message.content) else {
                    return;
                };
                let target = match self.users.find_user_by_name(mentioned).await {
                    Ok(Some(stored)) => stored.user,
                    Ok(None) => return,
                    Err(err) => {
                        tracing::warn!(?err, "mention lookup failed");
                        return;
                    }
                };
                if target.id == sender.id || target.restricted {
                    return;
                }
                match self.repo.is_blocked(target.id, sender.id).await {
                    Ok(true) => return,
                    Ok(false) => {}
                    Err(err) => {
                        tracing::warn!(?err, "mention block check failed");
                        return;
                    }
                }
                let details = serde_json::json!({
                    "title": truncate_chars(&message.content, 200),
                    "type": channel.kind.as_str(),
                    "cover_url": cover_url,
                    "username": sender.username.as_str(),
                    "message_id": message.id.0,
                    "name": channel.name,
                })
                .to_string();
                if let Err(err) = self
                    .notify_user(&NewNotification {
                        user_id: target.id,
                        name: "channel_mention".to_owned(),
                        object_type: Some("channel".to_owned()),
                        object_id: Some(channel.id.0 as i64),
                        source_user_id: Some(sender.id),
                        details,
                        idempotency_key: Some(format!("chat-message:{}", message.id.0)),
                        created_at: message.sent_at,
                    })
                    .await
                {
                    tracing::debug!(
                        ?err,
                        channel_id = channel.id.0,
                        "channel_mention notification skipped"
                    );
                }
            }
            ChannelKind::Private => {}
        }
    }

    // --- notifications (v0.6.0) ------------------------------------------

    /// Create a persistent notification for a user.
    ///
    /// This is an **internal** API: trusted services (multiplayer
    /// invites, report resolution, moderation) call it through the
    /// composition root; gateways never expose arbitrary notification
    /// creation to clients. The recipient must exist and not be
    /// restricted (restricted users are treated as nonexistent).
    ///
    /// When `new.idempotency_key` is set, retries with the same key
    /// return the originally stored notification (recipient-scoped
    /// uniqueness enforced by the adapters), so callers can safely
    /// retry after timeouts.
    pub async fn notify_user(&self, new: &NewNotification) -> Result<Notification, SocialError> {
        // Recipient must exist and not be restricted (restricted users
        // are treated as nonexistent by all social features).
        match self.users.find_user_by_id(new.user_id).await? {
            Some(stored) if !stored.user.restricted => {}
            _ => return Err(SocialError::NotFound),
        }
        // v0.11.0: the recipient's notification preferences gate
        // generation per category. Distinct from delivery: the
        // persisted row is never created when the category is
        // disabled, so REST listings and realtime events both
        // honor the preference.
        if let Some(preferences) = &self.preferences {
            let prefs = preferences.get(new.user_id).await?;
            if !prefs.notification_enabled(&new.name) {
                return Err(SocialError::NotificationDisabled);
            }
        }
        // The source must also exist and not be restricted (restricted
        // or unknown sources are treated as nonexistent per ADR-0008
        // and omitted). Note: a source restricted *after* creation
        // remains referenced on already-stored notifications; filtering
        // at read time would require a user lookup per listed row.
        let mut new = new.clone();
        if let Some(source) = new.source_user_id {
            match self.users.find_user_by_id(source).await? {
                Some(stored) if !stored.user.restricted => {}
                _ => new.source_user_id = None,
            }
        }
        if new.name.is_empty() || new.name.chars().count() > 64 {
            return Err(SocialError::Forbidden(
                "notification name must be 1..=64 characters".to_owned(),
            ));
        }
        if let Some(key) = &new.idempotency_key {
            let len = key.chars().count();
            if len == 0 || len > 128 {
                return Err(SocialError::Forbidden(
                    "notification idempotency key must be 1..=128 characters".to_owned(),
                ));
            }
        }
        if new.details.len() > 4096 {
            return Err(SocialError::TooLong { max: 4096 });
        }
        // details is embedded verbatim in the API response, where the
        // client model (ppy/osu `APINotification.details`) types it as
        // a JSON object; reject anything else at creation instead of
        // letting gateways render malformed stored text.
        let details_is_object = serde_json::from_str::<serde_json::Value>(&new.details)
            .map(|value| value.is_object())
            .unwrap_or(false);
        if !details_is_object {
            return Err(SocialError::InvalidNotificationDetails);
        }
        let notification = self.repo.add_notification(&new).await?;
        // Push the stored notification to online sessions (lazer
        // `new` WebSocket event / NewPrivateNotificationEvent). The
        // REST bundle remains the persisted reconnect catch-up path.
        self.router
            .deliver_notification(notification.user_id, notification.clone());
        Ok(notification)
    }

    /// A user's notifications, newest first. Users only ever see their
    /// own notifications. Restricted users are treated as nonexistent
    /// (ADR-0008) and get `NotFound`.
    pub async fn list_notifications(
        &self,
        user_id: UserId,
        limit: u32,
        unread_only: bool,
    ) -> Result<Vec<Notification>, SocialError> {
        self.load_social_user(user_id).await?;
        Ok(self
            .repo
            .list_notifications(user_id, limit.min(100), unread_only)
            .await?)
    }

    /// The number of unacknowledged notifications of a user. Restricted
    /// users are treated as nonexistent (ADR-0008).
    pub async fn unread_notification_count(&self, user_id: UserId) -> Result<u64, SocialError> {
        self.load_social_user(user_id).await?;
        Ok(self.repo.unread_notification_count(user_id).await?)
    }

    /// Acknowledge notifications (notification acknowledgment). Only
    /// the recipient's own notifications are affected; unknown IDs are
    /// ignored (idempotent). Returns the number newly marked read.
    /// Restricted users are treated as nonexistent (ADR-0008).
    pub async fn mark_notifications_read(
        &self,
        user_id: UserId,
        ids: &[NotificationId],
    ) -> Result<u64, SocialError> {
        self.load_social_user(user_id).await?;
        if ids.len() > 100 {
            return Err(SocialError::Forbidden(
                "at most 100 notifications can be acknowledged at once".to_owned(),
            ));
        }
        let marked = self.repo.mark_notifications_read(user_id, ids).await?;
        if marked > 0 {
            // v0.11.0: push the authoritative unread count to the
            // user's other connected clients (browser realtime
            // socket); clients that performed the call apply the same
            // transition idempotently.
            let unread = self.repo.unread_notification_count(user_id).await?;
            let raw_ids: Vec<u64> = ids.iter().map(|id| id.0).collect();
            self.router
                .deliver_notifications_read(user_id, raw_ids, unread);
        }
        Ok(marked)
    }

    /// Acknowledge all of a user's notifications. Returns the number
    /// newly marked read. Restricted users are treated as nonexistent
    /// (ADR-0008).
    pub async fn mark_all_notifications_read(&self, user_id: UserId) -> Result<u64, SocialError> {
        self.load_social_user(user_id).await?;
        let marked = self.repo.mark_all_notifications_read(user_id).await?;
        if marked > 0 {
            let unread = self.repo.unread_notification_count(user_id).await?;
            self.router
                .deliver_notifications_read(user_id, Vec::new(), unread);
        }
        Ok(marked)
    }
}

/// osu-web `Message::isUserCommand` (`/^![^ !]/`).
fn is_chat_command(content: &str) -> bool {
    let mut chars = content.chars();
    match (chars.next(), chars.next()) {
        (Some('!'), Some(next)) => next != ' ' && next != '!',
        _ => false,
    }
}

/// osu-web `truncate($text, $limit)` (character count, `...` suffix).
fn truncate_chars(text: &str, limit: usize) -> String {
    let count = text.chars().count();
    if count <= limit {
        return text.to_owned();
    }
    if limit <= 3 {
        return ".".repeat(limit);
    }
    let mut out: String = text.chars().take(limit - 3).collect();
    out.push_str("...");
    out
}

/// osu-web `Message::mention()`: the first `@username` mention where
/// the username uses `[A-Za-z0-9-\[\]_]` and is 3..=15 characters,
/// preceded by start-of-string, whitespace or one of `'",./`.
fn parse_channel_mention(content: &str) -> Option<&str> {
    let chars: Vec<(usize, char)> = content.char_indices().collect();
    let allowed_prefix = |c: char| c.is_whitespace() || matches!(c, '\'' | '"' | ',' | '.' | '/');
    for (index, (byte_index, ch)) in chars.iter().enumerate() {
        if *ch != '@' {
            continue;
        }
        if index > 0 && !allowed_prefix(chars[index - 1].1) {
            continue;
        }
        let start = byte_index + 1;
        let mut end = start;
        let mut length = 0usize;
        for (_, c) in &chars[index + 1..] {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '[' | ']' | '_') {
                end += c.len_utf8();
                length += 1;
            } else {
                break;
            }
        }
        if length == 0 {
            continue;
        }
        // osu-web applies the length check to the first regex match
        // only (it does not fall through to a later mention).
        return (3..=15).contains(&length).then(|| &content[start..end]);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bucket_idle_for(seconds: u64) -> TokenBucket {
        TokenBucket {
            tokens: 0.0,
            last_refill: Instant::now() - std::time::Duration::from_secs(seconds),
        }
    }

    #[test]
    fn rate_limit_buckets_are_bounded_with_lru_eviction() {
        let alice = UserId::new(1).unwrap();
        let bob = UserId::new(2).unwrap();
        let carol = UserId::new(3).unwrap();
        let mut buckets: HashMap<UserId, TokenBucket> = HashMap::new();
        buckets.insert(alice, bucket_idle_for(30));
        buckets.insert(bob, bucket_idle_for(20));

        // At the bound (2): inserting a new key evicts the
        // least-recently-used bucket (alice's).
        let _ = bucket_for(&mut buckets, carol, 5, 2);
        assert_eq!(buckets.len(), 2);
        assert!(!buckets.contains_key(&alice));
        assert!(buckets.contains_key(&bob));
        assert!(buckets.contains_key(&carol));

        // Existing keys are never evicted.
        let _ = bucket_for(&mut buckets, bob, 5, 2);
        assert_eq!(buckets.len(), 2);
        assert!(buckets.contains_key(&bob));
    }
}

#[cfg(test)]
mod notification_helper_tests {
    use super::{parse_channel_mention, truncate_chars};

    #[test]
    fn mention_parser_matches_upstream_first_match_semantics() {
        assert_eq!(parse_channel_mention("hello @bob check"), Some("bob"));
        assert_eq!(parse_channel_mention("@alice"), Some("alice"));
        assert_eq!(parse_channel_mention("(@bob)"), None);
        assert_eq!(parse_channel_mention("x@bob"), None);
        assert_eq!(parse_channel_mention("'@bob_1'"), Some("bob_1"));
        // The first regex match is too short: no fallthrough to a later
        // valid mention (osu-web applies the length check after preg_match).
        assert_eq!(parse_channel_mention("@ab then @bob"), None);
        assert_eq!(parse_channel_mention("@abcdefghijklmnop @bob"), None);
        assert_eq!(parse_channel_mention("@ @bob"), Some("bob"));
    }

    #[test]
    fn truncation_matches_osu_web_truncate_helper() {
        assert_eq!(truncate_chars("short", 36), "short");
        let long = "a".repeat(40);
        let truncated = truncate_chars(&long, 36);
        assert_eq!(truncated.chars().count(), 36);
        assert!(truncated.ends_with("..."));
    }
}
