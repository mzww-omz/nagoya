//! Client identity and credential semantics.
//!
//! Nagoya distinguishes clients explicitly instead of reducing all
//! differences to a legacy bitmask (project requirements §9, §13).

use std::fmt;

/// The kind of game client a session belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientKind {
    /// osu!stable, identified by its version string as sent in the Bancho
    /// login body (e.g. "b20240101.1").
    Stable { version: String },
    /// osu!lazer, identified by its client version.
    Lazer { version: String },
}

impl ClientKind {
    /// True for osu!stable sessions.
    pub fn is_stable(&self) -> bool {
        matches!(self, Self::Stable { .. })
    }

    /// True for osu!lazer sessions.
    pub fn is_lazer(&self) -> bool {
        matches!(self, Self::Lazer { .. })
    }

    /// The client-reported version string.
    pub fn version(&self) -> &str {
        match self {
            Self::Stable { version } | Self::Lazer { version } => version,
        }
    }
}

impl fmt::Display for ClientKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Stable { version } => write!(f, "stable/{version}"),
            Self::Lazer { version } => write!(f, "lazer/{version}"),
        }
    }
}

/// The semantics of a stored credential (ADR-0005).
///
/// The osu!stable Bancho login sends the client-side MD5 hex digest of the
/// password, while osu!lazer's OAuth2 password grant sends the raw password
/// over TLS. Nagoya never silently unifies these: the kind is stored with
/// the account and enforced at authentication time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CredentialKind {
    /// Raw password, as sent by lazer's OAuth2 password grant.
    RawPassword,
    /// Hex MD5 digest of the password, as sent by the stable Bancho login.
    StableMd5Hex,
}

impl CredentialKind {
    /// Stable wire name used in storage and logs.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::RawPassword => "raw_password",
            Self::StableMd5Hex => "stable_md5_hex",
        }
    }

    /// Parse the storage representation.
    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "raw_password" => Some(Self::RawPassword),
            "stable_md5_hex" => Some(Self::StableMd5Hex),
            _ => None,
        }
    }

    /// Validate the shape of a credential string for this kind.
    ///
    /// This validates *form*, not correctness: a stable MD5 hex credential
    /// must be 32 lowercase hex characters.
    pub fn validate_format(self, credential: &str) -> Result<(), CredentialFormatError> {
        match self {
            Self::RawPassword => {
                if credential.is_empty() {
                    return Err(CredentialFormatError::Empty);
                }
                if credential.chars().count() > 256 {
                    return Err(CredentialFormatError::TooLong);
                }
                Ok(())
            }
            Self::StableMd5Hex => {
                let valid = credential.len() == 32
                    && credential
                        .bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
                if valid {
                    Ok(())
                } else {
                    Err(CredentialFormatError::NotMd5Hex)
                }
            }
        }
    }
}

/// Credential format validation failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CredentialFormatError {
    Empty,
    TooLong,
    NotMd5Hex,
}

impl fmt::Display for CredentialFormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Empty => "credential must not be empty",
            Self::TooLong => "credential exceeds 256 characters",
            Self::NotMd5Hex => "stable credential must be 32 lowercase hex characters",
        })
    }
}

impl std::error::Error for CredentialFormatError {}
