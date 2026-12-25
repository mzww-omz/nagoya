//! Users, presence and per-user statistics.

use crate::client::CredentialKind;
use crate::country::CountryCode;
use crate::ids::{UserId, Username};
use crate::media::MediaId;
use crate::ruleset::Ruleset;
use crate::time::Timestamp;

/// A Nagoya user account. Independent from official osu! accounts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct User {
    pub id: UserId,
    pub username: Username,
    /// How this account's credential must be presented at login (ADR-0005).
    pub credential_kind: CredentialKind,
    /// Client-visible privileges (stable wire byte semantics).
    pub privileges: ClientPrivileges,
    /// True when the account is restricted (restricted users see and are
    /// seen by nobody, mirroring the community "restricted" convention).
    pub restricted: bool,
    /// Optional user-selected ISO 3166-1 alpha-2 country code (v0.9.0).
    /// Never inferred from IP; user-controlled and optional.
    pub country_code: Option<CountryCode>,
    /// Current avatar media asset (v0.10.0); `None` = initials fallback.
    pub avatar_media_id: Option<MediaId>,
    /// Current profile cover media asset (v0.10.0); `None` = gradient fallback.
    pub profile_cover_media_id: Option<MediaId>,
    pub created_at: Timestamp,
}

/// Client-visible privileges, bit flags matching the stable wire byte
/// (community-verified values: bancho.py `app/constants/privileges.py`
/// `ClientPrivileges`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ClientPrivileges(pub u8);

impl ClientPrivileges {
    pub const PLAYER: u8 = 1 << 0;
    pub const MODERATOR: u8 = 1 << 1;
    pub const SUPPORTER: u8 = 1 << 2;
    pub const OWNER: u8 = 1 << 3;
    pub const DEVELOPER: u8 = 1 << 4;

    /// Default privileges for a normal player.
    pub const fn player() -> Self {
        Self(Self::PLAYER)
    }

    pub fn contains(self, flag: u8) -> bool {
        self.0 & flag != 0
    }

    /// Administrative privilege tier: OWNER or DEVELOPER (v0.9.1
    /// hardening). Administrative actions — granting/revoking the
    /// moderator privilege and moderating protected accounts —
    /// require this tier; the moderator tier alone is not sufficient.
    pub fn is_admin(self) -> bool {
        self.contains(Self::OWNER) || self.contains(Self::DEVELOPER)
    }

    /// Whether the account holds staff (moderation) privileges for
    /// authorization purposes: the moderator bit or the administrator
    /// tier (v0.9.1 — administrators pass every moderator
    /// authorization check; previously only the MODERATOR bit was
    /// consulted, locking administrator-only accounts out of staff
    /// functions). Wire visibility still uses [`Self::wire_byte`].
    pub fn is_moderator(self) -> bool {
        self.contains(Self::MODERATOR) || self.is_admin()
    }

    /// Staff seniority for moderation authorization (v0.9.1
    /// hardening): 0 = no staff privileges, 1 = moderator,
    /// 2 = administrator (OWNER/DEVELOPER). A moderation action
    /// requires the actor's rank to be at least the target's rank,
    /// so insufficiently privileged actors cannot modify protected
    /// accounts.
    pub fn staff_rank(self) -> u8 {
        if self.is_admin() {
            2
        } else if self.contains(Self::MODERATOR) {
            1
        } else {
            0
        }
    }

    /// The wire byte. Presence packets pack this into the low 5 bits, so
    /// values are masked to 5 bits at the protocol boundary.
    pub fn wire_byte(self) -> u8 {
        self.0 & 0x1F
    }
}

/// The client's current action/state (stable wire values,
/// community-verified: bancho.py `app/objects/player.py` `Action`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UserAction {
    Idle,
    Afk,
    Playing,
    Editing,
    Modding,
    Multiplayer,
    Watching,
    Unknown,
    Testing,
    Submitting,
    Paused,
    Lobby,
    Multiplaying,
    OsuDirect,
}

impl UserAction {
    /// The stable wire byte.
    pub fn wire_byte(self) -> u8 {
        match self {
            Self::Idle => 0,
            Self::Afk => 1,
            Self::Playing => 2,
            Self::Editing => 3,
            Self::Modding => 4,
            Self::Multiplayer => 5,
            Self::Watching => 6,
            Self::Unknown => 7,
            Self::Testing => 8,
            Self::Submitting => 9,
            Self::Paused => 10,
            Self::Lobby => 11,
            Self::Multiplaying => 12,
            Self::OsuDirect => 13,
        }
    }

    /// Parse a stable wire byte. Unknown values map to [`Self::Unknown`]
    /// rather than failing, matching client tolerance.
    pub fn from_wire_byte(byte: u8) -> Self {
        match byte {
            0 => Self::Idle,
            1 => Self::Afk,
            2 => Self::Playing,
            3 => Self::Editing,
            4 => Self::Modding,
            5 => Self::Multiplayer,
            6 => Self::Watching,
            7 => Self::Unknown,
            8 => Self::Testing,
            9 => Self::Submitting,
            10 => Self::Paused,
            11 => Self::Lobby,
            12 => Self::Multiplaying,
            13 => Self::OsuDirect,
            _ => Self::Unknown,
        }
    }
}

/// A user's live presence: ephemeral session state, distinct from the
/// persistent [`User`] record.
#[derive(Debug, Clone, PartialEq)]
pub struct Presence {
    pub user_id: UserId,
    pub username: Username,
    pub action: UserAction,
    /// Free-text status line (e.g. the beatmap being played).
    pub info_text: String,
    /// MD5 of the beatmap being played, as reported by the client.
    pub map_md5: String,
    /// Beatmap being played, if known.
    pub map_id: Option<crate::ids::BeatmapId>,
    pub ruleset: Ruleset,
    pub mods: crate::mods::ModConfiguration,
    /// Timezone offset in hours as reported by the client.
    pub utc_offset: i8,
    /// Numeric country code as resolved by the server.
    pub country_code: u8,
    pub privileges: ClientPrivileges,
    pub longitude: f32,
    pub latitude: f32,
    /// Per-ruleset statistics shown on the wire.
    pub stats: UserStats,
}

impl Presence {
    /// A fresh presence for a just-connected user: idle, no map, zeroed
    /// statistics.
    pub fn new(user: &User, ruleset: Ruleset) -> Self {
        Self {
            user_id: user.id,
            username: user.username.clone(),
            action: UserAction::Idle,
            info_text: String::new(),
            map_md5: String::new(),
            map_id: None,
            ruleset,
            mods: crate::mods::ModConfiguration::stable_nomod(),
            utc_offset: 0,
            country_code: 0,
            privileges: user.privileges,
            longitude: 0.0,
            latitude: 0.0,
            stats: UserStats::default(),
        }
    }
}

/// Aggregated user statistics as displayed on the wire.
///
/// For v0.1.0 these start zeroed; score submission and ranking
/// (`nagoya-ranking`) will maintain them. `pp` is capped to the stable
/// wire's u16 range at the gateway boundary.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct UserStats {
    pub ranked_score: i64,
    /// Accuracy as a fraction (0.0–1.0), matching the stable wire
    /// representation.
    pub accuracy: f32,
    pub play_count: i32,
    pub total_score: i64,
    /// Global rank within the user's ranking category; 0 when unranked.
    pub global_rank: i32,
    pub pp: u16,
}
