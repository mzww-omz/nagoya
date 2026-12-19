//! Client → server packet structures.
//!
//! Payload layouts verified against bancho.py @ `f10c03a3`
//! `app/api/domains/cho.py` handler `__init__` methods and
//! `app/packets.py` readers. Packets without an implemented structure are
//! represented explicitly as [`ClientPacket::Unsupported`]; unmapped IDs as
//! [`ClientPacket::Unknown`].

use crate::error::{DecodeError, EncodeError};
use crate::frame::{encode_frame, RawPacket};
use crate::limits::{DecodeLimits, EncodeLimits};
use crate::packet_id::ClientPacketId;
use crate::primitive::{Reader, Writer};

use super::types::Message;

/// Status update payload (client packet 0, `ChangeAction.__init__` in
/// `app/api/domains/cho.py`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangeAction {
    pub action: u8,
    pub info_text: String,
    pub map_md5: String,
    pub mods: u32,
    pub mode: u8,
    pub map_id: i32,
}

impl ChangeAction {
    fn encode_payload(&self, w: &mut Writer) -> Result<(), EncodeError> {
        w.write_u8(self.action)?;
        w.write_string(&self.info_text)?;
        w.write_string(&self.map_md5)?;
        w.write_u32(self.mods)?;
        w.write_u8(self.mode)?;
        w.write_i32(self.map_id)
    }

    fn decode_payload(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(Self {
            action: r.read_u8()?,
            info_text: r.read_string()?,
            map_md5: r.read_string()?,
            mods: r.read_u32()?,
            mode: r.read_u8()?,
            map_id: r.read_i32()?,
        })
    }
}

/// A decoded client packet.
#[derive(Debug, Clone, PartialEq)]
pub enum ClientPacket {
    /// 0 — status/action update.
    ChangeAction(ChangeAction),
    /// 1 — public chat message.
    SendPublicMessage(Message),
    /// 2 — logout (carries a reserved i32, read and ignored by the
    /// reference implementation).
    Logout { reserved: i32 },
    /// 3 — request the server to re-send our stats.
    RequestStatusUpdate,
    /// 4 — keepalive ping.
    Ping,
    /// 25 — private message.
    SendPrivateMessage(Message),
    /// 63 — join a channel.
    ChannelJoin(String),
    /// 78 — leave a channel.
    ChannelPart(String),
    /// 73 — add a friend.
    FriendAdd(i32),
    /// 74 — remove a friend.
    FriendRemove(i32),
    /// 85 — request stats for a list of user IDs (u16-length-prefixed
    /// i32 list).
    UserStatsRequest(Vec<i32>),
    /// 97 — request presence for a list of user IDs.
    UserPresenceRequest(Vec<i32>),
    /// 98 — request presence for all users (carries an i32 "ingame time").
    UserPresenceRequestAll { ingame_time: i32 },
    /// A packet ID present in the registry but without an implemented
    /// structure. The raw payload is preserved.
    Unsupported(ClientPacketId, Vec<u8>),
    /// A packet ID not present in the registry. The raw payload is
    /// preserved.
    Unknown(u16, Vec<u8>),
}

impl ClientPacket {
    /// The wire packet ID of this packet.
    pub fn id(&self) -> u16 {
        match self {
            Self::ChangeAction(_) => ClientPacketId::ChangeAction.as_u16(),
            Self::SendPublicMessage(_) => ClientPacketId::SendPublicMessage.as_u16(),
            Self::Logout { .. } => ClientPacketId::Logout.as_u16(),
            Self::RequestStatusUpdate => ClientPacketId::RequestStatusUpdate.as_u16(),
            Self::Ping => ClientPacketId::Ping.as_u16(),
            Self::SendPrivateMessage(_) => ClientPacketId::SendPrivateMessage.as_u16(),
            Self::ChannelJoin(_) => ClientPacketId::ChannelJoin.as_u16(),
            Self::ChannelPart(_) => ClientPacketId::ChannelPart.as_u16(),
            Self::FriendAdd(_) => ClientPacketId::FriendAdd.as_u16(),
            Self::FriendRemove(_) => ClientPacketId::FriendRemove.as_u16(),
            Self::UserStatsRequest(_) => ClientPacketId::UserStatsRequest.as_u16(),
            Self::UserPresenceRequest(_) => ClientPacketId::UserPresenceRequest.as_u16(),
            Self::UserPresenceRequestAll { .. } => ClientPacketId::UserPresenceRequestAll.as_u16(),
            Self::Unsupported(id, _) => id.as_u16(),
            Self::Unknown(id, _) => *id,
        }
    }

    /// Decode a raw frame into a typed client packet.
    ///
    /// Known packets with malformed payloads yield [`DecodeError`]; known
    /// but unimplemented and unknown IDs are returned explicitly.
    pub fn decode(raw: &RawPacket, limits: &DecodeLimits) -> Result<Self, DecodeError> {
        let mut r = Reader::new(&raw.payload, limits);
        let packet = match ClientPacketId::from_u16(raw.id) {
            Some(ClientPacketId::ChangeAction) => {
                Self::ChangeAction(ChangeAction::decode_payload(&mut r)?)
            }
            Some(ClientPacketId::SendPublicMessage) => {
                Self::SendPublicMessage(Message::decode(&mut r)?)
            }
            Some(ClientPacketId::Logout) => Self::Logout {
                reserved: r.read_i32()?,
            },
            Some(ClientPacketId::RequestStatusUpdate) => Self::RequestStatusUpdate,
            Some(ClientPacketId::Ping) => Self::Ping,
            Some(ClientPacketId::SendPrivateMessage) => {
                Self::SendPrivateMessage(Message::decode(&mut r)?)
            }
            Some(ClientPacketId::ChannelJoin) => Self::ChannelJoin(r.read_string()?),
            Some(ClientPacketId::ChannelPart) => Self::ChannelPart(r.read_string()?),
            Some(ClientPacketId::FriendAdd) => Self::FriendAdd(r.read_i32()?),
            Some(ClientPacketId::FriendRemove) => Self::FriendRemove(r.read_i32()?),
            Some(ClientPacketId::UserStatsRequest) => {
                Self::UserStatsRequest(r.read_i32_list_i16l()?)
            }
            Some(ClientPacketId::UserPresenceRequest) => {
                Self::UserPresenceRequest(r.read_i32_list_i16l()?)
            }
            Some(ClientPacketId::UserPresenceRequestAll) => Self::UserPresenceRequestAll {
                ingame_time: r.read_i32()?,
            },
            Some(other) => return Ok(Self::Unsupported(other, raw.payload.clone())),
            None => return Ok(Self::Unknown(raw.id, raw.payload.clone())),
        };
        r.finish()?;
        Ok(packet)
    }

    /// Encode this packet as a complete frame (header + payload).
    pub fn encode(&self, limits: &EncodeLimits) -> Result<Vec<u8>, EncodeError> {
        let mut w = Writer::new(*limits);
        match self {
            Self::ChangeAction(p) => p.encode_payload(&mut w)?,
            Self::SendPublicMessage(m) | Self::SendPrivateMessage(m) => m.encode(&mut w)?,
            Self::Logout { reserved } => w.write_i32(*reserved)?,
            Self::RequestStatusUpdate | Self::Ping => {}
            Self::ChannelJoin(name) | Self::ChannelPart(name) => w.write_string(name)?,
            Self::FriendAdd(id) | Self::FriendRemove(id) => w.write_i32(*id)?,
            Self::UserStatsRequest(ids) | Self::UserPresenceRequest(ids) => {
                w.write_i32_list_i16l(ids)?
            }
            Self::UserPresenceRequestAll { ingame_time } => w.write_i32(*ingame_time)?,
            Self::Unsupported(_, payload) | Self::Unknown(_, payload) => w.write_raw(payload)?,
        }
        encode_frame(self.id(), &w.into_inner(), limits)
    }
}
