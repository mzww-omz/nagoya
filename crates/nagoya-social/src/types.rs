//! Social domain types. Transport-independent (ADR-0001): no Bancho
//! packet structures, no Lazer API models, no database types. Gateways
//! translate these to/from their wire representations.

use nagoya_domain::{Timestamp, UserId};

/// A persistent chat channel identifier. Numeric so the lazer API v2
/// contract (`channel_id`) can be honored; the stable gateway addresses
/// channels by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ChannelId(pub u64);

impl std::fmt::Display for ChannelId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// A chat message identifier. Monotonic per channel; the ordering key
/// for history queries and deterministic delivery.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MessageId(pub u64);

impl std::fmt::Display for MessageId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// A user report identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ReportId(pub u64);

/// A moderation audit record identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ModerationActionId(pub u64);

/// The kind of a chat channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChannelKind {
    /// Public channel: any unrestricted user may join (e.g. `#osu`).
    Public,
    /// Restricted channel: membership is granted by moderators only.
    Private,
    /// Direct-message channel between exactly two users.
    Pm,
}

impl ChannelKind {
    /// The osu-web channel `type` string (primary evidence:
    /// ppy/osu-web `app/Models/Chat/Channel.php` type constants).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Public => "public",
            Self::Private => "private",
            Self::Pm => "pm",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "public" => Some(Self::Public),
            "private" => Some(Self::Private),
            "pm" => Some(Self::Pm),
            _ => None,
        }
    }
}

/// A persistent chat channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SocialChannel {
    pub id: ChannelId,
    /// The channel name. Public/private channels use the osu! convention
    /// of a leading `#`. PM channels use the internal deterministic form
    /// [`SocialChannel::pm_name`]; gateways render the partner's username
    /// as the display name per viewer.
    pub name: String,
    pub topic: String,
    pub kind: ChannelKind,
    /// When true, only moderators may write (read stays open to members).
    pub moderated: bool,
    /// Whether message history is retained and readable for this channel.
    pub history_enabled: bool,
    pub created_at: Timestamp,
}

impl SocialChannel {
    /// Maximum channel name length (matches the domain `Channel` policy).
    pub const MAX_NAME_LEN: usize = 64;
    /// Maximum topic length.
    pub const MAX_TOPIC_LEN: usize = 256;

    /// Validate and construct a public/private channel name.
    pub fn validate_name(name: &str, kind: ChannelKind) -> Option<()> {
        if name.len() > Self::MAX_NAME_LEN || name.chars().any(|c| c.is_control()) {
            return None;
        }
        match kind {
            ChannelKind::Public | ChannelKind::Private => name.starts_with('#').then_some(()),
            ChannelKind::Pm => Self::parse_pm_name(name).map(|_| ()),
        }
    }

    /// The internal deterministic name of the PM channel between two
    /// users (order-independent).
    pub fn pm_name(a: UserId, b: UserId) -> String {
        let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
        format!("pm:{}:{}", lo.get(), hi.get())
    }

    /// Parse an internal PM channel name back into the participant pair.
    pub fn parse_pm_name(name: &str) -> Option<(UserId, UserId)> {
        let rest = name.strip_prefix("pm:")?;
        let (a, b) = rest.split_once(':')?;
        let a = UserId::new(a.parse().ok()?)?;
        let b = UserId::new(b.parse().ok()?)?;
        (a != b).then_some((a, b))
    }

    /// The participant pair of a PM channel.
    pub fn pm_participants(&self) -> Option<(UserId, UserId)> {
        (self.kind == ChannelKind::Pm).then(|| Self::parse_pm_name(&self.name))?
    }

    /// The display name of this channel for a given viewer: PM channels
    /// show the *partner's* name (resolved by the gateway), others show
    /// the channel name.
    pub fn display_name_for(&self, viewer: UserId, partner_name: Option<&str>) -> String {
        if self.kind == ChannelKind::Pm
            && self
                .pm_participants()
                .is_some_and(|(a, b)| a == viewer || b == viewer)
        {
            if let Some(name) = partner_name {
                return name.to_owned();
            }
        }
        self.name.clone()
    }
}

/// A user's membership in a channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelMembership {
    pub channel_id: ChannelId,
    pub user_id: UserId,
    pub joined_at: Timestamp,
    /// Per-member write permission (moderators can revoke write access
    /// without removing membership).
    pub can_write: bool,
    /// The newest message the member has marked as read (v0.4.1,
    /// `PUT …/mark-as-read/{message}`; osu-web `UserChannel.last_read_id`).
    /// Monotonic: the marker never moves backwards.
    pub last_read_message_id: Option<MessageId>,
}

/// A persisted chat message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatMessage {
    pub id: MessageId,
    pub channel_id: ChannelId,
    pub sender_id: UserId,
    pub content: String,
    pub is_action: bool,
    /// Client-generated idempotency key (lazer `uuid` parameter);
    /// deduplicated per (channel, sender).
    pub client_uuid: Option<String>,
    pub sent_at: Timestamp,
}

/// A friend relationship (directed: `user_id` has friended `friend_id`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Friendship {
    pub user_id: UserId,
    pub friend_id: UserId,
    pub created_at: Timestamp,
}

/// A block relationship (directed): `blocker_id` blocked `blocked_id`.
///
/// Nagoya semantics (documented in `docs/compatibility.md`): the blocker
/// never receives the blocked user's messages (channels and PMs), and
/// PMs from the blocked user to the blocker are rejected. The blocked
/// user still receives the blocker's messages (one-directional, matching
/// the community-verified bancho.py delivery filter).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub blocker_id: UserId,
    pub blocked_id: UserId,
    pub created_at: Timestamp,
}

/// A mute relationship (directed): `muter_id` muted `muted_id`.
///
/// Nagoya semantics: the muter does not receive the muted user's
/// *channel* messages. PMs are unaffected (a mute is chat-noise
/// reduction, not a hard block).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mute {
    pub muter_id: UserId,
    pub muted_id: UserId,
    pub created_at: Timestamp,
}

/// A moderation silence: the user cannot write chat messages until
/// `expires_at`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Silence {
    pub user_id: UserId,
    pub expires_at: Timestamp,
    pub reason: String,
    pub moderated_by: UserId,
    pub created_at: Timestamp,
}

impl Silence {
    /// Whether the silence is still active at `now`.
    pub fn is_active(&self, now: Timestamp) -> bool {
        self.expires_at > now
    }
}

/// The status of a user report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReportStatus {
    Open,
    Resolved,
    Dismissed,
}

impl ReportStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Resolved => "resolved",
            Self::Dismissed => "dismissed",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "open" => Some(Self::Open),
            "resolved" => Some(Self::Resolved),
            "dismissed" => Some(Self::Dismissed),
            _ => None,
        }
    }
}

/// A user report against another user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub id: ReportId,
    pub reporter_id: UserId,
    pub target_id: UserId,
    pub reason: String,
    /// The reported message, when the report references one.
    pub message_id: Option<MessageId>,
    pub status: ReportStatus,
    pub created_at: Timestamp,
    pub resolved_at: Option<Timestamp>,
    pub resolved_by: Option<UserId>,
    pub resolution: Option<String>,
}

/// The kind of a moderation action (audit log entry).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModerationActionKind {
    Silence,
    Unsilence,
    Kick,
    Restrict,
    Unrestrict,
    GrantModerator,
    RevokeModerator,
    Warning,
    /// A user report was resolved (v0.11.0 audit coverage).
    ReportResolved,
    /// A user report was dismissed (v0.11.0 audit coverage).
    ReportDismissed,
}

impl ModerationActionKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Silence => "silence",
            Self::Unsilence => "unsilence",
            Self::Kick => "kick",
            Self::Restrict => "restrict",
            Self::Unrestrict => "unrestrict",
            Self::GrantModerator => "grant_moderator",
            Self::RevokeModerator => "revoke_moderator",
            Self::Warning => "warning",
            Self::ReportResolved => "report_resolved",
            Self::ReportDismissed => "report_dismissed",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "silence" => Self::Silence,
            "unsilence" => Self::Unsilence,
            "kick" => Self::Kick,
            "restrict" => Self::Restrict,
            "unrestrict" => Self::Unrestrict,
            "grant_moderator" => Self::GrantModerator,
            "revoke_moderator" => Self::RevokeModerator,
            "warning" => Self::Warning,
            "report_resolved" => Self::ReportResolved,
            "report_dismissed" => Self::ReportDismissed,
            _ => return None,
        })
    }
}

/// An auditable moderation action taken by a moderator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModerationAction {
    pub id: ModerationActionId,
    pub moderator_id: UserId,
    pub target_id: UserId,
    pub kind: ModerationActionKind,
    pub reason: String,
    pub channel_id: Option<ChannelId>,
    pub created_at: Timestamp,
    pub expires_at: Option<Timestamp>,
}

/// A persistent notification identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NotificationId(pub u64);

impl std::fmt::Display for NotificationId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// A persistent per-user notification (v0.6.0).
///
/// Contract evidence (primary): osu-web @ `110e9d0`
/// `app/Transformers/NotificationTransformer.php` — the API exposes
/// `id`, `name`, `created_at`, `object_type`, `object_id`,
/// `source_user_id`, `is_read` and `details`.
///
/// Documented deviation: osu-web stores a shared `notifications` row
/// plus per-user `user_notifications` read-state rows; Nagoya stores
/// one row per recipient (notifications are generated per user, e.g.
/// room invites and report resolutions), with `is_read` on the same
/// row. The API response shape is unchanged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    pub id: NotificationId,
    /// The recipient.
    pub user_id: UserId,
    /// The notification kind (e.g. `room_invite`, `report_resolved`).
    pub name: String,
    /// The related object kind, when any (e.g. `room`, `report`).
    pub object_type: Option<String>,
    /// The related object identifier, when any.
    pub object_id: Option<i64>,
    /// The user who caused the notification, when any.
    pub source_user_id: Option<UserId>,
    /// Opaque JSON object text with kind-specific details; gateways
    /// embed it in the API response.
    pub details: String,
    /// Whether the recipient has acknowledged the notification.
    pub is_read: bool,
    pub created_at: Timestamp,
}
