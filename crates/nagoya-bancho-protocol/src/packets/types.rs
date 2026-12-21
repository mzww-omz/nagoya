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

/// Slot status byte values (community-verified: bancho.py @ `f10c03a3`
/// `app/objects/match.py` `SlotStatus`).
pub mod slot_status {
    pub const OPEN: u8 = 1;
    pub const LOCKED: u8 = 2;
    pub const NOT_READY: u8 = 4;
    pub const READY: u8 = 8;
    pub const NO_MAP: u8 = 16;
    pub const PLAYING: u8 = 32;
    pub const COMPLETE: u8 = 64;
    pub const QUIT: u8 = 128;
    /// Mask selecting statuses that carry a player
    /// (`not_ready | ready | no_map | playing | complete`); the
    /// serialized match writes a player ID only for these.
    pub const HAS_PLAYER_MASK: u8 = 0x7c;
}

/// Team byte values (bancho.py `MatchTeams`).
pub mod match_teams {
    pub const NEUTRAL: u8 = 0;
    pub const BLUE: u8 = 1;
    pub const RED: u8 = 2;
}

/// Win condition byte values (bancho.py `MatchWinConditions`).
pub mod match_win_conditions {
    pub const SCORE: u8 = 0;
    pub const ACCURACY: u8 = 1;
    pub const COMBO: u8 = 2;
    pub const SCOREV2: u8 = 3;
}

/// Team type byte values (bancho.py `MatchTeamTypes`).
pub mod match_team_types {
    pub const HEAD_TO_HEAD: u8 = 0;
    pub const TAG_COOP: u8 = 1;
    pub const TEAM_VS: u8 = 2;
    pub const TAG_TEAM_VS: u8 = 3;
}

/// The number of slots in the serialized match structure (fixed at 16;
/// there is no slot count or terminator on the wire).
pub const MATCH_SLOTS: usize = 16;

/// One slot of the serialized match structure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WireSlot {
    /// Slot status byte (see [`slot_status`]).
    pub status: u8,
    /// Team byte (see [`match_teams`]).
    pub team: u8,
    /// Player user ID; serialized only when
    /// `status & slot_status::HAS_PLAYER_MASK != 0`.
    pub player_id: i32,
    /// Slot mods; serialized only when the match is freemods.
    pub mods: u32,
}

impl WireSlot {
    pub const EMPTY: WireSlot = WireSlot {
        status: slot_status::OPEN,
        team: match_teams::NEUTRAL,
        player_id: 0,
        mods: 0,
    };

    /// Whether this slot status carries a player on the wire.
    pub fn has_player(&self) -> bool {
        self.status & slot_status::HAS_PLAYER_MASK != 0
    }
}

/// The osu!stable match structure (bancho.py @ `f10c03a3`
/// `app/packets.py` `write_match` / `read_match`).
///
/// Exact field order on the wire:
/// ```text
///  1  match id          u16 LE
///  2  in_progress       i8 (0/1)
///  3  match type        i8 constant 0
///  4  mods              u32 LE
///  5  name              osu! string
///  6  password          osu! string, hidden marker (0x0B 0x00), or 0x00
///  7  map_name          osu! string
///  8  map_id            i32 LE
///  9  map_md5           osu! string
/// 10  slot statuses     16 raw bytes
/// 11  slot teams        16 raw bytes
/// 12  player IDs        i32 each, only for has-player slots, ascending
/// 13  host user ID      i32 LE
/// 14  mode              u8
/// 15  win_condition     u8
/// 16  team_type         u8
/// 17  freemods          u8 (0/1)
/// 18  slot mods         16 × u32 LE, only when freemods
/// 19  seed              u32 LE
/// ```
///
/// There is no slot count, per-slot terminator or final terminator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WireMatch {
    pub match_id: u16,
    pub in_progress: bool,
    pub mods: u32,
    pub name: String,
    /// The room password. `None` encodes as a single 0x00 byte.
    pub password: Option<String>,
    /// When true and a password exists, encode the hidden-password
    /// marker (0x0B 0x00) instead of the password text — the form
    /// bancho.py sends to lobby watchers (`send_pw=False`).
    pub hide_password: bool,
    pub map_name: String,
    pub map_id: i32,
    pub map_md5: String,
    pub slots: [WireSlot; MATCH_SLOTS],
    pub host_user_id: i32,
    pub mode: u8,
    pub win_condition: u8,
    pub team_type: u8,
    pub freemods: bool,
    pub seed: u32,
}

impl WireMatch {
    pub fn encode(&self, w: &mut Writer) -> Result<(), EncodeError> {
        w.write_u16(self.match_id)?;
        w.write_i8(if self.in_progress { 1 } else { 0 })?;
        w.write_i8(0)?; // match type constant
        w.write_u32(self.mods)?;
        w.write_string(&self.name)?;
        match (&self.password, self.hide_password) {
            (Some(password), false) => w.write_string(password)?,
            (Some(_), true) => {
                // Hidden-password marker: 0x0B + ULEB128(0).
                w.write_u8(0x0B)?;
                w.write_u8(0)?;
            }
            (None, _) => w.write_string("")?,
        }
        w.write_string(&self.map_name)?;
        w.write_i32(self.map_id)?;
        w.write_string(&self.map_md5)?;
        for slot in &self.slots {
            w.write_u8(slot.status)?;
        }
        for slot in &self.slots {
            w.write_u8(slot.team)?;
        }
        for slot in &self.slots {
            if slot.has_player() {
                w.write_i32(slot.player_id)?;
            }
        }
        w.write_i32(self.host_user_id)?;
        w.write_u8(self.mode)?;
        w.write_u8(self.win_condition)?;
        w.write_u8(self.team_type)?;
        w.write_u8(if self.freemods { 1 } else { 0 })?;
        if self.freemods {
            for slot in &self.slots {
                w.write_u32(slot.mods)?;
            }
        }
        w.write_u32(self.seed)
    }

    pub fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let match_id = r.read_u16()?;
        let in_progress = r.read_i8()? == 1;
        let _match_type = r.read_i8()?;
        let mods = r.read_u32()?;
        let name = r.read_string()?;
        // The hidden-password marker (0x0B 0x00) decodes as an empty
        // string, indistinguishable from no password; callers that need
        // the real password take it from the service, not the wire.
        let password_raw = r.read_string()?;
        let password = if password_raw.is_empty() {
            None
        } else {
            Some(password_raw)
        };
        let map_name = r.read_string()?;
        let map_id = r.read_i32()?;
        let map_md5 = r.read_string()?;
        let mut slots = [WireSlot::EMPTY; MATCH_SLOTS];
        for slot in slots.iter_mut() {
            slot.status = r.read_u8()?;
        }
        for slot in slots.iter_mut() {
            slot.team = r.read_u8()?;
        }
        for slot in slots.iter_mut() {
            if slot.has_player() {
                slot.player_id = r.read_i32()?;
            }
        }
        let host_user_id = r.read_i32()?;
        let mode = r.read_u8()?;
        let win_condition = r.read_u8()?;
        let team_type = r.read_u8()?;
        let freemods = r.read_u8()? == 1;
        if freemods {
            for slot in slots.iter_mut() {
                slot.mods = r.read_u32()?;
            }
        }
        let seed = r.read_u32()?;
        Ok(Self {
            match_id,
            in_progress,
            mods,
            name,
            password,
            hide_password: false,
            map_name,
            map_id,
            map_md5,
            slots,
            host_user_id,
            mode,
            win_condition,
            team_type,
            freemods,
            seed,
        })
    }
}

/// The live score frame (bancho.py @ `f10c03a3` `app/packets.py`
/// `SCOREFRAME_FMT = "<iBHHHHHHiHH?BB?"`, 29-byte base structure;
/// `read_scoreframe` additionally reads two f64 portions when
/// score_v2 is set).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScoreFrame {
    pub time: i32,
    pub slot_id: u8,
    pub num300: u16,
    pub num100: u16,
    pub num50: u16,
    pub num_geki: u16,
    pub num_katu: u16,
    pub num_miss: u16,
    pub total_score: i32,
    pub max_combo: u16,
    pub current_combo: u16,
    pub perfect: bool,
    pub current_hp: u8,
    pub tag_byte: u8,
    pub score_v2: bool,
    /// ScoreV2 portions; read (and re-encoded) when `score_v2` is set.
    pub combo_portion: Option<f64>,
    pub bonus_portion: Option<f64>,
}

impl ScoreFrame {
    pub fn encode(&self, w: &mut Writer) -> Result<(), EncodeError> {
        w.write_i32(self.time)?;
        w.write_u8(self.slot_id)?;
        w.write_u16(self.num300)?;
        w.write_u16(self.num100)?;
        w.write_u16(self.num50)?;
        w.write_u16(self.num_geki)?;
        w.write_u16(self.num_katu)?;
        w.write_u16(self.num_miss)?;
        w.write_i32(self.total_score)?;
        w.write_u16(self.max_combo)?;
        w.write_u16(self.current_combo)?;
        w.write_u8(if self.perfect { 1 } else { 0 })?;
        w.write_u8(self.current_hp)?;
        w.write_u8(self.tag_byte)?;
        w.write_u8(if self.score_v2 { 1 } else { 0 })?;
        // Documented deviation from the bancho.py writer (which omits
        // the portions): when score_v2 is set and portions are known
        // they are written, matching what `read_scoreframe` expects.
        if self.score_v2 {
            if let (Some(combo), Some(bonus)) = (self.combo_portion, self.bonus_portion) {
                w.write_f64(combo)?;
                w.write_f64(bonus)?;
            }
        }
        Ok(())
    }

    pub fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let time = r.read_i32()?;
        let slot_id = r.read_u8()?;
        let num300 = r.read_u16()?;
        let num100 = r.read_u16()?;
        let num50 = r.read_u16()?;
        let num_geki = r.read_u16()?;
        let num_katu = r.read_u16()?;
        let num_miss = r.read_u16()?;
        let total_score = r.read_i32()?;
        let max_combo = r.read_u16()?;
        let current_combo = r.read_u16()?;
        let perfect = r.read_u8()? != 0;
        let current_hp = r.read_u8()?;
        let tag_byte = r.read_u8()?;
        let score_v2 = r.read_u8()? != 0;
        let (combo_portion, bonus_portion) = if score_v2 && r.remaining() >= 16 {
            (Some(r.read_f64()?), Some(r.read_f64()?))
        } else {
            (None, None)
        };
        Ok(Self {
            time,
            slot_id,
            num300,
            num100,
            num50,
            num_geki,
            num_katu,
            num_miss,
            total_score,
            max_combo,
            current_combo,
            perfect,
            current_hp,
            tag_byte,
            score_v2,
            combo_portion,
            bonus_portion,
        })
    }
}
