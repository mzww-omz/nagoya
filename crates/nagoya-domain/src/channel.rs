//! Chat channels.

use crate::ids::Username;

/// A chat channel. Channel names follow the osu! convention of a leading
/// `#` (e.g. `#osu`, `#lobby`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Channel {
    pub name: String,
    pub topic: String,
    /// Whether clients auto-join this channel at login.
    pub auto_join: bool,
}

impl Channel {
    /// Create a channel, validating the name shape.
    pub fn new(name: &str, topic: &str, auto_join: bool) -> Option<Self> {
        if name.len() > 64 || !name.starts_with('#') || name.chars().any(|c| c.is_control()) {
            return None;
        }
        if topic.len() > 256 {
            return None;
        }
        Some(Self {
            name: name.to_owned(),
            topic: topic.to_owned(),
            auto_join,
        })
    }

    /// The channel's display name without the leading `#`.
    pub fn display_name(&self) -> &str {
        self.name.strip_prefix('#').unwrap_or(&self.name)
    }
}

/// A private-message conversation partner reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrivateConversation {
    pub partner: Username,
}
