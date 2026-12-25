//! User notification and privacy preferences (v0.11.0).
//!
//! Nagoya extensions (no upstream osu! equivalent): persistent,
//! server-enforced per-user controls over notification generation and
//! privacy visibility. Defaults preserve the pre-v0.11.0 behavior
//! exactly, so existing users keep their expectations after upgrade.
//!
//! The policy functions on [`UserPreferences`] are pure: callers
//! resolve friendship/moderator context and the functions decide
//! visibility. Enforcement points are the REST surfaces, the browser
//! realtime events and the social/multiplayer services.

use crate::UserId;

/// Profile visibility controlling who may view a user's profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Visibility {
    /// Anyone (including anonymous viewers) may view the profile.
    #[default]
    Public,
    /// Only the user, their friends and moderators may view it.
    Friends,
    /// Only the user and moderators may view it.
    Private,
}

impl Visibility {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Public => "public",
            Self::Friends => "friends",
            Self::Private => "private",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "public" => Some(Self::Public),
            "friends" => Some(Self::Friends),
            "private" => Some(Self::Private),
            _ => None,
        }
    }
}

/// Online-presence visibility controlling who sees a user online.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PresenceVisibility {
    /// Everyone sees the user's online state (current behavior).
    #[default]
    Public,
    /// Only friends (and the user themselves) see it.
    Friends,
    /// Nobody else sees it; the user appears offline.
    Hidden,
}

impl PresenceVisibility {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Public => "public",
            Self::Friends => "friends",
            Self::Hidden => "hidden",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "public" => Some(Self::Public),
            "friends" => Some(Self::Friends),
            "hidden" => Some(Self::Hidden),
            _ => None,
        }
    }
}

/// Who may send the user direct messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PmPermission {
    /// Anyone (subject to blocks and the operator's global policy).
    Everyone,
    /// Only users the recipient has friended (the v0.3.0 safety
    /// default; matches `SocialConfig::pm_friends_only = true`).
    #[default]
    Friends,
    /// Nobody; direct messages are refused.
    None,
}

impl PmPermission {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Everyone => "everyone",
            Self::Friends => "friends",
            Self::None => "none",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "everyone" => Some(Self::Everyone),
            "friends" => Some(Self::Friends),
            "none" => Some(Self::None),
            _ => None,
        }
    }
}

/// Who may invite the user to multiplayer rooms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InvitePermission {
    /// Any participant may invite the user (current behavior).
    #[default]
    Everyone,
    /// Only participants the user has friended may invite them.
    Friends,
    /// Nobody may invite the user.
    None,
}

impl InvitePermission {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Everyone => "everyone",
            Self::Friends => "friends",
            Self::None => "none",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "everyone" => Some(Self::Everyone),
            "friends" => Some(Self::Friends),
            "none" => Some(Self::None),
            _ => None,
        }
    }
}

/// A user's notification and privacy preferences (v0.11.0).
///
/// `Default` preserves the pre-v0.11.0 behavior on every axis; the
/// storage adapters return `Default` for users without a stored row,
/// so upgrades are behavior-preserving.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UserPreferences {
    /// Generate `channel_message` (direct-message) notifications.
    pub notify_private_messages: bool,
    /// Generate `channel_mention` notifications.
    pub notify_mentions: bool,
    /// Generate all other notification categories (room invites,
    /// report resolutions, moderation updates, …).
    pub notify_social: bool,
    /// Who may view the profile.
    pub profile_visibility: Visibility,
    /// Who sees the online state.
    pub presence_visibility: PresenceVisibility,
    /// Who may send direct messages.
    pub pm_permissions: PmPermission,
    /// Who may send multiplayer invitations.
    pub invite_permissions: InvitePermission,
}

impl Default for UserPreferences {
    /// Defaults preserve the pre-v0.11.0 behavior on every axis.
    fn default() -> Self {
        Self {
            notify_private_messages: true,
            notify_mentions: true,
            notify_social: true,
            profile_visibility: Visibility::Public,
            presence_visibility: PresenceVisibility::Public,
            pm_permissions: PmPermission::Friends,
            invite_permissions: InvitePermission::Everyone,
        }
    }
}

impl UserPreferences {
    /// Whether the notification category `name` is enabled for the
    /// recipient. Category mapping (v0.11.0): `channel_message` →
    /// private messages, `channel_mention` → mentions, everything
    /// else → social.
    pub fn notification_enabled(&self, name: &str) -> bool {
        match name {
            "channel_message" => self.notify_private_messages,
            "channel_mention" => self.notify_mentions,
            _ => self.notify_social,
        }
    }

    /// Whether `viewer` may view the profile of the user holding
    /// these preferences. Moderators always retain access
    /// (mandatory moderation access); the user always sees their own
    /// profile.
    pub fn profile_visible_to(
        &self,
        viewer: Option<UserId>,
        target: UserId,
        viewer_is_friend: bool,
        viewer_is_moderator: bool,
    ) -> bool {
        if viewer == Some(target) || viewer_is_moderator {
            return true;
        }
        match self.profile_visibility {
            Visibility::Public => true,
            Visibility::Friends => viewer.is_some() && viewer_is_friend,
            Visibility::Private => false,
        }
    }

    /// Whether `viewer` may see the online state of the user holding
    /// these preferences.
    pub fn presence_visible_to(
        &self,
        viewer: Option<UserId>,
        target: UserId,
        viewer_is_friend: bool,
    ) -> bool {
        if viewer == Some(target) {
            return true;
        }
        match self.presence_visibility {
            PresenceVisibility::Public => true,
            PresenceVisibility::Friends => viewer.is_some() && viewer_is_friend,
            PresenceVisibility::Hidden => false,
        }
    }

    /// Whether a sender may send the user a direct message.
    ///
    /// The operator's global `pm_friends_only` policy remains a
    /// floor: `global_friends_only` requires friendship regardless of
    /// this setting, so a user can only restrict further, never
    /// silently override the operator's safety policy.
    pub fn allows_pm_from(&self, sender_is_friend: bool, global_friends_only: bool) -> bool {
        if global_friends_only && !sender_is_friend {
            return false;
        }
        match self.pm_permissions {
            PmPermission::Everyone => true,
            PmPermission::Friends => sender_is_friend,
            PmPermission::None => false,
        }
    }

    /// Whether a participant may invite the user to a multiplayer
    /// room.
    pub fn allows_invite_from(&self, sender_is_friend: bool) -> bool {
        match self.invite_permissions {
            InvitePermission::Everyone => true,
            InvitePermission::Friends => sender_is_friend,
            InvitePermission::None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(id: i32) -> UserId {
        UserId::new(id).unwrap()
    }

    #[test]
    fn defaults_preserve_pre_v0110_behavior() {
        let prefs = UserPreferences::default();
        let (a, b) = (user(1), user(2));
        assert!(prefs.notification_enabled("channel_message"));
        assert!(prefs.notification_enabled("channel_mention"));
        assert!(prefs.notification_enabled("room_invite"));
        assert!(prefs.profile_visible_to(None, b, false, false));
        assert!(prefs.presence_visible_to(None, b, false));
        // Default PM policy matches pm_friends_only = true.
        assert!(!prefs.allows_pm_from(false, true));
        assert!(prefs.allows_pm_from(true, true));
        assert!(prefs.allows_invite_from(false));
        assert!(prefs.profile_visible_to(Some(a), a, false, false));
    }

    #[test]
    fn private_profile_hides_from_everyone_but_self_and_moderators() {
        let prefs = UserPreferences {
            profile_visibility: Visibility::Private,
            ..UserPreferences::default()
        };
        let (a, b) = (user(1), user(2));
        assert!(!prefs.profile_visible_to(Some(a), b, true, false));
        assert!(!prefs.profile_visible_to(None, b, false, false));
        assert!(prefs.profile_visible_to(Some(b), b, false, false));
        assert!(prefs.profile_visible_to(Some(a), b, false, true));
    }

    #[test]
    fn friends_only_presence_requires_friendship() {
        let prefs = UserPreferences {
            presence_visibility: PresenceVisibility::Friends,
            ..UserPreferences::default()
        };
        let (a, b) = (user(1), user(2));
        assert!(!prefs.presence_visible_to(Some(a), b, false));
        assert!(prefs.presence_visible_to(Some(a), b, true));
        assert!(!prefs.presence_visible_to(None, b, true));
        assert!(prefs.presence_visible_to(Some(b), b, false));
    }

    #[test]
    fn hidden_presence_shows_offline_to_everyone_else() {
        let prefs = UserPreferences {
            presence_visibility: PresenceVisibility::Hidden,
            ..UserPreferences::default()
        };
        let (a, b) = (user(1), user(2));
        assert!(!prefs.presence_visible_to(Some(a), b, true));
        assert!(prefs.presence_visible_to(Some(b), b, false));
    }

    #[test]
    fn pm_permission_intersects_with_the_global_floor() {
        let everyone = UserPreferences {
            pm_permissions: PmPermission::Everyone,
            ..UserPreferences::default()
        };
        // Global floor still requires friendship.
        assert!(!everyone.allows_pm_from(false, true));
        assert!(everyone.allows_pm_from(false, false));
        let none = UserPreferences {
            pm_permissions: PmPermission::None,
            ..UserPreferences::default()
        };
        assert!(!none.allows_pm_from(true, false));
    }

    #[test]
    fn notification_categories_map_to_preferences() {
        let prefs = UserPreferences {
            notify_private_messages: false,
            notify_mentions: true,
            notify_social: false,
            ..UserPreferences::default()
        };
        assert!(!prefs.notification_enabled("channel_message"));
        assert!(prefs.notification_enabled("channel_mention"));
        assert!(!prefs.notification_enabled("report_resolved"));
    }
}
