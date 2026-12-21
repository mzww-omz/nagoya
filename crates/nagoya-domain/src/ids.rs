//! Typed identifiers. All IDs are validated newtypes; construction from
//! untrusted input goes through fallible constructors.

use std::fmt;

/// A Nagoya user ID. Positive i32, matching the range the Bancho protocol
/// carries (packet layouts use i32 user IDs).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct UserId(i32);

impl UserId {
    /// The first user ID handed out by Nagoya. ID 1 is reserved for the
    /// server bot, mirroring the community convention that BanchoBot sits
    /// at a low fixed ID (bancho.py uses 3; Nagoya uses 1).
    pub const BOT: UserId = UserId(1);

    pub fn new(raw: i32) -> Option<Self> {
        (raw > 0).then_some(Self(raw))
    }

    /// Construct without validation. Intended for storage adapters
    /// reconstructing already-validated rows; never use with untrusted
    /// input.
    pub fn new_trusted(raw: i32) -> Self {
        Self(raw)
    }

    pub fn get(self) -> i32 {
        self.0
    }
}

impl fmt::Display for UserId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// A validated username.
///
/// Nagoya policy (independent of official osu! rules): 2–32 characters,
/// ASCII alphanumerics plus `-`, `_`, `[`, `]` and spaces; no leading or
/// trailing space; no control characters.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Username(String);

impl Username {
    pub const MAX_LEN: usize = 32;
    pub const MIN_LEN: usize = 2;

    pub fn new(raw: &str) -> Result<Self, UsernameError> {
        let len = raw.chars().count();
        if !(Self::MIN_LEN..=Self::MAX_LEN).contains(&len) {
            return Err(UsernameError::BadLength {
                min: Self::MIN_LEN,
                max: Self::MAX_LEN,
                actual: len,
            });
        }
        if raw.starts_with(' ') || raw.ends_with(' ') {
            return Err(UsernameError::LeadingOrTrailingSpace);
        }
        if raw
            .chars()
            .any(|c| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '[' | ']' | ' ')))
        {
            return Err(UsernameError::InvalidCharacters);
        }
        Ok(Self(raw.to_owned()))
    }

    /// Construct without validation. Intended for storage adapters
    /// reconstructing already-validated rows; never use with untrusted
    /// input.
    pub fn new_trusted(raw: String) -> Self {
        Self(raw)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Username {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Username validation failures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UsernameError {
    BadLength {
        min: usize,
        max: usize,
        actual: usize,
    },
    LeadingOrTrailingSpace,
    InvalidCharacters,
}

impl fmt::Display for UsernameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadLength { min, max, actual } => write!(
                f,
                "username length {actual} outside allowed range {min}..={max}"
            ),
            Self::LeadingOrTrailingSpace => {
                f.write_str("username may not start or end with a space")
            }
            Self::InvalidCharacters => f.write_str("username contains invalid characters"),
        }
    }
}

impl std::error::Error for UsernameError {}

/// An official beatmap ID (difficulty-level). Nagoya uses official
/// identifiers only; it never mints its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BeatmapId(u64);

impl BeatmapId {
    pub fn new(raw: u64) -> Option<Self> {
        (raw > 0).then_some(Self(raw))
    }

    /// Construct without validation. Intended for storage adapters
    /// reconstructing already-validated rows; never use with untrusted
    /// input.
    pub fn new_trusted(raw: u64) -> Self {
        Self(raw)
    }

    pub fn get(self) -> u64 {
        self.0
    }
}

impl fmt::Display for BeatmapId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// An official beatmapset ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BeatmapsetId(u64);

impl BeatmapsetId {
    pub fn new(raw: u64) -> Option<Self> {
        (raw > 0).then_some(Self(raw))
    }

    /// Construct without validation. Intended for storage adapters
    /// reconstructing already-validated rows; never use with untrusted
    /// input.
    pub fn new_trusted(raw: u64) -> Self {
        Self(raw)
    }

    pub fn get(self) -> u64 {
        self.0
    }
}

impl fmt::Display for BeatmapsetId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// A Nagoya score ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ScoreId(pub u64);

impl fmt::Display for ScoreId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// A Nagoya multiplayer room ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RoomId(pub u64);

impl fmt::Display for RoomId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// A Nagoya session identifier (public form; only the SHA-256 digest of the
/// bearer token is ever persisted — see `nagoya-auth`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SessionId(pub u64);

impl fmt::Display for SessionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}
