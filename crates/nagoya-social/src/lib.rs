//! # nagoya-social
//!
//! The transport-independent social layer of Nagoya (v0.3.0 milestone):
//! friend relationships, blocking, muting, public and restricted
//! channels, channel membership, direct messages, message permissions,
//! user reports and auditable moderation actions.
//!
//! Architecture rules (ADR-0001, ADR-0003):
//!
//! - This crate depends only on `nagoya-domain` (identifiers, users,
//!   timestamps) and `nagoya-core` (the `UserRepository` port and
//!   `StorageError`). It knows nothing about Bancho packets, Lazer API
//!   models, HTTP or database technologies.
//! - The [`SocialRepository`] port is declared here, next to the
//!   service that consumes it; adapters live in `nagoya-storage`.
//! - All permission and safety rules are enforced in
//!   [`SocialService`], once, shared by every gateway. Gateways only
//!   translate protocol traffic to service calls and service events to
//!   wire formats.
//! - [`MessageRouter`] provides bounded per-session delivery queues
//!   with explicit delivery semantics; it holds no locks across
//!   network or database operations.
//!
//! Privacy-conscious defaults ([`SocialConfig::default`]): friend-only
//! direct messages, membership required to write to public channels,
//! restricted users treated as nonexistent, message and report rate
//! limits, bounded retention.

mod ports;
mod router;
mod service;
mod types;

pub use ports::{
    NewChannel, NewMessage, NewModerationAction, NewNotification, NewReport, SocialRepository,
};
pub use router::{DeliveryReport, MessageRouter, SocialEvent, MAX_QUEUED_EVENTS};
pub use service::{
    ChannelMessageOutcome, PrivateMessageOutcome, SocialConfig, SocialError, SocialService,
    SocialUserEntry, DEFAULT_HISTORY_LIMIT, DEFAULT_MESSAGE_MAX_LEN,
};
pub use types::{
    Block, ChannelId, ChannelKind, ChannelMembership, ChatMessage, Friendship, MessageId,
    ModerationAction, ModerationActionId, ModerationActionKind, Mute, Notification,
    NotificationId, Report, ReportId, ReportStatus, Silence, SocialChannel,
};
