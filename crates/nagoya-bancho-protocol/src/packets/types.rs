//! Shared packet payload structures.
//!
//! Layouts verified against bancho.py @ `f10c03a3` `app/packets.py`
//! (`read_message`/`write_message`, `read_channel`/`write_channel`,
//! `user_stats`/`_user_stats`, `user_presence`/`_user_presence`,
//! `LoginFailureReason`).

use crate::error::{DecodeError, EncodeError};
use crate::primitive::{Reader, Writer};

/// An osu! chat message structure (bancho.py `Message` /
/// `read_message` / `write_message`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub sender: String,
    pub text: String,
    pub recipient: String,
    pub sender_id: i32,
}

impl Message {
    pub fn encode(&self, w: &mut Writer) -> Result<(), EncodeError> {
        w.write_string(&self.sender)?;
        w.write_string(&self.text)?;
        w.write_string(&self.recipient)?;
        w.write_i32(self.sender_id)
    }

    pub fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(Self {
            sender: r.read_string()?,
            text: r.read_string()?,
            recipient: r.read_string()?,
            sender_id: r.read_i32()?,
        })
    }
}

/// An osu! channel info structure.
///
/// Player count is encoded as **u16 LE**, matching bancho.py's
/// `write_channel` (the authoritative server→client writer). Note that
/// bancho.py's `read_channel` reads an i32 instead — an inconsistency in
/// the reference implementation, flagged in
/// `docs/protocol/packet-registry.md`. Nagoya follows the writer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelInfo {
    pub name: String,
    pub topic: String,
    pub player_count: u16,
}

impl ChannelInfo {
    pub fn encode(&self, w: &mut Writer) -> Result<(), EncodeError> {
        w.write_string(&self.name)?;
        w.write_string(&self.topic)?;
        w.write_u16(self.player_count)
    }

    pub fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(Self {
            name: r.read_string()?,
            topic: r.read_string()?,
            player_count: r.read_u16()?,
        })
    }
}

/// User statistics payload (server packet 11).
///
/// Layout verified against bancho.py `app/packets.py` `user_stats` /
/// `_user_stats`. `accuracy` is a fraction (0.0–1.0): the reference writer
/// divides the stored percentage by 100. `pp` is a u16 on the wire; the
/// reference writer redirects larger values into `ranked_score`, while
/// Nagoya's domain layer caps pp before encoding (see
/// `docs/protocol/packet-registry.md`).
#[derive(Debug, Clone, PartialEq)]
pub struct UserStats {
    pub user_id: i32,
    pub action: u8,
    pub info_text: String,
    pub map_md5: String,
    pub mods: i32,
    pub mode: u8,
    pub map_id: i32,
    pub ranked_score: i64,
    pub accuracy: f32,
    pub play_count: i32,
    pub total_score: i64,
    pub global_rank: i32,
    pub pp: u16,
}

impl UserStats {
    pub fn encode(&self, w: &mut Writer) -> Result<(), EncodeError> {
        w.write_i32(self.user_id)?;
        w.write_u8(self.action)?;
        w.write_string(&self.info_text)?;
        w.write_string(&self.map_md5)?;
        w.write_i32(self.mods)?;
        w.write_u8(self.mode)?;
        w.write_i32(self.map_id)?;
        w.write_i64(self.ranked_score)?;
        w.write_f32(self.accuracy)?;
        w.write_i32(self.play_count)?;
        w.write_i64(self.total_score)?;
        w.write_i32(self.global_rank)?;
        w.write_u16(self.pp)
    }

    pub fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(Self {
            user_id: r.read_i32()?,
            action: r.read_u8()?,
            info_text: r.read_string()?,
            map_md5: r.read_string()?,
            mods: r.read_i32()?,
            mode: r.read_u8()?,
            map_id: r.read_i32()?,
            ranked_score: r.read_i64()?,
            accuracy: r.read_f32()?,
            play_count: r.read_i32()?,
            total_score: r.read_i64()?,
            global_rank: r.read_i32()?,
            pp: r.read_u16()?,
        })
    }
}

/// User presence payload (server packet 83).
///
/// Layout verified against bancho.py `app/packets.py` `user_presence` /
/// `_user_presence`. Wire encoding packs `utc_offset + 24` into a u8 and
/// `privileges | (mode << 5)` into a single byte; this structure keeps the
/// semantic fields and performs the packing at the boundary.
#[derive(Debug, Clone, PartialEq)]
pub struct UserPresence {
    pub user_id: i32,
    pub username: String,
    /// Timezone offset in hours; encoded on the wire as `utc_offset + 24`.
    pub utc_offset: i8,
    /// Numeric country code.
    pub country_code: u8,
    /// Bancho privileges, low 5 bits of the packed byte.
    pub privileges: u8,
    /// Game mode, high 3 bits of the packed byte.
    pub mode: u8,
    pub longitude: f32,
    pub latitude: f32,
    pub global_rank: i32,
}

impl UserPresence {
    pub fn encode(&self, w: &mut Writer) -> Result<(), EncodeError> {
        let utc = i16::from(self.utc_offset) + 24;
        if !(0..=255).contains(&utc) {
            return Err(EncodeError::InvalidValue {
                field: "utc_offset",
                value: self.utc_offset.to_string(),
            });
        }
        if self.privileges > 0x1F {
            return Err(EncodeError::InvalidValue {
                field: "privileges",
                value: self.privileges.to_string(),
            });
        }
        if self.mode > 0x07 {
            return Err(EncodeError::InvalidValue {
                field: "mode",
                value: self.mode.to_string(),
            });
        }
        w.write_i32(self.user_id)?;
        w.write_string(&self.username)?;
        w.write_u8(utc as u8)?;
        w.write_u8(self.country_code)?;
        w.write_u8(self.privileges | (self.mode << 5))?;
        w.write_f32(self.longitude)?;
        w.write_f32(self.latitude)?;
        w.write_i32(self.global_rank)
    }

    pub fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let user_id = r.read_i32()?;
        let username = r.read_string()?;
        let utc = r.read_u8()?;
        let country_code = r.read_u8()?;
        let packed = r.read_u8()?;
        let longitude = r.read_f32()?;
        let latitude = r.read_f32()?;
        let global_rank = r.read_i32()?;
        Ok(Self {
            user_id,
            username,
            utc_offset: (i16::from(utc) - 24) as i8,
            country_code,
            privileges: packed & 0x1F,
            mode: packed >> 5,
            longitude,
            latitude,
            global_rank,
        })
    }
}

/// Login failure reasons carried as negative i32 values in the login reply
/// (packet 5). Verified against bancho.py `app/packets.py`
/// `LoginFailureReason` and the `handle_osu_login_request` docstring in
/// `app/api/domains/cho.py`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginFailureReason {
    /// -1: authentication failed.
    AuthenticationFailed,
    /// -2: old / unsupported client version.
    OldClient,
    /// -3: banned.
    Banned,
    /// -4: banned (alternate code per the reference docstring).
    BannedAlt,
    /// -5: error occurred.
    ErrorOccurred,
    /// -6: needs supporter.
    NeedsSupporter,
    /// -7: password reset required.
    PasswordReset,
    /// -8: requires verification.
    RequiresVerification,
    /// Any other negative code not present in the reference enumeration.
    Other(i32),
}

impl LoginFailureReason {
    /// The wire code (always negative).
    pub fn code(self) -> i32 {
        match self {
            Self::AuthenticationFailed => -1,
            Self::OldClient => -2,
            Self::Banned => -3,
            Self::BannedAlt => -4,
            Self::ErrorOccurred => -5,
            Self::NeedsSupporter => -6,
            Self::PasswordReset => -7,
            Self::RequiresVerification => -8,
            Self::Other(code) => code,
        }
    }

    /// Map a wire code to a reason. Positive codes are not failure reasons
    /// and map to [`LoginFailureReason::Other`].
    pub fn from_code(code: i32) -> Self {
        match code {
            -1 => Self::AuthenticationFailed,
            -2 => Self::OldClient,
            -3 => Self::Banned,
            -4 => Self::BannedAlt,
            -5 => Self::ErrorOccurred,
            -6 => Self::NeedsSupporter,
            -7 => Self::PasswordReset,
            -8 => Self::RequiresVerification,
            other => Self::Other(other),
        }
    }
}

/// The login reply payload (server packet 5, bancho.py `login_reply`):
/// a successful user ID, or a negative [`LoginFailureReason`] code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginReply {
    Success(i32),
    Failure(LoginFailureReason),
}

impl LoginReply {
    pub fn encode(&self, w: &mut Writer) -> Result<(), EncodeError> {
        match self {
            Self::Success(user_id) => w.write_i32(*user_id),
            Self::Failure(reason) => w.write_i32(reason.code()),
        }
    }

    pub fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let code = r.read_i32()?;
        Ok(if code >= 0 {
            Self::Success(code)
        } else {
            Self::Failure(LoginFailureReason::from_code(code))
        })
    }
}
